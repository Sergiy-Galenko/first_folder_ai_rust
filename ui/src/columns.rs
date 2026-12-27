//! Miller columns. The rightmost list stays the regular pane and owns the
//! selection, history and watcher. Ancestors load compact rows only on demand.
use super::*;

type Items = Vec<(String, bool)>;

struct Level {
    path: String,
    branch: String,
    rows: Option<Items>,
    failed: bool,
    stale: bool,
    visible: bool,
    scroll: i32,
    height: i32,
    cursor: Option<usize>,
    dirty: ArcRwSignal<u32>,
}

impl Level {
    fn invalidate(&self) {
        self.dirty.update(|n| *n = n.wrapping_add(1));
    }
    fn id(&self, name: &str) -> String {
        format!("{}\\{name}", self.path.trim_end_matches('\\'))
    }
    fn window(&self, row: i32) -> std::ops::Range<usize> {
        let first = (self.scroll / row - 2).max(0) as usize;
        let count = self.rows.as_ref().map_or(0, Vec::len);
        first..(first + (self.height / row + 7) as usize).min(count)
    }
    fn position(&mut self, row: i32, height: i32) {
        let Some(rows) = &self.rows else { return };
        self.cursor = rows
            .iter()
            .position(|(name, dir)| *dir && name.eq_ignore_ascii_case(&self.branch));
        if let Some(cursor) = self.cursor {
            let top = cursor as i32 * row;
            self.scroll = self.scroll.min(top).max(top + row - height).max(0);
        }
    }
}

#[derive(Default)]
pub(super) struct Browser {
    levels: Vec<Level>,
    loading: bool,
    watching: bool,
    polling: bool,
    menu: Option<(u32, String, i32, i32)>,
}

impl Browser {
    pub(super) fn clear(&mut self) {
        // Keep the polling state until the native side has released watches.
        self.levels.clear();
        self.menu = None;
    }
}

fn ancestors(path: &str) -> Vec<String> {
    let mut levels = vec![];
    if path.starts_with('@') || path.is_empty() {
        return levels;
    }
    let mut tail = path.to_owned();
    loop {
        // A UNC share is a root. Never probe a server as a directory.
        if tail.starts_with("\\\\") && tail.split('\\').filter(|s| !s.is_empty()).count() <= 2 {
            break;
        }
        let up = parent(&tail);
        if up.is_empty() || up == tail {
            break;
        }
        levels.push(up.clone());
        tail = up;
    }
    levels.reverse();
    levels
}

pub(super) fn sync(p: &mut Pane, refresh: bool) {
    if p.loc().mode != 2 {
        p.columns.clear();
        return;
    }
    let dirs = ancestors(&p.loc().path);
    let mut old = std::mem::take(&mut p.columns.levels).into_iter();
    let levels = dirs
        .iter()
        .enumerate()
        .map(|(n, path)| {
            let next = dirs.get(n + 1).unwrap_or(&p.loc().path);
            let branch = next
                .trim_end_matches('\\')
                .rsplit('\\')
                .next()
                .unwrap_or_default();
            let mut level = old.next().filter(|x| x.path == *path).unwrap_or_else(|| {
                let scroll = p
                    .tab()
                    .back
                    .last()
                    .filter(|l| l.path == *path && l.mode == 2 && l.text.is_empty())
                    .map_or(0, |l| l.scroll);
                Level {
                    path: path.clone(),
                    branch: String::new(),
                    rows: None,
                    failed: false,
                    stale: false,
                    visible: false,
                    cursor: None,
                    scroll,
                    height: 0,
                    dirty: ArcRwSignal::new(0),
                }
            });
            if refresh || level.failed {
                level.rows = None;
                level.failed = false;
                level.stale = false;
            }
            if level.branch != branch {
                level.branch = branch.to_owned();
                level.cursor = None;
            }
            level
        })
        .collect();
    p.columns.levels = levels;
}

pub(super) fn enter(i: usize, path: &str, selected: Option<&str>) {
    let target = read(|a| {
        let p = &a.panes[i];
        let l = p.loc();
        let scroll = p
            .columns
            .levels
            .iter()
            .find(|v| v.path == path)
            .map_or(0, |v| v.scroll);
        let mut state = Location {
            mode: 2,
            sort: l.sort,
            rev: l.rev,
            scroll,
            ..Location::new(path)
        };
        if let Some(file) = selected {
            state.cursor = file.to_owned();
            state.selected.insert(file.to_owned());
        }
        state
    });
    load(i, Some(target), false);
}

pub(super) fn up(i: usize) {
    if let Some((path, selected)) = read(|a| {
        let p = &a.panes[i];
        p.columns
            .levels
            .last()
            .map(|level| (level.path.clone(), p.loc().path.clone()))
    }) {
        enter(i, &path, Some(&selected))
    }
}

fn pick(i: usize, n: usize, index: usize, select: bool, menu: Option<(i32, i32)>) {
    let Some((path, target, dir)) = read(|a| {
        let p = &a.panes[i];
        if p.busy || p.loc().mode != 2 || !a.modal.is_empty() {
            return None;
        }
        let level = p.columns.levels.get(n)?;
        let (name, dir) = level.rows.as_ref()?.get(index)?;
        Some((level.path.clone(), level.id(name), *dir))
    }) else {
        return;
    };
    action(&format!("activate:{i}"));
    if dir && !select && menu.is_none() {
        enter(i, &target, None);
    } else {
        if !dir && menu.is_none() {
            edit(|a| a.prefs.info = true);
        }
        enter(i, &path, Some(&target));
        if let Some((x, y)) = menu {
            edit(|a| {
                let p = &mut a.panes[i];
                p.columns.menu = Some((p.id, target, x, y));
            });
        }
    }
}

pub(super) fn pointer(e: &web_sys::MouseEvent, menu: bool) -> bool {
    let Some(target) = e
        .target()
        .and_then(|e| e.dyn_into::<web_sys::Element>().ok())
        .and_then(|t| t.closest(".miller-entry").ok().flatten())
    else {
        return false;
    };
    let number = |attr: &str| {
        target
            .get_attribute(attr)
            .and_then(|v| v.parse::<usize>().ok())
    };
    if let (Some(i), Some(n), Some(index)) = (
        number("data-pane"),
        number("data-level"),
        number("data-index"),
    ) {
        pick(
            i,
            n,
            index,
            e.ctrl_key() || e.shift_key(),
            menu.then_some((e.client_x(), e.client_y())),
        );
    }
    true
}

fn viewport(i: usize, n: usize) -> String {
    format!("level{i}-{n}")
}

fn align(i: usize, n: usize) {
    let Some(node) = document().get_element_by_id(&viewport(i, n)) else {
        return;
    };
    let scroll = edit(|a| {
        let v = a.panes[i].columns.levels.get_mut(n)?;
        if !v.visible {
            return None;
        }
        if v.height != node.client_height() {
            v.height = node.client_height();
            v.invalidate();
        }
        v.rows.as_ref()?;
        if v.cursor.is_none() {
            v.position(a.prefs.row, node.client_height());
            v.invalidate();
        }
        Some(v.scroll)
    });
    if let Some(offset) = scroll {
        node.set_scroll_top(offset);
    }
}

pub(super) fn mounted(i: usize, reveal: bool) {
    if !read(|a| a.panes[i].loc().mode == 2) {
        return;
    }
    if reveal {
        let browser = el(&format!("columns{i}"));
        browser.set_scroll_left(browser.scroll_width() - browser.client_width());
    }
    layout(i);
    let menu = edit(|a| {
        let p = &mut a.panes[i];
        let (id, path, x, y) = p.columns.menu.take()?;
        (p.id == id && a.active == i && a.modal.is_empty() && p.loc().cursor == path)
            .then_some((x, y))
    });
    if let Some((x, y)) = menu {
        context_at(x, y)
    }
}

pub(super) fn observe() {
    let resize = Closure::<dyn FnMut()>::new(|| {
        for i in 0..2 {
            if read(|a| a.panes[i].loc().mode == 2) {
                let active = document()
                    .active_element()
                    .is_some_and(|e| e.id() == format!("list{i}"));
                mounted(i, active)
            }
        }
    });
    if let Ok(observer) = web_sys::ResizeObserver::new(resize.as_ref().unchecked_ref()) {
        for i in 0..2 {
            observer.observe(&el(&format!("columns{i}")))
        }
        resize.forget()
    }
}

pub(super) fn layout(i: usize) {
    if !read(|a| a.panes[i].loc().mode == 2) {
        return;
    }
    let outer = el(&format!("columns{i}"));
    let start = outer.scroll_left();
    let end = start + outer.client_width();
    if start == end {
        return;
    }
    let count = read(|a| a.panes[i].columns.levels.len());
    for n in 0..count {
        let Some(level) = document().get_element_by_id(&format!("column{i}-{n}")) else {
            continue;
        };
        let node = level.unchecked_into::<web_sys::HtmlElement>();
        let visible = node.offset_left() < end && node.offset_left() + node.offset_width() > start;
        let changed = edit(|a| {
            let v = &mut a.panes[i].columns.levels[n];
            if visible != v.visible {
                v.visible = visible;
                // Release large off-screen directories while retaining their offsets.
                if !visible && v.rows.as_ref().is_some_and(|rows| rows.len() > 2048) {
                    v.rows = None;
                }
                if !visible {
                    v.stale = true;
                }
                v.invalidate();
                true
            } else {
                false
            }
        });
        if visible && changed {
            // Wait for the virtual slice to mount before restoring scrollTop.
            later(move || align(i, n));
        } else if visible {
            align(i, n)
        }
    }
    fetch(i);
}

fn fetch(i: usize) {
    // A single read per pane, nearest level first. Navigation cancels stale
    // requests via the same revision counter as the regular listing.
    let Some((n, query)) = edit(|a| {
        let p = &mut a.panes[i];
        if p.columns.loading || p.busy || p.loc().mode != 2 || (i == 1 && !a.prefs.split) {
            return None;
        }
        let (n, v) = p
            .columns
            .levels
            .iter()
            .enumerate()
            .rev()
            .find(|(_, v)| v.visible && (v.stale || v.rows.is_none() && !v.failed))?;
        p.columns.loading = true;
        p.columns.watching = true;
        Some((
            n,
            Query {
                path: v.path.clone(),
                pane: i as u8,
                id: p.id,
                hidden: a.prefs.hidden,
                system: a.prefs.system,
                folders: a.prefs.folders,
                sort: p.loc().sort,
                reverse: p.loc().rev,
                ..Default::default()
            },
        ))
    }) else {
        return;
    };
    spawn_local(async move {
        let id = query.id;
        let result = call::<Items>(Request::Column(query)).await;
        edit(|a| {
            let p = &mut a.panes[i];
            p.columns.loading = false;
            if p.id == id
                && let Some(v) = p.columns.levels.get_mut(n)
                && v.visible
            {
                v.failed = result.is_err();
                v.stale = false;
                let rows = result.ok();
                if v.failed || rows != v.rows {
                    let refreshing = v.rows.is_some() && rows.is_some();
                    v.rows = rows;
                    v.cursor = None;
                    if refreshing {
                        // Changes above the user's viewport must not yank it
                        // back to the highlighted folder.
                        let offset = v.scroll;
                        v.position(a.prefs.row, v.height);
                        v.scroll = offset;
                    }
                    v.invalidate();
                }
            }
        });
        later(move || align(i, n));
        fetch(i);
    })
}

pub(super) fn poll(i: usize) {
    let Some((id, paths)) = edit(|a| {
        let p = &mut a.panes[i];
        let b = &mut p.columns;
        if !b.watching
            || b.loading
            || b.polling
            || p.busy
            || a.drag.is_some()
            || a.running
            || !a.modal.is_empty()
        {
            return None;
        }
        let paths = if i == 0 || a.prefs.split {
            b.levels
                .iter()
                .filter(|v| v.visible)
                .map(|v| v.path.clone())
                .collect()
        } else {
            vec![]
        };
        b.polling = true;
        Some((p.id, paths))
    }) else {
        return;
    };
    spawn_local(async move {
        let closing = paths.is_empty();
        let changed = call::<Vec<String>>(Request::ColumnsChanged(i as u8, id, paths)).await;
        edit(|a| {
            let p = &mut a.panes[i];
            let b = &mut p.columns;
            b.polling = false;
            if p.id == id
                && !b.loading
                && let Ok(changed) = changed
            {
                if closing && (b.levels.is_empty() || (i == 1 && !a.prefs.split)) {
                    b.watching = false;
                }
                for level in &mut b.levels {
                    if changed.contains(&level.path) {
                        level.stale = true;
                    }
                }
            }
        });
        fetch(i);
    });
}

fn scrolled(i: usize, n: usize) {
    let Some(node) = document().get_element_by_id(&viewport(i, n)) else {
        return;
    };
    edit(|a| {
        if let Some(v) = a.panes[i].columns.levels.get_mut(n)
            && v.visible
            && v.rows.is_some()
            && v.scroll != node.scroll_top()
        {
            v.scroll = node.scroll_top().max(0);
            v.invalidate();
        }
    })
}

fn keydown(i: usize, n: usize, e: web_sys::KeyboardEvent) {
    let key = e.key();
    if key == "Tab"
        || key == "F6"
        || key == "F5"
        || e.alt_key()
        || e.ctrl_key() && !matches!(key.as_str(), "c" | "x" | "v" | "a")
    {
        return;
    }
    // The preview cursor is distinct from the active pane's selection.
    // Never dispatch file operations to the rightmost list while exploring.
    e.stop_propagation();
    e.prevent_default();
    if e.ctrl_key() {
        return;
    }
    if key == "ArrowLeft" {
        if n > 0 {
            focus(&viewport(i, n - 1))
        }
        return;
    }
    if key == "Escape" {
        focus(&format!("list{i}"));
        return;
    }
    let node = el(&viewport(i, n));
    if matches!(
        key.as_str(),
        "Enter" | "ArrowRight" | "ContextMenu" | "F10" | " "
    ) {
        if let Some(index) = read(|a| a.panes[i].columns.levels.get(n)?.cursor) {
            let rect = node.get_bounding_client_rect();
            let menu = (key == "ContextMenu" || key == "F10" && e.shift_key())
                .then_some((rect.x() as i32 + 16, rect.y() as i32 + 16));
            pick(i, n, index, key == " ", menu);
        }
        return;
    }
    let offset = edit(|a| {
        let h = a.prefs.row;
        let size = node.client_height();
        let step = (size / h).max(1);
        let v = a.panes[i].columns.levels.get_mut(n)?;
        let rows = v.rows.as_ref()?;
        if rows.is_empty() {
            return None;
        }
        let old = v.cursor.map_or(-1, |x| x as i32);
        let last = rows.len() as i32 - 1;
        let idx = match key.as_str() {
            "ArrowUp" => old - 1,
            "ArrowDown" => old + 1,
            "PageUp" => old - step,
            "PageDown" => old + step,
            "Home" => 0,
            "End" => last,
            _ if key.chars().count() == 1 => {
                let prefix = key.to_lowercase();
                (0..rows.len())
                    .map(|j| (j + (old + 1) as usize) % rows.len())
                    .find(|&j| rows[j].0.to_lowercase().starts_with(&prefix))?
                    as i32
            }
            _ => return None,
        }
        .clamp(0, last);
        v.cursor = Some(idx as usize);
        v.scroll = v.scroll.min(idx * h).max((idx + 1) * h - size).max(0);
        v.invalidate();
        Some(v.scroll)
    });
    if let Some(top) = offset {
        node.set_scroll_top(top);
    }
}

fn slice(i: usize, n: usize) -> AnyView {
    track();
    read(|a| {
        let p = &a.panes[i];
        let Some(v) = p.columns.levels.get(n) else {
            return ().into_any();
        };
        v.dirty.track();
        if !v.visible {
            return ().into_any();
        }
        if v.failed {
            return view!{<div class="miller-note" role="status">{a.tr("Не вдалося прочитати папку. F5 — повторити.|Unable to read folder. Press F5 to retry.").to_owned()}</div>}.into_any();
        }
        let Some(rows) = &v.rows else {
            return view!{<div class="miller-note">{a.tr("Завантаження…|Loading…").to_owned()}</div>}.into_any();
        };
        let h = a.prefs.row;
        let window = v.window(h);
        let first = window.start;
        let count = rows.len();
        let entries=window.map(|idx| {
            let (name,folder)=&rows[idx];
            let path=v.id(name);
            let selected=*folder && name.eq_ignore_ascii_case(&v.branch);
            let glyph=if *folder {
                view!{<span class="glyph folder">{folder_icon(a,&path)}</span>}.into_any()
            } else {
                let ext=name.rsplit_once('.').map(|(_,ext)|ext.to_ascii_lowercase()).unwrap_or_default();
                let file=Entry{ext,path:path.clone(),name:name.clone(),..Default::default()};
                let kind=file.kind();
                view!{<span class=format!("glyph {kind}")>{file_types::entry_icon(a,&file)}</span>}.into_any()
            };
            view!{
                <div class="miller-entry" role="option"
                    id=format!("level{i}-{n}-{idx}") aria-label=name.clone()
                    aria-selected=selected.to_string() aria-posinset=idx+1 aria-setsize=count
                    class:branch=selected class:pointed=v.cursor==Some(idx)
                    data-level=n data-index=idx data-pane=i data-act=folder.then(||format!("go:{path}")) title=path>
                    {glyph}<span class="miller-name">{name.clone()}</span>
                    {folder.then(||icon("chevron-right"))}
                </div>
            }
        }).collect_view();
        view!{
            <div style=format!("height:{}px;--unit:{h}px;position:relative",count*h as usize)>
                <div style=format!("position:absolute;inset-inline:0;top:{}px", first*h as usize)>{entries}</div>
            </div>
        }.into_any()
    })
}

pub(super) fn levels(i: usize) -> impl IntoView {
    view! {
        <For each=move || {
            track();
            let count=read(|a|if a.panes[i].loc().mode==2 {a.panes[i].columns.levels.len()}else{0});
            0..count
        } key=|n| *n children=move |n| {
            let path=move || {
                track();
                read(|a|a.panes[i].columns.levels.get(n).map(|v|v.path.clone()).unwrap_or_default())
            };
            view! {
                <div class="miller-level" id=format!("column{i}-{n}") data-level=n style:width=move||width(i,Some(n))>
                    <button class="miller-title" data-act=move||format!("go:{}",path()) title=path>
                        <span>{move||read(|a|a.name(&path()))}</span>{icon("chevron-right")}
                    </button>
                    <div role="listbox" class="miller-list" id=viewport(i,n) tabindex="0"
                        aria-label=path
                        aria-activedescendant=move || {
                            track();
                            read(|a| {
                                let v=a.panes[i].columns.levels.get(n)?;
                                v.dirty.track();
                                v.cursor.filter(|j|v.visible && v.window(a.prefs.row).contains(j)).map(|j|format!("level{i}-{n}-{j}"))
                            })
                        }
                        on:scroll=move |_|scrolled(i,n) on:keydown=move |e|keydown(i,n,e)>
                        {move||slice(i,n)}
                    </div>
                    {handle(i,Some(n))}
                </div>
            }
        }/>
    }
}

pub(super) fn title(i: usize) -> impl IntoView {
    move || {
        track();
        read(|a| {
            let l = a.panes[i].loc();
            (l.mode == 2).then(|| {
                view! {
                    <div class="miller-title" title=l.path.clone()>
                        <span>{a.name(&l.path)}</span>
                    </div>
                }
            })
        })
    }
}

// Width belongs to the depth, not to a directory. Keep it when a list
// becomes an ancestor without persisting private paths in settings.
const NORMAL: i32 = 256;
thread_local! {
    static WIDTHS:[ArcRwSignal<BTreeMap<usize,i32>>;2]=std::array::from_fn(|_|ArcRwSignal::new(BTreeMap::new()));
}

fn depth(i: usize, n: Option<usize>) -> usize {
    n.unwrap_or_else(|| {
        track();
        read(|a| a.panes[i].columns.levels.len())
    })
}

fn pixels(i: usize, n: Option<usize>) -> i32 {
    let d = depth(i, n);
    WIDTHS.with(|s| s[i].with(|m| m.get(&d).copied().unwrap_or(NORMAL)))
}

pub(super) fn width(i: usize, n: Option<usize>) -> String {
    format!("{}px", pixels(i, n))
}

fn resize(i: usize, n: Option<usize>, value: i32) {
    let d = depth(i, n);
    WIDTHS.with(|s| {
        s[i].update(|m| {
            m.insert(d, value.clamp(200, 360));
        })
    });
    later(move || layout(i))
}

pub(super) fn handle(i: usize, n: Option<usize>) -> impl IntoView {
    view! {
        <div class="miller-grip" role="separator" tabindex="0" aria-orientation="vertical"
            aria-label=move||{
                track();
                let d=depth(i,n)+1;
                read(|a|format!("{} {d}",a.tr("Ширина колонки|Column width")))
            }
            aria-valuemin="200" aria-valuemax="360" aria-valuenow=move||pixels(i,n)
            on:keydown=move |e:web_sys::KeyboardEvent| {
                let value=match e.key().as_str() {
                    "ArrowLeft"=>pixels(i,n)-8, "ArrowRight"=>pixels(i,n)+8,
                    "Home"=>NORMAL,"End"=>360, _=>return,
                };
                e.stop_propagation();
                e.prevent_default();
                resize(i,n,value);
            }
            on:dblclick=move |_|resize(i,n,NORMAL)
            on:pointerdown=move |e:web_sys::PointerEvent| {
                if e.button()==0 && let Some(el)=e.target().and_then(|v|v.dyn_into::<web_sys::Element>().ok()) {
                    let _=el.set_pointer_capture(e.pointer_id());
                }
            }
            on:pointermove=move |e:web_sys::PointerEvent| {
                if e.buttons()==1
                    && let Some(el)=e.target().and_then(|v|v.dyn_into::<web_sys::Element>().ok())
                    && el.has_pointer_capture(e.pointer_id())
                    && let Some(column)=el.parent_element() {
                    let left=column.get_bounding_client_rect().left();
                    resize(i,n,e.client_x()-left.round() as i32);
                }
            }
        ></div>
    }
}
