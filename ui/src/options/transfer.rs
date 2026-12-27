use super::*;
use serde_json::Value;

const LIMIT: usize = 128 * 1024;
const FIELDS: &[(&str, &str)] = &[
    ("theme", "Тема|Theme"),
    ("accent", "Акцент|Accent"),
    ("icon_set", "Набір іконок|Icon set"),
    ("file_icons", "Іконки файлів|File icons"),
    ("desktop", "Стиль інтерфейсу|Interface style"),
    ("face", "Шрифт|Font"),
    ("mono", "Моноширинний шрифт|Monospace font"),
    ("weight", "Вага заголовків|Heading weight"),
    ("font", "Розмір шрифту|Font size"),
    ("lines", "Рядків назви|Name lines"),
    ("row", "Висота рядка|Row height"),
    ("zoom", "Розмір значків|Icon size"),
    ("mode", "Вигляд|View"),
    ("side", "Бічна панель|Sidebar"),
    ("left", "Ширина навігації|Sidebar width"),
    ("info", "Інспектор|Inspector"),
    ("right", "Ширина інспектора|Inspector width"),
    ("split", "Дві панелі|Dual panes"),
    (
        "panels",
        "Порядок і видимість панелей|Panel order and visibility",
    ),
    ("motion", "Анімації|Motion"),
    ("thumbs", "Мініатюри|Thumbnails"),
    ("folders", "Папки спочатку|Folders first"),
    ("binary", "KiB / MiB"),
    ("en", "Мова|Language"),
    ("keys", "Комбінації клавіш|Keyboard shortcuts"),
];
const INVALID: &str = "Невідповідна структура або значення профілю. Виберіть експорт Viter Files.|Invalid profile structure or values. Choose a Viter Files export.";
const LARGE: &str = "Максимальний розмір профілю 128 КіБ.|Maximum profile size is 128 KiB.";

struct Difference {
    key: &'static str,
    label: &'static str,
    current: Value,
    new: Value,
    included: bool,
}

pub struct ProfileComparison {
    differences: Vec<Difference>,
    confirm: bool,
}

// Only the explicitly portable appearance and shortcut keys can cross machines.
// Nothing from history, folder paths, the session, or privacy preferences is sent.
pub fn portable(p: &Prefs) -> String {
    let mut data = serde_json::to_value(p).unwrap();
    data.as_object_mut()
        .unwrap()
        .retain(|k, _| FIELDS.iter().any(|(id, _)| k == id));
    serde_json::to_string_pretty(&(3, data)).unwrap()
}
impl ProfileComparison {
    fn parse(p: &Prefs, source: &str) -> Result<Self, &'static str> {
        if source.len() > LIMIT {
            return Err(LARGE);
        }
        let raw = source.trim_start_matches('\u{feff}');
        let (version,profile)=serde_json::from_str::<(u8,Prefs)>(raw)
            .map_err(|_|"Перевірте формат JSON і назви параметрів.|Check the JSON syntax and setting names.")?;
        if !matches!(version, 1..=3) {
            return Err("Непідтримувана версія профілю.|Unsupported profile version.");
        }
        if !profile.keys_valid() {
            return Err(
                "Невідома команда, повтор або недопустима комбінація клавіш.|Unknown command, conflicting or invalid keyboard shortcut.",
            );
        }
        if !profile.valid() {
            return Err(INVALID);
        }
        let (_, incoming) = serde_json::from_str::<(u8, Value)>(raw).map_err(|_| INVALID)?;
        let map = incoming.as_object().ok_or(INVALID)?;
        let current = serde_json::to_value(p).map_err(|_| INVALID)?;
        // Version 1 had five extra machine-local fields and no typography
        // or panel settings. Ignore the old local fields even if provided.
        const LEGACY_LOCAL: [&str; 5] = ["private", "session", "profile", "system", "hidden"];
        const ADDED_IN_V2: [&str; 5] = ["face", "mono", "weight", "lines", "panels"];
        let local = if version == 1 { &LEGACY_LOCAL[..] } else { &[] };
        let fields = FIELDS.iter().filter(|(key, _)| match *key {
            "file_icons" => version >= 3 && map.contains_key("file_icons"),
            "icon_set" | "desktop" => version >= 3,
            key if ADDED_IN_V2.contains(&key) => version >= 2,
            _ => true,
        });
        if map.len() != fields.clone().count() + local.len()
            || !local.iter().all(|id| map.contains_key(*id))
        {
            return Err(INVALID);
        }
        let mut differences = Vec::new();
        for &(key, label) in fields {
            let new = map.get(key).ok_or(INVALID)?;
            if new != &current[key] {
                differences.push(Difference {
                    key,
                    label,
                    current: current[key].clone(),
                    new: new.clone(),
                    included: true,
                });
            }
        }
        Ok(Self {
            differences,
            confirm: false,
        })
    }
    fn merged(&self, p: &Prefs) -> Option<Prefs> {
        let mut data = serde_json::to_value(p).ok()?;
        for d in self.differences.iter().filter(|d| d.included) {
            if data[d.key] != d.current {
                return None;
            }
            data[d.key] = d.new.clone();
        }
        serde_json::from_value::<Prefs>(data)
            .ok()
            .filter(Prefs::valid)
    }
    fn count(&self) -> usize {
        self.differences.iter().filter(|d| d.included).count()
    }
}
fn describe(a: &App, d: &Difference, new: bool) -> String {
    let v = if new { &d.new } else { &d.current };
    if d.key == "desktop" {
        return serde_json::from_value::<desktop::Desktop>(v.clone())
            .map(|style| style.title().to_owned())
            .unwrap_or_default();
    }
    if d.key == "icon_set" {
        return serde_json::from_value::<IconSet>(v.clone())
            .map(|set| a.tr(set.title()).to_owned())
            .unwrap_or_default();
    }
    if d.key == "file_icons" {
        return serde_json::from_value::<FileIcons>(v.clone())
            .map(|mode| a.tr(mode.title()).to_owned())
            .unwrap_or_default();
    }
    if d.key == "keys" {
        return COMMANDS
            .iter()
            .filter_map(|&(id, title, _, default)| {
                let old = d.current[id].as_str().unwrap_or(default);
                let next = d.new[id].as_str().unwrap_or(default);
                if old == next && d.current[id] == d.new[id] {
                    return None;
                }
                let value = if new { next } else { old };
                Some(format!(
                    "{} · {}",
                    a.tr(title),
                    if value.is_empty() { "—" } else { value }
                ))
            })
            .collect::<Vec<_>>()
            .join("\n");
    }
    if d.key == "panels" {
        return serde_json::from_value::<PanelLayout>(v.clone())
            .map(|x| x.describe(a))
            .unwrap_or_default();
    }
    if let Some(on) = v.as_bool() {
        return if d.key == "en" {
            if on {
                "English"
            } else {
                "Українська"
            }
        } else if on {
            a.tr("Так|Yes")
        } else {
            a.tr("Ні|No")
        }
        .to_string();
    }
    let i = v.as_u64().unwrap_or_default() as usize;
    match d.key {
        "mode" => a
            .tr([
                "Список|List",
                "Сітка|Grid",
                "Колонки|Columns",
                "Галерея|Gallery",
            ][i])
            .into(),
        "theme" => a.tr(THEMES[i]).to_owned(),
        "accent" => a.tr(ACCENTS[i]).to_owned(),
        "face" => FONTS[i].into(),
        "mono" => MONO[i].into(),
        "weight" | "lines" => i.to_string(),
        _ => format!("{i} px"),
    }
}

fn notice(message: &str) {
    if let Some(warning) = document().get_element_by_id("profile-notice") {
        warning.set_text_content(Some(read(|a| a.tr(message))));
    }
}
fn load_file() {
    let field = input("profile-file");
    let Some(file) = field.files().and_then(|files| files.get(0)) else {
        return;
    };
    let area = el("profile-source").unchecked_into::<web_sys::HtmlTextAreaElement>();
    area.set_value("");
    edit(|a| a.form.clear());
    if file.size() > LIMIT as f64 {
        notice(LARGE);
        return;
    }
    field.set_disabled(true);
    area.set_disabled(true);
    notice("Читання…|Reading…");
    spawn_local(async move {
        let text = wasm_bindgen_futures::JsFuture::from(file.text()).await;
        if !field.is_connected() {
            return;
        }
        field.set_disabled(false);
        area.set_disabled(false);
        match text.ok().and_then(|v| v.as_string()) {
            Some(text) => {
                area.set_value(&text);
                edit(|a| a.form = text);
                notice("");
                focus("profile-review");
            }
            None => notice("Не вдалося прочитати файл.|Could not read the file."),
        }
    });
}
pub fn profile_step(cmd: &str, n: usize) {
    if !read(|a| a.modal == "import") {
        return;
    }
    match cmd {
        "review-profile" => {
            let text = el("profile-source")
                .unchecked_into::<web_sys::HtmlTextAreaElement>()
                .value();
            match read(|a| ProfileComparison::parse(&a.prefs, &text)) {
                Ok(c) => {
                    change(|a| {
                        a.form = text;
                        a.comparison = Some(c)
                    });
                    later(|| focus("profile-stage"));
                }
                Err(e) => notice(e),
            }
        }
        "profile-back" => {
            change(|a| {
                if let Some(c) = &mut a.comparison
                    && c.confirm
                {
                    c.confirm = false
                } else {
                    a.comparison = None
                }
            });
            later(|| focus("profile-stage"));
        }
        "profile-next" => {
            change(|a| {
                if let Some(c) = &mut a.comparison
                    && c.count() != 0
                {
                    c.confirm = true
                }
            });
            later(|| focus("profile-stage"));
        }
        "profile-include" | "profile-all" => {
            change(|a| {
                if let Some(c) = &mut a.comparison
                    && !c.confirm
                {
                    if cmd == "profile-all" {
                        let selected = c.count() != c.differences.len();
                        for d in &mut c.differences {
                            d.included = selected
                        }
                    } else if let Some(d) = c.differences.get_mut(n) {
                        d.included = !d.included
                    }
                }
            });
        }
        "confirmimport" => {
            let next = read(|a| {
                a.comparison
                    .as_ref()
                    .filter(|c| c.confirm && c.count() != 0)
                    .and_then(|c| c.merged(&a.prefs))
            });
            if let Some(p) = next {
                edit(|a| a.comparison = None);
                actions::apply_prefs(p);
                actions::show("imported", String::new());
                later(|| focus("profile-done"));
            } else {
                notice(
                    "Налаштування змінилися. Повторіть порівняння.|Settings have changed. Compare again.",
                );
            }
        }
        _ => (),
    }
}
pub fn import_view(a: &App) -> AnyView {
    let step = if let Some(c) = &a.comparison {
        if c.confirm { 3 } else { 2 }
    } else {
        1
    };
    let stages = [
        "Вибір JSON|Choose JSON",
        "Порівняння|Compare",
        "Підтвердження|Confirm",
    ];
    let content = if let Some(c) = &a.comparison {
        let count = c.count();
        view!{
            <div class="line profile-summary">
              <strong>{format!("{} {count} / {}",a.tr("Обрано|Selected"),c.differences.len())}</strong>
              <div class="grow"></div>
              {(!c.confirm&&!c.differences.is_empty()).then(||btn("profile-all","",a.tr(if count==c.differences.len(){"Зняти всі|Clear all"}else{"Обрати всі|Select all"}),true))}
            </div>
            <div class="profile-diff" id="profile-scroll">
              {c.differences.is_empty().then(||view!{<p>{a.tr("Профілі однакові. Змін немає.|Profiles match. There are no changes.").to_owned()}</p>})}
              {c.differences.iter().enumerate().filter(|(_,d)|!c.confirm||d.included).map(|(i,d)| {
                  let label=a.tr(d.label).to_owned();
                  view!{
                  <section class:skipped=!d.included>
                    {if c.confirm{view!{<strong>{label}</strong>}.into_any()}else{
                        view!{<button id=format!("diff-{i}") data-act=format!("profile-include:{i}") role="checkbox" aria-checked=d.included.to_string()>
                        <span aria-hidden="true">{if d.included{"✓"}else{" "}}</span>{label}</button>}.into_any()
                    }}
                    <div class="profile-pair">
                       <div><small>{a.tr("Зараз|Current").to_owned()}</small>{describe(a,d,false)}</div>
                       <div><small>{a.tr("У профілі|Incoming").to_owned()}</small>{describe(a,d,true)}</div>
                    </div>
                  </section>}
              }).collect_view()}
            </div>
            <div class="line preference-actions">
              {btn("profile-back","arrow-left",a.tr("Назад|Back"),true)}
              <div class="grow"></div>
              <button class="primary" disabled=count==0 data-act=if c.confirm{"confirmimport"}else{"profile-next"}>
                {a.tr(if c.confirm{"Застосувати|Apply"}else{"Далі|Continue"}).to_owned()}
              </button>
            </div>
        }.into_any()
    } else {
        view!{
            <p>{a.tr("Виберіть файл Viter або вставте JSON. Зміни буде внесено лише після підтвердження. Сеанс і приватність залишаться без змін.|Choose a Viter file or paste JSON. Changes apply only after confirmation. Session and privacy preferences stay unchanged.").to_owned()}</p>
            <input type="file" accept=".json,application/json" id="profile-file" aria-label=a.tr("Файл профілю|Profile file").to_owned() on:change=move |_|load_file()/>
            <textarea id="profile-source" spellcheck="false" aria-label=a.tr("Вміст JSON|JSON contents").to_owned() prop:value=a.form.clone()
                on:input=move |e|{edit(|a|a.form=event_target_value(&e));notice("")}></textarea>
            <button class="primary" data-act="review-profile" id="profile-review">{a.tr("Порівняти|Compare").to_owned()}</button>
        }.into_any()
    };
    view!{
        <div class="profile-progress" id="profile-stage" tabindex="-1" role="status">
            {stages.iter().enumerate().map(|(i,s)|view!{
                <span class:on=i+1==step aria-current=(i+1==step).then_some("step")>{format!("{}  {}",i+1,a.tr(s))}</span>
            }).collect_view()}
        </div>
        {content}
        <div id="profile-notice" role="alert"></div>
    }.into_any()
}

pub fn export_view(a: &App) -> AnyView {
    view!{
        <textarea readonly aria-label="JSON" on:focus=move |e|{event_target::<web_sys::HtmlTextAreaElement>(&e).select()}>{a.form.clone()}</textarea>
        <button class="primary" on:click=move |_| {
            let json=read(|a|a.form.clone());
            let copy=window().navigator().clipboard().write_text(&json);
            spawn_local(async move {
                if !read(|a|a.modal=="export"){return}
                if wasm_bindgen_futures::JsFuture::from(copy).await.is_ok(){notice("Скопійовано.|Copied.")}
                else {notice("Виділіть текст і натисніть Ctrl+C.|Select the text and press Ctrl+C.")}
            })
        }>{a.tr("Копіювати JSON|Copy JSON").to_owned()}</button>
        <div id="profile-notice" role="status"></div>
    }.into_any()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn portable_profiles_exclude_private_state_and_support_partial_changes() {
        let p = Prefs {
            font: 19,
            private: true,
            system: true,
            session: false,
            theme: 2,
            ..Prefs::default()
        };
        let raw = portable(&p);
        for k in ["private", "system", "session", "hidden", "profile"] {
            assert!(
                !serde_json::from_str::<(u8, Value)>(&raw)
                    .unwrap()
                    .1
                    .as_object()
                    .unwrap()
                    .contains_key(k)
            );
        }
        let local = Prefs::default();
        let mut c = ProfileComparison::parse(&local, &raw).unwrap();
        assert_eq!(c.count(), 2);
        c.differences
            .iter_mut()
            .find(|d| d.key == "font")
            .unwrap()
            .included = false;
        let next = c.merged(&local).unwrap();
        assert_eq!(next.font, local.font);
        assert_eq!(next.theme, 2);
        assert_eq!(next.private, local.private);
        assert_eq!(next.session, local.session);
    }
    #[test]
    fn all_icon_sets_persist_and_transfer_without_changing_desktop_style() {
        for icon_set in IconSet::ALL {
            let p = Prefs {
                icon_set,
                desktop: desktop::Desktop::Linux,
                ..Prefs::default()
            };
            let json = serde_json::to_value(&p).unwrap();
            assert_eq!(json["icon_set"], icon_set.id());
            assert_eq!(
                serde_json::from_value::<Prefs>(json).unwrap().icon_set,
                icon_set
            );
            let local = Prefs {
                icon_set: IconSet::Standard,
                ..p.clone()
            };
            let diff = ProfileComparison::parse(&local, &portable(&p)).unwrap();
            let merged = diff.merged(&local).unwrap();
            assert_eq!(merged.icon_set, icon_set);
            assert_eq!(merged.desktop, desktop::Desktop::Linux);
        }
    }
    #[test]
    fn icon_set_round_trips_and_old_profiles_preserve_the_local_choice() {
        let base = Prefs::default();
        let standard = Prefs {
            icon_set: IconSet::Standard,
            ..base.clone()
        };
        let diff = ProfileComparison::parse(&base, &portable(&standard)).unwrap();
        assert_eq!(diff.count(), 1);
        assert_eq!(diff.merged(&base).unwrap().icon_set, IconSet::Standard);
        let mut data: Value = serde_json::from_str(&portable(&base)).unwrap();
        data[1]["icon_set"] = "unknown".into();
        assert!(ProfileComparison::parse(&standard, &data.to_string()).is_err());
        data[1].as_object_mut().unwrap().remove("icon_set");
        assert!(ProfileComparison::parse(&standard, &data.to_string()).is_err());
        assert_eq!(
            serde_json::from_value::<Prefs>(data[1].clone())
                .unwrap()
                .icon_set,
            IconSet::Custom
        );
        data[0] = 2.into();
        data[1].as_object_mut().unwrap().remove("file_icons");
        data[1].as_object_mut().unwrap().remove("desktop");
        let old = ProfileComparison::parse(&standard, &data.to_string()).unwrap();
        assert_eq!(old.merged(&standard).unwrap().icon_set, IconSet::Standard);
    }
    #[test]
    fn layout_moves_between_profiles_but_launch_choice_is_local() {
        let from = Prefs {
            desktop: desktop::Desktop::MacOS,
            ask_desktop: Some(true),
            ..Prefs::default()
        };
        let local = Prefs {
            desktop: desktop::Desktop::Linux,
            ask_desktop: Some(false),
            ..Prefs::default()
        };
        let source = portable(&from);
        assert!(!source.contains("ask_desktop"));
        let diff = ProfileComparison::parse(&local, &source).unwrap();
        assert_eq!(diff.count(), 1);
        let merged = diff.merged(&local).unwrap();
        assert_eq!(merged.desktop, from.desktop);
        assert_eq!(merged.ask_desktop, local.ask_desktop);
    }
    #[test]
    fn file_icon_preference_is_optional_in_existing_profiles() {
        let base = Prefs {
            file_icons: FileIcons::Windows,
            ..Default::default()
        };
        let mut data: Value = serde_json::from_str(&portable(&Prefs::default())).unwrap();
        let diff = ProfileComparison::parse(&base, &data.to_string()).unwrap();
        assert_eq!(diff.merged(&base).unwrap().file_icons, FileIcons::Auto);
        data[1].as_object_mut().unwrap().remove("file_icons");
        let old = ProfileComparison::parse(&base, &data.to_string()).unwrap();
        assert_eq!(old.merged(&base).unwrap().file_icons, FileIcons::Windows);
    }
    #[test]
    fn migration_and_untrusted_json() {
        let base = Prefs::default();
        let mut v = serde_json::to_value(&base).unwrap();
        for field in [
            "face",
            "mono",
            "weight",
            "panels",
            "lines",
            "icon_set",
            "file_icons",
            "desktop",
            "ask_desktop",
        ] {
            v.as_object_mut().unwrap().remove(field);
        }
        v["theme"] = 2.into();
        v["private"] = true.into();
        let c = ProfileComparison::parse(&base, &serde_json::to_string(&(1, v)).unwrap()).unwrap();
        assert_eq!(c.count(), 1);
        assert!(!c.merged(&base).unwrap().private);
        for s in [
            "[1,{}]",
            "not JSON",
            "[2,{}]",
            "[2,{\"face\":\"url()\"}]",
            "[3,{}]",
        ] {
            assert!(ProfileComparison::parse(&base, s).is_err());
        }
        let mut v: Value = serde_json::from_str(&portable(&base)).unwrap();
        v[1]["keys"]["copy"] = "Ctrl+X".into();
        assert!(ProfileComparison::parse(&base, &v.to_string()).is_err());
        v[1]["keys"] = serde_json::json!({});
        v[1]["panels"]["groups"][0][0] = "https://example.org".into();
        assert!(ProfileComparison::parse(&base, &v.to_string()).is_err());
    }
}
