use super::*;
mod customize;
mod transfer;
pub use customize::*;
pub use transfer::*;

const FONTS: &[&str] = &[
    "Segoe UI Variable",
    "Segoe UI",
    "Arial",
    "Calibri",
    "Verdana",
    "Tahoma",
    "Trebuchet MS",
    "Georgia",
    "Times New Roman",
];
const MONO: &[&str] = &[
    "Consolas",
    "Cascadia Mono",
    "Cascadia Code",
    "Courier New",
    "Lucida Console",
];
const THEMES: &[&str] = &[
    "Система|System",
    "День|Day",
    "Ніч|Night",
    "Графіт|Graphite",
    "Папір|Paper",
];
const ACCENTS: &[&str] = &[
    "Основний|Primary",
    "Додатковий|Secondary",
    "М'ятний|Mint",
    "Рожевий|Rose",
    "Помаранчевий|Orange",
];

#[derive(Clone, Copy, Debug, Default, Deserialize, Serialize, PartialEq, Eq)]
#[serde(rename_all = "lowercase")]
pub enum IconSet {
    Standard,
    #[default]
    Custom,
    Glass,
    Graphite,
    Spectrum,
}
impl IconSet {
    pub const ALL: [Self; 5] = [
        Self::Standard,
        Self::Custom,
        Self::Glass,
        Self::Graphite,
        Self::Spectrum,
    ];
    pub fn id(self) -> &'static str {
        match self {
            Self::Standard => "standard",
            Self::Custom => "custom",
            Self::Glass => "glass",
            Self::Graphite => "graphite",
            Self::Spectrum => "spectrum",
        }
    }
    fn title(self) -> &'static str {
        match self {
            Self::Standard => "Стандартні|Standard",
            Self::Custom => "Кастомні|Custom",
            Self::Glass => "Скло|Glass",
            Self::Graphite => "Графіт|Graphite",
            Self::Spectrum => "Спектр|Spectrum",
        }
    }
    fn description(self) -> &'static str {
        match self {
            Self::Standard => "Контурні іконки Lucide|Lucide outline icons",
            Self::Custom => "Оригінальні іконки Viter|Original Viter icons",
            Self::Glass => "Напівпрозорі скляні іконки|Translucent glass icons",
            Self::Graphite => "Чорні матові іконки|Matte black icons",
            Self::Spectrum => "Кольорові іконки у стилі оригамі|Colorful origami icons",
        }
    }
}

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Prefs {
    pub en: bool,
    pub desktop: desktop::Desktop,
    // None until the first choice. The startup prompt stays local to this PC.
    pub ask_desktop: Option<bool>,
    pub theme: u8,
    pub accent: u8,
    pub icon_set: IconSet,
    pub file_icons: FileIcons,
    pub font: i32,
    pub face: usize,
    pub mono: usize,
    pub weight: i32,
    pub lines: i32,
    pub panels: PanelLayout,
    pub row: i32,
    pub zoom: i32,
    pub mode: u8,
    pub side: bool,
    pub info: bool,
    pub hidden: bool,
    pub system: bool,
    pub folders: bool,
    pub binary: bool,
    pub split: bool,
    pub private: bool,
    pub session: bool,
    pub left: i32,
    pub right: i32,
    pub motion: bool,
    pub thumbs: bool,
    pub keys: BTreeMap<String, String>,
    pub profile: String,
}
impl Default for Prefs {
    fn default() -> Self {
        Self {
            en: false,
            desktop: desktop::Desktop::default(),
            ask_desktop: None,
            theme: 0,
            accent: 0,
            icon_set: IconSet::default(),
            file_icons: FileIcons::default(),
            font: 14,
            face: 0,
            mono: 0,
            weight: 600,
            lines: 1,
            panels: PanelLayout::default(),
            row: 40,
            zoom: 88,
            mode: 0,
            side: true,
            info: true,
            hidden: false,
            system: false,
            folders: true,
            binary: false,
            split: false,
            private: false,
            session: true,
            left: 228,
            right: 308,
            motion: true,
            thumbs: true,
            keys: Default::default(),
            profile: String::new(),
        }
    }
}
impl Prefs {
    pub fn keys_valid(&self) -> bool {
        let mut seen = HashSet::new();
        if self.keys.keys().any(|k| !COMMANDS.iter().any(|c| c.0 == k)) {
            return false;
        }
        for (id, _, _, default) in COMMANDS {
            let k = self.keys.get(*id).map(String::as_str).unwrap_or(default);
            if k.is_empty() {
                continue;
            }
            let key = k.strip_prefix("Ctrl+").unwrap_or(k);
            let key = key.strip_prefix("Alt+").unwrap_or(key);
            let key = key.strip_prefix("Shift+").unwrap_or(key);
            if !(matches!(
                key,
                "Delete"
                    | "Enter"
                    | "Space"
                    | "Tab"
                    | "ArrowUp"
                    | "ArrowDown"
                    | "ArrowLeft"
                    | "ArrowRight"
                    | ","
            ) || (key.len() == 1
                && key.as_bytes()[0].is_ascii_alphanumeric()
                && key.to_uppercase() == key)
                || key
                    .strip_prefix('F')
                    .and_then(|v| v.parse::<u8>().ok())
                    .is_some_and(|n| (1..=12).contains(&n)))
            {
                return false;
            }
            if !seen.insert(k.to_lowercase())
                || matches!(k, "Alt+F4" | "Alt+Space" | "Ctrl+Alt+Delete")
            {
                return false;
            }
        }
        true
    }
    pub fn css(&self) -> String {
        let dark = matches!(self.theme, 2 | 3)
            || (self.theme == 0
                && window()
                    .match_media("(prefers-color-scheme:dark)")
                    .ok()
                    .flatten()
                    .is_some_and(|m| m.matches()));
        let mut c = if dark {
            ["#bba8ff", "#84c4ff", "#68dfbe", "#ffacba", "#ffcc8d"]
        } else {
            ["#175fcc", "#6a43c8", "#08725e", "#b42355", "#994800"]
        };
        c[0] = match self.desktop {
            desktop::Desktop::MacOS => {
                if dark {
                    "#70b6ff"
                } else {
                    "#086bd6"
                }
            }
            desktop::Desktop::Linux => {
                if dark {
                    "#8ebafb"
                } else {
                    "#215eb2"
                }
            }
            desktop::Desktop::Windows => c[0],
        };
        format!(
            "--accent:{};--font:{}px;--row:{}px;--zoom:{}px;--left:{}px;--right:{}px;--face:'{}';--mono:'{}';--weight:{};--lines:{}",
            c[self.accent.min(4) as usize],
            self.font,
            self.row,
            self.zoom,
            self.left,
            self.right,
            FONTS[self.face],
            MONO[self.mono],
            self.weight,
            self.lines
        )
    }
    pub fn valid(&self) -> bool {
        self.theme <= 4
            && self.accent <= 4
            && (12..=20).contains(&self.font)
            && self.face < FONTS.len()
            && self.mono < MONO.len()
            && matches!(self.weight, 500 | 600 | 700 | 800)
            && (1..=3).contains(&self.lines)
            && self.panels.valid()
            && matches!(self.row, 32 | 40 | 48)
            && (40..=160).contains(&self.zoom)
            && self.mode < 4
            && (184..=340).contains(&self.left)
            && (260..=440).contains(&self.right)
            && self.profile.is_empty()
            && self.keys_valid()
    }
}
pub fn persist() {
    read(|a| save("settings", &a.prefs));
    session::save_now()
}
fn filter_settings() {
    let s = input("find-setting").value().to_lowercase();
    if let Ok(list) =
        document().query_selector_all("section.settings button,section.settings label")
    {
        for i in 0..list.length() {
            let node = list
                .item(i)
                .unwrap()
                .unchecked_into::<web_sys::HtmlElement>();
            let text = format!(
                "{} {} {}",
                node.text_content().unwrap_or_default(),
                node.get_attribute("aria-label").unwrap_or_default(),
                node.get_attribute("data-keywords").unwrap_or_default()
            );
            node.set_hidden(!text.to_lowercase().contains(&s));
        }
    }
}

// Re-rendering the settings dialog replaces its controls. Keep search, scroll
// and keyboard focus stable while changing a slider or reordering items.
pub fn remember_control() {
    let Some(id) = read(|a| match a.modal.as_str() {
        "welcome" => Some("welcome-scroll"),
        "panels" => Some("panel-scroll"),
        "settings" => Some("settings-scroll"),
        "import" => Some("profile-scroll"),
        _ => None,
    }) else {
        return;
    };
    let Some(page) = document().get_element_by_id(id) else {
        return;
    };
    let y = page.scroll_top();
    let query = document()
        .get_element_by_id("find-setting")
        .map(|e| e.unchecked_into::<web_sys::HtmlInputElement>().value());
    let active = document().active_element();
    later(move || {
        if page.is_connected() {
            return;
        }
        if let Some(new) = document().get_element_by_id(id) {
            if let Some(value) = query {
                input("find-setting").set_value(&value);
                filter_settings();
            }
            new.set_scroll_top(y);
            if let Some(prior) = active {
                if !prior.id().is_empty() {
                    focus(&prior.id());
                } else if let Some(cmd) = prior.get_attribute("data-act")
                    && cmd
                        .chars()
                        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | ':'))
                    && let Ok(Some(target)) = new.query_selector(&format!("[data-act='{cmd}']"))
                {
                    let _ = target.unchecked_into::<web_sys::HtmlElement>().focus();
                }
            }
        }
    });
}
pub fn select_face(key: &str, index: i32) {
    let Ok(i) = usize::try_from(index) else {
        return;
    };
    remember_control();
    change(|a| match key {
        "face" if i < FONTS.len() => a.prefs.face = i,
        "mono" if i < MONO.len() => a.prefs.mono = i,
        _ => (),
    });
    persist();
}
fn range(
    a: &App,
    key: &'static str,
    label: &str,
    value: i32,
    min: i32,
    max: i32,
    step: i32,
) -> AnyView {
    let units = if matches!(key, "lines" | "weight") {
        ""
    } else {
        " px"
    };
    view!{<label>{a.tr(label).to_owned()}<output>{format!("{value}{units}")}</output>
       <input type="range" id=format!("pref-{key}") data-option=key min=min max=max step=step value=value/>
    </label>}.into_any()
}
fn typeface(a: &App, key: &'static str, label: &str, fonts: &[&str], current: usize) -> AnyView {
    view! {<label>{a.tr(label).to_owned()}
      <select id=format!("pref-{key}") data-face=key>
        {fonts.iter().enumerate().map(|(i,name)|view!{
           <option selected=i==current value=i>{name.to_string()}</option>
        }).collect_view()}
      </select>
    </label>}
    .into_any()
}
fn icon_sets(a: &App) -> AnyView {
    view! {
        <div class="icon-sets" role="group" aria-labelledby="icon-sets-title">
            <h4 id="icon-sets-title">{a.tr("Набір іконок|Icon set").to_owned()}</h4>
            <div class="icon-choices">
            {IconSet::ALL.into_iter().map(|set| {
                let active = a.prefs.icon_set == set;
                let title = a.tr(set.title()).to_owned();
                let label = format!("{} · {}",title,a.tr(set.description()));
                view! {
                    <button id=format!("icons-{}",set.id()) data-act=format!("icons:{}",set.id())
                        class:on=active aria-pressed=active.to_string()
                        data-keywords="Набір іконок значки icon set"
                        aria-label=label.clone() title=label>
                        <span class="icon-samples" aria-hidden="true">
                            {appearance::default_folder(set)}
                            <span class="glyph file-text">{appearance::file_icon(set,"txt","file-text")}</span>
                            <span class="glyph image">{appearance::file_icon(set,"png","image")}</span>
                        </span>
                        <span class="icon-name">{title}{active.then(||icon("check"))}</span>
                    </button>
                }
            }).collect_view()}
            </div>
        </div>
    }.into_any()
}

pub fn settings(a: &App) -> AnyView {
    let p = &a.prefs;
    let hw = a.tuning;
    let mode = a.tr(match hw.mode {
        PowerMode::Economy => "Економний|Economy",
        PowerMode::Balanced => "Збалансований|Balanced",
        PowerMode::Fast => "Продуктивний|Performance",
    });
    let ram = hw
        .memory_mib
        .map(|n| format!("{:.1} GiB", n as f64 / 1024.))
        .unwrap_or_else(|| "—".into());
    let switch = |key: &str, label: &str, on: bool| view! {<button class="option" role="switch" aria-checked=on.to_string() data-act=format!("opt:{key}")>{a.tr(label).to_string()}<span class:on=on></span></button>};
    view!{
 <section class="settings" id="settings-scroll">
 <input id="find-setting" type="search" aria-label=a.tr("Знайти параметр|Find setting").to_owned() placeholder=a.tr("Знайти параметр|Find setting").to_owned() on:input=move |_|filter_settings()/>
 <div class="group settings-links">
 {btn("background","image",a.tr("Фон і прозорість|Background and transparency"),true)}
    {btn("panels","panel-left",a.tr("Редактор панелей|Panel editor"),true)}
    {btn("import","download",a.tr("Імпорт JSON|Import JSON"),true)}
    {btn("export","save",a.tr("Експорт JSON|Export JSON"),true)}
 </div>
 {desktop::chooser(a,false)}
 {icon_sets(a)}
 <label class="file-icon-option">{a.tr("Іконки файлів|File icons").to_owned()}
    <select id="file-icon-mode" on:change=move |e| {
        let index=event_target::<web_sys::HtmlSelectElement>(&e).selected_index();
        if let Some(&mode)=FileIcons::ALL.get(index as usize) {
            remember_control();
            change(|a| a.prefs.file_icons=mode);
            persist();
        }
    }>
        {FileIcons::ALL.into_iter().map(|mode|view!{
            <option selected=mode==p.file_icons>{a.tr(mode.title()).to_owned()}</option>
        }).collect_view()}
    </select>
 </label>
 <div class="group">{["Мінімальний|Minimal","Розробка|Development","Фото|Photo","Документи|Documents"].iter().enumerate().map(|(i,s)|btn(&format!("profile:{i}"),"",a.tr(s),true)).collect_view()}</div>
 <div class="line update-settings"><strong>{format!("Viter Files  {}",a.version)}</strong><div class="grow"></div>{updates::button(a)}</div>
 <details class="auto-tuning">
 <summary>{a.tr("Автоналаштування ПК|Automatic PC tuning").to_owned()}<strong>{mode.to_owned()}</strong></summary>
 <div>{format!("CPU × {}  ·  RAM {}  ·  DPI {}%",hw.threads,ram,hw.scale_percent)}</div>
 <div>{format!("{} {} MiB · {} {}",a.tr("Кеш мініатюр|Thumbnail cache"),hw.cache_mib,a.tr("Декодерів|Decoders"),hw.workers)}</div>
 <div>{a.tr("Режим визначається під час запуску за ресурсами ПК та живленням.|Selected at startup using available resources and power status.").to_owned()}</div>
 </details>
 <h4>{a.tr("Оформлення|Appearance").to_owned()}</h4>
 <div class="group">{THEMES.iter().enumerate().map(|(i,s)|toggle(&format!("theme:{i}"),"",a.tr(s),p.theme==i as u8,true)).collect_view()}</div>
 <div class="group">{["#377bea","#9971ef","#119a80","#e05078","#db8221"].iter().enumerate().map(|(i,c)|view!{<button aria-label=a.tr(ACCENTS[i]).to_owned() aria-pressed=(p.accent==i as u8).to_string() class="swatch" style:background=*c data-act=format!("accent:{i}")>{if p.accent==i as u8{"✓"}else{""}}</button>}).collect_view()}</div>
 <h4>{a.tr("Шрифти та щільність|Fonts and density").to_owned()}</h4>
 <div class="type-preview"><strong>{a.tr("Мої документи|My documents").to_owned()}</strong><span>{a.tr("Звіт за рік.pdf|Annual report.pdf").to_owned()}</span><code>"Aa Її Єє Ґґ 0123456789"</code></div>
 {typeface(a,"face","Шрифт інтерфейсу|Interface font",FONTS,p.face)}
 {typeface(a,"mono","Моноширинний шрифт|Monospace font",MONO,p.mono)}
 {range(a,"font","Текст|Font size",p.font,12,20,1)}{range(a,"row","Висота рядка|Row height",p.row,32,48,8)}
 {range(a,"weight","Вага заголовків|Heading weight",p.weight,500,800,100)}
 {range(a,"lines","Рядків назви в сітці|Name lines in grid",p.lines,1,3,1)}
 {btn("font-reset","refresh-cw",a.tr("Скинути шрифти й щільність|Reset fonts and density"),true)}
 <h4>{a.tr("Інтерфейс|Interface").to_owned()}</h4>
 {switch("en","English",p.en)}{switch("motion","Анімації|Motion",p.motion)}{switch("thumbs","Мініатюри|Thumbnails",p.thumbs)}
 <h4>{a.tr("Файли|Files").to_owned()}</h4>
 {switch("hidden","Приховані файли|Hidden files",p.hidden)}{switch("system","Системні файли|System files",p.system)}{switch("folders","Папки спочатку|Folders first",p.folders)}{switch("binary","KiB / MiB",p.binary)}
 {switch("session","Відновлювати вкладки й панелі при запуску|Restore tabs and panes on startup",p.session)}
 {switch("private","Не зберігати сесію та недавні папки|Pause session and recent folders",p.private)}
 {smart::settings_section(a)}
 <div class="group">{commands(a,&["privatewindow","tagmanager","clearhistory","index","clearindex","keys","saveprofile","loadprofile","restore","reset"])}</div>
 </section>
 }.into_any()
}
