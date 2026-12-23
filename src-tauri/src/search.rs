use anyhow::{Result, bail, ensure};
use chrono::{Days, NaiveDate};
use contracts::Entry;
use regex::Regex;
use std::sync::LazyLock;
pub fn fold(s: &str) -> String {
    let lower = s.to_lowercase();
    if lower.contains(['’', 'ʼ', '‘']) {
        lower.replace(['’', 'ʼ', '‘'], "'")
    } else {
        lower
    }
}
#[derive(Debug)]
enum Rule {
    Name(String),
    Ext(Vec<String>),
    Kind(String),
    Size(std::ops::RangeInclusive<u64>),
    Date(bool, NaiveDate, NaiveDate),
    Tag(String),
    Shot,
}
#[derive(Default, Debug)]
pub struct Search {
    rules: Vec<(bool, Rule)>,
    content: Vec<(bool, String)>,
    pub root: Option<String>,
    pub chips: Vec<String>,
}
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)за\s+останні\s+\d+\s+дн\w*|last\s+\d+\s+days|за\s+\p{L}+\s+\d{4}|(?:понад|менше|over|under)\s+[\d.,]+\s*\p{L}+|(?:[^\s"]|"[^"]*")+"#).unwrap()
});
fn date(s: &str) -> Result<NaiveDate> {
    Ok(NaiveDate::parse_from_str(s, "%Y-%m-%d")?)
}
fn comparison(s: &str) -> (&str, &str) {
    let s = s.trim();
    let op = [">=", "<=", ">", "<", "="]
        .into_iter()
        .find(|&op| s.starts_with(op))
        .unwrap_or("");
    (op, s[op.len()..].trim())
}
fn dates(s: &str) -> Result<(NaiveDate, NaiveDate)> {
    let (min, max) = (NaiveDate::MIN, NaiveDate::MAX);
    let (a, b) = if let Some((a, b)) = s.split_once("..") {
        ensure!(!a.is_empty() || !b.is_empty(), "Date");
        (
            if a.is_empty() { min } else { date(a)? },
            if b.is_empty() { max } else { date(b)? },
        )
    } else {
        let (op, rest) = comparison(s);
        let day = date(rest)?;
        match op {
            ">" => (day.succ_opt().ok_or_else(|| anyhow::anyhow!("Date"))?, max),
            ">=" => (day, max),
            "<" => (min, day.pred_opt().ok_or_else(|| anyhow::anyhow!("Date"))?),
            "<=" => (min, day),
            _ => (day, day),
        }
    };
    ensure!(a <= b, "Date");
    Ok((a, b))
}
fn bytes(s: &str) -> Result<f64> {
    let body = s.replace(',', ".").replace(' ', "");
    let n = body.trim_end_matches(char::is_alphabetic).len();
    let scale = match &body[n..] {
        "" | "b" | "б" => 1,
        "kb" | "кб" => 1000,
        "mb" | "мб" => 1000000,
        "gb" | "гб" => 1000000000,
        "kib" => 1024,
        "mib" => 1048576,
        "gib" => 1073741824,
        _ => bail!("Перевірте розмір • Use size:>5MB"),
    };
    let x = body[..n].parse::<f64>()? * scale as f64;
    ensure!(x.is_finite() && x >= 0. && x < u64::MAX as f64, "Size");
    Ok(x)
}
fn size(s: &str) -> Result<Rule> {
    if let Some((a, b)) = s.split_once("..") {
        ensure!(!a.is_empty() || !b.is_empty(), "Size");
        let start = if a.is_empty() {
            0
        } else {
            bytes(a)?.ceil() as u64
        };
        let end = if b.is_empty() {
            u64::MAX
        } else {
            bytes(b)? as u64
        };
        ensure!(start <= end, "Size");
        return Ok(Rule::Size(start..=end));
    }
    let (op, rest) = comparison(s);
    let x = bytes(rest)?;
    // A decimal threshold may fall between two whole-byte file sizes.
    let floor = x as u64;
    let ceil = x.ceil() as u64;
    Ok(Rule::Size(match op {
        ">" => floor + 1..=u64::MAX,
        ">=" => ceil..=u64::MAX,
        "<" if ceil == 0 => std::ops::RangeInclusive::new(1, 0),
        "<" => 0..=ceil - 1,
        "<=" => 0..=floor,
        _ => ceil..=floor,
    }))
}

fn normalize_text(input: &str) -> String {
    let mut text = String::with_capacity(input.len());
    let mut space = false;
    for c in input.chars() {
        if c.is_whitespace() {
            space = !text.is_empty();
            continue;
        }
        if space {
            text.push(' ');
            space = false;
        }
        match c {
            '’' | 'ʼ' | '‘' => text.push('\''),
            '\u{ad}' => {}
            _ => text.extend(c.to_lowercase()),
        }
    }
    text
}

impl Search {
    pub fn parse(input: &str, today: NaiveDate) -> Result<Self> {
        ensure!(
            input.matches('"').count().is_multiple_of(2),
            "Незакриті лапки • Missing quote"
        );
        let mut out = Self::default();
        for token in TOKENS.find_iter(input).map(|m| m.as_str()) {
            out.chips.push(token.to_owned());
            let neg = token.starts_with('-');
            let raw = token.strip_prefix('-').unwrap_or(token);
            let original = raw.replace('"', "");
            let value = fold(&original);
            let s = value.as_str();
            let parts: Vec<_> = s.split_whitespace().collect();
            let rule = if raw.starts_with('"') {
                Rule::Name(value)
            } else if let Some((prefix, text)) = s.split_once(':')
                && matches!(prefix, "content" | "text" | "вміст" | "зміст" | "текст")
            {
                let phrase = normalize_text(text);
                ensure!(!phrase.is_empty(), "Введіть текст • Enter a phrase");
                ensure!(
                    phrase.len() <= 4096 && out.content.len() < 16,
                    "Content filter limit"
                );
                out.content.push((neg, phrase));
                continue;
            } else if s.starts_with("in:") {
                ensure!(!neg && out.root.is_none(), "in:");
                out.root = Some(original[3..].to_owned());
                continue;
            } else if let ["за", "останні", count, _] | ["last", count, "days"] = parts.as_slice()
            {
                let n = count.parse::<u64>()?;
                ensure!((1..=36500).contains(&n), "1–36500");
                Rule::Date(false, today - Days::new(n - 1), today)
            } else if let ["за", month, year] = parts.as_slice() {
                let months = "січень лютий березень квітень травень червень липень серпень вересень жовтень листопад грудень";
                let Some(m) = months.split_whitespace().position(|x| x == *month) else {
                    out.rules.push((neg, Rule::Name(value)));
                    continue;
                };
                let start = date(&format!("{year}-{:02}-01", m + 1))?;
                Rule::Date(false, start, start + chrono::Months::new(1) - Days::new(1))
            } else if let Some(x) = s
                .strip_prefix("size:")
                .or_else(|| s.strip_prefix("розмір:"))
            {
                size(x)?
            } else if matches!(
                parts.as_slice(),
                ["понад" | "over" | "менше" | "under", _, ..]
            ) {
                size(&format!(
                    "{}{}",
                    if matches!(parts[0], "понад" | "over") {
                        '>'
                    } else {
                        '<'
                    },
                    parts[1..].join("")
                ))?
            } else if let Some(x) = s
                .strip_prefix("modified:")
                .or_else(|| s.strip_prefix("created:"))
                .or_else(|| s.strip_prefix("змінено:"))
                .or_else(|| s.strip_prefix("створено:"))
            {
                let (a, b) = dates(x)?;
                Rule::Date(
                    s.starts_with("created:") || s.starts_with("створено:"),
                    a,
                    b,
                )
            } else if let Some(x) = s.strip_prefix("ext:") {
                let exts: Vec<_> = x
                    .split(',')
                    .map(|ext| ext.trim().trim_start_matches('.').to_owned())
                    .collect();
                ensure!(exts.iter().all(|s| !s.is_empty()), "ext:pdf");
                Rule::Ext(exts)
            } else if let Some(x) = s.strip_prefix("tag:") {
                ensure!(!x.trim().is_empty(), "tag:Архів");
                Rule::Tag(x.into())
            } else if let Some(x) = s
                .strip_prefix("kind:")
                .or_else(|| s.strip_prefix("type:"))
                .or_else(|| s.strip_prefix("тип:"))
            {
                Rule::Kind(
                    match x {
                        "photo" | "image" | "фото" | "зображення" => "image",
                        "audio" | "аудіо" => "music",
                        "document" | "документ" => "file-text",
                        "code" | "код" => "file-code",
                        "архів" => "archive",
                        "відео" => "video",
                        "папка" => "folder",
                        _ => x,
                    }
                    .into(),
                )
            } else {
                match s {
                    "pdf" | "jpg" | "png" | "zip" | "docx" => Rule::Ext(vec![value]),
                    "фото" | "photos" => Rule::Kind("image".into()),
                    "відео" | "video" => Rule::Kind("video".into()),
                    "скриншоти" | "screenshots" => Rule::Shot,
                    "вчора" | "yesterday" => {
                        Rule::Date(false, today - Days::new(1), today - Days::new(1))
                    }
                    "сьогодні" | "today" => Rule::Date(false, today, today),
                    _ => Rule::Name(s.strip_prefix("name:").unwrap_or(s).into()),
                }
            };
            out.rules.push((neg, rule));
        }
        Ok(out)
    }

    pub fn needs_text(&self) -> bool {
        !self.content.is_empty()
    }

    pub fn supports_text(ext: &str) -> bool {
        matches!(ext, "pdf" | "docx") || crate::preview::document::plain_text(ext)
    }

    pub fn matches_content(&self, e: &Entry, check: &dyn Fn() -> Result<()>) -> Result<bool> {
        let text = normalize_text(&crate::preview::document::read(e, check)?);
        check()?;
        Ok(self
            .content
            .iter()
            .all(|(negative, term)| *negative != text.contains(term)))
    }
    pub fn trigram(&self) -> Option<String> {
        self.rules
            .iter()
            .filter_map(|r| match r {
                (false, Rule::Name(n)) if n.chars().count() >= 3 => Some(n),
                _ => None,
            })
            .max_by_key(|name| name.len())
            .map(|n| format!("\"{}\"", n.replace('"', "\"\"")))
    }
    #[cfg(test)]
    pub fn matches(&self, e: &Entry) -> bool {
        self.matching_name(e).is_some()
    }
    // Retain one normalized name for all name filters, ranking and natural sorting.
    pub fn matching_name(&self, e: &Entry) -> Option<String> {
        let mut name = None;
        let matched = self.rules.iter().all(|(neg, r)| {
            *neg != match r {
                Rule::Name(n) => name.get_or_insert_with(|| fold(&e.name)).contains(n),
                Rule::Ext(v) => !e.dir && v.contains(&e.ext),
                Rule::Kind(k) => e.kind() == k,
                Rule::Size(range) => e.size.is_some_and(|n| range.contains(&n)),
                Rule::Date(c, a, b) => if *c { &e.created } else { &e.modified }
                    .get(..10)
                    .and_then(|s| date(s).ok())
                    .is_some_and(|d| (*a..=*b).contains(&d)),
                Rule::Tag(t) => e.tags.split(',').any(|s| fold(s.trim()) == *t),
                Rule::Shot => {
                    let path = fold(&e.path);
                    ["скриншот", "знімок екрана", "screenshot", "знімки екрана"]
                        .iter()
                        .any(|x| path.contains(x))
                }
            }
        });
        matched.then(|| name.unwrap_or_else(|| fold(&e.name)))
    }
    pub fn rank(&self, n: &str) -> u8 {
        for (neg, r) in &self.rules {
            if let (false, Rule::Name(s)) = (neg, r) {
                return if n == s {
                    0
                } else if n.starts_with(s) {
                    1
                } else if n.split_whitespace().any(|w| w.starts_with(s)) {
                    2
                } else {
                    3
                };
            }
        }
        0
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn content_with_metadata_filters() {
        let parse = |text| Search::parse(text, date("2026-12-14").unwrap());
        let e = Entry {
            ext: "pdf".into(),
            size: Some(5_000_000),
            modified: "2026-12-14 14:00".into(),
            created: "2026-01-01 06:30".into(),
            ..Default::default()
        };
        let query = parse(r#"content:"план проєкту" kind:document modified:>=2026-12-14 created:..2026-01-01 size:5MB..20MB"#).unwrap();
        assert!(query.matches(&e));
        assert!(query.needs_text());
        assert_eq!(query.chips.len(), 5);
        assert!(query.trigram().is_none());
        assert!(
            parse("тип:документ розмір:..5MB змінено:<=2026-12-14 створено:2026-01-01..")
                .unwrap()
                .matches(&e)
        );
        assert!(!parse("modified:>2026-12-14").unwrap().matches(&e));
        assert!(!parse("size:..4MB").unwrap().matches(&e));
        assert!(parse("size:20MB..2MB").is_err());
        assert!(parse("created:..").is_err());
        assert!(parse(r#"content:" ""#).is_err());
        assert!(!parse(r#""content:example""#).unwrap().needs_text());
    }

    #[test]
    fn inclusive_size_filters_and_extensions() {
        let parse = |s| Search::parse(s, date("2026-12-14").unwrap());
        let mut e = Entry {
            name: "Data.PDF".into(),
            ext: "pdf".into(),
            size: Some(1024),
            ..Default::default()
        };
        assert!(
            parse("size:>=1KiB size:<=1024 ext:.PDF")
                .unwrap()
                .matches(&e)
        );
        assert!(!parse("size:>1KiB").unwrap().matches(&e));
        assert!(!parse("size:<1024").unwrap().matches(&e));
        assert!(parse("size:<1024.5").unwrap().matches(&e));
        assert!(!parse("size:>=1024.5").unwrap().matches(&e));
        assert!(parse("size:>>1").is_err());
        assert!(parse("tag:").is_err());
        e.size = Some(0);
        assert!(!parse("size:<0").unwrap().matches(&e));
        e.dir = true;
        assert!(!parse("ext:pdf").unwrap().matches(&e));
    }

    #[test]
    fn negative_quoted_terms_are_literal_names() {
        let parse = |s| Search::parse(s, date("2026-12-14").unwrap()).unwrap();
        let entry = Entry {
            name: "Звіт за пам’ять.txt".into(),
            modified: "2026-12-14".into(),
            ..Default::default()
        };
        assert!(parse("звіт пам'ять за   останні   2 дні").matches(&entry));
        assert!(!parse(r#"звіт -"пам'ять""#).matches(&entry));
        assert!(parse(r#"-"last " -"today""#).matches(&entry));
        assert!(parse("last\t2 days").matches(&entry));
    }

    #[test]
    fn examples() {
        let q = |s| Search::parse(s, date("2026-12-14").unwrap()).unwrap();
        let mut e = Entry {
            modified: "2026-12-08".into(),
            name: "Звіт за курс.pdf".into(),
            ext: "pdf".into(),
            size: Some(5000001),
            ..Default::default()
        };
        let recent = q("pdf за останні 7 днів понад 5 МБ");
        assert!(recent.matches(&e));
        e.size = Some(5000000);
        assert!(!recent.matches(&e));
        let phrase = q(r#""звіт за курс" ext:docx,pdf -tag:Архів"#);
        assert!(phrase.matches(&e));
        e.tags = "архів".into();
        assert!(!phrase.matches(&e));
        e.ext = "jpg".into();
        e.modified = "2026-10-31".into();
        assert!(q("фото за жовтень 2026").matches(&e));
        e.ext = "mp4".into();
        e.modified = "2026-03-31".into();
        e.size = Some(524288001);
        assert!(q("kind:video size:>500MiB modified:2026-01-01..2026-03-31").matches(&e));
        e.modified = "2026-12-13".into();
        e.path = "Screenshot01".into();
        assert!(q("скриншоти вчора").matches(&e));
        assert_eq!(
            q(r#"name:"звіт 02" in:"D:\Проєкти""#).root.unwrap(),
            r"D:\Проєкти"
        );
        assert!(Search::parse("size:>abc", chrono::Local::now().date_naive()).is_err());
    }
}
