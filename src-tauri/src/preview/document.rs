//! Short-lived, read-only extraction for explicit document searches.
use super::{office, pdf_text};
use crate::platform::{entry, from_metadata, path};
use anyhow::{Result, ensure};
use contracts::Entry;
use std::{
    fs::File,
    io::Read,
    os::windows::fs::OpenOptionsExt,
    panic::{AssertUnwindSafe, catch_unwind},
};
use windows::Win32::Storage::FileSystem::FILE_FLAG_OPEN_REPARSE_POINT;

const TEXT_BYTES: u64 = 8 << 20;
const DOCUMENT_BYTES: u64 = 32 << 20;

pub(crate) fn plain_text(ext: &str) -> bool {
    matches!(
        ext,
        "txt"
            | "text"
            | "md"
            | "markdown"
            | "json"
            | "jsonl"
            | "csv"
            | "tsv"
            | "rs"
            | "py"
            | "js"
            | "ts"
            | "jsx"
            | "tsx"
            | "css"
            | "xml"
            | "toml"
            | "ini"
            | "log"
            | "html"
            | "htm"
            | "svg"
            | "yaml"
            | "yml"
            | "cpp"
            | "c"
            | "h"
            | "hpp"
            | "sql"
            | "java"
            | "cs"
            | "go"
            | "php"
            | "rb"
            | "sh"
            | "ps1"
            | "srt"
            | "vtt"
            | "tex"
    )
}

fn utf16(bytes: &[u8]) -> bool {
    matches!(bytes, [255, 254, ..] | [254, 255, ..])
}

pub(super) fn decode(bytes: &[u8]) -> String {
    if utf16(bytes) {
        char::decode_utf16(bytes[2..].chunks_exact(2).map(|unit| {
            if bytes[0] == 255 {
                u16::from_le_bytes([unit[0], unit[1]])
            } else {
                u16::from_be_bytes([unit[0], unit[1]])
            }
        }))
        .map(|c| c.unwrap_or(char::REPLACEMENT_CHARACTER))
        .collect()
    } else {
        String::from_utf8_lossy(bytes.strip_prefix(&[239, 187, 191]).unwrap_or(bytes)).into_owned()
    }
}

pub(crate) fn read(e: &Entry, check: &dyn Fn() -> Result<()>) -> Result<String> {
    check()?;
    let p = path(&e.path)?;
    let limit = if plain_text(&e.ext) {
        TEXT_BYTES
    } else {
        DOCUMENT_BYTES
    };
    ensure!(
        !e.dir && e.local() && !e.path.starts_with(r"\\") && e.size.is_some_and(|n| n <= limit),
        "Not a local document or too large"
    );
    let mut file = File::options()
        .read(true)
        .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT.0)
        .open(p)?;
    let current = from_metadata(p, file.metadata()?)?;
    ensure!(current.local() && current.version == e.version, "Changed");
    let doc = if e.ext == "docx" {
        office::search_word(file, check)?
    } else {
        let size = current.size.unwrap_or_default() as usize;
        let mut bytes = Vec::with_capacity(size);
        while bytes.len() < size {
            check()?;
            let chunk = (size - bytes.len()).min(64 << 10);
            let n = file.by_ref().take(chunk as u64).read_to_end(&mut bytes)?;
            ensure!(n == chunk, "Changed");
        }
        if e.ext == "pdf" {
            catch_unwind(AssertUnwindSafe(|| pdf_text::read(bytes, check)))
                .map_err(|_| anyhow::anyhow!("PDF extraction failed"))??
        } else {
            ensure!(plain_text(&e.ext), "Not plain text");
            if utf16(&bytes) {
                ensure!(bytes.len().is_multiple_of(2), "Invalid UTF-16");
                decode(&bytes)
            } else {
                ensure!(!bytes.contains(&0), "Binary file");
                let mut text = String::from_utf8(bytes)?;
                if text.starts_with('\u{feff}') {
                    text.drain(..3);
                }
                text
            }
        }
    };
    check()?;
    ensure!(entry(p)?.version == e.version, "Changed");
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{cell::Cell, fs};

    #[test]
    fn content_read_cancels_and_checks_limits_and_versions() -> Result<()> {
        let root = tempfile::tempdir()?;
        let p = root.path().join("search.txt");
        fs::write(&p, vec![b'x'; 192 << 10])?;
        let e = entry(&p)?;
        let count = Cell::new(0);
        let cancelled = read(&e, &|| {
            count.set(count.get() + 1);
            ensure!(count.get() < 3, "Cancelled");
            Ok(())
        });
        assert_eq!(cancelled.unwrap_err().to_string(), "Cancelled");
        File::create(&p)?.set_len(TEXT_BYTES + 1)?;
        assert!(read(&entry(&p)?, &|| Ok(())).is_err());
        fs::write(&p, "now smaller")?;
        assert!(read(&e, &|| Ok(())).is_err());
        assert_eq!(read(&entry(&p)?, &|| Ok(()))?, "now smaller");
        Ok(())
    }
}
