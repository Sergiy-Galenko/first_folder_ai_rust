//! Native Windows `IFileOperation` integration:
//! - Move items to the standard Windows Recycle Bin
//! - Native copy/move with Windows progress dialog, UAC elevation, folder merge,
//!   and optional backup copy before replacing an existing file.
use crate::platform;
use anyhow::{Result, ensure};
use contracts::Entry;
use std::{fs, path::Path};
use windows::{
    Win32::{
        System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize,
        },
        UI::Shell::{
            FOF_ALLOWUNDO, FOF_NOCONFIRMMKDIR, FOF_RENAMEONCOLLISION, FOFX_RECYCLEONDELETE,
            FileOperation, IFileOperation, IShellItem, SHCreateItemFromParsingName,
        },
    },
    core::HSTRING,
};

struct ComSta;
impl ComSta {
    fn enter() -> Result<Self> {
        // SAFETY: STA apartment is balanced on drop on the same thread.
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}
impl Drop for ComSta {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

fn shell_item(p: &str) -> Result<IShellItem> {
    let h = HSTRING::from(p);
    // SAFETY: NUL-terminated path lives for the duration of the call.
    Ok(unsafe { SHCreateItemFromParsingName(&h, None)? })
}

fn create_backup(dst: &Path) -> Result<()> {
    if !dst.is_file() {
        return Ok(());
    }
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S").to_string();
    let name = dst
        .file_name()
        .map(|n| n.to_string_lossy().to_string())
        .unwrap_or_default();
    let backup_name = format!("{name}.viter-bak-{stamp}");
    let backup_path = dst.with_file_name(backup_name);
    fs::copy(dst, backup_path)?;
    Ok(())
}

/// Moves existing local files/folders to the standard Windows Recycle Bin via `IFileOperation`.
pub fn recycle(items: &[Entry]) -> Result<usize> {
    ensure!(!items.is_empty(), "Виберіть файли • Select files");
    let _com = ComSta::enter()?;
    // SAFETY: FileOperation CLSID runs in-process on this STA thread.
    let op: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL)? };
    unsafe {
        op.SetOperationFlags(FOF_ALLOWUNDO | FOFX_RECYCLEONDELETE | FOF_NOCONFIRMMKDIR)?;
    }
    let mut queued = 0usize;
    for e in items {
        platform::path(&e.path)?;
        let item = shell_item(&e.path)?;
        unsafe {
            op.DeleteItem(&item, None)?;
        }
        queued += 1;
    }
    unsafe {
        op.PerformOperations()?;
    }
    Ok(queued)
}

/// Copies or moves files/folders using native Windows `IFileOperation`
/// (native progress dialog, UAC elevation prompt when needed, folder merging).
/// When `backup` is true, creates a `.viter-bak-<timestamp>` copy before replacing
/// any conflicting file at the destination.
pub fn transfer(sources: &[Entry], dest_dir: &str, is_move: bool, backup: bool) -> Result<usize> {
    ensure!(!sources.is_empty(), "Виберіть файли • Select files");
    let dest_path = platform::path(dest_dir)?;
    ensure!(
        dest_path.is_dir(),
        "Папку не знайдено • Destination folder missing"
    );

    if backup {
        for e in sources {
            if !e.dir {
                let target = dest_path.join(&e.name);
                if target.is_file() {
                    create_backup(&target)?;
                }
            }
        }
    }

    let _com = ComSta::enter()?;
    let op: IFileOperation = unsafe { CoCreateInstance(&FileOperation, None, CLSCTX_ALL)? };
    let flags = if backup {
        FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR
    } else {
        FOF_ALLOWUNDO | FOF_NOCONFIRMMKDIR | FOF_RENAMEONCOLLISION
    };
    unsafe {
        op.SetOperationFlags(flags)?;
    }
    let dest_item = shell_item(dest_dir)?;
    let mut queued = 0usize;
    for e in sources {
        platform::path(&e.path)?;
        let item = shell_item(&e.path)?;
        unsafe {
            if is_move {
                op.MoveItem(&item, &dest_item, None, None)?;
            } else {
                op.CopyItem(&item, &dest_item, None, None)?;
            }
        }
        queued += 1;
    }
    unsafe {
        op.PerformOperations()?;
    }
    Ok(queued)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn backup_creates_sibling_copy_preserving_original_contents() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let target = dir.path().join("notes.txt");
        fs::write(&target, b"original-version")?;
        create_backup(&target)?;
        let backups: Vec<_> = fs::read_dir(dir.path())?
            .flatten()
            .filter(|e| e.file_name().to_string_lossy().contains(".viter-bak-"))
            .collect();
        assert_eq!(backups.len(), 1);
        assert_eq!(fs::read(backups[0].path())?, b"original-version");
        Ok(())
    }
}
