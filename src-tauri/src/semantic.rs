//! Hybrid local semantic search combining SQLite FTS5 trigram matches with
//! cosine similarity over local embeddings:
//! - Ollama `/api/embeddings` (`127.0.0.1:11434`) when a local model is chosen
//! - Zero-dependency built-in Ukrainian/English n-gram vector embedder fallback
//!   so semantic search works 100% offline even without Ollama.
use crate::{platform, search::fold};
use anyhow::{Context, Result, ensure};
use contracts::{Entry, SemanticHit};
#[cfg(test)]
use rusqlite::OptionalExtension;
use rusqlite::{Connection, params};
use serde_json::{Value, json};
use std::{
    collections::{HashMap, HashSet},
    io::Write,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

const BUILTIN_MODEL: &str = "local-ngram-v1";
const BUILTIN_DIM: usize = 256;

pub fn ensure_schema(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog.embeddings(
            path TEXT PRIMARY KEY,
            version TEXT NOT NULL,
            model TEXT NOT NULL,
            dim INTEGER NOT NULL,
            vec BLOB NOT NULL
        );
        CREATE TRIGGER IF NOT EXISTS catalog.forget_embedding AFTER DELETE ON files BEGIN
            DELETE FROM embeddings WHERE path=old.path;
        END;",
    )?;
    Ok(())
}

/// Lightweight Ukrainian/English stemmer-prefix + char 3-4-gram feature hash embedder.
/// Produces a unit-normalized `BUILTIN_DIM`-dimensional float vector.
pub fn embed_builtin(text: &str) -> Vec<f32> {
    let mut vec = vec![0.0f32; BUILTIN_DIM];
    let folded = fold(text);
    let mut tf: HashMap<u64, f32> = HashMap::new();
    for word in folded
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 2)
    {
        let chars: Vec<char> = word.chars().collect();
        // Exact word feature (strong weight)
        *tf.entry(fnv1a(word.as_bytes())).or_default() += 2.0;
        // Morphological stem prefix (handles Ukrainian/English inflections!)
        if chars.len() >= 5 {
            let stem: String = chars[..chars.len().min(6)].iter().collect();
            *tf.entry(fnv1a(stem.as_bytes()) ^ 0xA5A5).or_default() += 1.5;
        }
        // Character 3-grams for fuzzy/root similarity
        if chars.len() >= 3 {
            for win in chars.windows(3) {
                let g: String = win.iter().collect();
                *tf.entry(fnv1a(g.as_bytes()) ^ 0x5A5A).or_default() += 0.6;
            }
        }
    }
    for (h, count) in tf {
        let idx = (h as usize) % BUILTIN_DIM;
        let sign = if (h >> 32) & 1 == 0 { 1.0 } else { -1.0 };
        vec[idx] += sign * (1.0 + count).ln();
    }
    normalize(&mut vec);
    vec
}

fn fnv1a(bytes: &[u8]) -> u64 {
    let mut h = 0xcbf29ce484222325u64;
    for &b in bytes {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

fn normalize(v: &mut [f32]) {
    let norm = v.iter().map(|x| x * x).sum::<f32>().sqrt();
    if norm > 1e-8 {
        for x in v {
            *x /= norm;
        }
    }
}

fn cosine(a: &[f32], b: &[f32]) -> f32 {
    if a.len() != b.len() {
        return 0.0;
    }
    a.iter().zip(b.iter()).map(|(x, y)| x * y).sum()
}

fn encode_f32(v: &[f32]) -> Vec<u8> {
    v.iter().flat_map(|f| f.to_le_bytes()).collect()
}

fn decode_f32(bytes: &[u8]) -> Vec<f32> {
    bytes
        .chunks_exact(4)
        .map(|c| f32::from_le_bytes([c[0], c[1], c[2], c[3]]))
        .collect()
}

fn ollama_embed(model: &str, text: &str) -> Result<Vec<f32>> {
    ensure!(
        !model.is_empty() && !model.to_lowercase().contains("cloud"),
        "Local models only"
    );
    let curl =
        PathBuf::from(std::env::var_os("SystemRoot").context("Windows")?).join("System32/curl.exe");
    let mut child = Command::new(curl)
        .creation_flags(0x0800_0000)
        .args([
            "-q",
            "--silent",
            "--noproxy",
            "*",
            "--connect-timeout",
            "2",
            "--max-time",
            "30",
            "-H",
            "Content-Type: application/json",
            "--data-binary",
            "@-",
            "http://127.0.0.1:11434/api/embeddings",
        ])
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        let truncated: String = text.chars().take(4000).collect();
        let body = serde_json::to_vec(&json!({"model": model, "prompt": truncated}))?;
        let _ = stdin.write_all(&body);
    }
    let out = child.wait_with_output()?;
    ensure!(out.status.success(), "Ollama embeddings unavailable");
    let val: Value = serde_json::from_slice(&out.stdout)?;
    let arr = val["embedding"].as_array().context("Missing embedding")?;
    let mut vec: Vec<f32> = arr
        .iter()
        .filter_map(|x| x.as_f64().map(|f| f as f32))
        .collect();
    ensure!(!vec.is_empty(), "Empty embedding");
    normalize(&mut vec);
    Ok(vec)
}

fn embed_text(model: &str, text: &str) -> (String, Vec<f32>) {
    let m = model.trim();
    if !m.is_empty()
        && m != BUILTIN_MODEL
        && let Ok(v) = ollama_embed(m, text)
    {
        return (m.to_owned(), v);
    }
    (BUILTIN_MODEL.to_owned(), embed_builtin(text))
}

/// Builds/updates embeddings for indexed files (or a specific folder path).
pub fn index_folder(db: &mut Connection, root_path: &str, model: &str) -> Result<usize> {
    let filter_range = if root_path.trim().is_empty() {
        None
    } else {
        let _ = platform::path(root_path)?;
        Some(crate::catalog::bounds(root_path))
    };

    let candidates: Vec<(String, Entry, String)> = {
        let sql = if filter_range.is_some() {
            "SELECT f.path, f.data, coalesce(c.body, '') FROM catalog.files f
             LEFT JOIN catalog.contents c ON c.path = f.path
             WHERE f.path >= ?1 AND f.path < ?2 LIMIT 10000"
        } else {
            "SELECT f.path, f.data, coalesce(c.body, '') FROM catalog.files f
             LEFT JOIN catalog.contents c ON c.path = f.path
             LIMIT 10000"
        };
        let mut stmt = db.prepare(sql)?;
        let rows = if let Some([a, b]) = &filter_range {
            stmt.query_map([a, b], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        } else {
            stmt.query_map([], |r| {
                Ok((
                    r.get::<_, String>(0)?,
                    r.get::<_, String>(1)?,
                    r.get::<_, String>(2)?,
                ))
            })?
            .collect::<rusqlite::Result<Vec<_>>>()?
        };
        rows.into_iter()
            .filter_map(|(p, data, body)| {
                let e: Entry = serde_json::from_str(&data).ok()?;
                let snippet: String = body.chars().take(1200).collect();
                Some((p, e, snippet))
            })
            .collect()
    };

    let tx = db.transaction()?;
    let mut updated = 0usize;
    for (p, e, snippet) in candidates {
        let source_text = format!("{} {} {}", e.name, e.tags, snippet);
        let (used_model, vec) = embed_text(model, &source_text);
        tx.execute(
            "INSERT OR REPLACE INTO catalog.embeddings(path, version, model, dim, vec) VALUES(?,?,?,?,?)",
            params![p, e.version, used_model, vec.len() as i64, encode_f32(&vec)],
        )?;
        updated += 1;
    }
    tx.commit()?;
    Ok(updated)
}

/// Hybrid semantic + FTS5 trigram search across indexed files, document content, and OCR text.
pub fn search(db: &Connection, query: &str, model: &str, limit: usize) -> Result<Vec<SemanticHit>> {
    let q = query.trim();
    ensure!(!q.is_empty(), "Введіть запит • Enter a query");
    let limit = limit.clamp(1, 200);
    let (used_model, qvec) = embed_text(model, q);

    // Lexical FTS5 trigram hit boosts
    let mut lexical_hits: HashSet<String> = HashSet::new();
    let fts_terms: Vec<String> = fold(q)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .map(|w| format!("\"{}\"", w.replace('"', "\"\"")))
        .collect();
    for term in &fts_terms {
        if let Ok(mut stmt) = db.prepare(
            "SELECT path FROM catalog.files WHERE rowid IN (SELECT rowid FROM catalog.names WHERE names MATCH ?1)",
        ) && let Ok(rows) = stmt.query_map([term], |r| r.get::<_, String>(0))
        {
            for p in rows.flatten() {
                lexical_hits.insert(p);
            }
        }
        if let Ok(mut stmt) = db.prepare(
            "SELECT path FROM catalog.contents WHERE rowid IN (SELECT rowid FROM catalog.contents_fts WHERE contents_fts MATCH ?1)",
        ) && let Ok(rows) = stmt.query_map([term], |r| r.get::<_, String>(0))
        {
            for p in rows.flatten() {
                lexical_hits.insert(p);
            }
        }
    }

    let mut stmt = db.prepare(
        "SELECT f.path, f.data, coalesce(c.body, ''), e.model, e.vec
         FROM catalog.files f
         LEFT JOIN catalog.contents c ON c.path = f.path
         LEFT JOIN catalog.embeddings e ON e.path = f.path
         LIMIT 25000",
    )?;
    let mut rows = stmt.query([])?;
    let mut results = Vec::new();
    while let Some(r) = rows.next()? {
        let path_str: String = r.get(0)?;
        let data: String = r.get(1)?;
        let body: String = r.get(2)?;
        let em_model: Option<String> = r.get(3)?;
        let blob: Option<Vec<u8>> = r.get(4)?;
        let Ok(e) = serde_json::from_str::<Entry>(&data) else {
            continue;
        };
        let sem_score = match (em_model.as_deref(), blob) {
            (Some(m), Some(raw)) if m == used_model => cosine(&qvec, &decode_f32(&raw)),
            _ if used_model == BUILTIN_MODEL => {
                let sample = format!(
                    "{} {} {}",
                    e.name,
                    e.tags,
                    body.chars().take(1200).collect::<String>()
                );
                cosine(&qvec, &embed_builtin(&sample))
            }
            _ => 0.0,
        };
        let lex = lexical_hits.contains(&path_str);
        let hybrid = sem_score + if lex { 0.35 } else { 0.0 };
        if hybrid < 0.14 && !lex {
            continue;
        }
        let mode = if lex && sem_score >= 0.14 {
            "hybrid"
        } else if lex {
            "lexical"
        } else {
            "semantic"
        };
        let snippet = make_snippet(&body, q);
        results.push(SemanticHit {
            entry: e,
            score: (hybrid * 1000.0).round() / 1000.0,
            snippet,
            mode: mode.into(),
        });
    }
    results.sort_by(|a, b| b.score.total_cmp(&a.score));
    results.truncate(limit);
    Ok(results)
}

fn make_snippet(body: &str, query: &str) -> String {
    if body.is_empty() {
        return String::new();
    }
    let words: Vec<String> = fold(query)
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.chars().count() >= 3)
        .map(str::to_owned)
        .collect();
    let lower = fold(body);
    if let Some(pos) = words.iter().find_map(|w| lower.find(w)) {
        let mut start = pos.saturating_sub(60);
        while start > 0 && !body.is_char_boundary(start) {
            start -= 1;
        }
        let mut end = (pos + 140).min(body.len());
        while end < body.len() && !body.is_char_boundary(end) {
            end += 1;
        }
        return format!("…{}…", body[start..end].trim());
    }
    body.chars().take(160).collect()
}

#[cfg(test)]
pub fn has_embedding(db: &Connection, path: &str) -> bool {
    db.query_row(
        "SELECT 1 FROM catalog.embeddings WHERE path=?",
        [path],
        |r| r.get::<_, i64>(0),
    )
    .optional()
    .ok()
    .flatten()
    .is_some()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    #[test]
    fn builtin_semantic_matches_ukrainian_inflections_and_hybrid_content() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let profile = tmp.path().join("profile");
        let root = tmp.path().join("docs");
        fs::create_dir(&root)?;
        let scan = root.join("scan_042.txt");
        let other = root.join("recipe_soup.txt");
        fs::write(
            &scan,
            "Договір оренди квартири підписаний навесні 2026 року",
        )?;
        fs::write(&other, "Борщ класичний рецепт буряк капуста")?;

        let mut conn = crate::catalog::database(&profile)?;
        let root_str = platform::string(&root)?;
        crate::indexer::set_root(&mut conn, &root_str, true)?;
        let db = std::sync::Mutex::new(Some(conn));
        let stop = std::sync::atomic::AtomicBool::new(false);
        crate::indexer::sync_root(&db, &root_str, true, &stop)?;

        let mut guard = db.lock().unwrap();
        let c = guard.as_mut().unwrap();
        assert_eq!(index_folder(c, &root_str, BUILTIN_MODEL)?, 2);
        assert!(has_embedding(c, &platform::string(&scan)?));

        let hits = search(c, "договір про оренду весна", BUILTIN_MODEL, 10)?;
        assert!(!hits.is_empty());
        assert_eq!(hits[0].entry.name, "scan_042.txt");
        Ok(())
    }
}
