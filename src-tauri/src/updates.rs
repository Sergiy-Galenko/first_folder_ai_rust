//! User-initiated GitHub release downloads. No executable path or URL from the WebView.
use crate::platform;
use anyhow::{Context, Result, ensure};
use contracts::{UpdateFile, UpdateInfo};
use semver::Version;
use serde::Deserialize;
use sha2::{Digest, Sha256};
use std::{
    fs,
    io::{Read, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Child, Command, Stdio},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering},
    },
};

const API: &str =
    "https://api.github.com/repos/Sergiy-Galenko/first_folder_ai_rust/releases/latest";
const RELEASES: &str = "https://github.com/Sergiy-Galenko/first_folder_ai_rust/releases/download";
const MAX_SIZE: u64 = 256 << 20;
const NETWORK: &str = "Не вдалося отримати дані з GitHub. Перевірте мережу й повторіть спробу.|Could not reach GitHub. Check the network and retry.";
const CHANGED: &str = "Реліз змінився. Перевірте оновлення знову.|Release changed. Check again.";
const CANCELLED: &str = "Завантаження скасовано.|Download cancelled.";
const INTEGRITY: &str =
    "Файл не пройшов перевірку. Завантажте ще раз.|File verification failed. Download again.";

#[derive(Deserialize)]
struct Release {
    tag_name: String,
    draft: bool,
    prerelease: bool,
    assets: Vec<Asset>,
}
#[derive(Deserialize)]
struct Asset {
    name: String,
    state: String,
    size: u64,
    digest: Option<String>,
    browser_download_url: String,
}

fn curl() -> Result<Command> {
    let system = PathBuf::from(std::env::var_os("SystemRoot").context("Windows")?);
    let mut cmd = Command::new(system.join("System32/curl.exe"));
    cmd.creation_flags(0x08000000)
        .args([
            "-q",
            "--fail",
            "--silent",
            "--proto",
            "=https",
            "--proto-redir",
            "=https",
            "--connect-timeout",
            "10",
            "--user-agent",
            "Viter-Files-Windows",
        ])
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .stdout(Stdio::piped());
    Ok(cmd)
}

fn latest() -> Result<Release> {
    let response = curl()?
        .args(["--max-time", "20", "--max-filesize", "2097152", API])
        .output()
        .context(NETWORK)?;
    ensure!(
        response.status.success() && response.stdout.len() <= 2 << 20,
        NETWORK
    );
    serde_json::from_slice(&response.stdout).context(NETWORK)
}

fn filename(version: &str, installer: bool) -> String {
    let suffix = if installer { "-setup" } else { "" };
    format!("Viter-Files-{version}-x64{suffix}.exe")
}

impl Release {
    fn inspect(&self, current: &Version) -> Result<(UpdateInfo, Vec<&str>)> {
        ensure!(!self.draft && !self.prerelease, CHANGED);
        let tag = &self.tag_name;
        let version = Version::parse(tag.strip_prefix('v').unwrap_or(tag)).context(CHANGED)?;
        ensure!(version.pre.is_empty() && version.build.is_empty(), CHANGED);
        let newer = version.cmp_precedence(current).is_gt();
        let mut info = UpdateInfo {
            version: version.to_string(),
            newer,
            files: Vec::new(),
        };
        let mut urls = Vec::new();
        if newer {
            let candidates = [
                (false, filename(&info.version, false)),
                (false, "viter.exe".to_owned()),
                (true, filename(&info.version, true)),
                (true, format!("Viter.Files_{version}_x64-setup.exe")),
                (true, format!("Viter-Files_{version}_x64-setup.exe")),
            ];
            for (installer, name) in candidates {
                if info.files.iter().any(|f| f.installer == installer) {
                    continue;
                }
                let expected = format!("{RELEASES}/{tag}/{name}");
                let Some(asset) = self.assets.iter().find(|a| {
                    a.name == name
                        && a.state == "uploaded"
                        && (1..=MAX_SIZE).contains(&a.size)
                        && a.browser_download_url == expected
                }) else {
                    continue;
                };
                let Some(digest) = asset
                    .digest
                    .as_deref()
                    .and_then(|s| s.strip_prefix("sha256:"))
                    .filter(|s| s.len() == 64 && s.bytes().all(|b| b.is_ascii_hexdigit()))
                else {
                    continue;
                };
                info.files.push(UpdateFile {
                    installer,
                    size: asset.size,
                    sha256: digest.to_ascii_lowercase(),
                });
                urls.push(asset.browser_download_url.as_str());
            }
        }
        Ok((info, urls))
    }
}

pub fn check(current: &Version) -> Result<UpdateInfo> {
    Ok(latest()?.inspect(current)?.0)
}

/// Spawns a verified NSIS installer in silent current-user mode (`/S`) after a
/// brief delay so the running Viter Files process can exit and unlock its EXE.
pub fn install_silent(installer_path: &Path) -> Result<()> {
    ensure!(
        installer_path.is_file()
            && installer_path
                .extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("exe")),
        "Інсталятор не знайдено|Installer not found"
    );
    let path_str = platform::string(installer_path)?;
    // Launch detached cmd wrapper that waits 2 s for Viter to quit, then runs silent NSIS install.
    let cmdline = format!("/C timeout /t 2 /nobreak >nul & start \"\" \"{path_str}\" /S");
    Command::new("cmd.exe")
        .creation_flags(0x0800_0000)
        .raw_arg(cmdline)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()?;
    Ok(())
}

#[derive(Default)]
pub struct Updater {
    job: Mutex<()>,
    child: Mutex<Option<Child>>,
    received: AtomicU64,
    cancelled: AtomicBool,
}
impl Updater {
    pub fn progress(&self) -> u64 {
        self.received.load(Ordering::Relaxed)
    }
    pub fn cancel(&self) {
        self.cancelled.store(true, Ordering::Release);
        if let Some(child) = self.child.lock().unwrap().as_mut() {
            let _ = child.kill();
        }
    }
    fn active(&self) -> Result<()> {
        ensure!(!self.cancelled.load(Ordering::Acquire), CANCELLED);
        Ok(())
    }
    pub fn download(
        &self,
        current: &Version,
        version: &str,
        digest: &str,
        downloads: &Path,
    ) -> Result<String> {
        let _guard = self
            .job
            .try_lock()
            .map_err(|_| anyhow::anyhow!("Завантаження вже триває.|Already downloading."))?;
        self.cancelled.store(false, Ordering::Release);
        self.received.store(0, Ordering::Relaxed);
        // Check again so a stale or forged selection never supplies a download URL.
        let release = latest()?;
        self.active()?;
        let (info, urls) = release.inspect(current)?;
        ensure!(info.newer && info.version == version, CHANGED);
        let index = info
            .files
            .iter()
            .position(|file| file.sha256 == digest)
            .context(CHANGED)?;
        let file = &info.files[index];
        let dir = platform::guarded(&downloads.join("Viter Files"))?;
        fs::create_dir_all(&dir)?;
        platform::guarded(&dir)?;
        ensure!(
            platform::available(&dir)? >= file.size,
            "Недостатньо місця на диску.|Not enough disk space."
        );
        let mut temp = tempfile::Builder::new()
            .prefix(".viter-")
            .suffix(".part")
            .tempfile_in(&dir)?;
        let mut child = curl()?
            .args([
                "--location",
                "--max-redirs",
                "4",
                "--max-time",
                "300",
                "--max-filesize",
                &file.size.to_string(),
                urls[index],
            ])
            .spawn()
            .context(NETWORK)?;
        let input = child.stdout.take().context(NETWORK)?;
        *self.child.lock().unwrap() = Some(child);
        let result = self.transfer(input, &mut temp, file);
        let mut child = self.child.lock().unwrap().take().context(NETWORK)?;
        if result.is_err() {
            let _ = child.kill();
        }
        let status = child.wait()?;
        self.active()?;
        ensure!(status.success(), NETWORK);
        result?;
        temp.as_file().sync_all()?;
        // Preserve Windows' Internet zone for the user's subsequent manual open.
        let mut stream = temp.path().as_os_str().to_os_string();
        stream.push(":Zone.Identifier");
        fs::write(stream, b"[ZoneTransfer]\r\nZoneId=3\r\n")?;
        self.active()?;
        let name = filename(version, file.installer);
        publish(temp, &dir, &name)
    }

    fn transfer(&self, mut input: impl Read, mut out: impl Write, file: &UpdateFile) -> Result<()> {
        let mut hash = Sha256::new();
        let mut size = 0;
        let mut buf = vec![0u8; 64 * 1024];
        loop {
            self.active()?;
            let count = input.read(&mut buf)?;
            if count == 0 {
                break;
            }
            size += count as u64;
            ensure!(size <= file.size, INTEGRITY);
            hash.update(&buf[..count]);
            out.write_all(&buf[..count])?;
            self.received.store(size, Ordering::Relaxed);
        }
        ensure!(
            size == file.size && format!("{:x}", hash.finalize()) == file.sha256,
            INTEGRITY
        );
        Ok(())
    }
}

fn publish(mut temp: tempfile::NamedTempFile, dir: &Path, name: &str) -> Result<String> {
    let stem = name.trim_end_matches(".exe");
    for n in 0..1000 {
        let dest = if n == 0 {
            dir.join(name)
        } else {
            dir.join(format!("{stem} ({n}).exe"))
        };
        let path = platform::string(&dest)?;
        match temp.persist_noclobber(&dest) {
            Ok(_) => return Ok(path),
            Err(e) if e.error.kind() == std::io::ErrorKind::AlreadyExists => temp = e.file,
            Err(e) => return Err(e.error.into()),
        }
    }
    anyhow::bail!("Виберіть вільне ім’я у папці завантажень.|Too many downloads with this name.")
}

#[cfg(test)]
mod tests {
    use super::*;
    fn release(tag: &str, names: &[&str]) -> Release {
        Release {
            tag_name: tag.to_owned(),
            draft: false,
            prerelease: false,
            assets: names
                .iter()
                .map(|name| Asset {
                    name: name.to_string(),
                    size: 3,
                    state: "uploaded".into(),
                    digest: Some(format!("sha256:{:x}", Sha256::digest(b"abc"))),
                    browser_download_url: format!("{RELEASES}/{tag}/{name}"),
                })
                .collect(),
        }
    }
    #[test]
    fn stable_semver_only_and_no_downgrades() {
        let current = Version::new(1, 1, 9);
        for tag in ["1.1.8", "v1.1.9"] {
            let r = release(tag, &["viter.exe"]);
            let (info, links) = r.inspect(&current).unwrap();
            assert!(!info.newer && links.is_empty());
        }
        for tag in ["1.1.10-rc.1", "1.1.10/../file", "nightly"] {
            assert!(release(tag, &["viter.exe"]).inspect(&current).is_err());
        }
        let mut r = release(
            "v1.1.10",
            &[
                "viter.exe",
                "Viter-Files-1.1.10-x64.exe",
                "Viter-Files-1.1.10-x64-setup.exe",
            ],
        );
        let (info, links) = r.inspect(&current).unwrap();
        assert!(info.newer && info.files.len() == 2 && info.files[1].installer);
        assert!(links[0].ends_with("Viter-Files-1.1.10-x64.exe"));
        r.prerelease = true;
        assert!(r.inspect(&current).is_err());
    }
    #[test]
    fn ignore_foreign_or_unverified_assets() {
        let mut r = release(
            "1.2.0",
            &[
                "viter.exe",
                "Viter-Files-1.2.0-x64.exe",
                "Viter-Files-1.2.0-x64-setup.exe",
                "file.exe",
            ],
        );
        r.assets[0].browser_download_url = "https://example.org/viter.exe".into();
        r.assets[1].digest = None;
        r.assets[2].size = MAX_SIZE + 1;
        let (info, links) = r.inspect(&Version::new(1, 0, 0)).unwrap();
        assert!(info.newer && info.files.is_empty() && links.is_empty());
    }
    #[test]
    fn verify_before_publish_and_preserve_existing_files() -> Result<()> {
        let dir = tempfile::tempdir()?;
        let file = release("1.2.0", &["viter.exe"])
            .inspect(&Version::new(1, 0, 0))?
            .0
            .files
            .remove(0);
        let updater = Updater::default();
        for bad in ["abd", "ab", "abcd"] {
            assert!(
                updater
                    .transfer(bad.as_bytes(), std::io::sink(), &file)
                    .is_err()
            );
        }
        let mut tmp = tempfile::NamedTempFile::new_in(dir.path())?;
        updater.transfer(&b"abc"[..], &mut tmp, &file)?;
        let dest = dir.path().join("viter.exe");
        fs::write(&dest, b"original")?;
        let new = publish(tmp, dir.path(), "viter.exe")?;
        assert_eq!(fs::read(dest)?, b"original");
        assert_eq!(fs::read(new)?, b"abc");
        updater.cancel();
        assert!(
            updater
                .transfer(&b"abc"[..], std::io::sink(), &file)
                .is_err()
        );
        Ok(())
    }
    #[test]
    #[ignore = "network integration: download a published release to a temporary folder, never execute"]
    fn live_release_download() -> Result<()> {
        let previous = Version::new(0, 0, 0);
        let info = check(&previous)?;
        let file = info.files.first().context("No EXE")?;
        let dir = tempfile::tempdir()?;
        let updater = Updater::default();
        let path = updater.download(&previous, &info.version, &file.sha256, dir.path())?;
        assert_eq!(updater.progress(), file.size);
        assert_eq!(fs::metadata(&path)?.len(), file.size);
        assert_eq!(&fs::read(&path)?[..2], b"MZ");
        assert!(fs::read_to_string(format!("{path}:Zone.Identifier"))?.contains("ZoneId=3"));
        println!(
            "{} · {} bytes · SHA-256 {}",
            info.version, file.size, file.sha256
        );
        Ok(())
    }
}
