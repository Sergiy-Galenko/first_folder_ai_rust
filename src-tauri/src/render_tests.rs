//! Opt-in render smoke test. Only the app's own WebView in a fresh fixture.
use std::{thread, time::Duration};
use webview2_com::{
    CapturePreviewCompletedHandler,
    Microsoft::Web::WebView2::Win32::COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
};
use windows_next::{Win32::UI::Shell::SHCreateStreamOnFileEx, core::HSTRING};
pub fn start(w: tauri::WebviewWindow) {
    let Some(root) = super::fixture() else { return };
    thread::spawn(move || {
        thread::sleep(Duration::from_secs(2));
        // Network traffic and the download test are opt-in and confined to the fixture.
        let updates = std::env::var_os("VITER_UPDATE_SMOKE").is_some();
        let cases = if std::env::var_os("VITER_FEATURE_SMOKE").is_some() {
            vec![
                (
                    "content",
                    1280,
                    800,
                    r#"window.dispatchEvent(new KeyboardEvent('keydown',{key:'F',code:'KeyF',shiftKey:true,ctrlKey:true}))"#,
                ),
                (
                    "results",
                    1280,
                    800,
                    r#"document.querySelector('#value').value='двійкового пошуку';document.querySelector('#file-type').value='docx';document.querySelector('#date-from').value='2020-01-01';document.querySelector('#max-size').value='1';document.querySelector('#apply').click()"#,
                ),
                (
                    "session",
                    1280,
                    800,
                    r#"document.querySelector('[data-act=split]').click();document.querySelector('[data-act="activate:1"]').click();document.querySelector('[data-act=newtab]').click()"#,
                ),
                ("restored", 1280, 800, "window.location.reload()"),
                (
                    "palette",
                    1280,
                    800,
                    r#"window.dispatchEvent(new KeyboardEvent('keydown',{key:'k',code:'KeyK',ctrlKey:true}))"#,
                ),
                (
                    "shortcut",
                    1280,
                    800,
                    r#"document.querySelector('.cmd[data-act=keys]').click();document.querySelector('[data-act="shortcut:content"]').click();document.querySelector('#value').dispatchEvent(new KeyboardEvent('keydown',{bubbles:true,key:'g',code:'KeyG',ctrlKey:true,shiftKey:true}))"#,
                ),
                (
                    "custom",
                    1280,
                    800,
                    r#"document.querySelector('#apply').click();document.querySelector('#dialog [data-act=cancel]').click();window.dispatchEvent(new KeyboardEvent('keydown',{key:'g',code:'KeyG',ctrlKey:true,shiftKey:true}))"#,
                ),
                (
                    "plan",
                    1280,
                    800,
                    r#"document.querySelector('#dialog [data-act=cancel]').click();document.querySelector('[data-act=split]').click();document.querySelector('[data-act=clear]')?.click();const s=document.querySelector('#search');s.value='Полонина';s.dispatchEvent(new Event('input',{bubbles:true}))"#,
                ),
                (
                    "duplicate",
                    1280,
                    800,
                    r#"document.querySelector('[data-row="0"]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,button:2}));setTimeout(()=>document.querySelector('#dialog [data-act=duplicate]')?.click(),160)"#,
                ),
                (
                    "conflicts",
                    1280,
                    800,
                    r#"document.querySelector('#destination').value+='\\Зображення';document.querySelector('[data-act=destination]').click();document.querySelector('[data-act=compareplan]')?.click()"#,
                ),
                (
                    "skipped",
                    1280,
                    800,
                    r#"document.querySelector('.pair-options button:last-child').click();document.querySelector('.conflict-dialog .primary').click()"#,
                ),
                (
                    "trash",
                    1280,
                    800,
                    r#"document.querySelector('.planner [data-act=cancel]').click();window.dispatchEvent(new KeyboardEvent('keydown',{key:'Delete',code:'Delete'}))"#,
                ),
                (
                    "recycled",
                    1280,
                    800,
                    r#"const src=document.querySelector('.planner .step b')?.title;if(src===window.fixtureImage&&document.querySelector('.planner .trash-note'))document.querySelector('.planner [data-act=execute]').click()"#,
                ),
                (
                    "undo",
                    1280,
                    800,
                    r#"document.querySelector('#dialog [data-act=cancel]')?.click();window.dispatchEvent(new KeyboardEvent('keydown',{key:'z',code:'KeyZ',ctrlKey:true}))"#,
                ),
                (
                    "returned",
                    1280,
                    800,
                    r#"const dest=document.querySelector('.planner .step small')?.textContent;if(dest==='→ '+window.fixtureImage)document.querySelector('.planner [data-act=execute]').click()"#,
                ),
                (
                    "many",
                    1280,
                    800,
                    r#"document.querySelector('#dialog [data-act=cancel]')?.click();const s=document.querySelector('#search');s.value='name:Test';s.dispatchEvent(new Event('input',{bubbles:true}))"#,
                ),
                (
                    "first-page",
                    1280,
                    800,
                    r#"window.dispatchEvent(new KeyboardEvent('keydown',{key:'a',code:'KeyA',ctrlKey:true}));window.dispatchEvent(new KeyboardEvent('keydown',{key:'Delete',code:'Delete'}))"#,
                ),
                (
                    "next-page",
                    1280,
                    800,
                    r#"document.querySelector('[data-act=next-steps]')?.click()"#,
                ),
            ]
        } else if updates {
            vec![
                (
                    "updates",
                    1280,
                    800,
                    r#"document.querySelector('aside [data-act=updates]')?.click()"#,
                ),
                (
                    "transfer",
                    1280,
                    800,
                    r#"document.querySelector('[data-act="download-update:0"]')?.click()"#,
                ),
                ("verified", 1280, 800, ""),
                (
                    "download-folder",
                    1280,
                    800,
                    r#"document.querySelector('[data-act="show-update"]')?.click()"#,
                ),
            ]
        } else {
            vec![
                (
                    "context",
                    1280,
                    800,
                    r#"document.querySelector('[data-row="0"]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,button:2,clientX:401,clientY:226}))"#,
                ),
                (
                    "open-folder-with",
                    1280,
                    800,
                    r#"document.querySelector('#dialog [data-act=openwith]')?.click()"#,
                ),
                (
                    "open-file-with",
                    1280,
                    800,
                    r#"document.querySelector('[data-act=cancel]')?.click();document.querySelector('[data-row][title$=".txt"]').dispatchEvent(new MouseEvent('contextmenu',{bubbles:true,button:2}));setTimeout(()=>document.querySelector('#dialog [data-act=openwith]')?.click(),180)"#,
                ),
                (
                    "tuning",
                    1280,
                    800,
                    "document.querySelector('[data-act=settings]')?.click();document.querySelector('.auto-tuning summary')?.click()",
                ),
                (
                    "list",
                    1440,
                    900,
                    "if(!document.querySelector('.right'))document.querySelector('[data-act=info]')?.click();document.querySelector('[data-act=settings]')?.click();document.querySelector('[data-act=\"theme:1\"]')?.click();document.querySelector('[data-act=cancel]')?.click();document.querySelector('[data-row=\"5\"]')?.click()",
                ),
                (
                    "dual",
                    1440,
                    900,
                    r#"document.querySelector('[data-act=split]')?.click();const s=document.querySelector('#search');s.value='txt';s.dispatchEvent(new Event('input',{bubbles:true}));document.querySelector('[data-act="activate:1"]')?.click()"#,
                ),
                (
                    "storage",
                    1280,
                    800,
                    r#"document.querySelector('[data-act=split]')?.click();document.querySelector('[data-act=clear]')?.click();document.querySelector('#storage')?.click();document.querySelector('#workbench .primary')?.click()"#,
                ),
                (
                    "assistant",
                    1280,
                    800,
                    r#"document.querySelector('.wb-close')?.click();document.querySelector('[data-row][title$=".txt"]')?.click();document.querySelector('#ai-tool')?.click();document.querySelector('#workbench .primary')?.click()"#,
                ),
                (
                    "batch",
                    1280,
                    800,
                    r#"document.querySelector('.wb-close')?.click();document.querySelectorAll('[data-row][title$=".txt"]')[1]?.dispatchEvent(new MouseEvent('click',{bubbles:true,ctrlKey:true}));document.querySelector('#batch-rename')?.click()"#,
                ),
                (
                    "queue",
                    1280,
                    800,
                    r#"document.querySelector('[data-tool=queue]')?.click()"#,
                ),
                (
                    "files",
                    1280,
                    800,
                    r#"document.querySelector('[data-tool=files]')?.click()"#,
                ),
                (
                    "editor",
                    1280,
                    800,
                    r#"document.querySelector('.wb-close')?.click();document.querySelector('[data-row][title$=".txt"]')?.click();document.querySelector('#developer')?.click()"#,
                ),
                (
                    "hex",
                    1280,
                    800,
                    r#"document.querySelector('[data-tool=hex]')?.click()"#,
                ),
                (
                    "git",
                    1280,
                    800,
                    r#"document.querySelector('[data-tool=git]')?.click()"#,
                ),
                (
                    "diff",
                    1280,
                    800,
                    r#"document.querySelector('.wb-files button')?.click()"#,
                ),
                (
                    "sqlite",
                    1280,
                    800,
                    r#"document.querySelector('.wb-close')?.click();document.querySelector('[data-row][title$=".sqlite"]')?.click();document.querySelector('#developer')?.click()"#,
                ),
                (
                    "json",
                    1280,
                    800,
                    r#"document.querySelector('.wb-close')?.click();document.querySelector('[data-row][title$=".json"]')?.click();document.querySelector('#developer')?.click()"#,
                ),
                (
                    "plugins",
                    1280,
                    800,
                    r#"document.querySelector('[data-tool=plugins]')?.click();document.querySelector('.wb-main .wb-row button:last-child')?.click()"#,
                ),
                (
                    "drives",
                    1280,
                    800,
                    r#"document.querySelector('[data-tool=drives]')?.click()"#,
                ),
                (
                    "grid",
                    1280,
                    720,
                    "document.querySelector('.wb-close')?.click();document.querySelector('[data-act=\"mode:1\"]')?.click();document.querySelector('[data-act=settings]')?.click();document.querySelector('[data-act=\"theme:2\"]')?.click();document.querySelector('[data-act=cancel]')?.click()",
                ),
                (
                    "document",
                    1280,
                    720,
                    r#"document.querySelector('[data-act="info"]')?.click();document.querySelector('[data-act="mode:3"]')?.click();document.querySelector('[data-row][title$=".docx"]')?.click()"#,
                ),
                (
                    "narrow",
                    640,
                    480,
                    "document.querySelector('[data-act=\"mode:0\"]')?.click()",
                ),
                (
                    "organize",
                    1440,
                    900,
                    r#"let first=true;for (const item of document.querySelectorAll('#list0 [data-row]')) if(/\.(pdf|zip|png|jpg)$/i.test(item.title)){item.dispatchEvent(new MouseEvent('click',{bubbles:true,ctrlKey:!first}));first=false};setTimeout(()=>document.querySelector('[data-act="organize"]')?.click(),100)"#,
                ),
                (
                    "clear",
                    1280,
                    720,
                    "document.querySelector('[data-act=cancel]')?.click();",
                ),
                (
                    "search",
                    1280,
                    720,
                    "const s=document.querySelector('#search');s.value='Їжак';s.dispatchEvent(new Event('input',{bubbles:true}))",
                ),
                (
                    "quick",
                    1280,
                    720,
                    "document.querySelector('[data-row=\"0\"]')?.click();window.dispatchEvent(new KeyboardEvent('keydown',{key:' ',code:'Space'}))",
                ),
            ]
        };
        for (name, width, height, script) in cases {
            w.set_size(tauri::LogicalSize::new(width, height)).unwrap();
            if name == "recycled" {
                let path = root.join("Files").join("Полонина.png");
                w.eval(format!("window.fixtureImage={}", serde_json::json!(path)))
                    .unwrap();
            }
            if name == "list" || name == "tuning" {
                w.eval("document.querySelector('[data-act=cancel]')?.click()")
                    .unwrap();
            }
            for part in script.split_inclusive("click();") {
                w.eval(format!("(()=>{{{part}}})()")).unwrap();
                thread::sleep(Duration::from_millis(140));
            }
            if name == "verified" {
                for _ in 0..50 {
                    if std::fs::read_dir(root.join("Files").join("Viter Files")).is_ok_and(
                        |mut files| {
                            files.any(|f| {
                                f.is_ok_and(|e| e.path().extension().is_some_and(|s| s == "exe"))
                            })
                        },
                    ) {
                        break;
                    }
                    thread::sleep(Duration::from_millis(300));
                }
            }
            thread::sleep(Duration::from_millis(
                if matches!(name, "updates" | "restored" | "first-page") {
                    3500
                } else {
                    700
                },
            ));
            let path = root.join(format!("{name}.png"));
            let (send, rx) = std::sync::mpsc::channel();
            w.with_webview(move |wv| {
                // SAFETY: capture on the owning UI thread. COM retains references through completion.
                unsafe {
                    let stream = SHCreateStreamOnFileEx(
                        &HSTRING::from(path.as_os_str()),
                        0x1012,
                        0,
                        true,
                        None,
                    )
                    .unwrap();
                    let callback =
                        CapturePreviewCompletedHandler::create(Box::new(move |result| {
                            let _ = send.send(result);
                            Ok(())
                        }));
                    wv.controller()
                        .CoreWebView2()
                        .unwrap()
                        .CapturePreview(
                            COREWEBVIEW2_CAPTURE_PREVIEW_IMAGE_FORMAT_PNG,
                            &stream,
                            &callback,
                        )
                        .unwrap();
                }
            })
            .unwrap();
            rx.recv_timeout(Duration::from_secs(6)).unwrap().unwrap();
        }
        let _ = w.close();
    });
}
