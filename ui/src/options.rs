use super::*;
#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(default, deny_unknown_fields)]
pub struct Prefs {
    pub en: bool,
    pub theme: u8,
    pub accent: u8,
    pub font: i32,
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
            theme: 0,
            accent: 0,
            font: 14,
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
        let c = if dark {
            ["#bba8ff", "#84c4ff", "#68dfbe", "#ffacba", "#ffcc8d"]
        } else {
            ["#175fcc", "#6a43c8", "#08725e", "#b42355", "#994800"]
        };
        format!(
            "--accent:{};--font:{}px;--row:{}px;--zoom:{}px;--left:{}px;--right:{}px",
            c[self.accent.min(4) as usize],
            self.font,
            self.row,
            self.zoom,
            self.left,
            self.right
        )
    }
    pub fn valid(&self) -> bool {
        self.theme <= 4
            && self.accent <= 4
            && (12..=20).contains(&self.font)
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
    let slider = |k: &'static str, l: &str, v: i32, min: i32, max: i32, step: i32| view! {<label>{a.tr(l).to_owned()}<output>{format!("{v} px")}</output><input type="range" data-option=k min=min max=max step=step value=v/></label>};
    view!{
 <section class="settings">
 <input id="find-setting" type="search" aria-label=a.tr("Знайти параметр|Find setting").to_owned() placeholder=a.tr("Знайти параметр|Find setting").to_owned() on:input=move |_|{
 let s=input("find-setting").value().to_lowercase();
 if let Ok(list)=document().query_selector_all("section.settings button,section.settings label"){for i in 0..list.length(){let node=list.item(i).unwrap().unchecked_into::<web_sys::HtmlElement>();node.set_hidden(!node.text_content().unwrap_or_default().to_lowercase().contains(&s))}}
 }/>
 <div class="group">{["Мінімальний|Minimal","Розробка|Development","Фото|Photo","Документи|Documents"].iter().enumerate().map(|(i,s)|btn(&format!("profile:{i}"),"",a.tr(s),true)).collect_view()}</div>
 <div class="line update-settings"><strong>{format!("Viter Files  {}",a.version)}</strong><div class="grow"></div>{updates::button(a)}</div>
 <details class="auto-tuning">
 <summary>{a.tr("Автоналаштування ПК|Automatic PC tuning").to_owned()}<strong>{mode.to_owned()}</strong></summary>
 <div>{format!("CPU × {}  ·  RAM {}  ·  DPI {}%",hw.threads,ram,hw.scale_percent)}</div>
 <div>{format!("{} {} MiB · {} {}",a.tr("Кеш мініатюр|Thumbnail cache"),hw.cache_mib,a.tr("Декодерів|Decoders"),hw.workers)}</div>
 <div>{a.tr("Режим визначається під час запуску за ресурсами ПК та живленням.|Selected at startup using available resources and power status.").to_owned()}</div>
 </details>
 <h4>{a.tr("Оформлення|Appearance").to_owned()}</h4>
 <div class="group">{["Система|System","День|Day","Ніч|Night","Графіт|Graphite","Папір|Paper"].iter().enumerate().map(|(i,s)|toggle(&format!("theme:{i}"),"",a.tr(s),p.theme==i as u8,true)).collect_view()}</div>
 <div class="group">{["#377bea","#9971ef","#119a80","#e05078","#db8221"].iter().enumerate().map(|(i,c)|view!{<button aria-label=format!("Accent {}",i+1) class="swatch" style:background=*c data-act=format!("accent:{i}")>{if p.accent==i as u8{"✓"}else{""}}</button>}).collect_view()}</div>
 {slider("font","Текст|Font size",p.font,12,20,1)}{slider("row","Висота рядка|Row height",p.row,32,48,8)}
 {slider("left","Навігація|Sidebar",p.left,184,340,4)}{slider("right","Інспектор|Inspector",p.right,260,440,4)}
 {switch("en","English",p.en)}{switch("motion","Анімації|Motion",p.motion)}{switch("thumbs","Мініатюри|Thumbnails",p.thumbs)}
 <h4>{a.tr("Файли|Files").to_owned()}</h4>
 {switch("hidden","Приховані файли|Hidden files",p.hidden)}{switch("system","Системні файли|System files",p.system)}{switch("folders","Папки спочатку|Folders first",p.folders)}{switch("binary","KiB / MiB",p.binary)}
 {switch("session","Відновлювати вкладки й панелі при запуску|Restore tabs and panes on startup",p.session)}
 {switch("private","Не зберігати сесію та недавні папки|Pause session and recent folders",p.private)}
 <div class="group">{commands(a,&["clearhistory","index","clearindex","keys","export","import","saveprofile","loadprofile","restore","reset"])}</div>
 </section>
 }.into_any()
}
