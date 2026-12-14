use anyhow::{Result, bail, ensure};
use chrono::{Days, NaiveDate};
use contracts::Entry;
use regex::Regex;
use std::sync::LazyLock;
pub fn fold(s: &str) -> String {
    s.to_lowercase().replace(['’', 'ʼ', '‘'], "'")
}
#[derive(Debug)]
enum Rule {
    Name(String),
    Ext(Vec<String>),
    Kind(String),
    Size(char, u64),
    Date(bool, NaiveDate, NaiveDate),
    Tag(String),
    Shot,
}
#[derive(Default, Debug)]
pub struct Search {
    rules: Vec<(bool, Rule)>,
    pub root: Option<String>,
    pub chips: Vec<String>,
}
static TOKENS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r#"(?i)за\s+останні\s+\d+\s+дн\w*|last\s+\d+\s+days|за\s+\p{L}+\s+\d{4}|(?:понад|менше|over|under)\s+[\d.,]+\s*\p{L}+|(?:[^\s"]|"[^"]*")+"#).unwrap()
});
fn date(s: &str) -> Result<NaiveDate> {
    Ok(NaiveDate::parse_from_str(s, "%Y-%m-%d")?)
}
fn size(s: &str) -> Result<Rule> {
    let op = s.chars().next().unwrap_or('=');
    let body = s
        .trim_start_matches(['>', '<', '='])
        .replace(',', ".")
        .replace(' ', "");
    let n = body.find(char::is_alphabetic).unwrap_or(body.len());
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
    Ok(Rule::Size(op, x as u64))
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
            let original = token.trim_start_matches('-').replace('"', "");
            let value = fold(&original);
            let s = value.as_str();
            let parts: Vec<_> = s.split_whitespace().collect();
            let rule = if token.starts_with('"') {
                Rule::Name(value)
            } else if s.starts_with("in:") {
                ensure!(!neg && out.root.is_none(), "in:");
                out.root = Some(original[3..].to_owned());
                continue;
            } else if s.starts_with("за останні ") || s.starts_with("last ") {
                let n = parts[parts.len() - 2].parse::<u64>()?;
                ensure!((1..=36500).contains(&n), "1–36500");
                Rule::Date(false, today - Days::new(n - 1), today)
            } else if s.starts_with("за ") && parts.len() == 3 {
                let Some(m)="січень лютий березень квітень травень червень липень серпень вересень жовтень листопад грудень".split_whitespace().position(|x|x==parts[1]) else{out.rules.push((neg,Rule::Name(value)));continue};
                let start = date(&format!("{}-{:02}-01", parts[2], m + 1))?;
                Rule::Date(false, start, start + chrono::Months::new(1) - Days::new(1))
            } else if let Some(x) = s.strip_prefix("size:") {
                size(x)?
            } else if ["понад ", "over ", "менше ", "under "]
                .iter()
                .any(|x| s.starts_with(x))
            {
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
            {
                let (a, b) = x.split_once("..").unwrap_or((x, x));
                ensure!(a <= b, "Date");
                Rule::Date(s.starts_with("created:"), date(a)?, date(b)?)
            } else if let Some(x) = s.strip_prefix("ext:") {
                ensure!(!x.is_empty(), "ext:pdf");
                Rule::Ext(x.split(',').map(String::from).collect())
            } else if let Some(x) = s.strip_prefix("tag:") {
                Rule::Tag(x.into())
            } else if let Some(x) = s.strip_prefix("kind:") {
                Rule::Kind(
                    match x {
                        "photo" | "image" => "image",
                        "audio" => "music",
                        "document" => "file-text",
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
    pub fn trigram(&self) -> Option<String> {
        self.rules.iter().find_map(|r| match r {
            (false, Rule::Name(n)) if n.chars().count() >= 3 => {
                Some(format!("\"{}\"", n.replace('"', "\"\"")))
            }
            _ => None,
        })
    }
    pub fn matches(&self, e: &Entry) -> bool {
        self.rules.iter().all(|(neg, r)| {
            *neg != match r {
                Rule::Name(n) => fold(&e.name).contains(n),
                Rule::Ext(v) => v.contains(&e.ext),
                Rule::Kind(k) => e.kind() == k,
                Rule::Size(op, b) => e.size.is_some_and(|n| match op {
                    '>' => n > *b,
                    '<' => n < *b,
                    _ => n == *b,
                }),
                Rule::Date(c, a, b) => if *c { &e.created } else { &e.modified }
                    .get(..10)
                    .and_then(|s| date(s).ok())
                    .is_some_and(|d| (*a..=*b).contains(&d)),
                Rule::Tag(t) => e.tags.split(',').any(|s| fold(s.trim()) == *t),
                Rule::Shot => ["скриншот", "знімок екрана", "screenshot", "знімки екрана"]
                    .iter()
                    .any(|x| fold(&e.path).contains(x)),
            }
        })
    }
    pub fn rank(&self, e: &Entry) -> u8 {
        for (neg, r) in &self.rules {
            if let (false, Rule::Name(s)) = (neg, r) {
                let n = fold(&e.name);
                return if n == *s {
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
