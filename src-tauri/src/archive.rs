use super::operations::valid_name;
use super::platform::*;
use anyhow::{Result, ensure};
use contracts::Entry;
use std::{
    fs::{self, File},
    io::{self, Read},
    path::Path,
    sync::atomic::{AtomicBool, Ordering},
};
pub fn pack(files: &[Entry], out: &Path, cancel: &AtomicBool) -> Result<()> {
    let mut z = zip::ZipWriter::new(File::create_new(out)?);
    let mut names = std::collections::HashSet::new();
    for e in files {
        ensure!(!cancel.load(Ordering::Relaxed), "Stopped");
        ensure!(
            names.insert(e.name.to_lowercase()),
            "Однакові імена • Duplicate names"
        );
        valid_name(&e.name)?;
        z.start_file(
            &e.name,
            zip::write::SimpleFileOptions::default().large_file(true),
        )?;
        let p = path(&e.path)?;
        let mut f = File::open(p)?;
        ensure!(
            io::copy(&mut f, &mut z)? == e.size.unwrap_or_default()
                && entry(p)?.version == e.version,
            "Stale"
        );
    }
    z.finish()?.sync_all()?;
    Ok(())
}
const MAX: u64 = 1 << 30;
pub fn unpack(file: &Path, out: &Path, cancel: &AtomicBool) -> Result<()> {
    ensure!(fs::metadata(file)?.len() <= MAX, "ZIP > 1 GiB");
    let mut z = zip::ZipArchive::new(File::open(file)?)?;
    ensure!(z.len() <= 10000, "ZIP > 10 000");
    let mut remaining = MAX;
    let mut names = std::collections::HashSet::new();
    for i in 0..z.len() {
        let f = z.by_index(i)?;
        let name = f.name().trim_end_matches('/');
        ensure!(
            !f.is_symlink()
                && f.enclosed_name().is_some()
                && !name.contains('\\')
                && name.split('/').count() <= 32
                && names.insert(name.to_lowercase()),
            "Небезпечний ZIP • Unsafe ZIP"
        );
        for part in name.split('/') {
            valid_name(part)?
        }
        ensure!(remaining >= f.size(), "ZIP > 1 GiB");
        remaining -= f.size();
    }
    fs::create_dir(out)?;
    for i in 0..z.len() {
        ensure!(!cancel.load(Ordering::Relaxed), "Stopped");
        let f = z.by_index(i)?;
        let dest = out.join(f.name().trim_end_matches('/'));
        guarded(&dest)?;
        if f.is_dir() {
            fs::create_dir_all(dest)?;
            continue;
        }
        fs::create_dir_all(dest.parent().unwrap())?;
        guarded(&dest)?;
        let mut target = File::create_new(&dest)?;
        let len = f.size();
        ensure!(
            io::copy(&mut f.take(len + 1), &mut target)? == len,
            "Size mismatch"
        );
        target.sync_all()?;
    }
    Ok(())
}
