//! Outgoing drags use Shell data objects. The clipboard is never modified and
//! the target is offered COPY only, so Viter never retires the original.
use std::sync::atomic::{AtomicBool, Ordering};
use windows::{
    Win32::{
        Foundation::{
            DRAGDROP_S_CANCEL, DRAGDROP_S_DROP, DRAGDROP_S_USEDEFAULTCURSORS, HWND, POINT, S_OK,
        },
        System::{
            Com::{CoTaskMemFree, IDataObject},
            Ole::{
                DROPEFFECT, DROPEFFECT_COPY, DoDragDrop, IDropSource, IDropSource_Impl,
                OleInitialize, OleUninitialize,
            },
            SystemServices::{MK_LBUTTON, MODIFIERKEYS_FLAGS},
        },
        UI::{
            Input::KeyboardAndMouse::{GetAsyncKeyState, VK_ESCAPE, VK_LBUTTON, VK_RBUTTON},
            Shell::{
                BHID_DataObject, Common::ITEMIDLIST, SHCreateShellItemArrayFromIDLists,
                SHParseDisplayName,
            },
            WindowsAndMessaging::{
                GA_ROOT, GetAncestor, GetCursorPos, GetForegroundWindow, GetSystemMetrics,
                SM_SWAPBUTTON, WindowFromPoint,
            },
        },
    },
    core::{BOOL, HRESULT, HSTRING, implement},
};

const UNAVAILABLE: &str = "Не вдалося почати перетягування|Could not start the drag";
const INVALID: &str = "Виберіть наявні файли або папки|Select existing files or folders";
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn shell_error(e: windows::core::Error) -> String {
    let code = e.code().0 as u32;
    format!("Помилка перетягування (0x{code:08X})|Drag failed (0x{code:08X})")
}

struct Apartment;
impl Apartment {
    fn enter() -> Result<Self, String> {
        // SAFETY: each successful initialization, including S_FALSE on
        // WebView2's existing STA, has a matching uninitialize on this thread.
        unsafe { OleInitialize(None) }.map_err(shell_error)?;
        Ok(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { OleUninitialize() }
    }
}

struct Item(*mut ITEMIDLIST);
// SAFETY: an absolute PIDL is immutable, process-local task-allocator data,
// not a COM interface. Ownership transfers once, from the worker to the STA.
unsafe impl Send for Item {}
impl Drop for Item {
    fn drop(&mut self) {
        // SAFETY: this allocation was handed to us by SHParseDisplayName.
        unsafe { CoTaskMemFree(Some(self.0.cast())) }
    }
}
impl Item {
    fn parse(path: &str) -> Result<Self, String> {
        let file = crate::platform::path(path).map_err(|_| INVALID)?;
        if file.parent().is_none() || file.symlink_metadata().is_err() {
            return Err(INVALID.into());
        }
        let mut pidl = std::ptr::null_mut();
        // SAFETY: the NUL-terminated name and output slot outlive the call.
        unsafe { SHParseDisplayName(&HSTRING::from(path), None, &mut pidl, 0, None) }
            .map_err(shell_error)?;
        Ok(Self(pidl))
    }
}

fn data_object(items: &[Item]) -> Result<IDataObject, String> {
    if items.is_empty() || items.len() > u32::MAX as usize {
        return Err(INVALID.into());
    }
    let ids: Vec<_> = items.iter().map(|item| item.0.cast_const()).collect();
    // SAFETY: all PIDLs are absolute and live throughout both calls. Shell
    // produces CF_HDROP even when the files have different parent folders.
    let array = unsafe { SHCreateShellItemArrayFromIDLists(&ids) }.map_err(shell_error)?;
    unsafe { array.BindToHandler(None, &BHID_DataObject) }.map_err(shell_error)
}

fn held(owner: usize) -> bool {
    // GetAsyncKeyState reports the physical mouse buttons, even in left-handed mode.
    unsafe {
        let key = if GetSystemMetrics(SM_SWAPBUTTON) == 0 {
            VK_LBUTTON
        } else {
            VK_RBUTTON
        };
        GetForegroundWindow().0 as usize == owner
            && GetAsyncKeyState(key.0.into()) < 0
            && GetAsyncKeyState(VK_ESCAPE.0.into()) >= 0
    }
}

#[implement(IDropSource)]
struct Source {
    owner: usize,
}
impl IDropSource_Impl for Source_Impl {
    fn QueryContinueDrag(&self, escape: BOOL, keys: MODIFIERKEYS_FLAGS) -> HRESULT {
        if escape.as_bool() {
            return DRAGDROP_S_CANCEL;
        }
        if keys.contains(MK_LBUTTON) {
            return S_OK;
        }
        // A drag that loops back into the source must not reach Tauri's
        // incoming drop listener and start an unintended copy.
        let mut pt = POINT::default();
        unsafe {
            if GetCursorPos(&mut pt).is_err()
                || GetAncestor(WindowFromPoint(pt), GA_ROOT) == HWND(self.owner as _)
            {
                return DRAGDROP_S_CANCEL;
            }
        }
        DRAGDROP_S_DROP
    }

    fn GiveFeedback(&self, _: DROPEFFECT) -> HRESULT {
        DRAGDROP_S_USEDEFAULTCURSORS
    }
}

fn perform(owner: usize, items: Vec<Item>) -> Result<bool, String> {
    if !held(owner) {
        return Ok(false);
    }
    let _ole = Apartment::enter()?;
    let data = data_object(&items)?;
    let source: IDropSource = Source { owner }.into();
    let mut effect = DROPEFFECT::default();
    if !held(owner) {
        return Ok(false);
    }
    // SAFETY: this runs on the owning window's STA. Both interfaces stay
    // alive while OLE pumps messages until release or Escape.
    let status = unsafe { DoDragDrop(&data, &source, DROPEFFECT_COPY, &mut effect) };
    status.ok().map_err(shell_error)?;
    Ok(status == DRAGDROP_S_DROP && effect == DROPEFFECT_COPY)
}

pub async fn start(window: tauri::WebviewWindow, paths: Vec<String>) -> Result<bool, String> {
    let owner = window.hwnd().map_err(|_| UNAVAILABLE)?.0 as usize;
    if !held(owner) || ACTIVE.swap(true, Ordering::AcqRel) {
        return Ok(false);
    }
    struct Guard;
    impl Drop for Guard {
        fn drop(&mut self) {
            ACTIVE.store(false, Ordering::Release);
        }
    }
    let guard = Guard;
    // Shell parsing may contact the filesystem. Keep that off the UI thread.
    let items = tauri::async_runtime::spawn_blocking(move || {
        let _ole = Apartment::enter()?;
        let mut items = Vec::with_capacity(paths.len());
        for path in paths {
            if !held(owner) {
                return Ok::<_, String>(None);
            }
            items.push(Item::parse(&path)?);
        }
        Ok(Some(items))
    })
    .await
    .map_err(|_| UNAVAILABLE)??;
    let Some(items) = items else { return Ok(false) };
    let (send, mut receive) = tauri::async_runtime::channel(1);
    window
        .run_on_main_thread(move || {
            let _guard = guard;
            let _ = send.try_send(perform(owner, items));
        })
        .map_err(|_| UNAVAILABLE)?;
    receive.recv().await.ok_or(UNAVAILABLE)?
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::{
        System::{
            Com::{DVASPECT_CONTENT, FORMATETC, TYMED_HGLOBAL},
            Ole::{CF_HDROP, ReleaseStgMedium},
        },
        UI::Shell::{DragQueryFileW, HDROP},
    };

    #[test]
    fn rejects_missing_virtual_and_relative_items() {
        let root = tempfile::tempdir().unwrap();
        assert!(Item::parse(&root.path().join("missing").to_string_lossy()).is_err());
        for input in ["", "@recent", "foo.txt", r"C:\", r"C:\foo\..\bar"] {
            assert!(Item::parse(input).is_err());
        }
        assert!(data_object(&[]).is_err());
    }

    #[test]
    fn source_cancels_on_escape_and_waits_while_held() {
        let source: IDropSource = Source { owner: 0 }.into();
        unsafe {
            assert_eq!(
                source.QueryContinueDrag(true, MK_LBUTTON),
                DRAGDROP_S_CANCEL
            );
            assert_eq!(source.QueryContinueDrag(false, MK_LBUTTON), S_OK);
            assert_eq!(
                source.GiveFeedback(DROPEFFECT_COPY),
                DRAGDROP_S_USEDEFAULTCURSORS
            );
        }
    }

    #[test]
    fn shell_passes_unicode_files_and_folders_as_hdrop() -> anyhow::Result<()> {
        let root = tempfile::tempdir()?;
        let folder = root.path().join("Проєкт А");
        let file = folder.join("план & notes.txt");
        std::fs::create_dir(&folder)?;
        std::fs::write(&file, b"viter")?;
        let _ole = Apartment::enter().unwrap();
        let items = [&folder, &file].map(|p| Item::parse(p.to_str().unwrap()).unwrap());
        let data = data_object(&items).unwrap();
        let format = FORMATETC {
            cfFormat: CF_HDROP.0,
            dwAspect: DVASPECT_CONTENT.0,
            lindex: -1,
            tymed: TYMED_HGLOBAL.0 as u32,
            ..Default::default()
        };
        // SAFETY: CF_HDROP is requested as HGLOBAL. Release the storage
        // medium exactly once after DragQueryFileW finishes reading it.
        let names = unsafe {
            let mut medium = data.GetData(&format)?;
            let drop = HDROP(medium.u.hGlobal.0);
            let names: Vec<_> = (0..DragQueryFileW(drop, u32::MAX, None))
                .map(|index| {
                    let mut name = vec![0; DragQueryFileW(drop, index, None) as usize + 1];
                    let len = DragQueryFileW(drop, index, Some(&mut name));
                    String::from_utf16_lossy(&name[..len as usize])
                })
                .collect();
            ReleaseStgMedium(&mut medium);
            names
        };
        assert_eq!(names, [folder.to_string_lossy(), file.to_string_lossy()]);
        assert_eq!(std::fs::read(file)?, b"viter");
        Ok(())
    }
}
