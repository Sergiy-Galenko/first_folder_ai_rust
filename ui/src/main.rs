mod actions;
mod address;
mod appearance;
mod columns;
mod desktop;
mod file_types;
mod gestures;
mod hub;
mod options;
mod session;
mod smart;
mod tools;
mod updates;
mod views;
use actions::*;
use contracts::*;
use file_types::FileIcons;
use gloo_timers::callback::Timeout;
use leptos::prelude::*;
use options::*;
use serde::{Deserialize, Serialize, de::DeserializeOwned};
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet},
    rc::Rc,
};
use views::*;
use wasm_bindgen::{JsCast, prelude::*};
use wasm_bindgen_futures::spawn_local;
#[wasm_bindgen(
    inline_js = "export async function clip(path,version,type){let data=await window.__TAURI__.core.invoke('media',{path,version});return URL.createObjectURL(new Blob([data],{type}))}export function release(url){URL.revokeObjectURL(url)} export async function rpc(payload){return window.__TAURI__.core.invoke('request',{payload})} export function drops(cb){window.__TAURI__.event.listen('tauri://drag-drop',e=>cb(JSON.stringify(e.payload.paths)))}"
)]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn rpc(payload: String) -> Result<JsValue, JsValue>;
    #[wasm_bindgen(catch)]
    async fn clip(path: String, version: String, mime: String) -> Result<JsValue, JsValue>;
    fn release(url: &str);
    fn drops(cb: &Closure<dyn Fn(String)>);
}
async fn call<T: DeserializeOwned>(r: Request) -> Result<T, String> {
    let result = rpc(serde_json::to_string(&r).unwrap()).await.map_err(|e| {
        e.as_string().unwrap_or_else(|| {
            "Зв’язок із застосунком перервано|Connection to the app was interrupted".into()
        })
    })?;
    serde_json::from_str(&result.as_string().unwrap_or_default())
        .map_err(|_| "Некоректна відповідь застосунку|Invalid application response".to_string())
}
fn run<T: DeserializeOwned + 'static>(r: Request, f: impl FnOnce(T) + 'static) {
    spawn_local(async move {
        match call(r).await {
            Ok(v) => f(v),
            Err(e) => error(e),
        }
    })
}
fn fire(r: Request) {
    run(r, |_: serde_json::Value| {})
}
fn save(key: &str, v: &impl Serialize) {
    fire(Request::Save(key.into(), serde_json::to_string(v).unwrap()))
}
#[derive(Default, Clone, Serialize, Deserialize)]
#[serde(default)]
struct Location {
    path: String,
    text: String,
    scope: u8,
    mode: u8,
    sort: u8,
    rev: bool,
    scroll: i32,
    selected: HashSet<String>,
    cursor: String,
    anchor: usize,
}
impl Location {
    fn new(path: &str) -> Self {
        Self {
            path: path.into(),
            ..Default::default()
        }
    }
}
#[derive(Clone, Default, Serialize, Deserialize)]
struct Tab {
    loc: Location,
    back: Vec<Location>,
    next: Vec<Location>,
    pinned: bool,
}
#[derive(Clone, Serialize, Deserialize)]
struct Workspace {
    panes: [Vec<Tab>; 2],
    indices: [usize; 2],
    active: usize,
    prefs: Prefs,
}
impl Workspace {
    fn capture(a: &App) -> Self {
        Self {
            panes: std::array::from_fn(|i| a.panes[i].tabs.clone()),
            indices: std::array::from_fn(|i| a.panes[i].index),
            active: a.active,
            prefs: a.prefs.clone(),
        }
    }
    fn restore(mut self, a: &mut App) {
        if !self.prefs.valid()
            || self.active > 1
            || self
                .panes
                .iter()
                .enumerate()
                .any(|(i, p)| p.len() <= self.indices[i] || p.iter().any(|t| t.loc.mode >= 4))
        {
            return;
        }
        self.prefs.private = a.prefs.private;
        a.prefs = self.prefs;
        for (i, tabs) in self.panes.into_iter().enumerate() {
            let p = &mut a.panes[i];
            p.tabs = tabs;
            p.index = self.indices[i];
            p.rows = Default::default();
            p.selection = Selection::default();
            p.id += 1;
        }
        a.active = if a.prefs.split { self.active } else { 0 };
    }
}
#[derive(Default)]
struct Selection {
    size: Option<u64>,
    kinds: BTreeMap<&'static str, usize>,
}
impl Selection {
    fn add(&mut self, e: &Entry) {
        if let Some(size) = e.size {
            self.size = Some(self.size.unwrap_or(0).saturating_add(size));
        }
        *self.kinds.entry(e.kind()).or_default() += 1;
    }
}

#[derive(Default)]
struct Pane {
    selection: Selection,
    timer: Option<Timeout>,
    checking: bool,
    next_virtual_check: f64,
    pending_reload: bool,
    last_error: Option<String>,
    cursor_index: Option<usize>,
    tabs: Vec<Tab>,
    index: usize,
    rows: Rc<Vec<Entry>>,
    id: u32,
    busy: bool,
    omitted: usize,
    filters: Vec<String>,
    columns: columns::Browser,
    width: i32,
    height: i32,
}
impl Pane {
    fn tab(&self) -> &Tab {
        &self.tabs[self.index]
    }
    fn tab_mut(&mut self) -> &mut Tab {
        &mut self.tabs[self.index]
    }
    fn loc(&self) -> &Location {
        &self.tab().loc
    }
    fn loc_mut(&mut self) -> &mut Location {
        &mut self.tab_mut().loc
    }
    fn summarize(&mut self) {
        let mut stats = Selection::default();
        if self.loc().selected.len() == 1
            && let Some(item) = self.current()
            && self.loc().selected.contains(&item.path)
        {
            stats.add(item);
        } else if !self.loc().selected.is_empty() {
            for item in self
                .rows
                .iter()
                .filter(|item| self.loc().selected.contains(&item.path))
            {
                stats.add(item)
            }
        }
        self.selection = stats;
    }
    fn chosen(&self) -> Vec<Entry> {
        if self.loc().selected.is_empty() {
            return vec![];
        }
        if self.loc().selected.len() == 1
            && let Some(item) = self.current()
            && self.loc().selected.contains(&item.path)
        {
            return vec![item.clone()];
        }
        self.rows
            .iter()
            .filter(|e| self.loc().selected.contains(&e.path))
            .cloned()
            .collect()
    }
    fn current_index(&self) -> Option<usize> {
        let path = &self.loc().cursor;
        if path.is_empty() {
            return None;
        }
        self.cursor_index
            .filter(|i| self.rows.get(*i).is_some_and(|e| e.path == *path))
            .or_else(|| self.rows.iter().position(|e| e.path == *path))
    }
    fn current(&self) -> Option<&Entry> {
        self.current_index().and_then(|i| self.rows.get(i))
    }
}
#[derive(Default)]
struct App {
    version: String,
    tuning: Tuning,
    prefs: Prefs,
    panes: [Pane; 2],
    active: usize,
    closed: Vec<Tab>,
    places: Vec<(String, String)>,
    checking_space: bool,
    pins: Vec<String>,
    recent: Vec<String>,
    smart: BTreeMap<String, Location>,
    shelf: Vec<Entry>,
    cut: HashSet<String>,
    modal: String,
    message: String,
    status: String,
    preview: (String, String),
    preview_id: u32,
    pdf_page: u32,
    scale: u32,
    quick: Rc<Vec<Entry>>,
    position: usize,
    preview_timer: Option<Timeout>,
    menu_at: Option<(i32, i32)>,
    code_available: Option<bool>,
    form: String,
    shortcut: String,
    work: Vec<Entry>,
    dest: String,
    action: String,
    rule: usize,
    plan: Plan,
    plan_start: usize,
    draft_paths: BTreeMap<usize, String>,
    draft_root: Option<String>,
    transfer_active: bool,
    waiting: usize,
    paused: bool,
    planning: bool,
    excluded: HashSet<usize>,
    running: bool,
    serial: u32,
    previous: Prefs,
    comparison: Option<ProfileComparison>,
    panel_group: usize,
    panel_drag: Option<usize>,
    folder_colors: BTreeMap<String, u8>,
    art: appearance::Art,
    temporary_colors: BTreeMap<String, u8>,
    private_session: bool,
    tag_list: Vec<TagInfo>,
    merge_selected: HashSet<String>,
    merge_target: String,
    index_status: IndexStatus,
    index_consent: bool,
    cache_stats: CacheStats,
    exif: Option<ExifInfo>,
    addr: address::AddressBar,
    integration: IntegrationStatus,
    mtp_devices: Vec<MtpDevice>,
    win_recycle: bool,
    hub: hub::HubState,
    thumbs: BTreeMap<String, String>,
    thumb_order: std::collections::VecDeque<String>,
    thumb_bytes: usize,
    visible_thumbs: [HashSet<String>; 2],
    loading: HashSet<String>,
    typing: String,
    last: f64,
    last_click: (String, f64),
    folders: BTreeMap<String, (u8, u8, bool)>,
    drag: Option<(usize, usize, u32)>,
    sweeping: bool,
    outgoing: bool,
    dragged: bool,
    resize: Option<(bool, i32, i32)>,
}
impl App {
    fn pane(&self) -> &Pane {
        &self.panes[self.active]
    }
    fn pane_mut(&mut self) -> &mut Pane {
        &mut self.panes[self.active]
    }
    fn loc(&self) -> &Location {
        self.pane().loc()
    }
    fn tr<'a>(&self, s: &'a str) -> &'a str {
        let (a, b) = s.split_once('|').unwrap_or((s, s));
        if self.prefs.en { b } else { a }
    }
    fn diagnostic(&self, text: &str) -> String {
        let parts = text.split_once('|').or_else(|| text.split_once(" • "));
        match parts {
            Some((uk, en)) => if self.prefs.en { en } else { uk }.trim().to_owned(),
            None => text.to_owned(),
        }
    }
    fn name(&self, s: &str) -> String {
        if let Some((k, _)) = self.places.iter().find(|(_, p)| p == s) {
            return self
                .tr(match k.as_str() {
                    "house" => "Домівка|Home",
                    "download" => "Завантаження|Downloads",
                    "monitor" => "Робочий стіл|Desktop",
                    "file-text" => "Документи|Documents",
                    "image" => "Зображення|Pictures",
                    "music" => "Музика|Music",
                    "video" => "Відео|Videos",
                    _ => s,
                })
                .to_owned();
        }
        match s {
            "@pins" => self.tr("Обране|Favorites"),
            "@recent" => self.tr("Нещодавні|Recent"),
            "@tags" => self.tr("Теги|Tags"),
            _ => s.trim_end_matches('\\').rsplit('\\').next().unwrap_or(s),
        }
        .to_string()
    }
    fn bytes(&self, b: Option<u64>) -> String {
        let Some(n) = b else { return "—".into() };
        let step = if self.prefs.binary { 1024. } else { 1000. };
        let mut v = n as f64;
        let mut i = 0;
        while v >= step && i < 4 {
            v /= step;
            i += 1
        }
        let units = if self.prefs.binary {
            ["B", "KiB", "MiB", "GiB", "TiB"]
        } else if self.prefs.en {
            ["B", "KB", "MB", "GB", "TB"]
        } else {
            ["Б", "КБ", "МБ", "ГБ", "ТБ"]
        };
        let num = if i == 0 {
            n.to_string()
        } else {
            format!("{v:.1}")
        };
        format!(
            "{} {}",
            if self.prefs.en {
                num
            } else {
                num.replace('.', ",")
            },
            units[i]
        )
    }
}
type DriveSpace = (String, Option<(u64, u64)>);
thread_local! {
 static APP:RefCell<App>=RefCell::new({let mut a=App::default();for p in &mut a.panes{p.tabs.push(Tab::default())}a});
 static CLOCK:ArcRwSignal<u32>=ArcRwSignal::new(0);
 static SCROLL:[ArcRwSignal<u32>;2]=std::array::from_fn(|_|ArcRwSignal::new(0));
 static PREVIEW:ArcRwSignal<u32>=ArcRwSignal::new(0);
 static DRIVES:ArcRwSignal<Vec<DriveSpace>>=ArcRwSignal::new(Vec::new());
}
fn track_preview() {
    PREVIEW.with(|s| s.track());
}
fn draw_preview() {
    PREVIEW.with(|s| s.update(|x| *x = x.wrapping_add(1)));
}
fn refresh_space() {
    if edit(|a| std::mem::replace(&mut a.checking_space, true)) {
        return;
    }
    spawn_local(async {
        let result = call::<Vec<DriveSpace>>(Request::DriveSpace).await;
        edit(|a| a.checking_space = false);
        if let Ok(rows) = result {
            DRIVES.with(|drives| {
                if drives.with_untracked(|old| old != &rows) {
                    drives.set(rows);
                }
            });
        }
    });
}
fn read<T>(f: impl FnOnce(&App) -> T) -> T {
    APP.with_borrow(f)
}
fn edit<T>(f: impl FnOnce(&mut App) -> T) -> T {
    APP.with_borrow_mut(f)
}
fn draw() {
    CLOCK.with(|v| v.update(|x| *x = x.wrapping_add(1)))
}
fn track() {
    CLOCK.with(|v| v.track())
}
fn change(f: impl FnOnce(&mut App)) {
    edit(f);
    draw()
}
fn el(id: &str) -> web_sys::HtmlElement {
    document().get_element_by_id(id).unwrap().unchecked_into()
}
fn input(id: &str) -> web_sys::HtmlInputElement {
    el(id).unchecked_into()
}
fn focus(id: &str) {
    if let Some(e) = document().get_element_by_id(id) {
        let _ = e.unchecked_into::<web_sys::HtmlElement>().focus();
    }
}
fn later(f: impl FnOnce() + 'static) {
    Timeout::new(12, f).forget();
}
fn error(s: String) {
    change(|a| {
        a.message = s;
        a.planning = false
    })
}
fn persist_workspace(name: &str) {
    read(|a| save(&format!("workspace:{name}"), &Workspace::capture(a)))
}
fn refresh() {
    load(read(|a| a.active), None, false)
}
fn load(i: usize, target: Option<Location>, quiet: bool) {
    let navigating = target.is_some();
    let q = edit(|a| {
        let p = &mut a.panes[i];
        p.id += 1;
        p.busy = !quiet;
        p.pending_reload = false;
        if !quiet && p.last_error.take().as_ref() == Some(&a.message) {
            a.message.clear();
        }
        p.timer = None;
        let l = target.as_ref().unwrap_or_else(|| p.loc());
        Query {
            path: l.path.clone(),
            text: l.text.clone(),
            scope: l.scope,
            sort: l.sort,
            reverse: l.rev,
            hidden: a.prefs.hidden,
            system: a.prefs.system,
            folders: a.prefs.folders,
            id: p.id,
            pane: i as u8,
        }
    });
    if !quiet {
        draw()
    }
    spawn_local(async move {
        let id = q.id;
        let result = async {
            let mut page: Listing = call(Request::List(q)).await?;
            if page.total > page.items.len()
                && !quiet
                && target.is_none()
                && read(|a| a.panes[i].id == id)
            {
                change(|a| a.panes[i].rows = Rc::new(page.items.clone()));
            }
            page.items
                .reserve(page.total.saturating_sub(page.items.len()));
            while page.items.len() < page.total {
                if read(|a| a.panes[i].id != id) {
                    return Err("Cancelled".into());
                }
                let next: Listing = call(Request::Page(i as u8, id, page.items.len())).await?;
                page.items.extend(next.items);
            }
            Ok::<_, String>(page)
        }
        .await;
        if read(|a| a.panes[i].id != id) {
            return;
        }
        if quiet && read(|a| !a.modal.is_empty() || a.drag.is_some() || a.sweeping || a.outgoing) {
            edit(|a| a.panes[i].pending_reload = true);
            return;
        }
        edit(|a| a.panes[i].busy = false);
        let page = match result {
            Ok(v) => v,
            Err(e) => {
                if target.is_none() && !quiet {
                    edit(|a| {
                        let p = &mut a.panes[i];
                        p.rows = Default::default();
                        p.selection = Selection::default();
                        p.loc_mut().selected.clear();
                        p.loc_mut().cursor.clear()
                    })
                }
                edit(|a| a.panes[i].last_error = Some(e.clone()));
                error(e);
                return;
            }
        };
        if quiet
            && read(|a| {
                let p = &a.panes[i];
                *p.rows == page.items && p.filters == page.filters && p.omitted == page.omitted
            })
        {
            return;
        }
        change(|a| {
            let p = &mut a.panes[i];
            if let Some(next) = target {
                let tab = p.tab_mut();
                let mut old = std::mem::replace(&mut tab.loc, next);
                if old.selected.len() > 1024 {
                    old.selected = HashSet::new();
                }
                if tab.back.len() >= 100 {
                    tab.back.remove(0);
                }
                tab.back.push(old);
                tab.next.clear();
                let loc = &tab.loc;
                if !loc.path.starts_with('@') && !a.prefs.private && !a.private_session {
                    a.recent.retain(|s| s != &loc.path);
                    a.recent.insert(0, loc.path.clone());
                    a.recent.truncate(32);
                    save("@recent", &a.recent)
                }
            }
            p.rows = Rc::new(page.items);
            p.omitted = page.omitted;
            p.filters = page.filters;
            p.cursor_index = p.current_index();
            let cursor = p.cursor_index;
            let rows = Rc::clone(&p.rows);
            let l = p.loc_mut();
            if !l.selected.is_empty() {
                if l.selected.len() == 1 {
                    l.selected.retain(|k| rows.iter().any(|e| &e.path == k));
                } else {
                    let keys: HashSet<_> = rows.iter().map(|e| e.path.as_str()).collect();
                    l.selected.retain(|k| keys.contains(k.as_str()));
                }
            }
            if let Some(index) = cursor {
                l.anchor = index;
            } else {
                l.cursor.clear();
                l.anchor = 0;
            }
            p.summarize();
            columns::sync(p, !quiet && !navigating);
        });
        if !quiet {
            session::save_now()
        }
        if read(|a| a.active == i) {
            if !quiet
                && document()
                    .active_element()
                    .is_none_or(|e| e.id() != "search" || navigating)
            {
                read(|a| input("search").set_value(&a.loc().text));
                focus(&format!("list{i}"))
            }
            inspect();
        }
        later(move || {
            let id = format!("list{i}");
            if document().get_element_by_id(&id).is_some() {
                let (horizontal, offset) = read(|a| {
                    let l = a.panes[i].loc();
                    (l.mode == 3, l.scroll)
                });
                if horizontal {
                    el(&id).set_scroll_left(offset);
                } else {
                    el(&id).set_scroll_top(offset);
                }
                measure(i);
                columns::mounted(i, !quiet);
                if navigating && read(|a| a.active == i && a.panes[i].current_index().is_some()) {
                    reveal_cursor()
                }
            }
        })
    })
}
fn measure(i: usize) {
    let id = format!("list{i}");
    if document().get_element_by_id(&id).is_none() {
        return;
    }
    let e = el(&id);
    if e.client_width() == 0 {
        return;
    }
    let changed = edit(|a| {
        let p = &mut a.panes[i];
        let old = (p.width, p.height, p.loc().scroll);
        p.width = e.client_width();
        p.height = e.client_height();
        if !p.busy {
            let offset = if p.loc().mode == 3 {
                e.scroll_left()
            } else {
                e.scroll_top()
            };
            p.loc_mut().scroll = offset.max(0);
        }
        old != (p.width, p.height, p.loc().scroll)
    });
    if changed {
        session::schedule();
        SCROLL.with(|s| s[i].update(|x| *x += 1))
    }
}
fn inspect() {
    edit(|a| {
        a.pdf_page = 0;
        a.scale = 0
    });
    fetch_preview()
}
fn fetch_preview() {
    let (id, item) = edit(|a| {
        a.preview_id += 1;
        if a.preview.0.starts_with("blob:") {
            release(&a.preview.0)
        }
        a.preview = Default::default();
        a.preview_timer = None;
        (
            a.preview_id,
            if a.modal == "quick" {
                a.quick.get(a.position).cloned()
            } else if (a.prefs.info && a.loc().selected.len() == 1) || a.loc().mode == 3 {
                a.pane().current().cloned()
            } else {
                None
            },
        )
    });
    draw_preview();
    smart::fetch_exif(item.clone(), id);
    if let Some(e) = item.filter(|x| !x.dir && x.local()) {
        edit(|a| {
            let bound = a.tuning.preview_px;
            a.preview_timer = Some(Timeout::new(a.tuning.preview_ms, move || {
                spawn_local(async move {
                    let mime = match e.ext.as_str() {
                        "mp3" => "audio/mpeg",
                        "wav" => "audio/wav",
                        "ogg" => "audio/ogg",
                        "mp4" => "video/mp4",
                        "webm" => "video/webm",
                        _ => "",
                    };
                    let v = if e.ext == "pdf" {
                        call(Request::Pdf(e.path, e.version, read(|a| a.pdf_page)))
                            .await
                            .unwrap_or_else(|s| (String::new(), read(|a| a.diagnostic(&s))))
                    } else if !mime.is_empty() && read(|a| a.modal == "quick") {
                        match clip(e.path, e.version, mime.into()).await {
                            Ok(url) => (url.as_string().unwrap_or_default(), mime.into()),
                            Err(err) => (
                                String::new(),
                                read(|a| a.diagnostic(&err.as_string().unwrap_or_default())),
                            ),
                        }
                    } else {
                        call(Request::Preview(e.path, e.version, bound))
                            .await
                            .unwrap_or_else(|s| (String::new(), read(|a| a.diagnostic(&s))))
                    };
                    if read(|a| id == a.preview_id && matches!(a.modal.as_str(), "" | "quick")) {
                        edit(|a| a.preview = v);
                        draw_preview();
                    } else if v.0.starts_with("blob:") {
                        release(&v.0)
                    }
                })
            }))
        })
    }
}
fn main() {
    std::panic::set_hook(Box::new(|info| {
        let node = document().create_element("pre").unwrap();
        let _ = info;
        node.set_text_content(Some(
            "Помилка інтерфейсу. Перезапустіть Viter Files. • Restart Viter Files.",
        ));
        node.set_attribute(
            "style",
            "position:fixed;inset:8px;background:white;color:black;z-index:10000;",
        )
        .unwrap();
        document().body().unwrap().append_child(&node).unwrap();
    }));
    leptos::mount::mount_to_body(Root);
    desktop::init_chrome();
    spawn_local(async {
        let Startup {
            revisions,
            version,
            tuning,
            private_session,
            places,
            saved,
        } = match call::<Startup>(Request::Startup).await {
            Ok(v) => v,
            Err(e) => {
                error(e);
                return;
            }
        };
        macro_rules! get {
            ($k:expr,$t:ty) => {
                serde_json::from_str::<$t>(saved.get($k).map(String::as_str).unwrap_or_default())
                    .unwrap_or_default()
            };
        }
        let mut prefs = get!("settings", Prefs);
        if !saved.contains_key("settings")
            && window()
                .inner_width()
                .ok()
                .and_then(|v| v.as_f64())
                .is_some_and(|w| w < 1280.)
        {
            prefs.info = false
        }
        if !prefs.valid() {
            prefs = Prefs::default()
        }
        let welcome = !private_session && prefs.ask_desktop != Some(false);
        let repeat = prefs.ask_desktop == Some(true);
        let pins = get!("@pins", Vec<String>);
        let recent = if private_session {
            Vec::new()
        } else {
            get!("@recent", Vec<String>)
        };
        let shelf = if private_session {
            Vec::new()
        } else {
            get!("@shelf", Vec<Entry>)
        };
        let smart = get!("smart",BTreeMap<String,Location>);
        let folder_options = get!("folders",BTreeMap<String,(u8,u8,bool)>);
        change(|a| {
            a.version = version;
            a.tuning = tuning;
            a.private_session = private_session;
            a.folders = folder_options;
            a.folder_colors = get!("folder-colors",BTreeMap<String,u8>);
            a.art = appearance::Art::restore(&saved);
            a.art.paint();
            a.places = places;
            a.prefs = prefs;
            a.pins = pins;
            a.recent = recent;
            a.shelf = shelf;
            a.smart = smart;
            let start = a
                .places
                .iter()
                .find(|(k, _)| k == "download")
                .or(a.places.first())
                .map(|x| x.1.clone())
                .unwrap_or("@pins".into());
            for (p, revision) in a.panes.iter_mut().zip(revisions) {
                p.id = revision;
                p.tabs[0].loc = Location::new(&start);
                p.tabs[0].loc.mode = a.prefs.mode;
            }
            if !private_session {
                session::restore(a, saved.get("@session"));
            }
        });
        smart::load_tag_colors();
        smart::load_index_status();
        smart::load_cache_stats();
        smart::load_integration();
        smart::load_mtp();
        smart::load_delete_mode();
        input("search").set_value(&read(|a| a.loc().text.clone()));
        load(0, None, false);
        if read(|a| a.prefs.split) {
            load(1, None, false)
        }
        if welcome {
            actions::show("welcome", if repeat { "ask".into() } else { String::new() });
        }
        refresh_space();
        gloo_timers::callback::Interval::new(30_000, refresh_space).forget();
        tools::queue_status();
        run(Request::Recovery, |count: u32| {
            if count > 0 {
                error(format!(
                    "Незавершені операції: {count} · Ctrl+J|Pending operations: {count} · Ctrl+J"
                ))
            }
        });
        // Layout changes (planner, filters, alerts) can resize lists without a window resize.
        let resize = Closure::<dyn FnMut()>::new(|| {
            measure(0);
            measure(1);
        });
        if let Ok(observer) = web_sys::ResizeObserver::new(resize.as_ref().unchecked_ref()) {
            for id in ["list0", "list1"] {
                observer.observe(&el(id));
            }
            resize.forget();
        }
        columns::observe();
        let cb = Closure::new(|s: String| {
            if read(|a| a.outgoing) {
                return;
            }
            if let Ok(paths) = serde_json::from_str::<Vec<String>>(&s) {
                let files = paths
                    .into_iter()
                    .map(|path| Entry {
                        path,
                        ..Default::default()
                    })
                    .collect();
                prepare("copy", files, None)
            }
        });
        drops(&cb);
        cb.forget();
        gloo_timers::callback::Interval::new(tuning.watch_ms, || {
            columns::poll(0);
            columns::poll(1);
            if read(|a| a.running) {
                if read(|a| a.plan.action == "copy") {
                    tools::queue_status()
                }
                run(Request::Progress, |s: String| {
                    if read(|a| a.running && a.modal.is_empty() && a.status != s) {
                        change(|a| a.status = s)
                    }
                })
            }
            for i in 0..=usize::from(read(|a| a.prefs.split)) {
                let Some(id) = edit(|a| {
                    let p = &mut a.panes[i];
                    if a.running
                        || a.drag.is_some()
                        || a.sweeping
                        || a.outgoing
                        || !a.modal.is_empty()
                        || p.checking
                        || p.busy
                        || p.timer.is_some()
                        || p.loc().scope == 2
                    {
                        return None;
                    }
                    if !p.pending_reload && p.loc().path.starts_with('@') {
                        let now = web_sys::js_sys::Date::now();
                        if p.next_virtual_check > now {
                            return None;
                        }
                        p.next_virtual_check = now + 15_000.;
                    }
                    p.checking = true;
                    Some(p.id)
                }) else {
                    continue;
                };
                spawn_local(async move {
                    let dirty = read(|a| a.panes[i].pending_reload)
                        || call::<bool>(Request::Changed(i as u8))
                            .await
                            .unwrap_or(false);
                    edit(|a| a.panes[i].checking = false);
                    if dirty
                        && read(|a| {
                            a.panes[i].id == id
                                && a.modal.is_empty()
                                && !a.running
                                && (i == 0 || a.prefs.split)
                        })
                    {
                        load(i, None, true)
                    }
                })
            }
        })
        .forget();
    })
}
