use super::*;
pub fn icon(name: &str) -> AnyView {
    if name.is_empty() {
        return ().into_any();
    }
    let standard = if name == "sparkle" { "star" } else { name };
    view! {<i class="command-icon" aria-hidden="true" style=format!("--custom-icon:url('icons/{name}.svg');--standard-icon:url('icons/standard/{standard}.svg')")></i>}
        .into_any()
}
pub fn toggle(id: &str, key: &str, title: &str, on: bool, label: bool) -> AnyView {
    view!{<button data-act=id.to_owned() class:on=on aria-pressed=(id.starts_with("mode:")||id.starts_with("scope:")||id=="fit").then(||on.to_string()) aria-label=title.to_owned() title=title.to_owned()>{icon(key)}{if label{title.to_owned()}else{String::new()}}</button>}.into_any()
}
pub fn btn(id: &str, key: &str, title: &str, label: bool) -> AnyView {
    toggle(id, key, title, false, label)
}
fn label(a: &App, id: &str) -> String {
    if id == "pin" {
        return a
            .tr(if a.pins.contains(&a.loc().path) {
                "Прибрати з обраного|Remove from favorites"
            } else {
                "Додати до обраного|Add to favorites"
            })
            .to_owned();
    }
    COMMANDS
        .iter()
        .find(|x| x.0 == id)
        .map(|x| a.tr(x.1))
        .unwrap_or(id)
        .to_owned()
}
pub fn commands(a: &App, ids: &[&str]) -> AnyView {
    ids.iter()
        .map(|id| btn(id, "", &label(a, id), true))
        .collect_view()
        .into_any()
}
fn bar(a: &App, ids: &[&str]) -> AnyView {
    ids.iter()
        .filter_map(|id| COMMANDS.iter().find(|x| x.0 == *id))
        .map(|c| {
            toggle(
                c.0,
                c.2,
                &format!("{}  {}", a.tr(c.1), key_for(a, c)),
                match c.0 {
                    "info" => a.prefs.info,
                    "side" => !a.prefs.side,
                    "split" => a.prefs.split,
                    _ => false,
                },
                false,
            )
        })
        .collect_view()
        .into_any()
}
fn drive_rows() -> AnyView {
    track();
    DRIVES.with(|drives| drives.with(|rows| read(|a| {
        rows.iter().map(|(root, capacity)| {
            let amount = a.bytes(capacity.map(|x|x.0));
            let used = capacity.and_then(|(available,total)| {
                (total>0).then(|| 100. * total.saturating_sub(available) as f64 / total as f64)
            });
            let description = match capacity {
                Some((_,total)) if a.prefs.en => format!("{amount} free of {}",a.bytes(Some(*total))),
                Some((_,total)) => format!("Вільно {amount} з {}",a.bytes(Some(*total))),
                None => a.tr("Вільне місце невідоме|Free space unavailable").to_owned(),
            };
            let title = format!("{root} · {description}");
            view! {
                <button class="drive" class:on=a.loc().path.eq_ignore_ascii_case(root)
                    data-act=format!("go:{root}") title=title.clone() aria-label=title>
                    {icon("hard-drive")}
                    <span class="drive-body">
                    <span class="line"><strong>{root.clone()}</strong><span class="drive-space">
                        {amount}
                        {capacity.map(|_| view!{<span class="free-label">{a.tr(" вільно| free").to_owned()}</span>})}
                    </span></span>
                    {used.map(|percent|view!{<span class="capacity" class:low=(percent>90.)><span style:width=format!("{percent:.1}%")></span></span>})}
                    </span>
                </button>
            }
        }).collect_view().into_any()
    })))
}
fn sidebar(a: &App) -> AnyView {
    let nav = |k: &str, s: &str| {
        if folder_tint(a, s) != 0 || appearance::has_icon(a, s) {
            view!{<button data-act=format!("go:{s}") title=s.to_owned() aria-label=a.name(s) class:on=a.loc().path==s>
                {folder_icon(a,s)}{a.name(s)}
            </button>}.into_any()
        } else {
            toggle(&format!("go:{s}"), k, &a.name(s), a.loc().path == s, true)
        }
    };
    let layout = &a.prefs.panels;
    view!{
 <header>{desktop::traffic(a)}<b class="brand"></b><strong>"Viter Files"</strong>{bar(a,&["side"])}</header>
 <div class="places">
 {layout.groups[1].iter().filter(|id|!layout.hidden(id)).map(|id|match id.as_str(){
 "recent"=>nav("clock","@recent"),
 "favorites"=>nav("star","@pins"),
 "tag-list"=>nav("tags","@tags"),
 "locations"=>view!{<details open><summary>{a.tr("Місця|Locations").to_owned()}</summary>
 {a.places.iter().map(|(k,s)|nav(k,s)).collect_view()}
 {a.pins.iter().filter(|s|!a.places.iter().any(|x|x.1==**s)).map(|s|nav("pin",s)).collect_view()}</details>}.into_any(),
 "smart" if !a.smart.is_empty()=>view!{<details open><summary>{a.tr("Розумні папки|Smart folders").to_owned()}</summary>
 {a.smart.keys().map(|k|view!{<div class="line">{btn(&format!("smart:{k}"),"folder-search",k,true)}{btn(&format!("forget:{k}"),"x",a.tr("Прибрати запит|Remove search"),false)}</div>}).collect_view()}</details>}.into_any(),
 "drives"=>view!{<details open><summary>{a.tr("Диски|Drives").to_owned()}</summary>{drive_rows}
 {a.mtp_devices.iter().map(|d|btn(&format!("open-mtp:{}",d.path),"hard-drive",&d.name,true)).collect_view()}
 </details>}.into_any(),
 "bin"=>btn("bin","trash-2",a.tr("Кошик|Recycle Bin"),true),
 _=>().into_any(),
 }).collect_view()}
 </div>
 {updates::button(a)}
 {btn("settings","settings",a.tr("Налаштування|Settings"),true)}
 }.into_any()
}
fn tabs(a: &App) -> AnyView {
    let p = a.pane();
    let layout = &a.prefs.panels;
    view!{<div class="tabs" id="tabs">{p.tabs.iter().enumerate().map(|(i,t)|view!{<div class="tab" class:current=i==p.index>
 <button data-act=format!("tab:{i}") title=t.loc.path.clone()>{if t.pinned{icon("pin")}else{folder_icon(a,&t.loc.path)}}<span>{a.name(&t.loc.path)}</span></button>
 {(!t.pinned).then(||btn(&format!("close:{i}"),"x",a.tr("Закрити|Close"),false))}</div>}).collect_view()}
 </div>{bar(a,&["newtab"])}<div class="grow"></div>
 {a.private_session.then(||view!{<span class="private-badge" title=a.tr("Окрема приватна сесія: історія, полиця й кеш не зберігаються|Separate private session: history, shelf and cache are not saved").to_owned()>{icon("eye")}{a.tr("Приватна|Private").to_owned()}</span>})}
 <div class="tools">
 {layout.groups[0].iter().filter_map(|id| COMMANDS.iter().find(|c|c.0==id)).map(|c|{
     let external=matches!(c.0,"files-tool"|"developer"|"storage"|"ai-tool");
     let title=label(a,c.0);
     view!{<button id=external.then_some(c.0) data-act=(!external).then_some(c.0) hidden=layout.hidden(c.0) title=title.clone() aria-label=title>
       {if c.0=="ai-tool"{view!{{icon("sparkle")}{layout.labels.then(||view!{<span>"Viter "</span>})}"AI"}.into_any()}else{
         view!{{icon(c.2)}{layout.labels.then(||view!{<span>{item_title(a,c.0).to_owned()}</span>})}}.into_any()
       }}
     </button>}
 }).collect_view()}
 </div>{bar(a,&["palette","split"])}}.into_any()
}
fn navigation(a: &App) -> AnyView {
    let t = a.pane().tab();
    let path = &t.loc.path;
    [("back",t.back.is_empty()),("forward",t.next.is_empty()),("up",parent(path)==*path),("refresh",false)]
    .into_iter().filter_map(|(id,disabled)|COMMANDS.iter().find(|c| c.0==id).map(|c|(c,disabled)))
    .map(|(c,disabled)|{
        let title=format!("{}  {}",a.tr(c.1),key_for(a,c));
        view!{<button disabled=disabled data-act=c.0 title=title.clone() aria-label=title>{icon(c.2)}</button>}
    }).collect_view().into_any()
}
fn heading(a: &App) -> AnyView {
    let l = a.loc();
    view!{<h1 title=l.path.clone()>{a.name(&l.path)}</h1>
 <div class="grow"></div>
 {(!l.selected.is_empty()&&!a.running&&a.modal!="plan"&&!a.pane().busy).then(||view!{
 <div class="selection-actions">{bar(a,&["copy","cut","rename"])}
 {if l.selected.len()==1{bar(a,&["quick"])}else{btn("organize","layers",a.tr("Розкласти|Organize"),false)}}</div>})}
 {view_controls(a)}}.into_any()
}
fn view_controls(a: &App) -> AnyView {
    let l = a.loc();
    view!{
 {(!l.path.starts_with('@')).then(||bar(a,&["mkdir"]))}
 <div class="modes">{["list","layout-grid","columns-3","gallery-horizontal-end"].iter().enumerate().map(|(i,k)|toggle(&format!("mode:{i}"),k,a.tr(["Список|List","Сітка|Grid","Колонки|Columns","Галерея|Gallery"][i]),l.mode==i as u8,false)).collect_view()}</div>
 {bar(a,&["sort","more"])}}.into_any()
}
fn graphic(a: &App, e: &Entry) -> AnyView {
    if e.dir {
        return view! {<span class="glyph folder">{folder_icon(a,&e.path)}</span>}.into_any();
    }
    if a.prefs.thumbs
        && e.kind() == "image"
        && let Some(src) = a.thumbs.get(&format!("{}{}", e.path, e.version))
        && !src.is_empty()
    {
        return view! {<img draggable="false" alt="" src=src.clone()/>}.into_any();
    }
    view!{<span class=format!("glyph {} {}",e.kind(),e.ext.chars().filter(char::is_ascii_alphanumeric).take(8).collect::<String>())>{appearance::file_icon(a.prefs.icon_set,&e.ext,e.kind())}</span>}.into_any()
}
fn media(a: &App, e: &Entry) -> AnyView {
    let (url, text) = &a.preview;
    let body = if url.starts_with("blob:") && a.modal == "quick" {
        if text.starts_with("audio") {
            view! {<audio controls src=url.clone()></audio>}.into_any()
        } else {
            view! {<video controls src=url.clone()></video>}.into_any()
        }
    } else if url.starts_with("data:") {
        let style = if a.scale == 0 {
            String::new()
        } else {
            format!(
                "max-width:none;max-height:none;width:auto;height:auto;flex:none;zoom:{}%;margin:auto",
                a.scale
            )
        };
        view! {<img alt=e.name.clone() src=url.clone() style=style/>}.into_any()
    } else if text.is_empty() {
        if e.dir {
            graphic(a, e)
        } else {
            view! {<div class="file-summary">{graphic(a,e)}
                <strong>{e.name.clone()}</strong>
                <span>{format!("{}  ·  {}",e.ext.to_uppercase(),a.bytes(e.size))}</span>
            </div>}
            .into_any()
        }
    } else if matches!(
        e.ext.as_str(),
        "docx" | "pptx" | "xlsx" | "odt" | "odp" | "ods"
    ) {
        view! {<div class="document" role="region" aria-label=e.name.clone()>
            <header><b>{e.ext.to_uppercase()}</b><span>{e.name.clone()}</span></header>
            <pre class:table=matches!(e.ext.as_str(),"xlsx"|"ods")>{text.clone()}</pre>
        </div>}
        .into_any()
    } else {
        view! {<pre>{text.clone()}</pre>}.into_any()
    };
    view! {<div class="media">{body}</div>}.into_any()
}
fn inspector(a: &App) -> AnyView {
    let p = a.pane();
    let count = a.loc().selected.len();
    if count > 1 {
        let kind_name = |k: &str| {
            a.tr(match k {
                "folder" => "Папки|Folders",
                "image" => "Зображення|Images",
                "file-code" => "Код|Code",
                "file-text" => "Документи|Documents",
                "archive" => "Архіви|Archives",
                "music" => "Аудіо|Audio",
                "video" => "Відео|Video",
                _ => "Інші файли|Other files",
            })
        };
        return view!{<h2>{format!("{} {count}",a.tr("Вибрано|Selected"))}</h2>
 {p.selection.size.map(|n|view!{<div class="sub">{a.bytes(Some(n))}</div>})}
 {p.selection.kinds.iter().map(|(k,n)|view!{<p class="line summary-item">{icon(k)}{kind_name(k).to_string()}<b>{n.to_string()}</b></p>}).collect_view()}
 <div class="group">{commands(a,&["organize","collect","tags","duplicates","rename"])}</div>}.into_any();
    }
    let e = p.current().cloned().unwrap_or_else(|| Entry {
        path: a.loc().path.clone(),
        name: a.name(&a.loc().path),
        dir: true,
        ..Default::default()
    });
    let field = |s: &str, v: String| {
        (!v.is_empty()).then(|| view! {<dt>{a.tr(s).to_owned()}</dt><dd>{v}</dd>})
    };
    view!{
 {if count==1 && a.loc().mode==3 {().into_any()} else {media(a,&e)}}
 <h2>{e.name.clone()}</h2>
 <div class="sub">{if e.dir{a.tr("Папка|Folder").to_owned()}else{format!("{}  ·  {}",e.ext.to_uppercase(),a.bytes(e.size))}}</div>
 <div class="group">{if count==1{view!{<button data-act="open" class="primary">{icon("external-link")}{label(a,"open")}</button>{bar(a,&["openwith","copyPath"])}}.into_any()}else if a.loc().path.starts_with('@'){().into_any()}else{commands(a,&["pin"])}}</div>
 <dl>
 {field("Змінено|Modified",e.modified.clone())}{field("Створено|Created",e.created.clone())}
 {field("Шлях|Path",e.path.clone())}
 {(!a.preview.0.is_empty()&&count==1).then(||field(if e.ext=="pdf"{"Сторінка|Page"}else{"Розміри|Dimensions"},a.preview.1.clone()))}
 {(count==1).then(||a.exif.as_ref().map(|info|smart::exif_rows(a,info)))}
 {(!e.tags.is_empty()).then(||view!{<dt>{a.tr("Теги|Tags").to_owned()}</dt><dd class="tag-list">{smart::tag_badges(a,&e.tags)}</dd>})}
 </dl>
 {(count==1).then(||view!{<div class="group">{commands(a,&["tags","tagmanager","props"])}</div>})}
 }.into_any()
}
pub fn geometry(p: &Pane, prefs: &Prefs) -> (i32, i32) {
    match p.loc().mode {
        1 => {
            let padding = match prefs.desktop {
                desktop::Desktop::MacOS => 50,
                desktop::Desktop::Linux => 66,
                desktop::Desktop::Windows => 76,
            };
            (
                prefs.zoom + padding + (prefs.lines - 1) * (prefs.font * 3 / 2),
                (p.width / (prefs.zoom + 54)).max(1),
            )
        }
        3 => (120, 1),
        _ => (prefs.row, 1),
    }
}
fn window_range(p: &Pane, prefs: &Prefs) -> std::ops::Range<i32> {
    let (unit, cols) = geometry(p, prefs);
    let viewport = if p.loc().mode == 3 { p.width } else { p.height };
    let len = p.rows.len() as i32;
    let first = ((p.loc().scroll / unit - 2).max(0) * cols).min(len);
    first..(first + (viewport / unit + 6) * cols).min(len)
}
fn rows(a: &App, i: usize) -> AnyView {
    let p = &a.panes[i];
    let l = p.loc();
    let (h, cols) = geometry(p, &a.prefs);
    if i == 1 && !a.prefs.split {
        return ().into_any();
    }
    if p.rows.is_empty() {
        return view!{<div class="empty">{icon("folder-open")}<p>{a.tr(if p.busy{"Завантаження…|Loading…"}else if !l.text.is_empty(){"Збігів немає|No matches"}else{"У цій папці поки немає файлів|No files here yet"}).to_owned()}</p>
 {if !l.text.is_empty(){commands(a,&["clear"])}else if !p.busy&&!l.path.starts_with('@'){commands(a,&["mkdir"])}else{().into_any()}}</div>}.into_any();
    }
    let range = window_range(p, &a.prefs);
    let first = range.start;
    let len = p.rows.len() as i32;
    let end = range.end;
    let mut pending = Vec::new();
    let mut visible = HashSet::new();
    let entries=(first..end).map(|idx|{
 let e=&p.rows[idx as usize];let selected=l.selected.contains(&e.path);
 if a.prefs.thumbs&&matches!(l.mode,1|3)&&!e.dir&&matches!(e.ext.as_str(),"png"|"webp"|"jpg"|"jpeg"|"gif")&&e.local(){
    let key=format!("{}{}",e.path,e.version);
    if !a.thumbs.contains_key(&key)&&!a.loading.contains(&key)&&pending.len()<a.tuning.workers{pending.push(e.clone())}
    visible.insert(key);
 }
 let cut=a.cut.contains(&e.path);
 let name=&e.name;let (base,ext)=if !e.dir&&name.rfind('.').is_some_and(|x|x>0){name.split_at(name.rfind('.').unwrap())}else{(name.as_str(),"")};
 view!{<div class="item" id=format!("r{i}-{idx}") data-row=idx data-pane=i data-folder=e.dir.to_string() role="option" aria-setsize=len aria-posinset={idx+1} aria-label=format!("{}, {}{}",e.name,if e.dir{a.tr("Папка|Folder")}else{&e.ext},e.size.map(|s|format!(", {}",a.bytes(Some(s)))).unwrap_or_default()) aria-selected=selected.to_string() class:selected=selected class:cut=cut class:cursor=l.cursor==e.path title=e.path.clone()>
 {graphic(a,e)}
 <div class="filename"><div><span>{base.to_owned()}</span><span>{ext.to_owned()}</span></div>
 {(l.scope!=0||l.path.starts_with('@')).then(||view!{<small>{parent(&e.path)}</small>})}</div>
 {cut.then(||icon("scissors"))}
 {(l.mode==2&&e.dir).then(||icon("chevron-right"))}
 {(l.mode==0).then(||view!{<span class="date">{e.modified.clone()}</span><span class="type">{if e.dir{a.tr("Папка|Folder").to_string()}else{e.ext.to_uppercase()}}</span><span class="size">{a.bytes(e.size)}{match e.cloud_state(){"online-only"=>format!(" · {}",a.tr("Хмара|Cloud")),"pinned"=>format!(" · {}",a.tr("Локально|Pinned")),_=>String::new()}}</span><span class="tags">{smart::tag_badges(a,&e.tags)}</span>})}
 </div>}
 }).collect_view();
    if !pending.is_empty() || a.visible_thumbs[i] != visible {
        let revision = p.id;
        later(move || thumbnails(i, revision, visible, pending))
    }
    let (sheet, slice) = if l.mode == 3 {
        (
            format!("width:{}px;--unit:{h}px", len * h),
            format!("left:{}px", first * h),
        )
    } else {
        (
            format!(
                "height:{}px;--cols:{cols};--unit:{h}px",
                ((len + cols - 1) / cols) * h
            ),
            format!("top:{}px", first / cols * h),
        )
    };
    view!{<div class="sheet" data-total=len data-cols=cols data-unit=h data-revision=p.id style=sheet><div class="slice" style=slice>{entries}</div></div>}.into_any()
}
fn zoom_controls(a: &App) -> AnyView {
    view!{
        <div class="zoom-controls" role="group" aria-label=a.tr("Масштаб|Zoom").to_owned()>
            {toggle("fit","",a.tr("Вписати|Fit"),a.scale==0,true)}
            {btn("less","",a.tr("Зменшити|Zoom out"),false)}
            <button data-act="actual" title=a.tr("Фактичний розмір|Actual size").to_owned()>{format!("{}%",if a.scale==0 {100} else {a.scale})}</button>
            {btn("larger","",a.tr("Збільшити|Zoom in"),false)}
        </div>
    }.into_any()
}
fn gallery(a: &App, i: usize) -> AnyView {
    let p = &a.panes[i];
    let selected = p.current();
    let active = a.active == i;
    view!{
        <div class="stage">{selected.map(|e|if active{media(a,e)}else{graphic(a,e)}).unwrap_or_else(||view!{<div class="gallery-hint">{icon("gallery-horizontal-end")}{a.tr("Виберіть файл для перегляду|Select a file to preview").to_owned()}</div>}.into_any())}</div>
        {(!p.rows.is_empty() && active).then(|| view!{
            <div class="film-controls">
                <button data-act="gallery-prev" aria-label=a.tr("Попередній файл|Previous file").to_owned() disabled=p.current_index().unwrap_or(0)==0>{icon("arrow-left")}</button>
                <span>{format!("{} / {}",p.current_index().map_or(0, |ix|ix+1), p.rows.len())}</span>
                <button data-act="gallery-next" aria-label=a.tr("Наступний файл|Next file").to_owned() disabled=p.current_index().is_some_and(|ix|ix+1==p.rows.len())>{icon("arrow-right")}</button>
                <strong>{selected.map(|e|e.name.clone()).unwrap_or_default()}</strong>
                {a.preview.0.starts_with("data:").then(||zoom_controls(a))}
            </div>
        })}
    }.into_any()
}
fn thumbnails(i: usize, revision: u32, visible: HashSet<String>, items: Vec<Entry>) {
    if read(|a| a.panes[i].id != revision) {
        return;
    }
    edit(|a| a.visible_thumbs[i] = visible);
    for e in items {
        let key = format!("{}{}", e.path, e.version);
        if !edit(|a| {
            a.loading.len() < a.tuning.workers
                && !a.thumbs.contains_key(&key)
                && a.loading.insert(key.clone())
        }) {
            continue;
        }
        spawn_local(async move {
            let bound = read(|a| a.tuning.thumbnail_px);
            let result = call::<(String, String)>(Request::Preview(e.path, e.version, bound)).await;
            edit(|a| {
                a.loading.remove(&key);
                let src = result.map(|(src, _)| src).unwrap_or_default();
                a.thumb_bytes += src.len();
                a.thumb_order.push_back(key.clone());
                a.thumbs.insert(key, src);
                // A visible thumbnail must not evict another visible one and trigger a reload loop.
                for _ in 0..a.thumb_order.len() {
                    if a.thumbs.len() <= a.tuning.cache_entries
                        && a.thumb_bytes <= a.tuning.cache_mib << 20
                    {
                        break;
                    }
                    let oldest = a.thumb_order.pop_front().unwrap();
                    if a.visible_thumbs[0].contains(&oldest)
                        || (a.prefs.split && a.visible_thumbs[1].contains(&oldest))
                    {
                        a.thumb_order.push_back(oldest);
                    } else if let Some(data) = a.thumbs.remove(&oldest) {
                        a.thumb_bytes -= data.len();
                    }
                }
            });
            SCROLL.with(|s| {
                s[i].update(|x| *x += 1);
                if read(|a| a.prefs.split) {
                    s[1 - i].update(|x| *x += 1);
                }
            });
        })
    }
}
fn pane(i: usize) -> AnyView {
    view!{<section class=move||{track();read(|a|format!("pane mode{} {} {}",a.panes[i].loc().mode,if a.active==i{"active"}else{""},if a.panes[i].busy{"busy"}else{""}))} data-pane=i>
 {move||{track();read(|a|{let p=&a.panes[i];let l=p.loc();if l.mode==3 {track_preview();} view!{
 {a.prefs.split.then(||view!{<button data-act=format!("activate:{i}") title=l.path.clone()>{if l.text.is_empty(){folder_icon(a,&l.path)}else{icon("search")}}<span>{if l.text.is_empty(){l.path.clone()}else{format!("{}  ·  {}",l.text,a.name(&l.path))}}</span></button>})}
 {(l.mode==0).then(||view!{<div class="headers">{["Назва|Name","Змінено|Modified","Тип|Type","Розмір|Size","Теги|Tags"].iter().enumerate().map(|(j,s)|view!{<button class=["name","date","type","size","tags"][j] data-act=format!("sortby:{}",j+1)>{a.tr(s).to_string()}{if (l.sort>0||l.text.is_empty())&&l.sort.max(1)==j as u8+1{if l.rev{" ↓"}else{" ↑"}}else{""}}</button>}).collect_view()}</div>})}
 {(l.mode==3).then(||gallery(a,i))}
 }})}}
 <div class="browser" id=format!("columns{i}") on:scroll=move |_|columns::layout(i)>
 {columns::levels(i)}
 <div class="miller-current" style:width=move||columns::width(i,None)>
 {columns::title(i)}
 <div class="list" role="listbox" aria-busy=move||{track();read(|a|a.panes[i].busy.to_string())} aria-multiselectable="true"
 aria-orientation=move||{track();read(|a|if a.panes[i].loc().mode==3{"horizontal"}else{"vertical"})}
 aria-activedescendant=move||{track();SCROLL.with(|s|s[i].track());read(|a|{let p=&a.panes[i];p.current_index().filter(|&ix|window_range(p,&a.prefs).contains(&(ix as i32))).map(|ix|format!("r{i}-{ix}"))})}
 aria-label=move||{track();read(|a|{
    let p=&a.panes[i];
    let title=if !a.prefs.split {"Файли|Files"} else if i==0 {"Ліва панель|Left pane"} else {"Права панель|Right pane"};
    let active=if a.prefs.split && a.active==i {a.tr(", активна|, active")} else {""};
    format!("{}{active}, {}",a.tr(title),a.name(&p.loc().path))
 })} id=format!("list{i}") tabindex="0" on:scroll=move |_|measure(i)>
 {move||{track();SCROLL.with(|s|s[i].track());read(|a|rows(a,i))}}</div>
 {columns::handle(i,None)}
 </div></div>
 </section>}.into_any()
}
fn searchbar(a: &App) -> AnyView {
    let l = a.loc();
    if l.text.is_empty() && l.scope == 0 {
        return ().into_any();
    }
    view!{<div class="filters">
 {["Ця папка|Here","З підпапками|Recursive","Індекс|Index"].iter().enumerate().map(|(i,s)|toggle(&format!("scope:{i}"),"",a.tr(s),l.scope==i as u8,true)).collect_view()}
 {a.pane().filters.iter().enumerate().map(|(j,s)|btn(&format!("chip:{j}"),"x",s,true)).collect_view()}
 {bar(a,&["save","help"])}</div>}.into_any()
}
#[component]
pub fn Root() -> impl IntoView {
    window_event_listener(leptos::ev::keydown, keyboard);
    window_event_listener(leptos::ev::resize, move |_| {
        if read(|a| a.menu_at.is_some()) {
            close_modal();
        }
        measure(0);
        measure(1)
    });
    view! {
    <main lang=move||{track();read(|a|if a.prefs.en{"en"}else{"uk"})} class=move||{track();read(|a|format!("theme{} {} {} {} {} {}",a.prefs.theme,if a.prefs.side{"side"}else{""},if a.prefs.split{"split"}else{""},if a.prefs.motion{""}else{"still"},if a.prefs.info{"info"}else{""},if a.private_session{"private-session"}else{""}))}
    data-icons=move||{track();read(|a|a.prefs.icon_set.id())}
    data-desktop=move||{track();read(|a|a.prefs.desktop.id())}
    style=move||{track();read(|a|a.prefs.css())} on:mousemove=resize_move on:mousedown=start_drag on:mouseup=end_drag on:wheel=wheel on:click=click on:contextmenu=context on:auxclick=middle on:change=option_change>
    <div id="wallpaper" aria-hidden="true"></div>
    <aside>{move||{track();read(sidebar)}}<div class="handle" data-resize="left" tabindex="0" role="separator" aria-label=move||{track();read(|a|a.tr("Ширина бічної панелі|Sidebar width").to_owned())} aria-valuemin="184" aria-valuemax="340" aria-valuenow=move||{track();read(|a|a.prefs.left)} aria-orientation="vertical" on:dblclick=move |_|{change(|a|a.prefs.left=228);persist()}></div></aside>
    <article>
    <header>{move||{track();read(tabs)}}</header>
    <nav class:search-first=move||{track();read(|a|a.prefs.panels.search_left)}>{move||{track();read(|a|view!{
        {(!a.prefs.side).then(||view!{{desktop::traffic(a)}{bar(a,&["side"])}})}
        {navigation(a)}{address::view_bar(a)}
        {(a.prefs.desktop!=desktop::Desktop::Windows).then(||view!{<div class="desktop-actions">{view_controls(a)}</div>})}
    })}}
    <div class="search">{icon("search")}<input id="search" autocomplete="off" aria-label=move||{track();read(|a|a.tr("Пошук|Search").to_owned())} placeholder=move||{track();read(|a|format!("{}   {}",a.tr("Пошук|Search"),COMMANDS.iter().find(|c|c.0=="search").map_or("",|c|key_for(a,c))))} on:input=move |_|search_input()/>{move||{track();read(|a|(!a.loc().text.is_empty()).then(||bar(a,&["clear"])))}}{move||{track();read(|a|bar(a,&["content"]))}}</div>
    {move||{track();read(|a|{
        let item=a.pane().current();
        view!{
        <span hidden id="tool-context" data-path=a.loc().path.clone() data-file=item.map(|e|e.path.clone()).unwrap_or_default()
          data-dir=item.is_some_and(|e|e.dir).to_string() data-en=a.prefs.en.to_string() data-private=a.prefs.private.to_string()
          data-binary=a.prefs.binary.to_string() data-rev=a.pane().id.to_string() data-other=if a.prefs.split{a.panes[1-a.active].loc().path.clone()}else{String::new()} data-running=a.running.to_string()></span>
        {bar(a,&["info"])}
    }})}}</nav>
    {move||{track();read(searchbar)}}
    <div class="area"><div class="center">
    <div class="heading">{move||{track();read(heading)}}</div>
    <div class="panes">{pane(0)}{pane(1)}</div>
    </div>
    {move||{track();read(|a|{if a.modal=="plan"{view!{<div class="right planner">{plan_view(a)}</div>}.into_any()}else if a.prefs.info{track_preview();view!{<div class="right"><div class="handle" data-resize="right" tabindex="0" role="separator" aria-label=a.tr("Ширина інспектора|Inspector width").to_owned() aria-valuemin="260" aria-valuemax="440" aria-valuenow=a.prefs.right aria-orientation="vertical" on:dblclick=move |_|{change(|a|a.prefs.right=308);persist()}></div><div class="line inspector-title"><strong>{a.tr("Відомості|Details").to_owned()}</strong><div class="grow"></div>{(a.loc().selected.len()==1).then(||bar(a,&["quick"]))}{btn("info","x",a.tr("Закрити інспектор|Close inspector"),false)}</div>{inspector(a)}</div>}.into_any()}else{().into_any()}})}}
    </div>
    {move||{track();read(|a|(!a.message.is_empty()).then(||view!{<div class="error" role="alert">{icon("circle-alert")}<span>{a.diagnostic(&a.message)}</span>{bar(a,&["refresh","dismiss"])}</div>}))}}
    {move||{track();read(|a|(a.waiting>0 && !a.running).then(||view!{<div class="waiting">{icon("history")}<span>{format!("{} · {}",a.tr("Незавершені копіювання|Unfinished transfers"),a.waiting)}</span><button data-act="queue-tool">{a.tr("Відкрити чергу|Open queue").to_owned()}{icon("arrow-right")}</button></div>}))}}
    <div id="disk-alerts"></div>
    <footer>{move||{track();read(|a|{
    let p=a.pane();let count=p.loc().selected.len();
    view!{<span role="status" title=a.status.clone()>{if a.running{a.status.clone()}else if p.busy{a.tr(if p.loc().text.starts_with("content:"){"Пошук у вмісті файлів…|Searching file contents…"}else{"Завантаження…|Loading…"}).to_string()}else if count>0{format!("{count} / {}{}",p.rows.len(),p.selection.size.map(|size|format!("  ·  {}",a.bytes(Some(size)))).unwrap_or_default())}else{format!("{} {}  {}",p.rows.len(),a.tr("елем. |items"),a.status)}}</span>
    {(p.omitted>0).then(||format!(" · {} {}",p.omitted,a.tr("пропущено|skipped")))}
    <div class="grow"></div>
    {(p.busy&&!p.loc().text.is_empty()).then(||btn("clear","x",a.tr("Припинити пошук|Cancel search"),true))}
    {a.prefs.split.then(||bar(a,&["switchpane"]))}
    {(p.loc().mode==1).then(||view!{<input aria-label=a.tr("Розмір мініатюр|Thumbnail size").to_owned() data-option="zoom" type="range" min="40" max="160" value=a.prefs.zoom/>})}
    {(a.running && a.transfer_active).then(||btn("pausetransfer","",a.tr(if a.paused{"Продовжити|Resume"}else{"Пауза|Pause"}),true))}
    {a.running.then(||commands(a,&["stop"]))}
    {a.prefs.panels.groups[2].iter().map(|id|match id.as_str(){
       "queue-tool"=>view!{<button id="queue-tool" hidden=a.prefs.panels.hidden(id) title=a.tr("Черга копіювання|Copy queue").to_owned()>{icon("copy")}{a.tr("Черга|Queue").to_owned()}</button>}.into_any(),
       "journal" if !a.prefs.panels.hidden(id)=>bar(a,&["journal"]),
       "shelf" if !a.prefs.panels.hidden(id)=>btn("shelf","inbox",&format!("{}  {}",a.tr("Полиця|Shelf"),a.shelf.len()),true),
       _=>().into_any()
    }).collect_view()}}
    })}}</footer>
    </article>
    <input hidden id="tool-go" on:change=move |_|{let path=input("tool-go").value();if path.is_empty(){refresh()}else{go(&path)}}/>
    <input hidden id="file-gesture" on:change=move |_|gestures::receive()/>
    <input hidden id="compare-plan" on:change=move |_|tools::decisions()/>
    <input hidden id="refresh-queue" on:change=move |_|tools::queue_status()/>
    <dialog id="workbench" aria-label=move||{track();read(|a|a.tr("Інструменти|Tools").to_owned())}></dialog>
    <input hidden id="tool-selection" on:input=move |_|{input("tool-selection").set_value(&read(|a|serde_json::to_string(&a.pane().chosen().iter().map(|e|&e.path).collect::<Vec<_>>()).unwrap()))}/>
    <button hidden id="batch-rename"></button>
    <dialog id="dialog" aria-label=move||{track();read(|a|{let title=COMMANDS.iter().find(|c|c.0==a.modal).map(|c|c.1).unwrap_or(match a.modal.as_str(){"context"=>"Дії з файлами|File actions","report"=>"Результат|Report","quick"=>"Перегляд|Preview","tabmenu"=>"Вкладки|Tabs",_=>"Viter Files"}); a.tr(title).to_owned()})} on:cancel=move |e:web_sys::Event|{e.prevent_default();close_modal()}>
    {move||{track();read(dialog_content)}}
    </dialog>
    </main>}
}

pub const PLAN_PAGE: usize = 64;
fn plan_view(a: &App) -> AnyView {
    let p = &a.plan;
    let n = p.steps.len().saturating_sub(a.excluded.len());
    let start = a.plan_start;
    let len = if p.action == "zip" {
        a.work.len()
    } else {
        p.steps.len()
    };
    let end = (start + PLAN_PAGE).min(len);
    let blocked = a.planning
        || n == 0
        || p.steps
            .iter()
            .enumerate()
            .any(|(i, s)| !a.excluded.contains(&i) && !s.error.is_empty());
    let verb = a.tr(match p.action.as_str() {
        "move" => "Перемістити|Move",
        "delete" => "До кошика Viter|Move to Viter Trash",
        "undo" => "Скасувати зміни|Undo changes",
        "copy" => "Копіювати|Copy",
        "rename" => "Перейменувати|Rename",
        "extract" => "Розпакувати|Extract",
        _ => "Створити|Create",
    });
    view!{
 <div class="line"><h2>{if a.rule>0&&matches!(p.action.as_str(),"move"|"copy"){a.tr("Розкласти|Organize").to_owned()}else{verb.to_owned()}}</h2><div class="grow"></div>{btn("cancel","x",a.tr("Закрити|Close"),false)}</div>
 {matches!(p.action.as_str(),"move"|"copy").then(||view!{
 <div class="line"><input id="destination" aria-label=a.tr("Шлях призначення|Destination").to_owned() value=a.draft_root.as_ref().unwrap_or(&a.dest).clone() on:input=move|ev|edit(|a|a.draft_root=Some(event_target_value(&ev)))/>{btn("destination","check",a.tr("Оновити план|Update plan"),false)}</div>
 <div class="group">{["Разом|Flat","Тип|Type","Місяць|Month","Тег|Tag"].iter().enumerate().map(|(i,s)|toggle(&format!("rule:{i}"),"",a.tr(s),a.rule==i,true)).collect_view()}
 {btn("method","",a.tr(if p.action=="move"{"Копіювати натомість|Switch to copy"}else{"Перемістити натомість|Switch to move"}),true)}</div>})}
 {matches!(p.action.as_str(),"rename"|"copy"|"move").then(||btn("updateplan","refresh-cw",a.tr("Перевірити адреси|Validate paths"),true))}
 <div class="sub">{format!("{} {} · {}",n,a.tr("елем.|items"),a.bytes(Some(p.steps.iter().enumerate().filter(|(i,_)|!a.excluded.contains(i)).filter_map(|(_,s)|s.source.size).sum())))}</div>
 {(len>PLAN_PAGE).then(||view!{<div class="line plan-pages">
 <button disabled=start==0 data-act="previous-steps" aria-label=a.tr("Попередня сторінка|Previous page").to_owned()>{icon("arrow-left")}</button>
 <span>{format!("{}–{} / {}",start+1,end,len)}</span>
 <button disabled=end==len data-act="next-steps" aria-label=a.tr("Наступна сторінка|Next page").to_owned()>{icon("arrow-right")}</button>
 </div>})}
 {(p.action=="zip").then(||view!{<div class="archive-inputs">{a.work.iter().skip(start).take(PLAN_PAGE).map(|e|view!{<small title=e.path.clone()>{e.path.clone()}</small>}).collect_view()}</div>})}
 {(p.action=="delete").then(||view!{<div class="trash-note">{a.tr("Файли перемістяться до прихованої папки .Viter Trash поруч з оригіналами. Повернути їх можна командою «Скасувати останню операцію».|Files move to a hidden .Viter Trash folder beside the originals. Use Undo last operation to restore them.").to_owned()}</div>})}
 {let count=p.steps.iter().filter(|s|s.conflict&&s.error.is_empty()).count();
 (count>0).then(||view!{<button class="compare-plan" disabled=a.planning data-act="compareplan">{icon("files")}{format!("{} · {count}",a.tr("Порівняти конфлікти|Compare conflicts"))}{icon("arrow-right")}</button>})}
 <div class="steps">{p.steps.iter().enumerate().skip(if p.action=="zip"{0}else{start}).take(PLAN_PAGE).map(|(i,s)|view!{
 <div class="step"><input type="checkbox" aria-label=s.source.name.clone() checked=!a.excluded.contains(&i) data-act=format!("exclude:{i}")/><div><b title=s.source.path.clone()>{s.source.name.clone()}</b><small>{format!("→ {}",s.dest)}</small>
 {matches!(p.action.as_str(),"rename"|"copy"|"move").then(||view!{<details><summary>{a.tr("Змінити адресу|Edit destination").to_owned()}</summary><input aria-label=a.tr("Шлях призначення|Destination").to_owned() id=format!("out{i}") value=a.draft_paths.get(&i).unwrap_or(&s.dest).clone() on:input=move|ev|edit(|a|{let v=event_target_value(&ev);if v==a.plan.steps[i].dest{a.draft_paths.remove(&i);}else{a.draft_paths.insert(i,v);}})/></details>})}
 {(p.action=="rename"&&!s.source.dir&&s.dest.rsplit_once('.').map_or("",|x|x.1).to_lowercase()!=s.source.ext).then(||view!{<em>{a.tr("Зміниться розширення|Extension will change").to_owned()}</em>})}{s.conflict.then(||view!{<strong>{a.tr(if a.excluded.contains(&i){"Пропустити|Skip"}else{"Зберегти обидва|Keep both"}).to_owned()}</strong>})}<em>{a.diagnostic(&s.error)}</em></div></div>}).collect_view()}</div>
 <button disabled=blocked class="primary" data-act="execute">{format!("{verb} · {n}")}</button>
 }.into_any()
}
fn context_menu(a: &App) -> AnyView {
    let count = a.loc().selected.len();
    let mut groups: Vec<Vec<&str>> = Vec::new();
    if count == 0 {
        if !a.loc().path.starts_with('@') {
            groups.push(vec!["mkdir", "file", "paste"]);
            groups.push(vec!["pin", "remember", "foldercolor", "compare"]);
        }
        groups.push(vec!["refresh", "sort", "undo", "settings", "palette"]);
    } else {
        if count == 1 {
            groups.push(vec!["open", "openwith", "quick"]);
        } else {
            groups.push(vec!["quick", "organize", "duplicates"]);
        }
        groups.push(vec!["copy", "cut", "copyPath", "rename", "duplicate"]);
        let mut manage = vec!["collect", "tags", "zip"];
        if color_target(a).is_some() {
            manage.push("foldercolor");
        }
        if count == 1 && a.pane().current().is_some_and(|e| !e.dir && e.ext == "zip") {
            manage.push("extract")
        }
        groups.push(manage);
        if a.prefs.split {
            groups.push(vec!["othercopy", "othermove"])
        }
        if count == 1 {
            groups.push(vec!["reveal", "props", "shellmenu"])
        } else {
            groups.push(vec!["shellmenu"])
        }
        groups.push(vec!["recycle", "delete"]);
    }
    view!{<div class="menu">{groups.into_iter().map(|items|view!{
        <div class="context-group">{items.into_iter().filter_map(|id|COMMANDS.iter().find(|c|c.0==id)).map(|c|view!{
            <button class="cmd" data-act=c.0>{icon(c.2)}{label(a,c.0)}<kbd>{key_for(a,c).to_string()}</kbd></button>
        }).collect_view()}</div>
    }).collect_view()}</div>}.into_any()
}
fn dialog_content(a: &App) -> AnyView {
    let m = a.modal.as_str();
    if m == "welcome" {
        return desktop::welcome(a);
    }
    let title = match m {
        "quick" => {
            track_preview();
            format!(
                "{}   ·   {} / {}",
                a.quick[a.position].name,
                a.position + 1,
                a.quick.len()
            )
        }
        "updates" => a.tr("Оновлення Viter Files|Viter Files updates").into(),
        "report" => a.tr("Результат|Result").into(),
        "tabmenu" => a.tr("Вкладка|Tab").into(),
        "imported" => a.tr("Профіль застосовано|Profile applied").into(),
        "shortcut" => a.tr("Комбінація клавіш|Shortcut").into(),
        _ => label(a, m),
    };
    let body=match m{
 ""|"plan"=>().into_any(),
 "context"=>context_menu(a),
 "openwith"=>{
 let folder=a.pane().rows.iter().any(|e| e.path==a.form && e.dir);
 view!{
 <p title=a.form.clone() style="overflow-wrap:anywhere">{a.form.clone()}</p>
 <div class="menu">
 <button class="cmd" data-act="chooseapp:system">{icon(if folder{"folder-open"}else{"layout-grid"})}{a.tr(if folder{"Провідник Windows|File Explorer"}else{"Вибрати програму у Windows…|Choose an app in Windows…"}).to_owned()}</button>
 {a.code_available.unwrap_or(false).then(||view!{<button class="cmd" data-act="chooseapp:code">{icon("file-code")}"Visual Studio Code"</button>})}
 <button class="cmd" data-act="chooseapp:browse">{icon("external-link")}{a.tr("Знайти програму на ПК (.exe)…|Browse this PC (.exe)…").to_owned()}</button>
 </div>
 }.into_any()
 },
 "quick"=>view!{<div class="stage">{media(a,&a.quick[a.position])}</div>
 {a.exif.as_ref().map(|info|view!{<dl class="quick-exif">{smart::exif_rows(a,info)}</dl>})}
 <div class="group">{btn("prevfile","arrow-left",a.tr("Назад|Previous"),false)}{commands(a,&["open","reveal"])}
 {(a.quick[a.position].ext=="pdf"&&!a.preview.0.is_empty()).then(||view!{<button disabled=a.pdf_page==0 data-act="pdfprev">"‹"</button>{a.preview.1.clone()}<button disabled=a.preview.1.split_whitespace().last().and_then(|s|s.parse::<u32>().ok()).is_none_or(|n|a.pdf_page+1>=n) data-act="pdfnext">"›"</button>})}
 {a.preview.0.starts_with("data:").then(||zoom_controls(a))}
 {btn("nextfile","arrow-right",a.tr("Далі|Next"),false)}</div>}.into_any(),
 "report"=>view!{<pre>{a.form.clone()}</pre>}.into_any(),
 "import"=>import_view(a),
 "imported"=>view!{
    <p role="status">{a.tr("Зміни збережено. Ви можете повернути попередні налаштування.|Changes saved. You can restore the previous settings.").to_owned()}</p>
    <div class="group">
       {btn("undo-import","history",a.tr("Скасувати імпорт|Undo import"),true)}
       <div class="grow"></div>
       <button class="primary" id="profile-done" data-act="cancel">{a.tr("Готово|Done").to_owned()}</button>
    </div>
 }.into_any(),
 "panels"=>panels(a),
 "foldercolor"=>choose_color(a),
 "background"=>appearance::background(a),
 "updates"=>updates::panel(a),
 "settings"=>settings(a),
 "content"=>tools::search_dialog(a),
 "shortcut"=>view!{
 <strong>{label(a,&a.shortcut)}</strong>
 <input id="value" aria-label=title.clone() readonly value=a.form.clone() placeholder=a.tr("Без комбінації|Unassigned").to_owned()/>
 <small>{a.tr("Натисніть потрібні клавіші. Backspace прибирає комбінацію, Enter зберігає.|Press the desired keys. Backspace clears the shortcut, Enter saves.").to_owned()}</small>
 <div id="key-warning" role="alert"></div>
 <div class="line">{btn("default-key","refresh-cw",a.tr("Стандартна|Default"),true)}<div class="grow"></div><button id="apply" class="primary" data-act="apply">{a.tr("Зберегти|Save").to_owned()}</button></div>
 }.into_any(),
 "sort"=>view!{<div class="menu">{["Релевантність|Relevance","Назва|Name","Змінено|Modified","Тип|Type","Розмір|Size","Теги|Tags","Папка|Folder"].iter().enumerate().map(|(i,s)|toggle(&format!("sortby:{i}"),"",a.tr(s),a.loc().sort==i as u8,true)).collect_view()}</div>}.into_any(),
 "shelf"=>view!{
 {(a.private_session||a.prefs.private).then(||view!{<small class="wb-hint">{a.tr("У приватному режимі полиця діє лише до закриття вікна.|In private mode the shelf lasts only until the window closes.").to_owned()}</small>})}
 {a.shelf.iter().enumerate().map(|(i,e)|view!{<div class="line">{graphic(a,e)}<span>{e.path.clone()}</span>{btn(&format!("remove:{i}"),"x",a.tr("Прибрати|Remove"),false)}</div>}).collect_view()}
 {if a.shelf.is_empty(){view!{<p>{a.tr("Виберіть файли та натисніть Ctrl+Shift+P|Select files and press Ctrl+Shift+P").to_owned()}</p>}.into_any()}else{view!{<div class="group">{commands(a,&["shelfcopy","shelfmove","shelfzip","shelfclear"])}</div>}.into_any()}}}.into_any(),
 "tagmanager"=>smart::tag_manager_modal(a),
 "index"=>smart::index_modal(a),
 "remote"=>hub::remote_modal(a),
 "semantic"=>hub::semantic_modal(a),
 "ocr"=>hub::ocr_modal(a),
 "folderchat"=>hub::chat_modal(a),
 "more"|"palette"|"tabmenu"|"keys"=>{
 let mut ids=vec!["content","mkdir","file","paste","pin","save","remember","forgetview","saveworkspace","loadworkspace","compare","undo","journal","settings","palette"];
 if !a.loc().selected.is_empty(){ids.splice(0..0,["delete","open","quick","copy","cut","copyPath","collect","rename","tags","duplicate","zip","props","reveal"]);if a.loc().selected.len()>1{ids.extend(["organize","duplicates"])}
 if a.loc().selected.len()==1{ids.insert(1,"openwith")}
 if a.prefs.split{ids.extend(["othercopy","othermove"])}
 if a.pane().current().is_some_and(|e|e.ext=="zip"){ids.push("extract")}}
 if m=="tabmenu"{ids=vec!["newtab","tabpin","tableft","tabright","close","reopen"]}
 if m=="palette"||m=="keys"{ids=COMMANDS.iter().filter(|c|!["dismiss","stop","restore","shelfcopy","shelfmove","shelfclear","shelfzip","reset"].contains(&c.0)&&(m=="keys"||(!["delete","open","openwith","quick","copy","cut","copyPath","collect","rename","tags","duplicate","zip","props","reveal","organize","duplicates","othercopy","othermove","extract"].contains(&c.0)||ids.contains(&c.0)))).map(|c|c.0).collect()}
 view!{
 {matches!(m,"palette"|"keys").then(||view!{<input id="value" placeholder=a.tr("Команда або комбінація клавіш…|Command or shortcut…").to_owned() on:input=move |_|tools::filter_commands()/>
 <small id="no-commands" hidden>{a.tr("Нічого не знайдено|No matching commands").to_owned()}</small>})}
 <div class="menu">{ids.iter().filter_map(|id|COMMANDS.iter().find(|c|c.0==*id)).map(|c|view!{<button class="cmd" data-keywords=format!("{} {}",c.0,c.1) data-act=if m=="keys"{format!("shortcut:{}",c.0)}else{c.0.to_string()}>{icon(c.2)}{a.tr(c.1).to_owned()}<kbd>{key_for(a,c).to_string()}</kbd></button>}).collect_view()}</div>}.into_any()
 },
 "export"=>export_view(a),
 _=>view!{<form on:submit=move|e|e.prevent_default()>
 <input id="value" autocomplete="off" aria-label=title.clone() value=a.form.clone()/>
 <p>{a.tr(match m{"index"=>"Лише назви й метадані в цій папці та підпапках. Оновлення вручну.|Names and metadata in this folder and subfolders. Refresh manually.","tags"=>"Теги через кому. Замінює поточні.|Comma separated. Replaces existing tags.","rename"=>"{name}_{date:yyyy-MM-dd}_{n:003}.{ext}","import"=>"JSON","shortcut"=>"Ctrl+Shift+…",_=>""}).to_owned()}</p>
 <button type="button" id="apply" class="primary" data-act="apply">{a.tr("Далі|Continue").to_owned()}</button>
 {(m=="tags").then(||btn("tagmanager","tags",a.tr("Кольори й об’єднання…|Colors & merge…"),true))}
 </form>}.into_any()
 };
    view!{<div class=format!("modal {m}")><div class="line top"><h2>{title}</h2><div class="grow"></div>{btn("cancel","x",a.tr("Закрити|Close"),false)}</div>{body}</div>}.into_any()
}
