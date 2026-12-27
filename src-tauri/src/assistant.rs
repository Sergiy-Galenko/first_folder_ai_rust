//! Embedded folder-context AI assistant:
//! - Instant local deterministic answers & action proposals (find & count/sum,
//!   group photos by date, group files by type, largest/oldest summary)
//! - Optional local Ollama `/api/chat` (`127.0.0.1:11434`) for free-form Q&A.
use crate::{platform, search::fold};
use anyhow::{Result, ensure};
use contracts::{AssistantAction, AssistantReply, Entry};
use rusqlite::Connection;
use serde_json::json;
use std::fs;

fn scan_folder(dir: &str) -> Result<Vec<Entry>> {
    let p = platform::path(dir)?;
    ensure!(p.is_dir(), "Папку не знайдено • Folder missing");
    let mut entries = Vec::new();
    for item in fs::read_dir(p)?.flatten().take(5000) {
        if let Ok(meta) = item.metadata()
            && let Ok(e) = platform::from_metadata(&item.path(), meta)
        {
            entries.push(e);
        }
    }
    Ok(entries)
}

fn format_bytes(b: u64) -> String {
    if b >= 1_000_000_000 {
        format!("{:.2} ГБ", b as f64 / 1_000_000_000.0)
    } else if b >= 1_000_000 {
        format!("{:.1} МБ", b as f64 / 1_000_000.0)
    } else if b >= 1_000 {
        format!("{:.1} КБ", b as f64 / 1_000.0)
    } else {
        format!("{b} Б")
    }
}

fn extract_year(q: &str) -> Option<String> {
    q.split(|c: char| !c.is_ascii_digit())
        .find(|s| s.len() == 4 && (s.starts_with("19") || s.starts_with("20")))
        .map(str::to_owned)
}

fn is_group_by_date(q: &str) -> bool {
    let has_group = [
        "згрупу",
        "розклад",
        "посорту",
        "сорту",
        "group",
        "organize",
        "sort",
    ]
    .iter()
    .any(|k| q.contains(k));
    let has_date = ["дат", "місяц", "рік", "рок", "date", "month", "year"]
        .iter()
        .any(|k| q.contains(k));
    has_group && has_date
}

fn is_group_by_type(q: &str) -> bool {
    let has_group = [
        "згрупу",
        "розклад",
        "посорту",
        "сорту",
        "group",
        "organize",
        "sort",
    ]
    .iter()
    .any(|k| q.contains(k));
    let has_type = ["тип", "розширен", "type", "ext", "category", "категор"]
        .iter()
        .any(|k| q.contains(k));
    has_group && has_type
}

fn is_photo_intent(q: &str) -> bool {
    [
        "фото",
        "знім",
        "зображен",
        "photo",
        "image",
        "pic",
        "jpg",
        "png",
    ]
    .iter()
    .any(|k| q.contains(k))
}

fn is_invoice_intent(q: &str) -> bool {
    [
        "рахун",
        "інвойс",
        "квитанц",
        "оплат",
        "чек",
        "invoice",
        "receipt",
        "bill",
    ]
    .iter()
    .any(|k| q.contains(k))
}

fn is_largest_intent(q: &str) -> bool {
    [
        "найбільш",
        "великі",
        "largest",
        "biggest",
        "heavy",
        "розмір",
    ]
    .iter()
    .any(|k| q.contains(k))
}

pub fn chat(db: &Connection, dir: &str, question: &str, model: &str) -> Result<AssistantReply> {
    let q_raw = question.trim();
    ensure!(!q_raw.is_empty(), "Введіть запит • Enter a question");
    let q = fold(q_raw);
    let entries = scan_folder(dir)?;
    let files: Vec<&Entry> = entries.iter().filter(|e| !e.dir).collect();

    // Load any indexed content snippets for content-aware local matching (e.g. invoices inside scan PDFs).
    let bounds = crate::catalog::bounds(dir);
    let mut snippets: std::collections::HashMap<String, String> = std::collections::HashMap::new();
    if let Ok(mut stmt) = db.prepare(
        "SELECT path, body FROM catalog.contents WHERE path >= ?1 AND path < ?2 LIMIT 2000",
    ) && let Ok(rows) = stmt.query_map([&bounds[0], &bounds[1]], |r| {
        Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?))
    }) {
        for (p, body) in rows.flatten() {
            snippets.insert(p, fold(&body));
        }
    }

    // 1. Group photos / files by date -> real planner proposal!
    if is_group_by_date(&q) {
        let only_photos = is_photo_intent(&q);
        let selected: Vec<Entry> = files
            .iter()
            .filter(|e| !only_photos || e.kind() == "image")
            .cloned()
            .cloned()
            .collect();
        let dests: Vec<String> = selected
            .iter()
            .map(|e| {
                let ym = e.modified.get(..7).unwrap_or("unknown");
                format!("{}\\{}\\{}", dir.trim_end_matches('\\'), ym, e.name)
            })
            .collect();
        let total_size = selected.iter().filter_map(|e| e.size).sum();
        let label = format!(
            "Згрупувати {} {} по датах (YYYY-MM)",
            selected.len(),
            if only_photos {
                "фото"
            } else {
                "файлів"
            }
        );
        let actions = if selected.is_empty() {
            Vec::new()
        } else {
            vec![AssistantAction {
                label: label.clone(),
                kind: "move".into(),
                entries: selected.clone(),
                dests,
            }]
        };
        let answer = if selected.is_empty() {
            "У цій папці не знайдено відповідних файлів для групування.".to_owned()
        } else {
            format!(
                "Готовий план: {} файлів ({}) розкласти у підпапки за місяцем зміни (YYYY-MM). Натисніть кнопку нижче, щоб перевірити кроки перед виконанням.",
                selected.len(),
                format_bytes(total_size)
            )
        };
        return Ok(AssistantReply {
            answer,
            matches: selected,
            total_size,
            actions,
            used_model: "local-rules".into(),
        });
    }

    // 2. Group files by type -> real planner proposal!
    if is_group_by_type(&q) {
        let selected: Vec<Entry> = files.iter().cloned().cloned().collect();
        let dests: Vec<String> = selected
            .iter()
            .map(|e| {
                let cat = match e.kind() {
                    "image" => "Зображення",
                    "file-text" => "Документи",
                    "archive" => "Архіви",
                    "music" => "Аудіо",
                    "video" => "Відео",
                    "file-code" => "Код",
                    _ => "Інше",
                };
                format!("{}\\{}\\{}", dir.trim_end_matches('\\'), cat, e.name)
            })
            .collect();
        let total_size = selected.iter().filter_map(|e| e.size).sum();
        let actions = if selected.is_empty() {
            Vec::new()
        } else {
            vec![AssistantAction {
                label: format!("Розкласти {} файлів по типах", selected.len()),
                kind: "move".into(),
                entries: selected.clone(),
                dests,
            }]
        };
        return Ok(AssistantReply {
            answer: format!(
                "Підготовлено план групування {} файлів ({}) за категоріями.",
                selected.len(),
                format_bytes(total_size)
            ),
            matches: selected,
            total_size,
            actions,
            used_model: "local-rules".into(),
        });
    }

    // 3. Find & count/sum invoices or year-filtered documents
    let year = extract_year(&q);
    if is_invoice_intent(&q) || year.is_some() {
        let invoice_kw = [
            "рахун",
            "інвойс",
            "квитанц",
            "оплат",
            "чек",
            "invoice",
            "receipt",
            "bill",
        ];
        let want_inv = is_invoice_intent(&q);
        let matched: Vec<Entry> = files
            .iter()
            .filter(|e| {
                let name_l = fold(&e.name);
                let body_l = snippets.get(&e.path).map(String::as_str).unwrap_or("");
                let inv_ok = !want_inv
                    || invoice_kw
                        .iter()
                        .any(|k| name_l.contains(k) || body_l.contains(k));
                let year_ok = year.as_deref().is_none_or(|y| {
                    e.modified.starts_with(y) || name_l.contains(y) || body_l.contains(y)
                });
                inv_ok && year_ok
            })
            .cloned()
            .cloned()
            .collect();
        let total_size: u64 = matched.iter().filter_map(|e| e.size).sum();
        let answer = format!(
            "Знайдено {} файл(ів) загальним розміром {}{}.",
            matched.len(),
            format_bytes(total_size),
            year.as_deref()
                .map(|y| format!(" за {y} рік"))
                .unwrap_or_default()
        );
        return Ok(AssistantReply {
            answer,
            matches: matched,
            total_size,
            actions: Vec::new(),
            used_model: "local-rules".into(),
        });
    }

    // 4. Largest files summary
    if is_largest_intent(&q) {
        let mut sorted: Vec<Entry> = files.iter().cloned().cloned().collect();
        sorted.sort_by(|a, b| b.size.cmp(&a.size));
        sorted.truncate(15);
        let total_size: u64 = sorted.iter().filter_map(|e| e.size).sum();
        let lines: Vec<String> = sorted
            .iter()
            .map(|e| format!("• {} — {}", e.name, format_bytes(e.size.unwrap_or(0))))
            .collect();
        return Ok(AssistantReply {
            answer: format!(
                "Топ-{} найбільших файлів:\n{}",
                sorted.len(),
                lines.join("\n")
            ),
            matches: sorted,
            total_size,
            actions: Vec::new(),
            used_model: "local-rules".into(),
        });
    }

    // 5. Optional local Ollama `/api/chat` with bounded folder context
    let total_size: u64 = files.iter().filter_map(|e| e.size).sum();
    if !model.trim().is_empty() {
        let mut context_lines = Vec::new();
        for e in files.iter().take(120) {
            let snip = snippets
                .get(&e.path)
                .map(|s| s.chars().take(140).collect::<String>())
                .unwrap_or_default();
            context_lines.push(format!(
                "- {} | {} | {} | {}{}",
                e.name,
                e.ext,
                format_bytes(e.size.unwrap_or(0)),
                e.modified,
                if snip.is_empty() {
                    String::new()
                } else {
                    format!(" | snippet: {snip}")
                }
            ));
        }
        let prompt = format!(
            "Folder: {dir}\nFiles ({} total, {}):\n{}\n\nQuestion: {q_raw}",
            files.len(),
            format_bytes(total_size),
            context_lines.join("\n")
        );
        if let Ok(resp) = crate::operations::ai::request(json!({
            "op": "chat",
            "model": model.trim(),
            "prompt": prompt
        })) && let Some(text) = resp.as_str()
        {
            return Ok(AssistantReply {
                answer: text.to_owned(),
                matches: Vec::new(),
                total_size,
                actions: Vec::new(),
                used_model: model.trim().to_owned(),
            });
        }
    }

    // 6. Helpful fallback summary of the current folder
    let folders = entries.iter().filter(|e| e.dir).count();
    let images = files.iter().filter(|e| e.kind() == "image").count();
    let docs = files.iter().filter(|e| e.kind() == "file-text").count();
    Ok(AssistantReply {
        answer: format!(
            "У папці: {folders} підпапок і {} файлів ({}) — {docs} документів, {images} зображень.\nСпробуйте запити: «знайди всі рахунки за 2026 і підрахуй», «згрупуй фото по датах», «розклади по типах», «найбільші файли» або виберіть локальну модель Ollama.",
            files.len(),
            format_bytes(total_size)
        ),
        matches: Vec::new(),
        total_size,
        actions: Vec::new(),
        used_model: "local-rules".into(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_invoices_counts_and_proposes_photo_grouping() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = crate::catalog::database(&tmp.path().join("profile"))?;
        let folder = tmp.path().join("work");
        fs::create_dir(&folder)?;
        fs::write(folder.join("рахунок_2026_01.pdf"), vec![0u8; 1500])?;
        fs::write(folder.join("invoice_2026.txt"), vec![0u8; 500])?;
        fs::write(folder.join("photo1.jpg"), vec![0u8; 2000])?;

        let fstr = platform::string(&folder)?;
        let inv = chat(&db, &fstr, "знайди всі рахунки за 2026 і підрахуй", "")?;
        assert_eq!(inv.matches.len(), 2);
        assert_eq!(inv.total_size, 2000);

        let grp = chat(&db, &fstr, "згрупуй фото по датах", "")?;
        assert_eq!(grp.actions.len(), 1);
        assert_eq!(grp.actions[0].entries.len(), 1);
        assert_eq!(grp.actions[0].entries[0].name, "photo1.jpg");
        Ok(())
    }
}
