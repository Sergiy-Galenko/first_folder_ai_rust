//! A move between volumes cannot be an atomic rename. Publish a complete,
//! verified copy first, then unlink only the exact objects we copied. An
//! interruption can leave duplicates, but never triggers recursive removal.
use super::*;
use std::{
    ffi::OsString,
    os::windows::{ffi::OsStringExt, fs::OpenOptionsExt, io::AsRawHandle},
};
use windows::{
    Win32::{
        Foundation::{ERROR_HANDLE_EOF, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED, HANDLE},
        Storage::FileSystem::*,
    },
    core::HSTRING,
};

pub(super) fn different(src: &Path, dst: &Path) -> Result<bool> {
    let root = |p: &Path| -> Result<String> {
        Ok(string(p.ancestors().last().context("Root")?)?.to_lowercase())
    };
    Ok(root(src)? != root(dst)?)
}

struct Copied {
    relative: PathBuf,
    src_id: String,
    dst_id: String,
    src_version: String,
    dst_version: String,
    dir: bool,
}

pub(super) fn streams(p: &Path) -> Result<Vec<OsString>> {
    let mut data = WIN32_FIND_STREAM_DATA::default();
    let ptr = std::ptr::from_mut(&mut data).cast();
    let mut names = Vec::new();
    // SAFETY: every call writes into the same live buffer. There are no
    // fallible early returns between obtaining the find handle and closing it.
    unsafe {
        let find = match FindFirstStreamW(
            &HSTRING::from(p.as_os_str()),
            FindStreamInfoStandard,
            ptr,
            None,
        ) {
            Ok(h) => h,
            Err(e)
                if [
                    ERROR_HANDLE_EOF,
                    ERROR_INVALID_PARAMETER,
                    ERROR_NOT_SUPPORTED,
                ]
                .iter()
                .any(|code| e.code() == code.to_hresult()) =>
            {
                return Ok(names);
            }
            Err(e) => return Err(e.into()),
        };
        loop {
            let n = data
                .cStreamName
                .iter()
                .position(|&u| u == 0)
                .unwrap_or(data.cStreamName.len());
            let name = OsString::from_wide(&data.cStreamName[..n]);
            if name != "::$DATA" {
                names.push(name);
            }
            if let Err(e) = FindNextStreamW(find, ptr) {
                FindClose(find)?;
                ensure!(e.code() == ERROR_HANDLE_EOF.to_hresult(), "{e}");
                break;
            }
        }
    }
    names.sort();
    Ok(names)
}
fn stream(p: &Path, suffix: &OsString) -> Result<fs::File> {
    let mut path = p.as_os_str().to_os_string();
    path.push(suffix);
    Ok(fs::OpenOptions::new()
        .read(true)
        .share_mode(FILE_SHARE_READ.0 | FILE_SHARE_DELETE.0)
        .open(path)?)
}
fn hold(p: &Path, dir: bool, delete: bool) -> Result<fs::File> {
    let access = if dir { 0 } else { FILE_READ_DATA.0 } | if delete { DELETE.0 } else { 0 };
    Ok(fs::OpenOptions::new()
        .access_mode(access)
        .share_mode(FILE_SHARE_READ.0)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0 | FILE_FLAG_BACKUP_SEMANTICS.0)
        .open(p)?)
}

impl Copied {
    fn validate(&self, src: &Path, dst: &Path) -> Result<()> {
        ensure!(
            identity(&guarded(src)?)? == self.src_id && identity(&guarded(dst)?)? == self.dst_id,
            "Об'єкт змінено • Identity changed"
        );
        if !self.dir {
            ensure!(
                entry(src)?.version == self.src_version && entry(dst)?.version == self.dst_version,
                "Файл змінено • File changed"
            );
        }
        Ok(())
    }
    fn remove_verified(&self, ops: &Operations, src: &Path, dst: &Path) -> Result<()> {
        ops.check_transfer()?;
        // Keep both handles open until marking the source for deletion. A
        // path-based remove here could delete an unrelated replacement.
        let source = hold(src, self.dir, true)?;
        let destination = hold(dst, self.dir, false)?;
        self.validate(src, dst)?;
        let named = streams(src)?;
        ensure!(named == streams(dst)?, "Named streams differ");
        if self.dir {
            ensure!(named.is_empty(), "Directory streams");
        } else {
            ops.verify_bytes(&source, &destination)?;
            for suffix in &named {
                ops.verify_bytes(
                    &stream(src, suffix).context("Named source stream")?,
                    &stream(dst, suffix).context("Named destination stream")?,
                )?;
            }
        }
        ops.check_transfer()?;
        let info = FILE_DISPOSITION_INFO { DeleteFile: true };
        // SAFETY: source owns this handle and the API takes an initialized,
        // fixed-size structure. Windows rejects nonempty directories.
        unsafe {
            SetFileInformationByHandle(
                HANDLE(source.as_raw_handle()),
                FileDispositionInfo,
                std::ptr::from_ref(&info).cast(),
                size_of_val(&info) as u32,
            )?
        };
        drop(source);
        drop(destination);
        Ok(())
    }
}

fn item(root: &Path, rel: &Path) -> PathBuf {
    if rel.as_os_str().is_empty() {
        root.to_path_buf()
    } else {
        root.join(rel)
    }
}
impl Operations {
    fn stage_cross(&self, db: &Db, src: &Path, stage: &Path) -> Result<Vec<Copied>> {
        let mut copied = Vec::new();
        for node in walkdir::WalkDir::new(src)
            .follow_links(false)
            .follow_root_links(false)
        {
            self.check_transfer()?;
            let node = node?;
            let p = node.path();
            let relative = p.strip_prefix(src)?.to_path_buf();
            let dest = item(stage, &relative);
            let e = entry(&guarded(p)?)?;
            ensure!(!undo::is_trash(p) && e.local(), "Archive, offline or link");
            ensure!(
                e.attr & FILE_ATTRIBUTE_READONLY.0 == 0 || e.dir,
                "Read only: {}",
                e.path
            );
            let src_id = identity(p)?;
            guarded(&dest)?;
            if e.dir {
                ensure!(streams(p)?.is_empty(), "Directory streams");
                fs::create_dir(&dest)?;
            } else {
                self.copy_move_file(db, p, &dest)?;
                self.verify_bytes(&fs::File::open(p)?, &fs::File::open(&dest)?)?;
                ensure!(streams(p)? == streams(&dest)?, "Named streams differ");
            }
            ensure!(
                entry(p)?.version == e.version && identity(p)? == src_id,
                "Source changed"
            );
            copied.push(Copied {
                relative,
                src_id,
                dst_id: identity(&dest)?,
                src_version: e.version,
                dst_version: entry(&dest)?.version,
                dir: e.dir,
            });
        }
        Ok(copied)
    }

    pub(super) fn move_across(
        &self,
        db: &Db,
        step: &Step,
        object: &str,
        batch: Option<undo::Batch>,
    ) -> Result<Entry> {
        let src = path(&step.source.path)?;
        let dest = check_dest(&step.dest)?;
        ensure!(
            src.file_name().is_some()
                && !step.source.path.starts_with(r"\\")
                && !step.dest.starts_with(r"\\"),
            "Local items only"
        );
        ensure!(
            available(dest.parent().context("Folder")?)? >= step.source.size.unwrap_or_default(),
            "Disk full"
        );
        let stage = temp_path(&dest);
        let jid = journal(db, "move-stage", &step.source.path, &string(&stage)?)?;
        let copied = self.stage_cross(db, src, &stage)?;
        let root = copied.first().context("Source")?;
        ensure!(
            root.src_id == object && root.src_version == step.source.version,
            "StalePlan"
        );
        for c in &copied {
            self.check_transfer()?;
            c.validate(&item(src, &c.relative), &item(&stage, &c.relative))?;
        }
        self.check_transfer()?;
        move_new(&stage, &dest)?;
        finish(db, jid, "OK")?;
        let moved = entry(&dest)?;
        // Children first. Do not enumerate and delete any new files that have
        // arrived since staging. A failed check keeps all remaining originals.
        for c in copied.iter().rev() {
            c.remove_verified(self, &item(src, &c.relative), &item(&dest, &c.relative))
                .with_context(|| {
                    format!(
                        "Копію створено. Перевірте оригінал • Copy published, check source: {}",
                        item(src, &c.relative).display()
                    )
                })?;
        }
        let mut guard = db.lock().unwrap();
        let tx = guard.as_mut().unwrap().transaction()?;
        {
            let mut update =
                tx.prepare("UPDATE OR REPLACE tags SET path=?,object=? WHERE path=? AND object=?")?;
            for c in &copied {
                update.execute(params![
                    string(&item(&dest, &c.relative))?,
                    c.dst_id,
                    string(&item(src, &c.relative))?,
                    c.src_id
                ])?;
            }
        }
        tx.execute(
            "DELETE FROM catalog.files WHERE path=? OR (path>=? AND path<?)",
            params![
                step.source.path,
                format!("{}\\", step.source.path),
                format!("{}]", step.source.path)
            ],
        )?;
        if let Some(batch) = batch {
            batch.record(&tx, &step.source, object, &moved, &root.dst_id)?;
        }
        tx.commit()?;
        Ok(moved)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn verify_roundtrip(other: &Path) -> Result<()> {
        let d = tempfile::tempdir()?;
        let db = Mutex::new(Some(crate::catalog::database(d.path())?));
        let o = Operations::default();
        let src = d.path().join("Тест");
        let target = other.join("result");
        let file = src.join("report.txt");
        fs::create_dir_all(src.join("empty"))?;
        fs::write(&file, b"hello")?;
        fs::write(format!("{}:note", file.display()), b"additional")?;
        crate::catalog::tag(db.lock().unwrap().as_ref().unwrap(), &entry(&file)?, "test")?;
        let step = Step {
            source: entry(&src)?,
            dest: string(&target)?,
            ..Default::default()
        };
        if different(&src, &target)? {
            let p = o.plan("move".into(), vec![entry(&src)?], vec![string(&target)?])?;
            let res = o.execute(&db, p.id, vec![])?;
            ensure!(res.steps[0].error.is_empty(), "{}", res.steps[0].error);
        } else {
            o.move_across(&db, &step, &identity(&src)?, None)?;
        }
        assert!(!src.exists());
        let newfile = target.join("report.txt");
        assert!(target.join("empty").is_dir());
        assert_eq!(fs::read(&newfile)?, b"hello");
        assert_eq!(
            fs::read(format!("{}:note", newfile.display()))?,
            b"additional"
        );
        let tag: String = db.lock().unwrap().as_ref().unwrap().query_row(
            "SELECT labels FROM tags WHERE object=? AND path=?",
            params![identity(&newfile)?, string(&newfile)?],
            |r| r.get(0),
        )?;
        assert_eq!(tag, "test");
        if different(&target, &src)? {
            let restored = Operations::default();
            let p = restored.undo_plan(&db)?;
            let res = restored.execute(&db, p.id, vec![])?;
            ensure!(res.steps[0].error.is_empty(), "{}", res.steps[0].error);
            assert_eq!(fs::read(&file)?, b"hello");
            assert!(!target.exists());
        }
        Ok(())
    }

    #[test]
    fn stage_and_move_directory() -> Result<()> {
        let target = tempfile::tempdir()?;
        verify_roundtrip(target.path())
    }

    #[test]
    #[ignore = "Requires VITER_TEST_OTHER_VOLUME on a second writable NTFS volume"]
    fn move_and_undo_between_volumes() -> Result<()> {
        let root = std::env::var("VITER_TEST_OTHER_VOLUME")?;
        ensure!(
            different(&std::env::temp_dir(), Path::new(&root))?,
            "Choose a different volume"
        );
        let target = tempfile::Builder::new()
            .prefix("viter-cross-test-")
            .tempdir_in(&root)?;
        verify_roundtrip(target.path())
    }

    #[test]
    fn replaced_or_changed_copy_never_removes_source() -> Result<()> {
        let d = tempfile::tempdir()?;
        let src = d.path().join("file");
        let dst = d.path().join("stage");
        fs::write(&src, b"old")?;
        let db = Mutex::new(Some(crate::catalog::database(d.path())?));
        let o = Operations::default();
        let mut copied = o.stage_cross(&db, &src, &dst)?;
        fs::write(&dst, b"bad")?;
        // Even if size and timestamps matched, content verification is mandatory.
        copied[0].dst_version = entry(&dst)?.version;
        let e = copied[0].remove_verified(&o, &src, &dst).unwrap_err();
        assert!(e.to_string().contains("BLAKE3"), "{e:#}");
        assert_eq!(fs::read(&src)?, b"old");
        o.stop.store(true, Ordering::Relaxed);
        assert!(
            o.stage_cross(&db, &src, &d.path().join("cancelled"))
                .is_err()
        );
        assert_eq!(fs::read(&src)?, b"old");
        Ok(())
    }
}
