use super::*;
use Ordering::Relaxed;
use std::{
    io::{Read, Write},
    os::windows::{
        fs::{FileTimesExt, OpenOptionsExt},
        io::AsRawHandle,
    },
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
// Do not strand a job in this process if parsing, journaling or a later
// database operation returns early. A crash is handled at database open.
struct Claim<'a>(&'a Db, i64);
impl Drop for Claim<'_> {
    fn drop(&mut self) {
        if let Ok(db) = self.0.lock()
            && let Some(c) = db.as_ref()
        {
            let _ = c.execute(
                "UPDATE transfers SET owner=0 WHERE id=? AND owner=?",
                params![self.1, std::process::id()],
            );
        }
    }
}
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
    stage_id: Option<String>,
    tick: Instant,
}
impl Callback<'_> {
    fn progress(&mut self, n: u64, total: u64) -> Result<()> {
        let m = &self.ops.meter;
        if self.stage_id.is_none() {
            let object = identity(self.temp)?;
            ensure!(
                self.db.lock().unwrap().as_ref().unwrap().execute(
                    "UPDATE transfers SET temp_id=? WHERE id=?",
                    params![object, self.id],
                )? == 1,
                "Transfer missing"
            );
            self.stage_id = Some(object)
        }
        let increment = n.saturating_sub(self.last);
        self.last = n;
        m.bytes.fetch_add(increment, Relaxed);
        m.current.store(n, Relaxed);
        m.total.store(total, Relaxed);
        loop {
            ensure!(!self.ops.stop.load(Relaxed), "Stopped");
            let rate = m.limit.load(Relaxed);
            if (self.id == 0 || !m.paused.load(Relaxed))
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
            "pause" if m.active.load(Relaxed) != 0 => m.paused.store(true, Relaxed),
            "pause" => (),
            "play" => m.paused.store(false, Relaxed),
            "limit" => m.limit.store(rate.min(1 << 40), Relaxed),
            "stop" if m.active.load(Relaxed) != 0 => self.stop.store(true, Relaxed),
            "stop" => (),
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
            "queue-status" | "queue" => (),
            _ => bail!("Control"),
        }
        let g = db.lock().unwrap();
        let c = g.as_ref().unwrap();
        if matches!(op, "queue-status" | "pause" | "play") {
            let waiting: i64 =
                c.query_row("SELECT COUNT(*) FROM transfers WHERE owner=0", [], |row| {
                    row.get(0)
                })?;
            return Ok(
                json!({"waiting":waiting,"active":m.active.load(Relaxed),"paused":m.paused.load(Relaxed)}),
            );
        }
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
            let _claim = Claim(db, id);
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
        undo::push(db, &undo)?;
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
                && !temp.eq_ignore_ascii_case(&s.dest)
                && !temp.eq_ignore_ascii_case(&e.path)
                && stage
                    .file_name()
                    .is_some_and(|x| x.to_string_lossy().starts_with(".viter-")
                        && x.to_string_lossy().ends_with(".partial")),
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
        if resume
            && (e.dir || pre.is_empty() || identity(&stage)? != pre || !private_stage(&stage)?)
        {
            // Never overwrite an unclaimed/replaced partial file, a hard link
            // or an exposed directory tree. Leave it alone and use a fresh name.
            stage = temp_path(&dest);
            db.lock().unwrap().as_ref().unwrap().execute(
                "UPDATE transfers SET temp=?,temp_id='' WHERE id=?",
                params![string(&stage)?, id],
            )?;
            resume = false;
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
            stage_id: resume.then(|| pre.to_owned()),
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
        ensure!(
            cb.stage_id.as_deref() == Some(identity(&stage)?.as_str()),
            "Stage replaced"
        );
        move_new(&stage, &dest)
    }
}
fn copy_tree(src: &Path, dst: &Path, resume: bool, cb: &mut Callback<'_>) -> Result<()> {
    let e = entry(src)?;
    ensure!(e.local(), "Offline / link");
    cb.last = 0;
    cb.ops.check_transfer()?;
    if e.dir {
        fs::create_dir(dst)?;
        cb.progress(0, 0)?;
        for child in fs::read_dir(src)? {
            let child = child?;
            if undo::is_trash(&child.path()) {
                continue;
            }
            copy_tree(
                &child.path(),
                &guarded(&dst.join(child.file_name()))?,
                false,
                cb,
            )?
        }
    } else {
        // Windows may remove a partial native copy even with PROGRESS_STOP.
        // Preserve exact, verifiable byte offsets for ordinary large files.
        if dst == cb.temp
            && e.size.unwrap_or(0) >= 1024 * 1024
            && e.attr & !(FILE_ATTRIBUTE_ARCHIVE.0 | FILE_ATTRIBUTE_NORMAL.0) == 0
            && cross::streams(src)?.is_empty()
        {
            copy_resumable(src, dst, resume, cb)?;
        } else {
            copy_native(src, dst, resume, cb)?;
        }
        if cb.stage_id.is_none() {
            cb.progress(0, 0)?;
        }
        cb.ops
            .verify_bytes(&fs::File::open(src)?, &fs::File::open(dst)?)?;
    }
    ensure!(entry(src)?.version == e.version, "Changed");
    Ok(())
}
fn copy_resumable(src: &Path, dst: &Path, resume: bool, cb: &mut Callback<'_>) -> Result<()> {
    let mut input = fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ.0)
        .open(src)?;
    let metadata = input.metadata()?;
    let total = metadata.len();
    let mut output = fs::File::options()
        .read(true)
        .write(true)
        .create_new(!resume)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .share_mode(FILE_SHARE_READ.0)
        .open(dst)?;
    if let Some(expected) = &cb.stage_id {
        ensure!(
            &identity(dst)? == expected && private_stage(dst)?,
            "Stage replaced"
        );
    }
    let prefix = output.metadata()?.len();
    let mut buf = vec![0; 256 * 1024];
    if prefix > 0 {
        // Re-open from byte zero. No appended bytes are trusted until the
        // complete existing prefix compares equal, even after a power loss.
        let mut existing = vec![0; buf.len()];
        let mut remaining = prefix;
        while remaining > 0 {
            cb.ops.check_transfer()?;
            let n = remaining.min(buf.len() as u64) as usize;
            output.read_exact(&mut existing[..n])?;
            if prefix > total
                || input.read_exact(&mut buf[..n]).is_err()
                || existing[..n] != buf[..n]
            {
                // Preserve the suspect file. Next Retry uses a fresh name.
                cb.db
                    .lock()
                    .unwrap()
                    .as_ref()
                    .unwrap()
                    .execute("UPDATE transfers SET temp_id='' WHERE id=?", [cb.id])?;
                bail!("Часткова копія змінилася. Повторіть з початку • Invalid prefix, retry");
            }
            remaining -= n as u64;
        }
    }
    cb.last = prefix;
    cb.progress(prefix, total)?;
    while cb.last < total {
        let n = (total - cb.last).min(buf.len() as u64) as usize;
        input.read_exact(&mut buf[..n])?;
        output.write_all(&buf[..n])?;
        if let Err(e) = cb.progress(cb.last + n as u64, total) {
            output.sync_data()?;
            return Err(e);
        }
    }
    output.set_times(
        fs::FileTimes::new()
            .set_created(metadata.created()?)
            .set_modified(metadata.modified()?)
            .set_accessed(metadata.accessed()?),
    )?;
    output.sync_all()?;
    Ok(())
}
fn copy_native(src: &Path, dst: &Path, resume: bool, cb: &mut Callback<'_>) -> Result<()> {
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
    Ok(r?)
}
fn private_stage(stage: &Path) -> Result<bool> {
    let file = fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(stage)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: the file owns the handle for this synchronous call.
    unsafe { GetFileInformationByHandle(HANDLE(file.as_raw_handle()), &mut info)? };
    Ok(info.nNumberOfLinks == 1
        && info.dwFileAttributes & (FILE_ATTRIBUTE_REPARSE_POINT.0 | FILE_ATTRIBUTE_DIRECTORY.0)
            == 0)
}
impl Operations {
    pub(super) fn copy_move_file(&self, db: &Db, src: &Path, stage: &Path) -> Result<()> {
        let mut cb = Callback {
            ops: self,
            db,
            id: 0,
            temp: stage,
            last: 0,
            stage_id: Some(String::new()),
            tick: Instant::now(),
        };
        copy_native(src, stage, false, &mut cb)
    }
    pub(super) fn verify_bytes(&self, src: &fs::File, dst: &fs::File) -> Result<()> {
        ensure!(
            src.metadata()?.len() == dst.metadata()?.len(),
            "Size mismatch"
        );
        let mut buf = vec![0u8; 256 * 1024];
        let mut digest = |mut f: &fs::File| -> Result<blake3::Hash> {
            let mut h = blake3::Hasher::new();
            loop {
                self.check_transfer()?;
                let n = f.read(&mut buf)?;
                if n == 0 {
                    break;
                }
                h.update(&buf[..n]);
            }
            Ok(h.finalize())
        };
        ensure!(digest(src)? == digest(dst)?, "BLAKE3 mismatch");
        Ok(())
    }
    pub(super) fn check_transfer(&self) -> Result<()> {
        while self.meter.paused.load(Relaxed)
            && !self.stop.load(Relaxed)
            && self.meter.active.load(Relaxed) != 0
        {
            thread::sleep(Duration::from_millis(40))
        }
        ensure!(!self.stop.load(Relaxed), "Stopped");
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_interrupt_restart_and_resume() -> Result<()> {
        let d = tempfile::tempdir()?;
        let src = d.path().join("original");
        let dst = d.path().join("copy");
        let db = Mutex::new(Some(crate::catalog::database(d.path())?));
        fs::write(&src, vec![0x5a; 16 * 1024 * 1024])?;
        let ops = Operations::default();
        let plan = ops.plan("copy".into(), vec![entry(&src)?], vec![string(&dst)?])?;
        ops.control(&db, "limit", 0, 8 * 1024 * 1024)?;
        thread::scope(|scope| -> Result<()> {
            let worker = scope.spawn(|| ops.execute(&db, plan.id, vec![]));
            let start = Instant::now();
            while ops.meter.current.load(Relaxed) < 2 * 1024 * 1024
                && !worker.is_finished()
                && start.elapsed() < Duration::from_secs(8)
            {
                thread::sleep(Duration::from_millis(10));
            }
            let before = ops.meter.current.load(Relaxed);
            let paused = ops.control(&db, "pause", 0, 0)?["paused"] == true;
            thread::sleep(Duration::from_millis(80));
            let after = ops.meter.current.load(Relaxed);
            ops.control(&db, "play", 0, 0)?;
            ops.control(&db, "stop", 0, 0)?;
            let report = worker.join().unwrap()?;
            ensure!(
                before > 0 && before == after && paused,
                "Unexpected pause state {before}/{after}: {report:?}"
            );
            assert!(!report.steps[0].error.is_empty());
            Ok(())
        })?;
        assert!(!dst.exists());
        let job = ops.control(&db, "queue", 0, 0)?;
        assert_eq!(job["paused"], false);
        let id = job["jobs"][0][0].as_i64().unwrap();
        let partial = Path::new(job["jobs"][0][4].as_str().unwrap());
        assert!(partial.is_file(), "{job}");
        drop(db);
        let db = Mutex::new(Some(crate::catalog::database(d.path())?));
        let restart = Operations::default();
        let report = restart.control(&db, "retry", id, 0)?;
        assert_eq!(report["steps"][0]["error"], "", "{report}");
        assert_eq!(analysis::hash(&src)?, analysis::hash(&dst)?);
        assert!(!partial.exists());
        assert_eq!(restart.control(&db, "queue", 0, 0)?["jobs"], json!([]));
        assert_eq!(restart.undo_plan(&db)?.steps[0].source.path, string(&dst)?);
        Ok(())
    }

    #[test]
    fn hardlinked_partial_never_overwrites_original() -> Result<()> {
        let d = tempfile::tempdir()?;
        let src = d.path().join("source");
        let unrelated = d.path().join("unrelated");
        let dst = d.path().join("result");
        let stage = temp_path(&dst);
        fs::write(&src, "new")?;
        fs::write(&unrelated, "untouched")?;
        fs::hard_link(&unrelated, &stage)?;
        let step = Step {
            source: entry(&src)?,
            dest: string(&dst)?,
            ..Default::default()
        };
        let conn = crate::catalog::database(d.path())?;
        conn.execute(
            "INSERT INTO transfers(step,object,temp,temp_id) VALUES(?,?,?,?)",
            params![
                serde_json::to_string(&step)?,
                identity(&src)?,
                string(&stage)?,
                identity(&stage)?
            ],
        )?;
        let id = conn.last_insert_rowid();
        let db = Mutex::new(Some(conn));
        let ops = Operations::default();
        let report = ops.control(&db, "retry", id, 0)?;
        assert_eq!(report["steps"][0]["error"], "", "{report}");
        assert_eq!(fs::read(dst)?, b"new");
        assert_eq!(fs::read(unrelated)?, b"untouched");
        Ok(())
    }

    #[test]
    fn malformed_job_does_not_stay_claimed() -> Result<()> {
        let d = tempfile::tempdir()?;
        let conn = crate::catalog::database(d.path())?;
        conn.execute(
            "INSERT INTO transfers(step,object,temp) VALUES('invalid','','')",
            [],
        )?;
        let id = conn.last_insert_rowid();
        let db = Mutex::new(Some(conn));
        let ops = Operations::default();
        assert!(ops.control(&db, "retry", id, 0).is_err());
        let owner: i64 = db.lock().unwrap().as_ref().unwrap().query_row(
            "SELECT owner FROM transfers WHERE id=?",
            [id],
            |r| r.get(0),
        )?;
        assert_eq!(owner, 0);
        Ok(())
    }
}
