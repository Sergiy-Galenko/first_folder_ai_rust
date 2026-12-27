use crate::platform::*;
pub(crate) mod document;
mod office;
mod pdf_text;
use anyhow::{Result, ensure};
use base64::{Engine, engine::general_purpose::STANDARD};
use std::{
    fs::File,
    io::{Cursor, Read},
};
#[cfg(test)]
pub fn preview(s: &str, v: &str, bound: u32) -> Result<(String, String)> {
    preview_cached(s, v, bound, None, None)
}

pub fn preview_cached(
    s: &str,
    v: &str,
    bound: u32,
    disk: Option<&crate::cache::DiskCache>,
    db: Option<&std::sync::Mutex<Option<rusqlite::Connection>>>,
) -> Result<(String, String)> {
    let p = path(s)?;
    let e = entry(p)?;
    ensure!(e.version == v, "Файл змінився • File changed");
    if e.dir || !e.local() {
        return Ok(Default::default());
    }
    match e.ext.as_str() {
        "docx" | "pptx" | "xlsx" | "odt" | "odp" | "ods" => {
            ensure!(e.size.is_some_and(|n| n <= 128 << 20), "128 MiB");
            let text = office::read(p, &e.ext).map_err(|_| {
                anyhow::anyhow!("Не вдалося прочитати документ • Document preview unavailable")
            })?;
            ensure!(entry(p)?.version == v, "Файл змінився • File changed");
            Ok((String::new(), text))
        }
        "jpg" | "jpeg" | "png" | "gif" | "webp" => {
            ensure!(e.size.unwrap_or_default() < 64 * 1024 * 1024, "64 MiB");
            let b = bound.clamp(48, 1600);
            let cache_key = if b <= 400
                && let (Some(cache), Some(conn)) = (disk, db)
            {
                let k = crate::cache::key_for(s, v, b);
                if let Some((mime, bytes, dims)) = cache.get(conn, &k) {
                    return Ok((
                        format!("data:image/{mime};base64,{}", STANDARD.encode(bytes)),
                        dims,
                    ));
                }
                Some(k)
            } else {
                None
            };
            use image::{DynamicImage, ImageDecoder, ImageFormat};
            let mut decoder = image::ImageReader::open(p)?
                .with_guessed_format()?
                .into_decoder()?;
            let (w, h) = decoder.dimensions();
            ensure!(
                w > 0 && h > 0 && u64::from(w) * u64::from(h) <= 24_000_000,
                "24 MP"
            );
            let orientation = decoder.orientation().ok();
            let mut image = DynamicImage::from_decoder(decoder)?;
            ensure!(entry(p)?.version == v, "Файл змінився • File changed");
            if let Some(o) = orientation {
                image.apply_orientation(o)
            }
            let (w, h) = (image.width(), image.height());
            let small = if w.max(h) > b {
                image.thumbnail(b, b)
            } else {
                image
            };
            let mut buf = Cursor::new(Vec::new());
            let (format, mime) = if small.color().has_alpha() {
                (ImageFormat::Png, "png")
            } else {
                (ImageFormat::Jpeg, "jpeg")
            };
            small.write_to(&mut buf, format)?;
            let raw = buf.into_inner();
            let dims = format!("{w} × {h}");
            if let (Some(k), Some(cache), Some(conn)) = (cache_key, disk, db) {
                cache.put(conn, &k, mime, &dims, &raw);
            }
            Ok((
                format!("data:image/{mime};base64,{}", STANDARD.encode(raw)),
                dims,
            ))
        }
        ext if document::plain_text(ext) => {
            let mut buf = vec![];
            File::open(p)?.take(262145).read_to_end(&mut buf)?;
            let cut = buf.len() > 262144;
            buf.truncate(262144);
            let mut text = document::decode(&buf);
            if cut {
                text.push_str("\n… [256 KiB]")
            }
            Ok((String::new(), text))
        }
        "zip" => {
            ensure!(e.size.unwrap_or_default() <= 128 * 1024 * 1024, "128 MiB");
            let z = zip::ZipArchive::new(File::open(p)?)?;
            Ok((
                String::new(),
                format!(
                    "ZIP · {}\n{}",
                    z.len(),
                    z.file_names().take(300).collect::<Vec<_>>().join("\n")
                ),
            ))
        }
        _ => Ok(Default::default()),
    }
}

/// CPU-only PDF rasterization. No interactive document or external URL handler.
pub fn pdf(s: &str, version: &str, index: u32) -> Result<(String, String)> {
    use hayro::{PixmapSettings, RenderCache, hayro_syntax::Pdf, render};
    let e = entry(path(s)?)?;
    ensure!(
        e.ext == "pdf"
            && e.local()
            && !e.dir
            && e.version == version
            && e.size.is_some_and(|n| n <= 67108864)
            && !s.starts_with(r"\\"),
        "PDF · 64 MiB · local only"
    );
    let mut bytes = Vec::new();
    File::open(s)?.take(67108865).read_to_end(&mut bytes)?;
    ensure!(
        bytes.len() <= 67108864 && entry(path(s)?)?.version == e.version,
        "Stale"
    );
    std::panic::catch_unwind(move || {
        let doc = Pdf::new(bytes).map_err(|_| anyhow::anyhow!("PDF"))?;
        let total = doc.pages().len();
        let page = doc
            .pages()
            .get(index as usize)
            .ok_or_else(|| anyhow::anyhow!("Page"))?;
        let (w, h) = page.render_dimensions();
        ensure!(
            w.is_finite() && h.is_finite() && w > 0. && h > 0.,
            "PDF size"
        );
        let scale = 1500. / w.max(h);
        ensure!(
            scale.is_finite() && w * scale >= 1. && h * scale >= 1.,
            "PDF size"
        );
        let raster = render(
            page,
            &RenderCache::new(),
            &Default::default(),
            &Default::default(),
            &PixmapSettings {
                x_scale: scale,
                y_scale: scale,
                bg_color: hayro::vello_cpu::color::palette::css::WHITE,
            },
        );
        let data = raster.into_png().map_err(|_| anyhow::anyhow!("PNG"))?;
        Ok((
            format!("data:image/png;base64,{}", STANDARD.encode(data)),
            format!("{} / {total}", index + 1),
        ))
    })
    .map_err(|_| anyhow::anyhow!("PDF renderer"))?
}
pub fn media(s: &str, v: &str) -> Result<Vec<u8>> {
    let p = path(s)?;
    let e = entry(p)?;
    ensure!(
        e.local()
            && !s.starts_with(r"\\")
            && e.version == v
            && matches!(e.ext.as_str(), "mp3" | "wav" | "ogg" | "mp4" | "webm"),
        "Local media only"
    );
    const LIMIT: u64 = 48 << 20;
    ensure!(
        e.size.is_some_and(|n| n <= LIMIT),
        "Медіа до 48 MiB • Media limit 48 MiB"
    );
    let mut data = vec![];
    File::open(p)?.take(LIMIT + 1).read_to_end(&mut data)?;
    ensure!(
        data.len() as u64 <= LIMIT && entry(p)?.version == v,
        "Changed"
    );
    Ok(data)
}

#[test]
fn transparent_preview_keeps_alpha_and_does_not_enlarge() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let p = dir.path().join("alpha.png");
    image::RgbaImage::new(12, 8).save(&p)?;
    let e = entry(&p)?;
    let (url, dimensions) = preview(&e.path, &e.version, 144)?;
    assert_eq!(dimensions, "12 × 8");
    let bytes = STANDARD.decode(url.strip_prefix("data:image/png;base64,").unwrap())?;
    let decoded = image::load_from_memory(&bytes)?.to_rgba8();
    assert_eq!(decoded.dimensions(), (12, 8));
    assert_eq!(decoded.get_pixel(0, 0).0[3], 0);
    assert!(preview(&e.path, "old", 144).is_err());
    Ok(())
}
