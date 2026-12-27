#![cfg_attr(all(not(test), not(debug_assertions)), windows_subsystem = "windows")]
mod address;
mod analysis;
mod archive;
mod assistant;
mod cache;
mod catalog;
mod chooser;
mod drag;
mod errors;
mod exif;
mod file_icons;
mod indexer;
mod integration;
mod mtp;
mod ocr;
mod operations;
mod platform;
mod preview;
mod remote;
#[cfg(feature = "render-tests")]
mod render_tests;
mod search;
mod semantic;
mod shell_menu;
mod shell_ops;
mod tools;
mod tuning;
mod updates;
use anyhow::{Result, ensure};
use contracts::*;
use rusqlite::{OptionalExtension, params};
use serde_json::{Value, json};
use std::sync::{
    Arc, Mutex,
    atomic::{AtomicU32, Ordering},
};
use tauri::Manager;
#[derive(Default)]
struct State {
    tools: tools::Workbench,
    updates: updates::Updater,
    db: Arc<Mutex<Option<rusqlite::Connection>>>,
    cache: cache::DiskCache,
    indexer: indexer::Indexer,
    win_e: integration::WinEHook,
    private_session: bool,
    latest: [AtomicU32; 2],
    lists: [Mutex<Option<Pages>>; 2],
    watch: [Mutex<Option<platform::Watch>>; 2],
    column_watches: [Mutex<platform::ColumnWatches>; 2],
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
        Request::Column(q) => {
            let latest = state
                .latest
                .get(q.pane as usize)
                .ok_or_else(|| anyhow::anyhow!("Pane"))?;
            platform::path(&q.path)?;
            ensure!(
                q.scope == 0 && q.text.is_empty() && q.id == latest.load(Ordering::Relaxed),
                "Cancelled"
            );
            let watch = platform::Watch::new(&q);
            state.column_watches[q.pane as usize]
                .lock()
                .unwrap()
                .register(&q.path, watch);
            Ok(serde_json::to_string(&catalog::column(
                &state.db, q, latest,
            )?)?)
        }
        Request::ColumnsChanged(i, id, visible) => {
            ensure!(i < 2, "Pane");
            let mut watches = state.column_watches[i as usize].lock().unwrap();
            ensure!(
                state.latest[i as usize].load(Ordering::Relaxed) == id,
                "Cancelled"
            );
            Ok(serde_json::to_string(&watches.changed(&visible))?)
        }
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
        Request::FileIcons(keys) => {
            ensure!(
                keys.len() <= 16 && keys.iter().all(|s| s.len() <= 32768),
                "Icon batch"
            );
            Ok(serde_json::to_string(&file_icons::load(&keys))?)
        }
        Request::Preview(s, v, b) => {
            let _guard = state.decoder();
            let disk = (!state.private_session).then_some(&state.cache);
            let db = (!state.private_session).then_some(state.db.as_ref());
            Ok(serde_json::to_string(&preview::preview_cached(
                &s, &v, b, disk, db,
            )?)?)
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
        Request::InstallUpdate { version, sha256 } => {
            let downloads = fixture()
                .map(|p| p.join("Files"))
                .or_else(dirs::download_dir)
                .ok_or_else(|| anyhow::anyhow!("Downloads unavailable"))?;
            let path = state.updates.download(
                &app.package_info().version,
                &version,
                &sha256,
                &downloads,
            )?;
            updates::install_silent(std::path::Path::new(&path))?;
            let handle = app.clone();
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(350));
                handle.exit(0);
            });
            json!(path)
        }
        Request::IntegrationStatus => json!(integration::status(db().as_ref().unwrap())?),
        Request::SetDefaultExplorer(enable) => {
            json!(integration::set_default_explorer(
                db().as_ref().unwrap(),
                enable
            )?)
        }
        Request::SetWinEHotkey(enable) => {
            json!(state.win_e.set_enabled(db().as_ref().unwrap(), enable)?)
        }
        Request::ShellRecycle(items) => json!(shell_ops::recycle(&items)?),
        Request::ShellTransfer {
            sources,
            dest,
            is_move,
            backup,
        } => json!(shell_ops::transfer(&sources, &dest, is_move, backup)?),
        Request::ShellContextMenu { paths, x, y } => {
            let window = app
                .get_webview_window("main")
                .ok_or_else(|| anyhow::anyhow!("Window closed"))?;
            let hwnd = window.hwnd()?.0 as usize;
            let (send, mut recv) = tauri::async_runtime::channel(1);
            window.run_on_main_thread(move || {
                let _ = send.try_send(shell_menu::show(hwnd, &paths, x, y));
            })?;
            let shown = tauri::async_runtime::block_on(recv.recv())
                .ok_or_else(|| anyhow::anyhow!("Menu cancelled"))??;
            json!(shown)
        }
        Request::MtpDevices => json!(mtp::list_devices()),
        Request::OpenMtp(shell_path) => {
            mtp::open_device(&shell_path)?;
            Value::Null
        }
        Request::ClipboardStatus => json!(platform::clipboard_status()),
        Request::RemoteProfiles => json!(remote::list_profiles(db().as_ref().unwrap())?),
        Request::SaveRemoteProfile(p) => {
            json!(remote::save_profile(db().as_ref().unwrap(), p)?)
        }
        Request::DeleteRemoteProfile(id) => {
            json!(remote::delete_profile(db().as_ref().unwrap(), &id)?)
        }
        Request::RemoteList {
            profile,
            path,
            password,
        } => json!(remote::list_dir(&profile, &path, &password)?),
        Request::RemoteDownload {
            profile,
            remote_path,
            local_dir,
            password,
        } => json!(remote::download_file(
            &profile,
            &remote_path,
            &local_dir,
            &password
        )?),
        Request::RemoteUpload {
            profile,
            local_path,
            remote_dir,
            password,
        } => json!(remote::upload_file(
            &profile,
            &local_path,
            &remote_dir,
            &password
        )?),
        Request::RemoteMkdir {
            profile,
            remote_dir,
            password,
        } => {
            remote::mkdir(&profile, &remote_dir, &password)?;
            Value::Null
        }
        Request::OcrStatus => json!(ocr::status()),
        Request::RunOcr { path, index } => json!(ocr::run(db().as_mut().unwrap(), &path, index)?),
        Request::SemanticIndex { path, model } => {
            json!(semantic::index_folder(
                db().as_mut().unwrap(),
                &path,
                &model
            )?)
        }
        Request::SemanticSearch {
            query,
            model,
            limit,
        } => json!(semantic::search(
            db().as_ref().unwrap(),
            &query,
            &model,
            limit
        )?),
        Request::FolderChat {
            path,
            question,
            model,
        } => json!(assistant::chat(
            db().as_ref().unwrap(),
            &path,
            &question,
            &model
        )?),
        Request::Startup => json!(Startup {
            // A WebView reload resets Wasm, but the native cancellation counters survive.
            revisions: std::array::from_fn(|i| state.latest[i].load(Ordering::Relaxed)),
            version: app.package_info().version.to_string(),
            tuning: state.tuning,
            private_session: state.private_session,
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
        Request::PrivateWindow => {
            std::process::Command::new(std::env::current_exe()?)
                .arg("--private")
                .spawn()?;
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
        Request::SuggestDirs(prefix) => json!(address::suggest_dirs(&prefix)),
        Request::AddressSubmit { dir, input } => json!(address::submit(&dir, &input)?),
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
            if state.private_session
                && matches!(
                    k.as_str(),
                    "@session"
                        | "@recent"
                        | "@shelf"
                        | "folder-icons"
                        | "folder-colors"
                        | "wallpaper"
                )
            {
                return Ok(Value::Null);
            }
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
        Request::TagColors => json!(catalog::tag_list(db().as_ref().unwrap())?),
        Request::SetTagColor { name, color } => {
            catalog::set_tag_color(db().as_ref().unwrap(), &name, &color)?;
            json!(catalog::tag_list(db().as_ref().unwrap())?)
        }
        Request::MergeTags {
            sources,
            target,
            color,
        } => {
            let updated =
                catalog::merge_tags(db().as_mut().unwrap(), &sources, &target, color.as_deref())?;
            json!({"updated": updated, "tags": catalog::tag_list(db().as_ref().unwrap())?})
        }
        Request::Exif(s, v) => json!(exif::read_verified(&s, &v)?),
        Request::Index(s) => {
            let count = catalog::index(db().as_mut().unwrap(), &s)?;
            state.indexer.wake();
            json!(count)
        }
        Request::IndexConfig { path, content } => {
            let info = indexer::set_root(db().as_mut().unwrap(), &path, content)?;
            state.indexer.wake();
            json!(info)
        }
        Request::IndexRemove(s) => {
            let removed = indexer::remove_root(db().as_mut().unwrap(), &s)?;
            json!(removed)
        }
        Request::IndexStatus => json!(state.indexer.snapshot(db().as_ref().unwrap())?),
        Request::IndexSyncNow => {
            state.indexer.wake();
            json!(state.indexer.snapshot(db().as_ref().unwrap())?)
        }
        Request::ClearIndex => {
            let mut guard = db();
            let conn = guard.as_mut().unwrap();
            let tx = conn.transaction()?;
            let n = tx.execute("DELETE FROM catalog.files", [])?;
            tx.execute("DELETE FROM catalog.contents", [])?;
            tx.execute("DELETE FROM catalog.exif", [])?;
            tx.execute("DELETE FROM catalog.file_meta", [])?;
            tx.execute("DELETE FROM catalog.roots", [])?;
            tx.commit()?;
            json!(n)
        }
        Request::CacheStats => json!(state.cache.stats(&state.db)?),
        Request::ClearCache => json!(state.cache.clear(&state.db)?),
        Request::SetCacheLimit(limit_mib) => json!(state.cache.set_limit(&state.db, limit_mib)?),
        rest => errors::operations(state.ops.process(rest, &state.db)?),
    })
}
fn authorize(window: &tauri::WebviewWindow) -> Result<(), String> {
    let url = window.url().map_err(|_| errors::message("Origin"))?;
    let allowed = url.host_str() == Some("tauri.localhost")
        || (cfg!(dev) && url.host_str() == Some("localhost") && url.port() == Some(1420));
    if window.label() != "main" || !allowed {
        return Err(errors::message("Origin"));
    }
    Ok(())
}
#[tauri::command]
async fn drag_out(window: tauri::WebviewWindow, paths: Vec<String>) -> Result<bool, String> {
    authorize(&window)?;
    drag::start(window, paths)
        .await
        .map_err(|e| errors::message(&e))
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
            .map_err(errors::report)
    })
    .await
    .map_err(|e| errors::report(e.into()))?
}
#[tauri::command]
async fn request(window: tauri::WebviewWindow, payload: String) -> Result<String, String> {
    authorize(&window)?;
    let r = serde_json::from_str(&payload).map_err(|e| errors::invalid_json(&e))?;
    let app = window.app_handle().clone();
    tauri::async_runtime::spawn_blocking(move || response(app, r).map_err(errors::report))
        .await
        .map_err(|e| errors::report(e.into()))?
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
            let private_session = std::env::args().any(|a| a == "--private");
            if private_session {
                let _ = w.set_title("Viter Files · Private");
            }
            let root = fixture()
                .map(|p| p.join("profile"))
                .unwrap_or(app.path().app_local_data_dir()?);
            let db = catalog::database(&root)?;
            tuning::configure(&db, &tuning)?;
            let cache_limit = db
                .query_row("SELECT v FROM prefs WHERE k='cache_mib'", [], |r| {
                    r.get::<_, String>(0)
                })
                .optional()?
                .and_then(|s| s.parse::<u32>().ok())
                .unwrap_or_else(|| cache::default_limit_mib(tuning.mode));
            let disk_cache = cache::DiskCache::init(&root, cache_limit, !private_session)?;
            let indexer = indexer::Indexer::default();
            let state = State {
                tuning,
                cache: disk_cache,
                indexer: indexer.clone(),
                private_session,
                decoders: (0..tuning.workers).map(|_| Mutex::new(())).collect(),
                ..Default::default()
            };
            *state.db.lock().unwrap() = Some(db);
            indexer.start(Arc::clone(&state.db), private_session);
            if !private_session {
                state
                    .win_e
                    .restore_from_db(state.db.lock().unwrap().as_ref().unwrap());
            }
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
        .on_window_event(|window, event| match event {
            tauri::WindowEvent::CloseRequested { api, .. }
                if window.state::<State>().ops.busy() =>
            {
                api.prevent_close()
            }
            tauri::WindowEvent::Destroyed => {
                let st = window.state::<State>();
                st.indexer.stop();
                st.win_e.stop();
            }
            _ => {}
        })
        .invoke_handler(tauri::generate_handler![request, media, drag_out])
        .run(tauri::generate_context!())
        .expect("Viter Files");
}
