//! Interface styles share one set of commands, tabs and file views.
use super::*;

#[wasm_bindgen(module = "/tools/chrome.js")]
extern "C" {
    pub fn init_chrome();
}

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum Desktop {
    #[default]
    Windows,
    MacOS,
    Linux,
}
const STYLES: [Desktop; 3] = [Desktop::Windows, Desktop::MacOS, Desktop::Linux];

impl Desktop {
    pub fn id(self) -> &'static str {
        match self {
            Self::Windows => "windows",
            Self::MacOS => "macos",
            Self::Linux => "linux",
        }
    }
    pub fn title(self) -> &'static str {
        match self {
            Self::Windows => "Windows",
            Self::MacOS => "macOS",
            Self::Linux => "Linux",
        }
    }
    fn hint(self) -> &'static str {
        match self {
            Self::Windows => "Список і докладні відомості|List and file details",
            Self::MacOS => "Сітка й компактна панель|Grid and compact toolbar",
            Self::Linux => "Великі плитки в стилі GNOME|Large tiles in GNOME style",
        }
    }
    fn grid(self) -> (i32, i32) {
        match self {
            Self::Windows => (88, 1),
            Self::MacOS => (68, 2),
            Self::Linux => (84, 2),
        }
    }
}

// Use the user's own icon set for the miniatures, without reading any files.
fn miniature(a: &App) -> AnyView {
    let set = a.prefs.icon_set;
    view! {
        <span class="mini-window" aria-hidden="true">
            <span class="mini-title"><b></b><b></b><b></b></span>
            <span class="mini-side">{(0..5).map(|_|view!{<b></b>}).collect_view()}</span>
            <span class="mini-body">
                {["folder","file-text","image","file-code","folder","music"].into_iter().map(|kind|view!{
                    <span class="mini-file" data-file=kind>
                        {if kind=="folder" {appearance::default_folder(set)} else {appearance::file_icon(set,"",kind)}}
                    </span>
                }).collect_view()}
            </span>
        </span>
    }.into_any()
}

pub fn chooser(a: &App, welcome: bool) -> AnyView {
    let ask = if welcome {
        a.form == "ask"
    } else {
        a.prefs.ask_desktop == Some(true)
    };
    let heading = a.tr("Стиль інтерфейсу|Interface style").to_owned();
    view! {
        <div class="desktop-picker">
            {(!welcome).then(||view!{<h4>{heading.clone()}</h4>})}
            <div class="desktop-choices" role="group" aria-label=heading.clone()>
                {STYLES.into_iter().map(|style|{
                    let active = a.prefs.desktop==style && (!welcome || a.prefs.ask_desktop.is_some());
                    let hint = a.tr(style.hint()).to_owned();
                    let title = style.title();
                    view! {
                        <button id=format!("desktop-{}",style.id()) data-act=format!("desktop:{}",style.id())
                            data-style=style.id() data-keywords="стиль інтерфейсу вигляд система interface style layout design gnome"
                            class:on=active aria-pressed=active.to_string() title=hint.clone()>
                            {miniature(a)}
                            <span class="style-name">{title}{active.then(||icon("check"))}</span>
                            {welcome.then(||view!{<small>{hint.clone()}</small>})}
                        </button>
                    }
                }).collect_view()}
            </div>
            <button class="option" role="switch" id="desktop-ask" data-act="desktop-ask"
                aria-checked=ask.to_string() data-keywords="стиль інтерфейсу interface style">
                {a.tr("Вибирати стиль під час кожного запуску|Choose a style on every launch").to_owned()}
                <span class:on=ask></span>
            </button>
        </div>
    }.into_any()
}

pub fn welcome(a: &App) -> AnyView {
    view! {
        <div class="modal welcome" id="welcome-scroll">
            <div class="welcome-brand"><b class="brand" aria-hidden="true"></b>"Viter Files"</div>
            <h2>{a.tr("Оберіть вигляд вікна|Choose your layout").to_owned()}</h2>
            <p>{a.tr("Стиль можна змінити в налаштуваннях.|You can change the style in Settings.").to_owned()}</p>
            {chooser(a,true)}
        </div>
    }.into_any()
}

pub fn traffic(a: &App) -> AnyView {
    view! {
        <div class="traffic">
            {[("close","Закрити вікно|Close window"),("minimize","Згорнути|Minimize"),("maximize","Розгорнути або відновити|Maximize or restore")].into_iter().map(|(cmd,label)|{
                let title=a.tr(label).to_owned();
                view!{<button data-window=cmd aria-label=title.clone() title=title></button>}
            }).collect_view()}
        </div>
    }.into_any()
}

pub fn handle(cmd: &str, arg: &str) -> bool {
    if !matches!(cmd, "desktop" | "desktop-ask") {
        return false;
    }
    let welcome = read(|a| a.modal == "welcome");
    if cmd == "desktop-ask" {
        if welcome {
            change(|a| {
                a.form = if a.form == "ask" {
                    String::new()
                } else {
                    "ask".into()
                }
            });
        } else {
            change(|a| a.prefs.ask_desktop = Some(a.prefs.ask_desktop != Some(true)));
            persist();
        }
        return true;
    }
    let Some(style) = STYLES.into_iter().find(|s| s.id() == arg) else {
        return true;
    };
    let changed = edit(|a| {
        if welcome {
            a.prefs.ask_desktop = Some(a.form == "ask");
        } else if a.prefs.ask_desktop.is_none() {
            a.prefs.ask_desktop = Some(false);
        }
        let old = a.prefs.desktop;
        if style == old {
            return false;
        }
        a.prefs.desktop = style;
        // Only replace style defaults; preserve manually adjusted density.
        if a.prefs.zoom == old.grid().0 {
            a.prefs.zoom = style.grid().0;
        }
        if a.prefs.lines == old.grid().1 {
            a.prefs.lines = style.grid().1;
        }
        if welcome && style != Desktop::Windows {
            a.prefs.info = false;
        }
        let mode = u8::from(style != Desktop::Windows);
        a.prefs.mode = mode;
        let pane = a.pane_mut();
        if pane.loc().mode != mode {
            pane.loc_mut().mode = mode;
            pane.loc_mut().scroll = 0;
            pane.columns.clear();
        }
        true
    });
    persist();
    if welcome {
        close_modal();
    } else {
        draw();
    }
    if changed {
        later(|| {
            measure(0);
            measure(1);
            reveal_cursor();
        });
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn old_settings_get_one_prompt_and_styles_have_stable_ids() {
        let old: Prefs = serde_json::from_str(r#"{"theme":2}"#).unwrap();
        assert_eq!(old.ask_desktop, None);
        for desktop in STYLES {
            let p = Prefs {
                desktop,
                ask_desktop: Some(false),
                ..old.clone()
            };
            let json = serde_json::to_value(&p).unwrap();
            assert_eq!(json["desktop"], desktop.id());
            let restored: Prefs = serde_json::from_value(json).unwrap();
            assert_eq!(restored.desktop, desktop);
            assert_eq!(restored.ask_desktop, Some(false));
            assert_eq!(restored.theme, 2);
            assert!(restored.valid());
        }
    }
}
