//! Local OCR for screenshots, scanned images, and scanned PDFs.
//! Prefers Tesseract (`ukr+eng`) when installed; otherwise uses Windows 11's
//! built-in WinRT `Windows.Media.Ocr.OcrEngine` (zero external installs).
use crate::{platform, search::normalize_text};
use anyhow::{Context, Result, bail, ensure};
use contracts::{OcrResult, OcrStatus};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const MAX_PDF_OCR_PAGES: usize = 8;
const MAX_OCR_CHARS: usize = 256 * 1024;

fn find_tesseract() -> Option<PathBuf> {
    if let Ok(out) = Command::new("where.exe")
        .creation_flags(CREATE_NO_WINDOW)
        .arg("tesseract.exe")
        .output()
        && out.status.success()
        && let Some(first) = String::from_utf8_lossy(&out.stdout).lines().next()
    {
        let p = PathBuf::from(first.trim());
        if p.is_file() {
            return Some(p);
        }
    }
    for candidate in [
        r"C:\Program Files\Tesseract-OCR\tesseract.exe",
        r"C:\Program Files (x86)\Tesseract-OCR\tesseract.exe",
    ] {
        let p = PathBuf::from(candidate);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

pub fn status() -> OcrStatus {
    let tesseract = find_tesseract().is_some();
    let windows_ocr = cfg!(windows);
    let engine = if tesseract {
        "Tesseract (ukr+eng)".to_owned()
    } else if windows_ocr {
        "Windows Media OCR".to_owned()
    } else {
        "Unavailable".to_owned()
    };
    OcrStatus {
        tesseract,
        windows_ocr,
        engine,
    }
}

fn ocr_image_tesseract(exe: &Path, img: &Path) -> Result<String> {
    let mut out = Command::new(exe)
        .creation_flags(CREATE_NO_WINDOW)
        .arg(img)
        .args(["stdout", "-l", "ukr+eng"])
        .output()?;
    if !out.status.success() {
        out = Command::new(exe)
            .creation_flags(CREATE_NO_WINDOW)
            .arg(img)
            .args(["stdout", "-l", "eng"])
            .output()?;
    }
    ensure!(out.status.success(), "Tesseract OCR failed");
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn ocr_image_windows(img: &Path) -> Result<String> {
    let escaped = platform::string(img)?.replace('\'', "''");
    let script = format!(
        r#"$ErrorActionPreference='Stop'
Add-Type -AssemblyName System.Runtime.WindowsRuntime
[Windows.Storage.StorageFile,Windows.Storage,ContentType=WindowsRuntime] | Out-Null
[Windows.Graphics.Imaging.BitmapDecoder,Windows.Graphics.Imaging,ContentType=WindowsRuntime] | Out-Null
[Windows.Media.Ocr.OcrEngine,Windows.Media.Ocr,ContentType=WindowsRuntime] | Out-Null
function Await($op, $type) {{
  $m = ([System.WindowsRuntimeSystemExtensions].GetMethods() | Where-Object {{ $_.Name -eq 'AsTask' -and $_.IsGenericMethod -and $_.GetParameters().Count -eq 1 -and $_.GetParameters()[0].ParameterType.Name -eq 'IAsyncOperation`1' }} | Select-Object -First 1)
  $t = $m.MakeGenericMethod($type).Invoke($null, @($op))
  $t.Wait()
  $t.Result
}}
$file = Await ([Windows.Storage.StorageFile]::GetFileFromPathAsync('{escaped}')) ([Windows.Storage.StorageFile])
$stream = Await ($file.OpenAsync([Windows.Storage.FileAccessMode]::Read)) ([Windows.Storage.Streams.IRandomAccessStream])
$decoder = Await ([Windows.Graphics.Imaging.BitmapDecoder]::CreateAsync($stream)) ([Windows.Graphics.Imaging.BitmapDecoder])
$bitmap = Await ($decoder.GetSoftwareBitmapAsync()) ([Windows.Graphics.Imaging.SoftwareBitmap])
$engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromUserProfileLanguages()
if (-not $engine) {{ $engine = [Windows.Media.Ocr.OcrEngine]::TryCreateFromLanguage([Windows.Globalization.Language]::new('en-US')) }}
$res = Await ($engine.RecognizeAsync($bitmap)) ([Windows.Media.Ocr.OcrResult])
[Console]::OutputEncoding = [Text.Encoding]::UTF8
$res.Text"#
    );
    let out = crate::tools::console::powershell()
        .args(["-NoProfile", "-Command", &script])
        .creation_flags(CREATE_NO_WINDOW)
        .output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        bail!(if err.is_empty() {
            "Windows Media OCR failed".to_owned()
        } else {
            err
        });
    }
    Ok(String::from_utf8_lossy(&out.stdout).trim().to_owned())
}

fn ocr_image_file(img: &Path) -> Result<(String, String)> {
    if let Some(exe) = find_tesseract()
        && let Ok(text) = ocr_image_tesseract(&exe, img)
    {
        return Ok(("Tesseract".into(), text));
    }
    let text = ocr_image_windows(img)?;
    Ok(("Windows Media OCR".into(), text))
}

fn ocr_pdf(pdf_path: &Path) -> Result<(String, String)> {
    use hayro::{PixmapSettings, RenderCache, hayro_syntax::Pdf, render};
    let bytes = fs::read(pdf_path)?;
    ensure!(bytes.len() <= 64 << 20, "PDF limit 64 MiB");
    let doc = Pdf::new(bytes).map_err(|_| anyhow::anyhow!("Invalid PDF"))?;
    let pages = doc.pages().len().min(MAX_PDF_OCR_PAGES);
    let tmp = tempfile::tempdir()?;
    let mut all_text = Vec::new();
    let mut engine_name = String::new();
    for i in 0..pages {
        let page = doc.pages().get(i).context("PDF page")?;
        let (w, h) = page.render_dimensions();
        if !w.is_finite() || !h.is_finite() || w <= 0. || h <= 0. {
            continue;
        }
        let scale = (1800.0 / w.max(h)).clamp(0.5, 3.0);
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
        let png = raster
            .into_png()
            .map_err(|_| anyhow::anyhow!("PNG render"))?;
        let frame = tmp.path().join(format!("page-{i}.png"));
        fs::write(&frame, png)?;
        let (eng, text) = ocr_image_file(&frame)?;
        engine_name = eng;
        if !text.trim().is_empty() {
            all_text.push(format!("--- Page {} ---\n{}", i + 1, text.trim()));
        }
    }
    Ok((engine_name, all_text.join("\n\n")))
}

pub fn run(db: &mut Connection, s: &str, index: bool) -> Result<OcrResult> {
    let p = platform::path(s)?;
    let e = platform::entry(p)?;
    ensure!(
        !e.dir && e.local(),
        "Виберіть локальне зображення або PDF|Select a local image or PDF"
    );
    let (engine, raw_text) = match e.ext.as_str() {
        "png" | "jpg" | "jpeg" | "webp" | "bmp" | "tif" | "tiff" | "gif" => ocr_image_file(p)?,
        "pdf" => ocr_pdf(p)?,
        _ => bail!("Підтримуються зображення та PDF|Images and PDF files only"),
    };
    let mut text = raw_text;
    if text.len() > MAX_OCR_CHARS {
        let mut end = MAX_OCR_CHARS;
        while end > 0 && !text.is_char_boundary(end) {
            end -= 1;
        }
        text.truncate(end);
    }
    let mut indexed = false;
    if index && !text.trim().is_empty() {
        let norm = normalize_text(&text);
        let tx = db.transaction()?;
        let old_c: Option<i64> = tx
            .query_row(
                "SELECT rowid FROM catalog.contents WHERE path=?",
                [s],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(cid) = old_c {
            tx.execute("DELETE FROM catalog.contents WHERE rowid=?", [cid])?;
        }
        tx.execute(
            "INSERT INTO catalog.contents(path, version, body) VALUES(?,?,?)",
            params![s, e.version, norm],
        )?;
        let cid = tx.last_insert_rowid();
        tx.execute(
            "INSERT INTO catalog.contents_fts(rowid, body) VALUES(?,?)",
            params![cid, norm],
        )?;
        tx.commit()?;
        indexed = true;
    }
    Ok(OcrResult {
        path: s.to_owned(),
        engine,
        text,
        indexed,
    })
}
