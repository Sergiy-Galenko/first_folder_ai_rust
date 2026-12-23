use crate::{platform::*, search::Search};
use anyhow::{Result, ensure};
use contracts::*;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    collections::HashMap,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU32, Ordering},
    },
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
fn walk(root: &Path) -> walkdir::IntoIter {
    walkdir::WalkDir::new(root)
        .follow_links(false)
        .follow_root_links(false)
        .min_depth(1)
        .into_iter()
}
// The next Unicode scalar after '\' is ']'. This half-open binary range uses
// the path primary key and does not interpret SQL wildcards in directory names.
fn bounds(s: &str) -> [String; 2] {
    let root = s.trim_end_matches('\\');
    [format!("{root}\\"), format!("{root}]")]
}

fn in_trash(s: &str) -> bool {
    s.split('\\')
        .any(|part| part.eq_ignore_ascii_case(".Viter Trash"))
}

pub fn index(db: &mut Connection, s: &str) -> Result<usize> {
    let root = path(s)?;
    ensure!(root.is_dir() && !in_trash(s), "Folder");
    let tx = db.transaction()?;
    tx.execute(
        "DELETE FROM catalog.files WHERE path>=? AND path<?",
        bounds(s),
    )?;
    let mut insert = tx.prepare("INSERT INTO catalog.files(path,data) VALUES(?,?)")?;
    let mut name = tx.prepare("INSERT INTO catalog.names(rowid,name) VALUES(?,?)")?;
    let mut n = 0;
    let mut it = walk(root);
    while let Some(x) = it.next() {
        let d = x?;
        let p = d.path();
        let e = from_metadata(p, d.metadata()?)?;
        if !e.local()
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
        {
            if e.dir {
                it.skip_current_dir()
            }
            continue;
        }
        insert.execute(params![e.path, serde_json::to_string(&e)?])?;
        name.execute(params![
            tx.last_insert_rowid(),
            crate::search::fold(&e.name)
        ])?;
        n += 1;
    }
    drop(name);
    drop(insert);
    tx.commit()?;
    Ok(n)
}
pub fn list_shared(
    db: &Mutex<Option<Connection>>,
    q: Query,
    latest: &AtomicU32,
) -> Result<Listing> {
    let job = {
        let db = db.lock().unwrap();
        ListingJob::read(db.as_ref().unwrap(), q, latest)?
    };
    // The potentially slow directory traversal and sorting must not block
    // other panes, preference writes or the transfer journal.
    job.finish(latest)
}

#[cfg(test)]
pub fn list(db: &Connection, q: Query, latest: &AtomicU32) -> Result<Listing> {
    ListingJob::read(db, q, latest)?.finish(latest)
}

struct ListingJob {
    q: Query,
    search: Search,
    tags: HashMap<String, (String, String)>,
    root: Option<PathBuf>,
    paths: Vec<String>,
    items: Vec<Ranked>,
    omitted: usize,
}

struct Ranked {
    entry: Entry,
    name: String,
    rank: u8,
}

impl ListingJob {
    fn read(db: &Connection, q: Query, latest: &AtomicU32) -> Result<Self> {
        ensure!(latest.load(Ordering::Relaxed) == q.id, "Cancelled");
        let search = Search::parse(&q.text, chrono::Local::now().date_naive())?;
        let root = if let Some(s) = search.root.as_deref() {
            Some(path(s)?.to_owned())
        } else if q.scope == 2 || q.path.starts_with('@') {
            None
        } else {
            Some(path(&q.path)?.to_owned())
        };
        let mut tags = HashMap::new();
        let mut statement = db.prepare(if root.is_some() {
            "SELECT path,object,labels FROM tags WHERE path>=? AND path<?"
        } else {
            "SELECT path,object,labels FROM tags"
        })?;
        let range = root.as_deref().and_then(Path::to_str).map(bounds);
        let mut rows = statement.query(rusqlite::params_from_iter(range.iter().flatten()))?;
        while let Some(row) = rows.next()? {
            ensure!(latest.load(Ordering::Relaxed) == q.id, "Cancelled");
            tags.insert(row.get(0)?, (row.get(1)?, row.get(2)?));
        }
        let mut job = Self {
            q,
            search,
            root,
            tags,
            paths: vec![],
            items: vec![],
            omitted: 0,
        };
        if job.root.is_none() {
            if job.q.scope == 2 {
                let term = job.search.trigram();
                // For content filters the index is a path source only. Read live
                // metadata and document text after releasing the SQLite mutex.
                let content = job.search.needs_text();
                let column = if content { "path" } else { "data" };
                let filter = if term.is_some() {
                    "rowid IN (SELECT rowid FROM catalog.names WHERE names MATCH ?1)"
                } else {
                    "?1 IS NULL"
                };
                let mut stmt = db.prepare(&format!(
                    "SELECT {column} FROM catalog.files WHERE {filter}"
                ))?;
                let mut rows = stmt.query([term])?;
                while let Some(row) = rows.next()? {
                    ensure!(latest.load(Ordering::Relaxed) == job.q.id, "Cancelled");
                    let value = row.get_ref(0)?.as_str()?;
                    if content {
                        if !in_trash(value)
                            && let Some(ext) = Path::new(value).extension().and_then(|s| s.to_str())
                            && Search::supports_text(&ext.to_lowercase())
                        {
                            job.paths.push(value.to_owned());
                        }
                    } else {
                        job.add(serde_json::from_str(value)?, latest);
                    }
                }
            } else if job.q.path == "@tags" {
                job.paths = job.tags.keys().cloned().collect();
            } else if let Some(data) = db
                .query_row("SELECT v FROM prefs WHERE k=?", [&job.q.path], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
            {
                job.paths = serde_json::from_str(&data)?;
            }
        }
        Ok(job)
    }

    fn visible(&self, e: &Entry) -> bool {
        (self.q.hidden || e.attr & 2 == 0) && (self.q.system || e.attr & 4 == 0)
    }

    fn add(&mut self, mut e: Entry, latest: &AtomicU32) {
        if !self.visible(&e)
            || (self.search.needs_text() && (e.dir || !Search::supports_text(&e.ext)))
            || (in_trash(&e.path)
                && (!self.q.hidden
                    || self.q.path.starts_with('@')
                    || self.q.scope != 0
                    || !self.q.text.trim().is_empty()))
        {
            return;
        }
        if let Some((id, t)) = self.tags.get(&e.path)
            && identity(Path::new(&e.path)).ok().as_ref() == Some(id)
        {
            e.tags.clone_from(t)
        }
        if self.q.path == "@tags" && self.search.root.is_none() && e.tags.is_empty() {
            return;
        }
        if let Some(name) = self.search.matching_name(&e) {
            if self.search.needs_text() {
                let check = || {
                    ensure!(latest.load(Ordering::Relaxed) == self.q.id, "Cancelled");
                    Ok(())
                };
                match self.search.matches_content(&e, &check) {
                    Ok(true) => (),
                    Ok(false) => return,
                    Err(_) => {
                        // Unsupported encoding, locked, oversized, damaged, etc.
                        self.omitted += 1;
                        return;
                    }
                }
            }
            let rank = if self.q.sort == 0 {
                self.search.rank(&name)
            } else {
                0
            };
            self.items.push(Ranked {
                entry: e,
                name,
                rank,
            });
        }
    }

    fn finish(mut self, latest: &AtomicU32) -> Result<Listing> {
        let id = self.q.id;
        let check = || -> Result<()> {
            ensure!(latest.load(Ordering::Relaxed) == id, "Cancelled");
            Ok(())
        };
        check()?;
        if let Some(root) = self.root.take() {
            if self.q.scope == 1 || self.search.root.is_some() {
                // Surface invalid/inaccessible roots instead of an empty listing.
                std::fs::read_dir(&root)?;
                let mut it = walk(&root);
                while let Some(x) = it.next() {
                    check()?;
                    if let Some(e) = x
                        .ok()
                        .and_then(|d| from_metadata(d.path(), d.metadata().ok()?).ok())
                    {
                        if e.dir && (!e.local() || !self.visible(&e) || in_trash(&e.path)) {
                            it.skip_current_dir()
                        }
                        self.add(e, latest)
                    } else {
                        self.omitted += 1
                    }
                }
            } else {
                // On Windows read_dir already supplies file metadata. A depth-limited
                // recursive walker additionally opens each child directory.
                for child in std::fs::read_dir(root)? {
                    check()?;
                    if let Some(e) = child
                        .ok()
                        .and_then(|d| from_metadata(&d.path(), d.metadata().ok()?).ok())
                    {
                        self.add(e, latest)
                    } else {
                        self.omitted += 1
                    }
                }
            }
        } else {
            for p in std::mem::take(&mut self.paths) {
                check()?;
                if let Ok(e) = path(&p).and_then(entry) {
                    self.add(e, latest)
                } else {
                    self.omitted += 1
                }
            }
        }
        check()?;
        let q = &self.q;
        self.items.sort_unstable_by(|a, b| {
            let (l, r) = (&a.entry, &b.entry);
            (q.folders && !l.dir, a.rank)
                .cmp(&(q.folders && !r.dir, b.rank))
                .then_with(|| {
                    let order = match q.sort {
                        2 => l.modified.cmp(&r.modified),
                        3 => l.ext.cmp(&r.ext),
                        4 => l.size.cmp(&r.size),
                        5 => l.tags.cmp(&r.tags),
                        6 => Path::new(&l.path)
                            .parent()
                            .cmp(&Path::new(&r.path).parent()),
                        _ => std::cmp::Ordering::Equal,
                    }
                    .then_with(|| natord::compare(&a.name, &b.name))
                    .then_with(|| l.path.cmp(&r.path));
                    if q.reverse { order.reverse() } else { order }
                })
        });
        check()?;
        let mut siblings = vec![];
        if q.columns
            && !q.path.starts_with('@')
            && let Some(parent) = Path::new(&q.path).parent()
            && let Ok(iter) = std::fs::read_dir(parent)
        {
            for child in iter.flatten().take(2000) {
                check()?;
                if let Ok(metadata) = child.metadata()
                    && metadata.is_dir()
                    && let Ok(folder) = from_metadata(&child.path(), metadata)
                    && self.visible(&folder)
                {
                    siblings.push(folder.path)
                }
            }
            siblings.sort_by(|a, b| natord::compare(a, b));
        }
        Ok(Listing {
            siblings,
            total: self.items.len(),
            items: self.items.into_iter().map(|r| r.entry).collect(),
            omitted: self.omitted,
            filters: self.search.chips,
            id,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::io::Write;

    fn sample_pdf() -> String {
        let mut pdf = String::from("%PDF-1.4\n");
        let body = "BT /F1 12 Tf 30 130 Td [(Project) -300 (Viter)] TJ ET";
        let mut offsets = Vec::new();
        for obj in [
            "<< /Type /Catalog /Pages 2 0 R >>",
            "<< /Type /Pages /Kids [3 0 R 4 0 R] /Count 2 >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << >> >>",
            "<< /Type /Page /Parent 2 0 R /MediaBox [0 0 300 200] /Resources << /Font << /F1 5 0 R >> >> /Contents 6 0 R >>",
            "<< /Type /Font /Subtype /Type1 /BaseFont /Helvetica /Encoding /WinAnsiEncoding >>",
            &format!("<< /Length {} >>\nstream\n{body}\nendstream", body.len()),
        ] {
            offsets.push(pdf.len());
            pdf += &format!("{} 0 obj\n{obj}\nendobj\n", offsets.len());
        }
        let xref = pdf.len();
        pdf += "xref\n0 7\n0000000000 65535 f \n";
        for n in offsets {
            pdf += &format!("{n:010} 00000 n \n");
        }
        pdf + &format!("trailer\n<< /Size 7 /Root 1 0 R >>\nstartxref\n{xref}\n%%EOF\n")
    }

    #[test]
    fn content_pdf_and_docx_are_extracted_beyond_preview() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = database(&tmp.path().join("profile"))?;
        let root = tmp.path().join("set");
        fs::create_dir(&root)?;
        fs::write(root.join("a.pdf"), sample_pdf())?;
        let mut doc = zip::ZipWriter::new(fs::File::create(root.join("b.docx"))?);
        doc.start_file(
            "word/document.xml",
            zip::write::SimpleFileOptions::default(),
        )?;
        write!(
            doc,
            r#"<w:body xmlns:w="word"><w:p><w:t>{}</w:t></w:p><w:p><w:t>Pro</w:t><w:t>ject</w:t><w:br/><w:t>Viter</w:t></w:p></w:body>"#,
            "ю".repeat(140_000)
        )?;
        doc.finish()?;
        fs::write(root.join("broken.docx"), "Project Viter")?;
        fs::write(root.join("other.bin"), "Project Viter")?;
        let query = Query {
            path: string(&root)?,
            text: r#"kind:document вміст:"project viter" -content:draft"#.into(),
            ..Default::default()
        };
        let listing = list(&db, query, &AtomicU32::new(0))?;
        assert_eq!(
            listing
                .items
                .iter()
                .map(|e| e.name.as_str())
                .collect::<Vec<_>>(),
            ["a.pdf", "b.docx"]
        );
        assert_eq!(listing.omitted, 1);
        Ok(())
    }

    #[test]
    fn content_is_live_even_with_index_and_skips_trash() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut db = database(&tmp.path().join("profile"))?;
        let root = tmp.path().join("set");
        let trash = root.join(".Viter Trash");
        fs::create_dir_all(&trash)?;
        let live = root.join("record.txt");
        fs::write(&live, "before")?;
        fs::write(trash.join("record.txt"), "пам'ять про літо")?;
        assert_eq!(index(&mut db, &string(&root)?)?, 1);
        let text = "\u{FEFF}ПАМʼЯТЬ  про\nліто"
            .encode_utf16()
            .flat_map(u16::to_le_bytes)
            .collect::<Vec<_>>();
        fs::write(&live, text)?;
        for scope in [0, 1, 2] {
            let query = Query {
                path: string(&root)?,
                scope,
                hidden: true,
                text: r#"record ext:txt текст:"пам'ять про літо" -content:before"#.into(),
                ..Default::default()
            };
            let listing = list(&db, query, &AtomicU32::new(0))?;
            assert_eq!(listing.total, 1);
            assert_eq!(listing.items[0].path, string(&live)?);
        }
        let persisted: String = db.query_row("SELECT data FROM catalog.files", [], |r| r.get(0))?;
        assert!(!persisted.contains("before") && !persisted.contains("літо"));
        Ok(())
    }

    #[test]
    fn index_rebuild_and_tag_bounds_are_literal() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let mut db = database(&tmp.path().join("profile"))?;
        let latest = AtomicU32::new(0);
        let root = tmp.path().join("дані_%");
        let adjacent = tmp.path().join("дані_%копія");
        for dir in [&root, &adjacent] {
            fs::create_dir(dir)?;
            let doc = dir.join("старий.txt");
            fs::write(&doc, "abc")?;
            tag(&db, &entry(&doc)?, "Документи")?;
            assert_eq!(index(&mut db, &string(dir)?)?, 1);
        }
        let q = Query {
            path: string(&root)?,
            text: "tag:документи".into(),
            ..Default::default()
        };
        let plan = ListingJob::read(&db, q.clone(), &latest)?;
        assert_eq!(plan.tags.len(), 1);
        assert_eq!(plan.finish(&latest)?.total, 1);
        fs::rename(root.join("старий.txt"), root.join("новий.txt"))?;
        assert_eq!(index(&mut db, &string(&root)?)?, 1);
        for (word, dir) in [("старий", &adjacent), ("новий", &root)] {
            let rows = list(
                &db,
                Query {
                    scope: 2,
                    text: word.into(),
                    ..q.clone()
                },
                &latest,
            )?;
            assert_eq!(rows.total, 1);
            assert_eq!(Path::new(&rows.items[0].path).parent(), Some(dir.as_path()));
        }
        Ok(())
    }

    #[test]
    fn listing_checks_cancellation_and_handles_stale_pins() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = database(&tmp.path().join("profile"))?;
        let latest = AtomicU32::new(0);
        let root = tmp.path().join("empty");
        fs::create_dir(&root)?;
        let q = Query {
            path: string(&root)?,
            ..Default::default()
        };
        let pending = ListingJob::read(&db, q, &latest)?;
        latest.store(1, Ordering::Relaxed);
        assert!(pending.finish(&latest).is_err());
        db.execute(
            "INSERT INTO prefs VALUES('@pins',?)",
            [serde_json::to_string(&["bad path", &string(&root)?])?],
        )?;
        let result = list_shared(
            &Mutex::new(Some(db)),
            Query {
                id: 1,
                path: "@pins".into(),
                ..Default::default()
            },
            &latest,
        )?;
        assert_eq!((result.total, result.omitted), (1, 1));
        Ok(())
    }
}
