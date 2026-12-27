use super::*;

#[derive(Default)]
pub struct HubState {
    // Remote SFTP/FTP/WebDAV
    pub profiles: Vec<RemoteProfile>,
    pub active_profile: Option<RemoteProfile>,
    pub remote_path: String,
    pub remote_password: String,
    pub remote_entries: Vec<RemoteEntry>,
    pub remote_busy: bool,
    pub form_name: String,
    pub form_proto: String,
    pub form_url: String,
    pub form_user: String,
    pub form_key: String,
    // Semantic search
    pub sem_query: String,
    pub sem_model: String,
    pub sem_hits: Vec<SemanticHit>,
    pub sem_status: String,
    pub sem_busy: bool,
    // Local OCR
    pub ocr_status: OcrStatus,
    pub ocr_result: Option<OcrResult>,
    pub ocr_index: bool,
    pub ocr_busy: bool,
    // Folder-context AI assistant
    pub chat_question: String,
    pub chat_model: String,
    pub chat_reply: Option<AssistantReply>,
    pub chat_busy: bool,
}

pub fn handle_action(cmd: &str, arg: &str) -> bool {
    match cmd {
        "remote" => {
            edit(|a| {
                if a.hub.form_proto.is_empty() {
                    a.hub.form_proto = "sftp".into();
                }
            });
            run(Request::RemoteProfiles, |list: Vec<RemoteProfile>| {
                change(|a| a.hub.profiles = list);
            });
            show("remote", String::new());
            true
        }
        "remote-save" => {
            let p = read(|a| RemoteProfile {
                id: String::new(),
                name: a.hub.form_name.trim().to_owned(),
                protocol: a.hub.form_proto.clone(),
                url: a.hub.form_url.trim().to_owned(),
                user: a.hub.form_user.trim().to_owned(),
                key_path: a.hub.form_key.trim().to_owned(),
            });
            run(Request::SaveRemoteProfile(p), |list: Vec<RemoteProfile>| {
                change(|a| {
                    a.hub.profiles = list;
                    a.hub.form_name.clear();
                    a.hub.form_url.clear();
                });
            });
            true
        }
        "remote-del" => {
            let id = arg.to_owned();
            run(Request::DeleteRemoteProfile(id.clone()), move |list: Vec<RemoteProfile>| {
                change(|a| {
                    a.hub.profiles = list;
                    if a.hub.active_profile.as_ref().is_some_and(|p| p.id == id) {
                        a.hub.active_profile = None;
                        a.hub.remote_entries.clear();
                    }
                });
            });
            true
        }
        "remote-connect" => {
            let found = read(|a| a.hub.profiles.iter().find(|p| p.id == arg).cloned());
            if let Some(profile) = found {
                browse_remote(profile, String::new());
            }
            true
        }
        "remote-open" => {
            let (profile, path) = read(|a| (a.hub.active_profile.clone(), arg.to_owned()));
            if let Some(p) = profile {
                browse_remote(p, path);
            }
            true
        }
        "remote-up" => {
            let (profile, path) = read(|a| {
                let parent = a
                    .hub
                    .remote_path
                    .trim_matches('/')
                    .rsplit_once('/')
                    .map(|(dir, _)| dir.to_owned())
                    .unwrap_or_default();
                (a.hub.active_profile.clone(), parent)
            });
            if let Some(p) = profile {
                browse_remote(p, path);
            }
            true
        }
        "remote-dl" => {
            let (profile, local_dir, password) = read(|a| {
                (
                    a.hub.active_profile.clone(),
                    a.loc().path.clone(),
                    a.hub.remote_password.clone(),
                )
            });
            if let Some(profile) = profile {
                let remote_path = arg.to_owned();
                change(|a| a.hub.remote_busy = true);
                run(
                    Request::RemoteDownload {
                        profile,
                        remote_path,
                        local_dir,
                        password,
                    },
                    |saved: String| {
                        change(|a| {
                            a.hub.remote_busy = false;
                            a.status = format!("↓ {saved}");
                        });
                        refresh();
                    },
                );
            }
            true
        }
        "remote-upload" => {
            let (profile, remote_dir, password, chosen) = read(|a| {
                (
                    a.hub.active_profile.clone(),
                    a.hub.remote_path.clone(),
                    a.hub.remote_password.clone(),
                    a.pane().chosen(),
                )
            });
            if let (Some(profile), Some(first)) = (profile, chosen.into_iter().find(|e| !e.dir)) {
                change(|a| a.hub.remote_busy = true);
                run(
                    Request::RemoteUpload {
                        profile: profile.clone(),
                        local_path: first.path,
                        remote_dir: remote_dir.clone(),
                        password,
                    },
                    move |rel: String| {
                        change(|a| {
                            a.hub.remote_busy = false;
                            a.status = format!("↑ {rel}");
                        });
                        browse_remote(profile, remote_dir);
                    },
                );
            }
            true
        }
        "semantic" => {
            show("semantic", String::new());
            true
        }
        "semantic-index" => {
            let (path, model) = read(|a| (a.loc().path.clone(), a.hub.sem_model.clone()));
            change(|a| {
                a.hub.sem_busy = true;
                a.hub.sem_status.clear();
            });
            run(Request::SemanticIndex { path, model }, |n: usize| {
                change(|a| {
                    a.hub.sem_busy = false;
                    a.hub.sem_status = format!("✓ {n} {}", a.tr("векторів|vectors"));
                });
            });
            true
        }
        "semantic-search" => {
            let (query, model) = read(|a| (a.hub.sem_query.clone(), a.hub.sem_model.clone()));
            if !query.trim().is_empty() {
                change(|a| a.hub.sem_busy = true);
                run(
                    Request::SemanticSearch {
                        query,
                        model,
                        limit: 50,
                    },
                    |hits: Vec<SemanticHit>| {
                        change(|a| {
                            a.hub.sem_busy = false;
                            a.hub.sem_hits = hits;
                        });
                    },
                );
            }
            true
        }
        "reveal-path" => {
            close_modal();
            let p = arg.to_owned();
            let mut l = Location::new(&parent(&p));
            l.cursor = p.clone();
            l.selected.insert(p);
            load(read(|a| a.active), Some(l), false);
            true
        }
        "ocr" => {
            run(Request::OcrStatus, |st: OcrStatus| {
                change(|a| a.hub.ocr_status = st);
            });
            edit(|a| {
                a.hub.ocr_result = None;
                a.hub.ocr_index = true;
            });
            show("ocr", String::new());
            true
        }
        "ocr-run" => {
            let (item, index) = read(|a| (a.pane().current().cloned(), a.hub.ocr_index));
            if let Some(e) = item {
                change(|a| a.hub.ocr_busy = true);
                run(
                    Request::RunOcr {
                        path: e.path,
                        index,
                    },
                    |res: OcrResult| {
                        change(|a| {
                            a.hub.ocr_busy = false;
                            a.hub.ocr_result = Some(res);
                        });
                    },
                );
            }
            true
        }
        "folderchat" => {
            show("folderchat", String::new());
            true
        }
        "chat-preset" => {
            edit(|a| a.hub.chat_question = arg.to_owned());
            send_folder_chat();
            true
        }
        "chat-send" => {
            send_folder_chat();
            true
        }
        "chat-apply" => {
            let idx = arg.parse::<usize>().unwrap_or_default();
            let act = read(|a| {
                a.hub
                    .chat_reply
                    .as_ref()
                    .and_then(|r| r.actions.get(idx).cloned())
            });
            if let Some(action) = act {
                close_modal();
                let serial = edit(|a| {
                    a.serial += 1;
                    a.work = action.entries.clone();
                    a.action = action.kind.clone();
                    a.excluded.clear();
                    a.serial
                });
                request_plan(action.kind, action.entries, action.dests, serial);
            }
            true
        }
        _ => false,
    }
}

fn browse_remote(profile: RemoteProfile, path: String) {
    let password = read(|a| a.hub.remote_password.clone());
    change(|a| {
        a.hub.active_profile = Some(profile.clone());
        a.hub.remote_path = path.clone();
        a.hub.remote_busy = true;
    });
    run(
        Request::RemoteList {
            profile,
            path,
            password,
        },
        |entries: Vec<RemoteEntry>| {
            change(|a| {
                a.hub.remote_busy = false;
                a.hub.remote_entries = entries;
            });
        },
    );
}

fn send_folder_chat() {
    let (path, question, model) = read(|a| {
        (
            a.loc().path.clone(),
            a.hub.chat_question.clone(),
            a.hub.chat_model.clone(),
        )
    });
    if question.trim().is_empty() {
        return;
    }
    change(|a| a.hub.chat_busy = true);
    run(
        Request::FolderChat {
            path,
            question,
            model,
        },
        |reply: AssistantReply| {
            change(|a| {
                a.hub.chat_busy = false;
                a.hub.chat_reply = Some(reply);
            });
        },
    );
}

pub fn remote_modal(a: &App) -> AnyView {
    let h = &a.hub;
    view! {
        <div class="smart-modal">
            <div class="hub-grid">
                <input placeholder=a.tr("Назва (напр. Prod SFTP)|Name (e.g. Prod SFTP)").to_owned()
                    value=h.form_name.clone()
                    on:input=move |ev| edit(|a| a.hub.form_name = event_target_value(&ev))/>
                <select on:change=move |ev| edit(|a| a.hub.form_proto = event_target_value(&ev))>
                    {["sftp", "ftp", "ftps", "webdav"].into_iter().map(|p| view!{
                        <option value=p selected=h.form_proto == p>{p.to_uppercase()}</option>
                    }).collect_view()}
                </select>
                <input placeholder="sftp://host/path  |  https://dav/path"
                    value=h.form_url.clone()
                    on:input=move |ev| edit(|a| a.hub.form_url = event_target_value(&ev))/>
                <input placeholder=a.tr("Користувач|Username").to_owned()
                    value=h.form_user.clone()
                    on:input=move |ev| edit(|a| a.hub.form_user = event_target_value(&ev))/>
                <input type="password" placeholder=a.tr("Пароль (лише в RAM)|Password (RAM only)").to_owned()
                    value=h.remote_password.clone()
                    on:input=move |ev| edit(|a| a.hub.remote_password = event_target_value(&ev))/>
                <button type="button" class="primary" data-act="remote-save">
                    {a.tr("+ Зберегти профіль|+ Save profile").to_owned()}
                </button>
            </div>
            {(!h.profiles.is_empty()).then(|| view!{
                <div class="hub-profiles">
                    {h.profiles.iter().map(|p| {
                        let id = p.id.clone();
                        let id_del = p.id.clone();
                        view! {
                            <div class="line hub-profile-row">
                                <b>{format!("{} · {}", p.protocol.to_uppercase(), p.name)}</b>
                                <small>{p.url.clone()}</small>
                                <div class="grow"></div>
                                <button type="button" data-act=format!("remote-connect:{id}")>{a.tr("Відкрити|Connect").to_owned()}</button>
                                <button type="button" data-act=format!("remote-del:{id_del}")>"×"</button>
                            </div>
                        }
                    }).collect_view()}
                </div>
            })}
            {h.active_profile.as_ref().map(|p| view!{
                <div class="hub-remote-browser">
                    <div class="line">
                        <strong>{format!("{} /{}", p.name, h.remote_path.trim_matches('/'))}</strong>
                        <div class="grow"></div>
                        <button type="button" data-act="remote-up">{a.tr("Вгору|Up").to_owned()}</button>
                        <button type="button" data-act="remote-upload">{a.tr("↑ Вивантажити вибране|↑ Upload selected").to_owned()}</button>
                    </div>
                    {if h.remote_busy {
                        view!{<p>{a.tr("Підключення…|Loading…").to_owned()}</p>}.into_any()
                    } else if h.remote_entries.is_empty() {
                        view!{<p>{a.tr("Порожня папка|Empty folder").to_owned()}</p>}.into_any()
                    } else {
                        view!{
                            <div class="hub-list">
                                {h.remote_entries.iter().map(|e| {
                                    let act = if e.dir {
                                        format!("remote-open:{}", e.path)
                                    } else {
                                        format!("remote-dl:{}", e.path)
                                    };
                                    view! {
                                        <button type="button" class="hub-row" data-act=act>
                                            {icon(if e.dir { "folder" } else { "file" })}
                                            <span>{e.name.clone()}</span>
                                            <small>{e.size.map(|s| a.bytes(Some(s))).unwrap_or_default()}</small>
                                            <small>{if e.dir { String::new() } else { "↓".to_owned() }}</small>
                                        </button>
                                    }
                                }).collect_view()}
                            </div>
                        }.into_any()
                    }}
                </div>
            })}
        </div>
    }
    .into_any()
}

pub fn semantic_modal(a: &App) -> AnyView {
    let h = &a.hub;
    view! {
        <div class="smart-modal">
            <p class="wb-hint">{a.tr("Гібридний локальний пошук: ембедінги + FTS5. Вбудована модель local-ngram-v1 працює без Ollama.|Hybrid local search: embeddings + FTS5. Built-in local-ngram-v1 works without Ollama.").to_owned()}</p>
            <div class="line">
                <input class="grow" placeholder=a.tr("Наприклад: договір про оренду за весну|e.g. lease agreement from spring").to_owned()
                    value=h.sem_query.clone()
                    on:input=move |ev| edit(|a| a.hub.sem_query = event_target_value(&ev))/>
                <input style="width:150px" placeholder="local-ngram-v1"
                    value=h.sem_model.clone()
                    on:input=move |ev| edit(|a| a.hub.sem_model = event_target_value(&ev))/>
                <button type="button" class="primary" disabled=h.sem_busy data-act="semantic-search">
                    {a.tr("Знайти|Search").to_owned()}
                </button>
            </div>
            <div class="line">
                <button type="button" disabled=h.sem_busy data-act="semantic-index">
                    {a.tr("Побудувати ембедінги індексу|Build embeddings index").to_owned()}
                </button>
                <small>{h.sem_status.clone()}</small>
            </div>
            {(!h.sem_hits.is_empty()).then(|| view!{
                <div class="hub-list">
                    {h.sem_hits.iter().map(|hit| {
                        let p = hit.entry.path.clone();
                        view! {
                            <button type="button" class="hub-hit" data-act=format!("reveal-path:{p}")>
                                <div class="line">
                                    <b>{hit.entry.name.clone()}</b>
                                    <span class="hub-badge">{hit.mode.clone()}</span>
                                    <small>{format!("{:.2}", hit.score)}</small>
                                </div>
                                <small>{hit.entry.path.clone()}</small>
                                {(!hit.snippet.is_empty()).then(|| view!{<p>{hit.snippet.clone()}</p>})}
                            </button>
                        }
                    }).collect_view()}
                </div>
            })}
        </div>
    }
    .into_any()
}

pub fn ocr_modal(a: &App) -> AnyView {
    let h = &a.hub;
    let current_name = a.pane().current().map(|e| e.name.clone()).unwrap_or_default();
    view! {
        <div class="smart-modal">
            <div class="line">
                <strong>{format!("{}: {}", a.tr("Рушій|Engine"), if h.ocr_status.engine.is_empty() { "…" } else { &h.ocr_status.engine })}</strong>
                <div class="grow"></div>
                <small>{current_name}</small>
            </div>
            <label class="line consent-row">
                <input type="checkbox" checked=h.ocr_index
                    on:change=move |ev| {
                        let v = ev.target().and_then(|t| t.dyn_into::<web_sys::HtmlInputElement>().ok()).is_some_and(|i| i.checked());
                        change(|a| a.hub.ocr_index = v);
                    }/>
                <span>{a.tr("Зберегти розпізнаний текст локально в індекс пошуку (catalog.contents_fts)|Save recognized text locally to search index (catalog.contents_fts)").to_owned()}</span>
            </label>
            <button type="button" class="primary" disabled=h.ocr_busy data-act="ocr-run">
                {a.tr(if h.ocr_busy { "Розпізнавання…|Recognizing…" } else { "Розпізнати текст (OCR)|Run OCR" }).to_owned()}
            </button>
            {h.ocr_result.as_ref().map(|r| view!{
                <div class="hub-ocr-out">
                    <small>{format!("{} · {}{}", r.engine, r.path, if r.indexed { " · ✓ Indexed" } else { "" })}</small>
                    <textarea readonly>{r.text.clone()}</textarea>
                </div>
            })}
        </div>
    }
    .into_any()
}

pub fn chat_modal(a: &App) -> AnyView {
    let h = &a.hub;
    view! {
        <div class="smart-modal">
            <small class="wb-hint">{format!("{}: {}", a.tr("Контекст папки|Folder context"), a.loc().path)}</small>
            <div class="group">
                <button type="button" data-act="chat-preset:знайди всі рахунки за 2026 і підрахуй">{a.tr("Рахунки 2026|Invoices 2026").to_owned()}</button>
                <button type="button" data-act="chat-preset:згрупуй фото по датах">{a.tr("Фото по датах|Photos by date").to_owned()}</button>
                <button type="button" data-act="chat-preset:розклади по типах">{a.tr("По типах|Group by type").to_owned()}</button>
                <button type="button" data-act="chat-preset:найбільші файли">{a.tr("Найбільші файли|Largest files").to_owned()}</button>
            </div>
            <div class="line">
                <input class="grow" placeholder=a.tr("Запитайте про цю папку…|Ask about this folder…").to_owned()
                    value=h.chat_question.clone()
                    on:input=move |ev| edit(|a| a.hub.chat_question = event_target_value(&ev))/>
                <input style="width:130px" placeholder="Ollama (opt.)"
                    value=h.chat_model.clone()
                    on:input=move |ev| edit(|a| a.hub.chat_model = event_target_value(&ev))/>
                <button type="button" class="primary" disabled=h.chat_busy data-act="chat-send">
                    {a.tr("Надіслати|Ask").to_owned()}
                </button>
            </div>
            {h.chat_reply.as_ref().map(|reply| view!{
                <div class="hub-chat-reply">
                    <pre>{reply.answer.clone()}</pre>
                    <small>{format!("{} · {} {}", reply.used_model, reply.matches.len(), a.tr("збігів|matches"))}</small>
                    {(!reply.actions.is_empty()).then(|| view!{
                        <div class="group">
                            {reply.actions.iter().enumerate().map(|(i, act)| view!{
                                <button type="button" class="primary" data-act=format!("chat-apply:{i}")>
                                    {act.label.clone()}
                                </button>
                            }).collect_view()}
                        </div>
                    })}
                    {(!reply.matches.is_empty()).then(|| view!{
                        <div class="hub-list">
                            {reply.matches.iter().take(30).map(|e| view!{
                                <button type="button" class="hub-row" data-act=format!("reveal-path:{}", e.path)>
                                    {if e.dir { folder_icon(a,&e.path) } else { appearance::file_icon(a.prefs.icon_set,&e.ext,e.kind()) }}
                                    <span>{e.name.clone()}</span>
                                    <small>{a.bytes(e.size)}</small>
                                </button>
                            }).collect_view()}
                        </div>
                    })}
                </div>
            })}
        </div>
    }
    .into_any()
}
