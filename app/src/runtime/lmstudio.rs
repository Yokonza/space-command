//! An LM Studio that is installed but whose server is off is started by the app through LM Studio's own `lms`.

use std::path::PathBuf;
use std::sync::Mutex;
use std::time::Duration;

/// `lms` started the server for us: Quit turns it off again. One that was on already is the person's.
static STARTED: Mutex<Option<PathBuf>> = Mutex::new(None);

/// LM Studio's own command-line program; it is there after LM Studio was opened once.
pub fn program() -> Option<PathBuf> {
    let usual = PathBuf::from(std::env::var_os("USERPROFILE")?).join(r".lmstudio\bin\lms.exe");
    usual.is_file().then_some(usual).or_else(|| sc_brain::cli_agent::find("lms"))
}

/// LM Studio itself is installed, perhaps never opened.
pub fn installed() -> bool {
    let app = |v: &str| std::env::var_os(v).is_some_and(|d| PathBuf::from(d).join(r"LM Studio\LM Studio.exe").is_file());
    let mine = std::env::var_os("LOCALAPPDATA").map(|d| PathBuf::from(d).join(r"Programs\LM Studio\LM Studio.exe"));
    program().is_some() || app("ProgramFiles") || mine.is_some_and(|p| p.is_file())
}

fn lms(exe: &PathBuf, args: &[&str]) -> tokio::process::Command {
    let mut c = tokio::process::Command::new(exe);
    c.args(args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c.creation_flags(0x0800_0000); // no console window
    c
}

/// Makes sure its server answers at `base` ("http://localhost:1234/v1"). `ours`: the app chose this address.
pub async fn wake(base: &str, ours: bool) -> Result<(), String> {
    // A server the person set elsewhere is theirs: the request itself says what is wrong.
    let Some(port) = super::port_of(base).filter(|p| ours || *p == 1234) else { return Ok(()) };
    let up = || async {
        let ask = crate::net::client(base).get(format!("{base}/models")).timeout(Duration::from_secs(1)).send();
        ask.await.is_ok_and(|r| r.status().is_success())
    };
    if up().await {
        return Ok(());
    }
    let exe = program().ok_or(match installed() {
        true => "LM Studio was never opened on this PC. Open it once, then try again.",
        false => "LM Studio is not installed on this PC.",
    })?;
    let start = lms(&exe, &["server", "start", "--port", &port.to_string()]).status();
    let _ = tokio::time::timeout(Duration::from_secs(60), start).await;
    for _ in 0..40 {
        if up().await {
            *crate::app::lock(&STARTED) = Some(exe);
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Err("LM Studio did not start its server.".into())
}

/// Quit: turns off the server only when we turned it on. Does not wait.
pub fn stop() {
    if let Some(exe) = crate::app::lock(&STARTED).take() {
        let _ = lms(&exe, &["server", "stop"]).spawn();
    }
}
