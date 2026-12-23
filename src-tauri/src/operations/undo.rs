//! Persistent, grouped reversals. A preview never consumes an entry. The row is
//! removed only after the corresponding file has actually been restored.
use super::*;
use rusqlite::OptionalExtension;
use windows::{
    Win32::Storage::FileSystem::{FILE_ATTRIBUTE_HIDDEN, SetFileAttributesW},
    core::HSTRING,
};

const TRASH: &str = ".Viter Trash";

pub(super) fn is_trash(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case(TRASH))
}

pub(super) fn in_trash(p: &Path) -> bool {
    p.ancestors().any(is_trash)
}

pub(super) fn trash_destination(source: &str) -> Result<String> {
    let p = check_dest(source)?;
    ensure!(
        !source.starts_with(r"\\") && !in_trash(&p),
        "Виберіть локальний об’єкт поза кошиком • Select a local item outside Trash"
    );
    let parent = p.parent().context("Volume root")?;
    // A sibling folder stays on the source volume and inherits the same parent
    // permissions. Never move private files to a publicly writable volume root.
    let trash = guarded(&parent.join(TRASH))?;
    ensure!(
        !exists(&trash)? || (trash.is_dir() && entry(&trash)?.attr & FILE_ATTRIBUTE_HIDDEN.0 != 0),
        "Viter Trash is blocked"
    );
    string(&trash.join(p.file_name().context("Name")?))
}

pub(super) fn hide_trash(db: &Db, parent: &Path) -> Result<()> {
    ensure!(is_trash(parent), "Viter Trash");
    guarded(parent)?;
    // SAFETY: this is the directory just created by Viter. The NUL-terminated
    // string remains live during the call and no file contents are modified.
    unsafe { SetFileAttributesW(&HSTRING::from(parent.as_os_str()), FILE_ATTRIBUTE_HIDDEN)? };
    let object = identity(parent)?;
    db.lock().unwrap().as_ref().unwrap().execute(
        "INSERT OR REPLACE INTO trash_folders(object) VALUES(?)",
        [object],
    )?;
    Ok(())
}

pub(super) fn verify_trash(db: &Db, parent: &Path) -> Result<String> {
    ensure!(is_trash(parent), "Viter Trash");
    guarded(parent)?;
    let object = identity(parent)?;
    let known = db.lock().unwrap().as_ref().unwrap().query_row(
        "SELECT EXISTS(SELECT 1 FROM trash_folders WHERE object=?)",
        [&object],
        |r| r.get::<_, bool>(0),
    )?;
    ensure!(known, "Ім’я кошика вже зайняте • Unrecognized trash folder");
    Ok(object)
}

// An empty managed folder must not prevent its parent being moved to another
// volume. Never recurse nor remove a folder created by another application.
pub(super) fn clean_trash(db: &Db, parent: &Path) -> Result<()> {
    let object = verify_trash(db, parent)?;
    fs::remove_dir(parent)?;
    db.lock()
        .unwrap()
        .as_ref()
        .unwrap()
        .execute("DELETE FROM trash_folders WHERE object=?", [object])?;
    Ok(())
}

fn schema(c: &Connection) -> Result<()> {
    c.execute_batch(
        "CREATE TABLE IF NOT EXISTS trash_folders(object TEXT PRIMARY KEY);
         CREATE TABLE IF NOT EXISTS undo_sequence(key INTEGER PRIMARY KEY, counter INTEGER NOT NULL);
         CREATE TABLE IF NOT EXISTS undo_files(
            batch INTEGER NOT NULL, path TEXT NOT NULL, dest TEXT NOT NULL,
            object TEXT NOT NULL, version TEXT NOT NULL,
            previous_object TEXT, previous_version TEXT,
            PRIMARY KEY(batch,path)
         );",
    )?;
    Ok(())
}

fn latest(c: &Connection) -> Result<i64> {
    c.query_row("SELECT MAX(batch) FROM undo_files", [], |r| {
        r.get::<_, Option<i64>>(0)
    })?
    .context("Немає безпечної дії • Nothing to undo")
}

pub(super) struct Preview {
    pub group: i64,
    pub ids: HashMap<String, String>,
    pub archive_copy: bool,
}

#[derive(Clone, Copy)]
pub(super) enum Batch {
    Add(i64),
    Restore(i64),
}

fn allocate_group(c: &Connection) -> Result<i64> {
    Ok(c.query_row(
        "INSERT INTO undo_sequence(key,counter) VALUES(1,1)
        ON CONFLICT(key) DO UPDATE SET counter=counter+1 RETURNING counter",
        [],
        |r| r.get(0),
    )?)
}

impl Batch {
    pub(super) fn record(
        &self,
        c: &Connection,
        before: &Entry,
        old_id: &str,
        after: &Entry,
        new_id: &str,
    ) -> Result<()> {
        match self {
            Self::Add(group) => {
                c.execute(
                    "INSERT INTO undo_files(batch,path,dest,object,version,previous_object,previous_version)
                     VALUES(?,?,?,?,?,?,?)",
                    params![group, after.path, before.path, new_id, after.version, old_id, before.version],
                )?;
            }
            Self::Restore(group) => {
                // Reversing a cross-volume move creates a fresh Windows file ID.
                // Rebind only a predecessor that described the very same object.
                let previous: Option<(String, String)> = c
                    .query_row(
                        "SELECT previous_object,previous_version FROM undo_files
                     WHERE batch=? AND path=? AND previous_object IS NOT NULL",
                        params![group, before.path],
                        |r| Ok((r.get(0)?, r.get(1)?)),
                    )
                    .optional()?;
                ensure!(
                    c.execute(
                        "DELETE FROM undo_files WHERE batch=? AND path=? AND object=? AND version=?",
                        params![group, before.path, old_id, before.version],
                    )? == 1, "StalePlan"
                );
                if let Some((object, version)) = previous
                    && (new_id != object || after.version != version)
                {
                    c.execute(
                        "UPDATE undo_files SET object=?1,version=?2 WHERE rowid=(
                           SELECT rowid FROM undo_files WHERE batch<?3 AND path=?4 AND object=?5 AND version=?6
                           ORDER BY batch DESC LIMIT 1)",
                        params![new_id, after.version, group, after.path, object, version],
                    )?;
                }
            }
        }
        Ok(())
    }
}

pub(super) fn begin(db: &Db, pending: &Pending) -> Result<Option<Batch>> {
    if !matches!(
        pending.plan.action.as_str(),
        "move" | "delete" | "rename" | "undo"
    ) {
        return Ok(None);
    }
    let guard = db.lock().unwrap();
    let c = guard.as_ref().unwrap();
    schema(c)?;
    if let Some(group) = pending.undo_group {
        ensure!(latest(c)? == group, "StalePlan");
        Ok(Some(Batch::Restore(group)))
    } else {
        Ok(Some(Batch::Add(allocate_group(c)?)))
    }
}

pub(super) fn push(db: &Db, copies: &[(Step, String)]) -> Result<()> {
    if copies.is_empty() {
        return Ok(());
    }
    let mut guard = db.lock().unwrap();
    let tx = guard.as_mut().unwrap().transaction()?;
    schema(&tx)?;
    let group = allocate_group(&tx)?;
    for (step, object) in copies {
        tx.execute(
            "INSERT INTO undo_files(batch,path,dest,object,version) VALUES(?,?,?,?,?)",
            params![
                group,
                step.source.path,
                step.dest,
                object,
                step.source.version
            ],
        )?;
    }
    tx.commit()?;
    Ok(())
}

impl Operations {
    pub(super) fn undo_plan(&self, db: &Db) -> Result<Plan> {
        let mut files = vec![];
        let mut dests = vec![];
        let mut ids = HashMap::new();
        let mut archive_copy = true;
        let group = {
            let guard = db.lock().unwrap();
            let c = guard.as_ref().unwrap();
            schema(c)?;
            let group = latest(c)?;
            let mut stmt = c.prepare(
                "SELECT path,dest,object,version,previous_object IS NULL FROM undo_files WHERE batch=? ORDER BY rowid",
            )?;
            let mut rows = stmt.query([group])?;
            while let Some(row) = rows.next()? {
                let path: String = row.get(0)?;
                ids.insert(path.clone(), row.get(2)?);
                files.push(Entry {
                    path,
                    version: row.get(3)?,
                    ..Default::default()
                });
                dests.push(row.get(1)?);
                archive_copy &= row.get::<_, bool>(4)?;
            }
            group
        };
        self.prepare(
            "undo".into(),
            files,
            dests,
            Some(Preview {
                group,
                ids,
                archive_copy,
            }),
        )
    }
}
