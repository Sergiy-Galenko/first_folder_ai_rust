#![cfg_attr(all(not(test), not(debug_assertions)), windows_subsystem = "windows")]
mod analysis;
mod archive;
mod catalog;
mod chooser;
mod operations;
mod platform;
mod preview;
#[cfg(feature = "render-tests")]
mod render_tests;
mod search;
mod tools;
mod tuning;
mod updates;
use anyhow::{Result, ensure};
use contracts::*;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::sync::{
    Mutex,
    atomic::{AtomicU32, Ordering},
};
use tauri::Manager;
#[derive(Default)]
struct State {
    tools: tools::Workbench,
    updates: updates::Updater,
    db: Mutex<Option<rusqlite::Connection>>,
    latest: [AtomicU32; 2],
    lists: [Mutex<Option<Pages>>; 2],
    watch: [Mutex<Option<platform::Watch>>; 2],
    ops: operations::Operations,
    tuning: Tuning,
    decoders: Vec<Mutex<()>>,
}
impl State {
    fn decoder(&self) -> std::sync::MutexGuard<'_, ()> {
        self.decoders
            .iter()
            .find_map(|slot| slot.try_lock().ok())
            .unwrap_or_else(|| self.decoders[0].lock().unwrap_or_else(|e| e.into_inner()))
    }
}
// Pages travel in order. Transfer ownership instead of keeping a second full
// directory snapshot after the WebView has consumed it.
struct Pages {
    meta: Listing,
    remaining: std::vec::IntoIter<Entry>,
}
impl Pages {
    fn new(mut listing: Listing) -> Self {
        let remaining = std::mem::take(&mut listing.items).into_iter();
        Self {
            meta: listing,
            remaining,
        }
    }
    fn take(&mut self, limit: usize) -> Listing {
        Listing {
            items: self.remaining.by_ref().take(limit).collect(),
            total: self.meta.total,
            omitted: self.meta.omitted,
            filters: std::mem::take(&mut self.meta.filters),
            siblings: std::mem::take(&mut self.meta.siblings),
            id: self.meta.id,
        }
    }
    fn next(slot: &mut Option<Self>, id: u32, start: usize, limit: usize) -> Result<Listing> {
        let pages = slot.as_mut().ok_or_else(|| anyhow::anyhow!("Cancelled"))?;
        ensure!(
            pages.meta.id == id
                && pages.meta.total.checked_sub(pages.remaining.len()) == Some(start),
            "Cancelled"
        );
        let result = pages.take(limit);
        if pages.remaining.len() == 0 {
            *slot = None;
        }
        Ok(result)
    }
}
#[test]
fn page_sequence_and_release() {
    let mut pending = Some(Pages::new(Listing {
        id: 4,
        total: 3,
        items: (0..3)
            .map(|i| Entry {
                name: i.to_string(),
                ..Default::default()
            })
            .collect(),
        filters: vec!["test".into()],
        ..Default::default()
    }));
    let first = Pages::next(&mut pending, 4, 0, 2).unwrap();
    assert_eq!(first.filters, ["test"]);
    assert_eq!(first.items.len(), 2);
    assert!(Pages::next(&mut pending, 3, 2, 2).is_err());
    assert!(Pages::next(&mut pending, 4, 0, 2).is_err());
    let last = Pages::next(&mut pending, 4, 2, 2).unwrap();
    assert_eq!(last.items[0].name, "2");
    assert!(last.filters.is_empty() && pending.is_none());
}

fn listing(state: &State, q: Query) -> Result<Listing> {
    let i = q.pane as usize;
    ensure!(i < 2, "Pane");
    let latest = &state.latest[i];
    {
        let mut slot = state.lists[i].lock().unwrap();
        ensure!(
            latest.fetch_max(q.id, Ordering::Relaxed) <= q.id,
            "Cancelled"
        );
        *slot = None;
    }
    let watch = platform::Watch::new(&q);
    let result = catalog::list_shared(&state.db, q, latest)?;
    let mut slot = state.lists[i].lock().unwrap();
    let id = result.id;
    ensure!(latest.load(Ordering::Relaxed) == id, "Cancelled");
    *state.watch[i].lock().unwrap() = watch;
    *slot = Some(Pages::new(result));
    Pages::next(&mut slot, id, 0, state.tuning.page_size.min(512))
}

// Large responses bypass the intermediate serde_json::Value tree.
fn response(app: tauri::AppHandle, r: Request) -> Result<String> {
    let state = app.state::<State>();
    match r {
        Request::List(q) => Ok(serde_json::to_string(&listing(&state, q)?)?),
        Request::Page(i, id, start) => {
            ensure!(i < 2, "Pane");
            let page = Pages::next(
                &mut state.lists[i as usize].lock().unwrap(),
                id,
                start,
                state.tuning.page_size,
            )?;
            Ok(serde_json::to_string(&page)?)
        }
        Request::Pdf(s, v, i) => {
            let _guard = state.decoder();
            Ok(serde_json::to_string(&preview::pdf(&s, &v, i)?)?)
        }
        Request::Preview(s, v, b) => {
            let _guard = state.decoder();
            Ok(serde_json::to_string(&preview::preview(&s, &v, b)?)?)
        }
        rest => Ok(handle(app, rest)?.to_string()),
    }
}
fn handle(app: tauri::AppHandle, r: Request) -> Result<Value> {
    let state = app.state::<State>();
    let db = || state.db.lock().unwrap();
    Ok(match r {
        Request::Tool(command) => state.tools.execute(command, &state.db, &state.ops)?,
        Request::CheckUpdate => json!(updates::check(&app.package_info().version)?),
        Request::DownloadUpdate { version, sha256 } => {
            let downloads = fixture()
                .map(|p| p.join("Files"))
                .or_else(dirs::download_dir)
                .ok_or_else(|| anyhow::anyhow!("Downloads unavailable"))?;
            json!(state.updates.download(
                &app.package_info().version,
                &version,
                &sha256,
                &downloads
            )?)
        }
        Request::UpdateProgress => json!(state.updates.progress()),
        Request::CancelUpdate => {
            state.updates.cancel();
            Value::Null
        }
        Request::Startup => json!(Startup {
            // A WebView reload resets Wasm, but the native cancellation counters survive.
            revisions: std::array::from_fn(|i| state.latest[i].load(Ordering::Relaxed)),
            version: app.package_info().version.to_string(),
            tuning: state.tuning,
            saved: tuning::saved(db().as_ref().unwrap())?,
            places: fixture()
                .map(|p| vec![("download".to_owned(), p.join("Files").display().to_string())])
                .unwrap_or_else(platform::places)
        }),
        Request::DriveSpace => json!(
            platform::drives()
                .map(|root| {
                    let free = platform::capacity(std::path::Path::new(&root)).ok();
                    (root, free)
                })
                .collect::<Vec<_>>()
        ),
        Request::Window => {
            std::process::Command::new(std::env::current_exe()?).spawn()?;
            Value::Null
        }
        Request::CodeAvailable => json!(tools::code_executable().is_some()),
        Request::Open(s) => {
            platform::path(&s)?;
            platform::launch(&s, false)?;
            Value::Null
        }
        Request::OpenWith { path, browse } => {
            let window = app
                .get_webview_window("main")
                .ok_or_else(|| anyhow::anyhow!("Window closed"))?;
            chooser::open(window.hwnd()?.0 as usize, &path, browse)?;
            Value::Null
        }
        Request::RecycleBin => {
            platform::launch("shell:RecycleBinFolder", false)?;
            Value::Null
        }
        Request::Properties(s) => {
            platform::path(&s)?;
            platform::launch(&s, true)?;
            Value::Null
        }
        Request::Changed(i) => {
            ensure!(i < 2, "Pane");
            json!(
                state.watch[i as usize]
                    .lock()
                    .unwrap()
                    .as_ref()
                    .is_none_or(platform::Watch::changed)
            )
        }
        Request::Load(k) => json!(
            db().as_ref()
                .unwrap()
                .query_row("SELECT v FROM prefs WHERE k=?", [k], |r| r
                    .get::<_, String>(0))
                .optional()?
                .unwrap_or_default()
        ),
        Request::Save(k, v) => {
            ensure!(v.len() < 4000000, "Limit");
            db().as_ref()
                .unwrap()
                .execute("INSERT OR REPLACE INTO prefs VALUES(?,?)", params![k, v])?;
            Value::Null
        }
        Request::Tags(items, t) => {
            let mut guard = db();
            let tx = guard.as_mut().unwrap().transaction()?;
            for e in items {
                catalog::tag(&tx, &e, &t)?
            }
            tx.commit()?;
            Value::Null
        }
        Request::Index(s) => json!(catalog::index(db().as_mut().unwrap(), &s)?),
        Request::ClearIndex => json!(
            db().as_ref()
                .unwrap()
                .execute("DELETE FROM catalog.files", [])?
        ),
        rest => state.ops.process(rest, &state.db)?,
    })
}
fn authorize(window: &tauri::WebviewWindow) -> Result<(), String> {
    let url = window.url().map_err(|_| "Origin")?;
    let allowed = url.host_str() == Some("tauri.localhost")
        || (cfg!(dev) && url.host_str() == Some("localhost") && url.port() == Some(1420));
    if window.label() != "main" || !allowed {
        return Err("Origin".into());
    }
    Ok(())
}
#[tauri::command]
async fn media(
    window: tauri::WebviewWindow,
    path: String,
    version: String,
) -> Result<tauri::ipc::Response, String> {
    authorize(&window)?;
    tauri::async_runtime::spawn_blocking(move || {
        preview::media(&path, &version)
            .map(tauri::ipc::Response::new)
            .map_err(|e| e.to_string())
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn request(window: tauri::WebviewWindow, payload: String) -> Result<String, String> {
    authorize(&window)?;
    let r = serde_json::from_str(&payload).map_err(|e| e.to_string())?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || response(app, r).map_err(|e| e.to_string()))
        .await
        .map_err(|e| e.to_string())?
}
fn fixture() -> Option<std::path::PathBuf> {
    let dir = std::path::PathBuf::from(std::env::var_os("VITER_FIXTURE")?);
    (dir.starts_with(std::env::temp_dir()) && dir.join(".viter-test").is_file()).then_some(dir)
}
fn main() {
    tauri::Builder::default()
        .setup(|app| {
            let w = app.get_webview_window("main").unwrap();
            platform::set_taskbar_icon(&w);
            let monitor = w
                .current_monitor()
                .ok()
                .flatten()
                .or_else(|| w.primary_monitor().ok().flatten());
            let tuning = tuning::detect(monitor.as_ref());
            let state = State {
                tuning,
                decoders: (0..tuning.workers).map(|_| Mutex::new(())).collect(),
                ..Default::default()
            };
            let root = fixture()
                .map(|p| p.join("profile"))
                .unwrap_or(app.path().app_local_data_dir()?);
            let db = catalog::database(&root)?;
            tuning::configure(&db, &tuning)?;
            *state.db.lock().unwrap() = Some(db);
            app.manage(state);
            if let Some(m) = monitor {
                let size = m.work_area().size.to_logical::<f64>(m.scale_factor());
                w.set_size(tauri::LogicalSize::new(
                    (size.width * 0.91)
                        .clamp(600., 1680.)
                        .min((size.width - 24.).max(600.)),
                    (size.height * 0.92)
                        .clamp(420., 1080.)
                        .min((size.height - 36.).max(420.)),
                ))?;
                w.center()?;
            }
            #[cfg(feature = "render-tests")]
            render_tests::start(w);
            Ok(())
        })
        .on_window_event(|window, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && window.state::<State>().ops.busy()
            {
                api.prevent_close()
            }
        })
        .invoke_handler(tauri::generate_handler![request, media])
        .run(tauri::generate_context!())
        .expect("Viter Files");
}
