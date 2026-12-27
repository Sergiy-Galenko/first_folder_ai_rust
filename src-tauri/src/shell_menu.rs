//! Native Windows Shell `IContextMenu` popup exposing installed shell extensions
//! (7-Zip, WinRAR, TortoiseGit, OneDrive, PowerToys, Windows Defender, etc.).
use crate::platform;
use anyhow::{Result, ensure};
use std::ffi::c_void;
use windows::{
    Win32::{
        Foundation::{HWND, POINT},
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoTaskMemFree, CoUninitialize},
        UI::{
            Shell::{
                BHID_SFUIObject, CMF_EXPLORE, CMF_NORMAL, CMIC_MASK_PTINVOKE,
                CMINVOKECOMMANDINFOEX, Common::ITEMIDLIST, IContextMenu,
                SHCreateShellItemArrayFromIDLists, SHParseDisplayName,
            },
            WindowsAndMessaging::{
                CreatePopupMenu, DestroyMenu, GetCursorPos, SW_SHOWNORMAL, TPM_LEFTALIGN,
                TPM_RETURNCMD, TPM_RIGHTBUTTON, TrackPopupMenuEx,
            },
        },
    },
    core::{HSTRING, PCSTR, PCWSTR},
};

struct Pidl(*mut ITEMIDLIST);
impl Drop for Pidl {
    fn drop(&mut self) {
        // SAFETY: allocated by SHParseDisplayName.
        unsafe { CoTaskMemFree(Some(self.0.cast())) };
    }
}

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

/// Shows the native Windows context menu for `paths` at screen coordinates `(x, y)`.
/// Must run on the owning window's STA thread.
pub fn show(hwnd_raw: usize, paths: &[String], x: i32, y: i32) -> Result<bool> {
    ensure!(!paths.is_empty(), "Виберіть файли • Select files");
    let _com = ComSta::enter()?;
    let mut pidls = Vec::with_capacity(paths.len());
    for p in paths {
        platform::path(p)?;
        let mut raw = std::ptr::null_mut();
        unsafe {
            SHParseDisplayName(&HSTRING::from(p), None, &mut raw, 0, None)?;
        }
        pidls.push(Pidl(raw));
    }
    let ptrs: Vec<*const ITEMIDLIST> = pidls.iter().map(|p| p.0.cast_const()).collect();
    // SAFETY: all PIDLs outlive the shell item array and context menu invocation.
    let array = unsafe { SHCreateShellItemArrayFromIDLists(&ptrs)? };
    let menu: IContextMenu = unsafe { array.BindToHandler(None, &BHID_SFUIObject)? };
    let hmenu = unsafe { CreatePopupMenu()? };
    struct MenuGuard(windows::Win32::UI::WindowsAndMessaging::HMENU);
    impl Drop for MenuGuard {
        fn drop(&mut self) {
            let _ = unsafe { DestroyMenu(self.0) };
        }
    }
    let _guard = MenuGuard(hmenu);

    let first_cmd = 1u32;
    let last_cmd = 0x7FFFu32;
    unsafe {
        menu.QueryContextMenu(hmenu, 0, first_cmd, last_cmd, CMF_NORMAL | CMF_EXPLORE)
            .ok()?;
    }

    let mut pt = POINT { x, y };
    let _ = unsafe { GetCursorPos(&mut pt) };
    let hwnd = HWND(hwnd_raw as *mut c_void);
    let chosen = unsafe {
        TrackPopupMenuEx(
            hmenu,
            (TPM_LEFTALIGN | TPM_RIGHTBUTTON | TPM_RETURNCMD).0,
            pt.x,
            pt.y,
            hwnd,
            None,
        )
    };
    if chosen.0 <= 0 {
        return Ok(false);
    }
    const CMIC_MASK_UNICODE: u32 = 0x0000_4000;
    let offset = (chosen.0 as u32).saturating_sub(first_cmd);
    let invoke = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: CMIC_MASK_UNICODE | CMIC_MASK_PTINVOKE,
        hwnd,
        lpVerb: PCSTR(offset as usize as *const u8),
        lpVerbW: PCWSTR(offset as usize as *const u16),
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: pt,
        ..Default::default()
    };
    unsafe {
        menu.InvokeCommand(&invoke as *const _ as *const _)?;
    }
    Ok(true)
}
