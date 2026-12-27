//! Per-user Windows File Explorer integration: optional default folder handler
//! (HKCU, no admin required, with rollback) and optional global Win+E hotkey hook.
use anyhow::{Result, ensure};
use contracts::IntegrationStatus;
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    os::windows::process::CommandExt,
    process::Command,
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicIsize, AtomicU32, Ordering},
    },
};
use windows_sys::Win32::{
    Foundation::{LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LWIN, VK_RWIN},
        WindowsAndMessaging::{
            CallNextHookEx, DispatchMessageW, GetMessageW, KBDLLHOOKSTRUCT, MSG,
            PostThreadMessageW, SetWindowsHookExW, TranslateMessage, UnhookWindowsHookEx,
            WH_KEYBOARD_LL, WM_KEYDOWN, WM_QUIT, WM_SYSKEYDOWN,
        },
    },
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const DIR_SHELL_KEY: &str = r"HKCU\Software\Classes\Directory\shell";
const VITER_VERB_KEY: &str = r"HKCU\Software\Classes\Directory\shell\ViterFiles";
const VITER_CMD_KEY: &str = r"HKCU\Software\Classes\Directory\shell\ViterFiles\command";
const PREV_HANDLER_PREF: &str = "integration.prev_folder_handler";
const WIN_E_PREF: &str = "integration.win_e";

static HOOK_ACTIVE: AtomicBool = AtomicBool::new(false);
static HOOK_THREAD_ID: AtomicU32 = AtomicU32::new(0);
static HOOK_HANDLE: AtomicIsize = AtomicIsize::new(0);
static WIN_E_TRIGGERED: AtomicBool = AtomicBool::new(false);

fn reg_query_default(key: &str) -> Option<String> {
    let out = Command::new("reg.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .args(["query", key, "/ve"])
        .output()
        .ok()?;
    if !out.status.success() {
        return None;
    }
    let text = String::from_utf8_lossy(&out.stdout);
    for line in text.lines() {
        let trimmed = line.trim();
        if let Some((_, rest)) = trimmed.split_once("REG_SZ") {
            let val = rest.trim();
            if !val.is_empty() {
                return Some(val.to_owned());
            }
        }
    }
    None
}

pub fn is_default_explorer() -> bool {
    reg_query_default(DIR_SHELL_KEY).is_some_and(|v| v.eq_ignore_ascii_case("ViterFiles"))
}

pub fn status(db: &Connection) -> Result<IntegrationStatus> {
    let prev_handler = db
        .query_row("SELECT v FROM prefs WHERE k=?", [PREV_HANDLER_PREF], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
        .unwrap_or_default();
    Ok(IntegrationStatus {
        default_explorer: is_default_explorer(),
        win_e: HOOK_ACTIVE.load(Ordering::Relaxed),
        prev_handler,
    })
}

pub fn set_default_explorer(db: &Connection, enable: bool) -> Result<IntegrationStatus> {
    if enable {
        let exe = std::env::current_exe()?;
        let exe_str = exe
            .to_str()
            .ok_or_else(|| anyhow::anyhow!("Invalid executable path"))?;
        // Back up previous per-user default verb once so disable always rolls back cleanly.
        if let Some(current) = reg_query_default(DIR_SHELL_KEY)
            && !current.eq_ignore_ascii_case("ViterFiles")
        {
            db.execute(
                "INSERT OR REPLACE INTO prefs VALUES(?,?)",
                params![PREV_HANDLER_PREF, current],
            )?;
        }
        let add_cmd = Command::new("reg.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "add",
                VITER_VERB_KEY,
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                "Open in Viter Files",
                "/f",
            ])
            .status()?;
        ensure!(add_cmd.success(), "Failed to register verb");
        let add_icon = Command::new("reg.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "add",
                VITER_VERB_KEY,
                "/v",
                "Icon",
                "/t",
                "REG_SZ",
                "/d",
                exe_str,
                "/f",
            ])
            .status()?;
        ensure!(add_icon.success(), "Failed to set verb icon");
        let cmd_value = format!("\"{exe_str}\" \"%V\"");
        let add_exec = Command::new("reg.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "add",
                VITER_CMD_KEY,
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                &cmd_value,
                "/f",
            ])
            .status()?;
        ensure!(add_exec.success(), "Failed to register command");
        let set_def = Command::new("reg.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args([
                "add",
                DIR_SHELL_KEY,
                "/ve",
                "/t",
                "REG_SZ",
                "/d",
                "ViterFiles",
                "/f",
            ])
            .status()?;
        ensure!(set_def.success(), "Failed to set default handler");
    } else {
        let prev = db
            .query_row("SELECT v FROM prefs WHERE k=?", [PREV_HANDLER_PREF], |r| {
                r.get::<_, String>(0)
            })
            .optional()?
            .unwrap_or_default();
        if prev.is_empty() {
            let _ = Command::new("reg.exe")
                .creation_flags(CREATE_NO_WINDOW)
                .args(["delete", DIR_SHELL_KEY, "/ve", "/f"])
                .status();
        } else {
            let _ = Command::new("reg.exe")
                .creation_flags(CREATE_NO_WINDOW)
                .args([
                    "add",
                    DIR_SHELL_KEY,
                    "/ve",
                    "/t",
                    "REG_SZ",
                    "/d",
                    &prev,
                    "/f",
                ])
                .status();
        }
        let _ = Command::new("reg.exe")
            .creation_flags(CREATE_NO_WINDOW)
            .args(["delete", VITER_VERB_KEY, "/f"])
            .status();
        db.execute("DELETE FROM prefs WHERE k=?", [PREV_HANDLER_PREF])?;
    }
    status(db)
}

unsafe extern "system" fn keyboard_proc(code: i32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if code >= 0 && matches!(wparam as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
        // SAFETY: Windows supplies a valid KBDLLHOOKSTRUCT pointer when code >= 0.
        let kb = unsafe { &*(lparam as *const KBDLLHOOKSTRUCT) };
        let win_down = unsafe {
            GetAsyncKeyState(i32::from(VK_LWIN)) < 0 || GetAsyncKeyState(i32::from(VK_RWIN)) < 0
        };
        if win_down && kb.vkCode == u32::from(b'E') {
            if !WIN_E_TRIGGERED.swap(true, Ordering::AcqRel) {
                std::thread::spawn(|| {
                    if let Ok(exe) = std::env::current_exe() {
                        let _ = Command::new(exe).spawn();
                    }
                    std::thread::sleep(std::time::Duration::from_millis(350));
                    WIN_E_TRIGGERED.store(false, Ordering::Release);
                });
            }
            return 1;
        }
    }
    unsafe {
        CallNextHookEx(
            HOOK_HANDLE.load(Ordering::Relaxed) as _,
            code,
            wparam,
            lparam,
        )
    }
}

#[derive(Default)]
pub struct WinEHook {
    lock: Mutex<()>,
}

impl WinEHook {
    pub fn restore_from_db(&self, db: &Connection) {
        let enabled = db
            .query_row("SELECT v FROM prefs WHERE k=?", [WIN_E_PREF], |r| {
                r.get::<_, String>(0)
            })
            .optional()
            .ok()
            .flatten()
            .is_some_and(|v| v == "1");
        if enabled {
            let _ = self.set_enabled(db, true);
        }
    }

    pub fn set_enabled(&self, db: &Connection, enable: bool) -> Result<IntegrationStatus> {
        let _guard = self.lock.lock().unwrap();
        if enable {
            if !HOOK_ACTIVE.load(Ordering::Relaxed) {
                let (tx, rx) = std::sync::mpsc::channel();
                std::thread::Builder::new()
                    .name("viter-win-e".into())
                    .spawn(move || {
                        let tid =
                            unsafe { windows_sys::Win32::System::Threading::GetCurrentThreadId() };
                        HOOK_THREAD_ID.store(tid, Ordering::Release);
                        let hook = unsafe {
                            SetWindowsHookExW(
                                WH_KEYBOARD_LL,
                                Some(keyboard_proc),
                                std::ptr::null_mut(),
                                0,
                            )
                        };
                        if hook.is_null() {
                            let _ = tx.send(false);
                            return;
                        }
                        HOOK_HANDLE.store(hook as isize, Ordering::Release);
                        HOOK_ACTIVE.store(true, Ordering::Release);
                        let _ = tx.send(true);
                        let mut msg = MSG::default();
                        while unsafe { GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) } > 0 {
                            unsafe {
                                TranslateMessage(&msg);
                                DispatchMessageW(&msg);
                            }
                        }
                        unsafe {
                            UnhookWindowsHookEx(hook);
                        }
                        HOOK_HANDLE.store(0, Ordering::Release);
                        HOOK_ACTIVE.store(false, Ordering::Release);
                        HOOK_THREAD_ID.store(0, Ordering::Release);
                    })?;
                ensure!(
                    rx.recv_timeout(std::time::Duration::from_secs(2))
                        .unwrap_or(false),
                    "Не вдалося увімкнути глобальну клавішу Win+E|Could not register Win+E hook"
                );
            }
            db.execute("INSERT OR REPLACE INTO prefs VALUES(?, '1')", [WIN_E_PREF])?;
        } else {
            self.stop();
            db.execute("DELETE FROM prefs WHERE k=?", [WIN_E_PREF])?;
        }
        status(db)
    }

    pub fn stop(&self) {
        let tid = HOOK_THREAD_ID.load(Ordering::Acquire);
        if tid != 0 {
            unsafe {
                PostThreadMessageW(tid, WM_QUIT, 0, 0);
            }
        }
    }
}
