//! Connections: keys and found agents, testing them, the model lists, and which model each role uses.

use super::*;

/// The brain `role` gave a real answer: a found agent that was only "installed" is now "ready".
/// A reply made on this PC with no call to the agent (an instant command) does not count.
pub(super) fn answered(conns: &mut BTreeMap<String, Conn>, role: &str, report: &sc_brain::planner::Report) -> bool {
    if report.calls == 0 || report.reply.is_empty() {
        return false;
    }
    let id = role.split(':').next().unwrap_or(role);
    let Some(c) = conns.get_mut(id).filter(|c| c.status == "installed") else { return false };
    (c.status, c.message, c.tested) = ("ready".into(), "It answered a request.".into(), Some(store::now()));
    true
}

/// A downloaded model is chosen or run only once its check has passed (review 5, point 11).
/// "installing" covers both the end of a download and the check after start.
pub(super) fn usable(st: &AppState, id: &str) -> Result<(), String> {
    if !net::catalog().downloads.iter().any(|d| d.id == id) {
        return Ok(());
    }
    match st.downloads.get(id) {
        Some(d) if d.status == "ready" => Ok(()),
        Some(d) if d.status == "failed" => Err(d.message.clone().unwrap_or("This model is damaged. Download it again.".into())),
        Some(_) => Err("This model is still being checked. Try again in a moment.".into()),
        None => Err("Download this model first.".into()),
    }
}

/// What a role keeps for a chosen id: an Ollama download is its model on the Ollama connection,
/// and a model connection needs a model (an agent does not).
pub(super) fn role_value(id: &str) -> Result<String, String> {
    if let Some(name) = net::catalog().downloads.iter().find(|d| d.id == id).and_then(|d| d.ollama.as_ref()) {
        return Ok(format!("ollama:{name}"));
    }
    if !id.contains(':') && net::connector(id).is_some_and(|c| c.kind == "model") {
        return Err("Choose a model for this connection first.".into());
    }
    Ok(id.into())
}

/// A catalog model the local Ollama already had: it is not ours to delete there.
pub(super) const FOUND: &str = "Found in Ollama.";

/// The card's sentence when no model of a local server can use tools (r31y).
pub(super) const NO_TOOLS: &str =
    "None of its models can use tools, so none can think for you yet: get one that can, such as qwen3.5:4b.";

/// The model a local server thinks with: one that can use tools; of those one that sees; of those one our
/// catalog knows, qwen3.5:4b before a larger one (r39m); else the first. `None` caps: the server does not say, so it may. Err: none can use tools.
pub(super) fn pick_brain(models: &[(String, Option<Vec<String>>)]) -> Result<String, &'static str> {
    let has = |c: &Option<Vec<String>>, what: &str| c.as_ref().is_some_and(|c| c.iter().any(|x| x == what));
    let bare = |n: &str| n.strip_suffix(":latest").unwrap_or(n).to_string();
    let ours = |n: &str, role: Option<&str>| {
        let d = net::catalog().downloads.iter().filter(|d| role.is_none_or(|r| d.role == r));
        d.filter_map(|d| d.ollama.as_deref()).any(|o| bare(o) == bare(n))
    };
    models
        .iter()
        .filter(|(n, c)| !n.contains("embed") && (c.is_none() || has(c, "tools")))
        .min_by_key(|(n, c)| (!(has(c, "vision") || ours(n, Some("vision"))), !ours(n, None), bare(n) != "qwen3.5:4b"))
        .map(|(n, _)| n.clone())
        .ok_or(NO_TOOLS)
}

/// A catalog download that is GGUF files: (its model file name, its vision part's file name).
pub(super) fn gguf_files(d: &net::Downloadable) -> (Option<String>, Option<String>) {
    let names: Vec<String> = d.files.iter().map(|f| net::file_name(&f.url)).filter(|n| n.ends_with(".gguf")).collect();
    let mmproj = names.iter().find(|n| n.starts_with("mmproj")).cloned();
    (names.into_iter().find(|n| !n.starts_with("mmproj")), mmproj)
}

/// A connection's name in a sentence.
pub(super) fn shown(id: &str) -> &str {
    match id {
        "ollama" => "Ollama",
        "lm-studio" => "LM Studio",
        "llama-cpp" => "llama.cpp",
        "elevenlabs" => "ElevenLabs",
        "openai-voice" => "OpenAI",
        "deepgram" => "Deepgram",
        "openai-live" => "Live voice: OpenAI",
        "gemini-live" => "Live voice: Gemini",
        "groq-whisper" => "Groq",
        "claude-code" => "Claude Code",
        "codex" => "Codex",
        "gemini-cli" => "Gemini CLI",
        "opencode" => "OpenCode",
        "kimi-code" => "Kimi Code",
        "windows-voices" => "Windows",
        "openai" => "OpenAI",
        "anthropic" => "Anthropic Claude",
        "gemini" => "Google Gemini",
        "deepseek" => "DeepSeek",
        "qwen" => "Qwen",
        "glm" => "GLM",
        "kimi" => "Kimi",
        "grok" => "Grok",
        "mistral" => "Mistral",
        "openrouter" => "OpenRouter",
        "groq" => "Groq",
        "custom-address" => "Custom address",
        other => other,
    }
}

/// A GGUF file as the app runs it: its role value and the fields that keep its path. Err: it cannot be used.
pub(super) fn here(name: &str, model: &Path, mmproj: Option<&Path>) -> Result<(String, BTreeMap<String, String>), String> {
    // Read again: the card's facts came from the page, the file is the truth.
    let info = crate::runtime::gguf::read(model)?;
    if !info.tools {
        return Err("It cannot use tools, so it cannot act for you. It can only chat.".into());
    }
    let mut fields = BTreeMap::from([("model".to_string(), model.display().to_string())]);
    if let Some(m) = mmproj.filter(|m| crate::runtime::gguf::read(m).is_ok_and(|i| i.mmproj)) {
        fields.insert("mmproj".into(), m.display().to_string());
    }
    if let Some(p) = info.params {
        fields.insert("params".into(), p.to_string());
    }
    Ok((format!("{}:{}", net::THIS_PC, name.replace(':', " ")), fields))
}

impl App {
    /// Ollama models that can talk at all. One that only turns words into numbers for search is never offered as the
    /// thinking AI; one without tools stays (the small AI's way needs none), and so do all of an older server.
    async fn talking_models(id: &str, fields: &BTreeMap<String, String>, mut list: Vec<Value>) -> Vec<Value> {
        if id != "ollama" || list.is_empty() {
            return list;
        }
        let Some(base) = net::server(id, fields) else { return list };
        let mut checking = tokio::task::JoinSet::new();
        for m in &list {
            let (Some(role), Some(name)) = (m["id"].as_str(), m["name"].as_str()) else { continue };
            let (role, name, base) = (role.to_string(), name.to_string(), base.clone());
            checking
                .spawn(async move { (role, net::ollama_caps(&base, &name).await.map(|c| c.iter().any(|x| x == "completion"))) });
        }
        let mut able = BTreeMap::new();
        while let Some(Ok((role, talks))) = checking.join_next().await {
            if let Some(talks) = talks {
                able.insert(role, talks);
            }
        }
        list.retain(|m| m["id"].as_str().is_none_or(|role| able.get(role).is_none_or(|talks| *talks)));
        list
    }

    /// What the local servers we support already have, each asked at its saved or usual address for at most 1 s
    /// (r31y). Only read: nothing is started, pulled or deleted. A catalog model Ollama has shows as installed.
    pub async fn local_models(&self) -> Vec<Value> {
        let ask = |id: &'static str| {
            let fields = self.fields(id);
            let off = self.get("/privacy/device_only") == true && net::reaches_out(id, &fields);
            async move {
                let got = tokio::time::timeout(Duration::from_secs(1), async {
                    let list = net::models(id, &fields).await?;
                    Ok::<_, String>(Self::talking_models(id, &fields, list).await)
                });
                let list = if off { vec![] } else { got.await.ok().and_then(Result::ok).unwrap_or_default() };
                list.into_iter().map(move |mut m| (m["server"] = json!(id), m).1)
            }
        };
        let (o, l, c) = tokio::join!(ask("ollama"), ask("lm-studio"), ask("llama-cpp"));
        let all: Vec<Value> = o.chain(l).chain(c).collect();
        let has: Vec<&str> = all.iter().filter_map(|m| m["id"].as_str()?.strip_prefix("ollama:")).collect();
        let bare = |n: &str| n.strip_suffix(":latest").unwrap_or(n).to_string();
        self.edit(|s| {
            for d in net::catalog()
                .downloads
                .iter()
                .filter(|d| d.ollama.as_deref().is_some_and(|o| has.iter().any(|h| bare(h) == bare(o))))
            {
                if s.state.downloads.get(&d.id).is_none_or(|x| x.status == "failed") {
                    let found = store::Download { done: 0, total: 0, status: "ready".into(), message: Some(FOUND.into()) };
                    s.state.downloads.insert(d.id.clone(), found);
                }
            }
        });
        all
    }

    /// A local server or voice service that just tested well does the jobs nobody does yet, and one toast says so
    /// (r31y). A job the person gave is never taken. Returns the card's sentence when no model of it can think.
    async fn take_empty_jobs(&self, id: &str, fields: &BTreeMap<String, String>) -> Option<&'static str> {
        let c = net::connector(id)?;
        let free = |r: &str| lock(&self.saved).state.roles.get(r).is_none_or(Option::is_none);
        if c.kind == "model" && c.local && free("brain") {
            let base = net::server(id, fields)?;
            let mut named = vec![];
            for m in net::models(id, fields).await.ok()?.iter().take(30) {
                let n = m["name"].as_str()?.to_string();
                let caps = if id == "ollama" { net::ollama_caps(&base, &n).await } else { None };
                named.push((n, caps));
            }
            let n = match pick_brain(&named) {
                Ok(n) => n,
                Err(why) => return Some(why),
            };
            // Disconnected while its models were read: not the person's any more (r32b).
            if !lock(&self.saved).state.connections.contains_key(id) {
                return None;
            }
            self.choose("brain", &format!("{id}:{n}")).ok()?;
            self.toast(&format!("{} thinks for you now, with {n}. Change it in Connections.", shown(id)), "ok");
        } else if c.kind == "voice" {
            let took: Vec<&str> = c.roles.iter().filter(|r| free(r) && self.choose(r, id).is_ok()).map(String::as_str).collect();
            let what = match took.as_slice() {
                ["hear"] => "hears you",
                ["speak"] => "speaks",
                [] => return None,
                _ => "hears you and speaks",
            };
            self.toast(&format!("{} {what} for you now. Change it in Connections.", shown(id)), "ok");
        }
        None
    }

    /// Saves secret fields in Credential Manager and the rest in settings, then tests.
    pub async fn connect(&self, id: &str, fields: BTreeMap<String, String>) -> Value {
        let Some(c) = net::connector(id) else { return json!({"ok": false, "message": "Unknown connection."}) };
        let secrets = c.fields.iter().filter(|f| f.secret).count();
        // Fields not sent keep their saved value, so one field can change without retyping the rest.
        let mut plain = lock(&self.saved).fields.get(id).cloned().unwrap_or_default();
        for f in &c.fields {
            let v = fields.get(&f.key).map(|v| v.trim()).unwrap_or_default();
            if f.secret {
                if !v.is_empty()
                    && let Err(e) = store::key_set(&store::key_name(id, &f.key, secrets), v)
                {
                    return json!({"ok": false, "message": e});
                }
            } else if !v.is_empty() {
                plain.insert(f.key.clone(), v.to_string());
            } else if fields.contains_key(&f.key) {
                plain.remove(&f.key);
            }
        }
        self.edit(|s| {
            s.fields.insert(id.into(), plain);
            s.state
                .connections
                .insert(id.into(), Conn { status: "testing".into(), message: "Testing".into(), ..Default::default() });
        });
        self.test(id).await
    }

    /// A connection's saved non-secret fields (never a key).
    pub fn fields(&self, id: &str) -> BTreeMap<String, String> {
        lock(&self.saved).fields.get(id).cloned().unwrap_or_default()
    }

    pub async fn test(&self, id: &str) -> Value {
        let fields = lock(&self.saved).fields.get(id).cloned().unwrap_or_default();
        let had = lock(&self.saved).state.connections.contains_key(id);
        // Review 8, B9: with Only this PC even a test sends nothing out.
        let (ok, status, message) = match self.get("/privacy/device_only") == true && net::reaches_out(id, &fields) {
            true => {
                (false, "setup".into(), "Not tested: it is not on this PC, and your privacy setting says Only this PC.".into())
            }
            false => net::test(id, &fields).await,
        };
        let message = match ok {
            true => self.take_empty_jobs(id, &fields).await.map_or(message.clone(), |why| format!("{message} {why}")),
            false => message,
        };
        self.edit(|s| {
            // Disconnected while the test ran: it stays gone (r31s bug 22).
            if !had || s.state.connections.contains_key(id) {
                let c = Conn { status, message: message.clone(), tested: Some(store::now()), account: None };
                s.state.connections.insert(id.into(), c);
            } else {
                // A job it took after the Disconnect goes with it (r32b).
                for r in s.state.roles.values_mut() {
                    if r.as_deref().is_some_and(|v| v == id || v.starts_with(&format!("{id}:"))) {
                        *r = None;
                    }
                }
            }
        });
        *self.kit.lock().await = None;
        *lock(&self.model) = None;
        json!({"ok": ok, "message": message})
    }

    pub async fn disconnect(&self, id: &str) {
        let secrets = net::connector(id)
            .map(|c| c.fields.iter().filter(|f| f.secret).map(|f| f.key.clone()).collect::<Vec<_>>())
            .unwrap_or_default();
        // A test never deletes a key the owner saved.
        for k in secrets.iter().filter(|_| !cfg!(test)) {
            let _ = store::key_delete(&store::key_name(id, k, secrets.len()));
        }
        self.edit(|s| {
            s.state.connections.remove(id);
            s.fields.remove(id);
            for r in s.state.roles.values_mut() {
                if r.as_deref().is_some_and(|v| v == id || v.starts_with(&format!("{id}:"))) {
                    *r = None;
                }
            }
        });
        *self.kit.lock().await = None;
        *lock(&self.model) = None;
        // r39b: a live voice without its service is off, its open call too.
        if self.get("/voice/live") == id {
            let _ = self.set("voice.live", json!("")).await;
        }
    }

    /// Agents installed on this PC show as ready without any typing.
    pub fn find_agents(&self) {
        let found = net::agents_on_path();
        self.edit(|s| {
            for (id, path) in found {
                s.state.connections.entry(id.into()).or_insert(Conn {
                    status: "installed".into(),
                    message: format!("Found at {}. Not tried yet.", path.display()),
                    ..Default::default()
                });
            }
        });
    }

    pub async fn models(&self, provider: &str) -> Result<Vec<Value>, String> {
        let fields = lock(&self.saved).fields.get(provider).cloned().unwrap_or_default();
        if self.get("/privacy/device_only") == true && net::reaches_out(provider, &fields) {
            return Err("It is not on this PC, and your privacy setting says Only this PC.".into());
        }
        let list = net::models(provider, &fields).await?;
        Ok(Self::talking_models(provider, &fields, list).await)
    }

    pub fn choose(&self, role: &str, id: &str) -> Result<(), String> {
        if !store::ROLES.contains(&role) {
            return Err(format!("Unknown role: {role}"));
        }
        // The catalog says what may fill a role: a download its own role, a connection the roles it lists.
        // A model file the app runs itself (`use_found`) thinks and, with its vision part, sees.
        if id.starts_with(&format!("{}:", net::THIS_PC)) {
            if !["brain", "vision"].contains(&role) {
                return Err("That one cannot do this job. Choose another.".into());
            }
        } else if let Some(d) = net::catalog().downloads.iter().find(|d| d.id == id) {
            // An Ollama download thinks too: it is stored as "ollama:<name>".
            if d.role != role && !(d.ollama.is_some() && role == "brain") {
                return Err("That model cannot do this job. Choose another.".into());
            }
        } else {
            let c = net::connector(id.split_once(':').map_or(id, |(c, _)| c))
                .ok_or("That is not an AI or voice Space Command knows.")?;
            if let Some(note) = &c.unsupported {
                return Err(note.clone());
            }
            if !c.roles.iter().any(|r| r == role) {
                return Err("That one cannot do this job. Choose another.".into());
            }
        }
        // "Use" on a search (embedding) model of a local server: it cannot answer anything (r32b).
        if role == "brain" && id.split_once(':').is_some_and(|(_, m)| m.contains("embed")) {
            return Err("That model only helps search: it cannot think. Choose another.".into());
        }
        if self.models_away.load(SeqCst) {
            self.check_models();
        }
        usable(&lock(&self.saved).state, id)?;
        if let Some(d) = net::catalog().downloads.iter().find(|d| d.id == id)
            && let (Some(model), mmproj) = gguf_files(d)
        {
            let dir = self.models_dir().join(&d.id);
            return self.run_here(&d.id, &dir.join(model), mmproj.map(|m| dir.join(m)).as_deref());
        }
        let value = role_value(id)?;
        self.edit(|s| s.state.roles.insert(role.into(), Some(value)));
        *lock(&self.model) = None;
        Ok(())
    }

    /// "Use" on what `scan_models` found. A brain model becomes the brain and the app starts it at once, hidden;
    /// a voice is brought in as the voice it is. Returns the sentence the card shows.
    pub async fn use_found(&self, f: crate::runtime::scan::Found) -> Result<String, String> {
        if let Some(why) = &f.why {
            return Err(why.clone());
        }
        if f.kind != "brain" {
            let dir = if f.path.is_dir() { f.path.clone() } else { f.path.parent().map(Path::to_path_buf).unwrap_or_default() };
            return self.use_voice(&f, &dir).await;
        }
        self.run_here(&f.name, &f.path, f.mmproj.as_deref())?;
        Ok(format!("{} thinks for you now. Starting it on this PC.", f.name))
    }

    /// "Use" on a voice: a catalog voice is brought in and chosen; any other runs from its own folder, which the role
    /// then holds (`voice::model_dir`).
    async fn use_voice(&self, f: &crate::runtime::scan::Found, dir: &Path) -> Result<String, String> {
        let now = |kind: &str, name: &str| {
            if kind == "hear" { format!("{name} hears you now.") } else { format!("{name} speaks for you now.") }
        };
        if let Some(id) = &f.voice {
            if !lock(&self.saved).state.downloads.get(id).is_some_and(|d| d.status == "ready") {
                let _ = self.import_models(&dir.to_string_lossy()).await;
            }
            if self.choose(&f.kind, id).is_ok() {
                return Ok(now(&f.kind, id));
            }
            // It only looks like the catalog's (another version, or a file short): it runs from its folder like any other.
        }
        // Read again: the card's facts came from the page, the files are the truth.
        let m = sc_voice::family::detect(dir).ok_or("There is no voice model in that folder now.")?;
        if let Some(why) = m.why {
            return Err(why);
        }
        // Tests use folders of empty files; `tests/ownvoice.rs` tries this with the built app.
        if !cfg!(test) {
            let exe = std::env::current_exe().map_err(|e| e.to_string())?;
            crate::voice::try_own_apart(&exe, dir, &self.models_dir()).await?;
        }
        self.edit(|s| s.state.roles.insert(m.kind.into(), Some(dir.to_string_lossy().into_owned())));
        Ok(now(m.kind, &f.name))
    }

    /// The brain is already known not to run.
    pub(super) fn brain_down(&self) -> bool {
        let role = self.brain_now().0;
        let id = role.split(':').next().unwrap_or_default();
        lock(&self.saved).state.connections.get(id).is_some_and(|c| c.status == "offline")
    }

    /// Whether the brain on this PC started: what the top of the window and its card say. A stopped start says nothing.
    pub(super) fn started(&self, role: &str, r: Result<(), String>) {
        let id = role.split(':').next().unwrap_or(role);
        if self.brain_now().0 != role || !(id == net::THIS_PC || net::connector(id).is_some_and(|c| c.local)) {
            return;
        }
        let down = self.brain_down();
        let (status, message) = match r {
            Ok(()) if down => ("ready", "It answered.".to_string()),
            Err(e) if !down && e != sc_brain::model::CANCELLED => ("offline", e),
            _ => return,
        };
        let c = Conn { status: status.into(), message, tested: Some(store::now()), account: None };
        self.edit(|s| s.state.connections.insert(id.into(), c));
    }

    /// A GGUF model file becomes the brain, run by the app itself; with its vision part it also sees, unless another
    /// vision model was chosen. It is started at once, so the first request does not wait for the load.
    fn run_here(&self, name: &str, model: &Path, mmproj: Option<&Path>) -> Result<(), String> {
        let (role, fields) = here(name, model, mmproj)?;
        self.take_here("brain", &role, fields);
        let me = self.me();
        let name = name.replace(':', " ");
        tokio::spawn(async move {
            let fields = lock(&me.saved).fields.clone();
            if let Ok(m) = net::make_model(&role, &fields) {
                let r = m.load(&Default::default(), &mut |_| {}).await;
                me.started(&role, r.clone());
                match r {
                    Ok(()) => me.toast(&format!("{name} is ready on this PC."), "ok"),
                    Err(e) => me.toast(&e, "error"),
                }
            }
        });
        Ok(())
    }

    /// The model file of `here` does `job` from now on.
    pub(super) fn take_here(&self, job: &str, role: &str, fields: BTreeMap<String, String>) {
        let sees = fields.contains_key("mmproj");
        let ours = |v: &Option<String>| v.as_deref().is_some_and(|v| v.starts_with(&format!("{}:", net::THIS_PC)));
        self.edit(|s| {
            s.fields.insert(net::THIS_PC.into(), fields);
            let message = format!("Runs on this PC: {}.", role.split_once(':').map_or(role, |r| r.1));
            let c = Conn { status: "ready".into(), message, tested: Some(store::now()), account: None };
            s.state.connections.insert(net::THIS_PC.into(), c);
            let old = s.state.roles.insert(job.into(), Some(role.into())).flatten();
            let vision = s.state.roles.get("vision").cloned().flatten();
            if job == "brain" && sees && (vision.is_none() || vision == old || ours(&vision)) {
                s.state.roles.insert("vision".into(), Some(role.into()));
            } else if job == "brain" && ours(&vision) {
                s.state.roles.insert("vision".into(), None); // the file it saw with is not the one that runs now
            }
        });
        *lock(&self.model) = None;
    }

    /// "Use my Claude" / "Use my ChatGPT": whether the tool is installed and signed in with its own sign-in (asked
    /// with its own status command; we never see the account).
    pub async fn account(&self, id: &str) -> Value {
        let Some((_, exe)) = net::agents_on_path().into_iter().find(|(a, _)| *a == id) else {
            return json!({"installed": false, "signed_in": false});
        };
        let status: &[&str] = if id == "codex" { &["login", "status"] } else { &["auth", "status"] };
        let mut c = tokio::process::Command::new(&exe);
        c.args(status).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        c.creation_flags(0x0800_0000);
        let ok = tokio::time::timeout(Duration::from_secs(15), c.status()).await.is_ok_and(|r| r.is_ok_and(|s| s.success()));
        json!({"installed": true, "signed_in": ok})
    }

    /// Opens the tool's own sign-in in its own window (and the browser page it opens); Space Command never sees it.
    pub fn sign_in(&self, id: &str) -> Result<(), String> {
        let (_, exe) = net::agents_on_path().into_iter().find(|(a, _)| *a == id).ok_or("It is not installed yet.")?;
        let args: &[&str] = match id {
            "codex" | "kimi-code" => &["login"],
            "gemini-cli" => &[], // it asks when it opens
            _ => &["auth", "login"],
        };
        own_window(&exe, args).map(drop).map_err(|e| format!("Could not open its sign-in: {e}"))
    }

    /// Installs Claude Code, Codex, Gemini CLI or OpenCode the official way, after the person said yes on the page.
    /// Node.js only where the maker has no other way (Gemini CLI). Then PATH is read again, so it is found now.
    pub async fn install_agent(&self, id: &str) -> Result<String, String> {
        let script = |url: &str| {
            (
                sc_hands::win_exe(sc_hands::POWERSHELL),
                vec![
                    "-NoProfile".to_string(),
                    "-ExecutionPolicy".into(),
                    "Bypass".into(),
                    "-Command".into(),
                    format!("irm {url} | iex"),
                ],
            )
        };
        let (prog, args) = match id {
            "claude-code" => script("https://claude.ai/install.ps1"),
            "codex" => script("https://chatgpt.com/codex/install.ps1"),
            "opencode" => return self.install_opencode().await,
            "gemini-cli" => ("npm.cmd".into(), ["install", "-g", "@google/gemini-cli"].map(String::from).to_vec()),
            _ => return Err("Space Command cannot install that one.".into()),
        };
        if id == "gemini-cli" && sc_brain::cli_agent::find("npm").is_none() {
            return Err(
                "Gemini CLI installs only with Node.js, which is not on this PC. Get it from nodejs.org, then try again.".into(),
            );
        }
        let mut c = tokio::process::Command::new(prog);
        c.args(&args).stdin(std::process::Stdio::null()).stdout(std::process::Stdio::null()).stderr(std::process::Stdio::null());
        c.creation_flags(0x0800_0000);
        let done = tokio::time::timeout(Duration::from_secs(600), c.status()).await;
        if !done.is_ok_and(|r| r.is_ok_and(|s| s.success())) {
            return Err("The install did not finish. Check the internet connection and try again.".into());
        }
        fresh_path(&[]);
        self.find_agents();
        Ok("Installed. Sign in with its own window if it asks.".into())
    }

    /// OpenCode's own Windows release (its makers support no package manager there), checked by its hash.
    async fn install_opencode(&self) -> Result<String, String> {
        let d = net::Downloadable {
            id: OPENCODE.0.into(),
            role: String::new(),
            files: vec![net::File { url: OPENCODE.1.into(), sha256: OPENCODE.2.into(), size: OPENCODE.3 }],
            ollama: None,
        };
        let dir = crate::store::dir().join("agents");
        let folder = net::download(&d, &dir, &std::sync::atomic::AtomicBool::new(false), &|_, _| {}).await?;
        net::unpack(&folder).await?;
        fresh_path(&[]);
        self.find_agents();
        if net::agents_on_path().iter().any(|(a, _)| *a == "opencode") {
            Ok("Installed. Sign in with its own window if it asks.".into())
        } else {
            Err("OpenCode was downloaded but its program was not in it.".into())
        }
    }

    // ------------------------------------------------------------ downloads
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;
    use sc_brain::planner::Report;

    /// Review 4, point 13: a found agent is "installed" until it gives one real answer.
    #[test]
    fn a_found_agent_is_ready_only_after_it_answers() {
        let mut c = BTreeMap::new();
        c.insert("codex".to_string(), Conn { status: "installed".into(), ..Default::default() });
        c.insert("openai".to_string(), Conn { status: "offline".into(), ..Default::default() });
        let said = |reply: &str, calls| {
            let mut r = Report::default();
            (r.reply, r.calls) = (reply.into(), calls);
            r
        };
        let real = said("Hi.", 1);
        // Review 5, point 13: an instant reply made on this PC never asked the agent.
        let instant = said("Done.", 0);
        assert!(!answered(&mut c, "codex:gpt-5.5", &instant), "an instant reply is not the agent's");
        assert!(!answered(&mut c, "openai:gpt-5", &real), "only an installed agent changes");
        assert!(answered(&mut c, "codex:gpt-5.5", &real));
        assert_eq!(c["codex"].status, "ready");
        assert!(!answered(&mut c, "codex", &real), "once is enough");
    }

    /// Review 5, point 11: a downloaded model is checked before it can be chosen or run.
    #[test]
    fn a_model_runs_only_after_its_check() {
        let id = net::catalog().downloads[0].id.clone();
        let mut st = Saved::load(std::path::Path::new("no such file")).state;
        let dl = |status: &str| store::Download { done: 0, total: 0, status: status.into(), message: None };
        st.downloads.insert(id.clone(), dl("installing"));
        assert!(usable(&st, &id).unwrap_err().contains("checked"));
        st.downloads.insert(id.clone(), dl("failed"));
        assert!(usable(&st, &id).is_err());
        st.downloads.clear();
        assert!(usable(&st, &id).is_err(), "not downloaded");
        st.downloads.insert(id.clone(), dl("ready"));
        assert_eq!(usable(&st, &id), Ok(()));
        assert_eq!(usable(&st, "openai:gpt-5"), Ok(()), "not a download");
    }

    /// r31s bug 22: a connection removed while its test runs stays removed when the test ends.
    #[tokio::test(flavor = "multi_thread")]
    async fn r31s_22_a_disconnect_during_a_test_stays() {
        let dir = std::env::temp_dir().join(format!("sc-r31s-22-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        // A local server of our own that answers slowly, so the test is still running at Disconnect.
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let port = l.local_addr().unwrap().port();
        std::thread::spawn(move || {
            if let Ok((s, _)) = l.accept() {
                std::thread::sleep(Duration::from_millis(800));
                drop(s);
            }
        });
        let fields = BTreeMap::from([("server".to_string(), format!("http://127.0.0.1:{port}"))]);
        let later = async {
            tokio::time::sleep(Duration::from_millis(300)).await;
            a.disconnect("ollama").await;
        };
        tokio::join!(a.connect("ollama", fields), later);
        let got = a.state().connections.get("ollama").cloned();
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!(got, None);
    }

    /// A role takes only an id the catalog says can fill it.
    #[test]
    fn choose_takes_only_ids_the_catalog_allows() {
        let dir = std::env::temp_dir().join(format!("sc-app-choose-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        for (role, id) in [
            ("brain", "openai:gpt-5"),
            ("vision", "claude-code:haiku"),
            ("code", "codex"),
            ("hear", "openai-voice"),
            ("speak", "windows-voices:Microsoft Zira"),
            ("speak", "elevenlabs"),
            ("speak", "deepgram"),
        ] {
            assert_eq!(a.choose(role, id), Ok(()), "{role} {id}");
        }
        for (role, id) in [
            ("vision", "deepseek:v3"),
            ("speak", "custom-mcp"),
            ("speak", "openai-voice"),
            ("code", "gemini-cli"),
            ("brain", "nothing"),
        ] {
            assert!(a.choose(role, id).is_err(), "{role} {id}");
        }
        let note = |id: &str| net::connector(id).unwrap().unsupported.clone();
        assert_eq!(a.choose("brain", "hermes-agent").err(), note("hermes-agent"));
        assert_eq!(a.choose("brain", "gmail").err(), note("gmail"));
        // A download fills only its own role; for that role it still needs to be on this PC.
        let hear = net::catalog().downloads.iter().find(|d| d.role == "hear").unwrap();
        assert!(!a.choose("brain", &hear.id).unwrap_err().contains("Download"));
        assert!(a.choose("hear", &hear.id).unwrap_err().contains("Download"));
        let ollama = net::catalog().downloads.iter().find(|d| d.ollama.is_some()).unwrap();
        assert!(!a.choose("brain", &ollama.id).unwrap_err().contains("cannot do this job"));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn a_role_keeps_an_ollama_model_and_never_a_bare_model_connection() {
        let d = net::catalog().downloads.iter().find(|d| d.ollama.is_some()).expect("an Ollama download");
        assert_eq!(role_value(&d.id), Ok(format!("ollama:{}", d.ollama.as_deref().unwrap())));
        for bare in ["ollama", "openai"] {
            assert_eq!(role_value(bare).unwrap_err(), "Choose a model for this connection first.", "{bare}");
        }
        for kept in ["ollama:qwen3.5:4b", "openai:gpt-5", "claude-code", "codex:gpt-5.5"] {
            assert_eq!(role_value(kept), Ok(kept.to_string()), "{kept}");
        }
        let voice = net::catalog().downloads.iter().find(|d| d.ollama.is_none()).expect("a file download");
        assert_eq!(role_value(&voice.id), Ok(voice.id.clone()));
    }

    /// r31y: a fake Ollama with a model for search, one that cannot use tools, one that uses tools, and one that
    /// uses tools, sees and is in our catalog. It answers every request with "It is four."
    fn ollama_with_models(req: &str, body: &str) -> (u16, Vec<String>) {
        let one = |l: &str| vec![l.to_string()];
        let model =
            serde_json::from_str::<Value>(body).ok().and_then(|v| v["model"].as_str().map(String::from)).unwrap_or_default();
        match req {
            "GET /api/tags" => (
                200,
                one(
                    r#"{"models":[{"name":"nomic-embed-text:latest"},{"name":"tiny:1b"},{"name":"tool:3b"},{"name":"qwen3.5:9b","size":6600000000}]}"#,
                ),
            ),
            "POST /api/show" => match model.as_str() {
                "qwen3.5:9b" => (200, one(r#"{"capabilities":["completion","tools","vision"]}"#)),
                "tool:3b" => (200, one(r#"{"capabilities":["completion","tools"]}"#)),
                "nomic-embed-text:latest" => (200, one(r#"{"capabilities":["embedding"]}"#)),
                _ => (200, one(r#"{"capabilities":["completion"]}"#)),
            },
            "GET /api/ps" => (200, one(r#"{"models":[{"name":"qwen3.5:9b"}]}"#)),
            "POST /api/chat" => {
                (200, one("{\"message\":{\"role\":\"assistant\",\"content\":\"It is four.\"},\"done\":true,\"eval_count\":3}\n"))
            }
            _ => (500, one(r#"{"error":"not in this test"}"#)),
        }
    }

    /// `ollama_with_models`, whose model details come slowly (about 0.5 s each).
    fn ollama_slow_details(req: &str, body: &str) -> (u16, Vec<String>) {
        let (code, mut pieces) = ollama_with_models(req, body);
        if req == "POST /api/show" {
            pieces.splice(0..0, std::iter::repeat_n(String::new(), 12));
        }
        (code, pieces)
    }

    /// r32b: Disconnect while a local AI that just tested well is still picking its model: it does not become the
    /// brain afterwards (the person removed it).
    #[tokio::test(flavor = "multi_thread")]
    async fn a_local_ai_disconnected_while_it_picks_is_not_the_brain() {
        let base = crate::net::tests::fake_ollama(ollama_slow_details).await;
        let got = Arc::new(Mutex::new(vec![]));
        let (a, dir) = no_brain("r32b-pick", &got);
        let later = async {
            tokio::time::sleep(Duration::from_millis(500)).await;
            a.disconnect("ollama").await;
        };
        tokio::join!(a.connect("ollama", BTreeMap::from([("server".into(), base)])), later);
        let (brain, conn) = (a.state().roles["brain"].clone(), a.state().connections.get("ollama").cloned());
        let _ = std::fs::remove_dir_all(dir);
        assert_eq!((brain, conn), (None, None));
    }

    /// r31y: an Ollama whose only model cannot use tools.
    fn ollama_without_tools(req: &str, _: &str) -> (u16, Vec<String>) {
        match req {
            "GET /api/tags" => (200, vec![r#"{"models":[{"name":"tiny:1b"}]}"#.into()]),
            "POST /api/show" => (200, vec![r#"{"capabilities":["completion"]}"#.into()]),
            _ => (500, vec![]),
        }
    }

    /// An app as after a fresh start: no brain chosen and none made.
    fn no_brain(name: &str, got: &Arc<Mutex<Vec<String>>>) -> (Arc<App>, PathBuf) {
        let (a, dir) = app_with_ui(name, Box::new(Rec(got.clone())), &Arc::new(Ear::default()), Slow(vec![]));
        a.edit(|s| s.state.roles.insert("brain".into(), None));
        *lock(&a.model) = None;
        (a, dir)
    }

    /// r31y point 1 and 5, as the owner did it: connect Ollama with an address, the test is green, it becomes the
    /// brain at once with the model that uses tools and sees (one toast says so), and a question gets its answer.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_local_ai_that_tests_well_becomes_the_brain_and_answers() {
        let base = crate::net::tests::fake_ollama(ollama_with_models).await;
        let got = Arc::new(Mutex::new(vec![]));
        let (a, dir) = no_brain("r31y1", &got);
        let r = a.connect("ollama", BTreeMap::from([("server".into(), base)])).await;
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(a.state().roles["brain"].as_deref(), Some("ollama:qwen3.5:9b"), "Choose an AI is ticked");
        let toasts: Vec<String> = lock(&got).iter().filter(|e| e.starts_with("toast ")).cloned().collect();
        assert_eq!(toasts.len(), 1, "{toasts:?}");
        assert!(toasts[0].contains("Ollama thinks for you now, with qwen3.5:9b. Change it in Connections."), "{toasts:?}");
        a.ask("what is two plus two").await.unwrap();
        assert!(
            soon(|| lock(&got).iter().any(|e| e.starts_with("reply ") && e.contains("It is four."))).await,
            "{:?}",
            lock(&got)
        );
        // A brain the person chose is never replaced.
        a.edit(|s| s.state.roles.insert("brain".into(), Some("openai:gpt-5".into())));
        a.test("ollama").await;
        assert_eq!(a.state().roles["brain"].as_deref(), Some("openai:gpt-5"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r39r: with both there, the one measured as often right and quicker.
    #[test]
    fn the_4b_model_is_picked_before_the_9b() {
        let m = |n: &str| (n.to_string(), Some(vec!["tools".to_string(), "vision".to_string()]));
        assert_eq!(pick_brain(&[m("qwen3.5:9b"), m("qwen3.5:4b")]), Ok("qwen3.5:4b".into()));
        assert_eq!(pick_brain(&[m("qwen3.5:9b")]), Ok("qwen3.5:9b".into()));
    }

    /// r31y point 1: no model can use tools: nothing is chosen, and the card says so in one sentence naming one that can.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_local_ai_with_no_model_that_uses_tools_is_not_the_brain() {
        let base = crate::net::tests::fake_ollama(ollama_without_tools).await;
        let got = Arc::new(Mutex::new(vec![]));
        let (a, dir) = no_brain("r31y1b", &got);
        let r = a.connect("ollama", BTreeMap::from([("server".into(), base)])).await;
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(a.state().roles["brain"], None);
        assert!(r["message"].as_str().unwrap().ends_with(NO_TOOLS), "{r}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31y point 1: a voice service that tests well fills the empty voice jobs it can do.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_voice_service_that_tests_well_fills_an_empty_voice() {
        let got = Arc::new(Mutex::new(vec![]));
        let (a, dir) = no_brain("r31y1c", &got);
        if sc_voice::speak::Windows::voices().is_empty() {
            return; // shortcut: a PC with no Windows voices cannot test this connection
        }
        assert_eq!(a.test("windows-voices").await["ok"], true);
        assert_eq!(a.state().roles["speak"].as_deref(), Some("windows-voices"));
        assert!(lock(&got).iter().any(|e| e.contains("Windows speaks for you now.")), "{:?}", lock(&got));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31y point 2: the local servers are asked what they have, read only, each for at most 1 s; a catalog model
    /// Ollama has is installed.
    #[tokio::test(flavor = "multi_thread")]
    async fn models_already_in_local_servers_are_listed() {
        let base = crate::net::tests::fake_ollama(ollama_with_models).await;
        let silent = crate::net::tests::fake_ollama(|_, _| (200, vec!["wait".into()])).await;
        let got = Arc::new(Mutex::new(vec![]));
        let (a, dir) = no_brain("r31y2", &got);
        a.edit(|s| {
            s.fields.insert("ollama".into(), BTreeMap::from([("server".into(), base)]));
            s.fields.insert("lm-studio".into(), BTreeMap::from([("server".into(), silent)]));
            s.fields.insert("llama-cpp".into(), BTreeMap::from([("server".into(), "http://127.0.0.1:9".into())]));
        });
        let t0 = std::time::Instant::now();
        let list = a.local_models().await;
        assert!(t0.elapsed() < Duration::from_secs(3), "{:?}", t0.elapsed());
        let ids: Vec<&str> = list.iter().filter_map(|m| m["id"].as_str()).collect();
        assert_eq!(ids, ["ollama:tiny:1b", "ollama:tool:3b", "ollama:qwen3.5:9b"], "a search model is never offered");
        assert_eq!(list[2]["server"], "ollama");
        assert_eq!(list[2]["name"], "qwen3.5:9b");
        let picked = a.models("ollama").await.unwrap();
        let ids: Vec<&str> = picked.iter().filter_map(|m| m["id"].as_str()).collect();
        assert_eq!(ids, ["ollama:tiny:1b", "ollama:tool:3b", "ollama:qwen3.5:9b"], "the connection's picker filters it too");
        assert_eq!(a.state().downloads["ollama-qwen3.5-9b"].status, "ready");
        assert!(!a.state().downloads.contains_key("ollama-qwen3.5-4b"));
        // r32b: "Use" on a search (embedding) model never makes it the brain: it cannot answer anything.
        let e = a.choose("brain", "ollama:nomic-embed-text:latest").unwrap_err();
        assert!(e.contains("cannot think"), "{e}");
        assert_eq!(a.state().roles["brain"], None);
        let _ = std::fs::remove_dir_all(dir);
    }
}

/// Starts `exe` in a new console window of its own, its arguments as a list (std quotes them, also for `.cmd`).
fn own_window(exe: &std::path::Path, args: &[&str]) -> std::io::Result<std::process::Child> {
    use std::os::windows::process::CommandExt;
    const CREATE_NEW_CONSOLE: u32 = 0x10;
    // A test opens no window on the owner's desktop, except in its screen turn.
    let unseen = cfg!(test) && std::env::var("SC_SCREEN_TURN").as_deref() != Ok("1");
    std::process::Command::new(exe).args(args).creation_flags(if unseen { 0x0800_0000 } else { CREATE_NEW_CONSOLE }).spawn()
}

#[cfg(test)]
mod sign_in_tests {
    /// Screen turn only (it opens a console window for a moment): a program in a folder with a space and an `&` in
    /// its name gets exactly its arguments, as a `.cmd` (how npm installs these tools) and as an `.exe`.
    #[test]
    fn the_sign_in_program_gets_its_arguments_from_a_folder_with_a_space_and_an_ampersand() {
        if std::env::var("SC_SCREEN_TURN").as_deref() != Ok("1") {
            return eprintln!("skipped: screen turn only");
        }
        let dir = std::env::temp_dir().join(format!("sc sign & in {}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let cmd = dir.join("tool.cmd");
        std::fs::write(&cmd, "@echo %*> \"%~dp0args.txt\"\r\n").unwrap();
        assert!(super::own_window(&cmd, &["auth", "login"]).unwrap().wait().unwrap().success());
        assert_eq!(std::fs::read_to_string(dir.join("args.txt")).unwrap().trim(), "auth login");
        let exe = dir.join("tool.exe");
        std::fs::copy(r"C:\Windows\System32\cmd.exe", &exe).unwrap();
        assert_eq!(super::own_window(&exe, &["/c", "exit", "7"]).unwrap().wait().unwrap().code(), Some(7));
        let _ = std::fs::remove_dir_all(&dir);
    }
}

/// (folder, address, sha256, bytes) of OpenCode's Windows release, from its makers' GitHub.
const OPENCODE: (&str, &str, &str, u64) = (
    "opencode-v2.6.6",
    "https://github.com/anomalyco/opencode/releases/download/v2.6.6/opencode-windows-x64.zip",
    "27c459b7507a9d1c9177130113ddfc030dd2002a6377492a619eb0d8719bed02",
    131_844_363,
);

/// PATH again as Windows keeps it now (an installer just added to it), plus OpenCode's own folder of ours and
/// `extra`: this running app then finds programs installed after it started.
pub(crate) fn fresh_path(extra: &[PathBuf]) {
    // A test with stand-in programs must not find the real ones.
    if cfg!(test) && std::env::var_os("SC_STAND_IN").is_some() {
        return;
    }
    use windows::Win32::System::Registry::*;
    let read = |root: HKEY, key: &str| -> Option<String> {
        let (key, name) = (windows::core::HSTRING::from(key), windows::core::w!("Path"));
        let mut size = 0u32;
        // SAFETY: first asks the size, then fills our buffer of that size.
        unsafe { RegGetValueW(root, &key, name, RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ, None, None, Some(&mut size)) }.ok().ok()?;
        let mut buf = vec![0u16; size as usize / 2 + 1];
        unsafe {
            RegGetValueW(
                root,
                &key,
                name,
                RRF_RT_REG_SZ | RRF_RT_REG_EXPAND_SZ,
                None,
                Some(buf.as_mut_ptr() as _),
                Some(&mut size),
            )
        }
        .ok()
        .ok()?;
        Some(String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]))
    };
    let mut path: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap_or_default()).collect();
    let saved = [
        read(HKEY_CURRENT_USER, "Environment"),
        read(HKEY_LOCAL_MACHINE, r"SYSTEM\CurrentControlSet\Control\Session Manager\Environment"),
    ];
    // Its zip may hold the program at the top or one folder down.
    let own = crate::store::dir().join("agents").join(OPENCODE.0);
    let inner = std::fs::read_dir(&own).into_iter().flatten().flatten().map(|e| e.path());
    let own: Vec<PathBuf> = [own.clone()].into_iter().chain(inner).filter(|d| d.join("opencode.exe").is_file()).collect();
    let found = saved.iter().flatten().flat_map(|p| std::env::split_paths(p).collect::<Vec<_>>());
    for d in found.chain(extra.iter().cloned()).chain(own).chain(store_codex()) {
        if d.is_dir() && !path.contains(&d) {
            path.push(d);
        }
    }
    if let Ok(p) = std::env::join_paths(path) {
        // SAFETY: on Windows std's environment calls are serialised by its own lock and the Win32 calls are
        // thread safe; nothing here holds a pointer into the environment.
        unsafe { std::env::set_var("PATH", p) };
    }
}

/// The folder of the `codex.exe` that the Codex app from the Microsoft Store brings (same sign-in as the CLI).
/// Its install folder cannot be listed, so the package names come from the registry. Last on PATH: a Codex
/// installed on its own comes first.
fn store_codex() -> Option<PathBuf> {
    use windows::Win32::System::Registry::*;
    const KEY: &str = r"Software\Classes\Local Settings\Software\Microsoft\Windows\CurrentVersion\AppModel\Repository\Packages";
    let mut key = HKEY::default();
    // SAFETY: opens a key for reading into our handle, closed below.
    unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &windows::core::HSTRING::from(KEY), None, KEY_READ, &mut key) }.ok().ok()?;
    let mut names = vec![];
    for i in 0.. {
        let mut buf = [0u16; 256];
        let mut len = buf.len() as u32;
        // SAFETY: fills our buffer up to `len` characters.
        let r = unsafe { RegEnumKeyExW(key, i, Some(windows::core::PWSTR(buf.as_mut_ptr())), &mut len, None, None, None, None) };
        if r.is_err() {
            break;
        }
        names.push(String::from_utf16_lossy(&buf[..len as usize]));
    }
    // SAFETY: the handle opened above.
    let _ = unsafe { RegCloseKey(key) };
    let apps = std::path::Path::new(r"C:\Program Files\WindowsApps");
    let mut found: Vec<PathBuf> = names
        .iter()
        .filter(|n| n.starts_with("OpenAI.Codex_") && !n.contains(".."))
        .map(|n| apps.join(n).join(r"app\resources"))
        .filter(|d| d.join("codex.exe").is_file())
        .collect();
    found.sort_by_key(|d| std::fs::metadata(d.join("codex.exe")).and_then(|m| m.modified()).ok());
    found.pop()
}

#[cfg(test)]
mod store_codex_tests {
    /// Real run on a PC with the Codex app from the Microsoft Store:
    /// `cargo test -p sc-app store_codex -- --ignored --nocapture`.
    #[test]
    #[ignore]
    fn the_codex_of_the_store_app_is_found_and_runs() {
        let dir = super::store_codex().expect("no Codex app from the Store here");
        let out = std::process::Command::new(dir.join("codex.exe")).arg("--version").output().unwrap();
        println!("{} -> {}", dir.display(), String::from_utf8_lossy(&out.stdout).trim());
        assert!(String::from_utf8_lossy(&out.stdout).starts_with("codex-cli"));
    }
}
