use super::*;

pub fn search_dialog(a: &App) -> AnyView {
    let t = |s: &str| a.tr(s).to_owned();
    let phrase = a
        .loc()
        .text
        .strip_prefix("content:\"")
        .and_then(|s| s.split_once('"'))
        .map_or_else(
            || {
                if !a.loc().text.contains(':') {
                    a.loc().text.clone()
                } else {
                    String::new()
                }
            },
            |(s, _)| s.to_string(),
        );
    let l = a.loc();
    let filters = l
        .text
        .strip_prefix("content:\"")
        .and_then(|s| s.split_once('"'))
        .map_or("", |(_, tail)| tail);
    let value = |prefix: &str| {
        filters
            .split_whitespace()
            .find_map(|s| s.strip_prefix(prefix))
            .unwrap_or("")
            .to_owned()
    };
    let size = |prefix: &str| value(prefix).trim_end_matches("MB").to_owned();
    let kind = value("ext:");
    let recursive = !l.text.starts_with("content:") || l.scope != 0;
    view!{
    <form class="content-search" on:submit=move|e|e.prevent_default()>
    <label>{t("Слово або фраза|Word or phrase")}
    <input id="value" value=phrase placeholder=t("Наприклад, номер договору|For example, contract number") required autocomplete="off" maxlength="512"/></label>
    <label>{t("Тип файлу|File type")}
      <select id="file-type">
        <option value="">{t("Усі підтримувані формати|All supported formats")}</option>
        <option value="txt" selected=kind=="txt">{t("Текст (.txt)|Text (.txt)")}</option>
        <option value="pdf" selected=kind=="pdf">"PDF"</option><option value="docx" selected=kind=="docx">"Word (.docx)"</option>
        <option value="docx,pdf" selected=kind=="docx,pdf">"PDF + Word"</option>
      </select>
    </label>
    <div class="range">
      <label>{t("Змінено з|Modified from")}<input type="date" id="date-from" value=value("modified:>=") min="1601-01-01" max="9999-12-31"/></label>
      <label>{t("До включно|Through")}<input type="date" id="date-to" value=value("modified:<=") min="1601-01-01" max="9999-12-31"/></label>
      <label>{t("Розмір від, МБ|Min size, MB")}<input id="min-size" value=size("size:>=") type="number" min="0" max="1000000" step="0.001" placeholder="0"/></label>
      <label>{t("До, МБ|Max size, MB")}<input id="max-size" value=size("size:<=") type="number" min="0" max="1000000" step="0.001" placeholder="∞"/></label>
    </div>
    <label class="line"><input type="checkbox" checked=recursive id="subfolders"/>{t("Включити підпапки|Include subfolders")}</label>
    <small>{t("Пошук на цьому ПК. Для PDF потрібен текстовий шар.|Search on this PC. PDFs need a text layer.")}</small>
    <div id="search-error" role="alert"></div>
    <button id="apply" class="primary" data-act="apply" type="button">{icon("search")}{t("Знайти у файлах|Find in files")}</button>
    </form>}.into_any()
}

pub fn content_search() {
    let warn = |s: &str| read(|a| el("search-error").set_text_content(Some(a.tr(s))));
    for id in ["value", "date-from", "date-to", "min-size", "max-size"] {
        if !input(id).report_validity() {
            return;
        }
    }
    let s = input("value").value();
    if s.trim().is_empty() || s.contains('"') {
        warn("Введіть фразу без подвійних лапок|Enter a phrase without double quotes");
        return;
    }
    let mut query = format!("content:\"{}\"", s.trim());
    let kind = el("file-type")
        .unchecked_into::<web_sys::HtmlSelectElement>()
        .value();
    if !kind.is_empty() {
        query.push_str(&format!(" ext:{kind}"))
    }
    let from = input("date-from").value();
    let to = input("date-to").value();
    if !to.is_empty() && from > to {
        warn("Початкова дата пізніша за кінцеву|Start date is after end date");
        return;
    }
    if input("min-size").value_as_number() > input("max-size").value_as_number() {
        warn("Мінімальний розмір перевищує максимальний|Minimum size exceeds maximum");
        return;
    }
    for (key, v, unit) in [
        ("modified:>=", from, ""),
        ("modified:<=", to, ""),
        ("size:>=", input("min-size").value(), "MB"),
        ("size:<=", input("max-size").value(), "MB"),
    ] {
        if !v.is_empty() {
            query.push_str(&format!(" {key}{v}{unit}"))
        }
    }
    let scope = u8::from(input("subfolders").checked());
    close_modal();
    edit(|a| a.pane_mut().loc_mut().scope = scope);
    input("search").set_value(&query);
    search_input();
    draw();
}

pub fn filter_commands() {
    let s = input("value").value().to_lowercase();
    let buttons = document().get_elements_by_class_name("cmd");
    let mut visible = 0;
    for i in 0..buttons.length() {
        let b = buttons
            .item(i)
            .unwrap()
            .unchecked_into::<web_sys::HtmlElement>();
        let name = format!(
            "{} {}",
            b.get_attribute("data-keywords").unwrap_or_default(),
            b.text_content().unwrap_or_default()
        )
        .to_lowercase();
        let ok = s.split_whitespace().all(|word| name.contains(word));
        b.set_hidden(!ok);
        if ok {
            visible += 1
        }
    }
    el("no-commands").set_hidden(visible != 0);
}

pub fn queue_status() {
    queue("queue-status")
}
pub fn queue(op: &str) {
    run(
        Request::Flow(serde_json::json!({"op":op})),
        |q: serde_json::Value| {
            let active = q["active"].as_u64().unwrap_or(0) != 0;
            let paused = q["paused"].as_bool().unwrap_or(false);
            let waiting = q["waiting"].as_u64().unwrap_or(0) as usize;
            if read(|a| (a.waiting, a.paused, a.transfer_active)) != (waiting, paused, active) {
                change(|a| {
                    a.waiting = waiting;
                    a.paused = paused;
                    a.transfer_active = active
                })
            }
        },
    )
}

pub fn compare() {
    let data = read(|a| {
        let step_list: Vec<_> = a
            .plan
            .steps
            .iter()
            .enumerate()
            .filter(|(_, s)| s.conflict && s.error.is_empty())
            .map(|(i, s)| (i, &s.source, &s.dest))
            .collect();
        serde_json::to_string(&(a.plan.id, step_list, &a.excluded)).unwrap()
    });
    input("compare-plan").set_value(&data);
    el("compare-plan").click()
}
pub fn decisions() {
    if let Ok((id, excluded)) =
        serde_json::from_str::<(u32, HashSet<usize>)>(&input("compare-plan").value())
    {
        change(|a| {
            if a.modal == "plan" && id == a.plan.id {
                a.excluded = excluded
                    .into_iter()
                    .filter(|i| *i < a.plan.steps.len())
                    .collect()
            }
        })
    }
    input("compare-plan").set_value("");
}
