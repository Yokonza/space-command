//! Connections (test, models, brain), MCP servers and model downloads.

use sc_brain::cli_agent::{Agent, CliAgent, find};
use sc_brain::keys::{CredentialManager, Keys};
use sc_brain::mcp::Mcp;
use sc_brain::model::{Model, Price};
use sc_brain::providers::{Api, Http, PRESETS, ceiling};
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::Duration;
use tokio::io::{AsyncReadExt, AsyncWriteExt};

#[derive(Debug, Clone, Deserialize)]
pub struct Field {
    pub key: String,
    pub secret: bool,
    #[serde(default)]
    pub help: String,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Connector {
    pub id: String,
    pub kind: String,
    pub fields: Vec<Field>,
    /// Roles it can fill; `choose` checks against this.
    #[serde(default)]
    pub roles: Vec<String>,
    /// Why it cannot work yet.
    #[serde(default)]
    pub unsupported: Option<String>,
    /// A server on this PC (Ollama, LM Studio, llama.cpp).
    #[serde(default)]
    pub local: bool,
}

#[derive(Debug, Clone, Deserialize)]
pub struct File {
    pub url: String,
    pub sha256: String,
    pub size: u64,
}

#[derive(Debug, Clone, Deserialize)]
pub struct Downloadable {
    pub id: String,
    #[serde(default)]
    pub role: String,
    pub files: Vec<File>,
    /// Got through the local Ollama instead of files: its model name ("qwen3.5:4b").
    #[serde(default)]
    pub ollama: Option<String>,
}

#[derive(Deserialize)]
pub struct Catalog {
    pub connectors: Vec<Connector>,
    pub downloads: Vec<Downloadable>,
}

/// Made from the UI catalog by `node app/catalog.mjs`.
pub fn catalog() -> &'static Catalog {
    static C: std::sync::OnceLock<Catalog> = std::sync::OnceLock::new();
    C.get_or_init(|| serde_json::from_str(include_str!("../catalog.json")).expect("catalog.json"))
}

pub fn connector(id: &str) -> Option<&'static Connector> {
    catalog().connectors.iter().find(|c| c.id == id)
}

/// A brain role ("connection:model" or a download) can see pictures, by the catalog. Unknown ids may.
pub fn sees(role: &str) -> bool {
    if let Some(d) = catalog().downloads.iter().find(|d| d.id == role) {
        return d.role == "vision";
    }
    connector(role.split_once(':').map_or(role, |(c, _)| c)).is_none_or(|c| c.roles.iter().any(|r| r == "vision"))
}

/// Whether the brain gets pictures, with what Ollama said the model can do (`caps`) over the catalog's guess.
/// A model that cannot use tools cannot act, so it is refused as a brain.
pub fn brain_sees(role: &str, caps: Option<&[String]>) -> Result<bool, String> {
    let Some(caps) = caps else { return Ok(sees(role)) };
    if !caps.iter().any(|c| c == "tools") {
        let name = role.strip_prefix("ollama:").unwrap_or(role);
        return Err(format!("{name} cannot use tools, so it cannot be the brain. Choose another model in Connections."));
    }
    Ok(caps.iter().any(|c| c == "vision"))
}

const AGENTS: [(&str, Agent, &str); 5] = [
    ("claude-code", Agent::Claude, "claude"),
    ("codex", Agent::Codex, "codex"),
    ("gemini-cli", Agent::Gemini, "gemini"),
    ("opencode", Agent::OpenCode, "opencode"),
    ("kimi-code", Agent::Kimi, "kimi"),
];

/// The program of a signed-in agent.
pub fn agent_program(id: &str) -> &'static str {
    AGENTS.iter().find(|a| a.0 == id).map_or("", |a| a.2)
}

/// Agents installed on this PC: (connection id, path).
pub fn agents_on_path() -> Vec<(&'static str, PathBuf)> {
    AGENTS.iter().filter_map(|(id, _, prog)| Some((*id, find(prog)?))).collect()
}

type Fields = BTreeMap<String, String>;

/// The value the person typed, or the default named in the field's help ("Default: http://..").
fn field(id: &str, key: &str, fields: &Fields) -> Option<String> {
    if let Some(v) = fields.get(key).map(|v| v.trim()).filter(|v| !v.is_empty()) {
        return Some(v.to_string());
    }
    let help = &connector(id)?.fields.iter().find(|f| f.key == key)?.help;
    if let Some(i) = help.find("http") {
        return help[i..].split_whitespace().next().map(|s| s.trim_end_matches(['.', ',']).to_string());
    }
    let (_, cmd) = help.split_once("command: ")?;
    Some(cmd.trim_end_matches('.').trim().to_string())
}

/// API style and base address for a model connection.
fn api(id: &str, fields: &Fields) -> Option<(Api, String)> {
    let preset = match id {
        "lm-studio" => "lmstudio",
        "llama-cpp" => "llamacpp",
        "mistral" => return Some((Api::Chat, "https://api.mistral.ai/v1".into())),
        "custom-address" => return Some((Api::Chat, field(id, "server", fields)?)),
        other => other,
    };
    let p = PRESETS.iter().find(|p| p.0 == preset)?;
    Some((p.1, field(id, "server", fields).unwrap_or(p.2.into())))
}

/// A model connection's address: the one the person typed, else its usual one.
pub fn server(id: &str, fields: &Fields) -> Option<String> {
    api(id, fields).map(|a| a.1)
}

/// The connection for model files the app runs itself (`runtime`).
pub const THIS_PC: &str = "this-pc";

/// A field of a local server's connection: the app chose its address, so it may start it there.
pub const OURS: &str = "ours";

/// A role value is "connection:model" or just "connection".
pub fn make_model(role: &str, fields: &BTreeMap<String, Fields>) -> Result<Arc<dyn Model>, String> {
    let (id, name) = role.split_once(':').map(|(a, b)| (a, Some(b.to_string()))).unwrap_or((role, None));
    if let Some((_, a, _)) = AGENTS.iter().find(|x| x.0 == id) {
        return Ok(Arc::new(CliAgent::new(*a, name)?));
    }
    let empty = Fields::new();
    let f = fields.get(id).unwrap_or(&empty);
    if id == THIS_PC {
        // A model file the app runs itself: its path is kept in the connection's fields, never typed.
        let model = f.get("model").ok_or("Choose your model again in Connections.")?;
        let params = f.get("params").and_then(|p| p.parse().ok());
        let local = crate::runtime::Local::new(&name.unwrap_or_default(), model.into(), f.get("mmproj").map(Into::into), params);
        return Ok(Arc::new(local));
    }
    let (api, base) = api(id, f).ok_or(format!("{id} cannot be a brain."))?;
    let name = name.ok_or("Choose a model for this connection in Connections.")?;
    let mut h = Http::new(api, &base, &name, key_for(id, &base)?);
    h.price = Some(price(id, &base).0);
    if ["ollama", "lm-studio"].contains(&id) {
        return Ok(Arc::new(crate::runtime::Woken { http: h, ours: f.contains_key(OURS) }));
    }
    Ok(Arc::new(h))
}

/// The price a connection's spending is counted at, and whether it is an estimate.
/// A model on this PC or a private address costs nothing; a cloud model's price is not known here,
/// so it counts at its service's highest list price and is marked estimated. Never zero by mistake.
pub fn price(id: &str, base: &str) -> (Price, bool) {
    if on_this_network(base) { (Price::default(), false) } else { (ceiling(id), true) }
}

/// Keys travel only over https, or over plain http to this PC or a private network address.
pub fn key_safe(url: &str) -> bool {
    match reqwest::Url::parse(url).as_ref().map(reqwest::Url::scheme) {
        Ok("https") => true,
        Ok("http") => on_this_network(url),
        _ => false,
    }
}

/// The address is this PC or a private network address.
pub fn on_this_network(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    let Some(host) = u.host_str().map(|h| h.trim_start_matches('[').trim_end_matches(']')) else { return false };
    match host.parse::<std::net::IpAddr>() {
        Ok(std::net::IpAddr::V4(ip)) => ip.is_loopback() || ip.is_private() || ip.is_link_local(),
        Ok(std::net::IpAddr::V6(ip)) => {
            ip.is_loopback() || (ip.segments()[0] & 0xfe00) == 0xfc00 || (ip.segments()[0] & 0xffc0) == 0xfe80
        }
        Err(_) => host.eq_ignore_ascii_case("localhost"),
    }
}

pub const OFF_THIS_PC: &str = "That brain is not on this PC, and your privacy setting says Only this PC.";

/// The address is this PC itself. "Only this PC" allows nothing else, not even the home network (review 8, B9).
fn this_pc(url: &str) -> bool {
    let Ok(u) = reqwest::Url::parse(url) else { return false };
    match u.host_str().map(|h| h.trim_start_matches('[').trim_end_matches(']')) {
        Some(h) => h.parse::<std::net::IpAddr>().map_or(h.eq_ignore_ascii_case("localhost"), |ip| ip.is_loopback()),
        None => false,
    }
}

/// Testing or listing this connection would send something off this PC: a key, a request, a tool program's own traffic.
pub fn reaches_out(id: &str, fields: &Fields) -> bool {
    let Some(c) = connector(id) else { return false };
    match c.kind.as_str() {
        // Its test only looks for the program on this PC.
        "agent" => false,
        "model" => api(id, fields).is_none_or(|(_, base)| !this_pc(&base)),
        "app" => c.fields.iter().any(|f| f.key == "command" || f.key == "server"),
        _ => voice_probe(id).is_some(),
    }
}

/// Privacy "Only this PC": a brain must run on this PC. Signed-in agents are cloud.
pub fn on_this_pc(role: &str, fields: &BTreeMap<String, Fields>) -> Result<(), String> {
    let id = role.split_once(':').map_or(role, |(a, _)| a);
    // r41: a model file the app runs itself (`runtime`) answers on 127.0.0.1 only.
    if id == THIS_PC {
        return Ok(());
    }
    let empty = Fields::new();
    match api(id, fields.get(id).unwrap_or(&empty)) {
        Some((_, base)) if this_pc(&base) => Ok(()),
        _ => Err(OFF_THIS_PC.into()),
    }
}

/// The saved key for a connection, only if `url` may carry it.
fn key_for(id: &str, url: &str) -> Result<Option<String>, String> {
    match CredentialManager.get(id) {
        Some(_) if !key_safe(url) => {
            Err("Your key is only sent over https, or to this PC or your own network. Change the address to https.".into())
        }
        k => Ok(k),
    }
}

/// A client for `url`: through Windows' proxy, except for this PC and the home network.
pub fn client(url: &str) -> reqwest::Client {
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let b = reqwest::Client::builder().connect_timeout(Duration::from_secs(10));
    if sc_core::near::near(url) { b.no_proxy() } else { b }.build().unwrap_or_default()
}

async fn get(api: Api, base: &str, id: &str) -> Result<Value, String> {
    let c = client(base);
    let key = key_for(id, base)?;
    let rb = match api {
        Api::Ollama => c.get(format!("{base}/api/tags")),
        Api::Anthropic => {
            c.get(format!("{base}/models")).header("x-api-key", key.unwrap_or_default()).header("anthropic-version", "2023-06-01")
        }
        _ => {
            let rb = c.get(format!("{base}/models"));
            if let Some(k) = key { rb.bearer_auth(k) } else { rb }
        }
    };
    let r = rb
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "Could not reach the AI service. Check its address and your internet.".to_string())?;
    match r.status().as_u16() {
        200..=299 => r.json().await.map_err(|_| "The service gave an answer I could not read.".into()),
        401 | 403 => Err("The key was refused. Check it and try again.".into()),
        s => Err(format!("The service answered with error {s}.")),
    }
}

/// The models a signed-in agent offers, (its own word, shown name): from the tool itself where it tells, else the short
/// names its maker keeps pointing at the newest ones. Kimi Code tells only in a file that may hold a key: none.
async fn agent_models(id: &str) -> Vec<(String, String)> {
    let same = |l: &[&str]| l.iter().map(|n| (n.to_string(), n.to_string())).collect();
    match id {
        "claude-code" => same(&["haiku", "sonnet", "opus"]),
        "gemini-cli" => same(&["flash", "pro"]),
        "codex" => {
            let home = std::env::var_os("CODEX_HOME").map(PathBuf::from);
            let home = home.or_else(|| Some(PathBuf::from(std::env::var_os("USERPROFILE")?).join(".codex")));
            let list = home.and_then(|h| std::fs::read(h.join("models_cache.json")).ok()).unwrap_or_default();
            codex_models(&serde_json::from_slice(&list).unwrap_or_default())
        }
        "opencode" => {
            let Some(exe) = find("opencode") else { return vec![] };
            let mut c = tokio::process::Command::new(exe);
            c.arg("models").stdin(std::process::Stdio::null()).stderr(std::process::Stdio::null()).kill_on_drop(true);
            c.creation_flags(0x0800_0000);
            let out = tokio::time::timeout(Duration::from_secs(8), c.output()).await.ok().and_then(Result::ok);
            let text = out.filter(|o| o.status.success()).map(|o| String::from_utf8_lossy(&o.stdout).to_string());
            let one = |l: &&str| l.contains('/') && !l.contains(char::is_whitespace);
            text.unwrap_or_default().lines().map(str::trim).filter(one).map(|l| (l.to_string(), l.to_string())).collect()
        }
        _ => vec![],
    }
}

/// The models Codex's own list shows its person.
fn codex_models(list: &Value) -> Vec<(String, String)> {
    let all = list["models"].as_array().into_iter().flatten().filter(|m| m["visibility"] == "list");
    all.filter_map(|m| Some((m["slug"].as_str()?.into(), m["display_name"].as_str().or(m["slug"].as_str())?.into()))).collect()
}

/// Model names a connection offers, as role values ("connection:model").
pub async fn models(id: &str, fields: &Fields) -> Result<Vec<Value>, String> {
    if id == "windows-voices" {
        let mut v = vec![json!({"id": id, "name": "Windows default"})];
        v.extend(sc_voice::speak::Windows::voices().into_iter().map(|n| json!({"id": format!("{id}:{n}"), "name": n})));
        return Ok(v);
    }
    if AGENTS.iter().any(|a| a.0 == id) {
        let mut v = vec![json!({"id": id, "name": "Its own default"})];
        v.extend(agent_models(id).await.into_iter().map(|(m, name)| json!({"id": format!("{id}:{m}"), "name": name})));
        return Ok(v);
    }
    let (api, base) = api(id, fields).ok_or("This connection has no models to choose.")?;
    let v = get(api, &base, id).await?;
    let list = if api == Api::Ollama { &v["models"] } else { &v["data"] };
    let key = if api == Api::Ollama { "name" } else { "id" };
    Ok(list
        .as_array()
        // Gemini's OpenAI-style list names models "models/gemini-..."; its chat wants the bare name.
        .map(|a| {
            a.iter()
                .filter_map(|m| Some((m[key].as_str()?, m["size"].as_u64())))
                .map(|(n, size)| (n.strip_prefix("models/").unwrap_or(n), size))
                // Ollama gives each model's size, so the app can pick one that fits this PC.
                .map(|(n, size)| match size {
                    Some(size) => json!({"id": format!("{id}:{n}"), "name": n, "size": size}),
                    None => json!({"id": format!("{id}:{n}"), "name": n}),
                })
                .collect()
        })
        .unwrap_or_default())
}

/// A command as typed: a part in quotes stays whole, and %NAME% becomes Windows' own value.
fn words(cmd: &str) -> Vec<String> {
    let (mut all, mut part, mut quoted, mut any) = (vec![], String::new(), false, false);
    for c in cmd.chars() {
        match c {
            '"' => (quoted, any) = (!quoted, true),
            c if c.is_whitespace() && !quoted => {
                if std::mem::take(&mut any) {
                    all.push(std::mem::take(&mut part));
                }
            }
            c => {
                part.push(c);
                any = true;
            }
        }
    }
    if any {
        all.push(part);
    }
    all.iter().map(|p| with_env(p)).collect()
}

fn with_env(part: &str) -> String {
    let bits: Vec<&str> = part.split('%').collect();
    let mut out = bits[0].to_string();
    let mut i = 1;
    while i < bits.len() {
        // A name stands between two signs; a sign alone stays.
        match (i + 1 < bits.len()).then(|| std::env::var(bits[i]).ok()).flatten() {
            Some(v) => {
                out += &v;
                out += bits[i + 1];
                i += 2;
            }
            None => {
                out.push('%');
                out += bits[i];
                i += 1;
            }
        }
    }
    out
}

/// Starts an MCP server for an app connection.
/// `device_only`: no tool starts. A tool program may use the internet itself, and a server elsewhere is not this PC.
pub async fn mcp(id: &str, fields: &Fields, device_only: bool) -> Result<Option<Mcp>, String> {
    let c = connector(id).ok_or("Unknown connection.")?;
    if let Some(note) = &c.unsupported {
        return Err(note.clone());
    }
    let has = |k: &str| c.fields.iter().any(|f| f.key == k);
    if device_only && (has("command") || has("server")) {
        return Err("Connected tools are off while your privacy setting says Only this PC.".into());
    }
    let start = async {
        // The custom card takes a command or an address in one box.
        let server = field(id, "server", fields).filter(|_| has("server"));
        let web = |s: &str| ["http://", "https://"].iter().any(|p| s.to_ascii_lowercase().starts_with(p));
        let typed = server.clone().filter(|s| !web(s));
        if let Some(cmd) = field(id, "command", fields).filter(|_| has("command")).or(typed) {
            let mut parts = words(&cmd).into_iter();
            let prog = parts.next().ok_or("The command is empty.")?;
            let prog = find(&prog).map(|p| p.display().to_string()).unwrap_or(prog);
            return Mcp::stdio(id, &prog, &parts.collect::<Vec<_>>()).await.map(Some);
        }
        if let Some(url) = server {
            return Mcp::http(id, &url, key_for(id, &url)?).await.map(Some);
        }
        Ok(None)
    };
    let mut m = tokio::time::timeout(sc_brain::mcp::START_LIMIT, start)
        .await
        .map_err(|_| "The server did not answer in 20 seconds.".to_string())??;
    if let Some(m) = &mut m {
        m.trust(fields.get("read_only").map_or("", |v| v.as_str()));
    }
    Ok(m)
}

/// Where a cloud voice's key is tried: (address, header, text before the key).
fn voice_probe(id: &str) -> Option<(&'static str, &'static str, &'static str)> {
    Some(match id {
        "elevenlabs" => ("https://api.elevenlabs.io/v1/models", "xi-api-key", ""),
        "openai-voice" => ("https://api.openai.com/v1/models", "authorization", "Bearer "),
        "groq-whisper" => ("https://api.groq.com/openai/v1/models", "authorization", "Bearer "),
        "deepgram" => ("https://api.deepgram.com/v1/projects", "authorization", "Token "),
        // Live voice: the same cheap list of models shows whether the key works (no call is opened).
        "openai-live" => ("https://api.openai.com/v1/models", "authorization", "Bearer "),
        "gemini-live" => ("https://generativelanguage.googleapis.com/v1beta/models", "x-goog-api-key", ""),
        _ => return None,
    })
}

/// One cheap GET that shows whether the service takes the key.
async fn key_works(url: &str, header: &str, value: &str) -> Result<(String, String), String> {
    let r = client(url)
        .get(url)
        .header(header, value)
        .timeout(Duration::from_secs(20))
        .send()
        .await
        .map_err(|_| "Could not reach the voice service. Check your internet.".to_string())?;
    match r.status().as_u16() {
        200..=299 => Ok(("ready".into(), "Connection works.".into())),
        401 | 403 => Err("The key was refused. Check it and try again.".into()),
        s => Err(format!("The service answered with error {s}.")),
    }
}

/// Tests a connection. Ok gives (status, message).
/// "1 model", "3 models".
pub(crate) fn counted(n: usize, what: &str) -> String {
    format!("{n} {what}{}", if n == 1 { "" } else { "s" })
}

pub async fn test(id: &str, fields: &Fields) -> (bool, String, String) {
    let Some(c) = connector(id) else { return (false, "setup".into(), "Unknown connection.".into()) };
    if let Some(note) = &c.unsupported {
        return (false, "setup".into(), note.clone());
    }
    let r: Result<(String, String), String> = match c.kind.as_str() {
        "agent" => {
            let prog = AGENTS.iter().find(|a| a.0 == id).map(|a| a.2).unwrap_or(id);
            let prog = field(id, "command", fields).unwrap_or(prog.into());
            find(&prog)
                .map(|p| ("installed".into(), format!("Found at {}. It shows ready after its first answer.", p.display())))
                .ok_or(format!("{prog} is not installed on this PC. Install it, then test again."))
        }
        "model" => {
            if id == "ollama" {
                let base = server(id, fields).unwrap_or_default();
                if let Err(e) = crate::runtime::ollama::wake(&base, fields.contains_key(OURS)).await {
                    return (false, "offline".into(), e);
                }
            }
            models(id, fields).await.map(|m| ("ready".into(), format!("Connection works. {}.", counted(m.len(), "model"))))
        }
        "app" => match mcp(id, fields, false).await {
            Ok(Some(m)) => Ok(("ready".into(), format!("Connection works. {}.", counted(m.tools.len(), "tool")))),
            Ok(None) => Ok(("ready".into(), "Works through the screen.".into())),
            Err(e) => Err(e),
        },
        _ => match voice_probe(id) {
            Some((url, header, pre)) => match CredentialManager.get(id) {
                Some(k) => key_works(url, header, &format!("{pre}{k}")).await,
                None => Err("No key is saved for it. Add your key, then test again.".into()),
            },
            None => match sc_voice::speak::Windows::voices().len() {
                0 => Err("Windows has no voices installed. Add one in Windows Settings, under Time and language, Speech.".into()),
                n => Ok(("ready".into(), format!("Connection works. {n} Windows voices found."))),
            },
        },
    };
    match r {
        Ok((s, m)) => (true, s, m),
        Err(e) if e.contains("refused") => (false, "reconnect".into(), e),
        Err(e) => (false, "offline".into(), e),
    }
}

// ---------------------------------------------------------------- downloads

pub fn models_dir(chosen: Option<&str>) -> PathBuf {
    match chosen {
        Some(d) => PathBuf::from(d),
        None if cfg!(debug_assertions) => PathBuf::from(r"D:\build\models"),
        None => crate::store::dir().join("models"),
    }
}

pub(crate) fn file_name(url: &str) -> String {
    let n = url.rsplit('/').next().unwrap_or("model").split('?').next().unwrap_or("model");
    n.chars().filter(|c| c.is_ascii_alphanumeric() || "._-".contains(*c)).collect()
}

async fn hash_file(p: &Path, h: &mut Sha256) -> std::io::Result<u64> {
    let mut f = tokio::fs::File::open(p).await?;
    let mut buf = vec![0u8; 1 << 20];
    let mut n = 0;
    loop {
        let k = f.read(&mut buf).await?;
        if k == 0 {
            return Ok(n);
        }
        h.update(&buf[..k]);
        n += k as u64;
    }
}

/// The file's size and sha256 match the catalog.
pub(crate) async fn whole(p: &Path, f: &File) -> bool {
    let mut h = Sha256::new();
    hash_file(p, &mut h).await.ok() == Some(f.size)
        && h.finalize().iter().map(|b| format!("{b:02x}")).collect::<String>().eq_ignore_ascii_case(&f.sha256)
}

/// In a model's folder: each file whose sum matched, with the sum and the file's size and change time then.
const CHECKED: &str = ".checked";
/// `CHECKED` while the model loads into this process: what never came back from it is summed at the next start.
const LOADING: &str = ".loading";

/// What says that a file is still the one that was summed.
fn mark(p: &Path, f: &File) -> Option<String> {
    let m = std::fs::metadata(p).ok()?;
    let t = m.modified().ok()?.duration_since(std::time::UNIX_EPOCH).ok()?.as_nanos();
    Some(format!("{} {} {t} {}", f.sha256, m.len(), file_name(&f.url)))
}

/// A damaged voice model can end the whole process that loads it, so its marks are away until it is loaded.
pub fn loading(folder: &Path) {
    let _ = std::fs::rename(folder.join(CHECKED), folder.join(LOADING));
}

pub fn loaded(folder: &Path) {
    let _ = std::fs::rename(folder.join(LOADING), folder.join(CHECKED));
}

/// The next `verify` sums every file, changed or not.
pub fn doubt(folder: &Path) {
    let _ = std::fs::remove_file(folder.join(CHECKED));
}

/// Every file of a model is there at its full size, and a voice has its unpacked files
/// (a quick check, for start and after unpacking).
pub fn installed(d: &Downloadable, dir: &Path) -> Result<(), String> {
    if older(d, dir) { Ok(()) } else { as_named(d, dir) }
}

/// A model the catalog names as single files now, which an older version unpacked whole from its archive (the mark says
/// so, and its sum was checked then): as good as before, so nobody loads it again.
fn older(d: &Downloadable, dir: &Path) -> bool {
    !archived(d)
        && dir.join(&d.id).join(UNPACKED).exists()
        && as_named(d, dir).is_err()
        && crate::voice::model_dir(dir, &d.id).is_some()
}

/// The files are there as the catalog names them now.
fn as_named(d: &Downloadable, dir: &Path) -> Result<(), String> {
    let folder = dir.join(&d.id);
    match d.files.iter().find(|f| std::fs::metadata(folder.join(file_name(&f.url))).map(|m| m.len()).ok() != Some(f.size)) {
        Some(f) => Err(format!("{} is missing or damaged. Download the model again.", file_name(&f.url))),
        // A whole archive is enough here: `verify` unpacks it again when its mark is missing (owner, r32b).
        None if ["hear", "speak"].contains(&d.role.as_str()) && !archived(d) && crate::voice::model_dir(dir, &d.id).is_none() => {
            Err("The model's unpacked files are missing. Download the model again.".into())
        }
        None => Ok(()),
    }
}

/// Some file of the model is already in its folder under `dir`, whole or not (a `.part` does not count).
pub fn has_files(d: &Downloadable, dir: &Path) -> bool {
    d.files.iter().any(|f| dir.join(&d.id).join(file_name(&f.url)).is_file())
}

/// A model that comes as archives to unpack.
fn archived(d: &Downloadable) -> bool {
    d.files.iter().any(|f| [".tar.", ".tgz", ".zip"].iter().any(|x| f.url.contains(x)))
}

/// Archives an older catalog named, by model: the folder each unpacks to, beside `<folder>.tar.bz2`.
const BEFORE: [(&str, &str); 2] = [
    ("parakeet-tdt-0.6b-v3-int8", "sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"),
    ("kokoro-multi-lang-v1_1", "kokoro-multi-lang-v1_1"),
];

/// Removes such an archive, whole or half loaded, and what was unpacked from it, unless that is the model in use
/// (`older`). Nothing else in the folder is touched.
pub fn tidy(d: &Downloadable, dir: &Path) {
    let Some((_, name)) = BEFORE.iter().find(|(id, _)| *id == d.id).filter(|_| !archived(d) && !older(d, dir)) else {
        return;
    };
    let folder = dir.join(&d.id);
    let _ = std::fs::remove_file(folder.join(format!("{name}.tar.bz2.part")));
    let _ = std::fs::remove_file(folder.join(format!("{name}.tar.bz2")));
    let _ = std::fs::remove_dir_all(folder.join(name));
    let _ = std::fs::remove_file(folder.join(UNPACKED));
}

/// `verify` would say yes without reading a model file, so the model is ready at once after a start.
pub fn checked(d: &Downloadable, dir: &Path) -> bool {
    let folder = dir.join(&d.id);
    let marks = std::fs::read_to_string(folder.join(CHECKED)).unwrap_or_default();
    let marked = |f: &File| mark(&folder.join(file_name(&f.url)), f).is_some_and(|m| marks.lines().any(|l| l == m));
    let voice = ["hear", "speak"].contains(&d.role.as_str());
    d.ollama.is_none()
        && installed(d, dir).is_ok()
        && (older(d, dir) || d.files.iter().all(marked))
        && (!voice || crate::voice::model_dir(dir, &d.id).is_some())
        && (!voice || !archived(d) || folder.join(UNPACKED).exists())
}

/// `installed`, and every file's sha256 matches the catalog. A file is summed once (slow), and again when its size or
/// change time differs or after `doubt`. A voice whose unpack has
/// no mark (cut off, or unpacked by a build before the mark) is unpacked again from its whole archive (r32b).
pub async fn verify(d: &Downloadable, dir: &Path) -> Result<(), String> {
    installed(d, dir)?;
    if older(d, dir) {
        return Ok(());
    }
    let folder = dir.join(&d.id);
    let before = std::fs::read_to_string(folder.join(CHECKED)).unwrap_or_default();
    let mut marks = vec![];
    for f in &d.files {
        let p = folder.join(file_name(&f.url));
        // Taken before the sum, so a file changed meanwhile is summed again the next time.
        let m = mark(&p, f);
        if !m.as_ref().is_some_and(|m| before.lines().any(|l| l == m)) && !whole(&p, f).await {
            return Err(format!("{} is damaged. Download the model again.", file_name(&f.url)));
        }
        marks.extend(m);
    }
    let marks = marks.join("\n");
    if marks != before {
        let _ = std::fs::write(folder.join(CHECKED), marks);
    }
    if ["hear", "speak"].contains(&d.role.as_str()) && archived(d) && !folder.join(UNPACKED).exists() {
        unpack(&folder).await?;
    }
    match ["hear", "speak"].contains(&d.role.as_str()) && crate::voice::model_dir(dir, &d.id).is_none() {
        true => Err("The model's unpacked files are missing. Download the model again.".into()),
        false => Ok(()),
    }
}

/// Downloads every file of a model into `dir/<id>`, resuming a `.part` file, and checks sha256.
/// `progress(done, total)` is called a few times a second.
pub async fn download(
    d: &Downloadable,
    dir: &Path,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Result<PathBuf, String> {
    room(d, dir, free_on(dir))?;
    let folder = dir.join(&d.id);
    tokio::fs::create_dir_all(&folder).await.map_err(|e| format!("Could not make the folder {}: {e}", folder.display()))?;
    let total: u64 = d.files.iter().map(|f| f.size).sum();
    let (mut before, mut marks) = (0, vec![]);
    for f in &d.files {
        let target = folder.join(file_name(&f.url));
        let mut m = mark(&target, f);
        // A file already there is checked too: it may be damaged (review 3, point 17).
        if target.exists() && !whole(&target, f).await {
            let _ = tokio::fs::remove_file(&target).await;
        }
        if !target.exists() {
            // A drive that got full on the way says so in the same words; the `.part` stays for later.
            let r = get_one(f, &target, cancel, &|n| progress(before + n, total)).await;
            r.map_err(|e| room(d, dir, free_on(dir)).err().unwrap_or(e))?;
            m = mark(&target, f);
        }
        marks.extend(m);
        before += f.size;
        progress(before, total);
    }
    let _ = std::fs::write(folder.join(CHECKED), marks.join("\n"));
    Ok(folder)
}

/// Bytes the model still needs on the drive of `dir`: what is not downloaded yet, and for archives room to unpack.
fn still_needs(d: &Downloadable, dir: &Path) -> u64 {
    let folder = dir.join(&d.id);
    let mut need = 0;
    for f in &d.files {
        let target = folder.join(file_name(&f.url));
        let part = target.with_extension(format!("{}.part", target.extension().and_then(|e| e.to_str()).unwrap_or("")));
        let have = std::fs::metadata(&target).or_else(|_| std::fs::metadata(&part)).map(|m| m.len()).unwrap_or(0);
        need += f.size.saturating_sub(have);
    }
    // shortcut: the catalog has no unpacked size; twice the archive covers the voice models we ship.
    let unpacked = folder.join(UNPACKED).exists();
    if archived(d) && !unpacked {
        need += 2 * d
            .files
            .iter()
            .filter(|f| [".tar.", ".tgz", ".zip"].iter().any(|x| f.url.contains(x)))
            .map(|f| f.size)
            .sum::<u64>();
    }
    need
}

/// Free bytes on the drive of `dir` (or of its nearest folder that exists); unknown counts as plenty.
pub fn free_on(dir: &Path) -> u64 {
    let mut p = dir;
    while !p.exists() {
        let Some(up) = p.parent() else { return u64::MAX };
        p = up;
    }
    let mut free = 0u64;
    let h = windows::core::HSTRING::from(p.as_os_str());
    match unsafe { windows::Win32::Storage::FileSystem::GetDiskFreeSpaceExW(&h, Some(&mut free), None, None) } {
        Ok(()) => free,
        Err(_) => u64::MAX,
    }
}

/// The plain sentence when `free` bytes are too few for the rest of the model; the UI offers another folder on it.
pub fn room(d: &Downloadable, dir: &Path, free: u64) -> Result<(), String> {
    let need = still_needs(d, dir);
    if free >= need {
        return Ok(());
    }
    let drive = dir.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()).unwrap_or_default();
    let gb = |b: u64| format!("{:.1} GB", b as f64 / 1e9);
    Err(format!(
        "{NO_ROOM} this model needs {} free on drive {drive}, but only {} is free. Choose another folder or free up some space.",
        gb(need),
        gb(free)
    ))
}

/// How a "not enough room" message starts.
pub const NO_ROOM: &str = "Not enough room:";

const HEADERS_WAIT: Duration = Duration::from_secs(60);

/// Sends `rb` and waits for the answer's headers, ending on Cancel (seen within 200 ms) or after `limit`:
/// a server that takes the request and never answers would otherwise hold the download forever (review 8b, #10).
async fn headers(
    rb: reqwest::RequestBuilder,
    cancel: &AtomicBool,
    limit: Duration,
) -> Result<reqwest::Result<reqwest::Response>, String> {
    let (send, end) = (rb.send(), std::time::Instant::now() + limit);
    tokio::pin!(send);
    loop {
        if cancel.load(SeqCst) {
            return Err("Canceled.".into());
        }
        if std::time::Instant::now() > end {
            return Err("The download server did not answer. Try again later.".into());
        }
        if let Ok(r) = tokio::time::timeout(Duration::from_millis(200), &mut send).await {
            return Ok(r);
        }
    }
}

async fn get_one(f: &File, target: &Path, cancel: &AtomicBool, progress: &(dyn Fn(u64) + Sync)) -> Result<(), String> {
    let part = target.with_extension(format!("{}.part", target.extension().and_then(|e| e.to_str()).unwrap_or("")));
    let mut h = Sha256::new();
    let have = if part.exists() { hash_file(&part, &mut h).await.map_err(|e| e.to_string())? } else { 0 };
    let mut rb = client(&f.url).get(&f.url);
    if have > 0 {
        rb = rb.header("Range", format!("bytes={have}-"));
    }
    let r = headers(rb, cancel, HEADERS_WAIT).await?;
    let r = r.map_err(|_| "Could not reach the download server. Check your internet.".to_string())?;
    // 416: the .part file is already whole; only its check is left.
    if !(have > 0 && r.status().as_u16() == 416) {
        fetch(r, &part, &mut h, have, cancel, progress).await?;
    }
    let got: String = h.finalize().iter().map(|b| format!("{b:02x}")).collect();
    if !got.eq_ignore_ascii_case(&f.sha256) {
        let _ = tokio::fs::remove_file(&part).await;
        return Err("The download was damaged: its checksum is wrong. Try again.".into());
    }
    tokio::fs::rename(&part, target).await.map_err(|e| e.to_string())
}

/// Appends the answer's body to `part`, or starts over when the server ignored the range.
async fn fetch(
    mut r: reqwest::Response,
    part: &Path,
    h: &mut Sha256,
    mut have: u64,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64) + Sync),
) -> Result<(), String> {
    if !r.status().is_success() {
        return Err(format!("The download server answered with error {}.", r.status().as_u16()));
    }
    let mut out = tokio::fs::OpenOptions::new().create(true).append(true).open(&part).await.map_err(|e| e.to_string())?;
    if have > 0 && r.status().as_u16() != 206 {
        // The server ignored the range: start over.
        out.set_len(0).await.map_err(|e| e.to_string())?;
        *h = Sha256::new();
        have = 0;
    }
    let (mut last, mut heard) = (std::time::Instant::now(), std::time::Instant::now());
    // Cancel is seen within 200 ms and a server silent for a minute ends it, even mid-body (kimi #9).
    loop {
        if cancel.load(SeqCst) {
            return Err("Canceled.".into());
        }
        if heard.elapsed() > Duration::from_secs(60) {
            return Err("The download stalled. Start it again to continue.".into());
        }
        let Ok(next) = tokio::time::timeout(Duration::from_millis(200), r.chunk()).await else { continue };
        let Some(chunk) = next.map_err(|_| "The download was cut off. Start it again to continue.".to_string())? else {
            break;
        };
        heard = std::time::Instant::now();
        out.write_all(&chunk).await.map_err(|e| format!("Could not write the file: {e}"))?;
        h.update(&chunk);
        have += chunk.len() as u64;
        if last.elapsed() > Duration::from_millis(150) {
            progress(have);
            last = std::time::Instant::now();
        }
    }
    out.flush().await.map_err(|e| e.to_string())
}

/// Unpacks .tar.bz2 / .tar.gz / .zip archives in place with Windows' own tar.
pub async fn unpack(folder: &Path) -> Result<(), String> {
    let mut rd = tokio::fs::read_dir(folder).await.map_err(|e| e.to_string())?;
    while let Some(e) = rd.next_entry().await.map_err(|e| format!("Could not read the model folder: {e}"))? {
        let name = e.file_name().to_string_lossy().to_lowercase();
        if [".tar.bz2", ".tar.gz", ".tgz", ".zip"].iter().any(|x| name.ends_with(x)) {
            // -U: a file already there is unlinked first, never written into: it may be a hard link to the person's
            // own file (r32b; `a_voice_without_the_mark_is_unpacked_again_from_its_archive`).
            let ok = tokio::process::Command::new(sc_hands::win_exe(r"System32\tar.exe"))
                .arg("-xUf")
                .arg(e.path())
                .arg("-C")
                .arg(folder)
                .creation_flags(0x0800_0000)
                .status()
                .await
                .map(|s| s.success())
                .unwrap_or(false);
            if !ok {
                return Err("Could not unpack the model.".into());
            }
        }
    }
    // Written last: a crash or a full disk during tar leaves no mark, so the model is not taken as whole (r31s bug 24).
    std::fs::write(folder.join(UNPACKED), b"").map_err(|e| format!("Could not finish the model: {e}"))
}

/// The mark `unpack` leaves when every archive of a model unpacked whole.
pub(crate) const UNPACKED: &str = ".unpacked";

// ---------------------------------------------------------------- the local Ollama

/// The local Ollama's address: the "ollama" connection's server, else its default.
pub fn ollama_base(fields: &BTreeMap<String, Fields>) -> String {
    let empty = Fields::new();
    api("ollama", fields.get("ollama").unwrap_or(&empty)).map(|a| a.1).unwrap_or_default()
}

/// Ollama did not answer. Both messages start "Ollama is ": the UI shows a "Get Ollama" link then.
fn ollama_down() -> String {
    match find("ollama") {
        Some(_) => "Ollama is installed but not running. Start Ollama, then try again.".into(),
        None => "Ollama is not installed. Get it free from ollama.com/download, then try again.".into(),
    }
}

/// The answer, or its error as a short sentence.
async fn ollama_ok(r: Result<reqwest::Response, reqwest::Error>) -> Result<reqwest::Response, String> {
    let r = r.map_err(|_| ollama_down())?;
    if r.status().is_success() {
        return Ok(r);
    }
    let code = r.status().as_u16();
    let v: Value = r.json().await.unwrap_or_default();
    Err(match v["error"].as_str() {
        Some(e) => format!("Ollama answered with an error: {}.", e.trim_end_matches('.')),
        None => format!("Ollama answered with error {code}."),
    })
}

/// Ollama lists the model; a name without a tag means its ":latest".
pub async fn ollama_has(base: &str, name: &str) -> Result<bool, String> {
    let r = ollama_ok(client(base).get(format!("{base}/api/tags")).timeout(Duration::from_secs(20)).send().await).await?;
    let v: Value = r.json().await.map_err(|_| "Ollama gave an answer I could not read.".to_string())?;
    let latest = format!("{name}:latest");
    Ok(v["models"].as_array().into_iter().flatten().filter_map(|m| m["name"].as_str()).any(|n| n == name || n == latest))
}

/// What the model can do ("vision", "tools", ...), from Ollama's /api/show; None when Ollama does not say.
pub async fn ollama_caps(base: &str, name: &str) -> Option<Vec<String>> {
    let send = client(base).post(format!("{base}/api/show")).json(&json!({"model": name})).timeout(Duration::from_secs(3)).send();
    let v: Value = send.await.ok().filter(|r| r.status().is_success())?.json().await.ok()?;
    Some(v["capabilities"].as_array()?.iter().filter_map(|c| c.as_str().map(String::from)).collect())
}

/// Has Ollama download a model. `progress(done, total)` sums its layers, a few times a second;
/// the total grows as Ollama learns the sizes.
pub async fn ollama_pull(
    base: &str,
    name: &str,
    cancel: &AtomicBool,
    progress: &(dyn Fn(u64, u64) + Sync),
) -> Result<(), String> {
    let pull = client(base).post(format!("{base}/api/pull")).json(&json!({"model": name, "stream": true}));
    let send = headers(pull, cancel, HEADERS_WAIT).await?;
    let mut r = ollama_ok(send).await?;
    let (mut buf, mut layers) = (Vec::new(), BTreeMap::<String, (u64, u64)>::new());
    let sum = |l: &BTreeMap<String, (u64, u64)>| l.values().fold((0, 0), |(d, t), (a, b)| (d + a, t + b));
    let mut last = std::time::Instant::now();
    loop {
        // Ollama can be silent for a while (checking a layer), so a cancel is not left waiting on it.
        let chunk = loop {
            if cancel.load(SeqCst) {
                return Err("Canceled.".into());
            }
            if let Ok(c) = tokio::time::timeout(Duration::from_millis(200), r.chunk()).await {
                break c.map_err(|_| "The download was cut off. Start it again to continue.".to_string())?;
            }
        };
        let Some(chunk) = chunk else { break };
        buf.extend_from_slice(&chunk);
        while let Some(i) = buf.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = buf.drain(..=i).collect();
            let Ok(v) = serde_json::from_slice::<Value>(&line) else { continue };
            if let Some(e) = v["error"].as_str() {
                return Err(format!("Ollama could not get {name}: {}.", e.trim_end_matches('.')));
            }
            if let (Some(d), Some(t)) = (v["digest"].as_str(), v["total"].as_u64()) {
                let l = layers.entry(d.into()).or_default();
                *l = (v["completed"].as_u64().unwrap_or(l.0), t);
            }
        }
        if last.elapsed() > Duration::from_millis(150) {
            let (d, t) = sum(&layers);
            progress(d, t);
            last = std::time::Instant::now();
        }
    }
    let (d, t) = sum(&layers);
    progress(d, t);
    match ollama_has(base, name).await? {
        true => Ok(()),
        false => Err(format!("Ollama finished but does not list {name}. Try again.")),
    }
}

/// Has Ollama delete a model. One it no longer has is already deleted.
pub async fn ollama_delete(base: &str, name: &str) -> Result<(), String> {
    let send = client(base)
        .delete(format!("{base}/api/delete"))
        .json(&json!({"model": name}))
        .timeout(Duration::from_secs(20))
        .send()
        .await;
    match send {
        Ok(r) if r.status().as_u16() == 404 => Ok(()),
        r => ollama_ok(r).await.map(drop),
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn one_is_not_many() {
        assert_eq!([0, 1, 2].map(|n| counted(n, "model")), ["0 models", "1 model", "2 models"]);
    }

    /// Review 8b, #10: a server that takes the request and never answers ends by the deadline, or on Cancel.
    #[tokio::test]
    async fn a_server_that_never_answers_is_not_waited_on() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m.bin", l.local_addr().unwrap());
        std::thread::spawn(move || {
            let held: Vec<_> = l.incoming().take(2).collect();
            std::thread::sleep(Duration::from_secs(10));
            drop(held);
        });
        let hang = Duration::from_secs(3);
        let never = AtomicBool::new(false);
        let quiet = headers(client(&url).get(&url), &never, Duration::from_millis(400));
        let got = tokio::time::timeout(hang, quiet).await.expect("waited on headers");
        assert!(got.is_err_and(|e| e.contains("did not answer")));
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            c.store(true, SeqCst);
        });
        let got = tokio::time::timeout(hang, headers(client(&url).get(&url), &cancel, Duration::from_secs(60))).await;
        assert_eq!(got.expect("Cancel was not seen").unwrap_err(), "Canceled.");
    }

    /// Kimi review 8, #9: headers, then no body. Cancel ends the download at once.
    #[tokio::test]
    async fn cancel_ends_a_download_whose_body_never_comes() {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/m.bin", l.local_addr().unwrap());
        std::thread::spawn(move || {
            use std::io::{Read, Write};
            let (mut c, _) = l.accept().unwrap();
            let _ = c.read(&mut [0u8; 2048]);
            let _ = c.write_all(b"HTTP/1.1 200 OK\r\nContent-Length: 1000\r\n\r\nabc");
            std::thread::sleep(Duration::from_secs(10));
        });
        let part = std::env::temp_dir().join(format!("sc-net-stall-{}.part", std::process::id()));
        let _ = std::fs::remove_file(&part);
        let r = client(&url).get(&url).send().await.unwrap();
        let cancel = std::sync::Arc::new(AtomicBool::new(false));
        let c = cancel.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            c.store(true, SeqCst);
        });
        // The server stalls for 10 s: ending well before that proves Cancel was seen during the stall.
        let got = tokio::time::timeout(Duration::from_secs(8), fetch(r, &part, &mut Sha256::new(), 0, &cancel, &|_| {})).await;
        assert_eq!(got.expect("Cancel was not seen"), Err("Canceled.".to_string()));
        let _ = std::fs::remove_file(&part);
    }
    use sc_brain::model::Usage;

    #[test]
    fn unknown_cloud_price_is_estimated_never_zero() {
        let (p, est) = price("deepseek", "https://api.deepseek.com/v1");
        assert!(est && p.cost(Usage { input: 1000, cached: 0, output: 1000 }) > 0.0);
        let (p, est) = price("custom-address", "https://example.com/v1");
        assert!(est && p.output >= price("anthropic", "https://api.anthropic.com/v1").0.output);
        for (id, base) in [("ollama", "http://localhost:11434"), ("custom-address", "http://127.0.0.1:9/v1")] {
            assert_eq!(price(id, base), (Price::default(), false), "{id}");
        }
    }

    #[test]
    fn catalog_ids_map_to_brains() {
        let f = Fields::new();
        assert_eq!(api("ollama", &f).unwrap().1, "http://localhost:11434");
        assert_eq!(api("lm-studio", &f).unwrap().1, "http://localhost:1234/v1");
        assert!(api("custom-address", &f).is_none());
        let mut f2 = Fields::new();
        f2.insert("server".into(), "http://127.0.0.1:9/v1".into());
        assert_eq!(api("custom-address", &f2).unwrap().1, "http://127.0.0.1:9/v1");
        assert!(api("github", &f).is_none());
        assert!(make_model("ollama", &BTreeMap::new()).is_err());
        assert!(make_model("ollama:llama3:8b", &BTreeMap::new()).is_ok());
        for d in &catalog().downloads {
            assert!(d.files.iter().all(|f| f.sha256.len() == 64 && f.url.starts_with("https://")), "{}", d.id);
            // A branch's file can change any day, and the download then fails for everybody: a fixed commit only.
            let fixed =
                |u: &str| u.split_once("/resolve/").is_none_or(|(_, r)| r.split('/').next().is_some_and(|c| c.len() == 40));
            assert!(d.files.iter().all(|f| fixed(&f.url)), "{}", d.id);
            assert!(!d.files.is_empty() || d.ollama.as_deref().is_some_and(|n| !n.is_empty()), "{} has nothing to get", d.id);
        }
    }

    /// As if every file of `d` had been summed and was right.
    pub(crate) fn vouch(d: &Downloadable, dir: &Path) {
        let folder = dir.join(&d.id);
        let marks: Vec<_> = d.files.iter().filter_map(|f| mark(&folder.join(file_name(&f.url)), f)).collect();
        std::fs::write(folder.join(CHECKED), marks.join("\n")).unwrap();
    }

    /// 28 Dec: 3 to 7 GB were summed at every start. A file is read again only when its size or time differs, when it
    /// was downloaded anew, or when its model would not load.
    #[tokio::test]
    async fn a_model_file_is_summed_again_only_when_it_may_have_changed() {
        let dir = std::env::temp_dir().join(format!("sc-marks-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let folder = dir.join("m");
        std::fs::create_dir_all(&folder).unwrap();
        let p = folder.join("m.gguf");
        std::fs::write(&p, "good").unwrap();
        let sha256 = Sha256::digest("good").iter().map(|b| format!("{b:02x}")).collect();
        let f = File { url: "https://127.0.0.1:1/m.gguf".into(), sha256, size: 4 };
        let d = Downloadable { id: "m".into(), role: "brain".into(), files: vec![f], ollama: None };
        let time = || std::fs::metadata(&p).unwrap().modified().unwrap();
        let write = |text: &str, t| {
            std::fs::write(&p, text).unwrap();
            std::fs::File::options().write(true).open(&p).unwrap().set_modified(t).unwrap();
        };
        let damaged = Err("m.gguf is damaged. Download the model again.".to_string());
        assert_eq!(verify(&d, &dir).await, Ok(()));
        // Other bytes, the same size and time: Ok only because the file is not read.
        let t = time();
        write("evil", t);
        assert_eq!(verify(&d, &dir).await, Ok(()), "summed again though nothing says it changed");
        // Its model would not load.
        doubt(&folder);
        assert_eq!(verify(&d, &dir).await, damaged);
        assert_eq!(verify(&d, &dir).await, damaged, "a damaged file gets no mark");
        // Downloaded anew, then changed later with the same size.
        write("good", t);
        assert_eq!(verify(&d, &dir).await, Ok(()));
        write("evil", t + Duration::from_secs(1));
        assert_eq!(verify(&d, &dir).await, damaged);
        write("good!", t);
        assert!(verify(&d, &dir).await.is_err(), "another size");
        // The process ended while the model loaded; and one that did load.
        write("good", t);
        assert_eq!(verify(&d, &dir).await, Ok(()));
        write("evil", t);
        loading(&folder);
        loaded(&folder);
        assert_eq!(verify(&d, &dir).await, Ok(()));
        loading(&folder);
        assert_eq!(verify(&d, &dir).await, damaged);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 3, point 17: a damaged file already there is never taken as downloaded.
    /// Owner, r32b: a voice unpacked before the mark existed (20 Dec build), or cut off midway, is not "download
    /// again": its whole archive is unpacked again and marked. Unpacked files that are hard links to the person's own
    /// files are replaced, never written into.
    #[tokio::test]
    async fn a_voice_without_the_mark_is_unpacked_again_from_its_archive() {
        let dir = std::env::temp_dir().join(format!("sc-r32b-mark-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (src, models, person) = (dir.join("src"), dir.join("models"), dir.join("person"));
        for d in [src.join("voice-x"), models.join("v").join("voice-x"), person.clone()] {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::write(src.join("voice-x/tokens.txt"), "new tokens").unwrap();
        std::fs::write(src.join("voice-x/model.onnx"), "model").unwrap();
        let archive = models.join("v").join("v.tar.gz");
        let made = std::process::Command::new("tar").arg("-czf").arg(&archive).arg("-C").arg(&src).arg("voice-x").status();
        assert!(made.unwrap().success());
        let bytes = std::fs::read(&archive).unwrap();
        let sha256 = Sha256::digest(&bytes).iter().map(|b| format!("{b:02x}")).collect();
        let f = File { url: "https://127.0.0.1:1/v.tar.gz".into(), sha256, size: bytes.len() as u64 };
        let d = Downloadable { id: "v".into(), role: "speak".into(), files: vec![f], ollama: None };
        // Cut off after the first file, with no mark; that file is a hard link to one of the person's own.
        std::fs::write(person.join("tokens.txt"), "PERSON").unwrap();
        std::fs::hard_link(person.join("tokens.txt"), models.join("v/voice-x/tokens.txt")).unwrap();
        assert!(installed(&d, &models).is_ok(), "a whole archive is no reason to download again");
        let r = verify(&d, &models).await;
        let read = |p: PathBuf| std::fs::read_to_string(p).unwrap_or_default();
        let got = (
            read(models.join("v/voice-x/tokens.txt")),
            read(models.join("v/voice-x/model.onnx")),
            read(person.join("tokens.txt")),
        );
        let marked = models.join("v").join(UNPACKED).exists();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(r, Ok(()));
        assert!(marked);
        assert_eq!(got, ("new tokens".into(), "model".into(), "PERSON".into()));
    }

    /// 26 Dec: Parakeet's archive was replaced on its server, so the catalog now names its single files. What 0.0.3
    /// unpacked whole stays valid, a cut-off unpack does not; an old archive, half or whole, goes once nothing needs it.
    #[tokio::test]
    async fn a_model_from_an_archive_stays_valid_when_the_catalog_names_single_files() {
        for before in BEFORE {
            stays_valid(before).await;
        }
    }
    async fn stays_valid((id, name): (&str, &str)) {
        let dir = std::env::temp_dir().join(format!("sc-older-form-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (m, tar) = (dir.join(id), format!("{name}.tar.bz2"));
        let hello = "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824";
        let f = File { url: "https://127.0.0.1:1/tokens.txt".into(), sha256: hello.into(), size: 5 };
        let d = Downloadable { id: id.into(), role: "hear".into(), files: vec![f], ollama: None };
        let old = |mark: bool| {
            let _ = std::fs::remove_dir_all(&m);
            std::fs::create_dir_all(m.join(name)).unwrap();
            std::fs::write(m.join(name).join("tokens.txt"), "older words").unwrap();
            std::fs::write(m.join(&tar), "archive").unwrap();
            if mark {
                std::fs::write(m.join(UNPACKED), "").unwrap();
            }
        };
        old(true);
        assert_eq!((installed(&d, &dir), verify(&d, &dir).await), (Ok(()), Ok(())), "unpacked whole by an older version");
        tidy(&d, &dir);
        assert!(m.join(&tar).exists(), "0.0.3 would still need it");

        old(false);
        assert!(installed(&d, &dir).is_err() && verify(&d, &dir).await.is_err(), "the unpack was cut off");
        std::fs::write(m.join("mine.zip"), "").unwrap();
        tidy(&d, &dir);
        assert!(!m.join(&tar).exists() && !m.join(name).exists() && m.join("mine.zip").exists());

        let _ = std::fs::remove_dir_all(&m);
        std::fs::create_dir_all(&m).unwrap();
        std::fs::write(m.join(format!("{tar}.part")), "half").unwrap();
        std::fs::write(m.join("tokens.txt.part"), "he").unwrap();
        tidy(&d, &dir);
        assert!(!m.join(format!("{tar}.part")).exists() && m.join("tokens.txt.part").exists(), "a load that can go on stays");

        old(true);
        std::fs::write(m.join("tokens.txt"), "hello").unwrap();
        tidy(&d, &dir);
        assert!(!m.join(name).exists() && !m.join(UNPACKED).exists(), "loaded anew: the old form goes");
        assert!(installed(&d, &dir).is_ok());

        let _ = std::fs::remove_dir_all(dir);
    }

    /// The new way from end to end, with the catalog's own entry and a server here that hands out small stand-ins:
    /// single files, no archive, and the model is found and complete. Kokoro's archive was replaced too, on 26 Dec.
    #[tokio::test]
    async fn a_model_as_single_files_is_loaded_and_found() {
        for (id, _) in BEFORE {
            loaded_and_found(id).await;
        }
    }
    async fn loaded_and_found(id: &str) {
        let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
        let at = l.local_addr().unwrap();
        std::thread::spawn(move || {
            for c in l.incoming() {
                let (mut c, mut b) = (c.unwrap(), [0; 4096]);
                let n = std::io::Read::read(&mut c, &mut b).unwrap();
                let asked = String::from_utf8_lossy(&b[..n]).split(' ').nth(1).unwrap_or_default().to_string();
                let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", asked.len());
                std::io::Write::write_all(&mut c, (head + &asked).as_bytes()).unwrap();
            }
        });
        let mut d = catalog().downloads.iter().find(|d| d.id == id).unwrap().clone();
        assert!(!archived(&d) && d.files.iter().all(|f| !f.url.contains("/main/")), "single files, each at a fixed commit");
        for f in &mut d.files {
            let path = format!("/{}", file_name(&f.url));
            f.sha256 = Sha256::digest(&path).iter().map(|b| format!("{b:02x}")).collect();
            (f.size, f.url) = (path.len() as u64, format!("http://{at}{path}"));
        }
        let dir = std::env::temp_dir().join(format!("sc-single-files-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert!(installed(&d, &dir).is_err());
        let got = download(&d, &dir, &AtomicBool::new(false), &|_, _| {}).await;
        let state = (installed(&d, &dir), verify(&d, &dir).await, crate::voice::model_dir(&dir, &d.id));
        let kind = sc_voice::family::detect(&dir.join(&d.id)).map(|m| (m.kind, m.why));
        std::fs::remove_file(dir.join(&d.id).join(CHECKED)).unwrap();
        let again = download(&d, &dir, &AtomicBool::new(false), &|_, _| {}).await.is_ok() && checked(&d, &dir);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(again, "its first restart need not sum it: the download just did");
        assert_eq!(got, Ok(dir.join(&d.id)));
        assert_eq!(state, (Ok(()), Ok(()), Some(dir.join(&d.id))));
        assert_eq!(kind, Some((d.role.as_str(), None)));
    }

    #[tokio::test]
    async fn a_damaged_file_is_checked_and_not_kept() {
        let dir = std::env::temp_dir().join(format!("sc-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        // The sha256 of "hello".
        let f = File {
            url: "https://127.0.0.1:1/m.bin".into(),
            sha256: "2cf24dba5fb0a30e26e83b2ac5b9e29e1b161e5c1fa7425e73043362938b9824".into(),
            size: 5,
        };
        let d = Downloadable { id: "m".into(), role: String::new(), files: vec![f], ollama: None };
        std::fs::create_dir_all(dir.join("m")).unwrap();
        std::fs::write(dir.join("m/m.bin"), "jello").unwrap();
        assert!(installed(&d, &dir).is_ok(), "the quick check sees only the size");
        assert!(download(&d, &dir, &AtomicBool::new(false), &|_, _| {}).await.is_err(), "fetched again, and that fails here");
        assert!(!dir.join("m/m.bin").exists() && installed(&d, &dir).is_err());
        std::fs::write(dir.join("m/m.bin"), "hello").unwrap();
        assert!(download(&d, &dir, &AtomicBool::new(false), &|_, _| {}).await.is_ok());
        // Review 4, point 11: at start a same-size damaged file is caught too, and a voice needs its unpacked files.
        std::fs::write(dir.join("m/m.bin"), "jello").unwrap();
        assert!(verify(&d, &dir).await.is_err());
        std::fs::write(dir.join("m/m.bin"), "hello").unwrap();
        assert!(verify(&d, &dir).await.is_ok());
        let voice = Downloadable { role: "speak".into(), ..d };
        assert!(installed(&voice, &dir).is_err(), "no unpacked voice files");
        std::fs::write(dir.join("m/tokens.txt"), "").unwrap();
        assert!(installed(&voice, &dir).is_ok());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_catalog_says_which_brains_see_pictures() {
        for blind in ["deepseek:v3", "glm", "codex:gpt-5", "ollama-deepseek-r1-8b"] {
            assert!(!sees(blind), "{blind}");
        }
        for seeing in ["openai:gpt-5", "claude-code", "ollama-qwen3.5-4b", "something-new"] {
            assert!(sees(seeing), "{seeing}");
        }
    }

    #[test]
    fn only_this_pc_allows_local_brains_only() {
        let f = BTreeMap::new();
        assert!(on_this_pc("ollama:llama3", &f).is_ok());
        assert!(on_this_pc("this-pc:qwen3.5-4b", &f).is_ok(), "the app's own local AI");
        for cloud in ["claude-code", "codex:gpt-5", "openai:gpt-5", "mistral:large", "custom-address"] {
            assert_eq!(on_this_pc(cloud, &f).unwrap_err(), OFF_THIS_PC, "{cloud}");
        }
        let mut lan = BTreeMap::new();
        lan.insert(
            "custom-address".to_string(),
            Fields::from([("server".to_string(), "http://192.168.1.9:8080/v1".to_string())]),
        );
        // Review 8, B9: "Only this PC" means this PC: another computer on the network is not it.
        assert_eq!(on_this_pc("custom-address:m", &lan).unwrap_err(), OFF_THIS_PC);
        lan.insert("custom-address".to_string(), Fields::from([("server".to_string(), "http://127.0.0.1:8080/v1".to_string())]));
        assert!(on_this_pc("custom-address:m", &lan).is_ok());
    }

    /// Review 8, B9: with Only this PC no connected tool starts: a tool program may use the internet itself.
    #[tokio::test]
    async fn only_this_pc_starts_no_connected_tool() {
        let program = Fields::from([("command".to_string(), "qqzz-no-such-program --x".to_string())]);
        let lan = Fields::from([("server".to_string(), "http://192.168.1.9:9/mcp".to_string())]);
        for (id, f) in [("local-files", &program), ("custom-mcp", &lan)] {
            let e = mcp(id, f, true).await.err().unwrap_or_default();
            assert!(e.contains("Only this PC"), "{id}: {e}");
        }
        // Testing a connection sends nothing out either: a key, a model list, a tool program.
        let none = Fields::new();
        for (id, f, out) in [
            ("openai", &none, true),
            ("elevenlabs", &none, true),
            ("local-files", &program, true),
            ("custom-mcp", &lan, true),
            ("ollama", &none, false),
            ("windows-voices", &none, false),
            ("codex", &none, false),
        ] {
            assert_eq!(reaches_out(id, f), out, "{id}");
        }
    }

    #[test]
    fn keys_only_go_over_https_or_to_private_addresses() {
        for ok in [
            "https://api.x.com/v1",
            "http://localhost:11434",
            "http://127.0.0.1:9",
            "http://192.168.1.5:1234/v1",
            "http://10.0.0.2",
            "http://[::1]:80",
            "http://[fd00::1]/",
        ] {
            assert!(key_safe(ok), "{ok}");
        }
        for bad in ["http://api.x.com/v1", "http://8.8.8.8", "http://localhost.evil.com", "ftp://10.0.0.1", "nonsense"] {
            assert!(!key_safe(bad), "{bad}");
        }
    }

    #[test]
    fn a_command_keeps_its_quoted_parts_and_windows_folders() {
        assert_eq!(
            words(r#""C:\Program Files\nodejs\npx.cmd" -y my-server"#),
            [r"C:\Program Files\nodejs\npx.cmd", "-y", "my-server"]
        );
        assert_eq!(words(r#"npx --name "" x"#), ["npx", "--name", "", "x"]);
        let win = std::env::var("SystemRoot").unwrap();
        assert_eq!(words(r"run --exe=%SystemRoot%\notepad.exe 100%"), ["run", &format!(r"--exe={win}\notepad.exe"), "100%"]);
        assert_eq!(words("  "), Vec::<String>::new());
    }

    #[tokio::test]
    async fn the_custom_card_takes_a_command_too() {
        let f = Fields::from([("server".to_string(), "qqzz-no-such-program --x".to_string())]);
        let e = mcp("custom-mcp", &f, false).await.err().unwrap();
        assert!(e.starts_with("Could not start MCP server"), "{e}");
        // A command may begin with these letters too.
        let f = Fields::from([("server".into(), "http-server-mcp-not-here --stdio".into())]);
        let e = mcp("custom-mcp", &f, false).await.err().unwrap();
        assert!(e.starts_with("Could not start MCP server"), "{e}");
    }

    #[tokio::test]
    async fn unsupported_connections_are_refused_with_their_note() {
        for id in ["gmail", "hermes-agent"] {
            let note = connector(id).unwrap().unsupported.clone().unwrap();
            assert_eq!(test(id, &Fields::new()).await, (false, "setup".into(), note.clone()), "{id}");
            assert_eq!(mcp(id, &Fields::new(), false).await.err(), Some(note), "{id}");
        }
    }

    #[tokio::test]
    async fn testing_ollama_uses_its_start_path() {
        let fields = Fields::from([("server".into(), "http://127.0.0.1:9".into())]);
        let (ok, status, message) = test("ollama", &fields).await;
        assert!(!ok && status == "offline");
        assert_eq!(message, "Ollama does not answer at the address you set.");
    }

    #[tokio::test]
    async fn an_unreachable_connection_does_not_show_its_address() {
        let e = get(Api::Chat, "http://127.0.0.1:9/v1", "custom-address").await.unwrap_err();
        assert_eq!(e, "Could not reach the AI service. Check its address and your internet.");
    }

    /// Windows voices are ready when Windows has at least one; it reads no key and goes nowhere.
    #[tokio::test]
    async fn windows_voices_are_counted() {
        let n = sc_voice::speak::Windows::voices().len();
        let (ok, status, msg) = test("windows-voices", &Fields::new()).await;
        assert_eq!(models("windows-voices", &Fields::new()).await.unwrap().len(), n + 1, "each voice can be chosen");
        assert_eq!((ok, status.as_str()), (n > 0, if n > 0 { "ready" } else { "offline" }), "{msg}");
    }

    #[tokio::test]
    async fn a_voice_key_is_tried_with_its_own_header() {
        use tokio::io::AsyncBufReadExt;
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}/v1/projects", l.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let (r, mut w) = s.split();
                let mut lines = tokio::io::BufReader::new(r).lines();
                let mut ok = false;
                while let Ok(Some(l)) = lines.next_line().await {
                    if l.is_empty() {
                        break;
                    }
                    ok |= l.eq_ignore_ascii_case("authorization: Token good");
                }
                let head = if ok { "200 OK" } else { "401 Unauthorized" };
                let _ = w
                    .write_all(format!("HTTP/1.1 {head}\r\nContent-Length: 2\r\nConnection: close\r\n\r\n{{}}").as_bytes())
                    .await;
            }
        });
        let (_, header, pre) = voice_probe("deepgram").unwrap();
        assert_eq!(key_works(&url, header, &format!("{pre}good")).await, Ok(("ready".into(), "Connection works.".into())));
        assert!(key_works(&url, header, &format!("{pre}bad")).await.unwrap_err().contains("refused"));
        // Every cloud voice in the catalog has a check; Windows voices are counted instead.
        for c in catalog().connectors.iter().filter(|c| c.kind == "voice") {
            assert_eq!(voice_probe(&c.id).is_some(), c.id != "windows-voices", "{}", c.id);
        }
    }

    #[test]
    fn too_little_room_says_both_numbers() {
        let dir = std::env::temp_dir().join(format!("sc-net-room-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let f = |u: &str, size| File { url: u.into(), sha256: String::new(), size };
        let d = Downloadable {
            id: "m".into(),
            role: String::new(),
            files: vec![f("http://x/a.bin", 3_000_000_000), f("http://x/v.tar.bz2", 1_000_000_000)],
            ollama: None,
        };
        // 3 GB + 1 GB + twice 1 GB to unpack.
        let e = room(&d, &dir, 500_000_000).unwrap_err();
        assert!(e.starts_with(NO_ROOM) && e.contains("6.0 GB") && e.contains("0.5 GB"), "{e}");
        assert!(room(&d, &dir, 6_000_000_000).is_ok());
        // A `.part` already there counts as done.
        std::fs::create_dir_all(dir.join("m")).unwrap();
        std::fs::File::create(dir.join("m").join("a.bin.part")).unwrap().set_len(2_000_000_000).unwrap();
        assert!(room(&d, &dir, 4_000_000_000).is_ok());
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn file_names_are_safe() {
        assert_eq!(file_name("https://x/a/ggml-tiny.bin?download=1"), "ggml-tiny.bin");
        assert_eq!(file_name("https://x/..%2f..%2fevil"), "..2f..2fevil");
    }

    #[tokio::test]
    async fn a_download_resumes_and_checks_its_sum() {
        use tokio::io::AsyncBufReadExt;
        let body: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        let sum: String = Sha256::digest(&body).iter().map(|b| format!("{b:02x}")).collect();
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let port = l.local_addr().unwrap().port();
        let served = body.clone();
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                let (r, mut w) = s.split();
                let mut lines = tokio::io::BufReader::new(r).lines();
                let mut from = 0usize;
                while let Ok(Some(l)) = lines.next_line().await {
                    if l.is_empty() {
                        break;
                    }
                    if let Some(v) = l.to_lowercase().strip_prefix("range: bytes=") {
                        from = v.trim_end_matches('-').parse().unwrap();
                    }
                }
                let part = served.get(from..).filter(|p| !p.is_empty()).unwrap_or_default();
                let head = match from {
                    0 => "200 OK",
                    f if f >= served.len() => "416 Range Not Satisfiable",
                    _ => "206 Partial Content",
                };
                let _ = w
                    .write_all(
                        format!("HTTP/1.1 {head}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n", part.len()).as_bytes(),
                    )
                    .await;
                let _ = w.write_all(part).await;
            }
        });
        let dir = std::env::temp_dir().join(format!("sc-app-dl-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("m")).unwrap();
        // Half of it is already there from an earlier, cut-off try.
        std::fs::write(dir.join("m").join("f.bin.part"), &body[..90_000]).unwrap();
        let d = Downloadable {
            role: String::new(),
            id: "m".into(),
            files: vec![File { url: format!("http://127.0.0.1:{port}/f.bin"), sha256: sum, size: body.len() as u64 }],
            ollama: None,
        };
        let stop = AtomicBool::new(false);
        let folder = download(&d, &dir, &stop, &|_, _| {}).await.unwrap();
        assert_eq!(std::fs::read(folder.join("f.bin")).unwrap(), body);
        // A whole .part file: the server answers 416, the file is checked and finished.
        std::fs::create_dir_all(dir.join("k")).unwrap();
        std::fs::write(dir.join("k").join("f.bin.part"), &body).unwrap();
        let whole = Downloadable { id: "k".into(), ..d.clone() };
        let folder = download(&whole, &dir, &stop, &|_, _| {}).await.unwrap();
        assert_eq!(std::fs::read(folder.join("f.bin")).unwrap(), body);
        // A wrong sum is refused and the broken file is removed.
        let bad = Downloadable {
            id: "n".into(),
            role: String::new(),
            files: vec![File { sha256: "0".repeat(64), ..d.files[0].clone() }],
            ollama: None,
        };
        assert!(download(&bad, &dir, &stop, &|_, _| {}).await.unwrap_err().contains("checksum"));
        assert!(!dir.join("n").join("f.bin").exists() && !dir.join("n").join("f.bin.part").exists());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A fake Ollama on 127.0.0.1:0. `answer("POST /api/pull", body)` gives the status and the
    /// body's pieces, sent apart; a piece "wait" holds the answer open.
    #[test]
    fn brain_sees_only_what_ollama_says_it_can() {
        let caps = |c: &[&str]| c.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(brain_sees("ollama:gpt-oss:20b", Some(&caps(&["completion", "tools", "thinking"]))), Ok(false));
        assert_eq!(brain_sees("ollama:qwen3.5:4b", Some(&caps(&["completion", "vision", "tools"]))), Ok(true));
        let e = brain_sees("ollama:gemma3:4b", Some(&caps(&["completion", "vision"]))).unwrap_err();
        assert!(e.starts_with("gemma3:4b cannot use tools"), "{e}");
        assert_eq!(brain_sees("deepseek:v3", None), Ok(false), "unknown: the catalog decides");
    }

    pub(crate) async fn fake_ollama(answer: fn(&str, &str) -> (u16, Vec<String>)) -> String {
        fake_server(0, answer).await
    }

    /// The same on a port of the caller's choice.
    pub(crate) async fn fake_server(port: u16, answer: fn(&str, &str) -> (u16, Vec<String>)) -> String {
        use tokio::io::AsyncBufReadExt;
        let l = tokio::net::TcpListener::bind(("127.0.0.1", port)).await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move {
            loop {
                let (mut s, _) = l.accept().await.unwrap();
                tokio::spawn(async move {
                    s.set_nodelay(true).unwrap();
                    let (r, mut w) = s.split();
                    let mut r = tokio::io::BufReader::new(r);
                    let (mut first, mut len) = (String::new(), 0);
                    r.read_line(&mut first).await.unwrap();
                    loop {
                        let mut h = String::new();
                        r.read_line(&mut h).await.unwrap();
                        if h.trim().is_empty() {
                            break;
                        }
                        if let Some(v) = h.to_lowercase().strip_prefix("content-length:") {
                            len = v.trim().parse().unwrap();
                        }
                    }
                    let mut body = vec![0; len];
                    r.read_exact(&mut body).await.unwrap();
                    let req = first.split_whitespace().take(2).collect::<Vec<_>>().join(" ");
                    let (code, pieces) = answer(&req, &String::from_utf8_lossy(&body));
                    let _ = w.write_all(format!("HTTP/1.1 {code} X\r\nConnection: close\r\n\r\n").as_bytes()).await;
                    for p in pieces {
                        if p == "wait" {
                            std::future::pending::<()>().await;
                        }
                        let _ = w.write_all(p.as_bytes()).await;
                        let _ = w.flush().await;
                        tokio::time::sleep(Duration::from_millis(40)).await;
                    }
                });
            }
        });
        base
    }

    fn ollama_answers(req: &str, body: &str) -> (u16, Vec<String>) {
        let model = serde_json::from_str::<Value>(body).ok().and_then(|v| v["model"].as_str().map(String::from));
        let lines = |l: &[&str]| l.iter().map(|s| s.to_string()).collect();
        match (req, model.as_deref()) {
            ("GET /api/tags", _) => (200, lines(&[r#"{"models":[{"name":"m:latest"},{"name":"big:7b"}]}"#])),
            ("POST /api/pull", Some(m)) if body.contains(r#""stream":true"#) => match m {
                "m" | "other" => (
                    200,
                    lines(&[
                        "{\"status\":\"pulling manifest\"}\n",
                        "{\"status\":\"pulling a\",\"digest\":\"sha256:a\",\"total\":100}\n{\"status\":\"pulling a\",\"digest\":\"sha256:a\",\"total\":100,\"comp",
                        "leted\":40}\n",
                        "{\"status\":\"pulling b\",\"digest\":\"sha256:b\",\"total\":50,\"completed\":50}\n",
                        "{\"status\":\"success\"}\n",
                    ]),
                ),
                "bad" => (
                    200,
                    lines(&["{\"status\":\"pulling manifest\"}\n", "{\"error\":\"pull model manifest: file does not exist\"}\n"]),
                ),
                "slow" => (200, lines(&["{\"status\":\"pulling manifest\"}\n", "wait"])),
                _ => (500, lines(&[r#"{"error":"unexpected"}"#])),
            },
            ("POST /api/show", Some("m")) => (200, lines(&[r#"{"capabilities":["completion","tools"]}"#])),
            ("POST /api/show", Some("old")) => (200, lines(&[r#"{"details":{}}"#])),
            ("DELETE /api/delete", Some("m")) => (200, vec![]),
            ("DELETE /api/delete", Some("gone")) => (404, lines(&[r#"{"error":"model 'gone' not found"}"#])),
            _ => (500, lines(&[r#"{"error":"disk full"}"#])),
        }
    }

    #[tokio::test]
    async fn ollama_pulls_with_summed_progress_and_is_ready_only_when_listed() {
        let base = fake_ollama(ollama_answers).await;
        let seen = std::sync::Mutex::new(vec![]);
        let stop = AtomicBool::new(false);
        ollama_pull(&base, "m", &stop, &|d, t| seen.lock().unwrap().push((d, t))).await.unwrap();
        assert_eq!(seen.lock().unwrap().last(), Some(&(90, 150)), "two layers summed, the split line read");
        let e = ollama_pull(&base, "other", &stop, &|_, _| {}).await.unwrap_err();
        assert!(e.contains("other"), "finished but not listed: {e}");
        let e = ollama_pull(&base, "bad", &stop, &|_, _| {}).await.unwrap_err();
        assert!(e.starts_with("Ollama ") && e.contains("file does not exist"), "{e}");
        assert_eq!(ollama_has(&base, "m").await, Ok(true), "no tag means :latest");
        assert_eq!(ollama_has(&base, "m:latest").await, Ok(true));
        assert_eq!(ollama_has(&base, "big").await, Ok(false));
        assert_eq!(ollama_has(&base, "big:7b").await, Ok(true));
        assert_eq!(ollama_caps(&base, "m").await, Some(vec!["completion".into(), "tools".into()]));
        assert_eq!(ollama_caps(&base, "old").await, None, "an older Ollama does not say");
        assert_eq!(ollama_caps(&base, "gone").await, None);
        assert_eq!(ollama_delete(&base, "m").await, Ok(()));
        assert_eq!(ollama_delete(&base, "gone").await, Ok(()), "already gone is fine");
        assert!(ollama_delete(&base, "x").await.unwrap_err().contains("disk full"));
    }

    #[tokio::test]
    async fn an_ollama_pull_stops_when_canceled() {
        let base = fake_ollama(ollama_answers).await;
        let stop = std::sync::Arc::new(AtomicBool::new(false));
        let s = stop.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_millis(300)).await;
            s.store(true, SeqCst);
        });
        let r = tokio::time::timeout(Duration::from_secs(5), ollama_pull(&base, "slow", &stop, &|_, _| {})).await;
        assert_eq!(r.expect("stops though Ollama is silent"), Err("Canceled.".to_string()));
    }

    #[tokio::test]
    async fn an_unreachable_ollama_is_named_plainly() {
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://{}", l.local_addr().unwrap());
        drop(l);
        let stop = AtomicBool::new(false);
        for e in [
            ollama_has(&base, "m").await.unwrap_err(),
            ollama_pull(&base, "m", &stop, &|_, _| {}).await.unwrap_err(),
            ollama_delete(&base, "m").await.unwrap_err(),
        ] {
            assert!(e.starts_with("Ollama is "), "{e}");
        }
        let mut f = BTreeMap::new();
        assert_eq!(ollama_base(&f), "http://localhost:11434");
        f.insert("ollama".to_string(), Fields::from([("server".to_string(), "http://127.0.0.1:11500".to_string())]));
        assert_eq!(ollama_base(&f), "http://127.0.0.1:11500");
    }
}
