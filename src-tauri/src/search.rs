use crate::exif;
use anyhow::{Result, bail, ensure};
use chrono::{Days, NaiveDate};
use contracts::{Entry, ExifInfo};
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
    /// `(term, literal)` — literal is true for quoted/negated terms (never fuzzy).
    Name(String, bool),
    Ext(Vec<String>),
    Kind(String),
    Size(std::ops::RangeInclusive<u64>),
    Date(bool, NaiveDate, NaiveDate),
    Tag(String),
    Shot,
    Camera(String),
    Iso(std::ops::RangeInclusive<u32>),
    Aperture(f64, f64),
    Focal(f64, f64),
    Taken(NaiveDate, NaiveDate),
    HasGps(bool),
    HasExif(bool),
    Width(std::ops::RangeInclusive<u32>),
    Height(std::ops::RangeInclusive<u32>),
    Orientation(String),
}

#[derive(Default, Debug)]
pub struct Search {
    rules: Vec<(bool, Rule)>,
    pub content: Vec<(bool, String)>,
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

fn u32_range(s: &str) -> Result<std::ops::RangeInclusive<u32>> {
    if let Some((a, b)) = s.split_once("..") {
        ensure!(!a.is_empty() || !b.is_empty(), "Range");
        let lo = if a.is_empty() { 0 } else { a.trim().parse()? };
        let hi = if b.is_empty() {
            u32::MAX
        } else {
            b.trim().parse()?
        };
        ensure!(lo <= hi, "Range");
        return Ok(lo..=hi);
    }
    let (op, rest) = comparison(s);
    let v: u32 = rest.parse()?;
    Ok(match op {
        ">" => v.saturating_add(1)..=u32::MAX,
        ">=" => v..=u32::MAX,
        "<" if v == 0 => std::ops::RangeInclusive::new(1, 0),
        "<" => 0..=v - 1,
        "<=" => 0..=v,
        _ => v..=v,
    })
}

fn f64_range(s: &str, strip_prefix: &[&str], strip_suffix: &[&str]) -> Result<(f64, f64)> {
    let clean = |v: &str| -> Result<f64> {
        let mut t = v.trim().replace(',', ".");
        for p in strip_prefix {
            if let Some(rest) = t.strip_prefix(p) {
                t = rest.trim().to_owned();
            }
        }
        for sf in strip_suffix {
            if let Some(rest) = t.strip_suffix(sf) {
                t = rest.trim().to_owned();
            }
        }
        let n: f64 = t.parse()?;
        ensure!(n.is_finite() && n >= 0.0, "Number");
        Ok(n)
    };
    if let Some((a, b)) = s.split_once("..") {
        ensure!(!a.is_empty() || !b.is_empty(), "Range");
        let lo = if a.is_empty() { 0.0 } else { clean(a)? };
        let hi = if b.is_empty() {
            f64::INFINITY
        } else {
            clean(b)?
        };
        ensure!(lo <= hi, "Range");
        return Ok((lo, hi));
    }
    let (op, rest) = comparison(s);
    let v = clean(rest)?;
    Ok(match op {
        ">" => (v + 1e-6, f64::INFINITY),
        ">=" => (v, f64::INFINITY),
        "<" => (0.0, (v - 1e-6).max(0.0)),
        "<=" => (0.0, v),
        _ => (v - 0.05, v + 0.05),
    })
}

pub(crate) fn normalize_text(input: &str) -> String {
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

/// Computes bounded fuzzy score for a single plain-text query against a folded filename.
/// Lower score is better. Returns `None` if not a match.
pub fn fuzzy_score(name: &str, query: &str) -> Option<u16> {
    if query.is_empty() {
        return Some(0);
    }
    if name == query {
        return Some(0);
    }
    if name.starts_with(query) {
        return Some(10);
    }
    if name
        .split(|c: char| !c.is_alphanumeric())
        .any(|w| w.starts_with(query))
    {
        return Some(20);
    }
    if name.contains(query) {
        return Some(30);
    }
    let q_chars: Vec<char> = query.chars().collect();
    if q_chars.len() < 3 || q_chars.len() > 64 {
        return None;
    }

    // 1. Subsequence match (bonus for consecutive characters & word boundaries)
    let n_chars: Vec<char> = name.chars().collect();
    let mut qi = 0usize;
    let mut penalty: u16 = 0;
    let mut last_match: Option<usize> = None;
    let mut matched = false;
    for (ni, &nc) in n_chars.iter().enumerate() {
        if qi < q_chars.len() && nc == q_chars[qi] {
            if let Some(prev) = last_match {
                let gap = ni - prev - 1;
                if gap > 0 {
                    penalty = penalty.saturating_add((gap as u16).min(12));
                }
            } else if ni > 0 && n_chars[ni - 1].is_alphanumeric() {
                penalty = penalty.saturating_add(4);
            }
            last_match = Some(ni);
            qi += 1;
            if qi == q_chars.len() {
                matched = true;
                break;
            }
        }
    }
    // Require reasonable density so random long filenames don't match everything.
    if matched && penalty <= (q_chars.len() as u16) * 5 + 8 {
        return Some(50u16.saturating_add(penalty));
    }

    // 2. Bounded edit-distance (Damerau-Levenshtein) against each word/stem token.
    let max_dist = if q_chars.len() <= 5 { 1 } else { 2 };
    let mut best_edit: Option<usize> = None;
    for word in name
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| !w.is_empty())
    {
        let w_chars: Vec<char> = word.chars().collect();
        // Also compare query against the prefix of longer words (typo while typing).
        let target = if w_chars.len() > q_chars.len() + max_dist {
            &w_chars[..q_chars.len() + 1]
        } else {
            &w_chars
        };
        if let Some(d) = damerau_levenshtein(&q_chars, target, max_dist) {
            best_edit = Some(best_edit.map_or(d, |old| old.min(d)));
            if d == 1 {
                break;
            }
        }
    }
    best_edit.map(|d| 120u16.saturating_add((d as u16) * 20))
}

fn damerau_levenshtein(a: &[char], b: &[char], max_dist: usize) -> Option<usize> {
    if a.len().abs_diff(b.len()) > max_dist {
        return None;
    }
    let m = a.len();
    let n = b.len();
    let mut prev2 = vec![0usize; n + 1];
    let mut prev: Vec<usize> = (0..=n).collect();
    let mut curr = vec![0usize; n + 1];
    for i in 1..=m {
        curr[0] = i;
        let mut row_min = curr[0];
        for j in 1..=n {
            let cost = usize::from(a[i - 1] != b[j - 1]);
            let mut val = (prev[j] + 1).min(curr[j - 1] + 1).min(prev[j - 1] + cost);
            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                val = val.min(prev2[j - 2] + 1);
            }
            curr[j] = val;
            if val < row_min {
                row_min = val;
            }
        }
        if row_min > max_dist {
            return None;
        }
        std::mem::swap(&mut prev2, &mut prev);
        std::mem::swap(&mut prev, &mut curr);
    }
    (prev[n] <= max_dist).then_some(prev[n])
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
                Rule::Name(value, true)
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
                    out.rules.push((neg, Rule::Name(value, neg)));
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
            } else if let Some(x) = s
                .strip_prefix("taken:")
                .or_else(|| s.strip_prefix("знято:"))
            {
                let (a, b) = dates(x)?;
                Rule::Taken(a, b)
            } else if let Some(x) = s
                .strip_prefix("camera:")
                .or_else(|| s.strip_prefix("камера:"))
            {
                ensure!(!x.trim().is_empty(), "camera:sony");
                Rule::Camera(x.trim().to_owned())
            } else if let Some(x) = s.strip_prefix("iso:") {
                Rule::Iso(u32_range(x)?)
            } else if let Some(x) = s
                .strip_prefix("aperture:")
                .or_else(|| s.strip_prefix("діафрагма:"))
                .or_else(|| s.strip_prefix("f:"))
            {
                let (lo, hi) = f64_range(x, &["f/", "f"], &[])?;
                Rule::Aperture(lo, hi)
            } else if let Some(x) = s
                .strip_prefix("focal:")
                .or_else(|| s.strip_prefix("фокус:"))
            {
                let (lo, hi) = f64_range(x, &[], &["mm", "мм"])?;
                Rule::Focal(lo, hi)
            } else if let Some(x) = s
                .strip_prefix("width:")
                .or_else(|| s.strip_prefix("ширина:"))
            {
                Rule::Width(u32_range(x)?)
            } else if let Some(x) = s
                .strip_prefix("height:")
                .or_else(|| s.strip_prefix("висота:"))
            {
                Rule::Height(u32_range(x)?)
            } else if let Some(x) = s
                .strip_prefix("orientation:")
                .or_else(|| s.strip_prefix("орієнтація:"))
            {
                let o = match x.trim() {
                    "landscape" | "альбомна" | "горизонтальна" => "landscape",
                    "portrait" | "книжкова" | "вертикальна" => "portrait",
                    "square" | "квадрат" => "square",
                    _ => bail!("orientation:landscape|portrait|square"),
                };
                Rule::Orientation(o.to_owned())
            } else if let Some(x) = s.strip_prefix("gps:") {
                Rule::HasGps(!matches!(x.trim(), "no" | "false" | "ні" | "0"))
            } else if let Some(x) = s.strip_prefix("exif:") {
                match x.trim() {
                    "gps" => Rule::HasGps(true),
                    "no" | "false" | "ні" | "0" => Rule::HasExif(false),
                    _ => Rule::HasExif(true),
                }
            } else if let Some(x) = s.strip_prefix("has:") {
                match x.trim() {
                    "gps" => Rule::HasGps(true),
                    "exif" => Rule::HasExif(true),
                    _ => bail!("has:exif|gps"),
                }
            } else if let Some(x) = s.strip_prefix("ext:") {
                let exts: Vec<_> = x
                    .split(',')
                    .map(|ext| ext.trim().trim_start_matches('.').to_owned())
                    .collect();
                ensure!(exts.iter().all(|s| !s.is_empty()), "ext:pdf");
                Rule::Ext(exts)
            } else if let Some(x) = s.strip_prefix("tag:") {
                ensure!(!x.trim().is_empty(), "tag:Архів");
                Rule::Tag(x.trim().into())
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
                    _ => {
                        let is_literal = neg || raw.starts_with("name:\"");
                        Rule::Name(s.strip_prefix("name:").unwrap_or(s).into(), is_literal)
                    }
                }
            };
            out.rules.push((neg, rule));
        }
        Ok(out)
    }

    pub fn needs_text(&self) -> bool {
        !self.content.is_empty()
    }

    pub fn needs_exif(&self) -> bool {
        self.rules.iter().any(|(_, r)| {
            matches!(
                r,
                Rule::Camera(_)
                    | Rule::Iso(_)
                    | Rule::Aperture(_, _)
                    | Rule::Focal(_, _)
                    | Rule::Taken(_, _)
                    | Rule::HasGps(_)
                    | Rule::HasExif(_)
                    | Rule::Width(_)
                    | Rule::Height(_)
                    | Rule::Orientation(_)
            )
        })
    }

    pub fn has_fuzzy_name(&self) -> bool {
        self.rules
            .iter()
            .any(|(neg, r)| !neg && matches!(r, Rule::Name(n, false) if n.chars().count() >= 3))
    }

    pub fn content_trigram(&self) -> Option<String> {
        self.content
            .iter()
            .filter_map(|(neg, phrase)| (!neg && phrase.chars().count() >= 3).then_some(phrase))
            .max_by_key(|p| p.len())
            .map(|p| format!("\"{}\"", p.replace('"', "\"\"")))
    }

    pub fn supports_text(ext: &str) -> bool {
        matches!(ext, "pdf" | "docx") || crate::preview::document::plain_text(ext)
    }

    pub fn matches_content(&self, e: &Entry, check: &dyn Fn() -> Result<()>) -> Result<bool> {
        let text = normalize_text(&crate::preview::document::read(e, check)?);
        check()?;
        Ok(self.matches_normalized_text(&text))
    }

    pub fn matches_normalized_text(&self, text: &str) -> bool {
        self.content
            .iter()
            .all(|(negative, term)| *negative != text.contains(term))
    }

    pub fn matches_exif(&self, info: Option<&ExifInfo>) -> bool {
        self.rules.iter().all(|(neg, r)| {
            let ok = match r {
                Rule::HasExif(want) => info.is_some() == *want,
                Rule::HasGps(want) => info.is_some_and(|x| x.gps.is_some()) == *want,
                Rule::Camera(q) => info.is_some_and(|x| fold(&x.camera).contains(q)),
                Rule::Iso(range) => info.and_then(|x| x.iso).is_some_and(|v| range.contains(&v)),
                Rule::Aperture(lo, hi) => info
                    .and_then(|x| x.f_number)
                    .is_some_and(|v| v >= *lo && v <= *hi),
                Rule::Focal(lo, hi) => info
                    .and_then(|x| x.focal_mm)
                    .is_some_and(|v| v >= *lo && v <= *hi),
                Rule::Taken(a, b) => info
                    .and_then(|x| x.taken.get(..10))
                    .and_then(|s| date(s).ok())
                    .is_some_and(|d| (*a..=*b).contains(&d)),
                Rule::Width(range) => info
                    .and_then(|x| x.width)
                    .is_some_and(|v| range.contains(&v)),
                Rule::Height(range) => info
                    .and_then(|x| x.height)
                    .is_some_and(|v| range.contains(&v)),
                Rule::Orientation(want) => info
                    .and_then(|x| match (x.width, x.height, x.orientation) {
                        (Some(w), Some(h), orient) => {
                            let swapped = matches!(orient, Some(5..=8));
                            let (ew, eh) = if swapped { (h, w) } else { (w, h) };
                            Some(if ew > eh {
                                "landscape"
                            } else if eh > ew {
                                "portrait"
                            } else {
                                "square"
                            })
                        }
                        _ => None,
                    })
                    .is_some_and(|o| o == want),
                _ => return true,
            };
            *neg != ok
        })
    }

    pub fn load_and_match_exif(&self, e: &Entry) -> bool {
        let info = exif::read_for_entry(e);
        self.matches_exif(info.as_ref())
    }

    pub fn trigram(&self) -> Option<String> {
        self.rules
            .iter()
            .filter_map(|r| match r {
                (false, Rule::Name(n, _)) if n.chars().count() >= 3 => Some(n),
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
                Rule::Name(n, literal) => {
                    let folded = name.get_or_insert_with(|| fold(&e.name));
                    if *literal {
                        folded.contains(n)
                    } else {
                        fuzzy_score(folded, n).is_some()
                    }
                }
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
                // EXIF rules are evaluated separately via matches_exif so we avoid
                // disk header reads when cheap metadata rules already reject a file.
                Rule::Camera(_)
                | Rule::Iso(_)
                | Rule::Aperture(_, _)
                | Rule::Focal(_, _)
                | Rule::Taken(_, _)
                | Rule::HasGps(_)
                | Rule::HasExif(_)
                | Rule::Width(_)
                | Rule::Height(_)
                | Rule::Orientation(_) => return true,
            }
        });
        matched.then(|| name.unwrap_or_else(|| fold(&e.name)))
    }

    pub fn rank(&self, n: &str) -> u16 {
        let mut best: Option<u16> = None;
        for (neg, r) in &self.rules {
            if let (false, Rule::Name(s, literal)) = (neg, r) {
                let score = if *literal {
                    if n == s {
                        0
                    } else if n.starts_with(s) {
                        10
                    } else if n.split_whitespace().any(|w| w.starts_with(s)) {
                        20
                    } else {
                        30
                    }
                } else {
                    fuzzy_score(n, s).unwrap_or(250)
                };
                best = Some(best.map_or(score, |old| old.max(score)));
            }
        }
        best.unwrap_or(0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fuzzy_ranking_orders_exact_prefix_subseq_and_typo() {
        let exact = fuzzy_score("document.pdf", "document.pdf").unwrap();
        let prefix = fuzzy_score("document_2026.pdf", "document").unwrap();
        let word = fuzzy_score("my document.pdf", "document").unwrap();
        let subseq = fuzzy_score("d_o_c_m_t.pdf", "dcmt").unwrap();
        let typo = fuzzy_score("документ.docx", "докомнт").unwrap();
        assert!(exact < prefix && prefix < word);
        assert!(word < subseq || word < typo);
        assert!(fuzzy_score("completely_different.bin", "zzzzz").is_none());
    }

    #[test]
    fn exif_filters_match_and_reject_correctly() {
        let info = ExifInfo {
            camera: "Sony A7 IV".into(),
            taken: "2026-08-15 14:30:00".into(),
            f_number: Some(2.8),
            iso: Some(800),
            focal_mm: Some(50.0),
            width: Some(4000),
            height: Some(3000),
            orientation: Some(1),
            gps: Some((50.45, 30.52)),
            ..Default::default()
        };
        let parse = |s| Search::parse(s, date("2026-12-14").unwrap()).unwrap();
        assert!(parse("camera:sony iso:400..1600 f:<=2.8 focal:50mm taken:2026-08-01..2026-08-31 gps:yes exif:yes orientation:landscape width:>=3000").matches_exif(Some(&info)));
        assert!(parse("камера:a7 діафрагма:f/2.8 фокус:>=35мм").matches_exif(Some(&info)));
        assert!(!parse("iso:>1600").matches_exif(Some(&info)));
        assert!(!parse("gps:no").matches_exif(Some(&info)));
        assert!(!parse("orientation:portrait").matches_exif(Some(&info)));
        assert!(!parse("camera:canon").matches_exif(Some(&info)));
        assert!(parse("exif:no").matches_exif(None));
    }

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
