use super::*;

pub const TAG_PALETTE: &[(&str, &str)] = &[
    ("#e05078", "Червоний|Red"),
    ("#db8221", "Помаранчевий|Orange"),
    ("#c89a00", "Жовтий|Yellow"),
    ("#119a80", "Зелений|Green"),
    ("#377bea", "Синій|Blue"),
    ("#9971ef", "Фіолетовий|Purple"),
    ("#64748b", "Сірий|Slate"),
];

pub fn fold_key(s: &str) -> String {
    s.trim().to_lowercase().replace(['’', 'ʼ', '‘'], "'")
}

pub fn save_shelf(a: &App) {
    if a.prefs.private || a.private_session {
        return;
    }
    let mut trimmed = a.shelf.clone();
    trimmed.truncate(500);
    save("@shelf", &trimmed);
}

pub fn load_tag_colors() {
    run(Request::TagColors, |list: Vec<TagInfo>| {
        change(|a| a.tag_list = list);
    });
}

pub fn load_index_status() {
    run(Request::IndexStatus, |status: IndexStatus| {
        change(|a| a.index_status = status);
    });
}

pub fn load_cache_stats() {
    run(Request::CacheStats, |stats: CacheStats| {
        change(|a| a.cache_stats = stats);
    });
}

pub fn load_integration() {
    run(Request::IntegrationStatus, |st: IntegrationStatus| {
        change(|a| a.integration = st);
    });
}

pub fn load_mtp() {
    run(Request::MtpDevices, |devices: Vec<MtpDevice>| {
        change(|a| a.mtp_devices = devices);
    });
}

pub fn load_delete_mode() {
    run(Request::Load("delete_mode".into()), |v: String| {
        change(|a| a.win_recycle = v == "recycle");
    });
}

pub fn fetch_exif(item: Option<Entry>, id: u32) {
    edit(|a| a.exif = None);
    let Some(e) = item.filter(|x| {
        !x.dir
            && x.local()
            && matches!(x.ext.as_str(), "jpg" | "jpeg" | "webp" | "png" | "tiff" | "tif")
    }) else {
        return;
    };
    spawn_local(async move {
        if let Ok(info) = call::<Option<ExifInfo>>(Request::Exif(e.path, e.version)).await
            && read(|a| a.preview_id == id)
        {
            edit(|a| a.exif = info);
            draw_preview();
        }
    });
}

pub fn tag_color<'a>(a: &'a App, raw: &str) -> Option<&'a str> {
    let key = fold_key(raw);
    a.tag_list
        .iter()
        .find(|t| fold_key(&t.name) == key && !t.color.is_empty())
        .map(|t| t.color.as_str())
}

pub fn tag_badges(a: &App, labels: &str) -> AnyView {
    let items: Vec<String> = labels
        .split(',')
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect();
    if items.is_empty() {
        return ().into_any();
    }
    items
        .into_iter()
        .map(|tag| {
            let color = tag_color(a, &tag).unwrap_or("");
            let style = if color.is_empty() {
                String::new()
            } else {
                format!("--tag-c:{color}")
            };
            let filter_arg = if tag.contains(' ') {
                format!("tagfilter:\"{tag}\"")
            } else {
                format!("tagfilter:{tag}")
            };
            view! {
                <span class="tag-pill" class:colored=!color.is_empty() style=style data-act=filter_arg title=tag.clone()>
                    {(!color.is_empty()).then(|| view!{<i class="tag-dot" aria-hidden="true"></i>})}
                    {tag.clone()}
                </span>
            }
        })
        .collect_view()
        .into_any()
}

pub fn exif_rows(a: &App, info: &ExifInfo) -> AnyView {
    let row = |k: &str, v: String| {
        (!v.is_empty()).then(|| view! {<dt>{a.tr(k).to_owned()}</dt><dd>{v}</dd>})
    };
    let settings = [
        info.f_number.map(|f| format!("f/{f:.1}")),
        (!info.exposure.is_empty()).then(|| info.exposure.clone()),
        info.iso.map(|i| format!("ISO {i}")),
        info.focal_mm.map(|m| format!("{m:.0} mm")),
    ]
    .into_iter()
    .flatten()
    .collect::<Vec<_>>()
    .join(" · ");
    let gps = info
        .gps
        .map(|(la, lo)| format!("{la:.5}, {lo:.5}"))
        .unwrap_or_default();
    view! {
        {row("Камера|Camera", info.camera.clone())}
        {row("Знято|Taken", info.taken.clone())}
        {row("Параметри|Exposure", settings)}
        {row("GPS", gps)}
    }
    .into_any()
}

pub fn tag_manager_modal(a: &App) -> AnyView {
    let merge_selected = &a.merge_selected;
    view! {
        <div class="smart-modal">
            <p class="wb-hint">{a.tr("Призначте кольори тегам або виберіть кілька тегів, щоб об’єднати їх в один.|Assign colors to tags or select multiple tags to merge them into one.").to_owned()}</p>
            {if a.tag_list.is_empty() {
                view!{<p>{a.tr("Тегів поки немає.|No tags yet.").to_owned()}</p>}.into_any()
            } else {
                view!{
                    <div class="tag-manager-list">
                        {a.tag_list.iter().map(|t| {
                            let name = t.name.clone();
                            let color = t.color.clone();
                            let checked = merge_selected.contains(&name);
                            let name_for_check = name.clone();
                            let name_for_filter = if name.contains(' ') {
                                format!("tagfilter:\"{name}\"")
                            } else {
                                format!("tagfilter:{name}")
                            };
                            view! {
                                <div class="tag-manager-row">
                                    <input type="checkbox" checked=checked aria-label=name.clone()
                                        on:change=move |_| {
                                            let n = name_for_check.clone();
                                            change(|a| {
                                                if !a.merge_selected.insert(n.clone()) {
                                                    a.merge_selected.remove(&n);
                                                }
                                            });
                                        }/>
                                    <span class="tag-pill" class:colored=!color.is_empty() style=if color.is_empty() { String::new() } else { format!("--tag-c:{color}") } data-act=name_for_filter>
                                        {(!color.is_empty()).then(|| view!{<i class="tag-dot" aria-hidden="true"></i>})}
                                        {name.clone()}
                                    </span>
                                    <small class="tag-count">{t.count.to_string()}</small>
                                    <div class="tag-swatches">
                                        {TAG_PALETTE.iter().map(|(hex, label)| {
                                            let is_on = color.eq_ignore_ascii_case(hex);
                                            let act = format!("tagcolor:{name}|{hex}");
                                            view! {
                                                <button type="button" class="tag-swatch" class:on=is_on
                                                    style:background=*hex title=a.tr(label).to_owned()
                                                    aria-label=a.tr(label).to_owned() data-act=act>
                                                    {if is_on { "✓" } else { "" }}
                                                </button>
                                            }
                                        }).collect_view()}
                                        <button type="button" class="tag-swatch clear"
                                            title=a.tr("Без кольору|Clear color").to_owned()
                                            data-act=format!("tagcolor:{name}|")>"×"</button>
                                    </div>
                                </div>
                            }
                        }).collect_view()}
                    </div>
                    <div class="tag-merge-bar">
                        <input id="merge-target" placeholder=a.tr("Нова або цільова назва тега…|Target tag name…").to_owned()
                            value=a.merge_target.clone()
                            on:input=move |ev| edit(|a| a.merge_target = event_target_value(&ev))/>
                        <button type="button" class="primary" disabled=merge_selected.is_empty()
                            data-act="mergetags">
                            {format!("{} ({})", a.tr("Об’єднати|Merge"), merge_selected.len())}
                        </button>
                    </div>
                }.into_any()
            }}
        </div>
    }
    .into_any()
}

pub fn index_modal(a: &App) -> AnyView {
    let st = &a.index_status;
    let state_text = if st.paused {
        a.tr("Пауза (приватний режим)|Paused (private mode)")
    } else if st.running {
        a.tr("Синхронізація…|Syncing…")
    } else {
        a.tr("Активний у фоні|Background active")
    };
    view! {
        <div class="smart-modal">
            <div class="line index-summary">
                <strong>{state_text.to_owned()}</strong>
                <span>{format!("{} {} · {} {} · {} EXIF",
                    st.total_files, a.tr("файлів|files"),
                    st.total_contents, a.tr("док.|docs"),
                    st.total_exif)}</span>
                <div class="grow"></div>
                {btn("indexsync", "refresh-cw", a.tr("Оновити зараз|Sync now"), true)}
            </div>
            {(!st.last_sync.is_empty()).then(|| view!{
                <small class="wb-hint">{format!("{}: {}", a.tr("Остання синхронізація|Last sync"), st.last_sync)}</small>
            })}
            {(!st.last_error.is_empty()).then(|| view!{
                <small class="wb-error-inline" role="alert">{st.last_error.clone()}</small>
            })}
            <form class="index-add" on:submit=move |e| e.prevent_default()>
                <input id="value" autocomplete="off" aria-label=a.tr("Папка|Folder").to_owned() value=a.form.clone()/>
                <label class="line consent-row">
                    <input type="checkbox" id="index-consent" checked=a.index_consent
                        on:change=move |ev| {
                            let v = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()).is_some_and(|i| i.checked());
                            change(|a| a.index_consent = v);
                        }/>
                    <span>{a.tr("Я погоджуюся індексувати вміст документів (текст, PDF, DOCX) локально в index.db|I consent to indexing document contents (text, PDF, DOCX) locally in index.db").to_owned()}</span>
                </label>
                <div class="line">
                    <button type="button" id="apply" class="primary" data-act="apply">
                        {a.tr("Додати / оновити папку|Add / update folder").to_owned()}
                    </button>
                    {btn("clearindex", "x", a.tr("Очистити індекс|Clear index"), true)}
                </div>
            </form>
            {(!st.roots.is_empty()).then(|| view!{
                <div class="index-roots">
                    {st.roots.iter().map(|r| {
                        let p = r.path.clone();
                        let p_toggle = p.clone();
                        let p_rm = p.clone();
                        let content = r.content;
                        view! {
                            <div class="index-root-row">
                                <div class="index-root-meta">
                                    <b title=p.clone()>{p.clone()}</b>
                                    <small>{format!("{} {} · {} {} · {}",
                                        r.files, a.tr("файлів|files"),
                                        r.contents, a.tr("док.|docs"),
                                        if r.updated_at.is_empty() { "—" } else { &r.updated_at })}</small>
                                </div>
                                <label class="line" title=a.tr("Індексація вмісту документів|Document content indexing").to_owned()>
                                    <input type="checkbox" checked=content
                                        on:change=move |_| {
                                            let path = p_toggle.clone();
                                            let next = !content;
                                            run(Request::IndexConfig { path, content: next }, |_: IndexedRoot| {
                                                load_index_status();
                                            });
                                        }/>
                                    <span>{a.tr("Вміст|Content").to_owned()}</span>
                                </label>
                                <button type="button" aria-label=a.tr("Прибрати|Remove").to_owned()
                                    data-act=format!("indexremove:{p_rm}")>"×"</button>
                            </div>
                        }
                    }).collect_view()}
                </div>
            })}
        </div>
    }
    .into_any()
}

pub fn settings_section(a: &App) -> AnyView {
    let st = &a.index_status;
    let cs = &a.cache_stats;
    let cache_size = a.bytes(Some(cs.bytes));
    view! {
        <h4>{a.tr("Індекс і кеш|Index & cache").to_owned()}</h4>
        <div class="smart-settings-card">
            <div class="line">
                <span>{format!("{} · {} {} · {} {}",
                    a.tr("Фоновий FTS5-індекс|Background FTS5 index"),
                    st.total_files, a.tr("файлів|files"),
                    st.total_contents, a.tr("док.|docs"))}</span>
                <div class="grow"></div>
                {btn("index", "folder-search", a.tr("Керувати|Manage"), true)}
            </div>
            <div class="line">
                <span>{format!("{}: {} / {} MiB ({} {})",
                    a.tr("Дисковий LRU-кеш|Disk LRU cache"),
                    cache_size, cs.limit_mib,
                    cs.entries, a.tr("мініатюр|thumbnails"))}</span>
                <div class="grow"></div>
                <select aria-label=a.tr("Ліміт кешу|Cache limit").to_owned()
                    on:change=move |ev| {
                        let mb = event_target_value(&ev).parse::<u32>().unwrap_or(96);
                        run(Request::SetCacheLimit(mb), |stats: CacheStats| {
                            change(|a| a.cache_stats = stats);
                        });
                    }>
                    {[32u32, 64, 96, 128, 256, 512, 1024].into_iter().map(|mb| view!{
                        <option value=mb.to_string() selected=cs.limit_mib == mb>{format!("{mb} MiB")}</option>
                    }).collect_view()}
                </select>
                {btn("clearcache", "trash-2", a.tr("Очистити|Clear"), true)}
            </div>
        </div>
        <h4>{a.tr("Інтеграція з Windows|Windows integration").to_owned()}</h4>
        <div class="smart-settings-card">
            <button type="button" class="option" role="switch"
                aria-checked=a.integration.default_explorer.to_string()
                data-act="toggle-default-explorer">
                {a.tr("Відкривати папки у Viter за замовчуванням (HKCU, з відкатом)|Open folders in Viter by default (HKCU, reversible)").to_owned()}
                <span class:on=a.integration.default_explorer></span>
            </button>
            <button type="button" class="option" role="switch"
                aria-checked=a.integration.win_e.to_string()
                data-act="toggle-win-e">
                {a.tr("Глобальний хоткей Win+E для Viter Files|Global Win+E hotkey for Viter Files").to_owned()}
                <span class:on=a.integration.win_e></span>
            </button>
            <button type="button" class="option" role="switch"
                aria-checked=a.win_recycle.to_string()
                data-act="toggle-win-recycle">
                {a.tr("Delete надсилає у системний Кошик Windows (IFileOperation)|Delete sends to Windows Recycle Bin (IFileOperation)").to_owned()}
                <span class:on=a.win_recycle></span>
            </button>
            <div class="line">
                <span>{format!("{} ({})", a.tr("Портативні пристрої MTP|Portable MTP devices"), a.mtp_devices.len())}</span>
                <div class="grow"></div>
                {btn("refresh-mtp", "refresh-cw", a.tr("Оновити|Refresh"), true)}
            </div>
        </div>
    }
    .into_any()
}

pub fn handle_action(cmd: &str, arg: &str) -> bool {
    match cmd {
        "privatewindow" => {
            fire(Request::PrivateWindow);
            true
        }
        "tagmanager" => {
            load_tag_colors();
            edit(|a| {
                a.merge_selected.clear();
                a.merge_target.clear();
            });
            show("tagmanager", String::new());
            true
        }
        "tagfilter" => {
            close_modal();
            let q = format!("tag:{arg}");
            input("search").set_value(&q);
            search_input();
            true
        }
        "tagcolor" => {
            if let Some((name, color)) = arg.split_once('|') {
                run(
                    Request::SetTagColor {
                        name: name.to_owned(),
                        color: color.to_owned(),
                    },
                    |list: Vec<TagInfo>| {
                        change(|a| a.tag_list = list);
                    },
                );
            }
            true
        }
        "mergetags" => {
            let (sources, target) = read(|a| {
                (
                    a.merge_selected.iter().cloned().collect::<Vec<_>>(),
                    a.merge_target.trim().to_owned(),
                )
            });
            if !sources.is_empty() && !target.is_empty() {
                run(
                    Request::MergeTags {
                        sources,
                        target,
                        color: None,
                    },
                    |resp: serde_json::Value| {
                        let tags: Vec<TagInfo> = serde_json::from_value(resp["tags"].clone())
                            .unwrap_or_default();
                        change(|a| {
                            a.tag_list = tags;
                            a.merge_selected.clear();
                            a.merge_target.clear();
                        });
                        refresh();
                    },
                );
            }
            true
        }
        "indexsync" => {
            run(Request::IndexSyncNow, |st: IndexStatus| {
                change(|a| a.index_status = st);
            });
            true
        }
        "indexremove" => {
            run(Request::IndexRemove(arg.to_owned()), |_: usize| {
                load_index_status();
            });
            true
        }
        "clearcache" => {
            run(Request::ClearCache, |_: usize| {
                load_cache_stats();
            });
            true
        }
        "toggle-default-explorer" => {
            let next = read(|a| !a.integration.default_explorer);
            run(Request::SetDefaultExplorer(next), |st: IntegrationStatus| {
                change(|a| a.integration = st);
            });
            true
        }
        "toggle-win-e" => {
            let next = read(|a| !a.integration.win_e);
            run(Request::SetWinEHotkey(next), |st: IntegrationStatus| {
                change(|a| a.integration = st);
            });
            true
        }
        "toggle-win-recycle" => {
            let next = read(|a| !a.win_recycle);
            change(|a| a.win_recycle = next);
            save("delete_mode", &(if next { "recycle" } else { "trash" }));
            true
        }
        "refresh-mtp" => {
            load_mtp();
            true
        }
        "open-mtp" => {
            fire(Request::OpenMtp(arg.to_owned()));
            true
        }
        "shellmenu" => {
            let (paths, (x, y)) = read(|a| {
                let p: Vec<String> = a.pane().chosen().into_iter().map(|e| e.path).collect();
                let pos = a.menu_at.unwrap_or((320, 240));
                (p, pos)
            });
            if !paths.is_empty() {
                fire(Request::ShellContextMenu { paths, x, y });
            }
            true
        }
        "recycle" => {
            let items = read(|a| a.pane().chosen());
            if !items.is_empty() {
                run(Request::ShellRecycle(items), |_: usize| {
                    refresh();
                });
            }
            true
        }
        "install-update" => {
            let idx = arg.parse::<usize>().unwrap_or_default();
            updates::install(idx);
            true
        }
        _ => false,
    }
}
