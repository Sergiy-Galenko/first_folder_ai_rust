//! Only turn errors into Ukrainian/English display text at the IPC boundary.
//! Preserve the original journal, pending plan, filenames and document contents.
use serde_json::Value;
use windows_sys::Win32::System::Diagnostics::Debug::{
    FORMAT_MESSAGE_FROM_SYSTEM, FORMAT_MESSAGE_IGNORE_INSERTS, FormatMessageW,
};

fn system_text(code: u32, language: u32) -> Option<String> {
    let mut buf = [0u16; 2048];
    // SAFETY: output length is in UTF-16 units, and the formatter must not
    // dereference arguments (system messages can include arbitrary inserts).
    let len = unsafe {
        FormatMessageW(
            FORMAT_MESSAGE_FROM_SYSTEM | FORMAT_MESSAGE_IGNORE_INSERTS,
            std::ptr::null(),
            code,
            language,
            buf.as_mut_ptr(),
            buf.len() as u32,
            std::ptr::null(),
        )
    };
    let text = String::from_utf16_lossy(&buf[..len as usize]);
    let text = text.trim();
    (!text.is_empty() && !text.contains(['%', '|'])).then(|| text.into())
}

// Reliable even on machines that only have a single Windows display language.
fn system(code: u32) -> String {
    let win32 = if code >> 16 == 0x8007 {
        code & 0xffff
    } else {
        code
    };
    let reason = match win32 {
        2 => "Файл не знайдено|File not found",
        3 => "Шлях не знайдено|Path not found",
        4 => "Забагато відкритих файлів|Too many open files",
        5 | 65 => "Доступ заборонено|Access denied",
        6 => "Недійсний дескриптор|Invalid handle",
        8 | 14 | 1450 | 1455 => "Недостатньо пам’яті|Not enough memory",
        13 => "Пошкоджені або некоректні дані|Invalid or corrupt data",
        15 => "Диск не знайдено|Drive not found",
        16 => "Не можна видалити поточну папку|Cannot remove the current folder",
        17 => {
            "Джерело та призначення на різних дисках|Source and destination are on different drives"
        }
        19 => "Диск захищено від запису|The drive is write-protected",
        21 => "Пристрій не готовий|Device not ready",
        23 => "Помилка контрольної суми CRC|CRC data error",
        27 | 30 => "Не вдалося прочитати дані з диска|Could not read from the drive",
        29 => "Не вдалося записати дані на диск|Could not write to the drive",
        31 | 1117 => "Помилка вводу-виводу пристрою|Device I/O error",
        32 => "Файл використовує інша програма|File in use by another application",
        33 => "Частину файла заблоковано|Part of the file is locked",
        39 | 112 => "Недостатньо місця на диску|Not enough disk space",
        50 => "Операція не підтримується|Operation not supported",
        53 | 67 => "Мережевий шлях недоступний|Network path unavailable",
        55 | 1167 => "Пристрій відключено|Device disconnected",
        64 | 1231 | 1232 => "Мережеве підключення втрачено|Network connection lost",
        80 | 183 => "Файл або папка вже існує|File or folder already exists",
        87 => "Некоректний параметр|Invalid parameter",
        109 => "З’єднання з процесом перервано|Broken pipe",
        121 | 1460 | 10060 => "Час очікування вичерпано|Operation timed out",
        122 => "Замалий буфер|Buffer too small",
        123 | 161 => "Некоректне ім’я або шлях|Invalid name or path",
        126 | 127 => "Не знайдено потрібний компонент|Required component not found",
        145 => "Папка не порожня|Folder is not empty",
        170 => "Ресурс зайнятий|Resource busy",
        193 => "Формат програми не підтримується|Unsupported executable format",
        206 => "Ім’я або шлях надто довгі|Name or path too long",
        225 | 226 => "Антивірус заблокував файл|Antivirus blocked the file",
        267 => "Некоректне ім’я папки|Invalid folder name",
        362 => "Запустіть програму хмарного сховища|Start the cloud storage provider",
        740 => "Потрібні права адміністратора|Administrator privileges required",
        995 | 1223 => "Операцію скасовано|Operation cancelled",
        1005 => "Файлову систему не розпізнано|Unrecognized file system",
        1155 => "Немає програми для відкриття цього файла|No app is associated with this file",
        1203 | 1208 => {
            "Не вдалося підключитися до мережевого ресурсу|Could not connect to the network share"
        }
        1314 => "Бракує прав для цієї дії|Required privilege not held",
        1326 => "Не вдалося ввійти. Перевірте облікові дані|Sign-in failed. Check your credentials",
        1392 | 1393 => "Файл або диск пошкоджено|File or drive corrupted",
        1816 => "Перевищено квоту|Quota exceeded",
        1920 => "Файл недоступний|File inaccessible",
        4390 => "Об’єкт не є точкою повторної обробки|Not a reparse point",
        10054 => "Сервер перервав з’єднання|Connection reset by the server",
        10061 => "Сервер відхилив з’єднання|Connection refused by the server",
        11001 => "Сервер не знайдено|Host not found",
        0x8000_4002 => "Інтерфейс не підтримується|Interface not supported",
        0x8000_4005 => "Не вдалося виконати дію|Unspecified failure",
        0x8004_0154 => "Компонент Windows не зареєстрований|Windows component not registered",
        0x8001_0106 => "Несумісний режим COM|Incompatible COM threading mode",
        _ => "",
    };
    let id = if code >= 0x8000_0000 {
        format!("0x{code:08X}")
    } else {
        code.to_string()
    };
    if let Some((uk, en)) = reason.split_once('|') {
        return format!("{uk} ({id})|{en} ({id})");
    }
    let uk = system_text(win32, 0x0422).filter(|s| s.contains(['а', 'е', 'і', 'о', 'у', 'и']));
    let en = system_text(win32, 0x0409);
    format!(
        "{} ({id})|{} ({id})",
        uk.as_deref().unwrap_or("Системна помилка Windows"),
        en.as_deref().unwrap_or("Windows system error")
    )
}

fn label(key: &str) -> Option<&'static str> {
    Some(match key {
        "Cancelled" => "Операцію скасовано|Operation cancelled",
        "Stopped" => "Операцію зупинено|Operation stopped",
        "Busy" => "Інша операція ще триває|Another operation is still running",
        "Limit" => "Перевищено обмеження|Limit exceeded",
        "1–36500" => "Вкажіть від 1 до 36 500 днів|Specify between 1 and 36,500 days",
        "10 000" => "Дозволено до 10 000 об’єктів|Up to 10,000 items allowed",
        "8–2048 MiB" => "Вкажіть від 8 до 2048 МіБ|Specify between 8 and 2048 MiB",
        "2 MiB limit" => "Перевищено обмеження 2 МіБ|2 MiB limit exceeded",
        "64 MiB" => "Перевищено обмеження 64 МіБ|64 MiB limit exceeded",
        "128 MiB" => "Перевищено обмеження 128 МіБ|128 MiB limit exceeded",
        "128 KB" => "Перевищено обмеження 128 КБ|128 KB limit exceeded",
        "24 MP" => "Зображення перевищує 24 Мп|Image exceeds 24 MP",
        "TXT" => "Потрібен текстовий файл TXT|Expected a TXT file",
        "Windows" => "Не знайдено папку Windows|Windows directory not found",
        "stdin" => "Стандартне введення недоступне|Standard input unavailable",
        "Unsupported" | "Action" | "Control" => "Непідтримувана дія|Unsupported action",
        "Origin" => "Запит з цього вікна заборонено|Request from this window denied",
        "Window closed" => "Вікно закрито|Window closed",
        "Pane" => "Панель недоступна|Pane unavailable",
        "Downloads unavailable" | "Downloads" => {
            "Папка завантажень недоступна|Downloads folder unavailable"
        }
        "Tag name" => "Некоректне ім’я тегу|Invalid tag name",
        "Target tag" => "Виберіть цільовий тег|Choose a destination tag",
        "Select tags to merge" => "Виберіть теги для об’єднання|Select tags to merge",
        "Color" => "Некоректний колір|Invalid color",
        "Date" => "Некоректна дата|Invalid date",
        "Number" => "Некоректне число|Invalid number",
        "Range" => "Некоректний діапазон|Invalid range",
        "Size" => "Некоректний розмір|Invalid size",
        "Content filter limit" => "Забагато фільтрів вмісту|Too many content filters",
        "Folder" => "Виберіть доступну папку|Select an accessible folder",
        "Selection" => "Перевірте вибір файлів|Check your selection",
        "Files only" => "Виберіть лише файли|Select files only",
        "File" | "One file" => "Виберіть один файл|Select one file",
        "One file or folder" => "Виберіть один файл або папку|Select one file or folder",
        "Root" | "Volume root" => {
            "Операція недоступна для кореня диска|Action unavailable for a drive root"
        }
        "Name" => "Некоректне ім’я|Invalid name",
        "Name too long" => "Ім’я надто довге|Name too long",
        "File unavailable" | "Source" => "Файл недоступний|File unavailable",
        "File ID unavailable" => "Ідентифікатор файла недоступний|File ID unavailable",
        "Properties unavailable" => "Властивості недоступні|Properties unavailable",
        "Local items only" => "Виберіть локальний об’єкт|Select a local item",
        "Read only" => "Доступно лише читання|Read only",
        "DiskFull" | "Disk full" => "Недостатньо місця на диску|Not enough disk space",
        "AlreadyExists" | "Already exists" => "Ім’я вже зайняте|Name already in use",
        "StalePlan" | "Stale plan" => "Дані змінилися. Оновіть план|Data changed. Refresh the plan",
        "Stale" | "stale" | "Changed" | "Source changed" => {
            "Файл змінився. Оновіть список|File changed. Refresh the list"
        }
        "Conflict" | "Excluded or occupied destination" => {
            "Місце призначення зайняте або виключене|Destination occupied or excluded"
        }
        "Check destination" => "Перевірте місце призначення|Check the destination",
        "Recursive destination" => "Не можна помістити папку в себе|A folder cannot contain itself",
        "Overlapping sources" => "Вибрані об’єкти вкладені один в один|Selected items overlap",
        "Duplicate source" => "Об’єкт вибрано двічі|Duplicate source",
        "Rename outside folder" => {
            "Перейменовуйте в межах однієї папки|Rename within the same folder"
        }
        "Choose a different volume" => "Виберіть інший диск|Select a different drive",
        "Offline" => "Файл недоступний офлайн|File unavailable offline",
        "link" | "reparse" => "Посилання не підтримується|Link not supported",
        "Archive, offline or link" => {
            "Архів, хмарний файл або посилання|Archive, offline file or link"
        }
        "Named streams differ" => "Потоки даних не збігаються|Data streams differ",
        "Named source stream" | "Named destination stream" | "Directory streams" => {
            "Додаткові потоки даних не підтримуються|Alternate data streams not supported"
        }
        "Missing undo batch" => "Запис для скасування відсутній|Undo record missing",
        "Trash destinations are managed by Viter" => {
            "Розташування кошика визначає Viter|Viter manages trash destinations"
        }
        "Viter Trash" | "Viter Trash is blocked" => {
            "Дія в кошику Viter недоступна|Action unavailable in Viter Trash"
        }
        "Stage" | "Stage replaced" => "Тимчасову копію змінено|Temporary copy changed",
        "Size mismatch" => "Розміри не збігаються|Size mismatch",
        "BLAKE3 mismatch" => "Контрольні суми BLAKE3 не збігаються|BLAKE3 checksums differ",
        "Transfer missing" => "Завдання передавання відсутнє|Transfer job missing",
        "DropEffect" => {
            "Не вдалося прочитати дію буфера обміну|Could not read the clipboard action"
        }
        "ZIP > 1 GiB" => "Архів перевищує 1 ГіБ|Archive exceeds 1 GiB",
        "ZIP > 10 000" => "В архіві понад 10 000 об’єктів|Archive contains over 10,000 items",
        "1–10000 parts" => "Виберіть від 1 до 10 000 частин|Choose between 1 and 10,000 parts",
        "Not a local document or too large" => {
            "Документ не локальний або завеликий|Document is not local or is too large"
        }
        "UTF-16" | "Unsupported UTF-16" | "Invalid UTF-16" => {
            "Некоректні дані UTF-16|Invalid UTF-16 data"
        }
        "Binary file" | "Not plain text" => "Файл не є звичайним текстом|Not a plain text file",
        "UTF-8 · 2 MiB" => "Потрібен файл UTF-8 до 2 МіБ|Expected a UTF-8 file up to 2 MiB",
        "Local media only" => "Виберіть локальний медіафайл|Select a local media file",
        "PDF · 64 MiB · local only" => {
            "Потрібен локальний PDF до 64 МіБ|Expected a local PDF up to 64 MiB"
        }
        "PDF" | "PDF renderer" => "Не вдалося показати PDF|Could not display PDF",
        "PDF extraction failed" => "Не вдалося прочитати текст PDF|Could not extract PDF text",
        "Page" => "Сторінку не знайдено|Page not found",
        "PDF page limit" | "PDF size" | "PDF text limit" => {
            "Перевищено обмеження PDF|PDF limit exceeded"
        }
        "No text layer" => "Текстовий шар відсутній|No text layer",
        "PNG" => "Не вдалося створити PNG|Could not create PNG",
        "XML limit" | "Document limit" => "Перевищено обмеження документа|Document limit exceeded",
        "Missing document" => "Вміст документа відсутній|Document contents missing",
        "Unknown table" => "Таблицю не знайдено|Table not found",
        "VS Code unavailable" => "VS Code недоступний|VS Code unavailable",
        "Git unavailable" => "Git недоступний|Git unavailable",
        "Session active" => "Сеанс уже запущено|Session already active",
        "Session closed" => "Сеанс закрито|Session closed",
        "Console busy" => "Консоль зайнята|Console busy",
        "Single line · 8 KiB" => "Введіть один рядок до 8 КіБ|Enter one line up to 8 KiB",
        "NVMe health unavailable" => "Стан NVMe недоступний|NVMe health unavailable",
        "Ollama" => "Ollama недоступна|Ollama unavailable",
        "Model" => "Виберіть модель|Choose a model",
        "Local models only" | "Remote model blocked" => {
            "Дозволено лише локальні моделі|Only local models allowed"
        }
        "Image limit" => "Перевищено обмеження зображення|Image limit exceeded",
        "Invalid route" | "Unknown request" => "Некоректний запит|Invalid request",
        "Prompt" => "Перевірте текст запиту|Check the prompt",
        "No response" => "Немає відповіді|No response",
        "Access is denied." | "Permission denied" => "Доступ заборонено|Access denied",
        "database is locked" => "База даних заблокована|Database is locked",
        "database disk image is malformed" => "Базу даних пошкоджено|Database is corrupt",
        "file is not a database" => "Файл не є базою даних|File is not a database",
        "unable to open database file" => {
            "Не вдалося відкрити базу даних|Could not open the database"
        }
        "attempt to write a readonly database" => {
            "База даних доступна лише для читання|Database is read-only"
        }
        _ => return None,
    })
}

fn append(base: &str, detail: &str) -> String {
    let (uk, en) = base.split_once('|').unwrap_or((base, base));
    let (a, b) = detail.split_once('|').unwrap_or((detail, detail));
    format!("{uk} — {a}|{en} — {b}")
}

// Journal and transfer errors were flattened with anyhow's alternate Display.
// Recognize the numeric suffix even when Windows wrote the text in a third language.
fn system_suffix(text: &str) -> Option<String> {
    let (prefix, id) = text.strip_suffix(')')?.rsplit_once(" (")?;
    let code = if let Some(number) = id.strip_prefix("os error ") {
        number.parse::<i32>().ok()? as u32
    } else {
        u32::from_str_radix(id.strip_prefix("0x")?, 16).ok()?
    };
    let system = system(code);
    if let Some((context, _)) = prefix.rsplit_once(": ") {
        return Some(append(&plain(context), &system));
    }
    if prefix.contains(r":\") || prefix.contains(r"\\") {
        return Some(append(&system, prefix));
    }
    Some(system)
}

fn plain(text: &str) -> String {
    if let Some(s) = label(text) {
        return s.into();
    }
    if let Some((uk, en)) = text.split_once('|').or_else(|| text.split_once(" • ")) {
        if uk == "Reparse point" {
            return "Операцію з точкою повторної обробки заблоковано|Operation on reparse point blocked".into();
        }
        if en == "StalePlan" {
            return label("StalePlan").unwrap().into();
        }
        if let Some(file) = en.strip_prefix("Invalid name: ") {
            return append("Некоректне ім’я Windows|Invalid Windows name", file);
        }
        if !en.contains('|') && uk.chars().any(|c| ('А'..='я').contains(&c)) {
            return format!("{uk}|{en}");
        }
    }
    let detail = text.replace('|', "¦");
    if let Some(path) = detail.strip_prefix("Read only: ") {
        return append("Доступно лише читання|Read only", path);
    }
    if let Some(err) = detail.strip_prefix("Clipboard: ") {
        // clipboard-win formats native codes as "Windows(5): <OS message>".
        let id = err
            .split_once('(')
            .and_then(|(_, rest)| rest.split_once(')'))
            .map_or(err, |(number, _)| number);
        let reason = id.parse::<u32>().map(system).unwrap_or_else(|_| err.into());
        return append("Помилка буфера обміну|Clipboard error", &reason);
    }
    if let Some(code) = detail.strip_prefix("Application picker error ") {
        return append("Помилка вибору програми|Application picker error", code);
    }
    if detail.contains(r":\") || detail.starts_with(r"\\") {
        return format!("{detail}|{detail}");
    }
    append("Не вдалося виконати дію|Operation failed", &detail)
}

pub fn message(text: &str) -> String {
    system_suffix(text).unwrap_or_else(|| plain(text))
}

pub fn report(error: anyhow::Error) -> String {
    error
        .chain()
        .map(|cause| {
            if let Some(err) = cause.downcast_ref::<std::io::Error>()
                && let Some(code) = err.raw_os_error()
            {
                return system(code as u32);
            }
            if let Some(err) = cause.downcast_ref::<windows::core::Error>() {
                return system(err.code().0 as u32);
            }
            if let Some(err) = cause.downcast_ref::<serde_json::Error>() {
                return invalid_json(err);
            }
            if cause.is::<regex::Error>() {
                return append(
                    "Некоректний регулярний вираз|Invalid regular expression",
                    &cause.to_string().replace('|', "¦"),
                );
            }
            message(&cause.to_string())
        })
        .reduce(|context, detail| append(&context, &detail))
        .unwrap_or_else(|| message("Unknown"))
}

pub fn invalid_json(error: &serde_json::Error) -> String {
    let (line, column) = (error.line(), error.column());
    format!(
        "Некоректний запит JSON (рядок {line}, стовпець {column})|Invalid JSON request (line {line}, column {column})"
    )
}

fn translate_field(field: Option<&mut Value>) {
    if let Some(Value::String(value)) = field
        && !value.is_empty()
    {
        *value = message(value);
    }
}

/// Only call for Results of Operations::process, never generic data or tool output.
pub fn operations(mut response: Value) -> Value {
    for path in ["/steps", "/plan/steps"] {
        if let Some(Value::Array(steps)) = response.pointer_mut(path) {
            for step in steps {
                translate_field(step.get_mut("error"));
            }
        }
    }
    if let Some(Value::Array(jobs)) = response.get_mut("jobs") {
        for job in jobs {
            translate_field(job.get_mut(3));
        }
    }
    response
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn preserves_win32_codes_and_translates_each_layer() {
        let path = r"C:\Проєкт 1\Plan.txt";
        let error = anyhow::Error::from(std::io::Error::from_raw_os_error(5)).context(path);
        let text = report(error);
        let (uk, en) = text.split_once('|').unwrap();
        assert!(uk.contains("Доступ заборонено (5)") && uk.contains(path));
        assert!(en.contains("Access denied (5)") && en.contains(path));
        let source = format!("{path}: Der Zugriff wurde verweigert. (os error 5)");
        assert_eq!(message(&source), text);
        let hresult = message("Access denied. (0x80070005)");
        assert_eq!(
            hresult,
            "Доступ заборонено (0x80070005)|Access denied (0x80070005)"
        );
    }

    #[test]
    fn unknown_system_error_retains_its_code() {
        let text = system(0xf123_0456);
        assert_eq!(text.matches("0xF1230456").count(), 2);
        assert_eq!(text.matches('|').count(), 1);
        assert_eq!(message("Скасовано • Cancelled"), "Скасовано|Cancelled");
        assert_eq!(message("Готово|Ready"), "Готово|Ready");
        assert_eq!(message("Busy").matches('|').count(), 1);
        assert_eq!(
            message("Clipboard: Windows(5): Access denied."),
            "Помилка буфера обміну — Доступ заборонено (5)|Clipboard error — Access denied (5)"
        );
    }

    #[test]
    fn plan_translation_keeps_destinations_files_and_success_unchanged() {
        let input = json!({
            "plan":{"steps":[
                {"source":{"name":"Busy"},"dest":"Limit","error":"StalePlan"},
                {"error":""}
            ]},
            "jobs":[[2,"Busy","Stopped","Disk full","Cancelled"]],
            "text":"Changed"
        });
        let output = operations(input.clone());
        let mut expected = input;
        expected["plan"]["steps"][0]["error"] = json!(message("StalePlan"));
        expected["jobs"][0][3] = json!(message("Disk full"));
        assert_eq!(output, expected);
    }
}
