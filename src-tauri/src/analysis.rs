use super::platform::*;
use anyhow::{Result, ensure};
use contracts::Entry;
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::{BufReader, Read},
    path::Path,
};
pub fn hash(p: &Path) -> Result<blake3::Hash> {
    let e = entry(p)?;
    ensure!(e.local() && !e.dir, "Offline / reparse");
    let mut h = blake3::Hasher::new();
    h.update_reader(File::open(p)?)?;
    ensure!(entry(p)?.version == e.version, "Stale");
    Ok(h.finalize())
}
pub fn duplicates(items: Vec<Entry>) -> Result<String> {
    let mut sizes = BTreeMap::new();
    let mut seen = HashSet::new();
    let mut lines = Vec::new();
    for e in items {
        if e.dir || !e.local() {
            continue;
        }
        let p = path(&e.path)?;
        ensure!(entry(p)?.version == e.version, "Stale");
        if !seen.insert(identity(p)?) {
            lines.push(format!("Hard link · {}", e.path));
            continue;
        }
        sizes.entry(e.size).or_insert_with(Vec::new).push(e)
    }
    for group in sizes.into_values().filter(|v| v.len() > 1) {
        let mut candidates = BTreeMap::new();
        for e in group {
            let mut buf = [0; 4096];
            let n = File::open(&e.path)?.read(&mut buf)?;
            candidates
                .entry(blake3::hash(&buf[..n]).to_string())
                .or_insert_with(Vec::new)
                .push(e)
        }
        for g in candidates.into_values().filter(|g| g.len() > 1) {
            let mut hashes = BTreeMap::new();
            for e in g {
                let p = path(&e.path)?;
                let digest = hash(p)?.to_string();
                if let Some(first) = hashes.get(&digest) {
                    let first: &Entry = first;
                    let (mut a, mut b) = (
                        BufReader::new(File::open(&first.path)?),
                        BufReader::new(File::open(p)?),
                    );
                    let mut left = [0; 32768];
                    let mut right = [0; 32768];
                    loop {
                        let n = a.read(&mut left)?;
                        if n == 0 {
                            ensure!(b.read(&mut right)? == 0, "Changed");
                            break;
                        }
                        b.read_exact(&mut right[..n])?;
                        ensure!(left[..n] == right[..n], "Changed")
                    }
                    ensure!(
                        entry(Path::new(&first.path))?.version == first.version
                            && entry(p)?.version == e.version,
                        "Stale"
                    );
                    lines.push(format!("{} = {}", first.path, e.path))
                } else {
                    hashes.insert(digest, e);
                }
            }
        }
    }
    if lines.is_empty() {
        lines.push("Дублікатів немає • No duplicates".into())
    }
    Ok(lines.join("\n"))
}
pub fn compare(left: &str, right: &str) -> Result<String> {
    let mut rows = BTreeMap::new();
    for (i, s) in [left, right].iter().enumerate() {
        let root = path(s)?;
        ensure!(root.is_dir(), "Folder");
        let mut walk = walkdir::WalkDir::new(root)
            .min_depth(1)
            .follow_root_links(false)
            .into_iter();
        while let Some(d) = walk.next() {
            let p = d?.into_path();
            let e = entry(&p)?;
            if !e.local() && e.dir {
                walk.skip_current_dir()
            }
            rows.entry(string(p.strip_prefix(root)?)?)
                .or_insert([None, None])[i] = Some(e)
        }
    }
    Ok(rows
        .into_iter()
        .map(|(k, pair)| {
            let state = match pair {
                [Some(a), Some(b)] if a.dir && b.dir => "≡",
                [Some(a), Some(b)] if a.size == b.size => {
                    match (hash(Path::new(&a.path)), hash(Path::new(&b.path))) {
                        (Ok(x), Ok(y)) if x == y && a.modified == b.modified => "=",
                        (Ok(x), Ok(y)) if x == y => "= · date ≠",
                        (Ok(_), Ok(_)) => "≠",
                        _ => "?",
                    }
                }
                [Some(_), Some(_)] => "≠",
                [Some(_), None] => "←",
                [None, Some(_)] => "→",
                _ => "?",
            };
            format!("{state}  {k}")
        })
        .collect::<Vec<_>>()
        .join("\n"))
}
