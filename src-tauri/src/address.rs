//! Address bar helpers: directory autocomplete, path resolution, and explicit
//! command launching inside the current local folder.
use crate::{platform, tools};
use anyhow::{Result, bail, ensure};
use contracts::AddressAction;
use std::{
    fs,
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::Command,
};

const CREATE_NEW_CONSOLE: u32 = 0x0000_0010;
const MAX_SUGGESTIONS: usize = 16;

fn normalize_input(raw: &str) -> String {
    let trimmed = raw.trim().trim_matches('"').trim();
    let replaced = trimmed.replace('/', "\\");
    if replaced.len() == 2
        && replaced.as_bytes()[0].is_ascii_alphabetic()
        && replaced.as_bytes()[1] == b':'
    {
        format!("{}\\", replaced.to_uppercase())
    } else {
        replaced
    }
}

fn resolve_folder(current_dir: &str, raw: &str) -> Option<PathBuf> {
    let norm = normalize_input(raw);
    if norm.is_empty() || norm.starts_with('@') {
        return None;
    }
    if norm == ".." {
        let base = Path::new(current_dir);
        return base
            .parent()
            .map(Path::to_path_buf)
            .or_else(|| Some(base.to_path_buf()));
    }
    if norm == "\\" {
        let base = Path::new(current_dir);
        return base.ancestors().last().map(Path::to_path_buf);
    }
    let candidate = if Path::new(&norm).is_absolute() {
        PathBuf::from(&norm)
    } else if !current_dir.is_empty() && !current_dir.starts_with('@') {
        Path::new(current_dir).join(&norm)
    } else {
        return None;
    };
    let clean = clean_path(&candidate);
    (clean.is_dir()).then_some(clean)
}

fn clean_path(p: &Path) -> PathBuf {
    use std::path::Component;
    let mut out = PathBuf::new();
    for c in p.components() {
        match c {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other.as_os_str()),
        }
    }
    out
}

fn path_string(p: &Path) -> Result<String> {
    let s = platform::string(p)?;
    if s.len() == 2 && s.as_bytes()[1] == b':' {
        Ok(format!("{s}\\"))
    } else if s.len() > 3 && s.ends_with('\\') {
        Ok(s.trim_end_matches('\\').to_owned())
    } else {
        Ok(s)
    }
}

/// Returns up to 16 local subdirectories matching the typed prefix.
pub fn suggest_dirs(raw: &str) -> Vec<String> {
    let norm = normalize_input(raw);
    if norm.is_empty() || norm.starts_with(['@', '>']) {
        return Vec::new();
    }
    let (parent, prefix) = if let Some((dir, tail)) = norm.rsplit_once('\\') {
        let dir = if dir.len() == 2 && dir.ends_with(':') {
            format!("{dir}\\")
        } else if dir.is_empty() {
            return Vec::new();
        } else {
            dir.to_owned()
        };
        (dir, tail.to_lowercase())
    } else {
        return Vec::new();
    };
    let Ok(base) = platform::path(&parent) else {
        return Vec::new();
    };
    let Ok(iter) = fs::read_dir(base) else {
        return Vec::new();
    };
    let mut matches = Vec::new();
    for item in iter.flatten() {
        let Ok(meta) = item.metadata() else {
            continue;
        };
        if !meta.is_dir() {
            continue;
        }
        let name = item.file_name().to_string_lossy().to_string();
        if (prefix.is_empty() || name.to_lowercase().starts_with(&prefix))
            && let Ok(full) = path_string(&item.path())
        {
            matches.push(full);
        }
        if matches.len() >= 128 {
            break;
        }
    }
    matches.sort_by(|a, b| natord::compare(a, b));
    matches.truncate(MAX_SUGGESTIONS);
    matches
}

fn known_shell(cmd: &str) -> bool {
    matches!(
        cmd.to_lowercase().as_str(),
        "cmd"
            | "cmd.exe"
            | "powershell"
            | "powershell.exe"
            | "pwsh"
            | "pwsh.exe"
            | "wt"
            | "wt.exe"
            | "explorer"
            | "explorer.exe"
    )
}

fn split_first_token(s: &str) -> (&str, &str) {
    let s = s.trim();
    if let Some(rest) = s.strip_prefix('"') {
        if let Some((first, tail)) = rest.split_once('"') {
            return (first, tail.trim_start());
        }
        return (rest, "");
    }
    match s.split_once(char::is_whitespace) {
        Some((a, b)) => (a, b.trim_start()),
        None => (s, ""),
    }
}

fn spawn_command(dir: &Path, raw: &str) -> Result<()> {
    let line = raw.trim();
    ensure!(
        !line.is_empty(),
        "Введіть шлях або команду • Enter a path or command"
    );
    let (head, rest) = split_first_token(line);
    let low = head.to_lowercase();

    match low.as_str() {
        "cmd" | "cmd.exe" => {
            let mut c = Command::new("cmd.exe");
            c.current_dir(dir).creation_flags(CREATE_NEW_CONSOLE);
            if !rest.is_empty() {
                c.raw_arg(rest);
            }
            c.spawn()?;
        }
        "powershell" | "powershell.exe" | "pwsh" | "pwsh.exe" => {
            let exe = if low.starts_with("pwsh") {
                "pwsh.exe"
            } else {
                "powershell.exe"
            };
            let mut c = Command::new(exe);
            c.current_dir(dir).creation_flags(CREATE_NEW_CONSOLE);
            if rest.is_empty() {
                c.arg("-NoExit");
            } else {
                c.raw_arg(rest);
            }
            c.spawn()?;
        }
        "wt" | "wt.exe" => {
            let mut c = Command::new("wt.exe");
            c.arg("-d").arg(dir);
            if !rest.is_empty() {
                c.raw_arg(rest);
            }
            c.spawn()?;
        }
        "explorer" | "explorer.exe" | "." => {
            let mut c = Command::new("explorer.exe");
            if rest.is_empty() {
                c.arg(dir);
            } else {
                c.raw_arg(rest);
            }
            c.spawn()?;
        }
        "code" | "code.cmd" | "code.exe" => {
            let exe = tools::code_executable().unwrap_or_else(|| PathBuf::from("code.cmd"));
            let mut c = Command::new(exe);
            c.current_dir(dir);
            if rest.is_empty() {
                c.arg(dir);
            } else {
                c.raw_arg(rest);
            }
            c.spawn()?;
        }
        _ => {
            // Try direct spawn first; fall back to `cmd.exe /K <line>` in a new console window
            // so shell commands (`dir`, `git status`, `python`, `npm run dev`, aliases) work
            // right inside the folder and keep output visible.
            let direct = {
                let mut c = Command::new(head);
                c.current_dir(dir);
                if !rest.is_empty() {
                    c.raw_arg(rest);
                }
                c.spawn()
            };
            if let Err(err) = direct {
                if err.kind() == std::io::ErrorKind::NotFound {
                    Command::new("cmd.exe")
                        .current_dir(dir)
                        .creation_flags(CREATE_NEW_CONSOLE)
                        .raw_arg(format!("/K {line}"))
                        .spawn()?;
                } else {
                    return Err(err.into());
                }
            }
        }
    }
    Ok(())
}

/// Decides whether the submitted address bar text navigates, opens a local file,
/// or executes a command in `dir`.
pub fn submit(dir: &str, raw: &str) -> Result<AddressAction> {
    let trimmed = raw.trim();
    ensure!(
        !trimmed.is_empty(),
        "Введіть шлях або команду • Enter a path or command"
    );

    // Explicit command prefix: `>cmd`, `>code`, `>git status`
    if let Some(cmd) = trimmed.strip_prefix('>') {
        let cmd = cmd.trim();
        ensure!(!cmd.is_empty(), "Введіть команду • Enter a command");
        let cwd = resolve_local_cwd(dir)?;
        spawn_command(&cwd, cmd)?;
        return Ok(AddressAction::Executed {
            command: cmd.to_owned(),
            dir: path_string(&cwd)?,
        });
    }

    // Virtual Viter views (`@pins`, `@recent`, `@tags`)
    if matches!(trimmed, "@pins" | "@recent" | "@tags") {
        return Ok(AddressAction::Navigate {
            path: trimmed.to_owned(),
        });
    }

    let (head, rest) = split_first_token(trimmed);
    let is_explicit_path = {
        let n = normalize_input(trimmed);
        Path::new(&n).is_absolute()
            || matches!(n.as_str(), ".." | "\\")
            || n.starts_with("..\\")
            || n.starts_with(".\\")
    };

    // Known shell keywords with or without args launch right in the current folder.
    if !is_explicit_path && (known_shell(head) || (head == "." && rest.is_empty())) {
        let cwd = resolve_local_cwd(dir)?;
        spawn_command(&cwd, trimmed)?;
        return Ok(AddressAction::Executed {
            command: trimmed.to_owned(),
            dir: path_string(&cwd)?,
        });
    }

    // Existing folder (absolute or relative to current dir) -> navigate.
    if let Some(folder) = resolve_folder(dir, trimmed) {
        let p = path_string(&folder)?;
        platform::path(&p)?;
        return Ok(AddressAction::Navigate { path: p });
    }

    // Existing absolute file path -> open with Windows.
    let norm = normalize_input(trimmed);
    if Path::new(&norm).is_absolute() && Path::new(&norm).is_file() {
        platform::path(&norm)?;
        platform::launch(&norm, false)?;
        return Ok(AddressAction::Opened { path: norm });
    }

    // Looks like a path that doesn't exist -> return a clear error instead of running cmd.
    if is_explicit_path {
        bail!("Папку не знайдено • Folder not found: {norm}");
    }

    // Otherwise run as command inside the current folder!
    let cwd = resolve_local_cwd(dir)?;
    spawn_command(&cwd, trimmed)?;
    Ok(AddressAction::Executed {
        command: trimmed.to_owned(),
        dir: path_string(&cwd)?,
    })
}

fn resolve_local_cwd(dir: &str) -> Result<PathBuf> {
    if !dir.is_empty() && !dir.starts_with('@') {
        let p = platform::path(dir)?;
        if p.is_dir() {
            return Ok(p.to_path_buf());
        }
    }
    if let Some(home) = dirs::home_dir().filter(|p| p.is_dir()) {
        return Ok(home);
    }
    bail!("Перейдіть до локальної папки • Open a local folder first")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_and_resolves_paths_and_suggests_dirs() {
        let tmp = tempfile::tempdir().unwrap();
        let alpha = tmp.path().join("Alpha");
        let apricot = tmp.path().join("Apricot");
        let beta = tmp.path().join("Beta");
        fs::create_dir(&alpha).unwrap();
        fs::create_dir(&apricot).unwrap();
        fs::create_dir(&beta).unwrap();
        fs::write(tmp.path().join("a_file.txt"), b"hi").unwrap();

        let root_str = platform::string(tmp.path()).unwrap();
        assert_eq!(normalize_input("e:"), "E:\\");
        assert_eq!(normalize_input("\"C:/Users/test\""), "C:\\Users\\test");

        let suggestions = suggest_dirs(&format!("{root_str}\\ap"));
        assert_eq!(suggestions.len(), 1);
        assert!(suggestions[0].ends_with("\\Apricot"));

        let all = suggest_dirs(&format!("{root_str}\\"));
        assert_eq!(all.len(), 3);

        // Relative subfolder navigates cleanly
        assert_eq!(
            submit(&root_str, "Alpha").unwrap(),
            AddressAction::Navigate {
                path: platform::string(&alpha).unwrap()
            }
        );

        // Parent `..` navigates up
        assert_eq!(
            submit(&platform::string(&alpha).unwrap(), "..").unwrap(),
            AddressAction::Navigate {
                path: root_str.clone()
            }
        );

        // Missing absolute path returns an error instead of spawning cmd
        assert!(submit(&root_str, &format!("{root_str}\\MissingFolder")).is_err());

        // Virtual view navigation works
        assert_eq!(
            submit(&root_str, "@recent").unwrap(),
            AddressAction::Navigate {
                path: "@recent".into()
            }
        );
    }
}
