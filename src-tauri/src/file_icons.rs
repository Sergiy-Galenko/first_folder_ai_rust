//! Read icons as data on a blocking worker. Never launch or resolve a shortcut.
use base64::{Engine, engine::general_purpose::STANDARD};
use image::{ExtendedColorType, ImageEncoder, codecs::png::PngEncoder};
use std::{mem::size_of, os::windows::fs::MetadataExt, ptr};
use windows::{
    Win32::{
        Graphics::Gdi::*,
        Storage::FileSystem::{FILE_ATTRIBUTE_NORMAL, GetDriveTypeW},
        System::Com::*,
        UI::{
            Shell::*,
            WindowsAndMessaging::{DI_NORMAL, DestroyIcon, DrawIconEx, HICON},
        },
    },
    core::{HSTRING, Interface},
};

const SIZE: i32 = 96;
struct Apartment;
impl Apartment {
    fn enter() -> Option<Self> {
        unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().ok()? };
        Some(Self)
    }
}
impl Drop for Apartment {
    fn drop(&mut self) {
        unsafe { CoUninitialize() };
    }
}

struct Icon(HICON);
impl Drop for Icon {
    fn drop(&mut self) {
        unsafe {
            let _ = DestroyIcon(self.0);
        }
    }
}

pub fn load(keys: &[String]) -> Vec<Option<String>> {
    let Some(_com) = Apartment::enter() else {
        return vec![None; keys.len()];
    };
    let mut generic = None;
    keys.iter()
        .map(|key| {
            let icon = if key.starts_with('.') {
                let (icon, index) = association(key)?;
                let blank = generic.get_or_insert_with(|| {
                    association(".viter-unregistered-94eb9").map(|(_, i)| i)
                });
                if *blank == Some(index) {
                    return None;
                }
                icon
            } else {
                embedded(key)?
            };
            png(icon.0)
        })
        .collect()
}

// USEFILEATTRIBUTES asks for a type registration without opening a real document.
fn association(ext: &str) -> Option<(Icon, i32)> {
    if !(2..=48).contains(&ext.len())
        || !ext.starts_with('.')
        || !ext[1..]
            .bytes()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'+'))
    {
        return None;
    }
    let mut info = SHFILEINFOW::default();
    let ok = unsafe {
        SHGetFileInfoW(
            &HSTRING::from(format!("viter{ext}")),
            FILE_ATTRIBUTE_NORMAL,
            Some(&mut info),
            size_of::<SHFILEINFOW>() as u32,
            SHGFI_USEFILEATTRIBUTES | SHGFI_ICON | SHGFI_LARGEICON | SHGFI_SYSICONINDEX,
        )
    };
    if ok == 0 || info.hIcon.0.is_null() {
        return None;
    }
    Some((Icon(info.hIcon), info.iIcon))
}

fn local_format(path: &str) -> Option<String> {
    let file = crate::platform::path(path).ok()?;
    if path.as_bytes().get(1..3) != Some(b":\\") {
        return None;
    }
    let ext = file.extension()?.to_str()?.to_ascii_lowercase();
    if !matches!(
        ext.as_str(),
        "ico" | "exe" | "dll" | "cpl" | "scr" | "icl" | "lnk"
    ) {
        return None;
    }
    if !matches!(
        unsafe { GetDriveTypeW(&HSTRING::from(path.get(..3)?)) },
        2 | 3 | 6
    ) {
        return None;
    }
    let meta = file.symlink_metadata().ok()?;
    // Avoid links, offline files and placeholders that require a cloud download.
    if !meta.is_file() || meta.file_attributes() & (0x400 | 0x1000 | 0x40000 | 0x400000) != 0 {
        return None;
    }
    Some(ext)
}

fn shortcut(path: &str) -> Option<(String, i32)> {
    let mut buf = vec![0u16; 32768];
    let mut index = 0;
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        file.Load(&HSTRING::from(path), STGM_READ).ok()?;
        if link.GetIconLocation(&mut buf, &mut index).is_err() || buf[0] == 0 {
            index = 0;
            link.GetPath(&mut buf, ptr::null_mut(), SLGP_RAWPATH.0 as u32)
                .ok()?;
        }
    }
    let target = String::from_utf16(&buf[..buf.iter().position(|&c| c == 0)?]).ok()?;
    if local_format(&target)? == "lnk" {
        return None;
    }
    Some((target, index))
}

fn embedded(path: &str) -> Option<Icon> {
    let (path, index) = if local_format(path)? == "lnk" {
        shortcut(path)?
    } else {
        (path.to_owned(), 0)
    };
    let mut h = HICON::default();
    unsafe {
        SHDefExtractIconW(
            &HSTRING::from(path),
            index,
            0,
            Some(&mut h),
            None,
            SIZE as u32,
        )
        .ok()
        .ok()?;
    }
    if h.0.is_null() {
        return None;
    }
    Some(Icon(h))
}

fn png(icon: HICON) -> Option<String> {
    let info = BITMAPINFO {
        bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32,
            biWidth: SIZE,
            biHeight: -SIZE,
            biPlanes: 1,
            biBitCount: 32,
            biCompression: BI_RGB.0,
            ..Default::default()
        },
        ..Default::default()
    };
    // Render over two backgrounds to recover alpha even for legacy AND masks.
    // The DC and bitmap live only for the two draws and are freed on errors too.
    let (mut pixels, white) = unsafe {
        let dc = CreateCompatibleDC(None);
        if dc.0.is_null() {
            return None;
        }
        let mut bits = ptr::null_mut();
        let Ok(bitmap) = CreateDIBSection(Some(dc), &info, DIB_RGB_COLORS, &mut bits, None, 0)
        else {
            let _ = DeleteDC(dc);
            return None;
        };
        let old = SelectObject(dc, bitmap.into());
        let draw = |color: u8| -> Option<Vec<u8>> {
            if old.0.is_null() || bits.is_null() {
                return None;
            }
            let len = (SIZE * SIZE * 4) as usize;
            ptr::write_bytes(bits.cast::<u8>(), color, len);
            DrawIconEx(dc, 0, 0, icon, SIZE, SIZE, 0, None, DI_NORMAL).ok()?;
            if !GdiFlush().as_bool() {
                return None;
            }
            Some(std::slice::from_raw_parts(bits.cast::<u8>(), len).to_vec())
        };
        let pair = draw(0).zip(draw(255));
        let _ = SelectObject(dc, old);
        let _ = DeleteObject(bitmap.into());
        let _ = DeleteDC(dc);
        pair?
    };
    let mut visible = false;
    for (pixel, bg) in pixels.chunks_exact_mut(4).zip(white.chunks_exact(4)) {
        let alpha = 255 - bg[0].saturating_sub(pixel[0]);
        pixel[3] = alpha;
        if alpha > 0 {
            visible = true;
            pixel.swap(0, 2);
            for channel in &mut pixel[..3] {
                *channel = ((u32::from(*channel) * 255 / u32::from(alpha)).min(255)) as u8;
            }
        }
    }
    if !visible {
        return None;
    }
    let mut png = Vec::new();
    PngEncoder::new(&mut png)
        .write_image(&pixels, SIZE as u32, SIZE as u32, ExtendedColorType::Rgba8)
        .ok()?;
    Some(format!("data:image/png;base64,{}", STANDARD.encode(png)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ignores_invalid_and_unregistered_sources() {
        assert!(
            load(&[
                r"\\remote\path\file.exe".into(),
                r"C:\bad.exe:stream".into(),
                "relative.ico".into(),
                ".bad/extension".into(),
                ".viter-unregistered-df374".into()
            ])
            .iter()
            .all(Option::is_none)
        );
    }

    #[test]
    fn loads_ico_and_shortcut_without_launching() {
        let _com = Apartment::enter().unwrap();
        let dir = std::env::temp_dir().join(format!("viter-icons-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let ico = dir.join("Тест.ico");
        let lnk = dir.join("Тест.lnk");
        std::fs::write(&ico, include_bytes!("../icons/viter-files.ico")).unwrap();
        let exe = std::env::current_exe().unwrap();
        unsafe {
            let link: IShellLinkW =
                CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
            link.SetPath(&HSTRING::from(exe.as_path())).unwrap();
            link.SetIconLocation(&HSTRING::from(ico.as_path()), 0)
                .unwrap();
            let file: IPersistFile = link.cast().unwrap();
            file.Save(&HSTRING::from(lnk.as_path()), true).unwrap();
        }
        let icons = load(&[ico.display().to_string(), lnk.display().to_string()]);
        std::fs::remove_file(ico).unwrap();
        std::fs::remove_file(lnk).unwrap();
        std::fs::remove_dir(dir).unwrap();
        let data = icons[0]
            .as_ref()
            .unwrap()
            .strip_prefix("data:image/png;base64,")
            .unwrap();
        let image = image::load_from_memory(&STANDARD.decode(data).unwrap())
            .unwrap()
            .to_rgba8();
        assert_eq!(image.dimensions(), (96, 96));
        assert!(image.pixels().any(|p| p[3] == 0));
        assert!(image.pixels().any(|p| p[3] > 200));
        assert!(icons[0] == icons[1]);
    }
}
