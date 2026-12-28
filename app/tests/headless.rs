//! `space-command --check` without a window: no screen, no sound heard (voice volume 0 while it warms up).

use std::process::Command;
use std::time::{Duration, Instant};

/// A chosen, downloaded voice must be checked at a headless start too. Before 19 Dec only the window app checked
/// downloads, so `--check` and `--run` waited on "installing" and said the voice did not load within a minute.
#[test]
fn a_chosen_voice_is_checked_without_the_window() {
    let tmp = std::env::temp_dir().join(format!("sc-headless-{}", std::process::id()));
    let (app, models) = (tmp.join("app"), tmp.join("models"));
    let piper = models.join("piper-lessac-medium");
    std::fs::create_dir_all(piper.join("voice")).unwrap();
    std::fs::create_dir_all(&app).unwrap();
    std::fs::write(piper.join("voice/tokens.txt"), "a 1\n").unwrap();
    // The catalog's file sizes, so the quick start check keeps the download (its sha256 will not match).
    for (name, size) in [("vits-piper-en_US-lessac-medium.tar.bz2", 67230653), ("lexicon-us-en.txt", 5956885)] {
        std::fs::File::create(piper.join(name)).unwrap().set_len(size).unwrap();
    }
    let settings = serde_json::json!({
        "first_run": false, "models_dir": models, "roles": {"speak": "piper-lessac-medium"},
        "downloads": {"piper-lessac-medium": {"done": 1, "total": 1, "status": "ready"}},
        "settings": {"voice": {"volume": 0.0}}
    });
    std::fs::write(app.join("settings.json"), settings.to_string()).unwrap();
    let t0 = Instant::now();
    let out = Command::new(env!("CARGO_BIN_EXE_space-command"))
        .arg("--check")
        .env("SC_APP_DATA", &app)
        .env("SC_HANDS_DATA", tmp.join("hands"))
        .output()
        .unwrap();
    let _ = std::fs::remove_dir_all(&tmp);
    let v: serde_json::Value = serde_json::from_slice(&out.stdout).unwrap_or_default();
    let said = v["parts"]["voice"]["message"].as_str().unwrap_or("").to_string();
    assert!(!said.is_empty(), "no voice part: {}", String::from_utf8_lossy(&out.stdout));
    assert!(!said.contains("within a minute") && t0.elapsed() < Duration::from_secs(50), "{said}");
}
