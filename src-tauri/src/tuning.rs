use anyhow::Result;
use contracts::{PowerMode, Tuning};
use rusqlite::Connection;
use std::collections::BTreeMap;
use windows_sys::Win32::System::{
    Power::{GetSystemPowerStatus, SYSTEM_POWER_STATUS},
    SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX},
};

pub fn detect(monitor: Option<&tauri::Monitor>) -> Tuning {
    let mut ram = MEMORYSTATUSEX {
        dwLength: size_of::<MEMORYSTATUSEX>() as u32,
        ..Default::default()
    };
    let mut power = SYSTEM_POWER_STATUS::default();
    // SAFETY: both Win32 functions synchronously fill initialized stack structures.
    let has_ram = unsafe { GlobalMemoryStatusEx(&mut ram) } != 0;
    let has_power = unsafe { GetSystemPowerStatus(&mut power) } != 0;
    choose(
        Tuning {
            threads: std::thread::available_parallelism().map_or(2, usize::from),
            memory_mib: has_ram.then_some(ram.ullTotalPhys >> 20),
            free_mib: has_ram.then_some(ram.ullAvailPhys >> 20),
            on_battery: has_power && power.ACLineStatus == 0,
            saver: has_power && power.SystemStatusFlag == 1,
            scale_percent: monitor.map_or(100, |m| (m.scale_factor() * 100.).round() as u32),
            ..Default::default()
        },
        monitor.map_or(1600, |m| m.work_area().size.width),
    )
}

fn choose(mut p: Tuning, screen_width: u32) -> Tuning {
    let free = p.free_mib.unwrap_or(2048);
    let total = p.memory_mib.unwrap_or(4096);
    // Bound peak decoder memory even on machines with many logical processors.
    p.mode = if p.saver || p.on_battery || p.threads <= 2 || free < 2048 || total < 4096 {
        PowerMode::Economy
    } else if p.threads >= 8 && free >= 6144 && total >= 12288 {
        PowerMode::Fast
    } else {
        PowerMode::Balanced
    };
    let (workers, cache, entries, page, search, preview, watch, max_px, thumb) = match p.mode {
        PowerMode::Economy => (1, 4, 144, 512, 200, 155, 3000, 1024, 144),
        PowerMode::Balanced => (1, 10, 320, 1024, 135, 100, 1800, 1400, 192),
        PowerMode::Fast => (
            if p.threads >= 12 { 3 } else { 2 },
            20,
            640,
            2048,
            95,
            65,
            1400,
            1600,
            240,
        ),
    };
    p.workers = workers;
    p.cache_mib = cache;
    p.cache_entries = entries;
    p.page_size = page;
    p.search_ms = search;
    p.preview_ms = preview;
    p.watch_ms = watch;
    p.preview_px = screen_width.clamp(800, max_px);
    p.thumbnail_px = (144 * p.scale_percent.clamp(100, 300) / 100).min(thumb);
    p
}

pub fn configure(db: &Connection, p: &Tuning) -> Result<()> {
    // Negative SQLite cache_size values are KiB limits, scoped to this connection.
    let kib = match p.mode {
        PowerMode::Economy => 2048,
        PowerMode::Balanced => 4096,
        PowerMode::Fast => 8192,
    };
    db.pragma_update(None, "cache_size", -kib)?;
    db.pragma_update(Some("catalog"), "cache_size", -kib)?;
    Ok(())
}

pub fn saved(db: &Connection) -> Result<BTreeMap<String, String>> {
    let mut stmt = db.prepare(
        "SELECT k,v FROM prefs WHERE k IN ('settings','@pins','@recent','@shelf','smart','folders','folder-colors','folder-icons','wallpaper','@session','cache_mib')",
    )?;
    Ok(stmt
        .query_map([], |r| Ok((r.get(0)?, r.get(1)?)))?
        .collect::<rusqlite::Result<_>>()?)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn fast() -> Tuning {
        Tuning {
            threads: 16,
            memory_mib: Some(28000),
            free_mib: Some(9000),
            scale_percent: 175,
            ..Default::default()
        }
    }
    #[test]
    fn pressure_and_power_win_over_cpu() {
        let base = choose(fast(), 3840);
        assert_eq!(base.mode, PowerMode::Fast);
        assert_eq!(
            (base.workers, base.preview_px, base.thumbnail_px),
            (3, 1600, 240)
        );
        for input in [
            Tuning {
                saver: true,
                ..fast()
            },
            Tuning {
                on_battery: true,
                ..fast()
            },
            Tuning {
                free_mib: Some(400),
                ..fast()
            },
            Tuning {
                threads: 2,
                ..fast()
            },
        ] {
            let p = choose(input, 1920);
            assert_eq!(p.mode, PowerMode::Economy);
            assert_eq!(p.workers, 1);
            assert!(p.page_size < base.page_size && p.cache_mib < base.cache_mib);
        }
    }
    #[test]
    fn fallback_and_current_machine() {
        let fallback = choose(
            Tuning {
                threads: 4,
                ..Default::default()
            },
            0,
        );
        assert_eq!(fallback.mode, PowerMode::Balanced);
        assert_eq!(fallback.preview_px, 800);
        let auto = detect(None);
        assert!((1..=3).contains(&auto.workers));
        println!("Host tuning {auto:?}");
    }
    #[test]
    fn settings_are_read_only() {
        let db = Connection::open_in_memory().unwrap();
        db.execute_batch("ATTACH ':memory:' AS catalog; CREATE TABLE prefs(k TEXT,v TEXT); INSERT INTO prefs VALUES('settings','custom'),('private','untouched');").unwrap();
        configure(&db, &choose(fast(), 1600)).unwrap();
        assert_eq!(
            saved(&db).unwrap(),
            BTreeMap::from([("settings".into(), "custom".into())])
        );
        assert_eq!(
            db.query_row("PRAGMA catalog.cache_size", [], |r| r.get::<_, i32>(0))
                .unwrap(),
            -8192
        );
        assert_eq!(db.total_changes(), 2);
    }
}
