//! Models on this PC: their folder, finding and checking them, downloads and deleting.

use super::*;

impl App {
    pub(super) fn models_dir(&self) -> PathBuf {
        net::models_dir(lock(&self.saved).models_dir.as_deref())
    }

    /// The models folder, for Settings.
    pub fn models_folder(&self) -> String {
        self.models_dir().display().to_string()
    }

    /// The person chose another models folder. A model's own folder ("D:\Models\whisper-base.en") means the
    /// folder that holds it. Every model is checked there again and models already in it are found.
    pub fn set_models_folder(&self, path: &str) -> Result<String, String> {
        // A running download keeps the folder it started in (r31h bug 6).
        if !lock(&self.downloads).is_empty() {
            return Err("A model is downloading. Let it finish or cancel it, then change the folder.".into());
        }
        let mut dir = PathBuf::from(path.trim());
        if !dir.is_absolute() || !dir.is_dir() {
            return Err("That folder does not exist. Give a full path, for example D:\\Models.".into());
        }
        if dir.file_name().is_some_and(|n| net::catalog().downloads.iter().any(|d| *n == *d.id)) {
            dir.pop();
        }
        let probe = dir.join(".sc-write-test");
        std::fs::write(&probe, b"").map_err(|_| format!("I cannot save files in {}. Pick another folder.", dir.display()))?;
        let _ = std::fs::remove_file(probe);
        self.edit(|s| {
            s.models_dir = Some(dir.display().to_string());
            s.state.downloads.values_mut().filter(|x| x.status == "ready").for_each(|x| x.status = "installing".into());
        });
        Ok(match self.check_models() {
            0 => format!("Models now go to {}. No new models were found there.", dir.display()),
            1 => format!("Models now go to {}. Found 1 model there and checking it.", dir.display()),
            n => format!("Models now go to {}. Found {n} models there and checking them.", dir.display()),
        })
    }

    /// Opens the models folder in File Explorer (the person's click in Settings).
    pub fn open_models_folder(&self) -> Result<(), String> {
        let dir = self.models_dir();
        std::fs::create_dir_all(&dir).map_err(|e| format!("Could not make the folder {}: {e}", dir.display()))?;
        std::process::Command::new(sc_hands::win_exe("explorer.exe"))
            .arg(&dir)
            .spawn()
            .map(drop)
            .map_err(|e| format!("Could not open the folder: {e}"))
    }

    /// Catalog models with files in `dir` that are not listed yet: installing when every file is there at its
    /// size (the checksum comes next), else failed with one line on what is missing. Returns the found ids.
    fn find_models(&self, dir: &Path) -> Vec<String> {
        let known: Vec<String> = lock(&self.saved).state.downloads.keys().cloned().collect();
        let found: Vec<_> = net::catalog()
            .downloads
            .iter()
            .filter(|d| d.ollama.is_none() && !known.contains(&d.id) && net::has_files(d, dir))
            .map(|d| (d, net::installed(d, dir)))
            .collect();
        self.edit(|s| {
            for (d, r) in &found {
                let total = d.files.iter().map(|f| f.size).sum();
                let x = match r {
                    Ok(()) => store::Download { done: total, total, status: "installing".into(), message: None },
                    Err(e) => store::Download {
                        done: 0,
                        total,
                        status: "failed".into(),
                        message: Some(format!("Found on this PC. {e}")),
                    },
                };
                s.state.downloads.insert(d.id.clone(), x);
            }
        });
        found.into_iter().filter(|(_, r)| r.is_ok()).map(|(d, _)| d.id.clone()).collect()
    }

    /// After start, when the Voice tab opens, when the models folder changes, and when a model is needed after
    /// the folder was not there: models already in the folder
    /// are found, then each model waiting for its check gets its checksums, or Ollama is asked whether it still
    /// has it. Only then is it ready; a damaged one fails, one Ollama no longer has is not downloaded. A found one
    /// fills its empty role. Returns how many were found.
    pub fn check_models(&self) -> usize {
        let (me, dir) = (self.me(), self.models_dir());
        // A drive that is gone damages nothing: every model keeps its state until the folder is back (r31h bug 5).
        let away = !dir.is_dir();
        self.models_away.store(away, SeqCst);
        // A fresh install has no models folder yet: nothing is gone, so nothing is said (r32g).
        let fresh = {
            let s = lock(&self.saved);
            s.models_dir.is_none() && s.state.downloads.is_empty()
        };
        if away && fresh {
            return 0;
        }
        if away {
            let text = format!(
                "The models folder {} is not there. Plug in its drive or pick another folder in Settings, General.",
                dir.display()
            );
            self.toast(&text, "warn");
            return 0;
        }
        let (app, rt) = (self.me.clone(), tokio::runtime::Handle::current());
        self.voice.unread(Box::new(move |id| {
            let (app, id) = (app.clone(), id.to_string());
            rt.spawn(async move { app.upgrade().map(|a| a.look_again(&id)) });
        }));
        let found = self.find_models(&dir);
        // A model still downloading or unpacking is checked by its own download.
        let running: Vec<String> = lock(&self.downloads).keys().cloned().collect();
        let (waiting, base) = {
            let s = lock(&self.saved);
            let waiting = s.state.downloads.iter().filter(|(id, x)| x.status == "installing" && !running.contains(id));
            (waiting.map(|(id, _)| id.clone()).collect::<Vec<_>>(), net::ollama_base(&s.fields))
        };
        let n = found.len();
        tokio::spawn(async move {
            // What is left of an archive the catalog named before.
            net::catalog().downloads.iter().for_each(|d| net::tidy(d, &dir));
            for d in net::catalog().downloads.iter().filter(|d| waiting.contains(&d.id)) {
                let r = match &d.ollama {
                    Some(name) => net::ollama_has(&base, name).await,
                    None => net::verify(d, &dir).await.map(|()| true),
                };
                let ready = me.edit(|s| {
                    // A download started meanwhile keeps its own status.
                    let x = s.state.downloads.get_mut(&d.id).filter(|x| x.status == "installing")?;
                    match r {
                        Ok(true) => x.status = "ready".into(),
                        Ok(false) => drop(s.state.downloads.remove(&d.id)),
                        Err(e) => (x.status, x.done, x.message) = ("failed".into(), 0, Some(e)),
                    }
                    Some(s.state.downloads.get(&d.id).is_some_and(|x| x.status == "ready"))
                });
                if ready == Some(true) && found.contains(&d.id) {
                    me.fill_role(d);
                }
            }
        });
        n
    }

    /// A model that would not load is summed once more this run, whatever its size and time say, so that damage
    /// nothing else shows is told on its page.
    pub(super) fn look_again(&self, id: &str) {
        let Some(d) = net::catalog().downloads.iter().find(|d| d.id == id && d.ollama.is_none()) else { return };
        let ready = lock(&self.saved).state.downloads.get(id).is_some_and(|x| x.status == "ready");
        if !ready || !lock(&self.looked).insert(id.into()) {
            return;
        }
        net::doubt(&self.models_dir().join(&d.id));
        self.edit(|s| s.state.downloads.get_mut(id).map(|x| x.status = "installing".into()));
        self.check_models();
    }

    /// The same for the model file the app runs as its AI, which lies in the folder of its download.
    pub(super) fn look_again_at_the_brain(&self) {
        let file = lock(&self.saved).fields.get(net::THIS_PC).and_then(|f| f.get("model")).map(PathBuf::from);
        if let Some(id) = file.as_deref().and_then(Path::parent).and_then(Path::file_name) {
            self.look_again(&id.to_string_lossy());
        }
    }

    pub fn download(&self, id: &str) -> Result<(), String> {
        let d = net::catalog().downloads.iter().find(|d| d.id == id).ok_or("Unknown model.")?.clone();
        let stop = Arc::new(AtomicBool::new(false));
        // A download already running keeps its own stop flag (review 3, point 16).
        match lock(&self.downloads).entry(id.into()) {
            std::collections::hash_map::Entry::Occupied(_) => return Ok(()),
            std::collections::hash_map::Entry::Vacant(v) => {
                v.insert(stop.clone());
            }
        }
        let total: u64 = d.files.iter().map(|f| f.size).sum();
        let key = d.id.clone();
        let set = move |a: &App, done, status: &str, message: Option<String>| {
            a.edit(|s| s.state.downloads.insert(key.clone(), store::Download { done, total, status: status.into(), message }));
            a.ui.emit("download", json!({"id": key, "done": done, "total": total, "status": status}));
        };
        set(self, 0, "downloading", None);
        let set = set.clone();
        let me = self.me();
        let dir = self.models_dir();
        let base = net::ollama_base(&lock(&self.saved).fields);
        tokio::spawn(async move {
            let ui = &me.ui;
            let progress = |done, total| {
                ui.emit("download", json!({"id": d.id, "done": done, "total": total, "status": "downloading"}));
            };
            let r = match &d.ollama {
                // Ollama keeps the model itself; it is ready once Ollama lists it.
                Some(name) => net::ollama_pull(&base, name, &stop, &progress).await,
                None => match net::download(&d, &dir, &stop, &progress).await {
                    Ok(folder) => {
                        set(&me, total, "installing", None);
                        net::unpack(&folder)
                            .await
                            .map_err(|e| net::room(&d, &dir, net::free_on(&dir)).err().unwrap_or(e))
                            .and_then(|()| net::installed(&d, &dir))
                    }
                    Err(e) => Err(e),
                },
            };
            lock(&me.downloads).remove(&d.id);
            match r {
                Ok(()) => {
                    set(&me, total, "ready", None);
                    me.fill_role(&d);
                }
                Err(_) if stop.load(SeqCst) => {
                    me.edit(|s| s.state.downloads.remove(&d.id));
                }
                Err(e) => set(&me, 0, "failed", Some(e)),
            }
        });
        Ok(())
    }

    /// A finished model becomes its role if none was chosen, even when setup ended meanwhile (review 19, 2 #5).
    fn fill_role(&self, d: &net::Downloadable) {
        if lock(&self.saved).state.roles.get(&d.role).is_none_or(Option::is_none) {
            let _ = self.choose(&d.role, &d.id);
        }
    }

    /// Voice models the person already has, in `folder` (r31y).
    pub async fn import_models(&self, folder: &str) -> Result<String, String> {
        let voices: Vec<_> = net::catalog().downloads.iter().filter(|d| d.ollama.is_none()).cloned().collect();
        self.import_from(Path::new(folder), &voices).await
    }

    /// Files in `folder`, three folders deep and at most 5000, that match every file of a model by size and then
    /// by checksum are linked (same drive) or copied into the models folder, checked as a download is, and
    /// installed; an empty role is filled. The person's own files are only read, never moved or changed.
    async fn import_from(&self, folder: &Path, catalog: &[net::Downloadable]) -> Result<String, String> {
        if !folder.is_dir() {
            return Err("That folder is not there. Choose another.".into());
        }
        let mut files = vec![];
        files_in(folder, 3, &mut files);
        let dir = self.models_dir();
        let (mut found, mut bad) = (vec![], vec![]);
        for d in catalog {
            if lock(&self.saved).state.downloads.get(&d.id).is_some_and(|x| x.status == "ready") {
                continue;
            }
            let mut picked = vec![];
            for f in &d.files {
                for (p, size) in &files {
                    if *size == f.size && net::whole(p, f).await {
                        picked.push((p.clone(), net::file_name(&f.url)));
                        break;
                    }
                }
            }
            if picked.len() != d.files.len() {
                continue;
            }
            let to = dir.join(&d.id);
            let made = !to.exists();
            let r = async {
                std::fs::create_dir_all(&to).map_err(|e| format!("Could not make the folder {}: {e}", to.display()))?;
                for (from, name) in &picked {
                    let target = to.join(name);
                    if !target.exists() {
                        let r = std::fs::hard_link(from, &target).or_else(|_| std::fs::copy(from, &target).map(drop));
                        r.map_err(|e| format!("Could not copy {name}: {e}"))?;
                    }
                }
                net::unpack(&to).await?;
                net::verify(d, &dir).await
            };
            match r.await {
                Ok(()) => {
                    let total = d.files.iter().map(|f| f.size).sum();
                    let x = store::Download { done: total, total, status: "ready".into(), message: None };
                    self.edit(|s| s.state.downloads.insert(d.id.clone(), x));
                    self.fill_role(d);
                    found.push(d.id.clone());
                }
                Err(e) => {
                    if made {
                        let _ = std::fs::remove_dir_all(&to);
                    }
                    bad.push(format!("{} did not pass its check: {e}", d.id));
                }
            }
        }
        let mut said = match found.as_slice() {
            [] if bad.is_empty() => {
                let mut names: Vec<String> =
                    catalog.iter().filter_map(|d| d.files.first()).map(|f| net::file_name(&f.url)).collect();
                names.dedup();
                format!("Nothing there matched. I look for these files: {}.", names.join(", "))
            }
            [] => String::new(),
            [one] => format!("Found {one}. It is ready to use."),
            many => format!("Found {}. They are ready to use.", many.join(", ")),
        };
        for b in bad {
            said = format!("{said} {b}").trim().to_string();
        }
        Ok(said)
    }

    /// Stops the download; the part already fetched is kept, so starting again resumes.
    pub fn cancel_download(&self, id: &str) {
        if let Some(s) = lock(&self.downloads).get(id) {
            s.store(true, SeqCst);
        }
    }

    pub async fn delete_model(&self, id: &str) -> Result<(), String> {
        let d = net::catalog().downloads.iter().find(|d| d.id == id).ok_or("Unknown model.")?;
        self.cancel_download(id);
        // The download must have stopped writing before its folder goes.
        for _ in 0..100 {
            if !lock(&self.downloads).contains_key(id) {
                break;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
        if lock(&self.downloads).contains_key(id) {
            return Err("The download is still stopping. Try again in a moment.".into());
        }
        let p = self.models_dir().join(id);
        // A model Ollama had before we looked is the person's: it is only forgotten here (r31y).
        let found = lock(&self.saved).state.downloads.get(id).is_some_and(|x| x.message.as_deref() == Some(FOUND));
        if let Some(name) = d.ollama.as_ref().filter(|_| !found) {
            let base = net::ollama_base(&lock(&self.saved).fields);
            net::ollama_delete(&base, name).await?;
        } else if p.exists() {
            std::fs::remove_dir_all(&p).map_err(|e| format!("Could not delete the model: {e}"))?;
        }
        let chosen = d.ollama.as_ref().map(|n| format!("ollama:{n}"));
        self.edit(|s| {
            s.state.downloads.remove(id);
            for r in s.state.roles.values_mut() {
                if r.as_deref() == Some(id) || (chosen.is_some() && *r == chosen) {
                    *r = None;
                }
            }
        });
        Ok(())
    }

    // ------------------------------------------------------------ history, usage
}

/// Files under `dir`, `depth` folders down, with their sizes; at most 5000.
fn files_in(dir: &Path, depth: u32, out: &mut Vec<(PathBuf, u64)>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        if out.len() >= 5000 {
            return;
        }
        match e.metadata() {
            Ok(m) if m.is_file() => out.push((e.path(), m.len())),
            Ok(m) if m.is_dir() && depth > 0 => files_in(&e.path(), depth - 1, out),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    /// Models already in the models folder show as installed with no download; files that do not fit say what
    /// is missing; a cancelled download's part file is not a model.
    #[tokio::test]
    async fn models_already_on_this_pc_are_found() {
        let (a, dir) = app_with("findmodels", &Arc::new(Ear::default()), Slow(vec![]));
        let models = dir.join("models");
        let put = |id: &str, file: &str, size: u64| {
            std::fs::create_dir_all(models.join(id)).unwrap();
            std::fs::File::create(models.join(id).join(file)).unwrap().set_len(size).unwrap();
        };
        put("piper-kristin-medium", "vits-piper-en_US-kristin-medium.tar.bz2", 67_259_230);
        put("piper-kristin-medium", "lexicon-us-en.txt", 5_956_885);
        put("moonshine-tiny-int8", "tokens.txt", 5);
        put("piper-lessac-medium", "vits-piper-en_US-lessac-medium.tar.bz2.part", 5);
        a.edit(|s| s.models_dir = Some(models.display().to_string()));
        assert_eq!(a.check_models(), 1);
        let got = a.state().downloads;
        assert_eq!(got["piper-kristin-medium"].status, "installing", "found whole, checksum next");
        let bad = &got["moonshine-tiny-int8"];
        assert_eq!(bad.status, "failed");
        assert!(bad.message.as_deref().unwrap().starts_with("Found on this PC. "), "{bad:?}");
        assert!(!got.contains_key("piper-lessac-medium"));
        assert!(
            a.set_models_folder(&models.join("piper-kristin-medium").display().to_string()).unwrap().contains("Models now go to")
        );
        assert_eq!(a.models_folder(), models.display().to_string(), "a model's own folder means the one that holds it");
        assert!(a.set_models_folder("not a folder").is_err());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31h bug 5: a models folder whose drive is gone keeps every model as it was, at start and when checked,
    /// and says so. When a model is needed and the folder is back, the models are checked again.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_models_folder_that_is_gone_keeps_the_models() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with("gonemodels", &ear, Slow(vec![]));
        let (gone, id) = (dir.join("gone"), "moonshine-tiny-int8");
        a.edit(|s| {
            s.models_dir = Some(gone.display().to_string());
            s.state.downloads.insert(id.into(), store::Download { done: 5, total: 5, status: "ready".into(), message: None });
        });
        drop(a);
        let b = App::at(dir.clone(), Box::new(Rec(got.clone())), Box::new(Mute));
        assert_eq!(b.state().downloads[id].status, "installing", "kept at start");
        b.check_models();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert_eq!(b.state().downloads[id].status, "installing", "kept when checked");
        assert!(lock(&got).iter().any(|t| t.contains("is not there")), "{:?}", lock(&got));
        std::fs::create_dir_all(&gone).unwrap();
        assert!(b.choose("hear", id).is_err(), "not checked yet");
        let failed = || b.state().downloads[id].status == "failed";
        assert!(soon(failed).await, "looked at again: its files are not in the folder");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31h bug 6: the models folder does not change while a download runs, and a folder that takes no files is
    /// refused at once.
    #[tokio::test]
    async fn the_models_folder_stays_during_a_download_and_must_take_files() {
        let (a, dir) = app_with("movemodels", &Arc::new(Ear::default()), Slow(vec![]));
        let new = dir.join("new");
        std::fs::create_dir_all(&new).unwrap();
        lock(&a.downloads).insert("whisper-base.en".into(), Arc::new(AtomicBool::new(false)));
        assert!(a.set_models_folder(&new.display().to_string()).unwrap_err().contains("downloading"));
        lock(&a.downloads).clear();
        let icacls = |args: &[&str]| std::process::Command::new("icacls").arg(&new).args(args).output().unwrap();
        // Everyone may not add files here (our own test folder only).
        assert!(icacls(&["/deny", "*S-1-1-0:(OI)(CI)(W)"]).status.success());
        let r = a.set_models_folder(&new.display().to_string());
        icacls(&["/remove:d", "*S-1-1-0"]);
        assert!(r.unwrap_err().contains("cannot save files"));
        assert!(a.set_models_folder(&new.display().to_string()).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31s bug 24: an unpack cut off by a crash or a full disk (only the first file out of the archive) is never
    /// "ready" as it is. Owner, r32b: the quick check lets it pass; the full check unpacks a whole archive again
    /// (`net::a_voice_without_the_mark_is_unpacked_again_from_its_archive`) and refuses one that is not whole.
    #[tokio::test]
    async fn r31s_24_a_half_unpacked_model_is_not_installed() {
        let dir = std::env::temp_dir().join(format!("sc-r31s-24-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let d = net::catalog().downloads.iter().find(|d| d.id == "piper-lessac-medium").unwrap();
        let folder = dir.join(&d.id);
        std::fs::create_dir_all(folder.join("vits-piper-en_US-lessac-medium")).unwrap();
        for f in &d.files {
            let name = f.url.rsplit('/').next().unwrap();
            std::fs::File::create(folder.join(name)).unwrap().set_len(f.size).unwrap();
        }
        // tar stopped after its first file: no .onnx model, no espeak data.
        std::fs::write(folder.join("vits-piper-en_US-lessac-medium").join("tokens.txt"), "a 1\n").unwrap();
        let r = net::verify(d, &dir).await;
        let _ = std::fs::remove_dir_all(dir);
        assert!(r.is_err(), "a cut-off unpack counts as installed");
    }

    /// 28 Dec, one of the 10 people: right after a restart the local AI was refused with "still being checked".
    #[tokio::test(flavor = "multi_thread")]
    async fn a_model_checked_before_can_be_chosen_right_after_a_restart() {
        let (a, dir) = app_with("restart", &Arc::new(Ear::default()), Slow(vec![]));
        let (models, id) = (dir.join("models"), "moonshine-tiny-int8");
        let d = net::catalog().downloads.iter().find(|d| d.id == id).unwrap();
        std::fs::create_dir_all(models.join(id)).unwrap();
        let file = |i: usize| models.join(id).join(net::file_name(&d.files[i].url));
        for (i, f) in d.files.iter().enumerate() {
            std::fs::File::create(file(i)).unwrap().set_len(f.size).unwrap();
        }
        net::tests::vouch(d, &models);
        a.edit(|s| {
            s.models_dir = Some(models.display().to_string());
            s.state.downloads.insert(id.into(), store::Download { done: 5, total: 5, status: "ready".into(), message: None });
        });
        drop(a);
        // Nothing has checked it in this run yet.
        let b = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        assert_eq!(b.choose("hear", id), Ok(()));
        drop(b);
        // Changed since: not taken until it is summed, and then said to be damaged.
        let later = std::time::SystemTime::now() + Duration::from_secs(5);
        std::fs::File::options().write(true).open(file(0)).unwrap().set_modified(later).unwrap();
        let c = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        assert!(c.choose("hear", id).is_err());
        c.check_models();
        assert!(soon(|| c.state().downloads[id].status == "failed").await);
        assert!(c.choose("hear", id).unwrap_err().contains("is damaged. Download the model again."));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 28 Dec: damage that changes neither size nor time is found when the model does not load, once a run.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_model_that_would_not_load_is_summed_again_once() {
        let (a, dir) = app_with("lookagain", &Arc::new(Ear::default()), Slow(vec![]));
        let models = dir.join("models");
        let d = net::catalog().downloads.iter().find(|d| d.id == "moonshine-tiny-int8").unwrap();
        std::fs::create_dir_all(models.join(&d.id)).unwrap();
        for f in &d.files {
            std::fs::File::create(models.join(&d.id).join(net::file_name(&f.url))).unwrap().set_len(f.size).unwrap();
        }
        net::tests::vouch(d, &models);
        // Any file in a download's folder will do as the AI's.
        let brain = models.join(&d.id).join(net::file_name(&d.files[0].url));
        a.edit(|s| {
            s.models_dir = Some(models.display().to_string());
            s.fields.entry(net::THIS_PC.into()).or_default().insert("model".into(), brain.display().to_string());
        });
        let status = |want: &'static str| {
            let a = a.clone();
            async move {
                for _ in 0..1200 {
                    if a.state().downloads.get("moonshine-tiny-int8").is_some_and(|x| x.status == want) {
                        return true;
                    }
                    tokio::time::sleep(Duration::from_millis(50)).await;
                }
                false
            }
        };
        a.check_models();
        assert!(status("ready").await, "its size and time are those of the sum");
        a.look_again_at_the_brain();
        assert!(status("failed").await);
        let said = a.state().downloads["moonshine-tiny-int8"].message.clone().unwrap_or_default();
        assert!(said.contains("is damaged. Download the model again."), "{said}");
        // Once a run: a model that is whole and still will not load is not summed at every try.
        a.edit(|s| s.state.downloads.get_mut("moonshine-tiny-int8").unwrap().status = "ready".into());
        a.look_again_at_the_brain();
        assert_eq!(a.state().downloads["moonshine-tiny-int8"].status, "ready");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 19, section 2 #5: a model that finishes after setup ended still fills its empty role.
    #[test]
    fn a_finished_model_fills_its_empty_role() {
        let dir = std::env::temp_dir().join(format!("sc-app-fill-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let d = net::catalog().downloads.iter().find(|d| d.role == "brain" && d.ollama.is_some()).unwrap();
        a.edit(|s| {
            s.state.first_run = false;
            s.state.roles.insert("brain".into(), None);
            s.state.downloads.insert(d.id.clone(), store::Download { done: 1, total: 1, status: "ready".into(), message: None });
        });
        a.fill_role(d);
        assert_eq!(a.state().roles["brain"], Some(role_value(&d.id).unwrap()));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31y point 3: a model file the person already has, three folders down, is found by size and then by
    /// checksum (a file of the same size that differs is not), linked or copied in, checked and installed.
    /// Their own file stays as it was. Nothing that matches says which files it looks for.
    #[tokio::test]
    async fn voice_models_the_person_has_are_brought_in() {
        use sha2::Digest;
        let (a, dir) = app_with("ownmodels", &Arc::new(Ear::default()), Slow(vec![]));
        let (mine, models) = (dir.join("mine"), dir.join("models"));
        std::fs::create_dir_all(mine.join("a").join("b")).unwrap();
        std::fs::create_dir_all(&models).unwrap();
        a.edit(|s| s.models_dir = Some(models.display().to_string()));
        let body = b"a small hearing model";
        let sha: String = sha2::Sha256::digest(body).iter().map(|b| format!("{b:02x}")).collect();
        std::fs::write(mine.join("same-size-other.bin"), b"a small hearing modeL").unwrap();
        let own = mine.join("a").join("b").join("renamed.bin");
        std::fs::write(&own, body).unwrap();
        let d = net::Downloadable {
            id: "test-ear".into(),
            role: "hear".into(),
            files: vec![net::File { url: "https://x/ggml-test.bin".into(), sha256: sha, size: body.len() as u64 }],
            ollama: None,
        };
        let said = a.import_from(&mine, std::slice::from_ref(&d)).await.unwrap();
        assert!(said.contains("test-ear"), "{said}");
        assert_eq!(a.state().downloads["test-ear"].status, "ready");
        assert_eq!(std::fs::read(models.join("test-ear").join("ggml-test.bin")).unwrap(), body);
        assert_eq!(std::fs::read(&own).unwrap(), body, "the person's file is unchanged");
        let mut other = net::Downloadable { id: "other".into(), ..d };
        other.files[0].sha256 = "00".into();
        let none = a.import_from(&mine, &[other]).await.unwrap();
        assert!(none.starts_with("Nothing there matched") && none.contains("ggml-test.bin"), "{none}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
