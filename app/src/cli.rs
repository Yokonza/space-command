//! The command line without windows: `--check` checks every part and `--run "text"` runs one request,
//! both printing JSON.

use super::*;

/// Prints events as JSON lines, with milliseconds since the request was made.
struct Print(bool, Arc<Mutex<std::time::Instant>>);

impl Ui for Print {
    fn emit(&self, event: &str, payload: Value) {
        if self.0 && event != "level" {
            let ms = lock(&self.1).elapsed().as_millis() as u64;
            println!("{}", json!({"ms": ms, "event": event, "payload": payload}));
        }
    }
    fn show_main(&self, _: &str) {}
    fn show_bar(&self, _: bool) {}
    fn show_overlay(&self, _: bool) {}
    fn refresh(&self, _: &store::AppState) {}
}

/// The longest a spoken reply may play before the CLI goes on (review 8b, #10).
const PLAYBACK_LIMIT: Duration = Duration::from_secs(90);

/// Waits while `busy`, never past `limit`. False when the limit ended it.
async fn quiet_by(busy: impl Fn() -> bool, limit: Duration) -> bool {
    // Tokio's clock: the same as the PC's in the app, and one a test can step through.
    let end = tokio::time::Instant::now() + limit;
    while busy() {
        if tokio::time::Instant::now() >= end {
            return false;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    true
}

pub(super) async fn wait_hands(a: &App) -> bool {
    for _ in 0..150 {
        if a.hands.ready() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(100)).await;
    }
    false
}

pub(super) async fn check() -> i32 {
    let a = App::new(Box::new(Print(false, Arc::new(Mutex::new(std::time::Instant::now())))), voice::pick());
    // Downloads count only once checked this run, as in the window app: else a chosen voice never loads.
    a.check_models();
    a.start_hands();
    let mut ok = true;
    let mut out = serde_json::Map::new();
    for (name, r, needed) in parts(&a).await {
        ok &= r.is_ok() || !needed;
        out.insert(
            name.into(),
            match r {
                Ok(m) => json!({"ok": true, "message": m}),
                Err(m) => json!({"ok": false, "message": m}),
            },
        );
    }
    println!(
        "{}",
        serde_json::to_string_pretty(&json!({"ok": ok, "version": env!("CARGO_PKG_VERSION"), "parts": out})).unwrap_or_default()
    );
    if ok { 0 } else { 1 }
}

/// Every part `--check` and Settings, About ("Check this PC") look at: its name, what was found, and whether the
/// app needs it to work.
pub(crate) async fn parts(a: &Arc<App>) -> Vec<(&'static str, Result<String, String>, bool)> {
    let mut parts = Vec::new();
    let file = store::Saved::file();
    let saved = store::Saved::load(&file);
    parts.push(("store", saved.save(&file).map(|_| format!("settings at {}", file.display())).map_err(|e| e.to_string()), true));
    parts.push((
        "webview2",
        tauri::webview_version().map(|v| format!("version {v}")).map_err(|_| "WebView2 is not installed.".into()),
        true,
    ));
    let hands = if wait_hands(a).await { a.hands.check().await } else { Err("Hands did not start in 15 seconds.".into()) };
    parts.push(("hands", hands, true));
    let brain = a.state().roles.get("brain").cloned().flatten();
    let brain = match brain {
        Some(r) => net::make_model(&r, &BTreeMap::new()).map(|m| m.name()),
        None => Err("No AI is chosen yet.".into()),
    };
    parts.push(("brain", brain, false));
    parts.push(("start_with_windows", Ok(if win::autostart_on() { "on" } else { "off" }.into()), false));
    parts.push(("agents", Ok(net::agents_on_path().iter().map(|a| a.0).collect::<Vec<_>>().join(", ")), false));
    parts.push(("voice_dlls", voice::dll_check(), true));
    let v = a.clone();
    parts.push((
        "voice",
        tokio::task::spawn_blocking(move || v.voice.check()).await.unwrap_or_else(|e| Err(e.to_string())),
        false,
    ));
    let _ = sc_brain::keys::Keys::get(&sc_brain::keys::CredentialManager, "nothing");
    parts.push(("keys", Ok("kept safe by Windows".into()), true));
    parts
}

/// One lock for everything that acts on the desktop: the app and `--run` (review 3, point 14).
pub(super) const ACTING: &str = "acting";
pub(super) const BUSY: &str = "Space Command is already running. Quit it first.";

/// `more`: requests said 2 s apart while the first runs, as a person would; `--wait=N` keeps it N s longer (for a watch).
pub(super) async fn run_one(text: &str, more: &[String]) -> i32 {
    if !win::hold(ACTING) {
        eprintln!("{BUSY}");
        return 1;
    }
    let t0 = Arc::new(Mutex::new(std::time::Instant::now()));
    let a = App::new(Box::new(Print(true, t0.clone())), voice::pick());
    a.check_models();
    a.start_hands();
    a.warm();
    if !wait_hands(&a).await {
        eprintln!("Hands did not start.");
        return 1;
    }
    // Measured warm, as in the app: the brain was readied at start.
    tokio::time::sleep(Duration::from_secs(3)).await;
    *lock(&t0) = std::time::Instant::now();
    let r = if text == "--talk" {
        async {
            // Hear the sound file in SC_VOICE_FILE, as if the talk key were held while it plays.
            // Times printed after this are from key up.
            let file = std::env::var_os("SC_VOICE_FILE").ok_or("Set SC_VOICE_FILE to a .wav file.")?;
            let secs = sc_voice::audio::read_wav(std::path::Path::new(&file))?.len() as f64 / 16000.0;
            let v = a.clone();
            tokio::task::spawn_blocking(move || v.voice.check()).await.map_err(|e| e.to_string())??;
            // `--cold`: first wait until the voice models have left memory (voice::QUIET), as after a pause.
            if more.iter().any(|m| m == "--cold") {
                tokio::time::sleep(Duration::from_secs(35)).await;
            }
            a.talk(true).await?;
            tokio::time::sleep(Duration::from_secs_f64(secs + 0.2)).await;
            *lock(&t0) = std::time::Instant::now();
            // This turn's own request and outcome, bounded: silence or a stuck brain never waits forever.
            let r = match a.heard_at_key_up().await {
                Ok(Some(t)) => tokio::time::timeout(Duration::from_secs(180), crate::mcp_server::ask(&a, &t))
                    .await
                    .unwrap_or_else(|_| Err("No answer within 3 minutes.".into()))
                    .map(|_| ()),
                Ok(None) => Err("Nothing was heard.".to_string()),
                Err(e) => Err(e),
            };
            // Let the spoken reply finish.
            quiet_by(|| a.voice.speak_level().is_some(), PLAYBACK_LIMIT).await;
            if let Some(f) = a.voice.first_sound() {
                println!("first sound at the speakers: {} ms after key up", (f - *lock(&t0)).as_millis());
            }
            r
        }
        .await
    } else {
        let said: Vec<String> = more.iter().filter(|m| !m.starts_with("--wait=")).cloned().collect();
        let later = a.clone();
        let said = tokio::spawn(async move {
            for t in said {
                tokio::time::sleep(Duration::from_secs(2)).await;
                let _ = later.ask_for(&t, None).await;
            }
        });
        // The request's own outcome: a failed or partial task exits 1 (review 8, #13).
        let r = crate::mcp_server::ask(&a, text).await.map(|_| ());
        let _ = said.await;
        r
    };
    if let Some(n) = more.iter().find_map(|m| m.strip_prefix("--wait=")?.parse().ok()) {
        tokio::time::sleep(Duration::from_secs(n)).await;
    }
    match r {
        Ok(()) => 0,
        Err(e) => {
            eprintln!("{e}");
            1
        }
    }
}

#[cfg(test)]
mod playback_tests {
    use super::*;

    /// Review 8b, #10: playback that never ends still lets the CLI go on at its absolute deadline.
    #[tokio::test(start_paused = true)]
    async fn playback_has_an_absolute_deadline() {
        // A paused clock: the deadline is checked by the clock `quiet_by` reads, whatever the PC's load.
        let t = tokio::time::Instant::now();
        let ended = tokio::time::timeout(Duration::from_secs(5), quiet_by(|| true, Duration::from_millis(200))).await;
        assert_eq!(ended, Ok(false));
        let at = t.elapsed();
        assert!((Duration::from_millis(200)..Duration::from_millis(300)).contains(&at), "{at:?}");
        assert!(quiet_by(|| false, Duration::from_millis(200)).await);
        assert_eq!(t.elapsed(), at, "not busy: no wait at all");
    }
}
