use super::*;
use Ordering::Relaxed;
use std::{
    sync::atomic::AtomicU64,
    thread,
    time::{Duration, Instant},
};
use windows::{
    Win32::{Foundation::HANDLE, Storage::FileSystem::*},
    core::HSTRING,
};

#[derive(Default)]
pub(super) struct Meter {
    paused: AtomicBool,
    limit: AtomicU64,
    bytes: AtomicU64,
    current: AtomicU64,
    total: AtomicU64,
    active: AtomicU64,
}
struct Running<'a>(&'a Meter);
impl Drop for Running<'_> {
    fn drop(&mut self) {
        self.0.active.store(0, Relaxed);
        self.0.paused.store(false, Relaxed)
    }
}
struct Callback<'a> {
    ops: &'a Operations,
    db: &'a Db,
    id: i64,
    temp: &'a Path,
    last: u64,
    saved: bool,
    tick: Instant,
}
impl Callback<'_> {
    fn progress(&mut self, n: u64, total: u64) -> Result<()> {
        let m = &self.ops.meter;
        if !self.saved {
            let object = identity(self.temp)?;
            self.db.lock().unwrap().as_ref().unwrap().execute(
                "UPDATE transfers SET temp_id=? WHERE id=?",
                params![object, self.id],
            )?;
            self.saved = true
        }
        let increment = n.saturating_sub(self.last);
        self.last = n;
        m.bytes.fetch_add(increment, Relaxed);
        m.current.store(n, Relaxed);
        m.total.store(total, Relaxed);
        loop {
            ensure!(!self.ops.stop.load(Relaxed), "Stopped");
            let rate = m.limit.load(Relaxed);
            if !m.paused.load(Relaxed)
                && (rate == 0
                    || self.tick.elapsed().as_secs_f64() >= increment as f64 / rate as f64)
            {
                break;
            }
            thread::sleep(Duration::from_millis(12))
        }
        self.tick = Instant::now();
        Ok(())
    }
}
unsafe extern "system" fn on_copy(
    total: i64,
    n: i64,
    _: i64,
    _: i64,
    _: u32,
    _: LPPROGRESS_ROUTINE_CALLBACK_REASON,
    _: HANDLE,
    _: HANDLE,
    data: *const core::ffi::c_void,
) -> COPYPROGRESSROUTINE_PROGRESS {
    // SAFETY: CopyFileExW runs synchronously and receives our live stack context.
    let state = unsafe { &mut *data.cast_mut().cast::<Callback<'_>>() };
    if matches!(
        std::panic::catch_unwind(std::panic::AssertUnwindSafe(
            || state.progress(n as u64, total as u64)
        )),
        Ok(Ok(()))
    ) {
        PROGRESS_CONTINUE
    } else {
        PROGRESS_STOP
    }
}

impl Operations {
    pub(super) fn control(&self, db: &Db, op: &str, id: i64, rate: u64) -> Result<Value> {
        let m = &self.meter;
        match op {
            "pause" => m.paused.store(true, Relaxed),
            "play" => m.paused.store(false, Relaxed),
            "limit" => m.limit.store(rate.min(1 << 40), Relaxed),
            "stop" => self.stop.store(true, Relaxed),
            "retry" => return Ok(json!(self.drain(db, &[id])?)),
            "forget" => {
                let _lock = self
                    .writer
                    .try_lock()
                    .map_err(|_| anyhow::anyhow!("Busy"))?;
                db.lock()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .execute("DELETE FROM transfers WHERE id=? AND owner=0", [id])?;
            }
            "queue" => (),
            _ => bail!("Control"),
        }
        let g = db.lock().unwrap();
        let c = g.as_ref().unwrap();
        let jobs=c.prepare("SELECT id,json_extract(step,'$.source.name'),json_extract(step,'$.dest'),error,temp FROM transfers ORDER BY id LIMIT 200")?.query_map([],|r|Ok((r.get::<_,i64>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
        Ok(
            json!({"jobs":jobs,"active":m.active.load(Relaxed),"paused":m.paused.load(Relaxed),"limit":m.limit.load(Relaxed),"bytes":m.bytes.load(Relaxed),"current":m.current.load(Relaxed),"total":m.total.load(Relaxed)}),
        )
    }
    pub(super) fn enqueue(&self, db: &Db, pending: Pending, skip: Vec<usize>) -> Result<Plan> {
        let skip: HashSet<_> = skip.into_iter().collect();
        let mut ids = vec![];
        {
            let mut guard = db.lock().unwrap();
            let tx = guard.as_mut().unwrap().transaction()?;
            for (i, s) in pending.plan.steps.iter().enumerate() {
                if skip.contains(&i) {
                    continue;
                }
                ensure!(s.error.is_empty(), "Conflict");
                tx.execute(
                    "INSERT INTO transfers(step,object,temp) VALUES(?,?,?)",
                    params![
                        serde_json::to_string(s)?,
                        pending.ids[&s.source.path],
                        string(&temp_path(path(&s.dest)?))?
                    ],
                )?;
                ids.push(tx.last_insert_rowid())
            }
            tx.commit()?;
        }
        let mut result = self.drain(db, &ids)?;
        result.id = pending.plan.id;
        Ok(result)
    }
    fn drain(&self, db: &Db, ids: &[i64]) -> Result<Plan> {
        let _lock = self.writer.lock().unwrap();
        let _running = Running(&self.meter);
        self.stop.store(false, Relaxed);
        let mut result = Plan {
            action: "copy".into(),
            ..Default::default()
        };
        let mut undo = vec![];
        for (i, &id) in ids.iter().enumerate() {
            if self.stop.load(Relaxed) {
                break;
            }
            let (raw, object, temp, pre): (String, String, String, String) = {
                let mut g = db.lock().unwrap();
                let tx = g.as_mut().unwrap().transaction()?;
                let job = tx.query_row(
                    "SELECT step,object,temp,temp_id FROM transfers WHERE id=?",
                    [id],
                    |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?)),
                )?;
                ensure!(
                    tx.execute(
                        "UPDATE transfers SET owner=? WHERE id=? AND owner=0",
                        params![std::process::id(), id]
                    )? == 1,
                    "Busy"
                );
                tx.commit()?;
                job
            };
            let mut step: Step = serde_json::from_str(&raw)?;
            self.meter.active.store(id as u64, Relaxed);
            self.meter.current.store(0, Relaxed);
            self.meter
                .total
                .store(step.source.size.unwrap_or(0), Relaxed);
            *self.progress.lock().unwrap() =
                format!("{}/{} · {}", i + 1, ids.len(), step.source.name);
            let jid = journal(db, "copy", &step.source.path, &step.dest)?;
            let res = self.transfer(db, id, &step, &object, &temp, &pre);
            if let Err(e) = res {
                step.error = format!("{e:#}")
            }
            if step.error.is_empty() {
                db.lock()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .execute("DELETE FROM transfers WHERE id=?", [id])?;
                if !step.source.dir {
                    let p = path(&step.dest)?;
                    let dest = p
                        .parent()
                        .context("Root")?
                        .join("Viter Undo")
                        .join(p.file_name().context("File")?);
                    undo.push((
                        Step {
                            source: entry(p)?,
                            dest: string(&dest)?,
                            ..Default::default()
                        },
                        identity(p)?,
                    ))
                }
            } else {
                db.lock().unwrap().as_ref().unwrap().execute(
                    "UPDATE transfers SET owner=0,error=? WHERE id=?",
                    params![step.error, id],
                )?;
            }
            finish(
                db,
                jid,
                if step.error.is_empty() {
                    "OK"
                } else {
                    &step.error
                },
            )?;
            result.steps.push(step)
        }
        // A cancelled or failed transfer must not discard the last working undo plan.
        if !undo.is_empty() {
            *self.undo.lock().unwrap() = undo;
        }
        Ok(result)
    }
    fn transfer(
        &self,
        db: &Db,
        id: i64,
        s: &Step,
        object: &str,
        temp: &str,
        pre: &str,
    ) -> Result<()> {
        let e = &s.source;
        let src = guarded(path(&e.path)?)?;
        let dest = check_dest(&s.dest)?;
        let mut stage = check_dest(temp)?;
        ensure!(
            dest.parent() == stage.parent()
                && stage
                    .file_name()
                    .is_some_and(|x| x.to_string_lossy().starts_with(".viter-")),
            "Stage"
        );
        let parent = dest.parent().context("Root")?;
        ensure!(
            entry(&src)?.version == e.version && identity(&src)? == object && !exists(&dest)?,
            "Змінився файл або місце зайняте • Source changed or destination occupied"
        );
        if !parent.exists() {
            fs::create_dir_all(parent)?
        }
        guarded(parent)?;
        let mut resume = exists(&stage)?;
        if resume {
            ensure!(
                !pre.is_empty() && identity(&stage)? == pre,
                "Невідома часткова копія • Unknown partial file"
            );
            if e.dir {
                // Do not trust a previously exposed directory tree after restart.
                stage = temp_path(&dest);
                db.lock().unwrap().as_ref().unwrap().execute(
                    "UPDATE transfers SET temp=?,temp_id='' WHERE id=?",
                    params![string(&stage)?, id],
                )?;
                resume = false;
            }
        }
        ensure!(
            resume || available(parent)? >= e.size.unwrap_or(0),
            "Disk full"
        );
        let mut cb = Callback {
            ops: self,
            db,
            id,
            temp: &stage,
            last: 0,
            saved: resume,
            tick: Instant::now(),
        };
        copy_tree(&src, &stage, resume, &mut cb)?;
        ensure!(
            !self.stop.load(Relaxed)
                && identity(&src)? == object
                && entry(&src)?.version == e.version,
            "Stopped / stale"
        );
        guarded(parent)?;
        move_new(&stage, &dest)
    }
}
fn copy_tree(src: &Path, dst: &Path, resume: bool, cb: &mut Callback<'_>) -> Result<()> {
    let e = entry(src)?;
    ensure!(e.local(), "Offline / link");
    cb.last = 0;
    cb.progress_if_saved()?;
    if e.dir {
        fs::create_dir(dst)?;
        cb.progress(0, 0)?;
        for child in fs::read_dir(src)? {
            let child = child?;
            copy_tree(
                &child.path(),
                &guarded(&dst.join(child.file_name()))?,
                false,
                cb,
            )?
        }
    } else {
        let flags = if resume {
            COPY_FILE_RESTARTABLE
        } else {
            COPY_FILE_RESTARTABLE | COPY_FILE_FAIL_IF_EXISTS
        };
        cb.tick = Instant::now();
        // SAFETY: both paths and the callback state live until the synchronous copy returns.
        let r = unsafe {
            CopyFileExW(
                &HSTRING::from(src.as_os_str()),
                &HSTRING::from(dst.as_os_str()),
                Some(on_copy),
                Some(std::ptr::from_mut(cb).cast()),
                None,
                flags,
            )
        };
        ensure!(!cb.ops.stop.load(Relaxed), "Зупинено • Stopped");
        r?;
        ensure!(
            analysis::hash(src)? == analysis::hash(dst)?,
            "Hash mismatch"
        )
    }
    ensure!(entry(src)?.version == e.version, "Changed");
    Ok(())
}
impl Callback<'_> {
    fn progress_if_saved(&mut self) -> Result<()> {
        while self.ops.meter.paused.load(Relaxed) && !self.ops.stop.load(Relaxed) {
            thread::sleep(Duration::from_millis(40))
        }
        ensure!(!self.ops.stop.load(Relaxed), "Stopped");
        Ok(())
    }
}
