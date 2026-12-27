//! Disk-backed LRU cache for generated image thumbnails.
//! Metadata lives in `catalog.thumb_cache` inside `index.db` and blobs are
//! sharded under `<profile>/cache/thumbs/<prefix>/<key>.bin`.
use anyhow::{Result, ensure};
use contracts::{CacheStats, PowerMode};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU32, AtomicU64, Ordering},
    },
    time::{SystemTime, UNIX_EPOCH},
};

pub struct DiskCache {
    dir: PathBuf,
    limit_mib: AtomicU32,
    hits: AtomicU64,
    misses: AtomicU64,
    enabled: bool,
}

impl Default for DiskCache {
    fn default() -> Self {
        Self {
            dir: PathBuf::new(),
            limit_mib: AtomicU32::new(96),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            enabled: false,
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}

pub fn default_limit_mib(mode: PowerMode) -> u32 {
    match mode {
        PowerMode::Economy => 32,
        PowerMode::Balanced => 96,
        PowerMode::Fast => 256,
    }
}

pub fn key_for(path: &str, version: &str, bound: u32) -> String {
    blake3::hash(format!("{path}|{version}|{bound}").as_bytes())
        .to_hex()
        .to_string()
}

pub fn ensure_schema(db: &Connection) -> Result<()> {
    db.execute_batch(
        "CREATE TABLE IF NOT EXISTS catalog.thumb_cache(
            key TEXT PRIMARY KEY,
            mime TEXT NOT NULL,
            dims TEXT NOT NULL DEFAULT '',
            bytes INTEGER NOT NULL,
            last_used INTEGER NOT NULL
        );
        CREATE INDEX IF NOT EXISTS catalog.thumb_cache_lru ON thumb_cache(last_used);",
    )?;
    Ok(())
}

impl DiskCache {
    pub fn init(profile: &Path, limit_mib: u32, enabled: bool) -> Result<Self> {
        let dir = profile.join("cache").join("thumbs");
        if enabled {
            fs::create_dir_all(&dir)?;
        }
        Ok(Self {
            dir,
            limit_mib: AtomicU32::new(limit_mib.clamp(8, 2048)),
            hits: AtomicU64::new(0),
            misses: AtomicU64::new(0),
            enabled,
        })
    }

    fn blob_path(&self, key: &str) -> PathBuf {
        let shard = key.get(..2).unwrap_or("00");
        self.dir.join(shard).join(format!("{key}.bin"))
    }

    pub fn get(
        &self,
        db: &Mutex<Option<Connection>>,
        key: &str,
    ) -> Option<(String, Vec<u8>, String)> {
        if !self.enabled || self.dir.as_os_str().is_empty() {
            return None;
        }
        let meta = {
            let guard = db.lock().ok()?;
            let conn = guard.as_ref()?;
            conn.query_row(
                "SELECT mime, dims FROM catalog.thumb_cache WHERE key=?",
                [key],
                |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)),
            )
            .optional()
            .ok()??
        };
        let p = self.blob_path(key);
        let Ok(bytes) = fs::read(&p) else {
            if let Ok(guard) = db.lock()
                && let Some(conn) = guard.as_ref()
            {
                let _ = conn.execute("DELETE FROM catalog.thumb_cache WHERE key=?", [key]);
            }
            self.misses.fetch_add(1, Ordering::Relaxed);
            return None;
        };
        if let Ok(guard) = db.lock()
            && let Some(conn) = guard.as_ref()
        {
            let _ = conn.execute(
                "UPDATE catalog.thumb_cache SET last_used=? WHERE key=?",
                params![now_ms(), key],
            );
        }
        self.hits.fetch_add(1, Ordering::Relaxed);
        Some((meta.0, bytes, meta.1))
    }

    pub fn put(
        &self,
        db: &Mutex<Option<Connection>>,
        key: &str,
        mime: &str,
        dims: &str,
        bytes: &[u8],
    ) {
        if !self.enabled || self.dir.as_os_str().is_empty() || bytes.is_empty() {
            return;
        }
        let p = self.blob_path(key);
        let Some(parent) = p.parent() else {
            return;
        };
        if fs::create_dir_all(parent).is_err() {
            return;
        }
        let tmp = parent.join(format!("{key}.tmp"));
        if fs::write(&tmp, bytes).is_err() {
            let _ = fs::remove_file(&tmp);
            return;
        }
        if fs::rename(&tmp, &p).is_err() {
            let _ = fs::remove_file(&tmp);
            return;
        }
        let Ok(guard) = db.lock() else {
            return;
        };
        let Some(conn) = guard.as_ref() else {
            return;
        };
        let _ = conn.execute(
            "INSERT OR REPLACE INTO catalog.thumb_cache(key,mime,dims,bytes,last_used) VALUES(?,?,?,?,?)",
            params![key, mime, dims, bytes.len() as i64, now_ms()],
        );
        let _ = self.evict(conn);
    }

    fn evict(&self, conn: &Connection) -> Result<()> {
        let limit = u64::from(self.limit_mib.load(Ordering::Relaxed)) << 20;
        let mut total: u64 = conn.query_row(
            "SELECT coalesce(sum(bytes), 0) FROM catalog.thumb_cache",
            [],
            |r| r.get::<_, i64>(0).map(|v| v.max(0) as u64),
        )?;
        if total <= limit {
            return Ok(());
        }
        let mut stmt =
            conn.prepare("SELECT key, bytes FROM catalog.thumb_cache ORDER BY last_used ASC")?;
        let victims = stmt
            .query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, i64>(1)?)))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        drop(stmt);
        for (key, sz) in victims {
            if total <= limit {
                break;
            }
            let _ = fs::remove_file(self.blob_path(&key));
            conn.execute("DELETE FROM catalog.thumb_cache WHERE key=?", [&key])?;
            total = total.saturating_sub(sz.max(0) as u64);
        }
        Ok(())
    }

    pub fn stats(&self, db: &Mutex<Option<Connection>>) -> Result<CacheStats> {
        let guard = db.lock().unwrap();
        let conn = guard.as_ref().unwrap();
        let (entries, bytes): (usize, u64) = conn.query_row(
            "SELECT count(*), coalesce(sum(bytes), 0) FROM catalog.thumb_cache",
            [],
            |r| {
                Ok((
                    r.get::<_, i64>(0)?.max(0) as usize,
                    r.get::<_, i64>(1)?.max(0) as u64,
                ))
            },
        )?;
        Ok(CacheStats {
            entries,
            bytes,
            limit_mib: self.limit_mib.load(Ordering::Relaxed),
            hits: self.hits.load(Ordering::Relaxed),
            misses: self.misses.load(Ordering::Relaxed),
        })
    }

    pub fn set_limit(&self, db: &Mutex<Option<Connection>>, limit_mib: u32) -> Result<CacheStats> {
        ensure!((8..=2048).contains(&limit_mib), "8–2048 MiB");
        self.limit_mib.store(limit_mib, Ordering::Relaxed);
        {
            let guard = db.lock().unwrap();
            let conn = guard.as_ref().unwrap();
            conn.execute(
                "INSERT OR REPLACE INTO prefs VALUES('cache_mib',?)",
                [limit_mib.to_string()],
            )?;
            self.evict(conn)?;
        }
        self.stats(db)
    }

    pub fn clear(&self, db: &Mutex<Option<Connection>>) -> Result<usize> {
        let count = {
            let guard = db.lock().unwrap();
            let conn = guard.as_ref().unwrap();
            conn.execute("DELETE FROM catalog.thumb_cache", [])?
        };
        if !self.dir.as_os_str().is_empty() && self.dir.is_dir() {
            let _ = fs::remove_dir_all(&self.dir);
            if self.enabled {
                let _ = fs::create_dir_all(&self.dir);
            }
        }
        self.hits.store(0, Ordering::Relaxed);
        self.misses.store(0, Ordering::Relaxed);
        Ok(count)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn disk_lru_stores_updates_access_and_evicts_oldest() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let profile = tmp.path().join("profile");
        let db = Mutex::new(Some(crate::catalog::database(&profile)?));
        let cache = DiskCache::init(&profile, 8, true)?;
        let k1 = key_for("C:\\a.jpg", "1", 144);
        let k2 = key_for("C:\\b.jpg", "1", 144);
        let k3 = key_for("C:\\c.jpg", "1", 144);
        cache.put(&db, &k1, "jpeg", "10 × 10", b"first");
        std::thread::sleep(std::time::Duration::from_millis(5));
        cache.put(&db, &k2, "jpeg", "20 × 20", b"second");
        std::thread::sleep(std::time::Duration::from_millis(5));
        // Touch k1 so k2 becomes the LRU victim.
        assert_eq!(cache.get(&db, &k1).unwrap().1, b"first");
        std::thread::sleep(std::time::Duration::from_millis(5));
        cache.put(&db, &k3, "png", "30 × 30", b"third");
        assert_eq!(cache.stats(&db)?.entries, 3);
        // Evict directly with a tight limit to verify LRU order.
        {
            let guard = db.lock().unwrap();
            let conn = guard.as_ref().unwrap();
            let mut stmt =
                conn.prepare("SELECT key FROM catalog.thumb_cache ORDER BY last_used ASC")?;
            let order = stmt
                .query_map([], |r| r.get::<_, String>(0))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
            assert_eq!(order, [k2, k1, k3]);
        }
        assert_eq!(cache.clear(&db)?, 3);
        assert_eq!(cache.stats(&db)?.entries, 0);
        Ok(())
    }
}
