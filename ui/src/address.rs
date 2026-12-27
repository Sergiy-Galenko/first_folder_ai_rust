use super::*;

#[derive(Default)]
pub struct AddressBar {
    pub editing: bool,
    pub value: String,
    pub dirs: Vec<String>,
    pub selected: Option<usize>,
    pub seq: u32,
}

#[derive(Clone)]
struct Suggestion {
    label: String,
    hint: String,
    value: String,
    is_cmd: bool,
}

const QUICK_COMMANDS: &[(&str, &str)] = &[
    ("cmd", "Командний рядок тут|Command Prompt here"),
    ("powershell", "PowerShell тут|PowerShell here"),
    ("wt", "Windows Terminal тут|Windows Terminal here"),
    ("code", "VS Code тут|VS Code here"),
    ("explorer", "Провідник Windows|File Explorer"),
];

pub fn open() {
    let initial = read(|a| a.loc().path.clone());
    change(|a| {
        a.addr.editing = true;
        a.addr.value = initial.clone();
        a.addr.selected = None;
        a.addr.dirs.clear();
        a.addr.seq = a.addr.seq.wrapping_add(1);
    });
    fetch_dirs(initial);
    later(|| {
        if document().get_element_by_id("address-input").is_some() {
            let field = input("address-input");
            focus("address-input");
            field.select();
        }
    });
}

pub fn close() {
    if read(|a| !a.addr.editing) {
        return;
    }
    change(|a| {
        a.addr.editing = false;
        a.addr.selected = None;
        a.addr.dirs.clear();
        a.addr.seq = a.addr.seq.wrapping_add(1);
    });
    focus(&format!("list{}", read(|a| a.active)));
}

pub fn on_input(value: String) {
    change(|a| {
        a.addr.value = value.clone();
        a.addr.selected = None;
        a.addr.seq = a.addr.seq.wrapping_add(1);
    });
    fetch_dirs(value);
}

fn fetch_dirs(prefix: String) {
    let seq = read(|a| a.addr.seq);
    if !prefix.contains(['\\', '/']) || prefix.starts_with(['@', '>']) {
        edit(|a| a.addr.dirs.clear());
        return;
    }
    spawn_local(async move {
        if let Ok(dirs) = call::<Vec<String>>(Request::SuggestDirs(prefix)).await
            && read(|a| a.addr.editing && a.addr.seq == seq)
        {
            change(|a| a.addr.dirs = dirs);
        }
    });
}

fn build_suggestions(a: &App) -> Vec<Suggestion> {
    let raw = a.addr.value.trim();
    let current = a.loc().path.as_str();
    let untouched = raw.is_empty() || raw.eq_ignore_ascii_case(current);
    let low = raw.to_lowercase();
    let cmd_query = raw.strip_prefix('>').map(|s| s.trim().to_lowercase());
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // Directory autocomplete matches when typing a path
    if cmd_query.is_none() && !untouched {
        for d in &a.addr.dirs {
            if seen.insert(d.to_lowercase()) {
                out.push(Suggestion {
                    label: d.clone(),
                    hint: String::new(),
                    value: d.clone(),
                    is_cmd: false,
                });
            }
        }
    }

    // Recent / favorite / known places
    if cmd_query.is_none() {
        let candidates = a
            .recent
            .iter()
            .chain(a.pins.iter())
            .chain(a.places.iter().map(|(_, p)| p));
        for p in candidates {
            if p.starts_with('@') {
                continue;
            }
            if (!untouched && !p.to_lowercase().contains(&low)) || !seen.insert(p.to_lowercase()) {
                continue;
            }
            out.push(Suggestion {
                label: p.clone(),
                hint: String::new(),
                value: p.clone(),
                is_cmd: false,
            });
            if out.len() >= 10 {
                break;
            }
        }
    }

    // Quick shell commands to run right inside the current folder
    for &(cmd, hint) in QUICK_COMMANDS {
        let matches = match &cmd_query {
            Some(q) => q.is_empty() || cmd.starts_with(q.as_str()),
            None => untouched || cmd.starts_with(low.as_str()),
        };
        if matches {
            out.push(Suggestion {
                label: cmd.to_owned(),
                hint: a.tr(hint).to_owned(),
                value: cmd.to_owned(),
                is_cmd: true,
            });
        }
    }

    // If user typed something custom with `>` or a non-path command, offer direct run row
    if let Some(q) = &cmd_query
        && !q.is_empty()
        && !QUICK_COMMANDS.iter().any(|(c, _)| *c == q.as_str())
    {
        out.insert(
            0,
            Suggestion {
                label: raw.trim_start_matches('>').trim().to_owned(),
                hint: a.tr("Виконати тут|Run here").to_owned(),
                value: raw.to_owned(),
                is_cmd: true,
            },
        );
    }

    out.truncate(14);
    out
}

pub fn pick(idx: usize) {
    let item = read(|a| build_suggestions(a).into_iter().nth(idx));
    let Some(s) = item else { return };
    if s.is_cmd {
        submit_text(format!(">{}", s.value.trim_start_matches('>')));
    } else {
        close();
        go(&s.value);
    }
}

pub fn submit_current() {
    let (sel, item, raw) = read(|a| {
        let list = build_suggestions(a);
        let sel = a.addr.selected.filter(|&i| i < list.len());
        let picked = sel.and_then(|i| list.into_iter().nth(i));
        (sel, picked, a.addr.value.clone())
    });
    if sel.is_some()
        && let Some(s) = item
    {
        if s.is_cmd {
            submit_text(format!(">{}", s.value.trim_start_matches('>')));
        } else {
            close();
            go(&s.value);
        }
        return;
    }
    submit_text(raw);
}

fn submit_text(raw: String) {
    let dir = read(|a| a.loc().path.clone());
    let trimmed = raw.trim().to_owned();
    if trimmed.is_empty() {
        close();
        return;
    }
    spawn_local(async move {
        match call::<AddressAction>(Request::AddressSubmit {
            dir,
            input: trimmed,
        })
        .await
        {
            Ok(AddressAction::Navigate { path }) => {
                close();
                go(&path);
            }
            Ok(AddressAction::Opened { path: _ }) => {
                close();
            }
            Ok(AddressAction::Executed { command, dir }) => {
                close();
                change(|a| {
                    a.status = format!("▶ {command}  ({dir})");
                });
            }
            Err(e) => {
                error(e);
            }
        }
    });
}

pub fn keydown(e: web_sys::KeyboardEvent) {
    let key = e.key();
    match key.as_str() {
        "Escape" => {
            e.prevent_default();
            e.stop_propagation();
            close();
        }
        "Enter" => {
            e.prevent_default();
            e.stop_propagation();
            submit_current();
        }
        "ArrowDown" | "ArrowUp" => {
            e.prevent_default();
            e.stop_propagation();
            change(|a| {
                let len = build_suggestions(a).len();
                if len == 0 {
                    a.addr.selected = None;
                    return;
                }
                a.addr.selected = Some(match (key.as_str(), a.addr.selected) {
                    ("ArrowDown", None) => 0,
                    ("ArrowDown", Some(i)) => (i + 1) % len,
                    ("ArrowUp", None) => len - 1,
                    ("ArrowUp", Some(i)) => (i + len - 1) % len,
                    _ => 0,
                });
            });
        }
        "Tab" => {
            let next = read(|a| {
                let list = build_suggestions(a);
                let idx = a.addr.selected.unwrap_or(0);
                list.get(idx).filter(|s| !s.is_cmd).map(|s| s.value.clone())
            });
            if let Some(val) = next {
                e.prevent_default();
                e.stop_propagation();
                on_input(val.clone());
                if document().get_element_by_id("address-input").is_some() {
                    input("address-input").set_value(&val);
                }
            }
        }
        _ => {}
    }
}

pub fn view_bar(a: &App) -> AnyView {
    if !a.addr.editing {
        let path = &a.loc().path;
        if a.prefs.desktop == desktop::Desktop::MacOS && !path.starts_with('@') {
            let name = a.name(path);
            let hint = format!("{} · Ctrl+L", path);
            return view!{
                <div class="crumbs finder-title">
                    <button title=hint data-act="path"><span>{name}</span>{icon("chevron-down")}</button>
                    <div class="grow drag-space"></div>
                </div>
            }.into_any();
        }
        if path.starts_with('@') {
            return view! {
                <div class="crumbs" on:click=move |e: web_sys::MouseEvent| {
                    if target_btn(&e) { return; }
                    open();
                }>
                    {btn("path", "folder", &a.name(path), true)}
                </div>
            }
            .into_any();
        }
        let mut parts = Vec::new();
        let mut current = String::new();
        for part in path.split('\\') {
            if !part.is_empty() {
                current.push_str(part);
                if current.ends_with(':') {
                    current.push('\\')
                }
                parts.push((part.to_owned(), current.clone()));
            }
            if !current.ends_with('\\') || part.is_empty() {
                current.push('\\')
            }
        }
        return view! {
            <div class="crumbs" title=a.tr("Натисніть, щоб ввести шлях або команду (наприклад, cmd)|Click to enter a path or command (e.g. cmd)").to_owned()
                on:click=move |e: web_sys::MouseEvent| {
                    if target_btn(&e) { return; }
                    open();
                }>
                {btn("path", "folder-open", a.tr("Шлях або команда · Ctrl+L / Alt+D|Path or command · Ctrl+L / Alt+D"), false)}
                {parts.iter().enumerate().map(|(i, (s, p))| view! {
                    {(i > 0).then(|| icon("chevron-right"))}
                    <button title=p.clone() data-act=format!("go:{p}")><span>{s.clone()}</span></button>
                }).collect_view()}
            </div>
        }
        .into_any();
    }

    let suggestions = build_suggestions(a);
    let selected = a.addr.selected;
    let placeholder = a
        .tr("Шлях до папки або команда (cmd, powershell, code…)|Folder path or command (cmd, powershell, code…)")
        .to_owned();
    view! {
        <div class="crumbs editing">
            <input id="address-input" autocomplete="off" spellcheck="false"
                aria-label=placeholder.clone()
                placeholder=placeholder
                value=a.addr.value.clone()
                on:input=move |ev| on_input(event_target_value(&ev))
                on:keydown=keydown
                on:blur=move |_| {
                    Timeout::new(140, || {
                        if document().active_element().is_none_or(|el| el.id() != "address-input") {
                            close();
                        }
                    }).forget();
                }/>
            <button type="button" class="addr-clear" aria-label=a.tr("Закрити|Close").to_owned()
                on:mousedown=move |e: web_sys::MouseEvent| e.prevent_default()
                on:click=move |_| close()>{icon("x")}</button>
            {(!suggestions.is_empty()).then(|| view! {
                <div class="addr-dropdown" role="listbox">
                    {suggestions.into_iter().enumerate().map(|(i, s)| {
                        let active = selected == Some(i);
                        view! {
                            <button type="button" role="option" aria-selected=active.to_string()
                                class="addr-item" class:cmd=s.is_cmd class:on=active
                                on:mousedown=move |e: web_sys::MouseEvent| {
                                    e.prevent_default();
                                    pick(i);
                                }>
                                {icon(if s.is_cmd { "command" } else { "folder" })}
                                <span class="addr-label">{s.label}</span>
                                {(!s.hint.is_empty()).then(|| view!{<small class="addr-hint">{s.hint}</small>})}
                            </button>
                        }
                    }).collect_view()}
                </div>
            })}
        </div>
    }
    .into_any()
}

fn target_btn(e: &web_sys::MouseEvent) -> bool {
    e.target()
        .and_then(|t| t.dyn_into::<web_sys::Element>().ok())
        .and_then(|el| el.closest("button").ok().flatten())
        .is_some()
}
