use super::*;

// These IDs are also the whitelist for portable profiles. Every control stays
// in its group exactly once even when it has been hidden.
const TOOLS: &[&str] = &[
    "files-tool",
    "developer",
    "storage",
    "ai-tool",
    "undo",
    "pin",
    "settings",
];
const PLACES: &[&str] = &[
    "recent",
    "favorites",
    "tag-list",
    "locations",
    "smart",
    "drives",
    "bin",
];
const STATUS: &[&str] = &["queue-tool", "journal", "shelf"];
const GROUPS: [&[&str]; 3] = [TOOLS, PLACES, STATUS];
const TITLES: [&str; 3] = [
    "Інструменти|Toolbar",
    "Навігація|Sidebar",
    "Рядок стану|Status bar",
];

#[derive(Serialize, Deserialize, Clone, Debug)]
#[serde(deny_unknown_fields)]
pub struct PanelLayout {
    pub groups: [Vec<String>; 3],
    hidden: std::collections::BTreeSet<String>,
    pub labels: bool,
    pub search_left: bool,
}
impl Default for PanelLayout {
    fn default() -> Self {
        Self {
            groups: GROUPS.map(|list| list.iter().map(|s| s.to_string()).collect()),
            hidden: ["undo", "pin", "settings"]
                .map(str::to_string)
                .into_iter()
                .collect(),
            labels: true,
            search_left: false,
        }
    }
}
impl PanelLayout {
    pub fn valid(&self) -> bool {
        self.groups.iter().zip(GROUPS).all(|(group, allowed)| {
            group.len() == allowed.len() && allowed.iter().all(|id| group.iter().any(|s| s == id))
        }) && self
            .hidden
            .iter()
            .all(|s| GROUPS.iter().any(|group| group.contains(&s.as_str())))
    }
    pub fn hidden(&self, id: &str) -> bool {
        self.hidden.contains(id)
    }
    pub fn describe(&self, a: &App) -> String {
        let mut lines = Vec::new();
        for (i, list) in self.groups.iter().enumerate() {
            let labels = list
                .iter()
                .filter(|id| !self.hidden(id))
                .map(|id| item_title(a, id))
                .collect::<Vec<_>>();
            lines.push(format!(
                "{} · {}",
                a.tr(TITLES[i]),
                if labels.is_empty() {
                    "—".into()
                } else {
                    labels.join(", ")
                }
            ));
        }
        lines.push(
            a.tr(if self.labels {
                "З підписами|With labels"
            } else {
                "Без підписів|Icons only"
            })
            .to_owned(),
        );
        lines.push(
            a.tr(if self.search_left {
                "Пошук ліворуч|Search on left"
            } else {
                "Пошук праворуч|Search on right"
            })
            .to_owned(),
        );
        lines.join("\n")
    }
    fn reorder(&mut self, group: usize, from: usize, to: usize) -> bool {
        let Some(list) = self.groups.get_mut(group) else {
            return false;
        };
        if from == to || from >= list.len() || to >= list.len() {
            return false;
        }
        let item = list.remove(from);
        list.insert(to, item);
        true
    }
}
pub fn item_title<'a>(a: &App, id: &'a str) -> &'a str {
    a.tr(match id {
        "recent" => "Нещодавні|Recent",
        "favorites" => "Обране|Favorites",
        "tag-list" => "Теги|Tags",
        "locations" => "Місця|Locations",
        "smart" => "Розумні папки|Smart folders",
        "drives" => "Диски|Drives",
        "bin" => "Кошик|Recycle Bin",
        "files-tool" => "Операції|File tools",
        "developer" => "Розробка|Developer",
        "storage" => "Аналіз диска|Disk usage",
        "queue-tool" => "Черга|Queue",
        "pin" => "Обране|Favorite",
        _ => COMMANDS
            .iter()
            .find(|c| c.0 == id)
            .map(|c| c.1)
            .unwrap_or(id),
    })
}

fn shift(from: usize, to: usize) {
    if edit(|a| a.prefs.panels.reorder(a.panel_group, from, to)) {
        draw();
        persist();
        later(move || focus(&format!("panel-item-{to}")));
    }
}
fn release_on(index: usize) {
    if let Some(from) = edit(|a| a.panel_drag.take()) {
        shift(from, index);
    }
}

fn pinned_folders(a: &App) -> AnyView {
    if a.private_session || a.prefs.private {
        return ().into_any();
    }
    let path = &a.loc().path;
    view! {
        <div class="panel-pins">
            <div class="line">
                <strong>{a.tr("Закріплені папки|Pinned folders").to_owned()}</strong>
                <div class="grow"></div>
                {(!path.starts_with('@') && !a.pins.contains(path)).then(||btn("pin","pin",a.tr("Закріпити поточну|Pin current"),true))}
            </div>
            {a.pins.iter().enumerate().map(|(i,path)| {
                let title=format!("{} · {}",a.tr("Відкріпити|Unpin"),a.name(path));
                view! {
                    <div class="line">
                      {folder_icon(a,path)}
                      <span title=path.clone()>{path.clone()}</span>
                      <button id=format!("unpin-{i}") title=title.clone() aria-label=title on:click=move |_|{
                          remember_control();
                          change(|a|if i<a.pins.len(){
                              a.pins.remove(i);
                              save("@pins",&a.pins);
                          });
                      }>{icon("x")}</button>
                    </div>
                }
            }).collect_view()}
        </div>
    }.into_any()
}
pub fn edit_panel(cmd: &str, n: usize) {
    if !read(|a| a.modal == "panels") {
        return;
    }
    match cmd {
        "panel-tab" if n < GROUPS.len() => {
            change(|a| {
                a.panel_group = n;
                a.panel_drag = None;
            });
            later(move || focus(&format!("panel-tab-{n}")));
            return;
        }
        "panel-up" => return shift(n, n.saturating_sub(1)),
        "panel-down" => return shift(n, n.saturating_add(1)),
        "panel-show" => change(|a| {
            let layout = &mut a.prefs.panels;
            if let Some(id) = layout.groups[a.panel_group].get(n)
                && !layout.hidden.remove(id)
            {
                layout.hidden.insert(id.clone());
            }
        }),
        "panel-labels" => change(|a| a.prefs.panels.labels ^= true),
        "panel-search" => change(|a| a.prefs.panels.search_left ^= true),
        "panel-reset" => change(|a| {
            a.prefs.panels = PanelLayout::default();
            a.prefs.left = 228;
            a.prefs.right = 308;
            a.prefs.side = true;
            a.prefs.info = true;
        }),
        _ => return,
    }
    persist();
}

pub fn panels(a: &App) -> AnyView {
    let p = &a.prefs;
    let group = a.panel_group;
    let list = &p.panels.groups[group];
    let switch = |id: &str, label: &str, on: bool| {
        view! {
            <button role="switch" aria-checked=on.to_string() data-act=id.to_owned() class="option">
              {a.tr(label).to_owned()}<span class:on=on></span>
            </button>
        }
    };
    view!{
        <section id="panel-scroll" class="panel-editor" on:mousedown=move |_|edit(|a|a.panel_drag=None)
            on:mouseup=move |_|edit(|a|a.panel_drag=None)>
          <div class="panel-switches">
            {switch("side","Бічна панель|Sidebar",p.side)}
            {switch("info","Інспектор|Inspector",p.info)}
            {switch("panel-labels","Підписи інструментів|Toolbar labels",p.panels.labels)}
            {switch("panel-search","Пошук ліворуч|Search on left",p.panels.search_left)}
          </div>
          {range(a,"left","Ширина навігації|Sidebar width",p.left,184,340,4)}
          {range(a,"right","Ширина інспектора|Inspector width",p.right,260,440,4)}
          <div class="panel-tabs" role="group" aria-label=a.tr("Розділи|Sections").to_owned()>
            {TITLES.iter().enumerate().map(|(i,label)|view!{
                <button id=format!("panel-tab-{i}") class:on=i==group aria-pressed=(i==group).to_string()
                  data-act=format!("panel-tab:{i}")>{a.tr(label).to_owned()}</button>
            }).collect_view()}
          </div>
          <p>{a.tr("Перетягніть за маркер або змініть порядок стрілками. Приховані команди доступні через Ctrl+K.|Drag the handle or use the arrow buttons to reorder. Hidden commands remain available via Ctrl+K.").to_owned()}</p>
          <ol class="panel-items">
            {list.iter().enumerate().map(|(i,id)| {
                let title=item_title(a,id);
                let visible=!p.panels.hidden(id);
                let title_up=format!("{} · {title}",a.tr("Вище|Move up"));
                let title_down=format!("{} · {title}",a.tr("Нижче|Move down"));
                view!{
                    <li class:muted=!visible on:mouseup=move |e|{if e.button()==0{release_on(i)}}>
                      <span class="panel-grip" aria-hidden="true" on:mousedown=move |e|{
                          if e.button()==0{
                              e.stop_propagation();
                              e.prevent_default();
                              edit(|a|a.panel_drag=Some(i));
                          }
                      }>{icon("grip-vertical")}</span>
                      <button id=format!("panel-item-{i}") class="option" data-act=format!("panel-show:{i}") role="switch" aria-checked=visible.to_string()>
                        {title.to_owned()}<span class:on=visible></span>
                      </button>
                      <button disabled=i==0 title=title_up.clone() aria-label=title_up data-act=format!("panel-up:{i}")>{icon("arrow-up")}</button>
                      <button class="down" disabled=i+1==list.len() title=title_down.clone() aria-label=title_down data-act=format!("panel-down:{i}")>{icon("arrow-up")}</button>
                    </li>
                }
            }).collect_view()}
          </ol>
          {(group==1).then(||pinned_folders(a))}
        </section>
        <div class="line preference-actions">
          {btn("panel-reset","refresh-cw",a.tr("Скинути панелі|Reset panels"),true)}
          <div class="grow"></div>
          <button data-act="settings-back" class="primary">{a.tr("Готово|Done").to_owned()}</button>
        </div>
    }.into_any()
}

const COLORS: &[(&str, &str)] = &[
    ("#4eabf5", "Типовий|Default"),
    ("#4681e8", "Синій|Blue"),
    ("#37a79b", "Бірюзовий|Teal"),
    ("#58aa59", "Зелений|Green"),
    ("#e9b532", "Жовтий|Yellow"),
    ("#e8863b", "Помаранчевий|Orange"),
    ("#de5362", "Червоний|Red"),
    ("#d66ba5", "Рожевий|Pink"),
    ("#9561de", "Фіолетовий|Violet"),
    ("#8996a7", "Сірий|Gray"),
];

pub fn folder_tint(a: &App, path: &str) -> usize {
    let overlay = if a.private_session || a.prefs.private {
        a.temporary_colors.get(path)
    } else {
        None
    };
    overlay
        .or_else(|| a.folder_colors.get(path))
        .copied()
        .unwrap_or_default() as usize
}
pub fn folder_icon(a: &App, path: &str) -> AnyView {
    if let Some(icon) = appearance::personal_icon(a, path) {
        return icon;
    }
    let index = folder_tint(a, path);
    let color = COLORS.get(index).filter(|_| index > 0);
    if let Some(&(hex, title)) = color {
        view!{<span class="folder tinted" style=format!("--tint:{hex}") role="img" aria-label=a.tr(title).to_owned()></span>}.into_any()
    } else {
        appearance::default_folder(a.prefs.icon_set)
    }
}

pub fn color_target(a: &App) -> Option<&str> {
    if a.loc().selected.is_empty() {
        (!a.loc().path.starts_with('@') && !a.loc().path.is_empty())
            .then_some(a.loc().path.as_str())
    } else {
        a.pane()
            .current()
            .filter(|e| e.dir && a.loc().selected.len() == 1)
            .map(|e| e.path.as_str())
    }
}
pub fn choose_color(a: &App) -> AnyView {
    let selected = folder_tint(a, &a.form);
    view!{
      <strong class="tint-target" title=a.form.clone()>{a.name(&a.form)}</strong>
      {appearance::icon_choices(a)}
      <div class="folder-colors">
       {COLORS.iter().enumerate().map(|(i,(hex,label))|view!{
         <button data-act=format!("tint:{i}") aria-pressed=(i==selected&&!appearance::has_icon(a,&a.form)).to_string() class:on=i==selected&&!appearance::has_icon(a,&a.form)>
            {if i==0 {appearance::default_folder(a.prefs.icon_set)} else {view!{<span class="folder tinted" aria-hidden="true" style=format!("--tint:{hex}")></span>}.into_any()}}
            {a.tr(label).to_owned()}
         </button>
       }).collect_view()}
      </div>
      <p>{a.tr(if a.private_session||a.prefs.private {
        "У приватному режимі значок і колір зберігаються до закриття вікна.|Private icons and colors reset when this window closes."
      }else{
        "Оформлення діє у Viter для цього шляху. Значок замка не захищає файли.|Applies to this folder path in Viter. The lock icon does not protect files."
      }).to_owned()}</p>
    }.into_any()
}
pub fn tint(index: usize) {
    if index >= COLORS.len()
        || !read(|a| a.modal == "foldercolor" && color_target(a) == Some(a.form.as_str()))
    {
        return;
    }
    if !appearance::clear_icon() {
        return;
    }
    let saved = edit(|a| {
        if a.private_session || a.prefs.private {
            a.temporary_colors.insert(a.form.clone(), index as u8);
            return true;
        }
        let mut colors = a.folder_colors.clone();
        if index == 0 {
            colors.remove(&a.form);
        } else {
            colors.insert(a.form.clone(), index as u8);
        }
        if serde_json::to_vec(&colors).is_ok_and(|v| v.len() < 4_000_000) {
            a.folder_colors = colors;
            save("folder-colors", &a.folder_colors);
            true
        } else {
            false
        }
    });
    close_modal();
    if !saved {
        error(read(|a| {
            a.tr("Досягнуто ліміту кольорів папок.|Folder color storage limit reached.")
                .into()
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn panels_are_unique_and_bounded() {
        let mut layout = PanelLayout::default();
        assert!(layout.valid());
        assert!(layout.reorder(0, 0, 2));
        assert_eq!(layout.groups[0][2], "files-tool");
        assert!(!layout.reorder(0, 0, usize::MAX));
        layout.groups[0][0] = "files-tool".into();
        assert!(!layout.valid());
        let mut layout = PanelLayout::default();
        layout.hidden.insert("other".into());
        assert!(!layout.valid());
    }
}
