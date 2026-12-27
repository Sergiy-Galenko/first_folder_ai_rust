use super::*;
type Command = (&'static str, &'static str, &'static str, &'static str);
pub const COMMANDS: &[Command] = &[
    (
        "saveworkspace",
        "Зберегти простір|Save workspace",
        "layers",
        "",
    ),
    (
        "loadworkspace",
        "Відкрити простір|Open workspace",
        "folders",
        "",
    ),
    (
        "remember",
        "Вигляд лише тут|Remember folder view",
        "bookmark",
        "",
    ),
    (
        "forgetview",
        "Скинути вигляд папки|Forget folder view",
        "x",
        "",
    ),
    ("open", "Відкрити|Open", "external-link", "Enter"),
    (
        "openwith",
        "Відкрити за допомогою…|Open with…",
        "layout-grid",
        "",
    ),
    ("quick", "Швидкий перегляд|Quick Look", "eye", "Space"),
    ("props", "Властивості|Properties", "info", "Alt+Enter"),
    ("help", "Довідка пошуку|Search help", "search", "F1"),
    ("newtab", "Нова вкладка|New tab", "plus", "Ctrl+T"),
    ("close", "Закрити вкладку|Close tab", "x", "Ctrl+W"),
    (
        "reopen",
        "Повернути вкладку|Restore tab",
        "history",
        "Ctrl+Shift+T",
    ),
    ("next", "Наступна вкладка|Next tab", "layers", "Ctrl+Tab"),
    ("window", "Нове вікно|New window", "plus", "Ctrl+N"),
    (
        "privatewindow",
        "Нова приватна сесія|New private session",
        "eye",
        "",
    ),
    (
        "tagmanager",
        "Кольори й об’єднання тегів|Tag colors & merge",
        "tags",
        "",
    ),
    (
        "remote",
        "Віддалені сервери (SFTP / FTP / WebDAV)|Remote servers (SFTP / FTP / WebDAV)",
        "hard-drive",
        "",
    ),
    (
        "semantic",
        "Семантичний пошук (гібридний FTS5)|Semantic search (hybrid FTS5)",
        "search",
        "",
    ),
    (
        "ocr",
        "Розпізнати текст (OCR)|Recognize text (OCR)",
        "file-text",
        "",
    ),
    (
        "folderchat",
        "AI-чат по поточній папці|Folder-context AI chat",
        "star",
        "",
    ),
    ("back", "Назад|Back", "arrow-left", "Alt+ArrowLeft"),
    ("forward", "Уперед|Forward", "arrow-right", "Alt+ArrowRight"),
    ("up", "Вгору|Up", "arrow-up", "Alt+ArrowUp"),
    ("path", "Шлях|Path", "folder-open", "Ctrl+L"),
    ("search", "Пошук|Search", "search", "Ctrl+F"),
    (
        "content",
        "Пошук у вмісті файлів|Search file contents",
        "list-filter",
        "Ctrl+Shift+F",
    ),
    (
        "switchpane",
        "Перейти до іншої панелі|Switch pane",
        "split",
        "F6",
    ),
    (
        "delete",
        "До кошика Viter|Move to Viter Trash",
        "trash-2",
        "Delete",
    ),
    (
        "recycle",
        "До Кошика Windows|Move to Windows Recycle Bin",
        "trash-2",
        "",
    ),
    (
        "shellmenu",
        "Меню Windows (розширення)…|Windows menu (extensions)…",
        "ellipsis",
        "",
    ),
    ("queue-tool", "Черга копіювання|Copy queue", "copy", ""),
    ("files-tool", "Файлові операції|File tools", "files", ""),
    (
        "developer",
        "Інструменти розробника|Developer tools",
        "file-code",
        "",
    ),
    ("storage", "Аналіз диска|Disk usage", "hard-drive", ""),
    ("ai-tool", "Viter AI", "star", ""),
    ("palette", "Команди|Commands", "command", "Ctrl+K"),
    ("refresh", "Оновити|Refresh", "refresh-cw", "F5"),
    ("mode:0", "Список|List", "list", "Ctrl+1"),
    ("mode:1", "Сітка|Grid", "layout-grid", "Ctrl+2"),
    ("mode:2", "Колонки|Columns", "columns-3", "Ctrl+3"),
    (
        "mode:3",
        "Галерея|Gallery",
        "gallery-horizontal-end",
        "Ctrl+4",
    ),
    ("side", "Навігація|Sidebar", "panel-left", "Ctrl+B"),
    ("info", "Інспектор|Inspector", "panel-right", "Alt+P"),
    ("split", "Дві панелі|Dual panes", "split", "Ctrl+Shift+S"),
    ("select", "Виділити все|Select all", "check", "Ctrl+A"),
    ("copy", "Копіювати|Copy", "copy", "Ctrl+C"),
    ("cut", "Вирізати|Cut", "scissors", "Ctrl+X"),
    ("paste", "Вставити|Paste", "clipboard-paste", "Ctrl+V"),
    (
        "copyPath",
        "Копіювати шлях|Copy path",
        "copy",
        "Ctrl+Shift+C",
    ),
    (
        "mkdir",
        "Створити папку|New folder",
        "folder-plus",
        "Ctrl+Shift+N",
    ),
    ("file", "Створити файл|New file", "file", ""),
    ("rename", "Перейменувати|Rename", "pencil", "F2"),
    (
        "undo",
        "Скасувати останню операцію|Undo last operation",
        "history",
        "Ctrl+Z",
    ),
    ("collect", "На полицю|Add to shelf", "inbox", "Ctrl+Shift+P"),
    ("journal", "Журнал|Journal", "history", "Ctrl+J"),
    (
        "updates",
        "Перевірити оновлення|Check for updates",
        "refresh-cw",
        "",
    ),
    ("settings", "Налаштування|Settings", "settings", "Ctrl+,"),
    ("panels", "Редактор панелей|Panel editor", "panel-left", ""),
    (
        "foldercolor",
        "Значок і колір папки|Folder icon and color",
        "folder",
        "",
    ),
    (
        "background",
        "Фон і прозорість|Background and transparency",
        "image",
        "",
    ),
    ("organize", "Розкласти|Organize", "layers", ""),
    ("tags", "Теги|Tags", "tags", ""),
    ("shelf", "Полиця|Shelf", "inbox", ""),
    ("save", "Зберегти пошук|Save search", "save", ""),
    ("clear", "Очистити фільтри|Clear filters", "x", ""),
    ("sort", "Сортування|Sort", "arrow-down-up", ""),
    ("more", "Ще|More", "ellipsis", "Shift+F10"),
    ("dismiss", "Закрити|Dismiss", "x", ""),
    ("pin", "Обране ±|Favorite ±", "star", ""),
    (
        "reveal",
        "Показати в папці|Show in folder",
        "folder-open",
        "",
    ),
    ("duplicate", "Дублювати|Duplicate", "files", ""),
    (
        "duplicates",
        "Знайти дублікати|Find duplicates",
        "files",
        "",
    ),
    (
        "compare",
        "Порівняти папки|Compare folders",
        "folder-sync",
        "",
    ),
    (
        "othercopy",
        "Копіювати в іншу панель|Copy to other pane",
        "copy",
        "",
    ),
    (
        "othermove",
        "Перемістити в іншу панель|Move to other pane",
        "folders",
        "",
    ),
    ("zip", "Створити ZIP|Create ZIP", "archive", ""),
    ("extract", "Розпакувати|Extract", "package-open", ""),
    ("bin", "Відкрити кошик|Open Recycle Bin", "trash-2", ""),
    (
        "index",
        "Індексувати папку|Index folder",
        "folder-search",
        "",
    ),
    ("clearindex", "Очистити індекс|Clear index", "x", ""),
    ("clearhistory", "Очистити недавні|Clear recent", "x", ""),
    ("keys", "Клавіші|Shortcuts", "command", ""),
    ("export", "Експорт JSON|Export JSON", "save", ""),
    ("import", "Імпорт JSON|Import JSON", "download", ""),
    ("saveprofile", "Зберегти профіль|Save profile", "save", ""),
    (
        "loadprofile",
        "Завантажити профіль|Load profile",
        "folder",
        "",
    ),
    ("restore", "Повернути попереднє|Revert", "history", ""),
    (
        "reset",
        "Скинути налаштування|Reset settings",
        "refresh-cw",
        "",
    ),
    ("tabpin", "Закріпити вкладку ±|Pin tab ±", "pin", ""),
    ("tableft", "Вкладку ліворуч|Move tab left", "arrow-left", ""),
    (
        "tabright",
        "Вкладку праворуч|Move tab right",
        "arrow-right",
        "",
    ),
    ("shelfcopy", "Копіювати сюди|Copy here", "copy", ""),
    ("shelfmove", "Перемістити сюди|Move here", "folders", ""),
    ("shelfclear", "Очистити полицю|Clear shelf", "x", ""),
    ("shelfzip", "ZIP", "archive", ""),
    ("stop", "Зупинити|Stop", "x", ""),
];
pub fn key_for<'a>(a: &'a App, c: &Command) -> &'a str {
    a.prefs.keys.get(c.0).map(String::as_str).unwrap_or(c.3)
}
pub fn parent(s: &str) -> String {
    let trimmed = s.trim_end_matches('\\');
    let Some((dir, _)) = trimmed.rsplit_once('\\') else {
        return s.into();
    };
    if dir.ends_with(':') {
        format!("{dir}\\")
    } else {
        dir.into()
    }
}
pub fn go(path: &str) {
    let l = read(|a| {
        let (mode, sort, rev) =
            a.folders
                .get(path)
                .copied()
                .unwrap_or((a.loc().mode, a.loc().sort, a.loc().rev));
        Location {
            mode,
            sort,
            rev,
            ..Location::new(path)
        }
    });
    load(read(|a| a.active), Some(l), false)
}
fn activate(i: usize) {
    if read(|a| a.active != i) {
        change(|a| a.active = i);
        session::save_now();
        input("search").set_value(&read(|a| a.loc().text.clone()));
        focus(&format!("list{i}"));
        inspect()
    }
}
pub(super) fn show(id: &str, initial: String) {
    change(|a| {
        a.modal = id.into();
        a.form = initial;
        a.menu_at = None
    });
    let d = el("dialog").unchecked_into::<web_sys::HtmlDialogElement>();
    let _ = d.remove_attribute("style");
    if !d.open() {
        let _ = d.show_modal();
    }
    later(|| {
        if document().get_element_by_id("value").is_some() {
            let field = input("value");
            focus("value");
            field.select();
            if read(|a| a.modal == "rename") {
                let s = field.value();
                let n = s
                    .strip_suffix(".tar.gz")
                    .or_else(|| s.rsplit_once('.').map(|x| x.0))
                    .filter(|s| !s.is_empty())
                    .unwrap_or(&s);
                let _ = field.set_selection_range(0, n.encode_utf16().count() as u32);
            }
        }
    })
}
pub fn close_modal() {
    appearance::cancel();
    let _ = el("dialog").remove_attribute("style");
    el("dialog")
        .unchecked_into::<web_sys::HtmlDialogElement>()
        .close();
    change(|a| {
        if a.modal == "plan" {
            a.serial += 1;
            a.planning = false;
            a.plan = Plan::default();
            a.work.clear();
            a.draft_paths.clear();
            a.draft_root = None;
        }
        a.comparison = None;
        a.panel_drag = None;
        a.modal.clear();
        a.quick = Default::default();
        a.menu_at = None
    });
    focus(&format!("list{}", read(|a| a.active)));
    inspect()
}
pub fn search_input() {
    let s = input("search").value();
    edit(|a| {
        let i = a.active;
        let p = &mut a.panes[i];
        p.id += 1;
        p.busy = true;
        let l = p.loc_mut();
        l.text = s;
        l.scroll = 0;
        if l.text.is_empty() {
            l.scope = 0;
        }
        p.timer = Some(Timeout::new(a.tuning.search_ms, move || {
            load(i, None, false)
        }));
    })
}
fn select(i: usize, idx: usize, ctrl: bool, shift: bool) {
    activate(i);
    change(|a| {
        let p = a.pane_mut();
        if p.busy || idx >= p.rows.len() {
            return;
        }
        p.cursor_index = Some(idx);
        let path = p.rows[idx].path.clone();
        let anchor = p.loc().anchor.min(p.rows.len() - 1);
        let keys = if shift {
            p.rows[idx.min(anchor)..=idx.max(anchor)]
                .iter()
                .map(|e| e.path.clone())
                .collect()
        } else {
            Vec::new()
        };
        let l = p.loc_mut();
        if !ctrl {
            l.selected.clear()
        }
        l.cursor = path.clone();
        if shift {
            l.selected.extend(keys)
        } else {
            l.anchor = idx;
            if !l.selected.insert(path.clone()) {
                l.selected.remove(&path);
                if let Some(other) = l.selected.iter().next() {
                    l.cursor.clone_from(other);
                } else {
                    l.cursor.clear();
                }
            }
        }
        p.cursor_index = p.current_index();
        p.summarize();
        if p.loc().mode == 2 && !ctrl && !shift && !p.rows[idx].dir {
            a.prefs.info = true;
        }
    });
    focus(&format!("list{i}"));
    inspect()
}
pub fn reveal_cursor() {
    let (i, top, h, horizontal) = read(|a| {
        let p = a.pane();
        let idx = p.current_index().unwrap_or(0);
        let (h, c) = geometry(p, &a.prefs);
        (a.active, idx as i32 / c * h, h, p.loc().mode == 3)
    });
    let e = el(&format!("list{i}"));
    if horizontal {
        if top < e.scroll_left() {
            e.set_scroll_left(top)
        } else if top + h > e.scroll_left() + e.client_width() {
            e.set_scroll_left(top + h - e.client_width())
        }
    } else if top < e.scroll_top() {
        e.set_scroll_top(top)
    } else if top + h > e.scroll_top() + e.client_height() {
        e.set_scroll_top(top + h - e.client_height())
    }
}
fn target(e: &web_sys::MouseEvent, sel: &str) -> Option<web_sys::Element> {
    e.target()?
        .dyn_into::<web_sys::Element>()
        .ok()?
        .closest(sel)
        .ok()
        .flatten()
}
fn row(e: &web_sys::MouseEvent) -> Option<(usize, usize)> {
    let t = target(e, "[data-row]")?;
    Some((
        t.get_attribute("data-pane")?.parse().ok()?,
        t.get_attribute("data-row")?.parse().ok()?,
    ))
}
pub fn click(e: web_sys::MouseEvent) {
    if read(|a| a.menu_at.is_some())
        && e.target()
            .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|t| t.id() == "dialog")
    {
        close_modal();
        return;
    }
    if edit(|a| std::mem::take(&mut a.dragged)) {
        return;
    }
    if columns::pointer(&e, false) {
        return;
    }
    if let Some((i, n)) = row(&e) {
        if read(|a| a.panes[i].busy || n >= a.panes[i].rows.len()) {
            return;
        }
        let double = edit(|a| {
            let p = a.panes[i].rows[n].path.clone();
            let now = js_sys_time();
            let twice = a.last_click.0 == p
                && now - a.last_click.1 < 430.
                && !e.ctrl_key()
                && !e.shift_key();
            a.last_click = if twice { Default::default() } else { (p, now) };
            twice
        });
        select(i, n, e.ctrl_key(), e.shift_key());
        if double
            || (!e.ctrl_key()
                && !e.shift_key()
                && read(|a| a.loc().mode == 2 && a.pane().current().is_some_and(|x| x.dir)))
        {
            action("open")
        }
        return;
    }
    if let Some(t) = target(&e, "[data-pane]") {
        activate(t.get_attribute("data-pane").unwrap().parse().unwrap())
    }
    if let Some(id) = target(&e, "[data-act]").and_then(|t| t.get_attribute("data-act")) {
        action(&id)
    } else if target(&e, ".list").is_some() {
        change(|a| {
            let l = a.pane_mut().loc_mut();
            l.selected.clear();
            l.cursor.clear();
            a.pane_mut().summarize()
        });
        inspect()
    }
}
pub fn context(e: web_sys::MouseEvent) {
    if target(&e, "input,textarea,pre").is_some() {
        return;
    }
    e.prevent_default();
    if read(|a| !a.modal.is_empty()) {
        return;
    }
    if columns::pointer(&e, true) {
        return;
    }
    if let Some((i, n)) = row(&e) {
        if read(|a| a.panes[i].busy || n >= a.panes[i].rows.len()) {
            return;
        }
        activate(i);
        if !read(|a| a.loc().selected.contains(&a.pane().rows[n].path)) {
            select(i, n, false, false)
        }
    }
    if let Some(t) = target(&e, ".tab button").and_then(|t| t.get_attribute("data-act")) {
        action(&t.replace("close:", "tab:"));
        show("tabmenu", String::new())
    } else {
        if row(&e).is_none() {
            if let Some(t) = target(&e, "[data-pane]") {
                activate(t.get_attribute("data-pane").unwrap().parse().unwrap());
            }
            if target(&e, ".list").is_some() {
                edit(|a| {
                    let p = a.pane_mut();
                    p.loc_mut().selected.clear();
                    p.loc_mut().cursor.clear();
                    p.summarize()
                })
            }
        }
        show("context", String::new())
    }
    edit(|a| a.menu_at = Some((e.client_x(), e.client_y())));
    later(position_menu);
}
fn position_menu() {
    let Some((x, y)) = read(|a| a.menu_at) else {
        return;
    };
    let dialog = el("dialog");
    let vw = document().document_element().unwrap().client_width();
    let vh = document().document_element().unwrap().client_height();
    let left = x.min(vw - dialog.offset_width() - 8).max(8);
    let top = y.min(vh - dialog.offset_height() - 8).max(8);
    let _ = dialog.set_attribute("style", &format!("left:{left}px;top:{top}px"));
}
pub(super) fn context_at(x: i32, y: i32) {
    show("context", String::new());
    edit(|a| a.menu_at = Some((x, y)));
    later(position_menu);
}
pub fn middle(e: web_sys::MouseEvent) {
    if e.button() == 1
        && let Some((i, n)) = row(&e)
    {
        change(|a| {
            let p = &mut a.panes[i];
            let item = &p.rows[n];
            if item.dir {
                p.tabs.push(Tab {
                    loc: Location::new(&item.path),
                    ..Default::default()
                })
            }
        })
    }
}
pub fn option_change(e: web_sys::Event) {
    if let Some(select) = e
        .target()
        .and_then(|t| t.dyn_into::<web_sys::HtmlSelectElement>().ok())
        && let Some(k) = select.get_attribute("data-face")
    {
        select_face(&k, select.selected_index());
        return;
    }
    let Some(t) = e
        .target()
        .and_then(|e| e.dyn_into::<web_sys::HtmlInputElement>().ok())
    else {
        return;
    };
    let Some(k) = t.get_attribute("data-option") else {
        return;
    };
    let n = t.value_as_number() as i32;
    remember_control();
    change(|a| {
        let p = &mut a.prefs;
        match k.as_str() {
            "font" => p.font = n,
            "weight" => p.weight = n,
            "lines" => p.lines = n,
            "row" => p.row = n,
            "left" => p.left = n,
            "right" => p.right = n,
            "zoom" => p.zoom = n,
            _ => (),
        }
    });
    persist();
    measure(0);
    measure(1)
}
fn chord(e: &web_sys::KeyboardEvent) -> String {
    let key = e.key();
    let keyboard_code = e.code();
    let k = if let Some(code) = keyboard_code
        .strip_prefix("Key")
        .or_else(|| keyboard_code.strip_prefix("Digit"))
    {
        code.to_owned()
    } else if keyboard_code == "Comma" {
        ",".into()
    } else if key == " " {
        "Space".into()
    } else {
        key.clone()
    };
    format!(
        "{}{}{}{}",
        if e.ctrl_key() { "Ctrl+" } else { "" },
        if e.alt_key() { "Alt+" } else { "" },
        if e.shift_key() { "Shift+" } else { "" },
        k
    )
}
pub fn keyboard(e: web_sys::KeyboardEvent) {
    let key = e.key();
    if let Some(grip) = e
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .and_then(|el| el.get_attribute("data-resize"))
        && matches!(key.as_str(), "ArrowLeft" | "ArrowRight" | "Home")
    {
        e.prevent_default();
        let step = if key == "ArrowLeft" { -8 } else { 8 };
        change(|a| {
            if grip == "left" {
                a.prefs.left = if key == "Home" {
                    228
                } else {
                    (a.prefs.left + step).clamp(184, 340)
                }
            } else {
                a.prefs.right = if key == "Home" {
                    308
                } else {
                    (a.prefs.right - step).clamp(260, 440)
                }
            }
        });
        persist();
        later(|| {
            measure(0);
            measure(1)
        });
        return;
    }
    let text = e
        .target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .is_some_and(|t| matches!(t.tag_name().as_str(), "INPUT" | "TEXTAREA" | "SELECT"));
    let modal = read(|a| a.modal.clone());
    if e.is_composing() {
        return;
    }
    if modal == "shortcut" && text && !matches!(key.as_str(), "Escape" | "Tab") {
        e.prevent_default();
        if key == "Enter" && !e.alt_key() && !e.ctrl_key() && !e.shift_key() {
            action("apply")
        } else if !matches!(
            key.as_str(),
            "Control" | "Alt" | "Shift" | "Meta" | "AltGraph"
        ) {
            let combination = chord(&e);
            input("value").set_value(if key == "Backspace" { "" } else { &combination });
            el("key-warning").set_text_content(None);
        }
        return;
    }
    if modal == "report"
        && !text
        && read(|a| {
            COMMANDS
                .iter()
                .any(|c| c.0 == "undo" && key_for(a, c) == chord(&e))
        })
    {
        e.prevent_default();
        if !e.repeat() {
            close_modal();
            action("undo")
        }
        return;
    }
    if modal == "quick" {
        if e.target()
            .and_then(|x| x.dyn_into::<web_sys::Element>().ok())
            .is_some_and(|x| {
                matches!(x.tag_name().as_str(), "AUDIO" | "VIDEO")
                    || (key == " " && x.tag_name() == "BUTTON")
            })
            && key != "Escape"
        {
            return;
        }
        if key == "Escape" {
            e.prevent_default();
            close_modal();
            return;
        }
        if matches!(
            key.as_str(),
            "ArrowLeft" | "ArrowRight" | "ArrowUp" | "ArrowDown"
        ) {
            e.prevent_default();
            action(if matches!(key.as_str(), "ArrowLeft" | "ArrowUp") {
                "prevfile"
            } else {
                "nextfile"
            })
        } else if key == " " {
            e.prevent_default();
            close_modal()
        }
        return;
    }
    if !modal.is_empty() {
        if matches!(
            modal.as_str(),
            "context" | "more" | "palette" | "tabmenu" | "sort" | "openwith" | "keys"
        ) && matches!(key.as_str(), "ArrowDown" | "ArrowUp" | "Home" | "End")
            && !(text && matches!(key.as_str(), "Home" | "End"))
        {
            e.prevent_default();
            if let Ok(buttons) =
                document().query_selector_all("#dialog .menu button:not([hidden]):not(:disabled)")
            {
                let len = buttons.length();
                if len > 0 {
                    let current = document().active_element();
                    let index = (0..len).find(|i| {
                        buttons
                            .item(*i)
                            .is_some_and(|node| node.is_same_node(current.as_deref()))
                    });
                    let next = match key.as_str() {
                        "Home" => 0,
                        "End" => len - 1,
                        "ArrowUp" => index.map_or(len - 1, |n| (n + len - 1) % len),
                        _ => index.map_or(0, |n| (n + 1) % len),
                    };
                    if let Some(b) = buttons.item(next) {
                        let _ = b.unchecked_into::<web_sys::HtmlElement>().focus();
                    }
                }
            }
            return;
        }
        if key == "Escape" {
            e.prevent_default();
            close_modal();
            return;
        }
        if text
            && key == "Enter"
            && !matches!(modal.as_str(), "settings" | "plan" | "panels" | "import")
        {
            e.prevent_default();
            if matches!(modal.as_str(), "palette" | "keys") {
                if let Ok(Some(b)) = document().query_selector(".cmd:not([hidden])") {
                    b.unchecked_into::<web_sys::HtmlElement>().click()
                }
            } else if document().get_element_by_id("apply").is_some() {
                action("apply")
            }
        }
        return;
    }
    if e.alt_key() && e.code() == "KeyD" && modal.is_empty() {
        e.prevent_default();
        address::open();
        return;
    }
    if text {
        if key == "Escape" {
            e.prevent_default();
            action("clear");
            focus(&format!("list{}", read(|a| a.active)))
        }
        if key == "Enter" {
            focus(&format!("list{}", read(|a| a.active)))
        }
        if !e.ctrl_key() || !matches!(e.code().as_str(), "KeyL" | "KeyF" | "KeyK") {
            return;
        }
    }
    if matches!(key.as_str(), "Enter" | " ")
        && document()
            .active_element()
            .is_some_and(|x| x.tag_name() == "BUTTON")
    {
        return;
    }
    if key == "ContextMenu"
        || (key == "F10"
            && e.shift_key()
            && read(|a| {
                COMMANDS
                    .iter()
                    .any(|c| c.0 == "more" && key_for(a, c) == "Shift+F10")
            }))
    {
        e.prevent_default();
        if !e.repeat() {
            let active = read(|a| a.active);
            let list = el(&format!("list{active}"));
            let anchor = list
                .query_selector(".cursor")
                .ok()
                .flatten()
                .map(|n| n.get_bounding_client_rect())
                .unwrap_or_else(|| list.get_bounding_client_rect());
            context_at(anchor.left() as i32 + 16, anchor.top() as i32 + 12);
        }
        return;
    }
    let chord = chord(&e);
    if let Some(c) = read(|a| COMMANDS.iter().find(|x| key_for(a, x) == chord)) {
        e.prevent_default();
        if !e.repeat() {
            action(c.0)
        }
        return;
    }
    if key == " " && e.ctrl_key() {
        e.prevent_default();
        if let Some((i, n)) = read(|a| a.pane().current_index().map(|n| (a.active, n))) {
            select(i, n, true, false)
        }
        return;
    }
    if e.ctrl_key() || e.alt_key() {
        return;
    }
    if read(|a| a.loc().mode == 2) && matches!(key.as_str(), "ArrowLeft" | "ArrowRight") {
        e.prevent_default();
        if key == "ArrowLeft" {
            action("up");
        } else if read(|a| a.pane().current().is_some_and(|x| x.dir)) {
            action("open");
        } else if read(|a| a.pane().current().is_some() && !a.prefs.info) {
            action("info");
        }
        return;
    }
    let pos = edit(|a| {
        if key.chars().count() == 1 {
            let now = js_sys_time();
            if now - a.last > 850. {
                a.typing.clear()
            }
            a.last = now;
            a.typing.push_str(&key.to_lowercase());
            return a
                .pane()
                .rows
                .iter()
                .position(|x| x.name.to_lowercase().starts_with(&a.typing));
        }
        let p = a.pane();
        if p.rows.is_empty() {
            return None;
        }
        let n = p.current_index().map_or(-1, |x| x as i32);
        let (h, c) = geometry(p, &a.prefs);
        let viewport = if p.loc().mode == 3 { p.width } else { p.height };
        let page = (viewport / h).max(1) * c;
        let ix = match key.as_str() {
            "Home" => 0,
            "End" => p.rows.len() as i32 - 1,
            "ArrowDown" => {
                if n < 0 {
                    0
                } else {
                    n + c
                }
            }
            "ArrowUp" => n - c,
            "ArrowLeft" => n - 1,
            "ArrowRight" => n + 1,
            "PageDown" => n + page,
            "PageUp" => n - page,
            _ => return None,
        };
        Some(ix.clamp(0, p.rows.len() as i32 - 1) as usize)
    });
    if let Some(n) = pos {
        e.prevent_default();
        select(read(|a| a.active), n, false, e.shift_key());
        reveal_cursor()
    }
}
fn js_sys_time() -> f64 {
    web_sys::js_sys::Date::now()
}

fn history(back: bool) {
    let ok = edit(|a| {
        let t = a.pane_mut().tab_mut();
        let (from, to) = if back {
            (&mut t.back, &mut t.next)
        } else {
            (&mut t.next, &mut t.back)
        };
        if let Some(old) = from.pop() {
            to.push(std::mem::replace(&mut t.loc, old));
            true
        } else {
            false
        }
    });
    if ok {
        refresh()
    }
}
fn plan() {
    let (kind, items, dests, serial) = edit(|a| {
        let kind = a.action.clone();
        if kind == "delete" {
            a.serial += 1;
            return (kind, a.work.clone(), vec![], a.serial);
        }
        let root = a.dest.trim_end_matches('\\');
        let dests = a
            .work
            .iter()
            .enumerate()
            .map(|(i, e)| {
                if matches!(kind.as_str(), "mkdir" | "file" | "zip" | "extract") {
                    return a.dest.clone();
                }
                if kind == "rename" {
                    let stem = e
                        .name
                        .rsplit_once('.')
                        .filter(|x| !x.0.is_empty())
                        .map(|x| x.0)
                        .unwrap_or(&e.name);
                    let name = a
                        .dest
                        .replace("{name}", stem)
                        .replace("{date:yyyy-MM-dd}", e.modified.get(..10).unwrap_or(""))
                        .replace("{n:003}", &format!("{:03}", i + 1))
                        .replace("{ext}", &e.ext);
                    return format!(
                        "{}\\{}",
                        parent(&e.path).trim_end_matches('\\'),
                        if e.ext.is_empty() && a.dest.ends_with(".{ext}") {
                            name.trim_end_matches('.')
                        } else {
                            &name
                        }
                    );
                }
                let group = match a.rule {
                    1 => a.tr(match e.kind() {
                        "image" => "Зображення|Images",
                        "archive" => "Архіви|Archives",
                        "file-text" => "Документи|Documents",
                        "music" => "Музика|Music",
                        "video" => "Відео|Videos",
                        "file-code" => "Код|Code",
                        _ => "Інше|Other",
                    }),
                    2 => e.modified.get(..7).unwrap_or("Other"),
                    3 => e
                        .tags
                        .split(',')
                        .next()
                        .filter(|s| !s.is_empty())
                        .unwrap_or("Other"),
                    _ => "",
                };
                let name = if e.name.is_empty() {
                    e.path.rsplit('\\').next().unwrap_or("")
                } else {
                    &e.name
                };
                if group.is_empty() {
                    format!("{root}\\{name}")
                } else {
                    format!("{root}\\{group}\\{name}")
                }
            })
            .collect();
        a.serial += 1;
        (kind, a.work.clone(), dests, a.serial)
    });
    request_plan(kind, items, dests, serial)
}
pub(super) fn request_plan(kind: String, items: Vec<Entry>, dests: Vec<String>, serial: u32) {
    change(|a| a.planning = true);
    spawn_local(async move {
        let result = call::<Plan>(Request::Plan(kind, items, dests)).await;
        if read(|a| a.serial != serial) {
            return;
        }
        change(|a| {
            a.planning = false;
            match result {
                Ok(p) => {
                    a.plan = p;
                    a.plan_start = 0;
                    a.draft_paths.clear();
                    a.draft_root = None;
                    a.modal = "plan".into();
                    a.message.clear()
                }
                Err(e) => {
                    a.message = e;
                    a.modal.clear()
                }
            }
        })
    })
}
pub fn prepare(kind: &str, items: Vec<Entry>, dest: Option<String>) {
    if read(|a| a.running) {
        return;
    }
    if items.is_empty() {
        error("Виберіть файли • Select files".into());
        return;
    }
    close_modal();
    edit(|a| {
        a.excluded.clear();
        a.work = items;
        a.dest = dest.unwrap_or_else(|| a.loc().path.clone());
        a.rule = usize::from(kind == "organize");
        a.action = if kind == "organize" {
            "move".into()
        } else {
            kind.into()
        }
    });
    plan()
}
fn report(p: Plan) {
    refresh_space();
    tools::queue_status();
    let lines = p
        .steps
        .iter()
        .map(|s| {
            format!(
                "{}  →  {}\n{}",
                s.source.path,
                s.dest,
                if s.error.is_empty() {
                    "✓".to_owned()
                } else {
                    read(|a| a.diagnostic(&s.error))
                }
            )
        })
        .collect::<Vec<_>>()
        .join("\n\n");
    change(|a| {
        a.running = false;
        a.status.clear();
        a.cut.clear();
        let done: HashSet<_> = p
            .steps
            .iter()
            .filter(|s| s.error.is_empty())
            .map(|s| &s.source.path)
            .collect();
        a.shelf.retain(|e| !done.contains(&e.path));
        smart::save_shelf(a);
        a.plan = Plan::default();
        a.work.clear();
    });
    refresh();
    if read(|a| a.prefs.split) {
        load(1 - read(|a| a.active), None, false)
    }
    show("report", lines)
}
fn apply() {
    let m = read(|a| a.modal.clone());
    if m == "content" {
        tools::content_search();
        return;
    }
    let v = input("value").value();
    if m == "shortcut" {
        let valid = edit(|a| {
            let id = a.shortcut.clone();
            let mut p = a.prefs.clone();
            p.keys.insert(id, v);
            if !p.keys_valid() {
                return false;
            }
            a.prefs = p;
            true
        });
        if valid {
            persist();
            show("keys", String::new())
        } else {
            read(|a| {
                el("key-warning").set_text_content(Some(a.tr("Комбінацію вже зайнято або вона недоступна|Shortcut already used or unavailable")))
            })
        }
        return;
    }
    if v.trim().is_empty() && m != "tags" {
        return;
    }
    let current = read(|a| a.loc().path.clone());
    let files = if matches!(m.as_str(), "tags" | "rename" | "zip" | "extract") {
        read(|a| a.pane().chosen())
    } else {
        vec![]
    };
    close_modal();
    match m.as_str() {
        "path" => go(v.trim_matches('"')),
        "save" => change(|a| {
            let l = a.loc();
            a.smart.insert(
                v,
                Location {
                    path: l.path.clone(),
                    text: l.text.clone(),
                    scope: l.scope,
                    mode: l.mode,
                    sort: l.sort,
                    rev: l.rev,
                    ..Default::default()
                },
            );
            save("smart", &a.smart)
        }),
        "tags" => run(Request::Tags(files, v), |_: serde_json::Value| {
            smart::load_tag_colors();
            refresh();
            if read(|a| a.prefs.split) {
                load(1 - read(|a| a.active), None, false)
            }
        }),
        "mkdir" | "file" => prepare(
            &m,
            vec![Entry::default()],
            Some(format!("{}\\{v}", current.trim_end_matches('\\'))),
        ),
        "rename" => prepare("rename", files, Some(v)),
        "zip" | "shelfzip" | "extract" => prepare(
            if m == "extract" { "extract" } else { "zip" },
            if m == "shelfzip" {
                read(|a| a.shelf.clone())
            } else {
                files
            },
            Some(format!("{}\\{v}", current.trim_end_matches('\\'))),
        ),
        "index" => {
            let consent = read(|a| a.index_consent);
            run(
                Request::IndexConfig {
                    path: v,
                    content: consent,
                },
                |info: IndexedRoot| {
                    smart::load_index_status();
                    show(
                        "report",
                        format!(
                            "SQLite FTS5 · {} ({} files, content: {})",
                            info.path,
                            info.files,
                            if info.content { "ON" } else { "OFF" }
                        ),
                    )
                },
            )
        }
        "compare" => run(Request::Compare(current, v), |s| show("report", s)),
        "saveworkspace" => persist_workspace(&v),
        "loadworkspace" => {
            run(
                Request::Load(format!("workspace:{v}")),
                |s: String| match serde_json::from_str::<Workspace>(&s) {
                    Ok(w) => {
                        change(|a| w.restore(a));
                        load(0, None, false);
                        if read(|a| a.prefs.split) {
                            load(1, None, false)
                        }
                    }
                    Err(_) => error("Простір не знайдено • Workspace not found".into()),
                },
            )
        }
        "saveprofile" => read(|a| save(&format!("profile:{v}"), &a.prefs)),
        "loadprofile" => {
            run(
                Request::Load(format!("profile:{v}")),
                |s: String| match serde_json::from_str::<Prefs>(&s) {
                    Ok(p) if p.valid() => apply_prefs(p),
                    _ => error("Профіль не знайдено • Profile not found".into()),
                },
            )
        }
        _ => (),
    }
}
pub(super) fn apply_prefs(mut p: Prefs) {
    change(|a| {
        p.private = a.prefs.private;
        a.previous = a.prefs.clone();
        a.prefs = p;
        if !a.prefs.split {
            a.active = 0;
        }
        a.pane_mut().loc_mut().mode = a.prefs.mode
    });
    persist();
    refresh();
    if read(|a| a.prefs.split) {
        load(1 - read(|a| a.active), None, false)
    }
}
pub fn action(id: &str) {
    let (cmd, arg) = id.split_once(':').unwrap_or((id, ""));
    let n = arg.parse::<usize>().unwrap_or_default();
    let modal = read(|a| a.modal.clone());
    if matches!(modal.as_str(), "settings" | "panels" | "welcome")
        || matches!(cmd, "profile-include" | "profile-all")
    {
        remember_control();
    }
    if matches!(
        modal.as_str(),
        "palette" | "more" | "tabmenu" | "sort" | "context"
    ) {
        close_modal()
    }
    let i = read(|a| a.active);
    let chosen = || read(|a| a.pane().chosen());
    let current = || {
        read(|a| {
            if a.modal == "quick" {
                a.quick.get(a.position).cloned()
            } else {
                a.pane().current().cloned()
            }
        })
    };
    if read(|a| a.pane().busy)
        && matches!(
            cmd,
            "open"
                | "select"
                | "openwith"
                | "rename"
                | "delete"
                | "cut"
                | "copy"
                | "paste"
                | "collect"
                | "organize"
                | "duplicate"
                | "quick"
                | "tags"
                | "mkdir"
                | "file"
        )
    {
        return;
    }
    if desktop::handle(cmd, arg)
        || appearance::handle(cmd, arg)
        || smart::handle_action(cmd, arg)
        || hub::handle_action(cmd, arg)
    {
        return;
    }
    match cmd {
        "switchpane" => {
            if read(|a| a.prefs.split) {
                activate(1 - i)
            } else {
                action("split");
                activate(1)
            }
        }
        "content" => show("content", String::new()),
        "delete" => {
            if read(|a| a.win_recycle) {
                let items = chosen();
                if !items.is_empty() {
                    run(Request::ShellRecycle(items), |_: usize| refresh());
                }
            } else {
                prepare("delete", chosen(), None)
            }
        }
        "queue-tool" | "files-tool" | "ai-tool" | "developer" | "storage" => el(cmd).click(),
        "compareplan" => tools::compare(),
        "pausetransfer" => tools::queue(if read(|a| a.paused) { "play" } else { "pause" }),
        "default-key" => {
            let k = read(|a| {
                COMMANDS
                    .iter()
                    .find(|c| c.0 == a.shortcut)
                    .map_or("", |c| c.3)
            });
            input("value").set_value(k);
            focus("value")
        }
        "updates" => {
            show("updates", String::new());
            updates::open();
        }
        "check-update" => updates::check(),
        "download-update" => updates::download(n),
        "cancel-update" => updates::cancel(),
        "show-update" => {
            if let Some(path) = updates::saved_path() {
                close_modal();
                let mut l = Location::new(&parent(&path));
                l.cursor = path.clone();
                l.selected.insert(path);
                load(i, Some(l), false);
            }
        }
        "dismiss" => change(|a| a.message.clear()),
        "cancel" => {
            edit(|a| {
                a.serial += 1;
                a.planning = false
            });
            close_modal()
        }
        "apply" => apply(),
        "help" => show(
            "report",
            read(|a| {
                a.tr("Пошук · усі умови мають виконуватись\n|Search · all filters must match\n")
                    .to_owned()
                    + r#"
content:"двійкового пошуку" ext:docx,pdf
вміст:"договір" modified:>=2026-01-01 size:<=5MB
camera:sony iso:400..1600 f:<=2.8 focal:50mm
taken:2026-08-01..2026-08-31 gps:yes orientation:landscape
pdf за останні 7 днів понад 5 МБ
фото за жовтень 2026
"звіт за курс" ext:docx,pdf -tag:Архів
kind:video size:>500MiB modified:2026-01-01..2026-03-31
скриншоти вчора
name:"звіт 02" in:"D:\Проєкти"
created:2026-01-01..2026-02-28
size:<2,5MB
"#
            }),
        ),
        "window" => fire(Request::Window),
        "bin" => fire(Request::RecycleBin),
        "remember" | "forgetview" => change(|a| {
            let l = a.loc();
            let path = l.path.clone();
            if cmd == "remember" {
                a.folders.insert(path, (l.mode, l.sort, l.rev));
            } else {
                a.folders.remove(&path);
            }
            save("folders", &a.folders)
        }),
        "go" => go(arg),
        "up" if read(|a| a.loc().mode == 2) => columns::up(i),
        "up" => {
            let (path, mode) = read(|a| (a.loc().path.clone(), a.loc().mode));
            let root = parent(&path);
            if path != root {
                let mut l = Location::new(&root);
                l.mode = mode;
                l.cursor = path.clone();
                l.selected.insert(path);
                load(i, Some(l), false)
            }
        }
        "back" => history(true),
        "forward" => history(false),
        "refresh" => {
            refresh_space();
            edit(|a| a.message.clear());
            refresh()
        }
        "activate" => activate(n),
        "tab" | "next" | "newtab" | "reopen" | "close" | "tableft" | "tabright" | "tabpin" => {
            change(|a| {
                let p = &mut a.panes[i];
                let j = p.index;
                match cmd {
                    "tab" => p.index = n,
                    "next" => p.index = (j + 1) % p.tabs.len(),
                    "newtab" => {
                        let mut t = p.tab().clone();
                        t.pinned = false;
                        p.tabs.push(t);
                        p.index = p.tabs.len() - 1
                    }
                    "reopen" => {
                        if let Some(t) = a.closed.pop() {
                            p.tabs.push(t);
                            p.index = p.tabs.len() - 1
                        }
                    }
                    "tabpin" => p.tab_mut().pinned = !p.tab().pinned,
                    "tableft" | "tabright" => {
                        let to = if cmd == "tableft" {
                            j.saturating_sub(1)
                        } else {
                            (j + 1).min(p.tabs.len() - 1)
                        };
                        p.tabs.swap(j, to);
                        p.index = to
                    }
                    _ => {
                        let k = if arg.is_empty() { j } else { n };
                        if !p.tabs[k].pinned {
                            if a.closed.len() >= 20 {
                                a.closed.remove(0);
                            }
                            a.closed.push(p.tabs.remove(k));
                            if p.tabs.is_empty() {
                                p.tabs.push(Tab {
                                    loc: Location::new("@pins"),
                                    ..Default::default()
                                })
                            }
                            p.index = if k < j {
                                j - 1
                            } else {
                                j.min(p.tabs.len() - 1)
                            }
                        }
                    }
                }
            });
            refresh();
            later(|| {
                if let Ok(Some(tab)) = document().query_selector("#tabs .current") {
                    let tabs = el("tabs");
                    let rect = tab.get_bounding_client_rect();
                    let container = tabs.get_bounding_client_rect();
                    let by = (rect.right() - container.right()).max(0.)
                        + (rect.left() - container.left()).min(0.);
                    tabs.set_scroll_left(tabs.scroll_left() + by.round() as i32)
                }
            })
        }
        "side" | "info" | "split" => {
            change(|a| match cmd {
                "side" => a.prefs.side = !a.prefs.side,
                "info" => a.prefs.info = !a.prefs.info,
                _ => a.prefs.split = !a.prefs.split,
            });
            persist();
            if cmd == "split" {
                if read(|a| a.prefs.split) {
                    load(1, None, false)
                } else {
                    activate(0)
                }
            }
            inspect();
            later(|| {
                measure(0);
                measure(1)
            })
        }
        "mode" => {
            change(|a| {
                if a.loc().mode != n as u8 {
                    a.pane_mut().loc_mut().scroll = 0;
                }
                a.pane_mut().loc_mut().mode = n as u8;
                if n != 2 {
                    a.pane_mut().columns.clear();
                }
                a.prefs.mode = n as u8
            });
            persist();
            inspect();
            if n == 2 {
                refresh()
            }
            later(move || {
                measure(i);
                reveal_cursor()
            })
        }
        "scope" | "sortby" => {
            change(|a| {
                let l = a.pane_mut().loc_mut();
                if cmd == "scope" {
                    l.scope = n as u8
                } else {
                    l.rev = l.sort == n as u8 && !l.rev;
                    l.sort = n as u8
                }
                l.scroll = 0
            });
            refresh()
        }
        "chip" | "clear" => {
            let text = if cmd == "chip" {
                read(|a| {
                    a.pane()
                        .filters
                        .iter()
                        .enumerate()
                        .filter(|(j, _)| *j != n)
                        .map(|(_, s)| s.clone())
                        .collect::<Vec<_>>()
                        .join(" ")
                })
            } else {
                edit(|a| a.pane_mut().loc_mut().scope = 0);
                String::new()
            };
            input("search").set_value(&text);
            search_input()
        }
        "search" => {
            focus("search");
            input("search").select()
        }
        "smart" => {
            if let Some(l) = read(|a| a.smart.get(arg).cloned()) {
                load(i, Some(l), false)
            }
        }
        "forget" => change(|a| {
            a.smart.remove(arg);
            save("smart", &a.smart)
        }),
        "pin" => change(|a| {
            let path = a.loc().path.clone();
            if !path.starts_with('@') {
                if a.pins.contains(&path) {
                    a.pins.retain(|p| p != &path)
                } else {
                    a.pins.push(path)
                }
                save("@pins", &a.pins)
            }
        }),
        "select" => change(|a| {
            let p = a.pane_mut();
            p.loc_mut().selected = p.rows.iter().map(|e| e.path.clone()).collect();
            if p.current().is_none() && !p.rows.is_empty() {
                p.cursor_index = Some(0);
                p.loc_mut().cursor = p.rows[0].path.clone();
            }
            p.summarize()
        }),
        "openwith" => {
            if let [item] = chosen().as_slice() {
                show("openwith", item.path.clone());
                if read(|a| a.code_available.is_none()) {
                    run(Request::CodeAvailable, |available: bool| {
                        change(|a| a.code_available = Some(available))
                    })
                }
            }
        }
        "chooseapp" if modal == "openwith" => {
            let path = read(|a| a.form.clone());
            close_modal();
            match arg {
                "code" => fire(Request::Tool(Tool::Code { path })),
                "system" | "browse" => fire(Request::OpenWith {
                    path,
                    browse: arg == "browse",
                }),
                _ => {}
            }
        }
        "open" | "props" | "reveal" => {
            if let Some(e) = current() {
                if modal == "quick" {
                    close_modal()
                }
                match cmd {
                    "props" => fire(Request::Properties(e.path)),
                    "reveal" => {
                        let mut l = Location::new(&parent(&e.path));
                        l.cursor = e.path.clone();
                        l.selected.insert(e.path);
                        load(i, Some(l), false)
                    }
                    _ if e.dir && read(|a| a.loc().mode == 2) => columns::enter(i, &e.path, None),
                    _ if e.dir => go(&e.path),
                    _ => fire(Request::Open(e.path)),
                }
            }
        }
        "quick" => {
            if let Some(e) = current() {
                edit(|a| {
                    a.quick = if a.loc().selected.len() > 1 {
                        Rc::new(a.pane().chosen())
                    } else {
                        Rc::clone(&a.pane().rows)
                    };
                    a.position = a
                        .quick
                        .iter()
                        .position(|x| x.path == e.path)
                        .unwrap_or_default()
                });
                show("quick", String::new());
                inspect()
            }
        }
        "pdfprev" | "pdfnext" => {
            edit(|a| {
                if cmd == "pdfprev" {
                    a.pdf_page = a.pdf_page.saturating_sub(1)
                } else {
                    a.pdf_page += 1
                }
            });
            fetch_preview()
        }
        "gallery-prev" | "gallery-next" => {
            let idx = read(|a| {
                let p = a.pane();
                if p.loc().mode != 3 || p.rows.is_empty() {
                    return None;
                }
                Some(p.current_index().map_or(0, |n| {
                    if cmd == "gallery-prev" {
                        n.saturating_sub(1)
                    } else {
                        (n + 1).min(p.rows.len() - 1)
                    }
                }))
            });
            if let Some(n) = idx {
                select(i, n, false, false);
                reveal_cursor();
            }
        }
        "fit" | "actual" | "less" | "larger" => change(|a| {
            a.scale = match cmd {
                "fit" => 0,
                "actual" => 100,
                "less" => {
                    if a.scale == 0 {
                        75
                    } else {
                        a.scale.saturating_sub(25).max(25)
                    }
                }
                _ => {
                    if a.scale == 0 {
                        125
                    } else {
                        (a.scale + 25).min(400)
                    }
                }
            }
        }),
        "prevfile" | "nextfile" => {
            edit(|a| {
                let len = a.quick.len();
                a.position = (a.position + if cmd == "prevfile" { len - 1 } else { 1 }) % len
            });
            inspect()
        }
        "copyPath" => {
            let s = chosen()
                .iter()
                .map(|x| x.path.as_str())
                .collect::<Vec<_>>()
                .join("\r\n");
            if !s.is_empty() {
                let promise = window().navigator().clipboard().write_text(&s);
                spawn_local(async move {
                    if wasm_bindgen_futures::JsFuture::from(promise).await.is_err() {
                        error(read(|a| {
                            a.tr("Не вдалося скопіювати шлях|Could not copy path")
                                .into()
                        }))
                    }
                });
            }
        }
        "copy" | "cut" => {
            let v = chosen();
            let cut = cmd == "cut";
            if !v.is_empty() {
                run(
                    Request::Clipboard(v.clone(), cut),
                    move |_: serde_json::Value| {
                        change(|a| {
                            a.cut = if cut {
                                v.into_iter().map(|e| e.path).collect()
                            } else {
                                HashSet::new()
                            }
                        })
                    },
                )
            }
        }
        "paste" => run(Request::Paste, |(items, cut): (Vec<Entry>, bool)| {
            prepare(if cut { "move" } else { "copy" }, items, None)
        }),
        "collect" => change(|a| {
            add_to_shelf(&mut a.shelf, a.panes[a.active].chosen());
            smart::save_shelf(a);
        }),
        "remove" => change(|a| {
            a.shelf.remove(n);
            smart::save_shelf(a);
        }),
        "shelfclear" => change(|a| {
            a.shelf.clear();
            smart::save_shelf(a);
        }),
        "shelfcopy" | "shelfmove" => prepare(&cmd[5..], read(|a| a.shelf.clone()), None),
        "duplicate" => prepare("copy", chosen(), None),
        "othercopy" | "othermove" => prepare(
            &cmd[5..],
            chosen(),
            Some(read(|a| a.panes[1 - i].loc().path.clone())),
        ),
        "organize" => prepare(
            "organize",
            chosen()
                .into_iter()
                .filter(|e| !e.dir && !matches!(e.ext.as_str(), "part" | "crdownload"))
                .collect(),
            None,
        ),
        "previous-steps" => change(|a| a.plan_start = a.plan_start.saturating_sub(PLAN_PAGE)),
        "next-steps" => change(|a| a.plan_start += PLAN_PAGE),
        "updateplan" => {
            let (kind, items, dests, serial) = edit(|a| {
                a.serial += 1;
                (
                    a.plan.action.clone(),
                    a.work.clone(),
                    a.plan
                        .steps
                        .iter()
                        .enumerate()
                        .map(|(i, s)| a.draft_paths.get(&i).unwrap_or(&s.dest).clone())
                        .collect(),
                    a.serial,
                )
            });
            request_plan(kind, items, dests, serial)
        }
        "rule" | "method" | "destination" => {
            edit(|a| match cmd {
                "rule" => a.rule = n,
                "method" => {
                    a.action = if a.action == "copy" {
                        "move".into()
                    } else {
                        "copy".into()
                    }
                }
                _ => a.dest = input("destination").value(),
            });
            plan()
        }
        "exclude" => change(|a| {
            if !a.excluded.insert(n) {
                a.excluded.remove(&n);
            }
        }),
        "execute" => {
            if read(|a| a.running || a.planning || a.plan.steps.is_empty()) {
                return;
            }
            if read(|a| {
                matches!(a.plan.action.as_str(), "rename" | "move" | "copy")
                    && !a.draft_paths.is_empty()
            }) {
                action("updateplan");
                return;
            }
            if read(|a| {
                matches!(a.plan.action.as_str(), "move" | "copy")
                    && input("destination").value() != a.dest
            }) {
                action("destination");
                return;
            }
            let (id, skip) = read(|a| (a.plan.id, a.excluded.iter().copied().collect()));
            change(|a| {
                a.running = true;
                a.status = "…".into();
                a.modal.clear()
            });
            spawn_local(async move {
                match call(Request::Run(id, skip)).await {
                    Ok(p) => report(p),
                    Err(e) => {
                        edit(|a| {
                            a.running = false;
                            a.status.clear()
                        });
                        tools::queue_status();
                        error(e);
                        refresh()
                    }
                }
            })
        }
        "undo" if !read(|a| a.running || a.planning) => run(Request::Undo, |p| {
            change(|a| {
                a.plan = p;
                a.plan_start = 0;
                a.draft_paths.clear();
                a.draft_root = None;
                a.modal = "plan".into();
                a.excluded.clear()
            })
        }),
        "journal" => run(Request::Journal, |s: String| {
            let text = read(|a| {
                s.split("\n\n")
                    .map(|entry| {
                        if let Some((header, paths)) = entry.split_once('\n')
                            && let Some((action, status)) = header.split_once(" · ")
                        {
                            return format!("{action} · {}\n{paths}", a.diagnostic(status));
                        }
                        entry.to_owned()
                    })
                    .collect::<Vec<_>>()
                    .join("\n\n")
            });
            show("report", text)
        }),
        "stop" => fire(Request::Stop),
        "duplicates" => run(Request::Duplicates(chosen()), |s| show("report", s)),
        "path" => address::open(),
        "index" => {
            smart::load_index_status();
            edit(|a| a.index_consent = false);
            show(cmd, read(|a| a.loc().path.clone()))
        }
        "compare" => show(cmd, read(|a| a.panes[1 - i].loc().path.clone())),
        "mkdir" | "file" | "save" | "saveworkspace" | "loadworkspace" | "saveprofile"
        | "loadprofile" | "keys" | "palette" | "more" | "shelf" | "sort" => {
            show(cmd, String::new())
        }
        "rename" => {
            if read(|a| a.loc().selected.len()) > 1 {
                el("batch-rename")
                    .unchecked_into::<web_sys::HtmlElement>()
                    .click();
                return;
            }
            if let Some(e) = current() {
                show(cmd, e.name)
            }
        }
        "tags" => show(cmd, current().map(|e| e.tags).unwrap_or_default()),
        "zip" | "shelfzip" => show(cmd, "Archive.zip".into()),
        "extract" => show(cmd, "Archive".into()),
        "settings" => {
            smart::load_index_status();
            smart::load_cache_stats();
            smart::load_integration();
            smart::load_mtp();
            edit(|a| a.previous = a.prefs.clone());
            show(cmd, String::new())
        }
        "settings-back" => show("settings", String::new()),
        "panels" => {
            edit(|a| {
                if a.modal != "settings" {
                    a.previous = a.prefs.clone();
                }
                a.panel_group = 0;
                a.panel_drag = None;
            });
            show(cmd, String::new());
            later(|| focus("panel-tab-0"));
        }
        "panel-tab" | "panel-up" | "panel-down" | "panel-show" | "panel-labels"
        | "panel-search" | "panel-reset" => edit_panel(cmd, n),
        "foldercolor" => {
            if let Some(path) = read(|a| color_target(a).map(str::to_owned)) {
                show(cmd, path)
            } else {
                error(read(|a| {
                    a.tr("Виберіть одну папку.|Select a single folder.")
                        .to_owned()
                }))
            }
        }
        "tint" => tint(n),
        "font-reset" => {
            change(|a| {
                let p = &mut a.prefs;
                p.face = 0;
                p.mono = 0;
                p.weight = 600;
                p.lines = 1;
                p.row = 40;
                p.font = 14;
            });
            persist();
        }
        "icons" => {
            let Some(set) = IconSet::ALL.into_iter().find(|set| set.id() == arg) else {
                return;
            };
            change(|a| a.prefs.icon_set = set);
            persist();
        }
        "opt" | "theme" | "accent" => {
            change(|a| {
                let p = &mut a.prefs;
                match cmd {
                    "theme" => p.theme = n as u8,
                    "accent" => p.accent = n as u8,
                    _ => {
                        let b = match arg {
                            "en" => &mut p.en,
                            "motion" => &mut p.motion,
                            "binary" => &mut p.binary,
                            "hidden" => &mut p.hidden,
                            "system" => &mut p.system,
                            "folders" => &mut p.folders,
                            "session" => &mut p.session,
                            "private" => &mut p.private,
                            _ => &mut p.thumbs,
                        };
                        *b = !*b
                    }
                }
            });
            persist();
            if matches!(arg, "hidden" | "system" | "folders") {
                refresh();
                if read(|a| a.prefs.split) {
                    load(1 - i, None, false)
                }
            }
        }
        "profile" => {
            let mut p = read(|a| a.prefs.clone());
            p.row = [40, 32, 48, 40][n];
            p.info = n != 0;
            p.side = n != 0;
            p.mode = u8::from(n == 2);
            p.zoom = if n == 2 { 144 } else { 88 };
            apply_prefs(p)
        }
        "restore" => apply_prefs(read(|a| a.previous.clone())),
        "reset" => apply_prefs(Prefs::default()),
        "export" => show("export", read(|a| portable(&a.prefs))),
        "import" => {
            edit(|a| a.comparison = None);
            show("import", String::new());
            later(|| focus("profile-file"));
        }
        "review-profile" | "profile-next" | "profile-back" | "profile-all" | "profile-include"
        | "confirmimport" => profile_step(cmd, n),
        "undo-import" if modal == "imported" => {
            let p = read(|a| a.previous.clone());
            close_modal();
            apply_prefs(p)
        }
        "shortcut" => {
            edit(|a| a.shortcut = arg.into());
            show(
                cmd,
                read(|a| key_for(a, COMMANDS.iter().find(|c| c.0 == arg).unwrap()).to_string()),
            )
        }
        "clearhistory" => change(|a| {
            a.recent.clear();
            save("@recent", &a.recent)
        }),
        "clearindex" => run(Request::ClearIndex, |n: usize| {
            smart::load_index_status();
            show("report", format!("− {n}"))
        }),
        _ => (),
    }
}

pub fn resize_move(e: web_sys::MouseEvent) {
    if let Some((left, start, width)) = read(|a| a.resize) {
        if e.buttons() & 1 == 0 {
            finish_resize();
            return;
        }
        let dx = e.client_x() - start;
        change(|a| {
            if left {
                a.prefs.left = (width + dx).clamp(184, 340)
            } else {
                a.prefs.right = (width - dx).clamp(260, 440)
            }
        });
        measure(0);
        measure(1);
    }
}
pub fn finish_resize() {
    if edit(|a| a.resize.take().is_some()) {
        persist();
        later(|| {
            measure(0);
            measure(1)
        })
    }
}
fn add_to_shelf(shelf: &mut Vec<Entry>, mut items: Vec<Entry>) {
    let paths: HashSet<_> = shelf.iter().map(|x| x.path.as_str()).collect();
    items.retain(|item| !paths.contains(item.path.as_str()));
    shelf.extend(items);
}
pub fn start_drag(e: web_sys::MouseEvent) {
    if let Some(h) = target(&e, "[data-resize]") {
        let left = h.get_attribute("data-resize").as_deref() == Some("left");
        edit(|a| {
            a.resize = Some((
                left,
                e.client_x(),
                if left { a.prefs.left } else { a.prefs.right },
            ))
        });
        return;
    }
    if e.button() != 0 {
        return;
    }
    edit(|a| {
        a.dragged = false;
        a.drag = if a.modal.is_empty() && !e.alt_key() && !a.outgoing {
            row(&e).and_then(|(i, n)| (!a.panes[i].busy).then_some((i, n, a.panes[i].id)))
        } else {
            None
        }
    })
}
pub fn end_drag(e: web_sys::MouseEvent) {
    finish_resize();
    let Some((from, idx, revision)) = edit(|a| a.drag.take()) else {
        return;
    };
    if read(|a| a.panes[from].id != revision || a.panes[from].busy) {
        return;
    }
    let Some(source) = read(|a| a.panes[from].rows.get(idx).cloned()) else {
        return;
    };
    if row(&e) == Some((from, idx)) {
        return;
    }
    let items = read(|a| {
        let p = &a.panes[from];
        if p.loc().selected.contains(&source.path) {
            p.chosen()
        } else {
            vec![source.clone()]
        }
    });
    let target_id = target(&e, "[data-act]")
        .and_then(|t| t.get_attribute("data-act"))
        .unwrap_or_default();
    if target_id == "shelf" {
        change(|a| {
            a.dragged = true;
            add_to_shelf(&mut a.shelf, items);
            smart::save_shelf(a);
        });
        return;
    }
    let dest = if let Some((i, n)) = row(&e) {
        if from == i && idx == n {
            return;
        }
        read(|a| {
            a.panes[i].rows.get(n).and_then(|x| {
                if x.dir {
                    Some(x.path.clone())
                } else if from != i {
                    Some(a.panes[i].loc().path.clone())
                } else {
                    None
                }
            })
        })
    } else if let Some(p) = target_id.strip_prefix("go:") {
        Some(p.to_owned())
    } else {
        target(&e, "[data-pane]")
            .and_then(|t| t.get_attribute("data-pane"))
            .and_then(|s| s.parse::<usize>().ok())
            .filter(|i| *i != from)
            .map(|i| read(|a| a.panes[i].loc().path.clone()))
    };
    if let Some(dest) = dest.filter(|p| !p.starts_with('@')) {
        edit(|a| a.dragged = true);
        let same =
            items.iter().all(|x| x.path.get(..2) == dest.get(..2)) && !dest.starts_with(r"\\");
        prepare(
            if e.shift_key() || same && !e.ctrl_key() {
                "move"
            } else {
                "copy"
            },
            items,
            Some(dest),
        )
    }
}
pub fn wheel(e: web_sys::WheelEvent) {
    if !e.ctrl_key()
        && !e.shift_key()
        && e.delta_x() == 0.
        && e.delta_y() != 0.
        && let Some(list) = target(&e, ".mode3 .list")
    {
        let unit = match e.delta_mode() {
            1 => 32.,
            2 => list.client_width() as f64,
            _ => 1.,
        };
        list.set_scroll_left(list.scroll_left() + (e.delta_y() * unit).round() as i32);
        e.prevent_default();
        return;
    }
    if !e.ctrl_key() || read(|a| a.loc().mode != 1) {
        return;
    }
    e.prevent_default();
    change(|a| {
        a.prefs.zoom = (a.prefs.zoom + if e.delta_y() > 0. { -8 } else { 8 }).clamp(40, 160)
    });
    persist();
    later(reveal_cursor)
}
