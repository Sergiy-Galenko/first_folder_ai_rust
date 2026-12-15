#![cfg_attr(all(not(test), not(debug_assertions)), windows_subsystem = "windows")]
mod analysis;
mod archive;
mod catalog;
mod operations;
mod platform;
mod preview;
#[cfg(feature = "render-tests")]
mod render_tests;
mod search;
mod tools;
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
    db: Mutex<Option<rusqlite::Connection>>,
    latest: [AtomicU32; 2],
    lists: [Mutex<Listing>; 2],
    watch: [Mutex<Option<platform::Watch>>; 2],
    ops: operations::Operations,
    decoder: Mutex<()>,
}
const PAGE: usize = 1024;
fn page(l: &Listing, offset: usize) -> Listing {
    Listing {
        items: l.items.iter().skip(offset).take(PAGE).cloned().collect(),
        total: l.total,
        omitted: l.omitted,
        filters: l.filters.clone(),
        siblings: if offset == 0 {
            l.siblings.clone()
        } else {
            vec![]
        },
        id: l.id,
    }
}
fn handle(app: tauri::AppHandle, r: Request) -> Result<Value> {
    let state = app.state::<State>();
    let db = || state.db.lock().unwrap();
    Ok(match r {
        Request::Tool(command) => state.tools.execute(command, &state.db, &state.ops)?,
        Request::Places => json!(
            fixture()
                .map(|p| vec![("download".to_owned(), p.join("Files").display().to_string())])
                .unwrap_or_else(platform::places)
        ),
        Request::DriveSpace => json!(
            platform::drives()
                .map(|root| {
                    let free = platform::available(std::path::Path::new(&root)).ok();
                    (root, free)
                })
                .collect::<Vec<_>>()
        ),
        Request::Window => {
            std::process::Command::new(std::env::current_exe()?).spawn()?;
            Value::Null
        }
        Request::Open(s) => {
            platform::path(&s)?;
            platform::launch(&s, false)?;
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
        Request::Pdf(s, v, i) => {
            let _guard = state.decoder.lock().unwrap();
            json!(preview::pdf(&s, &v, i)?)
        }
        Request::Preview(s, v, b) => {
            let _guard = state.decoder.lock().unwrap();
            json!(preview::preview(&s, &v, b)?)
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
        Request::List(q) => {
            let i = q.pane as usize;
            ensure!(i < 2, "Pane");
            let latest = &state.latest[i];
            ensure!(
                latest.fetch_max(q.id, Ordering::Relaxed) <= q.id,
                "Cancelled"
            );
            let watch = platform::Watch::new(&q);
            let result = catalog::list(db().as_ref().unwrap(), q, latest)?;
            ensure!(latest.load(Ordering::Relaxed) == result.id, "Cancelled");
            *state.watch[i].lock().unwrap() = watch;
            let first = page(&result, 0);
            *state.lists[i].lock().unwrap() = result;
            json!(first)
        }
        Request::Page(i, id, start) => {
            ensure!(i < 2, "Pane");
            let l = state.lists[i as usize].lock().unwrap();
            ensure!(l.id == id, "Cancelled");
            json!(page(&l, start))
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
    tauri::async_runtime::spawn_blocking(move || {
        handle(app, r)
            .map(|x| x.to_string())
            .map_err(|e| e.to_string())
    })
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
            let state = State::default();
            let root = fixture()
                .map(|p| p.join("profile"))
                .unwrap_or(app.path().app_local_data_dir()?);
            *state.db.lock().unwrap() = Some(catalog::database(&root)?);
            app.manage(state);
            let w = app.get_webview_window("main").unwrap();
            if let Some(m) = w.current_monitor()? {
                let size = m.work_area().size.to_logical::<f64>(m.scale_factor());
                w.set_size(tauri::LogicalSize::new(
                    1440f64.min(size.width - 24.),
                    900f64.min(size.height - 52.),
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
