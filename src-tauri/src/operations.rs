pub(crate) mod ai;
mod cross;
mod flow;
mod rename;
mod transfer;
mod undo;
use crate::{analysis, archive, platform::*};
use anyhow::{Context, Result, bail, ensure};
use contracts::*;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    fs,
    path::{Component, Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU32, Ordering},
    },
};

type Db = Mutex<Option<Connection>>;
#[derive(Default)]
pub struct Operations {
    meter: transfer::Meter,
    serial: AtomicU32,
    pending: Mutex<Option<Pending>>,
    progress: Mutex<String>,
    pub(crate) writer: Mutex<()>,
    stop: AtomicBool,
}
struct Pending {
    plan: Plan,
    ids: HashMap<String, String>,
    files: Vec<Entry>,
    conflicts: Vec<(usize, Entry)>,
    undo_group: Option<i64>,
}
pub fn valid_name(s: &str) -> Result<()> {
    let stem = s
        .split('.')
        .next()
        .unwrap_or_default()
        .trim_end()
        .to_uppercase();
    let device = matches!(
        stem.as_str(),
        "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
    ) || ["COM", "LPT"].iter().any(|p| {
        stem.strip_prefix(p)
            .is_some_and(|n| n.chars().count() == 1 && "0123456789¹²³".contains(n))
    });
    ensure!(
        !device
            && !s.is_empty()
            && s.encode_utf16().count() <= 255
            && !s.ends_with([' ', '.'])
            && !s.chars().any(|c| c < ' ' || "<>:\"/\\|?*".contains(c)),
        "Недопустиме ім’я Windows • Invalid name: {s}"
    );
    Ok(())
}
fn check_dest(s: &str) -> Result<PathBuf> {
    let p = path(s)?;
    ensure!(p.file_name().is_some() && !s.ends_with('\\'), "Name");
    for c in p.components() {
        if let Component::Normal(n) = c {
            valid_name(n.to_str().context("UTF-16")?)?
        }
    }
    guarded(p)
}
fn next_name(p: &Path, n: u32, dir: bool) -> Result<PathBuf> {
    let name = p.file_name().context("File")?.to_str().context("Name")?;
    let (stem, suffix) = if !dir && name.rfind('.').is_some_and(|i| i > 0) {
        name.split_at(name.rfind('.').unwrap())
    } else {
        (name, "")
    };
    let name = format!("{stem} ({n}){suffix}");
    valid_name(&name)?;
    Ok(p.with_file_name(name))
}
fn exists(p: &Path) -> Result<bool> {
    match fs::symlink_metadata(p) {
        Ok(_) => Ok(true),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(e.into()),
    }
}
fn validate(e: &Entry, ids: &HashMap<String, String>) -> Result<()> {
    let p = guarded(path(&e.path)?)?;
    ensure!(
        entry(&p)?.version == e.version && ids.get(&e.path) == Some(&identity(&p)?),
        "Файл змінився • StalePlan"
    );
    Ok(())
}
fn temp_path(dst: &Path) -> PathBuf {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    dst.with_file_name(format!(
        ".viter-{}-{}-{}.partial",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos(),
        NEXT.fetch_add(1, Ordering::Relaxed)
    ))
}
fn journal(db: &Db, kind: &str, src: &str, dest: &str) -> Result<i64> {
    let guard = db.lock().unwrap();
    let c = guard.as_ref().unwrap();
    c.execute(
        "INSERT INTO journal(action,source,dest,state) VALUES(?,?,?,'Перевірте вручну • Pending')",
        params![kind, src, dest],
    )?;
    Ok(c.last_insert_rowid())
}
fn finish(db: &Db, id: i64, state: &str) -> Result<()> {
    db.lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .execute("UPDATE journal SET state=? WHERE id=?", params![state, id])?;
    Ok(())
}
impl Operations {
    pub fn busy(&self) -> bool {
        self.writer.try_lock().is_err()
    }
    fn plan(&self, kind: String, files: Vec<Entry>, dests: Vec<String>) -> Result<Plan> {
        self.prepare(kind, files, dests, None)
    }
    fn prepare(
        &self,
        kind: String,
        mut files: Vec<Entry>,
        mut dests: Vec<String>,
        undo: Option<undo::Preview>,
    ) -> Result<Plan> {
        ensure!(
            matches!(
                kind.as_str(),
                "move"
                    | "delete"
                    | "copy"
                    | "rename"
                    | "mkdir"
                    | "file"
                    | "zip"
                    | "extract"
                    | "undo"
            ) && (kind == "undo") == undo.is_some(),
            "Unsupported"
        );
        ensure!(!files.is_empty() && files.len() <= 100000, "Selection");
        if kind == "delete" {
            ensure!(dests.is_empty(), "Trash destinations are managed by Viter");
            dests = files
                .iter()
                .map(|e| undo::trash_destination(&e.path))
                .collect::<Result<_>>()?;
        }
        ensure!(files.len() == dests.len(), "Selection");
        let mut ids = HashMap::new();
        if matches!(kind.as_str(), "mkdir" | "file") {
            // A create operation has no source, even if a client sent a selected directory.
            files.fill(Entry::default());
        } else {
            for e in &mut files {
                let p = guarded(path(&e.path)?)?;
                let actual = entry(&p)?;
                ensure!(
                    actual.local(),
                    "Хмарний файл чи посилання • Offline or link"
                );
                ensure!(
                    e.version.is_empty() || actual.version == e.version,
                    "Файл змінився • StalePlan"
                );
                if matches!(kind.as_str(), "zip" | "extract") {
                    ensure!(!actual.dir, "ZIP: виберіть файли • Files only")
                }
                let object = identity(&p)?;
                if let Some(preview) = &undo {
                    ensure!(preview.ids.get(&e.path) == Some(&object), "StalePlan");
                }
                ensure!(
                    ids.insert(e.path.clone(), object).is_none(),
                    "Duplicate source"
                );
                *e = actual;
            }
            // Walk the ancestors once per item instead of comparing all pairs of folders.
            let roots: HashSet<_> = files
                .iter()
                .filter(|e| e.dir)
                .map(|e| e.path.to_lowercase())
                .collect();
            if !roots.is_empty() {
                for item in &files {
                    let key = item.path.to_lowercase();
                    ensure!(
                        !Path::new(&key).ancestors().skip(1).any(|ancestor| {
                            ancestor.to_str().is_some_and(|s| roots.contains(s))
                        }),
                        "Overlapping sources"
                    )
                }
            }
        }
        let mut used = HashSet::new();
        let mut suffixes = HashMap::new();
        let mut steps = Vec::new();
        let mut conflicts = Vec::new();
        for (e, d) in files.iter().zip(dests) {
            let original = check_dest(&d)?;
            let mut dst = original.clone();
            let mut count = 1;
            let mut error = String::new();
            if e.dir {
                for ancestor in dst.ancestors().skip(1) {
                    if ancestor.try_exists()? {
                        ensure!(identity(ancestor)? != ids[&e.path], "Recursive destination")
                    }
                }
            }
            if kind == "rename" {
                ensure!(
                    Path::new(&e.path).parent() == dst.parent(),
                    "Rename outside folder"
                )
            }
            if e.dir
                && dst
                    .to_string_lossy()
                    .to_lowercase()
                    .starts_with(&format!("{}\\", e.path.to_lowercase()))
            {
                bail!("Папка всередині себе • Recursive destination")
            }
            if kind == "move" && d.eq_ignore_ascii_case(&e.path) {
                error = "Те саме місце • Same location".into()
            }
            let case_only = matches!(kind.as_str(), "rename" | "undo")
                && e.path != d
                && (ids.contains_key(&d)
                    || (e.path.to_lowercase() == d.to_lowercase()
                        && identity(&dst).ok().as_ref() == ids.get(&e.path)));
            while used.contains(&string(&dst)?.to_lowercase())
                || ((!case_only || count > 1) && exists(&dst)?)
            {
                if count == 1
                    && let Ok(existing) = entry(&original)
                {
                    conflicts.push((steps.len(), existing));
                }
                if matches!(kind.as_str(), "mkdir" | "file")
                    || (kind == "rename" && e.path == d)
                    || undo.as_ref().is_some_and(|p| !p.archive_copy)
                {
                    error = "Ім’я зайняте • Already exists".into();
                    break;
                }
                let suffix = suffixes.entry((d.to_lowercase(), e.dir)).or_insert(1);
                *suffix += 1;
                count = *suffix;
                dst = next_name(&original, count, e.dir)?;
            }
            used.insert(string(&dst)?.to_lowercase());
            steps.push(Step {
                source: e.clone(),
                dest: string(&dst)?,
                conflict: count > 1,
                error,
            });
            if kind == "zip" {
                break;
            }
        }
        let plan = Plan {
            id: self.serial.fetch_add(1, Ordering::Relaxed) + 1,
            action: kind,
            steps,
        };
        *self.pending.lock().unwrap() = Some(Pending {
            plan: plan.clone(),
            ids,
            files,
            conflicts,
            undo_group: undo.map(|p| p.group),
        });
        Ok(plan)
    }
    fn perform(
        &self,
        db: &Db,
        pending: &Pending,
        step: &Step,
        batch: Option<undo::Batch>,
    ) -> Result<()> {
        let kind = pending.plan.action.as_str();
        let e = &step.source;
        let dest = check_dest(&step.dest)?;
        let parent = dest.parent().context("Root")?;
        if !matches!(kind, "file" | "mkdir") {
            validate(e, &pending.ids)?
        }
        let src = Path::new(&e.path);
        let case_only = matches!(kind, "rename" | "undo")
            && e.path.to_lowercase() == step.dest.to_lowercase()
            && e.path != step.dest;
        if !case_only {
            ensure!(!exists(&dest)?, "AlreadyExists")
        }
        if !parent.is_dir() && matches!(kind, "copy" | "move" | "undo" | "delete") {
            let root = parent.parent().context("Root")?;
            ensure!(root.is_dir(), "Невідома папка • Missing folder");
            let id = journal(db, "mkdir", "", &string(parent)?)?;
            fs::create_dir(parent)?;
            if kind == "delete" {
                undo::hide_trash(db, parent)?;
            }
            finish(db, id, "OK")?;
        }
        guarded(parent)?;
        ensure!(parent.is_dir(), "Folder");
        if kind == "delete" {
            undo::verify_trash(db, parent)?;
        }
        match kind {
            "mkdir" => fs::create_dir(&dest)?,
            "file" => {
                fs::File::create_new(&dest)?.sync_all()?;
            }
            "move" | "delete" | "rename" | "undo" => {
                validate(e, &pending.ids)?;
                let batch = batch.context("Missing undo batch")?;
                let original = &pending.ids[&e.path];
                if matches!(kind, "move" | "undo") && cross::different(src, &dest)? {
                    self.move_across(db, step, original, Some(batch))?;
                } else {
                    move_new(src, &dest).context("Переміщення не виконано • Move failed")?;
                    rename::finish_move(db, step, original, batch)?;
                }
                if let Some(folder) = src.parent().filter(|folder| undo::is_trash(folder)) {
                    // Cleanup is optional: other archived files may still be present.
                    let _ = undo::clean_trash(db, folder);
                }
            }
            "zip" | "extract" => {
                ensure!(available(parent)? >= e.size.unwrap_or_default(), "DiskFull");
                let temp = temp_path(&dest);
                let id = journal(db, "stage", &e.path, &string(&temp)?)?;
                match kind {
                    "zip" => {
                        for f in &pending.files {
                            validate(f, &pending.ids)?
                        }
                        archive::pack(&pending.files, &temp, &self.stop)?
                    }
                    _ => archive::unpack(src, &temp, &self.stop)?,
                }
                validate(e, &pending.ids)?;
                ensure!(!self.stop.load(Ordering::Relaxed), "Stopped");
                guarded(parent)?;
                move_new(&temp, &dest)?;
                finish(db, id, "OK")?;
            }
            _ => bail!("Action"),
        }
        Ok(())
    }
    fn execute(&self, db: &Db, id: u32, skip: Vec<usize>) -> Result<Plan> {
        let pending = self
            .pending
            .lock()
            .unwrap()
            .take_if(|p| p.plan.id == id)
            .context("StalePlan")?;
        if pending.plan.action == "copy" {
            return self.enqueue(db, pending, skip);
        }
        let _lock = self
            .writer
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Busy"))?;
        self.stop.store(false, Ordering::Relaxed);
        let mut result = Plan {
            id,
            action: pending.plan.action.clone(),
            steps: vec![],
        };
        let batch = undo::begin(db, &pending)?;
        let skipped: HashSet<_> = skip.into_iter().collect();
        if matches!(pending.plan.action.as_str(), "rename" | "undo")
            && pending.plan.steps.iter().enumerate().any(|(i, s)| {
                !skipped.contains(&i) && s.error.is_empty() && pending.ids.contains_key(&s.dest)
            })
        {
            return self.rename_batch(db, &pending, &skipped, batch.context("Missing undo batch")?);
        }
        for (i, step) in pending.plan.steps.iter().enumerate() {
            if skipped.contains(&i) {
                continue;
            }
            let mut s = step.clone();
            *self.progress.lock().unwrap() = format!(
                "{}/{} · {} → {}",
                i + 1,
                pending.plan.steps.len(),
                step.source.name,
                step.dest
            );
            if self.stop.load(Ordering::Relaxed) {
                s.error = "Зупинено • Cancelled".into()
            }
            if s.error.is_empty() {
                let jid = journal(db, &result.action, &s.source.path, &s.dest)?;
                if let Err(e) = self.perform(db, &pending, &s, batch) {
                    s.error = format!("{e:#}");
                }
                finish(db, jid, if s.error.is_empty() { "OK" } else { &s.error })?;
            }
            result.steps.push(s)
        }
        Ok(result)
    }
    pub fn process(&self, r: Request, db: &Db) -> Result<Value> {
        Ok(match r {
            Request::Flow(options) => self.flow(db, options)?,
            Request::Clipboard(v, b) => {
                clipboard(Some((v, b)))?;
                Value::Null
            }
            Request::Paste => json!(clipboard(None)?),
            Request::Duplicates(v) => json!(analysis::duplicates(v)?),
            Request::Compare(a, b) => json!(analysis::compare(&a, &b)?),
            Request::Plan(k, v, d) => {
                ensure!(k != "undo", "Action");
                json!(self.plan(k, v, d)?)
            }
            Request::Conflicts(id) => {
                let plans = self.pending.lock().unwrap();
                let pending = plans
                    .as_ref()
                    .filter(|p| p.plan.id == id)
                    .context("StalePlan")?;
                json!(pending.conflicts)
            }
            Request::Undo => json!(self.undo_plan(db)?),
            Request::Run(id, skip) => json!(self.execute(db, id, skip)?),
            Request::Stop => {
                self.stop.store(true, Ordering::Relaxed);
                Value::Null
            }
            Request::Progress => json!(self.progress.lock().unwrap().clone()),
            Request::Recovery => json!(db.lock().unwrap().as_ref().unwrap().query_row(
                "SELECT count(*) FROM journal WHERE state LIKE '%Pending'",
                [],
                |r| r.get::<_, i64>(0)
            )?),
            Request::Journal => {
                let g = db.lock().unwrap();
                let mut stmt = g.as_ref().unwrap().prepare(
                    "SELECT coalesce(event_time.at||'  ','')||action,source,dest,state FROM journal LEFT JOIN event_time USING(id) ORDER BY id DESC LIMIT 500",
                )?;
                let list = stmt
                    .query_map([], |r| {
                        Ok(format!(
                            "{} · {}\n{} → {}",
                            r.get::<_, String>(0)?,
                            r.get::<_, String>(3)?,
                            r.get::<_, String>(1)?,
                            r.get::<_, String>(2)?
                        ))
                    })?
                    .collect::<rusqlite::Result<Vec<_>>>()?;
                json!(if list.is_empty() {
                    "—".into()
                } else {
                    list.join("\n\n")
                })
            }
            _ => bail!("Unsupported"),
        })
    }
}

#[cfg(test)]
#[path = "../../tests/operations.rs"]
mod tests;
