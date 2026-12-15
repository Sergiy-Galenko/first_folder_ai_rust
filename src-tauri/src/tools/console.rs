use super::*;
use std::{
    io::{BufRead, BufReader},
    process::Child,
    sync::{
        Arc,
        mpsc::{SyncSender, sync_channel},
    },
    thread,
};
pub fn powershell() -> Command {
    let mut cmd = Command::new(
        PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into()))
            .join(r"System32\WindowsPowerShell\v1.0\powershell.exe"),
    );
    cmd.args(["-NoLogo", "-NoProfile", "-NonInteractive"]);
    cmd
}
pub struct Session {
    child: Child,
    input: SyncSender<String>,
    output: Arc<Mutex<String>>,
}
impl Session {
    pub fn start(dir: &Path) -> Result<Self> {
        use windows::{
            Win32::UI::WindowsAndMessaging::{
                IDYES, MB_DEFBUTTON2, MB_ICONWARNING, MB_YESNO, MessageBoxW,
            },
            core::HSTRING,
        };
        let msg = HSTRING::from(format!(
            "PowerShell · {}\nКоманди можуть змінювати й видаляти файли. Запустити консоль?\nCommands may modify or delete files. Start console?",
            dir.display()
        ));
        // SAFETY: GUI prompt on the blocking worker, no borrowed handles.
        ensure!(
            unsafe {
                MessageBoxW(
                    None,
                    &msg,
                    &HSTRING::from("Viter Files"),
                    MB_YESNO | MB_DEFBUTTON2 | MB_ICONWARNING,
                )
            } == IDYES,
            "Скасовано • Cancelled"
        );
        Self::launch(dir)
    }
    fn launch(dir: &Path) -> Result<Self> {
        let mut child = powershell()
            .args(["-Command", "-"])
            .creation_flags(0x08000000)
            .current_dir(dir)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(Stdio::piped())
            .spawn()?;
        let mut stdin = child.stdin.take().unwrap();
        let (input, rx) = sync_channel::<String>(16);
        thread::spawn(move || {
            let _ = writeln!(
                stdin,
                "[Console]::InputEncoding=[Console]::OutputEncoding=$OutputEncoding=[Text.UTF8Encoding]::new($false)"
            );
            for s in rx {
                if writeln!(stdin, "{s}\n").is_err() {
                    break;
                }
            }
        });
        let output = Arc::new(Mutex::new(String::new()));
        let pipe: Box<dyn Read + Send> = Box::new(child.stdout.take().unwrap());
        for stream in [pipe, Box::new(child.stderr.take().unwrap())] {
            let buf = output.clone();
            thread::spawn(move || {
                let mut stream = BufReader::new(stream);
                loop {
                    let mut line = vec![];
                    match stream.by_ref().take(65536).read_until(b'\n', &mut line) {
                        Ok(0) | Err(_) => break,
                        _ => {}
                    }
                    let mut out = buf.lock().unwrap();
                    if out.len() > 256 * 1024 {
                        *out = "…\n".into()
                    }
                    out.push_str(&String::from_utf8_lossy(&line));
                }
            });
        }
        Ok(Self {
            child,
            input,
            output,
        })
    }
    pub fn send(&self, s: &str) -> Result<()> {
        ensure!(
            s.len() <= 8192 && !s.contains(['\n', '\r', '\0']),
            "Single line · 8 KiB"
        );
        self.input
            .try_send(s.to_owned())
            .map_err(|_| anyhow::anyhow!("Console busy"))
    }
    pub fn poll(&mut self) -> Result<Value> {
        let ended = self.child.try_wait()?.is_some();
        Ok(json!({"ended":ended,"output":std::mem::take(&mut *self.output.lock().unwrap())}))
    }
}
impl Drop for Session {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}
#[cfg(test)]
#[test]
fn persistent_shell() {
    let mut s = Session::launch(&std::env::temp_dir()).unwrap();
    s.send("$n=17").unwrap();
    s.send("$n+2").unwrap();
    for _ in 0..100 {
        thread::sleep(std::time::Duration::from_millis(80));
        if s.poll().unwrap()["output"].as_str().unwrap().contains("19") {
            return;
        }
    }
    panic!("No output")
}
