//! Background incremental SQLite FTS5 synchronization with optional
//! explicit opt-in document content indexing and EXIF indexing.
use crate::{
    catalog::{bounds, in_trash},
    exif,
    platform::{from_metadata, path},
    preview::document,
    search::{Search, fold, normalize_text},
};
use anyhow::{Result, ensure};
use contracts::{Entry, IndexStatus, IndexedRoot};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::{HashMap, HashSet},
    sync::{
        Arc, Condvar, Mutex,
        atomic::{AtomicBool, Ordering},
    },
    time::Duration,
};

const MAX_CONTENT_BYTES: usize = 512 * 1024;
const SYNC_INTERVAL: Duration = Duration::from_secs(30);

pub fn ensure_schema(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog.roots(
            path TEXT PRIMARY KEY,
            include_content INTEGER NOT NULL DEFAULT 0,
            updated_at TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS catalog.file_meta(
            path TEXT PRIMARY KEY,
            version TEXT NOT NULL,
            root TEXT NOT NULL DEFAULT ''
        );
        CREATE TABLE IF NOT EXISTS catalog.contents(
            path TEXT PRIMARY KEY,
            version TEXT NOT NULL,
            body TEXT NOT NULL
        );
        CREATE VIRTUAL TABLE IF NOT EXISTS catalog.contents_fts USING fts5(body, tokenize='trigram');
        CREATE TABLE IF NOT EXISTS catalog.exif(
            path TEXT PRIMARY KEY,
            version TEXT NOT NULL,
            data TEXT NOT NULL
        );
        CREATE TRIGGER IF NOT EXISTS catalog.forget_meta AFTER DELETE ON files BEGIN
            DELETE FROM file_meta WHERE path=old.path;
            DELETE FROM contents WHERE path=old.path;
            DELETE FROM exif WHERE path=old.path;
        END;
        CREATE TRIGGER IF NOT EXISTS catalog.forget_content AFTER DELETE ON contents BEGIN
            DELETE FROM contents_fts WHERE rowid=old.rowid;
        END;",
    )?;
    Ok(())
}

fn skipped_dir_or_file(e: &Entry) -> bool {
    !e.local()
        || e.attr & 6 != 0
        || matches!(
            e.name.to_lowercase().as_str(),
            ".git"
                | ".viter trash"
                | ".ssh"
                | ".env"
                | "node_modules"
                | "target"
                | "cache"
                | "build"
                | "dist"
                | "secrets"
        )
}

pub fn set_root(db: &mut Connection, s: &str, content: bool) -> Result<IndexedRoot> {
    let root = path(s)?;
    ensure!(root.is_dir() && !in_trash(s), "Folder");
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    db.execute(
        "INSERT INTO catalog.roots(path, include_content, updated_at) VALUES(?,?,?)
         ON CONFLICT(path) DO UPDATE SET include_content=excluded.include_content",
        params![s, i64::from(content), now],
    )?;
    if !content {
        // Consent revoked: purge stored document bodies immediately.
        let b = bounds(s);
        db.execute(
            "DELETE FROM catalog.contents WHERE path>=? AND path<?",
            [&b[0], &b[1]],
        )?;
    }
    root_info(db, s)
}

pub fn remove_root(db: &mut Connection, s: &str) -> Result<usize> {
    let b = bounds(s);
    let tx = db.transaction()?;
    let removed = tx.execute(
        "DELETE FROM catalog.files WHERE path>=? AND path<?",
        [&b[0], &b[1]],
    )?;
    tx.execute(
        "DELETE FROM catalog.contents WHERE path>=? AND path<?",
        [&b[0], &b[1]],
    )?;
    tx.execute(
        "DELETE FROM catalog.exif WHERE path>=? AND path<?",
        [&b[0], &b[1]],
    )?;
    tx.execute(
        "DELETE FROM catalog.file_meta WHERE path>=? AND path<?",
        [&b[0], &b[1]],
    )?;
    tx.execute("DELETE FROM catalog.roots WHERE path=?", [s])?;
    tx.commit()?;
    Ok(removed)
}

fn root_info(db: &Connection, s: &str) -> Result<IndexedRoot> {
    let b = bounds(s);
    let (content, updated_at): (i64, String) = db
        .query_row(
            "SELECT include_content, updated_at FROM catalog.roots WHERE path=?",
            [s],
            |r| Ok((r.get(0)?, r.get(1)?)),
        )
        .optional()?
        .unwrap_or((0, String::new()));
    let files: usize = db.query_row(
        "SELECT count(*) FROM catalog.files WHERE path>=? AND path<?",
        [&b[0], &b[1]],
        |r| r.get::<_, i64>(0).map(|v| v.max(0) as usize),
    )?;
    let contents: usize = db.query_row(
        "SELECT count(*) FROM catalog.contents WHERE path>=? AND path<?",
        [&b[0], &b[1]],
        |r| r.get::<_, i64>(0).map(|v| v.max(0) as usize),
    )?;
    Ok(IndexedRoot {
        path: s.to_owned(),
        content: content != 0,
        files,
        contents,
        updated_at,
    })
}

pub fn status(
    db: &Connection,
    running: bool,
    paused: bool,
    last_sync: &str,
    last_error: &str,
) -> Result<IndexStatus> {
    let mut stmt = db.prepare("SELECT path FROM catalog.roots ORDER BY path")?;
    let paths = stmt
        .query_map([], |r| r.get::<_, String>(0))?
        .collect::<rusqlite::Result<Vec<_>>>()?;
    drop(stmt);
    let mut roots = Vec::with_capacity(paths.len());
    for p in paths {
        roots.push(root_info(db, &p)?);
    }
    let total_files: usize = db.query_row("SELECT count(*) FROM catalog.files", [], |r| {
        r.get::<_, i64>(0).map(|v| v.max(0) as usize)
    })?;
    let total_contents: usize = db.query_row("SELECT count(*) FROM catalog.contents", [], |r| {
        r.get::<_, i64>(0).map(|v| v.max(0) as usize)
    })?;
    let total_exif: usize = db.query_row("SELECT count(*) FROM catalog.exif", [], |r| {
        r.get::<_, i64>(0).map(|v| v.max(0) as usize)
    })?;
    Ok(IndexStatus {
        roots,
        running,
        paused,
        total_files,
        total_contents,
        total_exif,
        last_sync: last_sync.to_owned(),
        last_error: last_error.to_owned(),
    })
}

fn truncate_utf8(mut s: String, max_bytes: usize) -> String {
    if s.len() <= max_bytes {
        return s;
    }
    let mut end = max_bytes;
    while end > 0 && !s.is_char_boundary(end) {
        end -= 1;
    }
    s.truncate(end);
    s
}

/// Incremental sync for a single root. Reads filesystem & extracts optional
/// content/EXIF without holding the SQLite mutex across I/O.
pub fn sync_root(
    db: &Mutex<Option<Connection>>,
    root_str: &str,
    include_content: bool,
    stop: &AtomicBool,
) -> Result<usize> {
    let root = path(root_str)?;
    ensure!(root.is_dir() && !in_trash(root_str), "Folder");
    let b = bounds(root_str);

    // Snapshot existing versions under this root.
    let (existing, existing_content, existing_exif) = {
        let guard = db.lock().unwrap();
        let conn = guard.as_ref().unwrap();
        let mut versions = HashMap::new();
        {
            let mut stmt = conn
                .prepare("SELECT path, version FROM catalog.file_meta WHERE path>=? AND path<?")?;
            let mut rows = stmt.query([&b[0], &b[1]])?;
            while let Some(r) = rows.next()? {
                versions.insert(r.get::<_, String>(0)?, r.get::<_, String>(1)?);
            }
        }
        let mut contents = HashMap::new();
        if include_content {
            let mut stmt = conn
                .prepare("SELECT path, version FROM catalog.contents WHERE path>=? AND path<?")?;
            let mut rows = stmt.query([&b[0], &b[1]])?;
            while let Some(r) = rows.next()? {
                contents.insert(r.get::<_, String>(0)?, r.get::<_, String>(1)?);
            }
        }
        let mut exif_map = HashMap::new();
        {
            let mut stmt =
                conn.prepare("SELECT path, version FROM catalog.exif WHERE path>=? AND path<?")?;
            let mut rows = stmt.query([&b[0], &b[1]])?;
            while let Some(r) = rows.next()? {
                exif_map.insert(r.get::<_, String>(0)?, r.get::<_, String>(1)?);
            }
        }
        (versions, contents, exif_map)
    };

    let mut seen = HashSet::new();
    let mut upserts: Vec<(Entry, Option<String>, Option<String>)> = Vec::new();
    let mut it = walkdir::WalkDir::new(root)
        .follow_links(false)
        .follow_root_links(false)
        .min_depth(1)
        .into_iter();
    let check = || {
        ensure!(!stop.load(Ordering::Relaxed), "Cancelled");
        Ok(())
    };
    while let Some(x) = it.next() {
        check()?;
        let Ok(d) = x else { continue };
        let Ok(meta) = d.metadata() else { continue };
        let Ok(e) = from_metadata(d.path(), meta) else {
            continue;
        };
        if skipped_dir_or_file(&e) {
            if e.dir {
                it.skip_current_dir();
            }
            continue;
        }
        seen.insert(e.path.clone());
        let meta_changed = existing.get(&e.path) != Some(&e.version);
        let need_content = include_content
            && !e.dir
            && Search::supports_text(&e.ext)
            && existing_content.get(&e.path) != Some(&e.version);
        let need_exif =
            !e.dir && exif::supports(&e.ext) && existing_exif.get(&e.path) != Some(&e.version);

        if !meta_changed && !need_content && !need_exif {
            continue;
        }

        let body = if need_content {
            document::read(&e, &check)
                .ok()
                .map(|raw| truncate_utf8(normalize_text(&raw), MAX_CONTENT_BYTES))
                .filter(|s| !s.is_empty())
        } else {
            None
        };
        let exif_json = if need_exif {
            exif::read_for_entry(&e).and_then(|info| serde_json::to_string(&info).ok())
        } else {
            None
        };
        upserts.push((e, body, exif_json));
    }

    let removed_paths: Vec<String> = existing
        .keys()
        .filter(|p| !seen.contains(*p))
        .cloned()
        .collect();

    check()?;
    let now = chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string();
    let mut guard = db.lock().unwrap();
    let conn = guard.as_mut().unwrap();
    let tx = conn.transaction()?;

    // Clean up entries whose file disappeared on disk.
    for old_path in &removed_paths {
        tx.execute("DELETE FROM catalog.files WHERE path=?", [old_path])?;
    }
    // Also clean any orphaned rows from legacy catalog.files that didn't have file_meta.
    {
        let mut stale_legacy = Vec::new();
        {
            let mut stmt = tx.prepare(
                "SELECT path FROM catalog.files WHERE path>=? AND path<? AND path NOT IN (SELECT path FROM catalog.file_meta)",
            )?;
            let mut rows = stmt.query([&b[0], &b[1]])?;
            while let Some(r) = rows.next()? {
                let p: String = r.get(0)?;
                if !seen.contains(&p) {
                    stale_legacy.push(p);
                }
            }
        }
        for old_path in stale_legacy {
            tx.execute("DELETE FROM catalog.files WHERE path=?", [old_path])?;
        }
    }

    for (e, body, exif_json) in &upserts {
        // Delete existing row so triggers cleanly clear old FTS rowid entries.
        let existing_rowid: Option<i64> = tx
            .query_row(
                "SELECT rowid FROM catalog.files WHERE path=?",
                [&e.path],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(rowid) = existing_rowid {
            tx.execute("DELETE FROM catalog.names WHERE rowid=?", [rowid])?;
        }
        tx.execute(
            "INSERT OR REPLACE INTO catalog.files(path, data) VALUES(?,?)",
            params![e.path, serde_json::to_string(e)?],
        )?;
        let rowid: i64 = tx.query_row(
            "SELECT rowid FROM catalog.files WHERE path=?",
            [&e.path],
            |r| r.get(0),
        )?;
        tx.execute(
            "INSERT INTO catalog.names(rowid, name) VALUES(?,?)",
            params![rowid, fold(&e.name)],
        )?;
        tx.execute(
            "INSERT OR REPLACE INTO catalog.file_meta(path, version, root) VALUES(?,?,?)",
            params![e.path, e.version, root_str],
        )?;

        if include_content
            && !e.dir
            && Search::supports_text(&e.ext)
            && let Some(text) = body
        {
            let old_c: Option<i64> = tx
                .query_row(
                    "SELECT rowid FROM catalog.contents WHERE path=?",
                    [&e.path],
                    |r| r.get(0),
                )
                .optional()?;
            if let Some(cid) = old_c {
                tx.execute("DELETE FROM catalog.contents WHERE rowid=?", [cid])?;
            }
            tx.execute(
                "INSERT INTO catalog.contents(path, version, body) VALUES(?,?,?)",
                params![e.path, e.version, text],
            )?;
            let cid = tx.last_insert_rowid();
            tx.execute(
                "INSERT INTO catalog.contents_fts(rowid, body) VALUES(?,?)",
                params![cid, text],
            )?;
        }
        if let Some(json) = exif_json {
            tx.execute(
                "INSERT OR REPLACE INTO catalog.exif(path, version, data) VALUES(?,?,?)",
                params![e.path, e.version, json],
            )?;
        }
    }

    if !include_content {
        tx.execute(
            "DELETE FROM catalog.contents WHERE path>=? AND path<?",
            [&b[0], &b[1]],
        )?;
    }

    tx.execute(
        "UPDATE catalog.roots SET updated_at=? WHERE path=?",
        params![now, root_str],
    )?;
    tx.commit()?;
    Ok(seen.len())
}

#[derive(Default)]
struct SharedState {
    wake: bool,
    stop: bool,
    running: bool,
    paused: bool,
    last_sync: String,
    last_error: String,
}

#[derive(Clone, Default)]
pub struct Indexer {
    inner: Arc<(Mutex<SharedState>, Condvar, AtomicBool)>,
}

impl Indexer {
    pub fn wake(&self) {
        let (lock, cv, _) = &*self.inner;
        let mut s = lock.lock().unwrap();
        s.wake = true;
        cv.notify_one();
    }

    pub fn stop(&self) {
        let (lock, cv, stop_flag) = &*self.inner;
        stop_flag.store(true, Ordering::Relaxed);
        let mut s = lock.lock().unwrap();
        s.stop = true;
        cv.notify_all();
    }

    pub fn snapshot(&self, db: &Connection) -> Result<IndexStatus> {
        let (lock, _, _) = &*self.inner;
        let s = lock.lock().unwrap();
        status(db, s.running, s.paused, &s.last_sync, &s.last_error)
    }

    pub fn start(&self, db: Arc<Mutex<Option<Connection>>>, private_session: bool) {
        let inner = Arc::clone(&self.inner);
        std::thread::Builder::new()
            .name("viter-indexer".into())
            .spawn(move || {
                let (lock, cv, stop_flag) = &*inner;
                loop {
                    {
                        let mut s = lock.lock().unwrap();
                        s.running = false;
                        s.paused = private_session;
                        if s.stop {
                            return;
                        }
                        if !s.wake {
                            let (guard, _) = cv.wait_timeout(s, SYNC_INTERVAL).unwrap();
                            s = guard;
                        }
                        s.wake = false;
                        if s.stop {
                            return;
                        }
                    }

                    if private_session {
                        continue;
                    }

                    // Respect user's runtime private preference toggle as well.
                    let (roots, is_private) = {
                        let guard = db.lock().unwrap();
                        let Some(conn) = guard.as_ref() else {
                            continue;
                        };
                        let settings: Option<String> = conn
                            .query_row("SELECT v FROM prefs WHERE k='settings'", [], |r| r.get(0))
                            .optional()
                            .unwrap_or(None);
                        let priv_pref = settings
                            .as_deref()
                            .and_then(|raw| serde_json::from_str::<serde_json::Value>(raw).ok())
                            .and_then(|v| v.get("private").and_then(|x| x.as_bool()))
                            .unwrap_or(false);
                        let list = conn
                            .prepare(
                                "SELECT path, include_content FROM catalog.roots ORDER BY path",
                            )
                            .and_then(|mut st| {
                                st.query_map([], |r| {
                                    Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)? != 0))
                                })?
                                .collect::<rusqlite::Result<Vec<_>>>()
                            })
                            .unwrap_or_default();
                        (list, priv_pref)
                    };

                    if is_private {
                        lock.lock().unwrap().paused = true;
                        continue;
                    }
                    if roots.is_empty() {
                        lock.lock().unwrap().paused = false;
                        continue;
                    }

                    {
                        let mut s = lock.lock().unwrap();
                        s.running = true;
                        s.paused = false;
                        s.last_error.clear();
                    }
                    let mut error_msg = String::new();
                    for (root, include_content) in roots {
                        if stop_flag.load(Ordering::Relaxed) {
                            break;
                        }
                        if let Err(e) = sync_root(&db, &root, include_content, stop_flag)
                            && e.to_string() != "Cancelled"
                        {
                            error_msg = format!("{root}: {e}");
                        }
                    }
                    {
                        let mut s = lock.lock().unwrap();
                        s.running = false;
                        s.last_sync = chrono::Local::now().format("%H:%M:%S").to_string();
                        s.last_error = error_msg;
                    }
                }
            })
            .ok();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn incremental_sync_tracks_adds_deletes_and_consent_revocation() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let profile = tmp.path().join("profile");
        let root = tmp.path().join("docs");
        fs::create_dir(&root)?;
        let f1 = root.join("alpha.txt");
        let f2 = root.join("beta.txt");
        fs::write(&f1, "Секретна фраза карпатський вітер")?;
        fs::write(&f2, "Другий файл")?;

        let mut conn = crate::catalog::database(&profile)?;
        let root_str = crate::platform::string(&root)?;
        set_root(&mut conn, &root_str, true)?;
        let db = Mutex::new(Some(conn));
        let stop = AtomicBool::new(false);

        assert_eq!(sync_root(&db, &root_str, true, &stop)?, 2);
        {
            let guard = db.lock().unwrap();
            let c = guard.as_ref().unwrap();
            let st = status(c, false, false, "", "")?;
            assert_eq!(st.total_files, 2);
            assert_eq!(st.total_contents, 2);
            let hits: i64 = c.query_row(
                "SELECT count(*) FROM catalog.contents_fts WHERE contents_fts MATCH ?",
                ["\"карпатський вітер\""],
                |r| r.get(0),
            )?;
            assert_eq!(hits, 1);
        }

        // Delete one file and add another -> sync removes old & adds new.
        fs::remove_file(&f2)?;
        fs::write(root.join("gamma.txt"), "Новий документ")?;
        assert_eq!(sync_root(&db, &root_str, true, &stop)?, 2);
        {
            let guard = db.lock().unwrap();
            let c = guard.as_ref().unwrap();
            let st = status(c, false, false, "", "")?;
            assert_eq!(st.total_files, 2);
            assert_eq!(st.total_contents, 2);
        }

        // Revoking consent clears indexed document bodies immediately.
        {
            let mut guard = db.lock().unwrap();
            set_root(guard.as_mut().unwrap(), &root_str, false)?;
            let st = status(guard.as_ref().unwrap(), false, false, "", "")?;
            assert_eq!(st.total_files, 2);
            assert_eq!(st.total_contents, 0);
        }
        Ok(())
    }
}
