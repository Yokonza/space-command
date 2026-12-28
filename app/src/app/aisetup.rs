//! Setup of an AI in one click: what is on this PC (`ai_found`), and finding, starting, signing in, testing and choosing
//! one (`ai_setup`). A job changes only after the AI answered; the person never sees an address or a port.

use super::*;
use crate::runtime::{lmstudio, ollama, port_of, scan, server};
use sc_brain::model::{Msg, Part, Request};

/// The accounts Space Command can think with, then the programs that run a model on this PC.
const ACCOUNTS: [&str; 5] = ["claude-code", "codex", "gemini-cli", "opencode", "kimi-code"];
const LOCAL: [&str; 3] = ["ollama", "llama-cpp", "lm-studio"];

/// The model a setup takes when none was named or chosen before, where that is not the program's own default.
fn quick(id: &str) -> Option<&'static str> {
    (id == "claude-code").then_some("claude-code:haiku")
}

pub(super) fn sets_up(id: &str) -> bool {
    ACCOUNTS.contains(&id) || LOCAL.contains(&id)
}
/// A model file's id starts with this; its path follows.
const FILE: &str = "file:";

/// Why a setup did not end well. `can`: what one click can do about it, "install", "sign_in", "download:<catalog id>",
/// "open:<address>" or nothing.
#[derive(Debug)]
struct Not {
    state: &'static str,
    why: String,
    can: String,
}

fn not(state: &'static str, why: impl Into<String>, can: impl Into<String>) -> Not {
    Not { state, why: why.into(), can: can.into() }
}

/// The agent's own words for "sign in first".
fn wants_sign_in(e: &str) -> bool {
    let e = e.to_lowercase();
    ["log in", "login", "logged in", "sign in", "authenticat", "unauthorized", "auth method", "401"].iter().any(|w| e.contains(w))
}

/// A model file to start with when the person named none: one that sees, then the largest that leaves half of the memory
/// free, else the smallest.
fn pick_file(all: &[scan::Found], ram: u64) -> Option<&scan::Found> {
    let fits = all.iter().filter(|f| f.size <= ram / 2).max_by_key(|f| (f.mmproj.is_some(), f.size));
    fits.or_else(|| all.iter().min_by_key(|f| f.size))
}

/// The catalog's model for a PC with this much memory, as one click downloads it.
fn to_download(ram_mb: u64) -> &'static str {
    if ram_mb >= 12 * 1024 { "qwen3.5-4b" } else { "qwen3.5-2b" }
}

/// The folders where model programs keep their files, besides ours.
fn model_folders(own: PathBuf) -> Vec<PathBuf> {
    let mut all = vec![own];
    if cfg!(test) && std::env::var_os("SC_STAND_IN").is_none() {
        return all;
    }
    let var = |v: &str| std::env::var_os(v).map(PathBuf::from);
    all.extend(var("OLLAMA_MODELS"));
    if let Some(home) = var("USERPROFILE") {
        all.extend(
            [r".ollama\models", r".lmstudio\models", r".cache\lm-studio\models", r".cache\huggingface\hub"].map(|d| home.join(d)),
        );
        let lm = std::fs::read(home.join(r".lmstudio\settings.json")).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        all.extend(lm.and_then(|v| v["downloadsFolder"].as_str().map(PathBuf::from)));
    }
    all.extend(var("LOCALAPPDATA").map(|d| d.join("llama.cpp")));
    all
}

impl App {
    fn say_setup(&self, id: &str, step: &str, say: &str) {
        self.ui.emit("ai-setup", json!({"id": id, "step": step, "say": say}));
    }

    /// Model files on this PC that can do this work, each once.
    async fn model_files(&self) -> Vec<scan::Found> {
        let mut folders = model_folders(self.models_dir());
        folders.extend(self.fields(net::THIS_PC).get("model").and_then(|m| Some(Path::new(m).parent()?.to_path_buf())));
        let look = move || {
            let mut all: Vec<scan::Found> = folders.iter().filter_map(|d| scan::scan(d).ok()).flatten().collect();
            all.retain(|f| f.kind == "brain" && f.why.is_none());
            all.sort_by(|a, b| a.path.cmp(&b.path));
            all.dedup_by(|a, b| a.path == b.path);
            all
        };
        tokio::task::spawn_blocking(look).await.unwrap_or_default()
    }

    /// The models a local server lists now, search models left out. None: it does not answer.
    async fn listed(&self, id: &str) -> Option<Vec<Value>> {
        let fields = self.fields(id);
        let ask = tokio::time::timeout(Duration::from_secs(1), net::models(id, &fields));
        let mut list = ask.await.ok()?.ok()?;
        list.retain(|m| m["name"].as_str().is_some_and(|n| !n.contains("embed")));
        Some(list)
    }

    /// The AIs this PC has or could have: `[{id, name, kind, installed, state, models, model}]`.
    pub async fn ai_found(&self) -> Vec<Value> {
        fresh_path(&[]);
        let mut looking = tokio::task::JoinSet::new();
        for (i, id) in ACCOUNTS.into_iter().chain(LOCAL).enumerate() {
            let me = self.me();
            looking.spawn(
                async move { (i, if i < ACCOUNTS.len() { me.account_found(id).await } else { me.local_found(id).await }) },
            );
        }
        let mut all: Vec<(usize, Value)> = looking.join_all().await;
        all.sort_by_key(|(i, _)| *i);
        all.into_iter().map(|(_, v)| v).collect()
    }

    /// The model of `id` that thinks or sees now, as `ai_found` names it.
    fn chosen(&self, id: &str) -> Option<String> {
        let s = lock(&self.saved);
        let of = |r: &str| s.state.roles.get(r).cloned().flatten();
        let mut both = ["brain", "vision"].into_iter().filter_map(of);
        both.find_map(|v| match v.split_once(':').map_or(v.as_str(), |(c, _)| c) {
            c if c == id => Some(v),
            net::THIS_PC if id == "llama-cpp" => Some(format!("{FILE}{}", s.fields.get(net::THIS_PC)?.get("model")?)),
            _ => None,
        })
    }

    fn found(&self, id: &str, installed: bool, state: &str, models: Vec<Value>) -> Value {
        let kind = if ACCOUNTS.contains(&id) { "account" } else { "local" };
        json!({"id": id, "name": shown(id), "kind": kind, "installed": installed, "state": state, "models": models, "model": self.chosen(id), "quick": quick(id)})
    }

    async fn account_found(&self, id: &'static str) -> Value {
        if sc_brain::cli_agent::find(net::agent_program(id)).is_none() {
            return self.found(id, false, "missing", vec![]);
        }
        let none = BTreeMap::new();
        let ready = lock(&self.saved).state.connections.get(id).is_some_and(|c| c.status == "ready");
        let (signed_in, models) = tokio::join!(self.signed_in(id), net::models(id, &none));
        let state = match signed_in {
            Some(false) => "sign_in",
            _ if ready && self.chosen(id).is_some() => "running",
            _ => "ready",
        };
        self.found(id, true, state, models.unwrap_or_default())
    }

    /// Whether the account's own program says it is signed in. None: it has no way to ask, so its first answer tells.
    async fn signed_in(&self, id: &str) -> Option<bool> {
        if !["claude-code", "codex"].contains(&id) {
            return None;
        }
        Some(self.account(id).await["signed_in"] == true)
    }

    async fn local_found(&self, id: &'static str) -> Value {
        let mut listed = self.listed(id).await;
        let answers = listed.is_some();
        let mut models = listed.take().unwrap_or_default();
        let file = |f: &scan::Found, id: String| json!({"id": id, "name": f.name, "size": f.size});
        match id {
            "ollama" => {
                if !answers {
                    let all = self.model_files().await;
                    models.extend(all.iter().filter(|f| f.source == "Ollama").map(|f| file(f, format!("ollama:{}", f.name))));
                }
                let installed = answers || ollama::program().is_some();
                self.found(
                    id,
                    installed,
                    if answers {
                        "running"
                    } else if installed {
                        "stopped"
                    } else {
                        "missing"
                    },
                    models,
                )
            }
            "lm-studio" => {
                let installed = answers || lmstudio::installed();
                self.found(
                    id,
                    installed,
                    if answers {
                        "running"
                    } else if installed {
                        "stopped"
                    } else {
                        "missing"
                    },
                    models,
                )
            }
            // The app brings llama.cpp itself: only a model file can be missing.
            _ => {
                let all = self.model_files().await;
                models.extend(all.iter().map(|f| file(f, format!("{FILE}{}", f.path.display()))));
                let state = if answers || server::running() {
                    "running"
                } else if models.is_empty() {
                    "missing"
                } else {
                    "stopped"
                };
                self.found(id, true, state, models)
            }
        }
    }

    /// Finds, starts, signs in, tests and chooses `id` for `role`. A newer setup ends this one.
    pub async fn ai_setup(&self, id: &str, model: Option<&str>, role: &str) -> Value {
        let mine = Arc::new(Cancel::default());
        std::mem::replace(&mut *lock(&self.setting_up), mine.clone()).cancel();
        let r = tokio::select! {
            r = self.set_up(id, model.filter(|m| !m.is_empty()), role) => r,
            _ = mine.wait() => Err(not("stopped", "Another setup began.", "")),
        };
        match r {
            Ok(say) => {
                self.say_setup(id, "done", &say);
                json!({"ok": true, "state": "running", "say": say, "can": ""})
            }
            Err(n) => {
                let say = format!("Setup could not be completed. {}", n.why);
                json!({"ok": false, "state": n.state, "say": say, "can": n.can})
            }
        }
    }

    async fn set_up(&self, id: &str, model: Option<&str>, role: &str) -> Result<String, Not> {
        let name = shown(id);
        let known = net::connector(id).filter(|_| sets_up(id));
        let c = known.ok_or_else(|| not("missing", "Space Command does not know that AI.", ""))?;
        if !["brain", "vision"].contains(&role) || !c.roles.iter().any(|r| r == role) {
            return Err(not("ready", format!("{name} cannot do this job. Choose another."), ""));
        }
        self.say_setup(id, "find", &format!("Looking for {name} on this PC."));
        let (value, fields) = match ACCOUNTS.contains(&id) {
            true => (self.account_ready(id, model).await?, self.fields(id)),
            false => self.local_ready(id, model, role).await?,
        };
        let conn = value.split(':').next().unwrap_or(id).to_string();
        self.say_setup(id, "test", &format!("Asking {name} one short question."));
        let all = BTreeMap::from([(conn.clone(), fields.clone())]);
        let m = net::make_model(&value, &all).map_err(|e| not("stopped", e, ""))?;
        if role == "vision" && !m.sees_pictures() {
            return Err(not("ready", "This model cannot see pictures. Choose another.", ""));
        }
        if let Err(e) = one_answer(&*m).await {
            m.stop().await;
            // Gemini CLI, OpenCode and Kimi Code close at once when nobody is signed in.
            let closed = !["claude-code", "codex"].contains(&id) && e.starts_with("Could not talk to");
            if ACCOUNTS.contains(&id) && (closed || wants_sign_in(&e)) {
                return Err(self.ask_sign_in(id));
            }
            return Err(not(if ACCOUNTS.contains(&id) { "ready" } else { "stopped" }, e, ""));
        }
        // It answered: only now does the job change.
        if conn == net::THIS_PC {
            self.take_here(role, &value, fields);
        } else {
            self.edit(|s| {
                if !fields.is_empty() {
                    s.fields.insert(conn.clone(), fields);
                }
                let c =
                    Conn { status: "ready".into(), message: "It answered.".into(), tested: Some(store::now()), account: None };
                s.state.connections.insert(conn.clone(), c);
            });
            self.choose(role, &value).map_err(|e| not("ready", e, ""))?;
        }
        if role == "brain" {
            *lock(&self.model) = Some((value.clone(), m));
        }
        let with = value.split_once(':').map(|(_, m)| format!(", with {m}")).unwrap_or_default();
        Ok(format!("{name} {} for you now{with}.", if role == "brain" { "thinks" } else { "looks at the screen" }))
    }

    /// Opens the account's own sign-in window; after it one more click ends the setup.
    fn ask_sign_in(&self, id: &str) -> Not {
        let why = match self.sign_in(id) {
            Ok(()) => format!("{} needs you to sign in. Do that in the window that opened, then set it up again.", shown(id)),
            Err(e) => e,
        };
        not("sign_in", why, "sign_in")
    }

    /// The account's program is here and signed in: the role value to test.
    async fn account_ready(&self, id: &str, model: Option<&str>) -> Result<String, Not> {
        let name = shown(id);
        if self.get("/privacy/device_only") == true {
            return Err(not("ready", "Your privacy setting says Only this PC, and this AI answers from the internet.", ""));
        }
        fresh_path(&[]);
        if sc_brain::cli_agent::find(net::agent_program(id)).is_none() {
            let can = if id == "kimi-code" { "" } else { "install" };
            return Err(not("missing", format!("{name} is not installed on this PC."), can));
        }
        if self.signed_in(id).await == Some(false) {
            self.sign_in(id).map_err(|e| not("sign_in", e, "sign_in"))?;
            self.say_setup(id, "sign_in", &format!("Sign in to {name} in the window that opened. The rest goes by itself."));
            let end = Instant::now() + Duration::from_secs(300);
            while self.signed_in(id).await == Some(false) {
                if Instant::now() > end {
                    return Err(not("sign_in", format!("{name} is not signed in yet."), "sign_in"));
                }
                tokio::time::sleep(Duration::from_secs(if cfg!(test) { 1 } else { 3 })).await;
            }
        }
        let own = |m: &str| if m == id || m.starts_with(&format!("{id}:")) { m.to_string() } else { format!("{id}:{m}") };
        let usual = || self.chosen(id).unwrap_or(quick(id).unwrap_or(id).into());
        Ok(model.map_or_else(usual, own))
    }

    /// The local program runs and has a model: the role value to test and the connection's fields.
    async fn local_ready(&self, id: &str, model: Option<&str>, role: &str) -> Result<(String, BTreeMap<String, String>), Not> {
        let name = shown(id);
        let get_one = to_download(crate::win::ram_mb());
        let no_model = |state| not(state, "There is no model on this PC yet that can do this.", format!("download:{get_one}"));
        if id == "llama-cpp" {
            // A server the person runs themselves.
            let theirs = self.listed(id).await.unwrap_or_default();
            let named = theirs
                .iter()
                .filter_map(|m| m["id"].as_str())
                .find(|v| model.is_some_and(|m| *v == m || v.ends_with(&format!(":{m}"))));
            let all = self.model_files().await;
            let only = theirs.first().and_then(|m| m["id"].as_str()).filter(|_| model.is_none() && all.is_empty());
            if let Some(v) = named.or(only) {
                return Ok((v.into(), self.fields(id)));
            }
            let f = match model {
                Some(m) => {
                    let path = m.strip_prefix(FILE).unwrap_or(m);
                    all.iter()
                        .find(|f| f.path == Path::new(path) || f.name == path)
                        .ok_or_else(|| not("stopped", "That model file is not there any more.", ""))?
                }
                None => pick_file(&all, crate::win::ram_mb() << 20).ok_or_else(|| no_model("missing"))?,
            };
            let (value, fields) = here(&f.name, &f.path, f.mmproj.as_deref()).map_err(|e| not("stopped", e, ""))?;
            let runs = self.fields(net::THIS_PC).get("model").cloned();
            let brain = lock(&self.saved).state.roles.get("brain").cloned().flatten().unwrap_or_default();
            if role == "vision"
                && brain.starts_with(&format!("{}:", net::THIS_PC))
                && runs.as_deref() != fields.get("model").map(String::as_str)
            {
                return Err(not(
                    "ready",
                    "Another model file thinks for you, and only one can run at a time. Choose this one for thinking too.",
                    "",
                ));
            }
            self.say_setup(id, "start", &format!("Starting {}. The first time takes a minute.", f.name));
            return Ok((value, fields));
        }
        let mut fields = self.fields(id);
        if self.listed(id).await.is_none() {
            let there = if id == "ollama" { ollama::program().is_some() } else { lmstudio::installed() };
            if !there {
                let page = if id == "ollama" { "https://ollama.com/download" } else { "https://lmstudio.ai/download" };
                return Err(not("missing", format!("{name} is not installed on this PC."), format!("open:{page}")));
            }
            self.say_setup(id, "start", &format!("Starting {name}."));
            let base = net::server(id, &fields).unwrap_or_default();
            // Another program has its usual place: it gets a free one of its own.
            if port_of(&base).is_some_and(|p| std::net::TcpListener::bind(("127.0.0.1", p)).is_err()) {
                let port = server::free_port().map_err(|e| not("stopped", e, ""))?;
                let tail = if id == "ollama" { "" } else { "/v1" };
                fields.insert("server".into(), format!("http://127.0.0.1:{port}{tail}"));
                fields.insert(net::OURS.into(), "1".into());
            }
            let (base, ours) = (net::server(id, &fields).unwrap_or_default(), fields.contains_key(net::OURS));
            let up = if id == "ollama" { ollama::wake(&base, ours).await } else { lmstudio::wake(&base, ours).await };
            up.map_err(|e| not("stopped", e, ""))?;
        }
        let list = net::models(id, &fields).await.map_err(|e| not("stopped", e, ""))?;
        let names: Vec<&str> = list.iter().filter_map(|m| m["name"].as_str()).collect();
        let pick = match model.map(|m| m.strip_prefix(&format!("{id}:")).unwrap_or(m)) {
            Some(m) if names.contains(&m) => m.to_string(),
            Some(m) => return Err(not("stopped", format!("{name} does not have {m} any more."), "")),
            None => {
                let base = net::server(id, &fields).unwrap_or_default();
                let mut named = vec![];
                for n in names.iter().take(30) {
                    let caps = if id == "ollama" { net::ollama_caps(&base, n).await } else { None };
                    named.push((n.to_string(), caps));
                }
                // An Ollama model of the catalog comes through Ollama itself.
                let get = if id == "ollama" { format!("download:ollama-{get_one}").replace("-2b", "-4b") } else { String::new() };
                pick_brain(&named).map_err(|why| {
                    if named.is_empty() {
                        not("stopped", format!("{name} has no model yet."), get)
                    } else {
                        not("stopped", why, get)
                    }
                })?
            }
        };
        Ok((format!("{id}:{pick}"), fields))
    }
}

/// One tiny question: any words back mean it works.
async fn one_answer(m: &dyn Model) -> Result<(), String> {
    let req = Request {
        system: "Answer with one word.".into(),
        msgs: vec![Msg::User(vec![Part::Text("Say: ready".into())])],
        max_tokens: 64,
        ..Default::default()
    };
    let ask = async {
        m.load(&Cancel::default(), &mut |_| {}).await?;
        m.ask(&req, &mut |_| {}, &Cancel::default()).await
    };
    match tokio::time::timeout(Duration::from_secs(240), ask).await {
        Err(_) => Err("It did not answer in four minutes.".into()),
        Ok(r) => r.and_then(|a| if a.text.trim().is_empty() { Err("It gave an empty answer.".into()) } else { Ok(()) }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    #[test]
    fn a_file_that_sees_and_leaves_room_is_picked() {
        let f = |name: &str, gb: u64, sees: bool| scan::Found {
            name: name.into(),
            size: gb << 30,
            mmproj: sees.then(|| "v.gguf".into()),
            ..Default::default()
        };
        let all = [f("blind", 7, false), f("small", 2, true), f("good", 6, true), f("huge", 30, true)];
        assert_eq!(pick_file(&all, 32 << 30).unwrap().name, "good");
        assert_eq!(pick_file(&all, 2 << 30).unwrap().name, "small", "nothing leaves half free: the smallest");
        assert!(pick_file(&[], 32 << 30).is_none());
    }

    /// What the stand-in programs of `a_click_sets_up_what_is_on_this_pc` answer: Ollama, LM Studio and llama.cpp at once.
    fn answers(req: &str, body: &str) -> (u16, Vec<String>) {
        let one = |l: &str| vec![l.to_string()];
        let word = "data: {\"choices\":[{\"delta\":{\"content\":\"ready\"}}]}\n\ndata: [DONE]\n\n";
        match req {
            "GET /api/version" => (200, one(r#"{"version":"1"}"#)),
            "GET /api/tags" => (200, one(r#"{"models":[{"name":"nomic-embed-text:latest"},{"name":"qwen3.5:4b","size":5}]}"#)),
            "POST /api/show" => (200, one(r#"{"capabilities":["completion","tools","vision"]}"#)),
            "GET /api/ps" => (200, one(r#"{"models":[{"name":"qwen3.5:4b"}]}"#)),
            "POST /api/chat" => (200, one("{\"message\":{\"role\":\"assistant\",\"content\":\"ready\"},\"done\":true}\n")),
            "GET /health" => (200, one("{}")),
            "GET /v1/models" => (200, one(r#"{"data":[{"id":"text-embed"},{"id":"my-model"}]}"#)),
            "POST /v1/chat/completions" if body.contains("stream\":true") => (200, one(word)),
            "POST /v1/chat/completions" => (200, one(r#"{"choices":[{"message":{"content":"ready"}}]}"#)),
            _ => (500, one("{}")),
        }
    }

    /// The server a stand-in program starts, on SC_PORT, until LM Studio is told to stop or a minute is over.
    #[tokio::test]
    #[ignore = "started by the stand-in programs"]
    async fn stand_in_server() {
        let Some(port) = std::env::var("SC_PORT").ok().and_then(|p| p.rsplit(':').next()?.parse().ok()) else { return };
        crate::net::tests::fake_server(port, answers).await;
        let stopped = PathBuf::from(std::env::var_os("SC_STAND_IN").unwrap()).join("lms-stopped");
        for _ in 0..600 {
            if std::env::var_os("SC_LMS").is_some() && stopped.exists() {
                return;
            }
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    }

    /// A model file with a header only, as `gguf::read` wants it.
    fn gguf(path: &Path) {
        let mut b = b"GGUF".to_vec();
        b.extend(3u32.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.extend(1u64.to_le_bytes());
        for (text, kind) in [("tokenizer.chat_template", Some(8u32)), ("tools", None)] {
            b.extend((text.len() as u64).to_le_bytes());
            b.extend(text.as_bytes());
            b.extend(kind.into_iter().flat_map(u32::to_le_bytes));
        }
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b).unwrap();
    }

    /// Every setup with stand-in programs, in a process of its own: only there are PATH and the person's folders ours, so
    /// no real AI of this PC can start.
    #[test]
    fn a_click_sets_up_what_is_on_this_pc() {
        on_the_stand_in_pc("in_the_stand_in_pc");
    }

    /// Writes what `ai_found` and `ai_setup` really answer to the folder in SC_RECORD, for the tests of the setup page.
    #[test]
    #[ignore = "writes files for ui: set SC_RECORD"]
    fn record_setup_answers() {
        assert!(std::env::var_os("SC_RECORD").is_some(), "SC_RECORD: the folder to write to");
        on_the_stand_in_pc("recorded");
    }

    fn on_the_stand_in_pc(test: &str) {
        let dir = std::env::temp_dir().join(format!("sc-setup-{test}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let bin = dir.join("bin");
        std::fs::create_dir_all(&bin).unwrap();
        std::fs::create_dir_all(dir.join("home")).unwrap();
        let exe = std::env::current_exe().unwrap();
        let server = format!("\"{}\" --ignored --exact app::aisetup::tests::stand_in_server", exe.display());
        let put = |name: &str, text: &str| {
            std::fs::write(bin.join(name), format!("@echo off\r\n{}\r\n", text.replace('\n', "\r\n"))).unwrap()
        };
        let account = "if \"%1\"==\"auth\" goto auth\nset /p line=\necho {\"type\":\"result\",\"result\":\"ready\"}\nexit /b 0\n:auth\nif \"%2\"==\"login\" echo x> \"%~dp0signed\"\nif exist \"%~dp0signed\" exit /b 0\nexit /b 1";
        put("claude.cmd", account);
        put("codex.cmd", "exit /b 1");
        put("gemini.cmd", "echo {\"type\":\"error\",\"message\":\"Please set an Auth method\"}\nexit /b 1");
        put("opencode.cmd", "if \"%1\"==\"models\" echo openai/gpt-6\nexit /b 0");
        put("ollama.cmd", &format!("set SC_PORT=%OLLAMA_HOST%\n{server}"));
        put(
            "lms.cmd",
            &format!(
                "if \"%2\"==\"stop\" goto stop\nset SC_PORT=%4\nset SC_LMS=1\nstart \"\" /b {server} >nul 2>nul\nexit /b 0\n:stop\necho x> \"%SC_STAND_IN%\\lms-stopped\""
            ),
        );
        put("llama.cmd", &format!("set SC_PORT=%4\n{server}"));
        std::fs::write(bin.join(crate::net::UNPACKED), b"").unwrap();
        let system = PathBuf::from(std::env::var("SystemRoot").unwrap());
        // Windows and what this test program itself needs to start; no folder that has a real AI program.
        let real = |d: &PathBuf| {
            let all = ["claude", "codex", "gemini", "opencode", "kimi", "ollama", "lms"];
            all.iter().any(|p| ["exe", "cmd", "bat"].iter().any(|e| d.join(format!("{p}.{e}")).is_file()))
        };
        let path: Vec<PathBuf> = std::env::split_paths(&std::env::var_os("PATH").unwrap()).filter(|d| !real(d)).collect();
        let path = std::env::join_paths([vec![bin.clone(), system.join("System32"), system], path].concat()).unwrap();
        let out = std::process::Command::new(&exe)
            .args(["--ignored", "--exact", &format!("app::aisetup::tests::{test}"), "--nocapture"])
            .env("SC_STAND_IN", &dir)
            .env("PATH", path)
            .env("USERPROFILE", dir.join("home"))
            .env("LOCALAPPDATA", dir.join("home"))
            .env("CODEX_HOME", dir.join("home"))
            .env_remove("OLLAMA_MODELS")
            .output()
            .unwrap();
        let said = String::from_utf8_lossy(&out.stdout).to_string() + &String::from_utf8_lossy(&out.stderr);
        assert!(out.status.success() && said.contains("1 passed"), "{} {said}", out.status);
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Keeps the `ai-setup` events with their time.
    struct Timed(Arc<Mutex<Vec<(Instant, Value)>>>);
    impl Ui for Timed {
        fn emit(&self, e: &str, v: Value) {
            if e == "ai-setup" {
                lock(&self.0).push((Instant::now(), v));
            }
        }
        fn show_main(&self, _: &str) {}
        fn show_bar(&self, _: bool) {}
        fn show_overlay(&self, _: bool) {}
        fn refresh(&self, _: &AppState) {}
        fn quit(&self) {}
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "run by record_setup_answers, with stand-in programs"]
    async fn recorded() {
        let (Some(dir), Some(to)) = (std::env::var_os("SC_STAND_IN"), std::env::var_os("SC_RECORD")) else { return };
        let (dir, to) = (PathBuf::from(dir), PathBuf::from(to));
        assert!(crate::runtime::server::tests::FAKE.set(dir.join("bin").join("llama.cmd")).is_ok());
        let events = Arc::new(Mutex::new(vec![]));
        let (a, own) = app_with_ui("recorded", Box::new(Timed(events.clone())), &Arc::new(Ear::default()), Slow(vec![]));
        for id in LOCAL {
            let server = format!("http://127.0.0.1:{}/v1", server::free_port().unwrap());
            a.edit(|s| s.fields.insert(id.into(), BTreeMap::from([("server".into(), server), (net::OURS.into(), "1".into())])));
        }
        let (bin, away) = (dir.join("bin"), dir.join("away"));
        std::fs::create_dir_all(&away).unwrap();
        let programs = ["claude.cmd", "codex.cmd", "gemini.cmd", "opencode.cmd", "ollama.cmd", "lms.cmd"];
        let put_away = |p: &str| std::fs::rename(bin.join(p), away.join(p)).unwrap();
        let bring = |p: &str| std::fs::rename(away.join(p), bin.join(p)).unwrap();
        // The folder of this run has the user's name in it.
        let here = serde_json::to_string(&dir.join("home").to_string_lossy()).unwrap();
        let save = |name: &str, v: Value| {
            let text = serde_json::to_string_pretty(&v).unwrap().replace(here.trim_matches('"'), r"C:\\Users\\you");
            assert!(!text.contains("sc-setup-"), "{text}");
            std::fs::write(to.join(format!("{name}.json")), text).unwrap();
        };
        let click = async |name: &str, id: &str, model: Option<&str>| {
            let found = a.ai_found().await;
            lock(&events).clear();
            let start = Instant::now();
            let answer = a.ai_setup(id, model, "brain").await;
            let ms = |t: &Instant| t.duration_since(start).as_millis() as u64;
            let events: Vec<Value> = lock(&events).iter().map(|(t, v)| json!({"ms": ms(t), "event": v})).collect();
            let asked = json!({"id": id, "model": model, "role": "brain"});
            save(name, json!({"found": found, "setup": asked, "events": events, "ms": ms(&Instant::now()), "answer": answer}));
            answer["ok"] == true
        };
        programs.iter().for_each(|p| put_away(p));
        assert!(!click("nothing-installed", "claude-code", None).await);

        let claude = |wait: u32, answer: &str| {
            let text =
                format!("if \"%1\"==\"auth\" exit /b 0\r\nset /p line=\r\nping -n {} 127.0.0.1 >nul\r\necho {answer}", wait + 1);
            std::fs::write(bin.join("claude.cmd"), format!("@echo off\r\n{text}\r\n")).unwrap();
        };
        claude(1, r#"{"type":"result","result":"ready"}"#);
        assert!(click("one-account", "claude-code", None).await);
        claude(40, r#"{"type":"result","result":"ready"}"#);
        assert!(click("forty-seconds", "claude-code", None).await);
        claude(3, r#"{"type":"result","is_error":true,"result":"API Error: 529 Overloaded"}"#);
        assert!(!click("fails-half-way", "claude-code", None).await);

        // The first stand-in is not signed in until its sign-in window ends.
        bring("claude.cmd");
        assert!(click("not-signed-in", "claude-code", None).await);
        put_away("claude.cmd");
        bring("gemini.cmd");
        assert!(!click("not-signed-in-gemini", "gemini-cli", None).await);
        put_away("gemini.cmd");

        for name in ["small", "middle", "large"] {
            gguf(&dir.join("home").join(format!(r".lmstudio\models\me\{name}\{name}.gguf")));
        }
        assert!(click("three-local-models", "llama-cpp", None).await);
        a.quit().await;
        let _ = std::fs::remove_dir_all(own);
    }

    #[tokio::test(flavor = "multi_thread")]
    #[ignore = "run by a_click_sets_up_what_is_on_this_pc, with stand-in programs"]
    async fn in_the_stand_in_pc() {
        let Some(dir) = std::env::var_os("SC_STAND_IN").map(PathBuf::from) else { return };
        assert!(crate::runtime::server::tests::FAKE.set(dir.join("bin").join("llama.cmd")).is_ok());
        let got = Arc::new(Mutex::new(vec![]));
        let (a, own) = app_with_ui("setup", Box::new(Rec(got.clone())), &Arc::new(Ear::default()), Slow(vec![]));
        let brain = |a: &App| a.state().roles["brain"].clone().unwrap_or_default();
        // Never the usual ports: a real one may answer there. Something else sits on Ollama's.
        let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = |id: &str, port: u16| {
            let tail = if id == "ollama" { "" } else { "/v1" };
            let server = format!("http://127.0.0.1:{port}{tail}");
            a.edit(|s| s.fields.insert(id.into(), BTreeMap::from([("server".into(), server), (net::OURS.into(), "1".into())])));
        };
        at("ollama", taken.local_addr().unwrap().port());
        at("lm-studio", server::free_port().unwrap());
        at("llama-cpp", server::free_port().unwrap());

        let found = a.ai_found().await;
        let state = |id: &str| {
            let f = found.iter().find(|f| f["id"] == id).unwrap();
            (f["installed"] == true, f["state"].as_str().unwrap().to_string())
        };
        assert_eq!(state("claude-code"), (true, "sign_in".into()));
        assert_eq!(state("gemini-cli"), (true, "ready".into()));
        assert_eq!(state("kimi-code"), (false, "missing".into()));
        assert_eq!(state("ollama"), (true, "stopped".into()));
        assert_eq!(state("lm-studio"), (true, "stopped".into()));
        assert_eq!(state("llama-cpp"), (true, "missing".into()), "no model file");
        let names = found.iter().find(|f| f["id"] == "opencode").unwrap()["models"].to_string();
        assert!(names.contains("opencode:openai/gpt-6"), "{names}");

        let claude = found.iter().find(|f| f["id"] == "claude-code").unwrap();
        assert!(claude["models"].as_array().unwrap().iter().any(|m| m["id"] == claude["quick"]), "{claude}");
        assert!(found.iter().all(|f| f["id"] == "claude-code" || f["quick"].is_null()), "{found:?}");

        // What fails says why, and the brain stays as it was.
        for (id, state, can) in
            [("kimi-code", "missing", ""), ("gemini-cli", "sign_in", "sign_in"), ("llama-cpp", "missing", "download:")]
        {
            let r = a.ai_setup(id, None, "brain").await;
            assert!(r["ok"] == false && r["state"] == state && r["can"].as_str().unwrap().starts_with(can), "{r}");
            assert!(r["say"].as_str().unwrap().starts_with("Setup could not be completed. "), "{r}");
            assert!(!r.to_string().contains("127.0.0.1"), "{r}");
        }
        assert_eq!(brain(&a), "slow");
        assert_eq!(a.ai_setup("codex", None, "vision").await["ok"], false, "Codex cannot see");

        // Not signed in: its window opens (the stand-in signs in at once) and the setup goes on alone.
        let r = a.ai_setup("claude-code", None, "brain").await;
        assert_eq!((&r["ok"], &r["state"]), (&json!(true), &json!("running")), "{r}");
        assert_eq!(brain(&a), "claude-code:haiku");
        let steps: Vec<String> =
            lock(&got).iter().filter(|e| e.starts_with("ai-setup") && e.contains("claude-code")).cloned().collect();
        for step in ["find", "sign_in", "test", "done"] {
            assert!(steps.iter().any(|e| e.contains(&format!("\"step\":\"{step}\""))), "{step}: {steps:?}");
        }

        // Ollama: started on a free port, its model picked and tested.
        let r = a.ai_setup("ollama", None, "vision").await;
        assert_eq!(r["ok"], true, "{r}");
        assert_eq!(a.state().roles["vision"].as_deref(), Some("ollama:qwen3.5:4b"));
        assert_eq!(brain(&a), "claude-code:haiku", "only the asked job changes");
        assert_ne!(port_of(&a.fields("ollama")["server"]), Some(taken.local_addr().unwrap().port()));
        let r = a.ai_setup("ollama", Some("gone:1b"), "brain").await;
        assert!(r["ok"] == false && r["say"].as_str().unwrap().contains("gone:1b"), "{r}");

        let r = a.ai_setup("lm-studio", None, "brain").await;
        assert_eq!((r["ok"] == true, brain(&a).as_str()), (true, "lm-studio:my-model"), "{r}");

        // A model file: the app runs it, and again after a restart.
        gguf(&dir.join("home").join(r".lmstudio\models\me\tiny\tiny.gguf"));
        let files = a.ai_found().await.into_iter().find(|f| f["id"] == "llama-cpp").unwrap();
        let id = files["models"][0]["id"].as_str().unwrap().to_string();
        let r = a.ai_setup("llama-cpp", Some(&id), "brain").await;
        assert_eq!((r["ok"] == true, brain(&a).as_str()), (true, "this-pc:tiny"), "{r}");
        assert_eq!(a.chosen("llama-cpp"), Some(id));
        a.quit().await;
        assert!(!server::running(), "Quit ends it");
        assert!(soon(|| dir.join("lms-stopped").exists()).await, "Quit turns LM Studio's server off again");
        drop(a);
        let b = App::at(own.clone(), Box::new(NoUi), Box::new(Mute));
        b.warm();
        assert!(soon(server::running).await, "started again by itself");
        b.quit().await;
        let _ = std::fs::remove_dir_all(own);
    }
}
