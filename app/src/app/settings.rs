//! Settings: changing one, what follows a change, the Never touch list and the person's fonts.

use super::*;

/// One short line for settings just changed: "Theme is now dark."
pub(super) fn changed_line(changes: &[(&str, Value)]) -> String {
    changes
        .iter()
        .map(|(p, v)| {
            let name = match *p {
                "control.blocked" => "Your Never touch list".into(),
                p => p.rsplit('.').next().unwrap_or(p).replace('_', " "),
            };
            let name = name[..1].to_uppercase() + &name[1..];
            let v = match v {
                Value::Bool(b) => if *b { "on" } else { "off" }.to_string(),
                Value::String(s) => s.clone(),
                Value::Array(a) if a.is_empty() => "empty".into(),
                Value::Array(a) => a.iter().map(|x| x.as_str().unwrap_or_default()).collect::<Vec<_>>().join(", "),
                Value::Number(n) => n.as_f64().map_or(n.to_string(), |f| format!("{}", (f * 10.0).round() / 10.0)),
                v => v.to_string(),
            };
            format!("{name} is now {v}.")
        })
        .collect::<Vec<_>>()
        .join(" ")
}

/// An app's name as people know it: its program's own product name ("Google Chrome"), as `describe` reads it
/// from the program file. Without one, a short window title ("Calculator"), else the program's name. A title's
/// parts are never sure: "Artist - Song" ends with the song. Store apps all run in one host, so theirs is the title.
fn shown_name(program: &str, title: &str, describe: impl Fn(&str) -> Option<String>) -> String {
    let stem = Path::new(program).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let title = title.trim();
    let host = stem.eq_ignore_ascii_case("ApplicationFrameHost");
    match describe(program).filter(|d| !d.trim().is_empty() && !host) {
        Some(d) => d.trim().into(),
        None if !title.is_empty() && title.chars().count() <= 32 => title.into(),
        None => stem,
    }
}

/// The open apps, (program, shown name), as entries of the Never touch list. A file name is enough and outlives an
/// update that moves the program. One that several programs share takes the whole path, so only that one is meant; a
/// store app takes its own name, because all of them run in the same host.
fn entries(open: &[(String, String)]) -> BTreeMap<String, String> {
    let file = |p: &str| Path::new(p).file_name().map(|f| f.to_string_lossy().into_owned()).unwrap_or_default();
    let mut out = BTreeMap::new();
    for (program, name) in open {
        let f = file(program);
        let is = |n: &str| f.eq_ignore_ascii_case(n);
        let shared = is("app.exe")
            || is("launcher.exe")
            || open.iter().any(|(p, _)| !p.eq_ignore_ascii_case(program) && file(p).eq_ignore_ascii_case(&f));
        let entry = if is("ApplicationFrameHost.exe") {
            name.clone()
        } else if shared {
            program.clone()
        } else {
            f
        };
        out.entry(entry).or_insert_with(|| name.clone());
    }
    out
}

fn keeps_ready(setting: &Value, ram_mb: u64) -> bool {
    match setting.as_str() {
        Some("on") => true,
        Some("off") => false,
        _ => ram_mb > 16 * 1024,
    }
}

impl App {
    pub async fn set(&self, path: &str, value: Value) -> Result<(), String> {
        match path {
            "first_run" => {
                let first = value.as_bool().unwrap_or(false);
                self.edit(|s| s.state.first_run = first);
                // The welcome page asked; now the answer takes effect.
                if !first {
                    self.after_setting("general.start_with_windows").await;
                }
            }
            "models_dir" => self.edit(|s| s.models_dir = value.as_str().filter(|v| !v.trim().is_empty()).map(String::from)),
            _ => {
                self.apply(path, value)?;
                self.after_setting(path).await;
            }
        }
        Ok(())
    }

    /// Changes and saves one setting. Every caller then runs `after_setting`, as `set` does.
    pub(super) fn apply(&self, path: &str, value: Value) -> Result<(), String> {
        self.edit(|s| store::set_setting(&mut s.state.settings, path, value))
    }

    /// "Keep the model ready": on, off, or by memory (more than 16 GB keeps it). By memory counts for a model on this PC
    /// only: a signed-in agent's resting programs took 540 MB on the owner's PC and start again in a moment.
    pub fn keep_ready(&self) {
        let on = keeps_ready(&self.get("/general/keep_ready"), crate::win::ram_mb());
        crate::runtime::server::keep_ready(on);
        sc_brain::cli_agent::KEEP_READY.store(self.get("/general/keep_ready") == "on", std::sync::atomic::Ordering::SeqCst);
    }

    pub(super) async fn after_setting(&self, path: &str) {
        // r39b: "Only this PC" and another live voice hold at once, also for a call that is open.
        if self.live_on()
            && (["voice.live", "voice.mic"].contains(&path)
                || (path == "privacy.device_only" && self.get("/privacy/device_only") == true))
        {
            self.live_hang_up();
        }
        if path == "general.keep_ready" {
            self.keep_ready();
        }
        // The wake word's model downloads here, never from `wake_sync` (it runs inside `edit`: review #1).
        if path == "voice.wake_word" && self.get("/voice/wake_word") == true {
            let st = lock(&self.saved).state.downloads.get(sc_voice::wake::MODEL_ID).map(|d| d.status.clone());
            if st.is_none_or(|s| s == "failed")
                && let Err(e) = self.download(sc_voice::wake::MODEL_ID)
            {
                self.toast(&e, "warn");
            }
        }
        // Development builds never change this PC's start list.
        if path == "general.start_with_windows"
            && !cfg!(debug_assertions)
            && let Err(e) = crate::win::autostart(self.get("/general/start_with_windows").as_bool().unwrap_or(false))
        {
            self.toast(&e, "warn");
        }
        if path.starts_with("keys.") {
            crate::keys::reload();
        }
        if ["keys.", "control.", "privacy.", "general.keep_history_days"].iter().any(|p| path.starts_with(p)) {
            let _ = self.hands.settings(&self.settings()).await;
        }
        if path == "general.keep_history_days" && !lock(&self.saved).held {
            let _ = self.history.prune(self.history_days());
            store::prune_journals(&hands_dir(&self.dir), self.history_days());
            let _ = self.prune_rows(self.history_days());
        }
        if path.starts_with("memory.")
            || ["privacy.device_only", "privacy.folders", "privacy.always", "privacy.never", "control.access"].contains(&path)
        {
            if path.starts_with("memory.") {
                *lock(&self.notes) = None;
            }
            *self.kit.lock().await = None;
        }
    }

    // ------------------------------------------------------------ Hands

    /// What each "Never touch" entry covers among the open windows now, and the open apps to pick from (SEC-007).
    /// The match is `rules::never_touch`, the one Hands uses.
    pub fn never_touch(&self) -> Value {
        let list: Vec<String> = serde_json::from_value(self.get("/control/blocked")).unwrap_or_default();
        let mut covers: BTreeMap<&str, Vec<String>> = list.iter().map(|e| (e.as_str(), vec![])).collect();
        let mut open = vec![];
        for w in sc_hands::server::windows() {
            let name = shown_name(&w.program, &w.title, crate::win::product_name);
            if let Some(names) = sc_core::rules::never_touch(&list, &w.program, &w.title).and_then(|e| covers.get_mut(e))
                && !names.contains(&name)
            {
                names.push(name.clone());
            }
            open.push((w.program, name));
        }
        let open: Vec<Value> =
            entries(&open).into_iter().map(|(program, name)| json!({"program": program, "name": name})).collect();
        json!({"covers": covers, "open": open})
    }

    // ------------------------------------------------------------ routines

    /// Largest font file kept.
    pub const FONT_MAX: usize = 10 << 20;

    /// The family name of a font file: a plain file name (no path parts, nothing CSS or Windows chokes on)
    /// ending in .ttf, .otf, .woff or .woff2.
    fn font_family(file: &str) -> Option<&str> {
        let (stem, ext) = file.rsplit_once('.')?;
        let plain = !file.chars().any(|c| c.is_control() || r#"\/:*?"<>|"#.contains(c));
        let font = ["ttf", "otf", "woff", "woff2"].contains(&ext.to_ascii_lowercase().as_str());
        (plain && font && !stem.trim().is_empty() && file.len() <= 120).then_some(stem)
    }

    /// Saves a font file the person loaded into `dir`; returns its family name.
    pub fn font_save(dir: &std::path::Path, file: &str, data: &[u8]) -> Result<String, String> {
        let family = Self::font_family(file).ok_or("Choose a .ttf, .otf, .woff or .woff2 font file.")?;
        if data.is_empty() || data.len() > Self::FONT_MAX {
            return Err("That font file is empty or larger than 10 MB.".into());
        }
        std::fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        std::fs::write(dir.join(file), data).map_err(|e| format!("Could not save the font: {e}"))?;
        Ok(family.to_string())
    }

    /// Every saved font in `dir` as `{ name, data }`, sorted by name.
    pub fn fonts(dir: &std::path::Path) -> Vec<Value> {
        let Ok(list) = std::fs::read_dir(dir) else { return vec![] };
        let mut out: Vec<(String, Vec<u8>)> = list
            .flatten()
            .filter_map(|e| {
                let file = e.file_name().into_string().ok()?;
                let name = Self::font_family(&file)?.to_string();
                (e.metadata().ok()?.len() <= Self::FONT_MAX as u64).then_some(())?;
                Some((name, std::fs::read(e.path()).ok()?))
            })
            .collect();
        out.sort();
        out.into_iter().map(|(name, data)| json!({ "name": name, "data": data })).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    /// Audit row 31: a money-limit stop says how to fix it, and the person's words fix it with no AI.
    /// Picking one app from the list means that app, not every program with its file name or every store app.
    #[test]
    fn a_picked_app_is_the_only_one_never_touched() {
        let open = [
            (r"C:\Windows\System32\ApplicationFrameHost.exe", "Calculator"),
            (r"C:\Windows\System32\ApplicationFrameHost.exe", "Clock"),
            (r"C:\One\tool.exe", "One"),
            (r"D:\Two\Tool.exe", "Two"),
            (r"C:\Game\launcher.exe", "Game"),
            (r"C:\Notes\notes.exe", "Notes"),
            (r"C:\Notes\notes.exe", "Notes"),
        ]
        .map(|(p, n)| (p.to_string(), n.to_string()));
        let picks = entries(&open);
        assert_eq!(picks.len(), 6, "{picks:?}");
        assert_eq!(picks.get("notes.exe").map(String::as_str), Some("Notes"), "{picks:?}");
        for (entry, name) in &picks {
            let hit: Vec<_> =
                open.iter().filter(|(p, n)| sc_core::rules::never_touch(std::slice::from_ref(entry), p, n).is_some()).collect();
            assert!(!hit.is_empty() && hit.iter().all(|(_, n)| n == name), "{entry} hits {hit:?}");
        }
        assert!(sc_core::rules::never_touch(&picks.into_keys().collect::<Vec<_>>(), r"E:\Other\launcher.exe", "Other").is_none());
    }

    #[test]
    fn the_reply_says_what_the_never_touch_list_holds() {
        assert_eq!(changed_line(&[("control.blocked", json!(["Steam", "Bank"]))]), "Your Never touch list is now Steam, Bank.");
        assert_eq!(changed_line(&[("control.blocked", json!([]))]), "Your Never touch list is now empty.");
    }

    #[test]
    fn an_app_is_shown_by_the_name_people_know() {
        let known = |p: &str| match p {
            r"C:\Apps\chrome.exe" => Some("Google Chrome".to_string()),
            r"C:\Apps\Spotify.exe" => Some("Spotify".to_string()),
            r"C:\Windows\ApplicationFrameHost.exe" => Some("Application Frame Host".to_string()),
            _ => None,
        };
        assert_eq!(shown_name(r"C:\Apps\chrome.exe", "My Bank - Google Chrome", known), "Google Chrome");
        assert_eq!(shown_name(r"C:\Apps\Spotify.exe", "Some Artist - Some Song", known), "Spotify", "never the song");
        assert_eq!(shown_name(r"C:\Windows\ApplicationFrameHost.exe", "Calculator", known), "Calculator");
        assert_eq!(shown_name("tool.exe", "Tool", known), "Tool");
        assert_eq!(shown_name("code.exe", &"x".repeat(60), known), "code");
        // The real version info of Windows' own programs.
        assert_eq!(crate::win::product_name(r"C:\Windows\explorer.exe").as_deref(), Some("Windows Explorer"));
        assert_eq!(crate::win::product_name(r"C:\nope\missing.exe"), None);
        for (exe, name) in [
            (r"C:\Program Files\Google\Chrome\Application\chrome.exe", "Google Chrome"),
            (r"C:\Program Files (x86)\Microsoft\Edge\Application\msedge.exe", "Microsoft Edge"),
        ] {
            if Path::new(exe).exists() {
                assert_eq!(crate::win::product_name(exe).as_deref(), Some(name), "{exe}");
            }
        }
    }

    /// Review 19 #4: while the settings file is held, neither start nor a changed setting prunes history.
    #[tokio::test(flavor = "multi_thread")]
    async fn held_settings_never_prune_history() {
        let dir = std::env::temp_dir().join(format!("sc-app-heldprune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("settings.json")).unwrap();
        let old = Done {
            id: "old".into(),
            text: "an old request".into(),
            when: "2000-01-01T00:00:00Z".into(),
            outcome: "Explained".into(),
            ms: 0,
            usd: 0.0,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        };
        History::at(dir.join("history.jsonl")).add(&old, 30).unwrap();
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let kept = || a.history.all().iter().any(|d| d.id == "old");
        assert!(kept(), "not pruned at start");
        a.set("general.keep_history_days", json!(7)).await.unwrap();
        assert!(kept(), "not pruned by a changed setting");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A2: history Off or on again reaches Hands at once, which then keeps the undo list in memory only.
    #[tokio::test(flavor = "multi_thread")]
    async fn history_off_reaches_the_undo_list() {
        let dir = std::env::temp_dir().join(format!("sc-app-undomem-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let got = Arc::new(Mutex::new(vec![]));
        let to = got.clone();
        super::super::tests::fake_hands(&a, move |cmd| {
            if let Cmd::Settings(s) = cmd {
                lock(&to).push(s.undo_in_memory);
            }
            Ok(Reply::Done)
        })
        .await;
        for days in [0, 30] {
            a.set("general.keep_history_days", json!(days)).await.unwrap();
        }
        assert_eq!(*lock(&got), [true, false]);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Human rule 5: a reversible change gets one short line saying what changed, not "Done."
    #[test]
    fn a_setting_change_says_what_changed() {
        assert_eq!(changed_line(&[("look.theme", json!("dark"))]), "Theme is now dark.");
        assert_eq!(changed_line(&[("overlay.text_size", json!(22.0))]), "Text size is now 22.");
        assert_eq!(changed_line(&[("voice.speak_replies", json!(false))]), "Speak replies is now off.");
    }

    /// Settings the AI changes get the Settings page's follow-up: fewer days of history prunes it at once.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_setting_the_ai_changes_takes_effect() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("ai-setting", &ear, Slow(vec![]));
        let old = Done {
            id: "old".into(),
            text: "an old request".into(),
            when: "2000-01-01T00:00:00Z".into(),
            outcome: "Explained".into(),
            ms: 0,
            usd: 0.0,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        };
        a.history.add(&old, 30).unwrap();
        // Only the old entry counts: tests running alongside may write requests of their own here.
        let kept = || a.history.all().iter().any(|d| d.id == "old");
        assert!(kept());
        (a.kit().await.on_setting)("general.keep_history_days", &json!(7)).unwrap();
        assert_eq!(a.get("/general/keep_history_days"), json!(7));
        assert!(soon(|| !kept()).await, "pruned as the Settings page does");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31h bug 3: a setting the app refuses (the stop key on the talk key's keys) reaches the AI as refused,
    /// with the reason, never as changed.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_refused_setting_is_never_told_as_changed() {
        let (a, dir) = app_with("ai-refused", &Arc::new(Ear::default()), Slow(vec![]));
        let (talk, stop) = (a.get("/keys/talk"), a.get("/keys/stop"));
        let k = a.kit().await;
        k.start_task(&format!("set the stop key to {}", talk.as_str().unwrap()), Mode::Act, Origin::Person);
        k.settings_now(&a.settings());
        let said = k.run("set_setting", &json!({"path": "keys.stop", "value": talk}), &Cancel::default()).await;
        assert!(!said.contains("is now"), "{said}");
        assert_eq!(a.get("/keys/stop"), stop);
        let _ = std::fs::remove_dir_all(dir);
    }
}

#[cfg(test)]
mod keep_tests {
    use super::*;

    /// r39o: a small PC gets its memory back after the AI worked, unless the person chose.
    #[test]
    fn an_ai_is_kept_ready_only_with_memory_to_spare() {
        assert!(!keeps_ready(&json!("auto"), 4096) && !keeps_ready(&json!("auto"), 16 * 1024));
        assert!(keeps_ready(&json!("auto"), 32 * 1024));
        assert!(keeps_ready(&json!("on"), 4096) && !keeps_ready(&json!("off"), 32 * 1024));
    }
}
