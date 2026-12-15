use crate::{platform::*, search::Search};
use anyhow::{Result, ensure};
use contracts::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    path::Path,
    sync::atomic::{AtomicU32, Ordering},
};
pub fn database(root: &Path) -> Result<Connection> {
    std::fs::create_dir_all(root)?;
    let db = Connection::open(root.join("viter.db"))?;
    db.busy_timeout(std::time::Duration::from_secs(5))?;
    db.execute_batch("PRAGMA journal_mode=WAL; PRAGMA synchronous=FULL;
 CREATE TABLE IF NOT EXISTS prefs(k TEXT PRIMARY KEY,v TEXT);
 CREATE TABLE IF NOT EXISTS tags(path TEXT PRIMARY KEY,object TEXT,labels TEXT);
 CREATE TABLE IF NOT EXISTS journal(id INTEGER PRIMARY KEY,action TEXT,source TEXT,dest TEXT,state TEXT);
 PRAGMA user_version=1;")?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS transfers(id INTEGER PRIMARY KEY AUTOINCREMENT, step TEXT NOT NULL, object TEXT NOT NULL, temp TEXT NOT NULL, temp_id TEXT DEFAULT '', error TEXT DEFAULT '',owner INTEGER DEFAULT 0);
    CREATE TABLE IF NOT EXISTS event_time(id INTEGER PRIMARY KEY, at TEXT);
    CREATE TRIGGER IF NOT EXISTS timestamp_journal AFTER INSERT ON journal BEGIN INSERT OR REPLACE INTO event_time VALUES(new.id,datetime('now','localtime')); END;")?;
    {
        let mut stmt = db.prepare("SELECT DISTINCT owner FROM transfers WHERE owner!=0")?;
        let owners = stmt
            .query_map([], |r| r.get::<_, u32>(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        for pid in owners {
            use windows::Win32::{
                Foundation::{CloseHandle, ERROR_INVALID_PARAMETER},
                System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
            };
            // SAFETY: query-only process handle, closed on success. Leave inaccessible processes alone.
            match unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) } {
                Ok(h) => {
                    let _ = unsafe { CloseHandle(h) };
                }
                Err(e) if e.code() == ERROR_INVALID_PARAMETER.to_hresult() => {
                    db.execute(
                        "UPDATE transfers SET owner=0,error='Interrupted' WHERE owner=?",
                        [pid],
                    )?;
                }
                _ => (),
            }
        }
    }
    db.execute(
        "ATTACH DATABASE ? AS catalog",
        [string(&root.join("index.db"))?],
    )?;
    db.execute_batch("CREATE TABLE IF NOT EXISTS catalog.files(path TEXT PRIMARY KEY,data TEXT); CREATE VIRTUAL TABLE IF NOT EXISTS catalog.names USING fts5(name, tokenize=\x27trigram\x27); CREATE TRIGGER IF NOT EXISTS catalog.forget AFTER DELETE ON files BEGIN DELETE FROM names WHERE rowid=old.rowid;END;")?;
    Ok(db)
}
pub fn tag(db: &Connection, e: &Entry, labels: &str) -> Result<()> {
    let p = path(&e.path)?;
    ensure!(entry(p)?.version == e.version, "Stale");
    if labels.trim().is_empty() {
        db.execute(
            "DELETE FROM tags WHERE path=? AND object=?",
            params![e.path, identity(p)?],
        )?;
        return Ok(());
    }
    db.execute(
        "INSERT OR REPLACE INTO tags VALUES(?,?,?)",
        params![e.path, identity(p)?, labels],
    )?;
    Ok(())
}
fn walk(root: &Path, deep: bool) -> walkdir::IntoIter {
    walkdir::WalkDir::new(root)
        .follow_links(false)
        .follow_root_links(false)
        .min_depth(1)
        .max_depth(if deep { usize::MAX } else { 1 })
        .into_iter()
}
pub fn index(db: &mut Connection, s: &str) -> Result<usize> {
    let root = path(s)?;
    ensure!(root.is_dir(), "Folder");
    let tx = db.transaction()?;
    let prefix = format!("{}\\", s.trim_end_matches('\\'));
    tx.execute(
        "DELETE FROM catalog.files WHERE substr(path,1,length(?1))=?1",
        [prefix],
    )?;
    let mut n = 0;
    let mut it = walk(root, true);
    while let Some(x) = it.next() {
        let d = x?;
        let p = d.path();
        let e = from_metadata(p, d.metadata()?)?;
        if !e.local()
            || e.attr & 6 != 0
            || matches!(
                e.name.to_lowercase().as_str(),
                ".git"
                    | ".ssh"
                    | ".env"
                    | "node_modules"
                    | "target"
                    | "cache"
                    | "build"
                    | "dist"
                    | "secrets"
            )
        {
            if e.dir {
                it.skip_current_dir()
            }
            continue;
        }
        let id:i64=tx.query_row("INSERT INTO catalog.files VALUES(?,?) ON CONFLICT(path) DO UPDATE SET data=excluded.data RETURNING rowid",params![e.path,serde_json::to_string(&e)?],|r|r.get(0))?;
        tx.execute(
            "INSERT OR REPLACE INTO catalog.names(rowid,name) VALUES(?,?)",
            params![id, crate::search::fold(&e.name)],
        )?;
        n += 1;
    }
    tx.commit()?;
    Ok(n)
}
pub fn list(db: &Connection, q: Query, latest: &AtomicU32) -> Result<Listing> {
    let search = Search::parse(&q.text, chrono::Local::now().date_naive())?;
    let mut tags = HashMap::new();
    let mut statement = db.prepare("SELECT path,object,labels FROM tags")?;
    for row in statement.query_map([], |r| {
        Ok((
            r.get::<_, String>(0)?,
            (r.get::<_, String>(1)?, r.get::<_, String>(2)?),
        ))
    })? {
        let (k, v) = row?;
        tags.insert(k, v);
    }
    let mut items = Vec::new();
    let mut omitted = 0;
    let mut add = |mut e: Entry| {
        if (!q.hidden && e.attr & 2 != 0) || (!q.system && e.attr & 4 != 0) {
            return;
        }
        if let Some((id, t)) = tags.get(&e.path)
            && identity(Path::new(&e.path)).ok().as_ref() == Some(id)
        {
            e.tags = t.clone()
        }
        if (q.path != "@tags" || !e.tags.is_empty()) && search.matches(&e) {
            items.push(e)
        }
    };
    if q.scope == 2 && search.root.is_none() {
        let term = search.trigram();
        let mut stmt=db.prepare(if term.is_some(){"SELECT data FROM catalog.files WHERE rowid IN (SELECT rowid FROM catalog.names WHERE names MATCH ?1)"}else{"SELECT data FROM catalog.files WHERE ?1 IS NULL"})?;
        for row in stmt.query_map([term], |r| r.get::<_, String>(0))? {
            ensure!(latest.load(Ordering::Relaxed) == q.id, "Cancelled");
            add(serde_json::from_str(&row?)?)
        }
    } else if q.path.starts_with('@') && search.root.is_none() {
        let values = if q.path == "@tags" {
            tags.keys().cloned().collect::<Vec<_>>()
        } else {
            let data = db
                .query_row("SELECT v FROM prefs WHERE k=?", [&q.path], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
                .unwrap_or("[]".into());
            serde_json::from_str(&data)?
        };
        for p in values {
            if let Ok(e) = entry(path(&p)?) {
                add(e)
            } else {
                omitted += 1
            }
        }
    } else {
        let root = path(search.root.as_deref().unwrap_or(&q.path))?;
        std::fs::read_dir(root)?;
        let mut it = walk(root, q.scope == 1 || search.root.is_some());
        while let Some(x) = it.next() {
            ensure!(latest.load(Ordering::Relaxed) == q.id, "Cancelled");
            if let Some(e) = x
                .ok()
                .and_then(|d| from_metadata(d.path(), d.metadata().ok()?).ok())
            {
                if e.dir
                    && (!e.local()
                        || (!q.hidden && e.attr & 2 != 0)
                        || (!q.system && e.attr & 4 != 0))
                {
                    it.skip_current_dir()
                }
                add(e)
            } else {
                omitted += 1
            }
        }
    }
    items.sort_by_cached_key(|e| {
        (
            q.folders && !e.dir,
            if q.sort == 0 { search.rank(e) } else { 0 },
            Key {
                index: q.sort,
                desc: q.reverse,
                name: e.name.to_lowercase(),
                date: e.modified.clone(),
                size: e.size,
                ext: e.ext.clone(),
                path: e.path.clone(),
                tags: e.tags.clone(),
            },
        )
    });
    let mut siblings = vec![];
    if q.columns
        && !q.path.starts_with('@')
        && let Some(parent) = Path::new(&q.path).parent()
        && let Ok(iter) = std::fs::read_dir(parent)
    {
        for child in iter.flatten().take(2000) {
            if let Ok(metadata) = child.metadata()
                && metadata.is_dir()
                && let Ok(folder) = from_metadata(&child.path(), metadata)
                && (q.hidden || folder.attr & 2 == 0)
                && (q.system || folder.attr & 4 == 0)
            {
                siblings.push(folder.path)
            }
        }
        siblings.sort_by(|a, b| natord::compare(a, b));
    }
    Ok(Listing {
        siblings,
        total: items.len(),
        items,
        omitted,
        filters: search.chips,
        id: q.id,
    })
}
#[derive(Eq, PartialEq)]
struct Key {
    index: u8,
    desc: bool,
    name: String,
    date: String,
    size: Option<u64>,
    ext: String,
    path: String,
    tags: String,
}
impl Ord for Key {
    fn cmp(&self, b: &Self) -> std::cmp::Ordering {
        let c = match self.index {
            2 => self.date.cmp(&b.date),
            3 => self.ext.cmp(&b.ext),
            4 => self.size.cmp(&b.size),
            5 => self.tags.cmp(&b.tags),
            6 => Path::new(&self.path)
                .parent()
                .cmp(&Path::new(&b.path).parent()),
            _ => std::cmp::Ordering::Equal,
        }
        .then_with(|| natord::compare(&self.name, &b.name))
        .then_with(|| self.path.cmp(&b.path));
        if self.desc { c.reverse() } else { c }
    }
}
impl PartialOrd for Key {
    fn partial_cmp(&self, b: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(b))
    }
}
