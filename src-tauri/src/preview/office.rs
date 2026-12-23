//! Read only known XML parts. No extraction, external links, scripts or macros.
use anyhow::{Result, ensure};
use roxmltree::{Document, Node, ParsingOptions};
use std::{fs::File, io::Read, path::Path};
use zip::ZipArchive;

const MAX_TEXT: usize = 256 << 10;
const MAX_XML: u64 = 8 << 20;

fn xml(archive: &mut ZipArchive<File>, name: &str, budget: &mut u64) -> Result<String> {
    let part = archive.by_name(name)?;
    ensure!(part.size() <= *budget, "XML limit");
    let mut data = String::new();
    part.take(*budget + 1).read_to_string(&mut data)?;
    ensure!(data.len() as u64 <= *budget, "XML limit");
    *budget -= data.len() as u64;
    Ok(data)
}

fn parse(data: &str) -> Result<Document<'_>> {
    Ok(Document::parse_with_options(
        data,
        ParsingOptions {
            allow_dtd: false,
            nodes_limit: 200_000,
            ..Default::default()
        },
    )?)
}

fn runs(node: Node<'_, '_>) -> String {
    node.descendants()
        .filter(|n| n.has_tag_name("t"))
        .filter_map(|n| n.text())
        .collect()
}

fn sheet(doc: &Document<'_>, strings: &[String], out: &mut String) {
    for row in doc.descendants().filter(|n| n.has_tag_name("row")) {
        for cell in row.children().filter(|n| n.has_tag_name("c")) {
            let value = cell
                .children()
                .find(|n| n.has_tag_name("v"))
                .and_then(|n| n.text())
                .unwrap_or("");
            match cell.attribute("t") {
                Some("s") => out.push_str(
                    value
                        .parse::<usize>()
                        .ok()
                        .and_then(|i| strings.get(i))
                        .map_or("…", String::as_str),
                ),
                Some("inlineStr") => out.push_str(&runs(cell)),
                _ => out.push_str(value),
            }
            out.push('\t');
            if out.len() >= MAX_TEXT {
                return;
            }
        }
        out.push('\n');
    }
}

fn paragraphs(doc: &Document<'_>, odf: bool, out: &mut String, limit: usize) {
    let mut depth = 0;
    let mut stack = vec![(doc.root_element(), false)];
    while let Some((n, closing)) = stack.pop() {
        if out.len() >= limit {
            break;
        }
        if !closing && n.is_element() {
            stack.push((n, true));
            stack.extend(n.children().rev().map(|child| (child, false)));
        }
        match closing {
            false if n.is_text() => {
                if depth > 0 && (odf || n.parent().is_some_and(|p| p.has_tag_name("t"))) {
                    out.push_str(n.text().unwrap_or_default());
                }
            }
            false => match n.tag_name().name() {
                "p" | "h" => depth += 1,
                "tab" if depth > 0 => out.push('\t'),
                "br" | "cr" | "line-break" if depth > 0 => out.push('\n'),
                "s" if odf && depth > 0 => out.push(' '),
                _ => {}
            },
            true => match n.tag_name().name() {
                "p" | "h" => {
                    depth -= 1;
                    out.push('\n');
                }
                "tc" | "table-cell" => {
                    if out.ends_with('\n') {
                        out.pop();
                    }
                    out.push('\t');
                }
                "tr" | "table-row" => out.push('\n'),
                _ => {}
            },
        }
    }
}

// A search must not stop at the 256 KiB preview cutoff or match the
// preview's truncation marker. Read the whole bounded document body.
pub(super) fn search_word(file: File, check: &dyn Fn() -> Result<()>) -> Result<String> {
    let mut archive = ZipArchive::new(file)?;
    let mut budget = MAX_XML;
    let data = xml(&mut archive, "word/document.xml", &mut budget)?;
    check()?;
    let doc = parse(&data)?;
    check()?;
    let mut out = String::new();
    paragraphs(&doc, false, &mut out, MAX_XML as usize);
    Ok(out)
}

pub(super) fn read(path: &Path, ext: &str) -> Result<String> {
    let mut archive = ZipArchive::new(File::open(path)?)?;
    let mut budget = MAX_XML;
    let mut strings = Vec::new();
    if ext == "xlsx" && archive.index_for_name("xl/sharedStrings.xml").is_some() {
        let data = xml(&mut archive, "xl/sharedStrings.xml", &mut budget)?;
        strings = parse(&data)?
            .root_element()
            .children()
            .filter(|n| n.has_tag_name("si"))
            .map(runs)
            .collect();
    }
    let mut parts = match ext {
        "docx" => vec![String::from("word/document.xml")],
        "xlsx" | "pptx" => {
            let prefix = if ext == "xlsx" {
                "xl/worksheets/sheet"
            } else {
                "ppt/slides/slide"
            };
            archive
                .file_names()
                .filter(|s| {
                    s.strip_prefix(prefix)
                        .and_then(|s| s.strip_suffix(".xml"))
                        .is_some_and(|s| s.parse::<u32>().is_ok())
                })
                .map(str::to_owned)
                .collect()
        }
        _ => vec![String::from("content.xml")],
    };
    ensure!(!parts.is_empty(), "Missing document");
    parts.sort_by(|a, b| natord::compare(a, b));
    let mut out = String::new();
    for (i, name) in parts.iter().enumerate() {
        if i >= 64 || out.len() >= MAX_TEXT || archive.by_name(name)?.size() > budget {
            ensure!(!out.is_empty(), "Document limit");
            out.push_str("\n…");
            break;
        }
        let data = xml(&mut archive, name, &mut budget)?;
        let doc = parse(&data)?;
        if parts.len() > 1 {
            out.push_str(&format!("\n── {} ──\n", i + 1));
        }
        if ext == "xlsx" {
            sheet(&doc, &strings, &mut out)
        } else {
            paragraphs(&doc, ext.starts_with('o'), &mut out, MAX_TEXT)
        }
    }
    if out.len() >= MAX_TEXT {
        out.truncate(out.floor_char_boundary(MAX_TEXT));
        out.push_str("\n…");
    }
    Ok(out.trim().to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::Write;
    fn sample(parts: &[(&str, &str)], ext: &str) -> Result<String> {
        let file = tempfile::NamedTempFile::new()?;
        let mut z = zip::ZipWriter::new(file.reopen()?);
        for (name, data) in parts {
            z.start_file(*name, zip::write::SimpleFileOptions::default())?;
            z.write_all(data.as_bytes())?;
        }
        z.finish()?;
        read(file.path(), ext)
    }
    #[test]
    fn word_runs_and_breaks() {
        let data = r#"<w:body xmlns:w="word"><w:p><w:r><w:t>Алго</w:t><w:t>ритм &amp; код</w:t><w:br/><w:t>Рядок</w:t></w:r></w:p><w:p><w:instrText>hidden</w:instrText><w:t>Кінець</w:t></w:p></w:body>"#;
        assert_eq!(
            sample(&[("word/document.xml", data)], "docx").unwrap(),
            "Алгоритм & код\nРядок\nКінець"
        );
    }
    #[test]
    fn spreadsheet_values() {
        assert_eq!(
            sample(
                &[
                    ("xl/sharedStrings.xml", "<sst><si><t>Ціна</t></si></sst>"),
                    (
                        "xl/worksheets/sheet1.xml",
                        r#"<row><c t="s"><v>0</v></c><c><v>123</v></c></row>"#
                    )
                ],
                "xlsx"
            )
            .unwrap(),
            "Ціна\t123"
        );
    }
    #[test]
    fn slides_and_open_document() {
        let slides = sample(
            &[
                ("ppt/slides/slide10.xml", "<p><t>B</t></p>"),
                ("ppt/slides/slide2.xml", "<p><t>A</t></p>"),
            ],
            "pptx",
        )
        .unwrap();
        assert!(slides.find('A').unwrap() < slides.find('B').unwrap());
        assert_eq!(
            sample(&[("content.xml", "<p>Текст <span>ODT</span></p>")], "odt").unwrap(),
            "Текст ODT"
        );
    }
    #[test]
    fn reject_dtd_and_limit_output() {
        assert!(
            sample(
                &[(
                    "word/document.xml",
                    r#"<!DOCTYPE p [<!ENTITY x "abc">]><p><t>&x;</t></p>"#
                )],
                "docx"
            )
            .is_err()
        );
        let data = format!("<p><t>{}</t></p>", "ї".repeat(MAX_TEXT));
        assert!(
            sample(&[("word/document.xml", &data)], "docx")
                .unwrap()
                .ends_with('…')
        );
    }
}
