//! Lightweight, bounds-checked, zero-dependency EXIF metadata reader
//! for JPEG (APP1 Exif), WebP (RIFF EXIF chunk), and PNG (eXIf chunk).
use crate::platform::{entry, path};
use anyhow::{Result, ensure};
use contracts::{Entry, ExifInfo};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
};

const MAX_HEADER_BYTES: usize = 512 * 1024;
const MAX_IFD_ENTRIES: usize = 512;

pub fn supports(ext: &str) -> bool {
    matches!(ext, "jpg" | "jpeg" | "webp" | "png" | "tiff" | "tif")
}

pub fn read_for_entry(e: &Entry) -> Option<ExifInfo> {
    if e.dir || !e.local() || !supports(&e.ext) {
        return None;
    }
    let p = path(&e.path).ok()?;
    let info = read_path(p, &e.ext).ok()??;
    Some(info)
}

pub fn read_verified(s: &str, version: &str) -> Result<Option<ExifInfo>> {
    let p = path(s)?;
    let e = entry(p)?;
    ensure!(e.version == version, "Файл змінився • File changed");
    if e.dir || !e.local() || !supports(&e.ext) {
        return Ok(None);
    }
    read_path(p, &e.ext)
}

pub fn read_path(p: &Path, ext: &str) -> Result<Option<ExifInfo>> {
    let mut file = File::open(p)?;
    let tiff = match ext {
        "jpg" | "jpeg" => read_jpeg_exif(&mut file)?,
        "webp" => read_webp_exif(&mut file)?,
        "png" => read_png_exif(&mut file)?,
        "tiff" | "tif" => {
            let mut buf = Vec::new();
            file.take(MAX_HEADER_BYTES as u64).read_to_end(&mut buf)?;
            Some(buf)
        }
        _ => None,
    };
    let Some(bytes) = tiff else {
        return Ok(None);
    };
    Ok(parse_tiff(&bytes))
}

fn read_jpeg_exif(file: &mut File) -> Result<Option<Vec<u8>>> {
    let mut sig = [0u8; 2];
    if file.read_exact(&mut sig).is_err() || sig != [0xFF, 0xD8] {
        return Ok(None);
    }
    let mut inspected = 2usize;
    while inspected < MAX_HEADER_BYTES {
        let mut marker = [0u8; 2];
        if file.read_exact(&mut marker).is_err() {
            return Ok(None);
        }
        inspected += 2;
        if marker[0] != 0xFF {
            return Ok(None);
        }
        while marker[1] == 0xFF {
            let mut next = [0u8; 1];
            if file.read_exact(&mut next).is_err() {
                return Ok(None);
            }
            marker[1] = next[0];
            inspected += 1;
        }
        if matches!(marker[1], 0xDA | 0xD9) {
            return Ok(None);
        }
        if matches!(marker[1], 0xD0..=0xD8 | 0x01) {
            continue;
        }
        let mut len_buf = [0u8; 2];
        if file.read_exact(&mut len_buf).is_err() {
            return Ok(None);
        }
        let len = u16::from_be_bytes(len_buf) as usize;
        if len < 2 {
            return Ok(None);
        }
        let payload_len = len - 2;
        if marker[1] == 0xE1 && (6..=MAX_HEADER_BYTES).contains(&payload_len) {
            let mut payload = vec![0u8; payload_len];
            if file.read_exact(&mut payload).is_err() {
                return Ok(None);
            }
            if payload.starts_with(b"Exif\0\0") {
                return Ok(Some(payload[6..].to_vec()));
            }
            inspected += payload_len;
        } else {
            file.seek(SeekFrom::Current(payload_len as i64))?;
            inspected += payload_len;
        }
    }
    Ok(None)
}

fn read_webp_exif(file: &mut File) -> Result<Option<Vec<u8>>> {
    let mut header = [0u8; 12];
    if file.read_exact(&mut header).is_err()
        || &header[0..4] != b"RIFF"
        || &header[8..12] != b"WEBP"
    {
        return Ok(None);
    }
    let mut inspected = 12usize;
    while inspected < MAX_HEADER_BYTES * 4 {
        let mut chunk = [0u8; 8];
        if file.read_exact(&mut chunk).is_err() {
            return Ok(None);
        }
        let len = u32::from_le_bytes([chunk[4], chunk[5], chunk[6], chunk[7]]) as usize;
        let padded = len + (len & 1);
        if &chunk[0..4] == b"EXIF" && (8..=MAX_HEADER_BYTES).contains(&len) {
            let mut payload = vec![0u8; len];
            if file.read_exact(&mut payload).is_err() {
                return Ok(None);
            }
            let data = payload.strip_prefix(b"Exif\0\0").unwrap_or(&payload);
            return Ok(Some(data.to_vec()));
        }
        file.seek(SeekFrom::Current(padded as i64))?;
        inspected += 8 + padded;
    }
    Ok(None)
}

fn read_png_exif(file: &mut File) -> Result<Option<Vec<u8>>> {
    let mut sig = [0u8; 8];
    if file.read_exact(&mut sig).is_err() || sig != *b"\x89PNG\r\n\x1a\n" {
        return Ok(None);
    }
    let mut inspected = 8usize;
    while inspected < MAX_HEADER_BYTES * 4 {
        let mut head = [0u8; 8];
        if file.read_exact(&mut head).is_err() {
            return Ok(None);
        }
        let len = u32::from_be_bytes([head[0], head[1], head[2], head[3]]) as usize;
        let kind = &head[4..8];
        if kind == b"eXIf" && (8..=MAX_HEADER_BYTES).contains(&len) {
            let mut payload = vec![0u8; len];
            if file.read_exact(&mut payload).is_err() {
                return Ok(None);
            }
            return Ok(Some(payload));
        }
        if kind == b"IEND" {
            return Ok(None);
        }
        file.seek(SeekFrom::Current((len + 4) as i64))?;
        inspected += 12 + len;
    }
    Ok(None)
}

#[derive(Clone, Copy)]
struct Reader<'a> {
    data: &'a [u8],
    le: bool,
}

impl<'a> Reader<'a> {
    fn u16(&self, off: usize) -> Option<u16> {
        let s = self.data.get(off..off + 2)?;
        Some(if self.le {
            u16::from_le_bytes([s[0], s[1]])
        } else {
            u16::from_be_bytes([s[0], s[1]])
        })
    }
    fn u32(&self, off: usize) -> Option<u32> {
        let s = self.data.get(off..off + 4)?;
        Some(if self.le {
            u32::from_le_bytes([s[0], s[1], s[2], s[3]])
        } else {
            u32::from_be_bytes([s[0], s[1], s[2], s[3]])
        })
    }
    fn rational(&self, off: usize) -> Option<(u32, u32)> {
        Some((self.u32(off)?, self.u32(off + 4)?))
    }
    fn ascii(&self, entry_off: usize, count: usize) -> Option<String> {
        let start = if count <= 4 {
            entry_off + 8
        } else {
            self.u32(entry_off + 8)? as usize
        };
        let end = start.checked_add(count)?;
        let raw = self.data.get(start..end)?;
        let trimmed = raw.split(|&b| b == 0).next().unwrap_or(raw);
        let text = String::from_utf8_lossy(trimmed).trim().to_owned();
        (!text.is_empty()).then_some(text)
    }
    fn scalar_u32(&self, entry_off: usize, field_type: u16) -> Option<u32> {
        match field_type {
            3 => self.u16(entry_off + 8).map(u32::from),
            4 => self.u32(entry_off + 8),
            _ => None,
        }
    }
    fn first_rational(
        &self,
        entry_off: usize,
        field_type: u16,
        count: usize,
    ) -> Option<(u32, u32)> {
        if field_type != 5 || count == 0 {
            return None;
        }
        let off = self.u32(entry_off + 8)? as usize;
        self.rational(off)
    }
    fn gps_coord(&self, entry_off: usize, field_type: u16, count: usize) -> Option<f64> {
        if field_type != 5 || count < 3 {
            return None;
        }
        let off = self.u32(entry_off + 8)? as usize;
        let (dn, dd) = self.rational(off)?;
        let (mn, md) = self.rational(off + 8)?;
        let (sn, sd) = self.rational(off + 16)?;
        if dd == 0 || md == 0 || sd == 0 {
            return None;
        }
        let val = (dn as f64 / dd as f64)
            + (mn as f64 / md as f64) / 60.0
            + (sn as f64 / sd as f64) / 3600.0;
        val.is_finite().then_some(val)
    }
}

fn parse_exif_date(raw: &str) -> String {
    // Standard format: "YYYY:MM:DD HH:MM:SS" -> "YYYY-MM-DD HH:MM:SS"
    let b = raw.as_bytes();
    if b.len() >= 10 && b[4] == b':' && b[7] == b':' {
        let mut s = raw.to_owned();
        // SAFETY: replacing ASCII ':' at known ASCII boundaries with ASCII '-'.
        unsafe {
            let bytes = s.as_bytes_mut();
            bytes[4] = b'-';
            bytes[7] = b'-';
        }
        return s.chars().take(19).collect();
    }
    raw.to_owned()
}

pub fn parse_tiff(data: &[u8]) -> Option<ExifInfo> {
    if data.len() < 8 {
        return None;
    }
    let le = match &data[0..2] {
        b"II" => true,
        b"MM" => false,
        _ => return None,
    };
    let r = Reader { data, le };
    if r.u16(2)? != 42 {
        return None;
    }
    let ifd0 = r.u32(4)? as usize;
    let mut info = ExifInfo::default();
    let mut make = String::new();
    let mut model = String::new();
    let mut exif_ifd = None;
    let mut gps_ifd = None;
    let mut datetime_fallback = String::new();

    visit_ifd(r, ifd0, |tag, field_type, count, off| match tag {
        0x010F => {
            if let Some(s) = r.ascii(off, count) {
                make = s;
            }
        }
        0x0110 => {
            if let Some(s) = r.ascii(off, count) {
                model = s;
            }
        }
        0x0112 => {
            if let Some(v) = r.scalar_u32(off, field_type) {
                info.orientation = u16::try_from(v).ok();
            }
        }
        0x0132 => {
            if let Some(s) = r.ascii(off, count) {
                datetime_fallback = parse_exif_date(&s);
            }
        }
        0x8769 => exif_ifd = r.u32(off + 8).map(|v| v as usize),
        0x8825 => gps_ifd = r.u32(off + 8).map(|v| v as usize),
        _ => {}
    });

    if let Some(sub) = exif_ifd {
        visit_ifd(r, sub, |tag, field_type, count, off| match tag {
            0x829A => {
                if let Some((n, d)) = r.first_rational(off, field_type, count)
                    && n > 0
                    && d > 0
                {
                    let sec = n as f64 / d as f64;
                    info.exposure = if sec >= 1.0 {
                        format!("{sec:.1} s")
                    } else {
                        let denom = (d as f64 / n as f64).round() as u64;
                        format!("1/{} s", denom.max(1))
                    };
                }
            }
            0x829D => {
                if let Some((n, d)) = r.first_rational(off, field_type, count)
                    && d > 0
                    && n > 0
                {
                    info.f_number = Some((n as f64 / d as f64 * 10.0).round() / 10.0);
                }
            }
            0x8827 => {
                if let Some(v) = r.scalar_u32(off, field_type) {
                    info.iso = Some(v);
                }
            }
            0x9003 => {
                if let Some(s) = r.ascii(off, count) {
                    info.taken = parse_exif_date(&s);
                }
            }
            0x920A => {
                if let Some((n, d)) = r.first_rational(off, field_type, count)
                    && d > 0
                    && n > 0
                {
                    info.focal_mm = Some((n as f64 / d as f64 * 10.0).round() / 10.0);
                }
            }
            0xA002 => info.width = r.scalar_u32(off, field_type),
            0xA003 => info.height = r.scalar_u32(off, field_type),
            _ => {}
        });
    }

    if let Some(sub) = gps_ifd {
        let mut lat = None;
        let mut lon = None;
        let mut lat_ref = 'N';
        let mut lon_ref = 'E';
        visit_ifd(r, sub, |tag, field_type, count, off| match tag {
            0x0001 => {
                if let Some(s) = r.ascii(off, count)
                    && let Some(c) = s.chars().next()
                {
                    lat_ref = c.to_ascii_uppercase();
                }
            }
            0x0002 => lat = r.gps_coord(off, field_type, count),
            0x0003 => {
                if let Some(s) = r.ascii(off, count)
                    && let Some(c) = s.chars().next()
                {
                    lon_ref = c.to_ascii_uppercase();
                }
            }
            0x0004 => lon = r.gps_coord(off, field_type, count),
            _ => {}
        });
        if let (Some(mut la), Some(mut lo)) = (lat, lon) {
            if lat_ref == 'S' {
                la = -la;
            }
            if lon_ref == 'W' {
                lo = -lo;
            }
            if (-90.0..=90.0).contains(&la) && (-180.0..=180.0).contains(&lo) {
                info.gps = Some((
                    (la * 100_000.0).round() / 100_000.0,
                    (lo * 100_000.0).round() / 100_000.0,
                ));
            }
        }
    }

    if info.taken.is_empty() {
        info.taken = datetime_fallback;
    }
    info.camera = if !make.is_empty() && !model.is_empty() {
        if model.to_lowercase().starts_with(&make.to_lowercase()) {
            model
        } else {
            format!("{make} {model}")
        }
    } else if !model.is_empty() {
        model
    } else {
        make
    };

    let empty = info.camera.is_empty()
        && info.taken.is_empty()
        && info.exposure.is_empty()
        && info.f_number.is_none()
        && info.iso.is_none()
        && info.focal_mm.is_none()
        && info.width.is_none()
        && info.height.is_none()
        && info.orientation.is_none()
        && info.gps.is_none();
    (!empty).then_some(info)
}

fn visit_ifd(r: Reader<'_>, offset: usize, mut f: impl FnMut(u16, u16, usize, usize)) {
    let Some(count) = r.u16(offset) else {
        return;
    };
    let n = (count as usize).min(MAX_IFD_ENTRIES);
    for i in 0..n {
        let Some(entry_off) = offset.checked_add(2 + i * 12) else {
            break;
        };
        let (Some(tag), Some(field_type), Some(cnt)) =
            (r.u16(entry_off), r.u16(entry_off + 2), r.u32(entry_off + 4))
        else {
            break;
        };
        f(tag, field_type, cnt as usize, entry_off);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn push_entry(buf: &mut Vec<u8>, tag: u16, ty: u16, cnt: u32, val: [u8; 4]) {
        buf.extend_from_slice(&tag.to_le_bytes());
        buf.extend_from_slice(&ty.to_le_bytes());
        buf.extend_from_slice(&cnt.to_le_bytes());
        buf.extend_from_slice(&val);
    }

    #[test]
    fn parses_synthetic_little_endian_exif_and_jpeg() {
        let mut tiff = Vec::new();
        tiff.extend_from_slice(b"II");
        tiff.extend_from_slice(&42u16.to_le_bytes());
        tiff.extend_from_slice(&8u32.to_le_bytes());
        let data_off = 8u32 + 2 + 3 * 12 + 4; // 50
        let exif_off = data_off + 16; // 66
        let exif_data = exif_off + 2 + 4 * 12 + 4; // 120
        tiff.extend_from_slice(&3u16.to_le_bytes());
        push_entry(&mut tiff, 0x010F, 2, 5, data_off.to_le_bytes());
        push_entry(&mut tiff, 0x0110, 2, 6, (data_off + 8).to_le_bytes());
        push_entry(&mut tiff, 0x8769, 4, 1, exif_off.to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(tiff.len(), data_off as usize);
        tiff.extend_from_slice(b"Sony\0\0\0\0");
        tiff.extend_from_slice(b"A7 IV\0\0\0");
        assert_eq!(tiff.len(), exif_off as usize);
        tiff.extend_from_slice(&4u16.to_le_bytes());
        push_entry(&mut tiff, 0x829D, 5, 1, exif_data.to_le_bytes());
        push_entry(&mut tiff, 0x8827, 3, 1, [0x20, 0x03, 0, 0]); // ISO 800
        push_entry(&mut tiff, 0x9003, 2, 20, (exif_data + 8).to_le_bytes());
        push_entry(&mut tiff, 0x920A, 5, 1, (exif_data + 28).to_le_bytes());
        tiff.extend_from_slice(&0u32.to_le_bytes());
        assert_eq!(tiff.len(), exif_data as usize);
        tiff.extend_from_slice(&28u32.to_le_bytes());
        tiff.extend_from_slice(&10u32.to_le_bytes());
        tiff.extend_from_slice(b"2026:08:15 14:30:00\0");
        tiff.extend_from_slice(&50u32.to_le_bytes());
        tiff.extend_from_slice(&1u32.to_le_bytes());

        let parsed = parse_tiff(&tiff).expect("exif parsed");
        assert_eq!(parsed.camera, "Sony A7 IV");
        assert_eq!(parsed.iso, Some(800));
        assert_eq!(parsed.f_number, Some(2.8));
        assert_eq!(parsed.focal_mm, Some(50.0));
        assert_eq!(parsed.taken, "2026-08-15 14:30:00");

        let mut jpeg = vec![0xFF, 0xD8, 0xFF, 0xE1];
        let payload_len = (2 + 6 + tiff.len()) as u16;
        jpeg.extend_from_slice(&payload_len.to_be_bytes());
        jpeg.extend_from_slice(b"Exif\0\0");
        jpeg.extend_from_slice(&tiff);
        jpeg.extend_from_slice(&[0xFF, 0xD9]);
        let dir = tempfile::tempdir().unwrap();
        let file = dir.path().join("shot.jpg");
        std::fs::write(&file, jpeg).unwrap();
        let from_file = read_path(&file, "jpg").unwrap().unwrap();
        assert_eq!(from_file, parsed);
    }

    #[test]
    fn handles_malformed_inputs_without_panicking() {
        assert!(parse_tiff(&[]).is_none());
        assert!(parse_tiff(b"II*\0\xff\xff\xff\xff").is_none());
        assert!(parse_tiff(b"MM\0*\0\0\0\x08\xff\xff").is_none());
    }
}
