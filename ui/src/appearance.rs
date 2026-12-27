//! Machine-local visuals are deliberately excluded from portable JSON profiles.
use super::*;

#[wasm_bindgen(module = "/tools/portraits.js")]
extern "C" {
    #[wasm_bindgen(catch)]
    async fn artwork(file: web_sys::File, icon: bool) -> Result<JsValue, JsValue>;
}

const PRESETS: [&str; 9] = [
    "Вітер|Viter",
    "Розробка|Code",
    "Фотографії|Photos",
    "Вибране|Star",
    "Серце|Heart",
    "Місяць|Moon",
    "Листок|Leaf",
    "Музика|Music",
    "Замок|Lock",
];
const FIT: [&str; 3] = ["Заповнити|Fill", "Вписати|Fit", "Мозаїка|Tile"];

#[derive(Serialize, Deserialize, Clone, PartialEq, Debug)]
struct Background {
    image: String,
    opacity: u8,
    fit: usize,
}
impl Default for Background {
    fn default() -> Self {
        Self {
            image: String::new(),
            opacity: 80,
            fit: 0,
        }
    }
}
fn raster(data: &str, max: usize) -> bool {
    data.len() <= max
        && data
            .strip_prefix("data:image/webp;base64,UklGR")
            .is_some_and(|s| {
                s.len() > 12
                    && s.bytes()
                        .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'+' | b'/' | b'='))
            })
}
impl Background {
    fn valid(&self) -> bool {
        self.fit < FIT.len()
            && self.opacity <= 100
            && (self.image.is_empty() || raster(&self.image, 3_600_000))
    }
    fn paint(&self) {
        if let Some(node) = document().get_element_by_id("wallpaper") {
            let _ = node.set_attribute("data-fit", &self.fit.to_string());
            let _ = node.set_attribute(
                "style",
                &format!(
                    "--surface:{}%;{}",
                    self.opacity,
                    if self.image.is_empty() {
                        String::new()
                    } else {
                        format!("background-image:url('{}')", self.image)
                    }
                ),
            );
        }
    }
}
#[derive(Default)]
pub struct Art {
    wallpaper: Background,
    draft: Option<Background>,
    icons: BTreeMap<String, String>,
    temporary: BTreeMap<String, String>,
    serial: u32,
    busy: bool,
    warning: String,
}
impl Art {
    pub fn restore(saved: &BTreeMap<String, String>) -> Self {
        let wallpaper = saved
            .get("wallpaper")
            .and_then(|s| serde_json::from_str::<Background>(s).ok())
            .filter(Background::valid)
            .unwrap_or_default();
        let mut icons = saved
            .get("folder-icons")
            .and_then(|s| serde_json::from_str::<BTreeMap<String, String>>(s).ok())
            .unwrap_or_default();
        icons.retain(|_, v| valid_icon(v));
        Self {
            wallpaper,
            icons,
            ..Default::default()
        }
    }
    pub fn paint(&self) {
        self.draft.as_ref().unwrap_or(&self.wallpaper).paint();
    }
}
fn valid_icon(s: &str) -> bool {
    s.parse::<usize>().is_ok_and(|i| i < PRESETS.len()) || raster(s, 160_000)
}
fn private(a: &App) -> bool {
    a.private_session || a.prefs.private
}
fn current<'a>(a: &'a App, path: &str) -> Option<&'a str> {
    private(a)
        .then(|| a.art.temporary.get(path))
        .flatten()
        .or_else(|| a.art.icons.get(path))
        .map(String::as_str)
        .filter(|s| !s.is_empty())
}
pub fn has_icon(a: &App, path: &str) -> bool {
    current(a, path).is_some()
}

pub fn preset(n: usize) -> AnyView {
    view! {<span aria-hidden="true" class=format!("viter-sprite directory-icon tile-{n}")></span>}
        .into_any()
}
pub fn default_folder(set: IconSet) -> AnyView {
    match set {
        IconSet::Standard => view! {<span class="folder" aria-hidden="true"></span>}.into_any(),
        IconSet::Custom => preset(0),
        _ => pack_icon(set, "folder"),
    }
}

fn pack_icon(set: IconSet, glyph: &str) -> AnyView {
    view! {
        <span aria-hidden="true" class=format!("viter-sprite pack-{} glyph-{glyph}", set.id())></span>
    }.into_any()
}

fn pack_file(ext: &str, kind: &str) -> &'static str {
    match (ext, kind) {
        ("pdf", _) => "pdf",
        ("xlsx" | "xls" | "csv" | "ods" | "tsv", _) => "sheet",
        ("pptx" | "ppt" | "odp" | "key", _) => "slides",
        ("exe" | "msi" | "msix" | "appx" | "app", _) => "application",
        (_, "file-text") => "text",
        (_, "image") => "photo",
        (_, "music") => "audio",
        (_, "video") => "video",
        (_, "file-code") => "code",
        (_, "archive") => "archive",
        _ => "generic",
    }
}

pub fn file_icon(set: IconSet, ext: &str, kind: &str) -> AnyView {
    if set == IconSet::Standard {
        return view! {<i aria-hidden="true" style=format!("mask-image:url('icons/standard/{kind}.svg')")></i>}.into_any();
    }
    if set != IconSet::Custom {
        return pack_icon(set, pack_file(ext, kind));
    }
    let n = match (ext, kind) {
        ("pdf", _) => 1,
        ("xlsx" | "xls" | "csv" | "ods" | "tsv", _) => 2,
        (_, "file-text") => 0,
        (_, "image") => 3,
        (_, "music") => 4,
        (_, "video") => 5,
        (_, "file-code") => 6,
        (_, "archive") => 7,
        _ => 8,
    };
    view! {<span aria-hidden="true" class=format!("viter-sprite document-icon tile-{n}")></span>}
        .into_any()
}
pub fn personal_icon(a: &App, path: &str) -> Option<AnyView> {
    current(a,path).map(|v| match v.parse::<usize>(){
        Ok(n)=>preset(n),
        Err(_)=>view!{<span class="personal-icon" aria-hidden="true" style:background-image=format!("url('{v}')")></span>}.into_any()
    })
}
fn set_icon(value: &str) -> bool {
    edit(|a| {
        if a.modal != "foldercolor"
            || color_target(a) != Some(a.form.as_str())
            || (!value.is_empty() && !valid_icon(value))
        {
            return false;
        }
        if private(a) {
            a.art.temporary.insert(a.form.clone(), value.to_owned());
        } else {
            if value.is_empty() && !a.art.icons.contains_key(&a.form) {
                return true;
            }
            let old = a.art.icons.remove(&a.form);
            if !value.is_empty() {
                a.art.icons.insert(a.form.clone(), value.to_owned());
            }
            let json = serde_json::to_string(&a.art.icons).unwrap();
            if json.len() >= 4_000_000 {
                a.art.icons.remove(&a.form);
                if let Some(v) = old {
                    a.art.icons.insert(a.form.clone(), v);
                }
                a.art.warning="Бракує місця для значків. Скиньте кілька власних зображень.|Icon storage full. Reset some custom images.".into();
                return false;
            }
            fire(Request::Save("folder-icons".into(), json));
        }
        true
    })
}
pub fn clear_icon() -> bool {
    set_icon("")
}

pub fn cancel() {
    edit(|a| {
        a.art.serial = a.art.serial.wrapping_add(1);
        a.art.busy = false;
        a.art.warning.clear();
        if a.art.draft.take().is_some() {
            a.art.paint();
        }
    });
}
fn upload(icon: bool) {
    let Some(file) = input("art-file").files().and_then(|files| files.get(0)) else {
        return;
    };
    let serial = edit(|a| {
        a.art.warning.clear();
        a.art.busy = true;
        a.art.serial = a.art.serial.wrapping_add(1);
        a.art.serial
    });
    draw();
    spawn_local(async move {
        let data = artwork(file, icon).await;
        if read(|a| {
            a.art.serial != serial || a.modal != if icon { "foldercolor" } else { "background" }
        }) {
            return;
        }
        edit(|a| a.art.busy = false);
        let accepted = data
            .as_ref()
            .ok()
            .and_then(JsValue::as_string)
            .filter(|s| raster(s, if icon { 160_000 } else { 3_600_000 }));
        match accepted {
            Some(v) if icon => {
                if set_icon(&v) {
                    close_modal();
                } else {
                    draw();
                }
            }
            Some(v) => change(|a| {
                if let Some(b) = &mut a.art.draft {
                    b.image = v;
                    if b.opacity > 85 {
                        b.opacity = 72;
                    }
                    b.paint();
                }
            }),
            None => change(|a| {
                a.art.warning=if data.err().and_then(|e|e.as_string()).as_deref()==Some("size"){
                    "Завелике зображення. Виберіть файл до 20 МіБ і 48 Мп.|Image too large. Choose a file up to 20 MiB and 48 MP."
                }else{
                    "Не вдалося прочитати зображення. Виберіть PNG, JPEG, WebP, GIF або ICO.|Cannot read image. Choose PNG, JPEG, WebP, GIF or ICO."
                }.into()
            }),
        }
    })
}
fn picker(a: &App, icon: bool) -> AnyView {
    let label = a
        .tr(if icon {
            "Власний значок…|Custom icon…"
        } else {
            "Вибрати зображення…|Choose image…"
        })
        .to_owned();
    view!{
        <input id="art-file" type="file" accept=".jpg,.jpeg,.png,.webp,.gif,.ico" hidden on:change=move |_|upload(icon)/>
        <button class="pick-art" data-act="pick-art" disabled=a.art.busy>{super::icon("image")}{label}</button>
        {a.art.busy.then(||view!{<span role="status">{a.tr("Обробка…|Processing…").to_owned()}</span>})}
        {(!a.art.warning.is_empty()).then(||view!{<p class="art-warning" role="alert">{a.tr(&a.art.warning).to_owned()}</p>})}
    }.into_any()
}
pub fn icon_choices(a: &App) -> AnyView {
    let selected = current(a, &a.form).and_then(|v| v.parse::<usize>().ok());
    view!{
        <div class="art-order">
            {folder_icon(a,&a.form)}
            {picker(a,true)}
            {has_icon(a,&a.form).then(||btn("art-reset","refresh-cw",a.tr("Скинути значок|Reset icon"),true))}
        </div>
        <div class="art-choices" role="group" aria-label=a.tr("Значки папки|Folder icons").to_owned()>
        {PRESETS.iter().enumerate().map(|(i,s)|view!{
            <button data-act=format!("art-icon:{i}") title=a.tr(s).to_owned() aria-label=a.tr(s).to_owned()
                aria-pressed=(selected==Some(i)).to_string() class:on=selected==Some(i)>{preset(i)}</button>
        }).collect_view()}
        </div>
        <h4>{a.tr("Або виберіть колір|Or pick a color").to_owned()}</h4>
    }.into_any()
}
fn set_opacity(value: &str) {
    if let Ok(n) = value.parse::<u8>()
        && n <= 100
    {
        edit(|a| {
            if let Some(b) = &mut a.art.draft {
                b.opacity = n;
            }
        });
        el("art-opacity-value").set_text_content(Some(&format!("{n}%")));
        let _ = el("wallpaper")
            .style()
            .set_property("--surface", &format!("{n}%"));
        let _ = el("art-sample")
            .style()
            .set_property("--surface", &format!("{n}%"));
    }
}
pub fn background(a: &App) -> AnyView {
    let b = a.art.draft.as_ref().unwrap_or(&a.art.wallpaper);
    view!{
        <section class="art-panel">
            <div id="art-sample" data-fit=b.fit style=format!("--surface:{}%;{}",b.opacity,
                if b.image.is_empty(){String::new()}else{format!("background-image:url('{}')",b.image)})>
                <div>{default_folder(a.prefs.icon_set)}<b>"Viter Files"</b></div>
            </div>
            <div class="art-order">{picker(a,false)}
                {(!b.image.is_empty()).then(||btn("art-remove","x",a.tr("Без зображення|Remove image"),true))}
            </div>
            {(!b.image.is_empty()).then(||view!{
                <div class="art-order" role="group" aria-label=a.tr("Розміщення|Placement").to_owned()>
                    {FIT.iter().enumerate().map(|(i,label)|view!{
                        <button class:on=b.fit==i data-act=format!("art-fit:{i}") aria-pressed=(b.fit==i).to_string()>{a.tr(label).to_owned()}</button>
                    }).collect_view()}
                </div>
            })}
            <label for="art-opacity">{a.tr("Непрозорість інтерфейсу|Interface opacity").to_owned()}
               <output id="art-opacity-value">{format!("{}%",b.opacity)}</output></label>
            <input id="art-opacity" type="range" min="0" max="100" step="1" value=b.opacity on:input=move |e|set_opacity(&event_target_value(&e))/>
            <p>{a.tr(if private(a){"У приватному режимі фон зміниться лише для цього вікна.|Private background changes apply only to this window."}else{"Зображення зберігається локально у Viter. Високий контраст вимикає прозорість.|Stored locally in Viter. High contrast disables transparency."}).to_owned()}</p>
            <div class="art-order">
                {btn("art-default","refresh-cw",a.tr("Типовий фон|Default background"),true)}
                <div class="grow"></div>
                <button data-act="cancel">{a.tr("Скасувати|Cancel").to_owned()}</button>
                <button class="primary" data-act="art-apply" disabled=a.art.busy>{a.tr("Застосувати|Apply").to_owned()}</button>
            </div>
        </section>
    }.into_any()
}
pub fn handle(cmd: &str, arg: &str) -> bool {
    match cmd {
        "background" => {
            edit(|a| a.art.draft = Some(a.art.wallpaper.clone()));
            actions::show("background", String::new());
            later(|| focus("art-opacity"));
        }
        "pick-art" => {
            if document().get_element_by_id("art-file").is_some() {
                input("art-file").click();
            }
        }
        "art-fit" | "art-remove" | "art-default" => change(|a| {
            a.art.serial = a.art.serial.wrapping_add(1);
            a.art.busy = false;
            a.art.warning.clear();
            if let Some(b) = &mut a.art.draft {
                match cmd {
                    "art-fit" => {
                        b.fit = arg
                            .parse::<usize>()
                            .ok()
                            .filter(|n| *n < FIT.len())
                            .unwrap_or_default()
                    }
                    "art-remove" => b.image.clear(),
                    _ => *b = Background::default(),
                }
                b.paint();
            }
        }),
        "art-apply" => {
            edit(|a| {
                if let Some(b) = a.art.draft.take() {
                    a.art.wallpaper = b;
                    if !private(a) {
                        save("wallpaper", &a.art.wallpaper)
                    }
                }
            });
            close_modal()
        }
        "art-icon" | "art-reset" => {
            if set_icon(if cmd == "art-reset" { "" } else { arg }) {
                close_modal()
            } else {
                draw()
            }
        }
        _ => return false,
    }
    true
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pack_icons_include_specialized_file_formats() {
        for (ext, kind, glyph) in [
            ("dat", "file", "generic"),
            ("txt", "file-text", "text"),
            ("pdf", "file-text", "pdf"),
            ("xlsx", "file-text", "sheet"),
            ("jpg", "image", "photo"),
            ("mp3", "music", "audio"),
            ("mp4", "video", "video"),
            ("rs", "file-code", "code"),
            ("zip", "archive", "archive"),
            ("pptx", "file-text", "slides"),
            ("msi", "file", "application"),
        ] {
            assert_eq!(pack_file(ext, kind), glyph);
        }
    }

    #[test]
    fn artwork_has_no_external_references() {
        assert!(valid_icon("8"));
        for value in [
            "9",
            "javascript:test",
            "url(file:///c:/secret)",
            "data:image/svg+xml,<svg/>",
            "data:image/webp;base64,UklGRtest');color:red",
        ] {
            assert!(!valid_icon(value));
        }
        let saved = BTreeMap::from([(
            "wallpaper".into(),
            r#"{"image":"https://example.org","opacity":2,"fit":1}"#.into(),
        )]);
        assert_eq!(Art::restore(&saved).wallpaper, Background::default());
    }
}
