use super::*;
use serde::Deserialize;
use std::io::{Read, Write};

#[derive(Default, Deserialize)]
#[serde(default)]
struct Options {
    op: String,
    paths: Vec<String>,
    dest: String,
    template: String,
    pattern: String,
    replacement: String,
    start: u32,
    id: i64,
    rate: u64,
    size: u64,
    version: Vec<String>,
    both: bool,
    rule: Vec<Rule>,
}
#[derive(Deserialize)]
#[serde(default)]
struct Rule {
    extensions: String,
    folder: String,
    name_pattern: String,
    use_regex: bool,
    kind: String,
    min_mb: Option<f64>,
    max_mb: Option<f64>,
    min_age_days: Option<u32>,
    subfolder_by: String,
    action: String,
    tags: String,
    enabled: bool,
}
impl Default for Rule {
    fn default() -> Self {
        Self {
            extensions: String::new(),
            folder: String::new(),
            name_pattern: String::new(),
            use_regex: false,
            kind: String::new(),
            min_mb: None,
            max_mb: None,
            min_age_days: None,
            subfolder_by: String::new(),
            action: "move".into(),
            tags: String::new(),
            enabled: true,
        }
    }
}

fn selected(paths: &[String]) -> Result<Vec<Entry>> {
    ensure!(
        !paths.is_empty() && paths.len() <= 10000,
        "Виберіть файли • Select files"
    );
    paths
        .iter()
        .map(|s| {
            let e = entry(&guarded(path(s)?)?)?;
            ensure!(e.local(), "Offline");
            Ok(e)
        })
        .collect()
}
fn rename(e: &Entry, o: &Options, re: Option<&regex::Regex>, i: usize) -> Result<String> {
    let (stem, ext) = e
        .name
        .rsplit_once('.')
        .filter(|(s, _)| !s.is_empty() && !e.dir)
        .unwrap_or((&e.name, ""));
    let name = if let Some(r) = re {
        let mut out = String::new();
        let mut at = 0;
        for c in r.captures_iter(stem) {
            let m = c.get(0).unwrap();
            out.push_str(&stem[at..m.start()]);
            c.expand(&o.replacement, &mut out);
            at = m.end();
            ensure!(out.len() < 1024, "Name too long");
        }
        out.push_str(&stem[at..]);
        out
    } else {
        stem.into()
    };
    let n = o.start as usize + i;
    let mut value = o
        .template
        .replace("{date:yyyy-MM-dd}", e.modified.get(..10).unwrap_or(""))
        .replace("{n:003}", &format!("{n:03}"))
        .replace("{n}", &n.to_string())
        .replace("{ext}", ext)
        .replace("{name}", &name);
    if ext.is_empty() && o.template.ends_with(".{ext}") {
        value.pop();
    }
    valid_name(&value)?;
    string(&Path::new(&e.path).with_file_name(value))
}
#[derive(Default)]
struct SyncWalk {
    files: Vec<Entry>,
    dests: Vec<String>,
    conflicts: Vec<String>,
    diff: Vec<Value>,
}

fn add_missing(src: &Path, dst: &Path, out: &mut SyncWalk, report: bool, side: &str) -> Result<()> {
    let mut walk = walkdir::WalkDir::new(src)
        .min_depth(1)
        .follow_root_links(false)
        .into_iter();
    while let Some(item) = walk.next() {
        let d = item?;
        let p = d.path();
        let e = entry(p)?;
        if !e.local() || undo::is_trash(p) {
            if d.file_type().is_dir() {
                walk.skip_current_dir()
            }
            continue;
        }
        let rel = string(p.strip_prefix(src)?)?;
        let to = guarded(&dst.join(&rel))?;
        if exists(&to)? {
            let other = entry(&to)?;
            let mismatch = e.dir != other.dir || !other.local();
            // A file at the destination blocks this entire source subtree. Descending
            // would queue impossible writes below that file, including in reverse sync.
            if mismatch && e.dir {
                walk.skip_current_dir();
            }
            if report {
                if mismatch
                    || (!e.dir
                        && (e.size != other.size || analysis::hash(p)? != analysis::hash(&to)?))
                {
                    out.conflicts.push(e.path.clone());
                    if out.diff.len() < 2000 {
                        out.diff.push(json!({
                            "rel": rel,
                            "state": "diff",
                            "src": e.path,
                            "dst": other.path,
                            "src_size": e.size,
                            "dst_size": other.size,
                            "src_mod": e.modified,
                            "dst_mod": other.modified,
                            "dir": e.dir,
                        }));
                    }
                } else if !e.dir && e.modified != other.modified && out.diff.len() < 2000 {
                    out.diff.push(json!({
                        "rel": rel,
                        "state": "same-date",
                        "src": e.path,
                        "dst": other.path,
                        "src_size": e.size,
                        "dst_size": other.size,
                        "src_mod": e.modified,
                        "dst_mod": other.modified,
                        "dir": false,
                    }));
                }
            }
        } else if !e.dir || fs::read_dir(p)?.next().is_none() {
            if out.diff.len() < 2000 {
                out.diff.push(json!({
                    "rel": rel,
                    "state": side,
                    "src": e.path,
                    "dst": string(&to)?,
                    "src_size": e.size,
                    "dst_size": Value::Null,
                    "src_mod": e.modified,
                    "dst_mod": "",
                    "dir": e.dir,
                }));
            }
            out.files.push(e);
            out.dests.push(string(&to)?);
            ensure!(out.files.len() <= 10000, "10 000");
        }
    }
    Ok(())
}
impl Operations {
    pub(super) fn flow(&self, db: &Db, raw: Value) -> Result<Value> {
        let o: Options = serde_json::from_value(raw.clone())?;
        match o.op.as_str() {
            "queue-status" | "queue" | "pause" | "play" | "limit" | "stop" | "retry" | "forget" => {
                self.control(db, &o.op, o.id, o.rate)
            }
            "entries" => {
                let mut files = selected(&o.paths)?;
                let guard = db.lock().unwrap();
                let mut stmt = guard
                    .as_ref()
                    .unwrap()
                    .prepare("SELECT labels FROM tags WHERE path=? AND object=?")?;
                for e in &mut files {
                    e.tags = stmt
                        .query_row(params![e.path, identity(path(&e.path)?)?], |r| r.get(0))
                        .unwrap_or_default();
                }
                Ok(json!(files))
            }
            "labels" => {
                let labels: Vec<(Entry, String)> = serde_json::from_value(raw["labels"].clone())?;
                ensure!(labels.len() <= 32, "Limit");
                let mut g = db.lock().unwrap();
                let tx = g.as_mut().unwrap().transaction()?;
                for (e, s) in labels {
                    ensure!(s.len() <= 4096, "Limit");
                    crate::catalog::tag(&tx, &e, &s)?;
                    tx.execute(
                        "INSERT INTO journal(action,source,dest,state) VALUES('tags',?,'','OK')",
                        [e.path],
                    )?;
                }
                tx.commit()?;
                Ok(Value::Null)
            }
            "rename" => {
                ensure!(
                    o.template.len() <= 1024
                        && o.replacement.len() <= 512
                        && o.pattern.len() <= 1024,
                    "Limit"
                );
                let re = if o.pattern.is_empty() {
                    None
                } else {
                    Some(
                        regex::RegexBuilder::new(&o.pattern)
                            .size_limit(1 << 20)
                            .build()?,
                    )
                };
                let mut files = vec![];
                let mut dests = vec![];
                for (i, e) in selected(&o.paths)?.into_iter().enumerate() {
                    let dest = rename(&e, &o, re.as_ref(), i)?;
                    if dest != e.path {
                        files.push(e);
                        dests.push(dest)
                    }
                }
                ensure!(!files.is_empty(), "Немає змін • No changes");
                Ok(json!(self.plan("rename".into(), files, dests)?))
            }
            "sync" => {
                let src = guarded(path(o.paths.first().context("Folder")?)?)?;
                let dst = guarded(path(&o.dest)?)?;
                ensure!(src.is_dir() && dst.is_dir(), "Folder");
                ensure!(
                    !undo::in_trash(&src) && !undo::in_trash(&dst),
                    "Viter Trash"
                );
                for (a, b) in [(&src, &dst), (&dst, &src)] {
                    let id = identity(a)?;
                    for p in b.ancestors() {
                        ensure!(identity(p)? != id, "Вкладені папки • Nested folders")
                    }
                }
                let mut out = SyncWalk::default();
                add_missing(&src, &dst, &mut out, true, "only-left")?;
                if o.both {
                    add_missing(&dst, &src, &mut out, false, "only-right")?
                }
                let plan = if out.files.is_empty() {
                    Plan::default()
                } else {
                    self.plan("copy".into(), out.files, out.dests)?
                };
                Ok(json!({"plan":plan,"conflicts":out.conflicts,"diff":out.diff}))
            }
            "downloads" => Ok(json!(string(&dirs::download_dir().context("Downloads")?)?)),
            "rules" => {
                ensure!(o.rule.len() <= 64, "Limit");
                let folder = guarded(path(&o.dest)?)?;
                let mut proposals = vec![];
                ensure!(!undo::in_trash(&folder), "Viter Trash");
                let mut compiled = Vec::with_capacity(o.rule.len());
                for r in &o.rule {
                    if !r.enabled {
                        compiled.push(None);
                        continue;
                    }
                    valid_name(&r.folder)?;
                    ensure!(!undo::is_trash(Path::new(&r.folder)), "Viter Trash");
                    let action = if r.action == "copy" { "copy" } else { "move" };
                    let re = if r.use_regex && !r.name_pattern.trim().is_empty() {
                        Some(
                            regex::RegexBuilder::new(r.name_pattern.trim())
                                .case_insensitive(true)
                                .size_limit(1 << 20)
                                .build()?,
                        )
                    } else {
                        None
                    };
                    compiled.push(Some((r, action, re)));
                }
                let today = chrono::Local::now().date_naive();
                for d in fs::read_dir(&folder)? {
                    let e = entry(&d?.path())?;
                    if e.dir
                        || !e.local()
                        || e.name.starts_with('.')
                        || matches!(
                            e.ext.as_str(),
                            "part" | "partial" | "crdownload" | "tmp" | "download"
                        )
                    {
                        continue;
                    }
                    let size_bytes = e.size.unwrap_or(0) as f64;
                    let file_date = e
                        .modified
                        .get(..10)
                        .and_then(|s| chrono::NaiveDate::parse_from_str(s, "%Y-%m-%d").ok());
                    let age_days = file_date.map(|dt| (today - dt).num_days().max(0) as u32);
                    let folded_name = crate::search::fold(&e.name);
                    if let Some((r, action, _re)) = compiled.iter().flatten().find(|(r, _, re)| {
                        let ext_list: Vec<&str> = r
                            .extensions
                            .split(',')
                            .map(|x| x.trim().trim_start_matches('.'))
                            .filter(|x| !x.is_empty())
                            .collect();
                        let ext_ok = ext_list.is_empty()
                            || (!e.ext.is_empty()
                                && ext_list.iter().any(|x| x.eq_ignore_ascii_case(&e.ext)));
                        let kind_ok = r.kind.trim().is_empty()
                            || e.kind()
                                == match r.kind.trim() {
                                    "image" | "photo" => "image",
                                    "document" => "file-text",
                                    "audio" => "music",
                                    "video" => "video",
                                    "archive" => "archive",
                                    "code" => "file-code",
                                    other => other,
                                };
                        let pat = r.name_pattern.trim();
                        let name_ok = pat.is_empty()
                            || if let Some(rx) = re {
                                rx.is_match(&e.name)
                            } else {
                                folded_name.contains(&crate::search::fold(pat))
                            };
                        let min_ok = r.min_mb.is_none_or(|m| size_bytes >= m * 1_000_000.0);
                        let max_ok = r.max_mb.is_none_or(|m| size_bytes <= m * 1_000_000.0);
                        let age_ok = r
                            .min_age_days
                            .is_none_or(|min_d| age_days.is_some_and(|a| a >= min_d));
                        // Require at least one criterion so an empty rule never sweeps everything.
                        let has_condition = !ext_list.is_empty()
                            || !r.kind.trim().is_empty()
                            || !pat.is_empty()
                            || r.min_mb.is_some()
                            || r.max_mb.is_some()
                            || r.min_age_days.is_some();
                        has_condition && ext_ok && kind_ok && name_ok && min_ok && max_ok && age_ok
                    }) {
                        let mut target_dir = folder.join(&r.folder);
                        match r.subfolder_by.as_str() {
                            "month" => {
                                if let Some(m) = e.modified.get(..7) {
                                    target_dir = target_dir.join(m);
                                }
                            }
                            "year" => {
                                if let Some(y) = e.modified.get(..4) {
                                    target_dir = target_dir.join(y);
                                }
                            }
                            "ext" if !e.ext.is_empty() => {
                                target_dir = target_dir.join(e.ext.to_uppercase());
                            }
                            _ => {}
                        }
                        let dst = guarded(&target_dir.join(&e.name))?;
                        if !exists(&dst)? {
                            proposals.push(json!({
                                "entry": e,
                                "dest": string(&dst)?,
                                "action": action,
                                "tags": r.tags.trim(),
                            }))
                        }
                    }
                }
                Ok(json!(proposals))
            }
            "join" | "split" | "hard" | "symbolic" => {
                let _guard = self
                    .writer
                    .try_lock()
                    .map_err(|_| anyhow::anyhow!("Busy"))?;
                let files = selected(&o.paths)?;
                ensure!(
                    files.iter().map(|e| &e.version).eq(o.version.iter()),
                    "Stale plan"
                );
                let dst = check_dest(&o.dest)?;
                ensure!(!exists(&dst)?, "Ім’я зайняте • Already exists");
                let first = path(&files[0].path)?;
                let jid = journal(db, &o.op, &files[0].path, &o.dest)?;
                let outcome = (|| -> Result<usize> {
                    match o.op.as_str() {
                        "join" => {
                            let mut tmp =
                                tempfile::NamedTempFile::new_in(dst.parent().context("Folder")?)?;
                            for e in &files {
                                ensure!(!e.dir, "Files only");
                                std::io::copy(&mut fs::File::open(&e.path)?, &mut tmp)?;
                                ensure!(entry(path(&e.path)?)?.version == e.version, "Changed");
                            }
                            tmp.as_file().sync_all()?;
                            tmp.persist_noclobber(dst)?;
                        }
                        "split" => {
                            ensure!(files.len() == 1 && !files[0].dir && o.size > 0, "One file");
                            let n = files[0].size.unwrap_or(0).div_ceil(o.size);
                            ensure!((1..=10000).contains(&n), "1–10000 parts");
                            let folder = dst.parent().context("Folder")?;
                            let mut src = fs::File::open(first)?;
                            let stage = tempfile::tempdir_in(folder)?;
                            let prefix = dst.file_name().context("File")?.to_string_lossy();
                            let mut parts = vec![];
                            for i in 1..=n {
                                let file = format!("{prefix}.part{i:05}");
                                valid_name(&file)?;
                                let target = folder.join(&file);
                                ensure!(!exists(&target)?, "Already exists");
                                let part = stage.path().join(file);
                                let mut writer = fs::File::create_new(&part)?;
                                ensure!(
                                    std::io::copy(&mut (&mut src).take(o.size), &mut writer)? > 0,
                                    "Changed"
                                );
                                writer.flush()?;
                                writer.sync_all()?;
                                parts.push((part, target));
                            }
                            ensure!(entry(first)?.version == files[0].version, "Changed");
                            for (p, d) in parts {
                                move_new(&p, &d)?
                            }
                            return Ok(n as usize);
                        }
                        "hard" => {
                            ensure!(files.len() == 1 && !files[0].dir, "One file");
                            fs::hard_link(first, dst)?
                        }
                        _ => {
                            ensure!(files.len() == 1, "One file or folder");
                            if files[0].dir {
                                std::os::windows::fs::symlink_dir(first, dst)?
                            } else {
                                std::os::windows::fs::symlink_file(first, dst)?
                            }
                        }
                    }
                    Ok(1)
                })();
                finish(
                    db,
                    jid,
                    &outcome
                        .as_ref()
                        .map(|_| "OK".to_string())
                        .unwrap_or_else(|e| e.to_string()),
                )?;
                Ok(json!(outcome?))
            }
            "history" => {
                let guard = db.lock().unwrap();
                let c = guard.as_ref().unwrap();
                let rows=c.prepare("SELECT coalesce(at,''),action,source,dest,state FROM journal LEFT JOIN event_time USING(id) WHERE ?1='' OR source=?1 OR dest=?1 ORDER BY id DESC LIMIT 500")?.query_map([o.dest],|r|Ok((r.get::<_,String>(0)?,r.get::<_,String>(1)?,r.get::<_,String>(2)?,r.get::<_,String>(3)?,r.get::<_,String>(4)?)))?.collect::<rusqlite::Result<Vec<_>>>()?;
                Ok(json!(rows))
            }
            "export" => {
                let _guard = self
                    .writer
                    .try_lock()
                    .map_err(|_| anyhow::anyhow!("Busy"))?;
                let dest = check_dest(&o.dest)?;
                ensure!(
                    dest.extension()
                        .is_some_and(|x| x.eq_ignore_ascii_case("txt"))
                        && o.replacement.len() < 4_000_000,
                    "TXT"
                );
                let mut tmp = tempfile::NamedTempFile::new_in(dest.parent().context("Folder")?)?;
                tmp.write_all(o.replacement.as_bytes())?;
                tmp.as_file().sync_all()?;
                let id = journal(db, "export", "", &o.dest)?;
                tmp.persist_noclobber(dest)?;
                finish(db, id, "OK")?;
                Ok(Value::Null)
            }
            _ => super::ai::request(raw),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extended_rules_and_sync_diff() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let profile = tmp.path().join("profile");
        let db = Mutex::new(Some(crate::catalog::database(&profile)?));
        let ops = Operations::default();

        let src = tmp.path().join("src");
        let dst = tmp.path().join("dst");
        fs::create_dir(&src)?;
        fs::create_dir(&dst)?;
        fs::write(src.join("report_2026.pdf"), vec![b'x'; 200_000])?;
        fs::write(src.join("tiny.pdf"), b"small")?;
        fs::write(src.join("shared.txt"), b"left version")?;
        fs::write(dst.join("shared.txt"), b"right version")?;
        fs::write(dst.join("only_right.txt"), b"r")?;

        let rules_resp = ops.flow(
            &db,
            json!({
                "op": "rules",
                "dest": string(&src)?,
                "rule": [
                    { "extensions": "pdf", "folder": "Disabled", "enabled": false },
                    {
                        "extensions": "pdf",
                        "folder": "Reports",
                        "name_pattern": "^report_\\d+",
                        "use_regex": true,
                        "min_mb": 0.1,
                        "subfolder_by": "year",
                        "action": "copy",
                        "tags": "Фінанси",
                        "enabled": true
                    }
                ]
            }),
        )?;
        let list = rules_resp.as_array().unwrap();
        assert_eq!(list.len(), 1);
        assert_eq!(list[0]["entry"]["name"], "report_2026.pdf");
        assert_eq!(list[0]["action"], "copy");
        assert_eq!(list[0]["tags"], "Фінанси");
        assert!(list[0]["dest"].as_str().unwrap().contains("\\Reports\\"));

        let sync_resp = ops.flow(
            &db,
            json!({
                "op": "sync",
                "paths": [string(&src)?],
                "dest": string(&dst)?,
                "both": true
            }),
        )?;
        let diff = sync_resp["diff"].as_array().unwrap();
        assert!(
            diff.iter()
                .any(|d| d["rel"] == "report_2026.pdf" && d["state"] == "only-left")
        );
        assert!(
            diff.iter()
                .any(|d| d["rel"] == "only_right.txt" && d["state"] == "only-right")
        );
        assert!(
            diff.iter()
                .any(|d| d["rel"] == "shared.txt" && d["state"] == "diff")
        );
        Ok(())
    }
}
