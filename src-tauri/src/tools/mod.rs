pub(crate) mod console;
mod disk;
#[cfg(test)]
mod tests;
use crate::{operations::Operations, platform::*};
use anyhow::{Context, Result, bail, ensure};
use contracts::Tool;
use rusqlite::{Connection, OpenFlags, types::ValueRef};
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{Read, Seek, SeekFrom, Write},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::Mutex,
};

type Db = Mutex<Option<Connection>>;
#[derive(Default)]
pub struct Workbench {
    scan: disk::Scanner,
    console: Mutex<Option<console::Session>>,
}

impl Workbench {
    pub fn execute(&self, command: Tool, db: &Db, ops: &Operations) -> Result<Value> {
        use Tool::*;
        match command {
            Git { path: s } => git_status(local(&s, true)?),
            Diff { path: s, staged } => {
                let p = path(&s)?;
                let mut args = vec!["diff", "--no-ext-diff", "--no-textconv", "--no-color"];
                if staged {
                    args.push("--cached")
                }
                let dir = p
                    .ancestors()
                    .skip(1)
                    .find(|x| x.is_dir())
                    .context("Folder")?;
                let relative = string(p.strip_prefix(dir)?)?.replace('\\', "/");
                args.extend(["--", &relative]);
                Ok(json!(git(dir, &args)?))
            }
            Code { path: s } => {
                let p = path(&s)?;
                ensure!(p.exists(), "File unavailable");
                let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
                    .filter(|p| p.is_absolute())
                    .filter_map(|p| p.parent().map(|dir| dir.join("Code.exe")))
                    .chain(
                        dirs::data_local_dir()
                            .map(|p| p.join("Programs/Microsoft VS Code/Code.exe")),
                    )
                    .chain([PathBuf::from(
                        r"C:\Program Files\Microsoft VS Code\Code.exe",
                    )])
                    .find(|p| p.is_file())
                    .context("VS Code unavailable")?;
                Command::new(exe).arg("--reuse-window").arg(p).spawn()?;
                Ok(Value::Null)
            }
            Text { path: s } => text(local(&s, false)?),
            Write {
                path: s,
                digest,
                text,
            } => {
                let _lock = ops.writer.try_lock().map_err(|_| anyhow::anyhow!("Busy"))?;
                let result = write(local(&s, false)?, &digest, &text)?;
                db.lock().unwrap().as_ref().unwrap().execute(
                    "INSERT INTO journal(action,source,dest,state) VALUES('edit',?,'','OK')",
                    [s],
                )?;
                Ok(result)
            }
            Hex { path: s, offset } => {
                let mut f = File::open(local(&s, false)?)?;
                let len = f.metadata()?.len();
                f.seek(SeekFrom::Start(offset.min(len)))?;
                let mut bytes = vec![];
                f.take(4096).read_to_end(&mut bytes)?;
                Ok(json!({"size":len.to_string(),"bytes":bytes}))
            }
            Sqlite {
                path: s,
                table,
                offset,
            } => sqlite(local(&s, false)?, &table, offset),
            ConsoleStart { path: s } => {
                let mut c = self
                    .console
                    .try_lock()
                    .map_err(|_| anyhow::anyhow!("Busy"))?;
                ensure!(c.is_none(), "Session active");
                *c = Some(console::Session::start(local(&s, true)?)?);
                Ok(Value::Null)
            }
            ConsoleInput { line } => {
                self.console
                    .lock()
                    .unwrap()
                    .as_mut()
                    .context("Session closed")?
                    .send(&line)?;
                Ok(Value::Null)
            }
            ConsolePoll => self
                .console
                .lock()
                .unwrap()
                .as_mut()
                .context("Session closed")?
                .poll(),
            ConsoleStop => {
                self.console.lock().unwrap().take();
                Ok(Value::Null)
            }
            Scan {
                path: s,
                duplicates,
                days,
            } => self.scan.run(local(&s, true)?, duplicates, days),
            ScanProgress => Ok(self.scan.progress()),
            ScanStop => {
                self.scan.stop();
                Ok(Value::Null)
            }
            History { private } => disk::history(db, private),
            Smart => disk::smart(),
        }
    }
}

fn local(s: &str, dir: bool) -> Result<&Path> {
    let p = path(s)?;
    ensure!(
        !s.starts_with(r"\\") && entry(p)?.local() && p.is_dir() == dir,
        "Виберіть локальний файл або папку • Select a local file or folder"
    );
    Ok(p)
}
const LIMIT: usize = 2 * 1024 * 1024;
fn text(p: &Path) -> Result<Value> {
    let mut bytes = vec![];
    File::open(p)?
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)?;
    ensure!(bytes.len() <= LIMIT && !bytes.contains(&0), "UTF-8 · 2 MiB");
    let raw = std::str::from_utf8(&bytes)?;
    Ok(json!({"text":raw,"digest":blake3::hash(&bytes).to_hex().as_str()}))
}
fn write(p: &Path, digest: &str, content: &str) -> Result<Value> {
    ensure!(
        content.len() <= LIMIT && !content.contains('\0'),
        "UTF-8 · 2 MiB"
    );
    let mut tmp = tempfile::NamedTempFile::new_in(p.parent().context("Folder")?)?;
    tmp.write_all(content.as_bytes())?;
    tmp.as_file().sync_all()?;
    use std::os::windows::fs::OpenOptionsExt;
    // Prevent simultaneous writes during validation, allow atomic replacement.
    let f = File::options().read(true).share_mode(1 | 4).open(p)?;
    ensure!(
        f.metadata()?.len() <= LIMIT as u64 && !f.metadata()?.permissions().readonly(),
        "Read only"
    );
    ensure!(
        crate::analysis::hash(p)?.to_hex().as_str() == digest,
        "Файл змінився • File changed on disk"
    );
    use windows::{
        Win32::Storage::FileSystem::{REPLACE_FILE_FLAGS, ReplaceFileW},
        core::HSTRING,
    };
    // SAFETY: both paths are live, NUL-terminated strings. Windows preserves the original ACL.
    let temp = tmp.into_temp_path();
    unsafe {
        ReplaceFileW(
            &HSTRING::from(p.as_os_str()),
            &HSTRING::from(temp.as_os_str()),
            None,
            REPLACE_FILE_FLAGS(0),
            None,
            None,
        )?
    }
    Ok(json!(blake3::hash(content.as_bytes()).to_hex().as_str()))
}
fn sqlite(p: &Path, table: &str, offset: u32) -> Result<Value> {
    let db = Connection::open_with_flags(
        p,
        OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX,
    )?;
    db.execute_batch("PRAGMA trusted_schema=OFF; PRAGMA query_only=ON;")?;
    let names=db.prepare("SELECT name FROM pragma_table_list WHERE schema='main' AND type='table' AND name NOT LIKE 'sqlite_%' ORDER BY name LIMIT 500")?
        .query_map([],|r|r.get::<_,String>(0))?.collect::<rusqlite::Result<Vec<_>>>()?;
    if table.is_empty() {
        return Ok(json!(names));
    }
    ensure!(names.iter().any(|x| x == table), "Unknown table");
    let mut stmt = db.prepare(&format!(
        "SELECT * FROM main.\"{}\" LIMIT 51 OFFSET ?",
        table.replace('"', "\"\"")
    ))?;
    let cols = stmt
        .column_names()
        .into_iter()
        .take(64)
        .map(String::from)
        .collect::<Vec<_>>();
    let mut rows = stmt.query([offset])?;
    let mut data = vec![];
    while let Some(row) = rows.next()? {
        let mut cells = vec![];
        for i in 0..cols.len() {
            cells.push(match row.get_ref(i)? {
                ValueRef::Null => "NULL".to_string(),
                ValueRef::Blob(b) => format!("BLOB · {} B", b.len()),
                ValueRef::Integer(x) => x.to_string(),
                ValueRef::Real(x) => x.to_string(),
                ValueRef::Text(t) => {
                    String::from_utf8_lossy(&t[..t.len().min(512)]).to_string()
                        + if t.len() > 512 { "…" } else { "" }
                }
            });
        }
        data.push(cells);
    }
    Ok(json!({"cols":cols,"data":data}))
}

fn capture(cmd: &mut Command) -> Result<String> {
    let mut child = cmd
        .creation_flags(0x08000000)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()?;
    let mut bytes = vec![];
    child
        .stdout
        .take()
        .unwrap()
        .take((LIMIT + 1) as u64)
        .read_to_end(&mut bytes)?;
    if bytes.len() > LIMIT {
        let _ = child.kill();
        let _ = child.wait();
        bail!("2 MiB limit")
    }
    ensure!(
        child.wait()?.success(),
        "Команда недоступна • Command failed"
    );
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}
fn git(dir: &Path, args: &[&str]) -> Result<String> {
    let exe = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default())
        .filter(|p| p.is_absolute())
        .map(|p| p.join("git.exe"))
        .find(|p| p.is_file())
        .context("Git unavailable")?;
    capture(
        Command::new(exe)
            .args([
                "--no-pager",
                "--no-optional-locks",
                "--literal-pathspecs",
                "-c",
                "core.fsmonitor=false",
                "-c",
                "core.quotePath=false",
                "-c",
                "core.hooksPath=NUL",
                "-C",
            ])
            .arg(dir)
            .args(args)
            .env("GIT_TERMINAL_PROMPT", "0"),
    )
}
fn git_status(dir: &Path) -> Result<Value> {
    let root = PathBuf::from(
        git(dir, &["rev-parse", "--show-toplevel"])
            .context("Відкрийте репозиторій Git • Open a Git repository")?
            .trim_end()
            .replace('/', "\\"),
    );
    let branch = git(dir, &["rev-parse", "--abbrev-ref", "HEAD"])
        .or_else(|_| git(dir, &["symbolic-ref", "--short", "HEAD"]))?;
    let mut files = vec![];
    for line in git(
        dir,
        &[
            "status",
            "--porcelain=v1",
            "-z",
            "--no-renames",
            "--untracked-files=all",
            "--ignore-submodules=all",
        ],
    )?
    .split('\0')
    .filter(|x| x.len() > 3)
    {
        let name = &line[3..];
        files.push(json!([
            &line[..2],
            name,
            root.join(name.replace('/', "\\")).display().to_string()
        ]));
    }
    let log = git(dir, &["log", "-20", "--format=%h  %as  %s"]).unwrap_or_default();
    Ok(json!({"branch":branch.trim(),"files":files,"log":log,"root":root}))
}
