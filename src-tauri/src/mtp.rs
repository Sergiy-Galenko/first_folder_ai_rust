//! Enumerates connected MTP / portable USB devices (Android, iPhone, cameras)
//! exposed under "This PC" via Windows Shell `IShellFolder`.
use anyhow::{Result, ensure};
use contracts::MtpDevice;
use windows::{
    Win32::{
        Foundation::HWND,
        System::{
            Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
            SystemServices::SFGAO_FILESYSTEM,
        },
        UI::Shell::{
            Common::{ITEMIDLIST, STRRET},
            IShellFolder, SHCONTF_FOLDERS, SHGDN_FORPARSING, SHGDN_NORMAL, SHGetDesktopFolder,
            SHParseDisplayName, StrRetToBSTR,
        },
    },
    core::{BSTR, HSTRING},
};

struct ComSta;
impl ComSta {
    fn enter() -> Result<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok()? };
        Ok(Self)
    }
}
impl Drop for ComSta {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

/// Lists non-filesystem portable/MTP devices currently visible under "This PC".
pub fn list_devices() -> Vec<MtpDevice> {
    list_devices_inner().unwrap_or_default()
}

fn strret_to_string(mut sr: STRRET, pidl: *const ITEMIDLIST) -> String {
    let mut bstr = BSTR::default();
    if unsafe { StrRetToBSTR(&mut sr, Some(pidl), &mut bstr) }.is_ok() {
        bstr.to_string()
    } else {
        String::new()
    }
}

fn list_devices_inner() -> Result<Vec<MtpDevice>> {
    let _com = ComSta::enter()?;
    let desktop: IShellFolder = unsafe { SHGetDesktopFolder()? };
    let mut computer_pidl = std::ptr::null_mut();
    let computer_name = HSTRING::from("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}");
    unsafe {
        SHParseDisplayName(&computer_name, None, &mut computer_pidl, 0, None)?;
    }
    struct PidlGuard(*mut ITEMIDLIST);
    impl Drop for PidlGuard {
        fn drop(&mut self) {
            unsafe { CoTaskMemFree(Some(self.0.cast())) };
        }
    }
    let _guard = PidlGuard(computer_pidl);

    let folder: IShellFolder = unsafe { desktop.BindToObject(computer_pidl, None)? };
    let mut enum_id = None;
    unsafe {
        folder
            .EnumObjects(HWND::default(), SHCONTF_FOLDERS.0 as u32, &mut enum_id)
            .ok()?;
    }
    let Some(enum_id) = enum_id else {
        return Ok(Vec::new());
    };
    let mut out = Vec::new();
    let mut buf = [std::ptr::null_mut(); 16];
    loop {
        let mut fetched = 0u32;
        let hr = unsafe { enum_id.Next(&mut buf, Some(&mut fetched)) };
        if fetched == 0 || hr.is_err() {
            break;
        }
        for &pidl in &buf[..fetched as usize] {
            let _item_guard = PidlGuard(pidl);
            let mut attrs = SFGAO_FILESYSTEM.0;
            let _ = unsafe { folder.GetAttributesOf(&[pidl.cast_const()], &mut attrs) };
            // Skip ordinary filesystem drives (`C:\`, `D:\`), keep portable/MTP devices.
            if attrs & SFGAO_FILESYSTEM.0 != 0 {
                continue;
            }
            let mut display_sr = STRRET::default();
            if unsafe { folder.GetDisplayNameOf(pidl, SHGDN_NORMAL, &mut display_sr) }.is_err() {
                continue;
            }
            let mut parse_sr = STRRET::default();
            if unsafe { folder.GetDisplayNameOf(pidl, SHGDN_FORPARSING, &mut parse_sr) }.is_err() {
                continue;
            }
            let name = strret_to_string(display_sr, pidl);
            let parsing = strret_to_string(parse_sr, pidl);
            if !name.is_empty() && !parsing.is_empty() && parsing.starts_with("::{") {
                out.push(MtpDevice {
                    name,
                    path: format!("::{{20D04FE0-3AEA-1069-A2D8-08002B30309D}}\\{parsing}"),
                });
            }
        }
    }
    Ok(out)
}

/// Opens a validated shell MTP device path in Windows Explorer.
pub fn open_device(shell_path: &str) -> Result<()> {
    ensure!(
        shell_path.starts_with("::{20D04FE0-3AEA-1069-A2D8-08002B30309D}\\")
            && !shell_path.contains('\0'),
        "Некоректний шлях пристрою • Invalid device path"
    );
    crate::platform::launch(shell_path, false)
}
