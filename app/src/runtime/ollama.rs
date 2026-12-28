//! An Ollama that is installed but not running is started by the app, hidden.

use std::time::Duration;

/// Ollama's program, when installed in its usual place or on PATH.
pub fn program() -> Option<std::path::PathBuf> {
    let usual = std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join(r"Programs\Ollama\ollama.exe");
    usual.is_file().then_some(usual).or_else(|| sc_brain::cli_agent::find("ollama"))
}

/// Makes sure Ollama answers at `base`: when nothing answers and Ollama is installed, starts `ollama serve` hidden
/// (it ends with the app, as it was not running before) and waits up to 10 s. Err: one plain sentence.
/// `ours`: the app chose this address, because another program has the usual port.
pub async fn wake(base: &str, ours: bool) -> Result<(), String> {
    let up = || async {
        crate::net::client(base).get(format!("{base}/api/version")).timeout(Duration::from_secs(1)).send().await.is_ok()
    };
    if up().await {
        return Ok(());
    }
    // Only Ollama's own address is ours to start; a server the person set elsewhere is theirs.
    let port = super::port_of(base).filter(|p| ours || *p == 11434).ok_or("Ollama does not answer at the address you set.")?;
    let exe = program().ok_or("Ollama is not installed on this PC.")?;
    let mut c = tokio::process::Command::new(exe);
    c.arg("serve").stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
    c.env("OLLAMA_HOST", format!("127.0.0.1:{port}"));
    c.creation_flags(0x0800_0000); // no console window
    super::job::tie(&c.spawn().map_err(|e| format!("Could not start Ollama: {e}"))?);
    for _ in 0..40 {
        if up().await {
            return Ok(());
        }
        tokio::time::sleep(Duration::from_millis(250)).await;
    }
    Err("Ollama did not start within 10 seconds.".into())
}
