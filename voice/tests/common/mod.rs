//! Shared by the voice tests that load sherpa-onnx.
use std::path::PathBuf;
use std::sync::Mutex;

/// Windows looks in System32 before PATH, and System32 has an old onnxruntime.dll. So each test runs
/// again from a copy of this program placed beside our DLLs (as the app's exe is). True = run here.
pub fn beside_dlls(test: &str) -> bool {
    if std::env::var_os("SC_VOICE_BESIDE_DLLS").is_some() {
        return true;
    }
    // One at a time: the speed checks must not compete with each other for the CPU.
    static ONE: Mutex<()> = Mutex::new(());
    let _one = ONE.lock().unwrap_or_else(|p| p.into_inner());
    let me = std::env::current_exe().unwrap();
    let dir = PathBuf::from(env!("CARGO_BIN_EXE_sc-voice-cli")).parent().unwrap().to_path_buf();
    let copy = dir.join(format!("voice-real-{test}.exe"));
    std::fs::copy(&me, &copy).unwrap();
    let out = std::process::Command::new(&copy)
        .args([test, "--exact", "--nocapture"])
        .env("SC_VOICE_BESIDE_DLLS", "1")
        .output()
        .unwrap();
    let _ = std::fs::remove_file(&copy);
    let text = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
    assert!(out.status.success() && text.contains("1 passed"), "{text}");
    eprintln!(
        "{}",
        text.lines()
            .filter(|l| l.contains("skipped")
                || l.contains("first sound")
                || l.contains("microphone closed")
                || l.contains("talk-over")
                || l.contains("WAKE"))
            .collect::<Vec<_>>()
            .join("\n")
    );
    false
}
