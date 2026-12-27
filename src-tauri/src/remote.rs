//! Built-in remote server client (SFTP / FTP / FTPS / WebDAV) using Windows'
//! system `curl.exe` and `roxmltree` — zero extra crate dependencies.
//! Passwords are never saved to SQLite; only profile metadata (and optional SSH key path).
use crate::platform;
use anyhow::{Context, Result, bail, ensure};
use contracts::{RemoteEntry, RemoteProfile};
use rusqlite::{Connection, OptionalExtension, params};
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Stdio},
};

const CREATE_NO_WINDOW: u32 = 0x0800_0000;
const PROFILES_KEY: &str = "remote.profiles";

pub fn list_profiles(db: &Connection) -> Result<Vec<RemoteProfile>> {
    let raw = db
        .query_row("SELECT v FROM prefs WHERE k=?", [PROFILES_KEY], |r| {
            r.get::<_, String>(0)
        })
        .optional()?
        .unwrap_or_default();
    if raw.is_empty() {
        return Ok(Vec::new());
    }
    Ok(serde_json::from_str(&raw).unwrap_or_default())
}

pub fn save_profile(db: &Connection, mut profile: RemoteProfile) -> Result<Vec<RemoteProfile>> {
    validate_profile(&profile)?;
    if profile.id.trim().is_empty() {
        profile.id = format!(
            "rem-{}",
            chrono::Utc::now().timestamp_nanos_opt().unwrap_or(0)
        );
    }
    let mut list = list_profiles(db)?;
    if let Some(existing) = list.iter_mut().find(|p| p.id == profile.id) {
        *existing = profile;
    } else {
        ensure!(list.len() < 64, "Limit");
        list.push(profile);
    }
    db.execute(
        "INSERT OR REPLACE INTO prefs VALUES(?,?)",
        params![PROFILES_KEY, serde_json::to_string(&list)?],
    )?;
    Ok(list)
}

pub fn delete_profile(db: &Connection, id: &str) -> Result<Vec<RemoteProfile>> {
    let mut list = list_profiles(db)?;
    list.retain(|p| p.id != id);
    db.execute(
        "INSERT OR REPLACE INTO prefs VALUES(?,?)",
        params![PROFILES_KEY, serde_json::to_string(&list)?],
    )?;
    Ok(list)
}

fn validate_profile(p: &RemoteProfile) -> Result<()> {
    ensure!(!p.name.trim().is_empty() && p.name.len() <= 128, "Name");
    let url = p.url.trim();
    let ok = match p.protocol.as_str() {
        "sftp" => url.starts_with("sftp://"),
        "ftp" => url.starts_with("ftp://"),
        "ftps" => url.starts_with("ftps://") || url.starts_with("ftp://"),
        "webdav" => url.starts_with("https://") || url.starts_with("http://"),
        _ => false,
    };
    ensure!(ok, "Некоректний URL для протоколу|Invalid URL for protocol");
    ensure!(
        !url.contains(['\r', '\n', '\0']) && !p.user.contains(['\r', '\n', '\0']),
        "Invalid characters"
    );
    Ok(())
}

fn build_url(profile: &RemoteProfile, remote_path: &str) -> String {
    let base = profile.url.trim().trim_end_matches('/');
    let rel = remote_path.trim().trim_start_matches('/');
    if rel.is_empty() {
        format!("{base}/")
    } else {
        format!("{base}/{rel}")
    }
}

fn curl_base(profile: &RemoteProfile, password: &str) -> Result<Command> {
    validate_profile(profile)?;
    let system = PathBuf::from(std::env::var_os("SystemRoot").context("Windows")?);
    let mut cmd = Command::new(system.join("System32/curl.exe"));
    cmd.creation_flags(CREATE_NO_WINDOW)
        .args([
            "-q",
            "--silent",
            "--show-error",
            "--connect-timeout",
            "12",
            "--max-time",
            "120",
        ])
        .stdin(Stdio::null());
    if !profile.user.is_empty() {
        let cred = if password.is_empty() {
            profile.user.clone()
        } else {
            format!("{}:{password}", profile.user)
        };
        cmd.args(["-u", &cred]);
    }
    if profile.protocol == "sftp" && !profile.key_path.trim().is_empty() {
        cmd.args(["--key", profile.key_path.trim()]);
    }
    if profile.protocol == "ftps" {
        cmd.arg("--ssl-reqd");
    }
    Ok(cmd)
}

pub fn list_dir(
    profile: &RemoteProfile,
    remote_path: &str,
    password: &str,
) -> Result<Vec<RemoteEntry>> {
    let url = build_url(profile, remote_path);
    let mut cmd = curl_base(profile, password)?;
    if profile.protocol == "webdav" {
        cmd.args(["-X", "PROPFIND", "-H", "Depth: 1", &url]);
    } else {
        cmd.arg(&url);
    }
    let out = cmd.output()?;
    if !out.status.success() {
        let err = String::from_utf8_lossy(&out.stderr).trim().to_owned();
        bail!(if err.is_empty() {
            "Помилка підключення|Connection failed".to_owned()
        } else {
            err
        });
    }
    let body = String::from_utf8_lossy(&out.stdout);
    let base_rel = remote_path.trim().trim_matches('/');
    let mut entries = if profile.protocol == "webdav" {
        parse_webdav_xml(&body, base_rel)?
    } else {
        parse_ls_listing(&body, base_rel)
    };
    entries.sort_by(|a, b| {
        b.dir
            .cmp(&a.dir)
            .then_with(|| natord::compare(&a.name, &b.name))
    });
    Ok(entries)
}

pub fn parse_webdav_xml(xml: &str, base_rel: &str) -> Result<Vec<RemoteEntry>> {
    let doc = roxmltree::Document::parse(xml)
        .map_err(|e| anyhow::anyhow!("Некоректна відповідь WebDAV XML: {e}"))?;
    let mut out = Vec::new();
    let mut first = true;
    for node in doc.descendants().filter(|n| n.has_tag_name("response")) {
        // First <response> in WebDAV Depth: 1 is typically the requested collection itself.
        if first {
            first = false;
            continue;
        }
        let href = node
            .descendants()
            .find(|n| n.has_tag_name("href"))
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim();
        let display = node
            .descendants()
            .find(|n| n.has_tag_name("displayname"))
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim();
        let is_dir = node.descendants().any(|n| n.has_tag_name("collection"));
        let size = (!is_dir)
            .then(|| {
                node.descendants()
                    .find(|n| n.has_tag_name("getcontentlength"))
                    .and_then(|n| n.text())
                    .and_then(|t| t.trim().parse::<u64>().ok())
            })
            .flatten();
        let modified = node
            .descendants()
            .find(|n| n.has_tag_name("getlastmodified"))
            .and_then(|n| n.text())
            .unwrap_or("")
            .trim()
            .to_owned();
        let name = if !display.is_empty() {
            display.to_owned()
        } else {
            href.trim_end_matches('/')
                .rsplit('/')
                .next()
                .unwrap_or("")
                .to_owned()
        };
        if name.is_empty() || name == "." || name == ".." {
            continue;
        }
        let path = if base_rel.is_empty() {
            name.clone()
        } else {
            format!("{base_rel}/{name}")
        };
        out.push(RemoteEntry {
            name,
            path,
            dir: is_dir,
            size,
            modified,
        });
    }
    Ok(out)
}

pub fn parse_ls_listing(text: &str, base_rel: &str) -> Vec<RemoteEntry> {
    let mut out = Vec::new();
    for line in text.lines() {
        let trimmed = line.trim();
        if trimmed.is_empty() || trimmed.starts_with("total ") {
            continue;
        }
        // Standard Unix `ls -l` style returned by FTP/SFTP servers.
        let parts: Vec<&str> = trimmed.split_whitespace().collect();
        let (dir, size, modified, name) = if parts.len() >= 9
            && parts[0].len() >= 10
            && matches!(parts[0].as_bytes()[0], b'd' | b'-' | b'l')
        {
            let is_dir = parts[0].starts_with('d');
            let sz = (!is_dir).then(|| parts[4].parse::<u64>().ok()).flatten();
            let date = format!("{} {} {}", parts[5], parts[6], parts[7]);
            let name = parts[8..].join(" ");
            (is_dir, sz, date, name)
        } else {
            // Simple `--list-only` fallback
            (false, None, String::new(), trimmed.to_owned())
        };
        if name == "." || name == ".." || name.is_empty() {
            continue;
        }
        let path = if base_rel.is_empty() {
            name.clone()
        } else {
            format!("{base_rel}/{name}")
        };
        out.push(RemoteEntry {
            name,
            path,
            dir,
            size,
            modified,
        });
    }
    out
}

pub fn download_file(
    profile: &RemoteProfile,
    remote_path: &str,
    local_dir: &str,
    password: &str,
) -> Result<String> {
    let target_dir = platform::path(local_dir)?;
    ensure!(target_dir.is_dir(), "Папку не знайдено • Folder missing");
    let file_name = remote_path
        .trim_end_matches('/')
        .rsplit('/')
        .next()
        .context("Invalid remote filename")?;
    ensure!(
        !file_name.is_empty() && !file_name.contains(['\\', ':', '\0']),
        "Invalid filename"
    );
    let dest = target_dir.join(file_name);
    ensure!(
        !dest.exists(),
        "Файл уже існує • Destination already exists"
    );
    let url = build_url(profile, remote_path);
    let out = curl_base(profile, password)?
        .args(["--fail", "-o"])
        .arg(&dest)
        .arg(&url)
        .output()?;
    if !out.status.success() {
        let _ = std::fs::remove_file(&dest);
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim().to_owned());
    }
    platform::string(&dest)
}

pub fn upload_file(
    profile: &RemoteProfile,
    local_path: &str,
    remote_dir: &str,
    password: &str,
) -> Result<String> {
    let src = platform::path(local_path)?;
    ensure!(src.is_file(), "Файл не знайдено • File missing");
    let name = src
        .file_name()
        .context("Filename")?
        .to_string_lossy()
        .to_string();
    let rel = if remote_dir.trim().is_empty() {
        name.clone()
    } else {
        format!("{}/{name}", remote_dir.trim().trim_matches('/'))
    };
    let url = build_url(profile, &rel);
    let out = curl_base(profile, password)?
        .args(["--fail", "-T"])
        .arg(src)
        .arg(&url)
        .output()?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(rel)
}

pub fn mkdir(profile: &RemoteProfile, remote_dir: &str, password: &str) -> Result<()> {
    let url = build_url(profile, remote_dir);
    let mut cmd = curl_base(profile, password)?;
    if profile.protocol == "webdav" {
        cmd.args(["--fail", "-X", "MKCOL", &url]);
    } else {
        let clean = remote_dir.trim().trim_matches('/');
        ensure!(
            !clean.is_empty() && !clean.contains(['"', '\r', '\n']),
            "Invalid folder"
        );
        cmd.args(["--fail", "--quote", &format!("MKD {clean}"), &url]);
    }
    let out = cmd.output()?;
    if !out.status.success() {
        bail!("{}", String::from_utf8_lossy(&out.stderr).trim());
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_ftp_and_webdav_listings() {
        let ls = "drwxr-xr-x 2 user group 4096 Jan 10 12:00 assets\n-rw-r--r-- 1 user group 2048 Feb 02 09:30 index.html\n";
        let items = parse_ls_listing(ls, "site");
        assert_eq!(items.len(), 2);
        assert!(items[0].dir && items[0].path == "site/assets");
        assert!(!items[1].dir && items[1].size == Some(2048));

        let xml = r#"<D:multistatus xmlns:D="DAV:">
            <D:response><D:href>/dav/</D:href><D:propstat><D:prop><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat></D:response>
            <D:response><D:href>/dav/docs/</D:href><D:propstat><D:prop><D:displayname>docs</D:displayname><D:resourcetype><D:collection/></D:resourcetype></D:prop></D:propstat></D:response>
            <D:response><D:href>/dav/report.pdf</D:href><D:propstat><D:prop><D:displayname>report.pdf</D:displayname><D:getcontentlength>4096</D:getcontentlength><D:getlastmodified>Thu, 24 Dec 2026</D:getlastmodified></D:prop></D:propstat></D:response>
        </D:multistatus>"#;
        let dav = parse_webdav_xml(xml, "").unwrap();
        assert_eq!(dav.len(), 2);
        assert!(dav[0].dir && dav[0].name == "docs");
        assert_eq!(dav[1].size, Some(4096));
    }

    #[test]
    fn rejects_invalid_protocols_and_saves_without_password() -> Result<()> {
        let tmp = tempfile::tempdir()?;
        let db = crate::catalog::database(&tmp.path().join("profile"))?;
        let bad = RemoteProfile {
            name: "bad".into(),
            protocol: "sftp".into(),
            url: "http://evil.example".into(),
            ..Default::default()
        };
        assert!(save_profile(&db, bad).is_err());

        let good = RemoteProfile {
            name: "Prod SFTP".into(),
            protocol: "sftp".into(),
            url: "sftp://example.com/var/www".into(),
            user: "deploy".into(),
            ..Default::default()
        };
        let saved = save_profile(&db, good)?;
        assert_eq!(saved.len(), 1);
        assert_eq!(delete_profile(&db, &saved[0].id)?.len(), 0);
        Ok(())
    }
}
