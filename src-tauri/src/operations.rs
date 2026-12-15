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
    serial: AtomicU32,
    pending: Mutex<Option<Pending>>,
    undo: Mutex<Vec<(Step, String)>>,
    progress: Mutex<String>,
    pub(crate) writer: Mutex<()>,
    stop: AtomicBool,
}
struct Pending {
    plan: Plan,
    ids: HashMap<String, String>,
    files: Vec<Entry>,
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
    dst.with_file_name(format!(
        ".viter-{}-{}.partial",
        std::process::id(),
        std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .unwrap_or_default()
            .as_nanos()
    ))
}
fn copy(src: &Path, temp: &Path, stop: &AtomicBool) -> Result<()> {
    let e = entry(src)?;
    ensure!(e.local(), "Offline");
    if e.dir {
        fs::create_dir(temp)?;
        for d in fs::read_dir(src)? {
            ensure!(!stop.load(Ordering::Relaxed), "Stopped");
            let child = d?;
            let dst = temp.join(child.file_name());
            guarded(&dst)?;
            copy(&child.path(), &dst, stop)?
        }
    } else {
        copy_new(src, temp)?;
        ensure!(
            analysis::hash(src)? == analysis::hash(temp)?,
            "Hash mismatch"
        );
    }
    ensure!(entry(src)?.version == e.version, "StalePlan");
    Ok(())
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
    fn plan(&self, kind: String, mut files: Vec<Entry>, dests: Vec<String>) -> Result<Plan> {
        ensure!(
            matches!(
                kind.as_str(),
                "move" | "copy" | "rename" | "mkdir" | "file" | "zip" | "extract" | "undo"
            ),
            "Unsupported"
        );
        ensure!(
            !files.is_empty() && files.len() == dests.len() && files.len() <= 100000,
            "Selection"
        );
        let mut ids = HashMap::new();
        if !matches!(kind.as_str(), "mkdir" | "file") {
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
                ensure!(
                    ids.insert(e.path.clone(), identity(&p)?).is_none(),
                    "Duplicate source"
                );
                *e = actual;
            }
            for d in files.iter().filter(|e| e.dir) {
                ensure!(
                    !files
                        .iter()
                        .any(|e| e.path != d.path && Path::new(&e.path).starts_with(&d.path)),
                    "Overlapping sources"
                )
            }
        }
        let mut used = HashSet::new();
        let mut steps = Vec::new();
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
            if kind == "move" && Path::new(&e.path).components().next() != dst.components().next() {
                error = "Між дисками доступне копіювання • Copy between drives".into()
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
            while (!case_only && exists(&dst)?) || used.contains(&string(&dst)?.to_lowercase()) {
                if matches!(kind.as_str(), "undo" | "rename" | "mkdir" | "file") {
                    error = "Ім’я зайняте • Already exists".into();
                    break;
                }
                count += 1;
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
        });
        Ok(plan)
    }
    fn perform(&self, db: &Db, pending: &Pending, step: &Step) -> Result<Option<Step>> {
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
        if !parent.is_dir() && matches!(kind, "copy" | "move") {
            let root = parent.parent().context("Root")?;
            ensure!(root.is_dir(), "Невідома папка • Missing folder");
            let id = journal(db, "mkdir", "", &string(parent)?)?;
            fs::create_dir(parent)?;
            finish(db, id, "OK")?;
        }
        guarded(parent)?;
        ensure!(parent.is_dir(), "Folder");
        match kind {
            "mkdir" => fs::create_dir(&dest)?,
            "file" => {
                fs::File::create_new(&dest)?.sync_all()?;
            }
            "move" | "rename" | "undo" => {
                validate(e, &pending.ids)?;
                move_new(src,&dest).context("Переміщення не виконано. Для іншого диска скористайтесь копіюванням • Move failed")?;
                let moved = entry(&dest)?;
                ensure!(
                    identity(&dest)? == pending.ids[&e.path],
                    "Check destination"
                );
                let guard = db.lock().unwrap();
                let c = guard.as_ref().unwrap();
                c.execute(
                    "UPDATE OR REPLACE tags SET path=? WHERE path=? AND object=?",
                    params![step.dest, e.path, pending.ids[&e.path]],
                )?;
                c.execute("DELETE FROM catalog.files WHERE path=?", [&e.path])?;
                return Ok(Some(Step {
                    source: moved,
                    dest: e.path.clone(),
                    ..Default::default()
                }));
            }
            "copy" | "zip" | "extract" => {
                ensure!(available(parent)? >= e.size.unwrap_or_default(), "DiskFull");
                let temp = temp_path(&dest);
                let id = journal(db, "stage", &e.path, &string(&temp)?)?;
                match kind {
                    "copy" => copy(src, &temp, &self.stop)?,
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
        Ok(None)
    }
    fn execute(&self, db: &Db, id: u32, skip: Vec<usize>) -> Result<Plan> {
        let _lock = self
            .writer
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Busy"))?;
        let mut pending = self
            .pending
            .lock()
            .unwrap()
            .take_if(|p| p.plan.id == id)
            .context("StalePlan")?;
        self.stop.store(false, Ordering::Relaxed);
        let mut result = Plan {
            id,
            action: pending.plan.action.clone(),
            steps: vec![],
        };
        let mut undo = vec![];
        let skipped: HashSet<_> = skip.into_iter().collect();
        let mut originals = HashMap::new();
        // Resolve overlapping names in two phases. Excluded inputs are never staged.
        if matches!(pending.plan.action.as_str(), "rename" | "undo") {
            let selected: Vec<_> = pending
                .plan
                .steps
                .iter()
                .enumerate()
                .filter(|(i, s)| !skipped.contains(i) && s.error.is_empty())
                .map(|(i, s)| (i, s.clone()))
                .collect();
            let overlap = selected
                .iter()
                .any(|(_, s)| pending.ids.contains_key(&s.dest));
            if overlap {
                let sources: HashSet<_> = selected
                    .iter()
                    .map(|(_, s)| s.source.path.as_str())
                    .collect();
                for (_, s) in &selected {
                    validate(&s.source, &pending.ids)?;
                    ensure!(
                        !exists(path(&s.dest)?)? || sources.contains(s.dest.as_str()),
                        "Excluded or occupied destination"
                    )
                }
                for (i, s) in &selected {
                    let mut stage = s.clone();
                    stage.dest = string(&temp_path(path(&s.source.path)?))?;
                    let jid = journal(db, "rename-stage", &stage.source.path, &stage.dest)?;
                    let temporary = self
                        .perform(db, &pending, &stage)
                        .context("Перевірте журнал • Check journal")?
                        .context("Stage")?
                        .source;
                    pending
                        .ids
                        .insert(temporary.path.clone(), pending.ids[&s.source.path].clone());
                    originals.insert(*i, s.source.clone());
                    pending.plan.steps[*i].source = temporary;
                    finish(db, jid, "OK")?;
                }
            }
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
                match self.perform(db, &pending, &s) {
                    Ok(Some(mut reverse)) => {
                        let object = pending.ids[&s.source.path].clone();
                        if let Some(original) = originals.get(&i) {
                            reverse.dest = original.path.clone();
                            s.source = original.clone()
                        }
                        undo.push((reverse, object))
                    }
                    Ok(None) => (),
                    Err(e) => s.error = format!("{e:#}"),
                }
                finish(db, jid, if s.error.is_empty() { "OK" } else { &s.error })?;
            }
            result.steps.push(s)
        }
        if !undo.is_empty() {
            *self.undo.lock().unwrap() = if result.action == "undo" {
                vec![]
            } else {
                undo
            }
        }
        Ok(result)
    }
    pub fn process(&self, r: Request, db: &Db) -> Result<Value> {
        Ok(match r {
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
            Request::Undo => {
                let v = self.undo.lock().unwrap().clone();
                ensure!(!v.is_empty(), "Немає безпечної дії • Nothing to undo");
                for (step, id) in &v {
                    ensure!(&identity(path(&step.source.path)?)? == id, "StalePlan")
                }
                json!(self.plan(
                    "undo".into(),
                    v.iter().map(|(s, _)| s.source.clone()).collect(),
                    v.iter().map(|(s, _)| s.dest.clone()).collect()
                )?)
            }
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
                    "SELECT action,source,dest,state FROM journal ORDER BY id DESC LIMIT 500",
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
