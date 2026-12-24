use anyhow::{Result, bail, ensure};
use contracts::Entry;
use std::os::windows::io::AsRawHandle;
use std::{
    fs,
    os::windows::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
};
use windows::{
    Win32::{
        Storage::FileSystem::*,
        UI::{Shell::*, WindowsAndMessaging::SW_SHOWNORMAL},
    },
    core::{HSTRING, PCWSTR, w},
};

/// Tauri sets the small title bar icon. Use the bundled ICO for the large
/// window icon that Windows requests for the taskbar and Alt+Tab.
pub fn set_taskbar_icon(window: &tauri::WebviewWindow) {
    use windows_sys::Win32::{
        System::LibraryLoader::GetModuleHandleW,
        UI::WindowsAndMessaging::{ICON_BIG, IDI_APPLICATION, LoadIconW, SendMessageW, WM_SETICON},
    };
    let Ok(hwnd) = window.hwnd() else { return };
    // SAFETY: setup runs on the UI thread with a live window. Tauri embeds
    // the icon as IDI_APPLICATION. LoadIconW returns a shared, process-lived icon.
    unsafe {
        let module = GetModuleHandleW(std::ptr::null());
        if !module.is_null() {
            let icon = LoadIconW(module, IDI_APPLICATION);
            if !icon.is_null() {
                SendMessageW(hwnd.0, WM_SETICON, ICON_BIG as usize, icon as isize);
            }
        }
    }
}

pub fn path(s: &str) -> Result<&Path> {
    let p = Path::new(s);
    ensure!(
        p.is_absolute()
            && !s.contains('\0')
            && !s.starts_with(r"\\.\")
            && !s.starts_with(r"\\?\")
            && !s.contains('/')
            && !s.get(2..).unwrap_or(s).contains(':')
            && !s.split('\\').any(|s| s == ".." || s == "."),
        "Некоректний шлях • Invalid path"
    );
    Ok(p)
}
pub fn string(p: &Path) -> Result<String> {
    Ok(p.to_str()
        .ok_or_else(|| anyhow::anyhow!("Unsupported UTF-16"))?
        .to_owned())
}
pub fn places() -> Vec<(String, String)> {
    let mut v = vec![];
    for (k, p) in [
        ("house", dirs::home_dir()),
        ("monitor", dirs::desktop_dir()),
        ("download", dirs::download_dir()),
        ("file-text", dirs::document_dir()),
        ("image", dirs::picture_dir()),
        ("music", dirs::audio_dir()),
        ("video", dirs::video_dir()),
    ] {
        if let Some(p) = p.filter(|p| p.is_dir())
            && let Ok(s) = string(&p)
        {
            v.push((k.to_owned(), s))
        }
    }
    v
}
pub fn drives() -> impl Iterator<Item = String> {
    // SAFETY: the drive mask has no arguments or owned handles.
    let mask = unsafe { GetLogicalDrives() };
    (0..26)
        .filter(move |i| mask & (1 << i) != 0)
        .map(|i| format!("{}:\\", (b'A' + i) as char))
}
pub fn entry(p: &Path) -> Result<Entry> {
    from_metadata(p, fs::symlink_metadata(p)?)
}
pub fn from_metadata(p: &Path, m: fs::Metadata) -> Result<Entry> {
    let date = |t: std::io::Result<std::time::SystemTime>| {
        t.map(|x| {
            chrono::DateTime::<chrono::Local>::from(x)
                .format("%Y-%m-%d %H:%M")
                .to_string()
        })
        .unwrap_or_default()
    };
    Ok(Entry {
        path: string(p)?,
        name: p
            .file_name()
            .unwrap_or(p.as_os_str())
            .to_string_lossy()
            .into(),
        dir: m.is_dir(),
        ext: p
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_lowercase(),
        attr: m.file_attributes(),
        size: (!m.is_dir()).then_some(m.len()),
        modified: date(m.modified()),
        created: date(m.created()),
        version: format!(
            "{}:{}:{}:{}",
            m.creation_time(),
            m.last_write_time(),
            m.file_size(),
            m.file_attributes()
        ),
        tags: String::new(),
    })
}
pub fn identity(p: &Path) -> Result<String> {
    let f = fs::OpenOptions::new()
        .access_mode(0)
        .custom_flags(0x02200000)
        .open(p)?;
    let mut info = BY_HANDLE_FILE_INFORMATION::default();
    // SAFETY: f owns the live handle and info is a writable stack value.
    unsafe {
        GetFileInformationByHandle(
            windows::Win32::Foundation::HANDLE(f.as_raw_handle()),
            &mut info,
        )?;
    }
    // NTFS can preserve the old name's creation timestamp during a rapid rename.
    // Timestamps belong to version checks, never the physical object ID.
    ensure!(
        info.nFileIndexHigh != 0 || info.nFileIndexLow != 0,
        "File ID unavailable"
    );
    Ok(format!(
        "{}-{}-{}",
        info.dwVolumeSerialNumber, info.nFileIndexHigh, info.nFileIndexLow
    ))
}
pub fn launch(s: &str, properties: bool) -> Result<()> {
    if s != "shell:RecycleBinFolder" {
        let p = path(s)?;
        ensure!(
            p.exists() && (!s.starts_with(r"\\") || properties),
            "Лише локальні файли • Local files only"
        );
    }
    let file = HSTRING::from(s);
    // SAFETY: all strings live across the calls. No parameters or command interpreter.
    unsafe {
        if properties {
            ensure!(
                SHObjectProperties(None, SHOP_FILEPATH, &file, PCWSTR::null()).as_bool(),
                "Properties unavailable"
            )
        } else if ShellExecuteW(
            None,
            w!("open"),
            &file,
            PCWSTR::null(),
            PCWSTR::null(),
            SW_SHOWNORMAL,
        )
        .0 as isize
            <= 32
        {
            bail!("Не вдалося відкрити • Open failed")
        }
    }
    Ok(())
}
pub fn move_new(a: &Path, b: &Path) -> Result<()> {
    let (a, b) = (HSTRING::from(a.as_os_str()), HSTRING::from(b.as_os_str()));
    // SAFETY: live null-terminated strings. No replacement or cross-volume fallback.
    unsafe {
        MoveFileExW(&a, &b, MOVEFILE_WRITE_THROUGH)?;
    }
    Ok(())
}
pub fn guarded(p: &Path) -> Result<PathBuf> {
    for a in p.ancestors() {
        if a.try_exists()? {
            ensure!(
                fs::symlink_metadata(a)?.file_attributes() & 0x400 == 0,
                "Reparse point • Операцію заблоковано"
            )
        }
    }
    Ok(p.to_path_buf())
}

pub fn available(dir: &Path) -> Result<u64> {
    Ok(capacity(dir)?.0)
}
pub fn capacity(dir: &Path) -> Result<(u64, u64)> {
    let mut total = 0;
    let p = HSTRING::from(dir.as_os_str());
    let mut n = 0;
    // SAFETY: the output points to an initialized local and p survives the call.
    unsafe { GetDiskFreeSpaceExW(&p, Some(&mut n), Some(&mut total), None)? }
    Ok((n, total))
}
pub fn clipboard(items: Option<(Vec<Entry>, bool)>) -> Result<(Vec<Entry>, bool)> {
    use clipboard_win::{Clipboard, raw};
    let err = |e: clipboard_win::ErrorCode| anyhow::anyhow!("Clipboard: {e}");
    let _guard = Clipboard::new_attempts(10).map_err(err)?;
    let effect = raw::register_format("Preferred DropEffect")
        .ok_or_else(|| anyhow::anyhow!("DropEffect"))?
        .get();
    if let Some((files, cut)) = items {
        ensure!(!files.is_empty(), "Selection");
        let paths = files
            .iter()
            .map(|e| path(&e.path).and_then(string))
            .collect::<Result<Vec<_>>>()?;
        raw::set_file_list(&paths).map_err(err)?;
        raw::set_without_clear(effect, &(if cut { 2u32 } else { 1 }).to_le_bytes()).map_err(err)?;
        return Ok(Default::default());
    }
    let mut names = Vec::new();
    raw::get_file_list(&mut names).map_err(err)?;
    let mut data = [0; 4];
    let cut = raw::get(effect, &mut data).is_ok() && u32::from_le_bytes(data) == 2;
    Ok((
        names
            .iter()
            .map(|s| entry(path(s)?))
            .collect::<Result<_>>()?,
        cut,
    ))
}

pub struct Watch {
    handle: isize,
    day: chrono::NaiveDate,
    started: std::time::Instant,
}
impl Watch {
    pub fn new(q: &contracts::Query) -> Option<Self> {
        if q.scope == 2 || q.path.starts_with('@') {
            return None;
        }
        let search =
            crate::search::Search::parse(&q.text, chrono::Local::now().date_naive()).ok()?;
        let folder = HSTRING::from(search.root.as_ref().unwrap_or(&q.path));
        // SAFETY: string remains alive, we uniquely own the returned notification handle.
        let h = unsafe {
            FindFirstChangeNotificationW(
                &folder,
                q.scope == 1 || search.root.is_some(),
                FILE_NOTIFY_CHANGE_FILE_NAME
                    | FILE_NOTIFY_CHANGE_DIR_NAME
                    | FILE_NOTIFY_CHANGE_SIZE
                    | FILE_NOTIFY_CHANGE_LAST_WRITE
                    | FILE_NOTIFY_CHANGE_ATTRIBUTES,
            )
        }
        .ok()?;
        Some(Self {
            handle: h.0 as isize,
            day: chrono::Local::now().date_naive(),
            started: std::time::Instant::now(),
        })
    }
    pub fn changed(&self) -> bool {
        use windows::Win32::{
            Foundation::{HANDLE, WAIT_TIMEOUT},
            System::Threading::WaitForSingleObject,
        };
        // SAFETY: the owning Watch is borrowed for this zero-time poll.
        let state = unsafe { WaitForSingleObject(HANDLE(self.handle as _), 0) };
        state != WAIT_TIMEOUT
            || self.day != chrono::Local::now().date_naive()
            || self.started.elapsed().as_secs() > 120
    }
}
impl Drop for Watch {
    fn drop(&mut self) {
        // SAFETY: the notification handle was created by this Watch and is closed once.
        let _ = unsafe {
            FindCloseChangeNotification(windows::Win32::Foundation::HANDLE(self.handle as _))
        };
    }
}
