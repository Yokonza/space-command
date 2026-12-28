//! A command the person asked for (audit row 1, r26b), run in a hidden PowerShell or cmd. The rules, the question and
//! the journal are `Task::run_command`; this file only runs it and collects what it says.

use std::io::Read;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

/// What the AI is shown of the output; the rest is saved to a file.
pub const SHOWN: usize = 20_000;
/// The default time a command may take, and the most the person can give it.
pub const DEFAULT: Duration = Duration::from_secs(60);
pub const MOST: Duration = Duration::from_secs(3600);

#[derive(Debug, Clone, PartialEq)]
pub struct Ran {
    /// None: it was stopped (time up, or Stop).
    pub code: Option<i32>,
    pub output: String,
    /// The whole output, when it was longer than `SHOWN`.
    pub saved: Option<PathBuf>,
}

/// The seconds asked for, as a time limit: 0 is the default, more than `MOST` is `MOST`.
pub fn limit(seconds: u32) -> Duration {
    if seconds == 0 { DEFAULT } else { Duration::from_secs(seconds.into()).min(MOST) }
}

/// Runs `command` in `folder`, hidden, until it ends, `limit` passes or `go` says stop (then it and what it started are
/// ended). Long output is cut to `SHOWN` characters and saved whole in `keep`.
#[cfg(windows)]
pub fn run(command: &str, cmd: bool, folder: &Path, limit: Duration, keep: &Path, go: &dyn Fn() -> bool) -> Result<Ran, String> {
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut c = if cmd {
        let mut c = Command::new(crate::win_exe("System32\\cmd.exe"));
        // UTF-8 out, so cmd's own commands keep letters outside ASCII (r26b review, 9). A line keeps the code page it
        // began with, so the command runs in a cmd started after `chcp`.
        c.raw_arg(format!("/d /s /c \"chcp 65001>nul & cmd /d /s /c \"{command}\"\""));
        c
    } else {
        let script =
            format!("[Console]::OutputEncoding=[Text.Encoding]::UTF8; $ProgressPreference='SilentlyContinue'\n{command}");
        let utf16: Vec<u8> = script.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut c = Command::new(crate::win_exe(crate::POWERSHELL));
        c.args(["-NoProfile", "-NonInteractive", "-ExecutionPolicy", "Bypass", "-EncodedCommand", &base64(&utf16)]);
        c
    };
    if !folder.as_os_str().is_empty() {
        c.current_dir(folder);
    }
    let mut child = c
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| format!("I could not start {}: {e}", if cmd { "cmd" } else { "PowerShell" }))?;
    // Everything it starts joins this job, so a time limit or Stop ends those too, even once their parent is gone.
    let job = Job::new(&child);
    // A program the command leaves running can hold the output open: wait for it only a little (r26b review, 8).
    let collect = |mut r: Box<dyn Read + Send>| {
        let (tx, rx) = std::sync::mpsc::channel();
        std::thread::spawn(move || {
            let mut b = vec![];
            let _ = r.read_to_end(&mut b);
            let _ = tx.send(b);
        });
        rx
    };
    let out = collect(Box::new(child.stdout.take().expect("piped")));
    let err = collect(Box::new(child.stderr.take().expect("piped")));
    let until = Instant::now() + limit;
    let code = loop {
        if let Some(s) = child.try_wait().map_err(|e| e.to_string())? {
            break s.code();
        }
        if Instant::now() >= until || !go() {
            // The whole tree: a command can start others that would keep the output open. The job holds all it started;
            // `end_tree` reaches what started before the job was set, by checked children only. Never `taskkill /t`:
            // it also ends a program of the person whose parent number was reused (r35e).
            crate::pc::end_tree(&[child.id()]);
            job.end();
            let _ = child.kill();
            let _ = child.wait();
            break None;
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let text = |b: Vec<u8>| String::from_utf8_lossy(&b).replace("\r\n", "\n");
    let wait = |rx: std::sync::mpsc::Receiver<Vec<u8>>| rx.recv_timeout(Duration::from_secs(2)).unwrap_or_default();
    let (out, err) = (text(wait(out)), if cmd { text(wait(err)) } else { clixml(text(wait(err))) });
    let mut all = out.trim_end().to_string();
    if !err.trim().is_empty() {
        all.push_str(&format!("\nErrors:\n{}", err.trim_end()));
    }
    if code.is_none() {
        all.push_str(&format!("\nIt was stopped after {} seconds.", limit.as_secs()));
    }
    let (output, saved) = cut(all, keep)?;
    Ok(Ran { code, output, saved })
}

/// The first `SHOWN` characters; the whole text is saved in `keep` when it is longer.
fn cut(all: String, keep: &Path) -> Result<(String, Option<PathBuf>), String> {
    if all.chars().count() <= SHOWN {
        return Ok((all, None));
    }
    std::fs::create_dir_all(keep).map_err(|e| e.to_string())?;
    let path = keep.join(format!("output-{}.txt", sc_core::new_id()));
    std::fs::write(&path, &all).map_err(|e| e.to_string())?;
    let shown: String = all.chars().take(SHOWN).collect();
    Ok((format!("{shown}\n[The rest is cut here; the whole output is in {}]", path.display()), Some(path)))
}

fn base64(b: &[u8]) -> String {
    const T: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let mut s = String::with_capacity(b.len().div_ceil(3) * 4);
    for c in b.chunks(3) {
        let n = u32::from(c[0]) << 16 | u32::from(*c.get(1).unwrap_or(&0)) << 8 | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            s.push(if i <= c.len() { T[(n >> (18 - 6 * i) & 63) as usize] as char } else { '=' });
        }
    }
    s
}

/// A Windows job holding the command and all it starts. Not ended on a normal end: "start notepad" keeps Notepad.
#[cfg(windows)]
struct Job(Option<windows::Win32::Foundation::HANDLE>);

#[cfg(windows)]
impl Job {
    fn new(child: &std::process::Child) -> Job {
        use std::os::windows::io::AsRawHandle;
        use windows::Win32::System::JobObjects::{AssignProcessToJobObject, CreateJobObjectW};
        // SAFETY: a fresh unnamed job and the child's own handle, alive for this call.
        unsafe {
            let Ok(job) = CreateJobObjectW(None, None) else { return Job(None) };
            let process = windows::Win32::Foundation::HANDLE(child.as_raw_handle());
            if AssignProcessToJobObject(job, process).is_err() {
                let _ = windows::Win32::Foundation::CloseHandle(job);
                return Job(None);
            }
            Job(Some(job))
        }
    }

    fn end(&self) {
        // SAFETY: our own job handle, still open.
        if let Some(j) = self.0 {
            let _ = unsafe { windows::Win32::System::JobObjects::TerminateJobObject(j, 1) };
        }
    }
}

#[cfg(windows)]
impl Drop for Job {
    fn drop(&mut self) {
        if let Some(j) = self.0.take() {
            // SAFETY: our own handle, closed once.
            let _ = unsafe { windows::Win32::Foundation::CloseHandle(j) };
        }
    }
}

/// PowerShell 5.1 sends errors as `#< CLIXML` when its output is redirected: only their text (r26b review, 9).
fn clixml(err: String) -> String {
    let Some(x) = err.trim_start().strip_prefix("#< CLIXML") else { return err };
    x.split("<S S=\"Error\">")
        .skip(1)
        .filter_map(|s| s.split_once("</S>"))
        .map(|(t, _)| {
            t.replace("_x000D__x000A_", "\n")
                .replace("&lt;", "<")
                .replace("&gt;", ">")
                .replace("&quot;", "\"")
                .replace("&apos;", "'")
                .replace("&amp;", "&")
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn base64_of_bytes() {
        assert_eq!(base64(b"Man"), "TWFu");
        assert_eq!(base64(b"Ma"), "TWE=");
        assert_eq!(base64(b"M"), "TQ==");
    }

    fn hidden(c: &str) -> std::process::Output {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("powershell.exe")
            .args(["-NoProfile", "-Command", c])
            .creation_flags(0x0800_0000)
            .output()
            .unwrap()
    }
    /// Whether a process with `marker` in its command line runs; `kill` ends those (only ours: the marker is unique).
    fn running(marker: &str, kill: bool) -> bool {
        let c = format!(
            "$p = Get-CimInstance Win32_Process | Where-Object {{ $_.CommandLine -like '*{marker}*' -and $_.Name -eq 'PING.EXE' }}; {} $p.Count",
            if kill { "$p | ForEach-Object { Stop-Process -Id $_.ProcessId -Force };" } else { "" }
        );
        String::from_utf8_lossy(&hidden(&c).stdout).trim().parse::<u32>().unwrap_or(0) > 0
    }

    /// r26b review 8: a program the command left running keeps the output open; Hands still answers soon after the
    /// command ends, and on a time limit what it started is ended too, even when its parent is gone.
    #[test]
    fn a_command_that_leaves_a_program_running_ends_on_time() {
        let keep = std::env::temp_dir();
        let t = Instant::now();
        let r = run("start /b ping -n 40 127.0.0.3", true, Path::new(""), limit(30), &keep, &|| true).unwrap();
        assert!(t.elapsed() < Duration::from_secs(15) && r.code == Some(0), "{:?} {r:?}", t.elapsed());
        running("127.0.0.3", true);
        let t = Instant::now();
        let r =
            run("cmd /c start /b ping -n 47 127.0.0.4 & ping -n 40 127.0.0.5", true, Path::new(""), limit(2), &keep, &|| true)
                .unwrap();
        assert!(t.elapsed() < Duration::from_secs(15) && r.code.is_none(), "{:?} {r:?}", t.elapsed());
        std::thread::sleep(Duration::from_millis(500));
        assert!(!running("127.0.0.4", true), "the orphan was ended");
    }

    /// r26b review 9: cmd's own commands keep letters outside ASCII; PowerShell's errors come as text, not CLIXML.
    #[test]
    fn output_is_plain_text() {
        let keep = std::env::temp_dir();
        let r = run("echo grüße", true, Path::new(""), limit(30), &keep, &|| true).unwrap();
        assert!(r.output.contains("grüße"), "{r:?}");
        let r = run("Write-Error 'boom <here>'", false, Path::new(""), limit(30), &keep, &|| true).unwrap();
        assert!(r.output.contains("boom <here>") && !r.output.contains("CLIXML"), "{r:?}");
        assert_eq!(clixml("plain".into()), "plain");
    }

    #[test]
    fn long_output_is_cut_and_saved_whole() {
        let dir = std::env::temp_dir().join(format!("sc-cut-{}", std::process::id()));
        let all = "x".repeat(SHOWN + 5);
        let (shown, saved) = cut(all.clone(), &dir).unwrap();
        assert!(shown.starts_with(&"x".repeat(SHOWN)) && shown.contains("whole output"));
        assert_eq!(std::fs::read_to_string(saved.unwrap()).unwrap(), all);
        assert_eq!(cut("short".into(), &dir).unwrap(), ("short".into(), None));
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!(limit(0), DEFAULT);
        assert_eq!(limit(99_999), MOST);
    }
}
