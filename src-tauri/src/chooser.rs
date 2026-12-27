use crate::platform;
use anyhow::{Result, ensure};
use std::{path::Path, process::Command};
use windows::{
    Win32::{
        Foundation::{ERROR_CANCELLED, HWND},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::{Controls::Dialogs::*, Shell::*},
    },
    core::{HRESULT, HSTRING, PWSTR, w},
};

fn command(exe: &str, target: &Path) -> Result<Command> {
    let app = platform::path(exe)?;
    ensure!(
        !exe.starts_with(r"\\")
            && app.is_file()
            && app
                .extension()
                .is_some_and(|s| s.eq_ignore_ascii_case("exe")),
        "Виберіть локальний файл .exe|Choose a local .exe file"
    );
    let mut cmd = Command::new(app);
    cmd.arg(target);
    Ok(cmd)
}

pub fn open(owner: usize, target: &str, browse: bool) -> Result<()> {
    let path = platform::path(target)?;
    ensure!(
        !target.starts_with(r"\\") && path.exists(),
        "Виберіть локальний файл або папку|Choose a local file or folder"
    );
    if !browse && path.is_dir() {
        return platform::launch(target, false);
    }
    let hwnd = HWND(owner as _);
    // This blocking worker owns the COM apartment for the duration of the modal dialog.
    unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
    let result = if browse {
        pick(hwnd, path)
    } else {
        system(hwnd, target)
    };
    unsafe { CoUninitialize() };
    result
}

fn system(hwnd: HWND, target: &str) -> Result<()> {
    let file = HSTRING::from(target);
    let info = OPENASINFO {
        pcszFile: windows::core::PCWSTR(file.as_ptr()),
        oaifInFlags: OAIF_EXEC | OAIF_HIDE_REGISTRATION,
        ..Default::default()
    };
    // The filename stays alive until the dialog closes.
    match unsafe { SHOpenWithDialog(Some(hwnd), &info) } {
        Err(e) if e.code() != HRESULT::from_win32(ERROR_CANCELLED.0) => Err(e.into()),
        _ => Ok(()),
    }
}

fn pick(hwnd: HWND, target: &Path) -> Result<()> {
    let mut buffer = vec![0u16; 32768];
    let mut dialog = OPENFILENAMEW {
        lStructSize: size_of::<OPENFILENAMEW>() as u32,
        hwndOwner: hwnd,
        lpstrFilter: w!("Застосунки / Apps (*.exe)\0*.exe\0"),
        lpstrTitle: w!("Виберіть застосунок / Choose an app"),
        lpstrFile: PWSTR(buffer.as_mut_ptr()),
        nMaxFile: buffer.len() as u32,
        Flags: OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR | OFN_EXPLORER,
        ..Default::default()
    };
    // The dialog writes at most nMaxFile UTF-16 units into the owned buffer.
    if !unsafe { GetOpenFileNameW(&mut dialog) }.as_bool() {
        let error = unsafe { CommDlgExtendedError() }.0;
        ensure!(error == 0, "Application picker error {error}");
        return Ok(());
    }
    let end = buffer.iter().position(|x| *x == 0).unwrap_or(buffer.len());
    command(&String::from_utf16(&buffer[..end])?, target)?.spawn()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picker_passes_one_literal_argument() -> Result<()> {
        let root = tempfile::tempdir()?;
        let exe = root.path().join("Test App.EXE");
        std::fs::write(&exe, [])?;
        for name in ["Моя папка & (1)", "Документ %PATH% & 2.txt"] {
            let item = root.path().join(name);
            let cmd = command(&platform::string(&exe)?, &item)?;
            assert_eq!(cmd.get_program(), exe.as_os_str());
            assert_eq!(cmd.get_args().collect::<Vec<_>>(), [item.as_os_str()]);
        }
        Ok(())
    }
    #[test]
    fn picker_rejects_scripts_and_missing_targets() -> Result<()> {
        let script = tempfile::Builder::new().suffix(".cmd").tempfile()?;
        assert!(command(&platform::string(script.path())?, script.path()).is_err());
        assert!(open(0, &platform::string(&script.path().join("missing"))?, true).is_err());
        Ok(())
    }
}
