use super::*;
use std::{
    cmp::Reverse,
    collections::{BTreeMap, BinaryHeap, HashMap, HashSet},
    os::windows::fs::MetadataExt,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    time::SystemTime,
};
#[derive(Default)]
pub struct Scanner {
    gate: Mutex<()>,
    cancel: AtomicBool,
    count: AtomicUsize,
    hashed: AtomicUsize,
}
type Ranked = BinaryHeap<Reverse<(u64, PathBuf)>>;
fn rank(rows: &mut Ranked, size: u64, p: &Path) {
    if rows.len() < 200 || size > rows.peek().unwrap().0.0 {
        rows.push(Reverse((size, p.to_owned())));
        if rows.len() > 200 {
            rows.pop();
        }
    }
}
fn sorted(rows: Ranked) -> Vec<(u64, String)> {
    rows.into_sorted_vec()
        .into_iter()
        .map(|Reverse((size, p))| (size, p.display().to_string()))
        .collect()
}
fn category(p: &Path) -> &'static str {
    match p
        .extension()
        .unwrap_or_default()
        .to_string_lossy()
        .to_ascii_lowercase()
        .as_str()
    {
        "png" | "jpg" | "jpeg" | "webp" | "gif" | "avif" | "bmp" | "heic" | "tiff" | "svg"
        | "raw" => "Images",
        "mp4" | "mov" | "avi" | "mkv" | "webm" | "m4v" => "Video",
        "mp3" | "wav" | "flac" | "ogg" | "aac" | "m4a" => "Audio",
        "zip" | "rar" | "7z" | "gz" | "tar" | "iso" => "Archives",
        "txt" | "doc" | "docx" | "pdf" | "xlsx" | "xls" | "ppt" | "pptx" | "csv" | "odt" | "md" => {
            "Documents"
        }
        "exe" | "dll" | "msi" | "sys" => "Programs",
        "rs" | "js" | "py" | "cs" | "cpp" | "java" | "ts" | "html" | "css" | "json" => "Code",
        _ => "Other",
    }
}
impl Scanner {
    pub fn stop(&self) {
        self.cancel.store(true, Relaxed)
    }
    fn check(&self) -> Result<()> {
        ensure!(!self.cancel.load(Relaxed), "Скасовано • Cancelled");
        Ok(())
    }
    pub fn progress(&self) -> Value {
        json!([self.count.load(Relaxed), self.hashed.load(Relaxed)])
    }
    pub fn run(&self, root: &Path, duplicates: bool, days: u32) -> Result<Value> {
        let _guard = self.gate.try_lock().map_err(|_| anyhow::anyhow!("Busy"))?;
        self.cancel.store(false, Relaxed);
        self.count.store(0, Relaxed);
        self.hashed.store(0, Relaxed);
        let (mut biggest, mut old, mut folders, mut tiles) =
            (Ranked::new(), Ranked::new(), Ranked::new(), Ranked::new());
        let mut categories = BTreeMap::new();
        let mut empty = Vec::new();
        let mut groups: HashMap<u64, Vec<PathBuf>> = HashMap::new();
        let (mut total, mut files, mut skipped, mut empty_count, mut stale) =
            (0u64, 0usize, 0usize, 0usize, 0usize);
        let mut walk = walkdir::WalkDir::new(root)
            .follow_root_links(false)
            .min_depth(1)
            .into_iter();
        let mut children = HashMap::new();
        let now = SystemTime::now();
        // Complete folders when the traversal leaves them. No second read_dir pass.
        let mut stack: Vec<(PathBuf, u64, bool)> = Vec::new();
        let mut finish = |stack: &mut Vec<(PathBuf, u64, bool)>,
                          folders: &mut Ranked,
                          children: &mut HashMap<PathBuf, u64>,
                          tiles: &mut Ranked| {
            let (p, n, is_empty) = stack.pop().unwrap();
            if is_empty {
                empty_count += 1;
                if empty.len() < 200 {
                    empty.push(p.display().to_string())
                }
            }
            rank(folders, n, &p);
            if let Some((_, parent, _)) = stack.last_mut() {
                *parent += n
            } else {
                rank(tiles, n, &p);
                if children.len() < 10000 {
                    children.insert(p, n);
                }
            }
        };
        while let Some(next) = walk.next() {
            self.check()?;
            let Ok(d) = next else {
                if let Some((_, _, empty)) = stack.last_mut() {
                    *empty = false
                }
                skipped += 1;
                continue;
            };
            self.count.fetch_add(1, Relaxed);
            while stack.len() >= d.depth() {
                finish(&mut stack, &mut folders, &mut children, &mut tiles);
            }
            if let Some((_, _, empty)) = stack.last_mut() {
                *empty = false
            }
            let p = d.path();
            let Ok(m) = d.metadata() else {
                if d.file_type().is_dir() {
                    walk.skip_current_dir()
                }
                skipped += 1;
                continue;
            };
            if m.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
                if d.file_type().is_dir() {
                    walk.skip_current_dir()
                }
                skipped += 1;
                continue;
            }
            if m.is_dir() {
                stack.push((p.to_owned(), 0, true));
                continue;
            }
            let n = m.len();
            files += 1;
            total += n;
            if let Some((_, parent, _)) = stack.last_mut() {
                *parent += n
            } else {
                rank(&mut tiles, n, p)
            }
            *categories.entry(category(p)).or_insert(0u64) += n;
            rank(&mut biggest, n, p);
            if m.accessed()
                .ok()
                .and_then(|t| now.duration_since(t).ok())
                .is_some_and(|d| d.as_secs() / 86400 >= days.max(1) as u64)
            {
                stale += 1;
                rank(&mut old, n, p)
            }
            if duplicates && n > 0 && files <= 250000 {
                groups.entry(n).or_default().push(p.to_owned())
            }
        }
        while !stack.is_empty() {
            finish(&mut stack, &mut folders, &mut children, &mut tiles);
        }
        let mut matches = vec![];
        let mut copies = 0;
        let mut redundant = 0;
        let mut buf = vec![0u8; 256 * 1024];
        for (size, paths) in groups.into_iter().filter(|(_, g)| g.len() > 1) {
            let mut hashes: HashMap<_, String> = HashMap::new();
            let mut ids = HashSet::new();
            for p in paths {
                self.check()?;
                self.hashed.fetch_add(1, Relaxed);
                let result = (|| -> Result<_> {
                    let e = entry(&p)?;
                    ensure!(e.local() && e.size == Some(size), "Changed");
                    if !ids.insert(identity(&p)?) {
                        return Ok(None);
                    }
                    let mut h = blake3::Hasher::new();
                    let mut f = File::open(&p)?;
                    loop {
                        self.check()?;
                        let n = f.read(&mut buf)?;
                        if n == 0 {
                            break;
                        }
                        h.update(&buf[..n]);
                    }
                    ensure!(entry(&p)?.version == e.version, "Changed");
                    Ok(Some(h.finalize()))
                })();
                match result {
                    Ok(Some(key)) => match hashes.entry(key) {
                        std::collections::hash_map::Entry::Occupied(v) => {
                            copies += 1;
                            redundant += size;
                            if matches.len() < 200 {
                                matches.push((size, v.get().clone(), p.display().to_string()))
                            }
                        }
                        std::collections::hash_map::Entry::Vacant(v) => {
                            v.insert(p.display().to_string());
                        }
                    },
                    Ok(None) => (),
                    Err(_) => skipped += 1,
                }
            }
        }
        self.check()?;
        let sizes: BTreeMap<_, _> = children
            .into_iter()
            .map(|(p, n)| (p.display().to_string(), n))
            .collect();
        Ok(
            json!({"root":root.display().to_string(),"sizes":sizes,"tiles":sorted(tiles),"total":total,"files":files,"skipped":skipped,"categories":categories,"largest":sorted(biggest),"folders":sorted(folders),"empty":empty,"emptyCount":empty_count,"old":sorted(old),"stale":stale,"matches":matches,"copies":copies,"redundant":redundant,"limited":duplicates && files>250000}),
        )
    }
}

pub fn history(db: &Db, private: bool) -> Result<Value> {
    let now = chrono::Utc::now().timestamp();
    let mut results = vec![];
    for root in drives() {
        let (mut free, mut total) = (0, 0);
        let name = windows::core::HSTRING::from(&root);
        // SAFETY: drive letter and both output pointers remain valid throughout the call.
        if unsafe {
            windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(
                &name,
                Some(&mut free),
                Some(&mut total),
                None,
            )
        }
        .is_err()
            || total == 0
        {
            continue;
        }
        let mut series = vec![];
        if !private {
            let db = db.lock().unwrap();
            let conn = db.as_ref().unwrap();
            conn.execute_batch("CREATE TABLE IF NOT EXISTS space(drive TEXT, hour INTEGER, free INTEGER, PRIMARY KEY(drive,hour))")?;
            conn.execute(
                "INSERT OR IGNORE INTO space VALUES(?,?,?)",
                rusqlite::params![root, now / 3600, free],
            )?;
            conn.execute("DELETE FROM space WHERE hour < ?", [now / 3600 - 24 * 90])?;
            series = conn
                .prepare("SELECT hour*3600,free FROM space WHERE drive=? ORDER BY hour")?
                .query_map([&root], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, u64>(1)?)))?
                .collect::<rusqlite::Result<Vec<_>>>()?;
        }
        series.push((now, free));
        results.push(json!({"root":root,"total":total,"free":free,"series":series}));
    }
    Ok(json!(results))
}

pub fn smart() -> Result<Value> {
    let script = r#"[Console]::OutputEncoding=[Text.UTF8Encoding]::new($false)
$predict=@(Get-CimInstance -Namespace root/wmi -ClassName MSStorageDriver_FailurePredictStatus -ErrorAction SilentlyContinue | Select-Object InstanceName,PredictFailure,Reason)
$drives=@(Get-PhysicalDisk -ErrorAction Stop | ForEach-Object {
  $r=$_ | Get-StorageReliabilityCounter -ErrorAction SilentlyContinue
  [pscustomobject]@{number=$_.DeviceId; bus="$($_.BusType)"; name=$_.FriendlyName; type="$($_.MediaType)"; health="$($_.HealthStatus)"; size=$_.Size; temp=$r.Temperature; wear=$r.Wear; hours=$r.PowerOnHours; readErrors=$r.ReadErrorsUncorrected; writeErrors=$r.WriteErrorsUncorrected}
})
@{drives=$drives;predict=$predict} | ConvertTo-Json -Compress -Depth 4"#;
    let data = capture(console::powershell().args(["-Command", script]))?;
    let mut report: Value = serde_json::from_str(data.trim_start_matches('\u{feff}'))?;
    if let Some(drives) = report["drives"].as_array_mut() {
        for drive in drives {
            if drive["bus"] == "NVMe"
                && let Some(id) = drive["number"].as_str().and_then(|s| s.parse::<u32>().ok())
            {
                let _ = nvme_health(id, drive);
            }
        }
    }
    Ok(report)
}

fn nvme_health(id: u32, drive: &mut Value) -> Result<()> {
    use std::os::windows::{fs::OpenOptionsExt, io::AsRawHandle};
    use windows_sys::Win32::{
        Storage::Nvme::{NVME_HEALTH_INFO_LOG as Log, NVME_LOG_PAGE_HEALTH_INFO},
        System::{IO::DeviceIoControl, Ioctl::*},
    };
    let handle = File::options()
        .access_mode(0)
        .share_mode(3)
        .open(format!(r"\\.\PhysicalDrive{id}"))?;
    const HEADER: usize = size_of::<STORAGE_PROTOCOL_SPECIFIC_DATA>();
    const LEN: usize = 8 + HEADER + size_of::<Log>();
    let mut buf = [0u32; LEN / 4];
    buf[..8].copy_from_slice(&[
        StorageDeviceProtocolSpecificProperty as u32,
        0,
        ProtocolTypeNvme as u32,
        NVMeDataTypeLogPage as u32,
        NVME_LOG_PAGE_HEALTH_INFO as u32,
        0,
        HEADER as u32,
        size_of::<Log>() as u32,
    ]);
    let mut returned = 0;
    let ptr = buf.as_mut_ptr().cast();
    // SAFETY: synchronous buffered property query with one initialized DWORD-aligned buffer.
    let ok = unsafe {
        DeviceIoControl(
            handle.as_raw_handle(),
            IOCTL_STORAGE_QUERY_PROPERTY,
            ptr,
            LEN as u32,
            ptr,
            LEN as u32,
            &mut returned,
            std::ptr::null_mut(),
        )
    };
    let start = 8 + buf[6] as usize;
    ensure!(
        ok != 0
            && returned as usize <= LEN
            && start >= 8 + HEADER
            && start + size_of::<Log>() <= returned as usize
            && buf[7] >= size_of::<Log>() as u32
            && buf[2] == ProtocolTypeNvme as u32,
        "NVMe health unavailable"
    );
    // SAFETY: the returned bytes cover one complete Log containing only integer fields.
    let log = unsafe {
        buf.as_ptr()
            .cast::<u8>()
            .add(start)
            .cast::<Log>()
            .read_unaligned()
    };
    let kelvin = u16::from_le_bytes(log.Temperature);
    if (200..500).contains(&kelvin) {
        drive["temp"] = json!(i32::from(kelvin) - 273);
    }
    drive["wear"] = json!(log.PercentageUsed);
    drive["hours"] = json!(u128::from_le_bytes(log.PowerOnHours).to_string());
    drive["mediaErrors"] = json!(u128::from_le_bytes(log.MediaErrors).to_string());
    drive["spare"] = json!(log.AvailableSpare);
    Ok(())
}
