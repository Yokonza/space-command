//! API providers: Anthropic Messages, OpenAI Responses, OpenAI-compatible chat, Ollama.

use crate::model::{
    Answer, CANCELLED, Call, Cancel, Collect, Model, Msg, OnCall, OnText, Part, Price, Request, Usage, http, stream_lines,
};
use async_trait::async_trait;
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Api {
    Anthropic,
    Responses,
    Chat,
    Ollama,
}

/// Known services: (name, api, base address, key name in Credential Manager).
pub const PRESETS: &[(&str, Api, &str, &str)] = &[
    ("anthropic", Api::Anthropic, "https://api.anthropic.com/v1", "anthropic"),
    ("openai", Api::Responses, "https://api.openai.com/v1", "openai"),
    ("gemini", Api::Chat, "https://generativelanguage.googleapis.com/v1beta/openai", "gemini"),
    ("deepseek", Api::Chat, "https://api.deepseek.com/v1", "deepseek"),
    ("qwen", Api::Chat, "https://dashscope-intl.aliyuncs.com/compatible-mode/v1", "qwen"),
    ("glm", Api::Chat, "https://api.z.ai/api/paas/v4", "glm"),
    ("kimi", Api::Chat, "https://api.moonshot.ai/v1", "kimi"),
    ("grok", Api::Chat, "https://api.x.ai/v1", "grok"),
    ("openrouter", Api::Chat, "https://openrouter.ai/api/v1", "openrouter"),
    ("groq", Api::Chat, "https://api.groq.com/openai/v1", "groq"),
    ("lmstudio", Api::Chat, "http://localhost:1234/v1", ""),
    ("llamacpp", Api::Chat, "http://localhost:8080/v1", ""),
    ("ollama", Api::Ollama, "http://localhost:11434", ""),
];

/// Highest standard text chat list prices, including long-context tiers (US dollars per million tokens: input, cached, output).
/// Checked 2026-12-18 against these official pages:
/// Anthropic: https://docs.anthropic.com/en/docs/about-claude/pricing
/// OpenAI: https://developers.openai.com/api/docs/pricing
/// Gemini: https://ai.google.dev/gemini-api/docs/pricing
/// DeepSeek: https://api-docs.deepseek.com/quick_start/pricing
/// Qwen: https://www.alibabacloud.com/help/en/model-studio/model-pricing and https://www.alibabacloud.com/help/en/model-studio/context-cache
/// GLM: https://docs.z.ai/guides/overview/pricing
/// Kimi: https://platform.moonshot.ai/docs/pricing/chat
/// Grok: https://docs.x.ai/developers/pricing
/// Groq: https://console.groq.com/docs/models and https://console.groq.com/docs/prompt-caching
/// Mistral: https://docs.mistral.ai/inference/pricing
/// OpenRouter: https://openrouter.ai/api/v1/models (the unknown-service fallback uses the highest of all rows).
/// Used when the chosen model's own price is unknown, so a limit errs toward stopping early, never toward zero.
pub const CEILINGS: &[(&str, f64, f64, f64)] = &[
    ("anthropic", 15.0, 1.5, 75.0),
    ("openai", 30.0, 2.0, 180.0),
    ("gemini", 4.0, 0.4, 20.0),
    ("deepseek", 1.32, 0.044, 3.96),
    ("qwen", 2.5, 0.5, 11.0),
    ("glm", 2.2, 0.45, 8.9),
    ("kimi", 4.0, 0.3, 20.0),
    ("grok", 4.0, 1.0, 12.0),
    ("groq", 0.8, 0.4, 4.0),
    ("mistral", 2.0, 0.14, 5.0),
];

/// The highest price `service` lists; an unknown service (any model on OpenRouter, a custom address) gets the highest of all.
pub fn ceiling(service: &str) -> Price {
    let row = |r: &(&str, f64, f64, f64)| Price { input: r.1, cached: r.2, output: r.3 };
    CEILINGS.iter().find(|r| r.0 == service).map(row).unwrap_or_else(|| {
        CEILINGS.iter().map(row).fold(Price::default(), |a, b| Price {
            input: a.input.max(b.input),
            cached: a.cached.max(b.cached),
            output: a.output.max(b.output),
        })
    })
}

pub struct Http {
    pub api: Api,
    pub base: String,
    pub model: String,
    key: Option<String>,
    pub price: Option<Price>,
    /// Anthropic and OpenAI reasoning effort, e.g. "low" for fast steps.
    pub effort: Option<String>,
    client: reqwest::Client,
    /// What the service counted for the last call that failed (review 9, #12).
    lost: std::sync::Mutex<Usage>,
    /// One load request per cold model: warm-up and the first request take turns (review 9, "cold loading twice").
    loading: tokio::sync::Mutex<()>,
    /// r33p2: whether a model on this PC is small, by the size its server told once (`know_size`) or its owner set.
    pub sized: std::sync::OnceLock<bool>,
    /// The server refused the small model's own fields (a strict OpenAI-style one): they are no longer sent.
    plain: std::sync::atomic::AtomicBool,
    /// r35p: the model's window in tokens, as its server told (0: not known); a request never asks for more.
    pub window: std::sync::atomic::AtomicUsize,
    window_asked: std::sync::atomic::AtomicBool,
}

/// Each count the service gave, the rest as the most the call could use. Unknown is never free. `told`: the finished
/// call reported its output count, so a counted call's zero output is confirmed zero (review 9b, #7; review 11, #10).
fn known(u: Usage, most: Usage, told: bool) -> Usage {
    let counted = u.input + u.cached > 0;
    Usage {
        input: if counted { u.input } else { most.input },
        cached: u.cached,
        output: if u.output > 0 || (told && counted) { u.output } else { most.output },
    }
}

impl Http {
    pub fn new(api: Api, base: &str, model: &str, key: Option<String>) -> Self {
        let base = base.trim_end_matches('/').to_string();
        let client = http(&base);
        Self {
            api,
            base,
            model: model.into(),
            key,
            price: None,
            effort: None,
            client,
            lost: Default::default(),
            loading: Default::default(),
            sized: Default::default(),
            plain: Default::default(),
            window: Default::default(),
            window_asked: Default::default(),
        }
    }

    fn post(&self, path: &str) -> reqwest::RequestBuilder {
        let rb = self.client.post(format!("{}{path}", self.base));
        self.auth(rb)
    }

    fn auth(&self, rb: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        let Some(key) = &self.key else { return rb };
        match self.api {
            Api::Anthropic => rb.header("x-api-key", key).header("anthropic-version", "2026-10-21"),
            _ => rb.bearer_auth(key),
        }
    }

    /// Usage the service did not report is unknown, never free: it is charged as the most the call could cost.
    fn finish(&self, req: &Request, c: Collect, calls: Vec<Call>, (usage, told): (Usage, bool), raw: Option<Value>) -> Answer {
        let cost = self.price.map(|p| p.cost(known(usage, req.most(), told)));
        Answer { text: c.text, calls, usage, cost, first_token: c.first, raw }
    }

    /// r36e: an answer the length limit cut. Words are kept and the cut is said; a cut action is never taken. A limit
    /// of 512 or less is ours: only the first words are read.
    fn whole(&self, req: &Request, cut: bool, mut a: Answer) -> Result<Answer, String> {
        if !cut || req.max_tokens <= 512 {
            return Ok(a);
        }
        if !a.calls.is_empty() || a.text.trim().is_empty() {
            self.settle(Err(CUT_ACTION.into()), a.usage)?;
        }
        a.text.push_str(CUT_WORDS);
        Ok(a)
    }

    /// Keeps what the service counted when a stream fails, for `failed_cost`.
    fn settle(&self, r: Result<(), String>, usage: Usage) -> Result<(), String> {
        if r.is_err() {
            *self.lost.lock().expect("lost") = usage;
        }
        r
    }
}

const CUT_ACTION: &str =
    "The AI reached the most it may write at once, so I did not use its unfinished step. Ask for it in parts.";
const CUT_WORDS: &str = "\n\n(This is the most the AI may write at once. Say \"go on\" for the rest.)";

fn data(line: &str) -> Option<Value> {
    let d = line.strip_prefix("data:")?.trim();
    serde_json::from_str(d).ok()
}

fn image_url(mime: &str, b64: &str) -> String {
    format!("data:{mime};base64,{b64}")
}

fn args_text(v: &Value) -> String {
    v.to_string()
}

/// Arguments arrive as JSON text; a broken piece becomes an error the planner reports back.
fn parse_args(s: &str) -> Value {
    if s.trim().is_empty() {
        return json!({});
    }
    serde_json::from_str(s).unwrap_or_else(|_| json!({ "_bad_json": s }))
}

#[async_trait]
impl Model for Http {
    fn name(&self) -> String {
        self.model.clone()
    }

    async fn warm(&self) {
        match self.api {
            // The same load the first request waits for, so a cold model gets one load request.
            Api::Ollama => drop(self.load(&Cancel::default(), &mut |_| {}).await),
            _ => drop(self.auth(self.client.get(format!("{}/models", self.base))).send().await),
        }
    }

    /// f28: Holo4's first load outlasted the first requests. A model Ollama has not loaded is loaded first.
    async fn load(&self, cancel: &Cancel, tell: OnText<'_>) -> Result<(), String> {
        if self.api != Api::Ollama {
            return Ok(());
        }
        let _turn = tokio::select! {
            t = self.loading.lock() => t,
            _ = cancel.wait() => return Err(CANCELLED.into()),
        };
        let ps = self.client.get(format!("{}/api/ps", self.base)).timeout(Duration::from_secs(3)).send();
        let ps = tokio::select! {
            r = ps => match r { Ok(r) => r.json::<Value>().await.ok(), Err(_) => None },
            _ = cancel.wait() => return Err(CANCELLED.into()),
        };
        // No list: the request itself will say what is wrong.
        let Some(ps) = ps else { return Ok(()) };
        let full = if self.model.contains(':') { self.model.clone() } else { format!("{}:latest", self.model) };
        if ps["models"].as_array().into_iter().flatten().any(|m| m["name"] == full.as_str() || m["model"] == full.as_str()) {
            return Ok(());
        }
        let why = format!("Loading {} for the first time, this can take a minute.", self.model);
        tell(&why);
        let load = async {
            let r = self
                .client
                .post(format!("{}/api/generate", self.base))
                .timeout(LOAD_LIMIT)
                .json(&json!({"model": self.model, "keep_alive": "30m", "stream": false, "options": {"num_ctx": OLLAMA_WINDOW}}))
                .send()
                .await?;
            let ok = r.status().is_success();
            r.bytes().await.map(|_| ok)
        };
        tokio::select! {
            r = load => match r {
                Ok(true) => Ok(()),
                Ok(false) => Err(format!("The local AI could not load {}.", self.model)),
                Err(e) if e.is_timeout() => Err(format!("{} did not load within 10 minutes, so I stopped.", self.model)),
                Err(e) => Err(format!("Could not reach the local AI: {e}")),
            },
            _ = cancel.wait() => Err(CANCELLED.into()),
        }
    }

    async fn ask(&self, req: &Request, on_text: OnText<'_>, cancel: &Cancel) -> Result<Answer, String> {
        self.ask_stream(req, on_text, &mut |_, _, _| {}, cancel).await
    }

    // Ollama sends each tool call whole, so it gets no early steps.
    async fn ask_stream(
        &self,
        req: &Request,
        on_text: OnText<'_>,
        on_call: OnCall<'_>,
        cancel: &Cancel,
    ) -> Result<Answer, String> {
        // r35p: never more than the model's window; a server that says the request was too long gets it once more,
        // shorter, within the size it named.
        // r36c: the person's own words are never cut; alone too long for a window the server told, they are said.
        let fitted = self.fitted(req);
        let req = fitted.as_ref().unwrap_or(req);
        if let Some(n) = self.known_window()
            && !req.fits(n)
        {
            return Err(crate::model::too_long_words(n));
        }
        let first = self.ask_once(req, &mut *on_text, &mut *on_call, cancel).await;
        match first.as_ref().err().filter(|e| e.starts_with("The AI said 4")).and_then(|e| crate::model::too_long(e)) {
            Some(n) => {
                self.window.store(n, std::sync::atomic::Ordering::Relaxed);
                let shorter = req.fit(n * 9 / 10);
                if !shorter.fits(n * 9 / 10) {
                    return Err(crate::model::too_long_words(n));
                }
                self.ask_once(&shorter, on_text, on_call, cancel).await
            }
            None => first,
        }
    }

    fn most(&self, req: &Request) -> f64 {
        self.price.map_or(0.0, |p| p.cost(req.most()))
    }

    /// A request the service refused or never got is not billed; any other failure keeps what was counted.
    fn failed_cost(&self, req: &Request, why: &str) -> f64 {
        let counted = std::mem::take(&mut *self.lost.lock().expect("lost"));
        if why.starts_with("The AI said ") || why.starts_with("Could not reach the AI") {
            return 0.0;
        }
        self.price.map_or(0.0, |p| p.cost(known(counted, req.most(), false)))
    }

    /// A model on this PC under about 10B parameters (r33p2): by the size its server told, else by its name.
    fn small(&self) -> bool {
        self.on_this_pc() && *self.sized.get().unwrap_or(&named_small(&self.model))
    }

    /// Asks the server once how big the model is; never waits more than 300 ms (r33p2).
    async fn know_size(&self) {
        use std::sync::atomic::Ordering::Relaxed;
        if !self.on_this_pc() {
            return;
        }
        // r35p: the model's window, asked once as its size is, at the same time.
        let limit = Duration::from_millis(300);
        let window = async {
            if !self.window_asked.swap(true, Relaxed)
                && let Ok(Some(n)) = tokio::time::timeout(limit, self.context()).await
            {
                self.window.store(n, Relaxed);
            }
        };
        let size = async {
            match self.sized.get() {
                Some(_) => None,
                None => Some(tokio::time::timeout(limit, self.size()).await),
            }
        };
        let (_, asked) = tokio::join!(window, size);
        let Some(asked) = asked else { return };
        // Asked once per model: no answer keeps the name's guess for good.
        let _ = self.sized.set(asked.ok().flatten().map_or(named_small(&self.model), |b| b < 10.0));
    }
}

impl Http {
    /// The model's window when its server told it, or the one we ask Ollama for. Claude, ChatGPT and unknown
    /// servers have none: they are simply asked.
    fn known_window(&self) -> Option<usize> {
        match self.window.load(std::sync::atomic::Ordering::Relaxed) {
            0 if self.api == Api::Ollama => Some(OLLAMA_WINDOW as usize),
            0 => None,
            n => Some(n),
        }
    }

    /// The request cut to the model's window, when one is known and it does not fit.
    fn fitted(&self, req: &Request) -> Option<Request> {
        let n = self.known_window()?;
        let r = req.fit(n);
        (r.msgs != req.msgs || r.tools != req.tools).then_some(r)
    }

    async fn ask_once(&self, req: &Request, on_text: OnText<'_>, on_call: OnCall<'_>, cancel: &Cancel) -> Result<Answer, String> {
        match self.api {
            Api::Anthropic => self.anthropic(req, on_text, on_call, cancel).await,
            Api::Responses => self.responses(req, on_text, on_call, cancel).await,
            Api::Chat => {
                let first = self.chat(req, &mut *on_text, &mut *on_call, cancel).await;
                match first {
                    // A strict server refuses top_k or chat_template_kwargs: the same request once more without them.
                    Err(e) if self.extras() && e.starts_with("The AI said 4") && refused_extras(&e) => {
                        self.plain.store(true, std::sync::atomic::Ordering::Relaxed);
                        self.chat(req, on_text, on_call, cancel).await
                    }
                    r => r,
                }
            }
            Api::Ollama => self.ollama(req, on_text, cancel).await,
        }
    }
}

impl Http {
    /// Whether a chat request carries the small model's own sampling fields.
    fn extras(&self) -> bool {
        self.small() && !self.plain.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn on_this_pc(&self) -> bool {
        self.api == Api::Ollama || self.base.contains("://localhost") || self.base.contains("://127.0.0.1")
    }

    /// r35p: the model's window in tokens: llama-server's `/props` (`n_ctx`), Ollama's `/api/show` (its
    /// `context_length`, at most the window we ask for).
    async fn context(&self) -> Option<usize> {
        if self.api == Api::Ollama {
            let v: Value = self
                .client
                .post(format!("{}/api/show", self.base))
                .json(&json!({"model": self.model}))
                .send()
                .await
                .ok()?
                .json()
                .await
                .ok()?;
            let own = v["model_info"].as_object()?.iter().find(|(k, _)| k.ends_with(".context_length"))?.1.as_u64()?;
            return Some((own as usize).min(OLLAMA_WINDOW as usize));
        }
        let root = self.base.trim_end_matches("/v1");
        let v: Value = self.auth(self.client.get(format!("{root}/props"))).send().await.ok()?.json().await.ok()?;
        let n = v["default_generation_settings"]["n_ctx"].as_u64().or_else(|| v["n_ctx"].as_u64())?;
        Some(n as usize)
    }

    /// Billions of parameters, as Ollama's `/api/show` or llama-server's `/v1/models` gives them.
    async fn size(&self) -> Option<f64> {
        if self.api == Api::Ollama {
            let v: Value = self
                .client
                .post(format!("{}/api/show", self.base))
                .json(&json!({"model": self.model}))
                .send()
                .await
                .ok()?
                .json()
                .await
                .ok()?;
            return billions(v["details"]["parameter_size"].as_str()?);
        }
        let v: Value = self.auth(self.client.get(format!("{}/models", self.base))).send().await.ok()?.json().await.ok()?;
        v["data"].as_array()?.iter().find_map(|m| m["meta"]["n_params"].as_f64()).map(|n| n / 1e9)
    }
}

/// A refusal that names the small model's own fields.
fn refused_extras(e: &str) -> bool {
    ["top_k", "chat_template_kwargs", "enable_thinking"].iter().any(|k| e.contains(k))
}

/// Ollama's parameter size ("4.0B", "135M", "1T" for a cloud model) in billions; None for a unit it does not know.
fn billions(p: &str) -> Option<f64> {
    let p = p.trim().to_uppercase();
    let (n, unit) = p.split_at(p.len().checked_sub(1)?);
    let per = match unit {
        "K" => 1e-6,
        "M" => 1e-3,
        "B" => 1.0,
        "T" => 1e3,
        _ => return None,
    };
    n.parse::<f64>().ok().map(|n| n * per)
}

/// A name that says its size: "qwen3.5:4b", "Qwen3-8B-Q4_K_M", "gemma3:2b" are small, "qwen3:32b" and "local" not.
fn named_small(name: &str) -> bool {
    name.to_lowercase()
        .split(|c: char| !c.is_ascii_alphanumeric() && c != '.')
        .filter_map(|w| w.strip_suffix('b')?.parse::<f64>().ok())
        .any(|b| b < 10.0)
}

// ---------- Anthropic Messages ----------

impl Http {
    pub(crate) fn anthropic_body(&self, req: &Request) -> Value {
        let mut msgs: Vec<Value> = Vec::new();
        for m in &req.msgs {
            let (role, content) = match m {
                Msg::User(parts) => (
                    "user",
                    parts
                        .iter()
                        .map(|p| match p {
                            Part::Text(t) => json!({"type": "text", "text": t}),
                            Part::Image { mime, data } => {
                                json!({"type": "image", "source": {"type": "base64", "media_type": mime, "data": data}})
                            }
                        })
                        .collect::<Vec<_>>(),
                ),
                Msg::Assistant { raw: Some(Value::Array(raw)), .. } => ("assistant", raw.clone()),
                Msg::Assistant { text, calls, .. } => {
                    let mut c: Vec<Value> = Vec::new();
                    if !text.is_empty() {
                        c.push(json!({"type": "text", "text": text}));
                    }
                    c.extend(calls.iter().map(|k| json!({"type": "tool_use", "id": k.id, "name": k.name, "input": k.args})));
                    ("assistant", c)
                }
                Msg::Results(r) => {
                    ("user", r.iter().map(|(id, t)| json!({"type": "tool_result", "tool_use_id": id, "content": t})).collect())
                }
            };
            // Tool results and new words in a row form one user turn.
            match msgs.last_mut() {
                Some(last) if last["role"] == role => last["content"].as_array_mut().expect("array").extend(content),
                _ => msgs.push(json!({"role": role, "content": content})),
            }
        }
        let tools: Vec<Value> = req
            .tools
            .iter()
            .map(|t| json!({"name": t.name, "description": t.about, "input_schema": t.schema, "eager_input_streaming": true}))
            .collect();
        let mut body = json!({
            "model": self.model,
            "max_tokens": req.max_tokens,
            "stream": true,
            "system": [{"type": "text", "text": req.system, "cache_control": {"type": "ephemeral"}}],
            "messages": msgs,
            "cache_control": {"type": "ephemeral"},
        });
        if !tools.is_empty() {
            body["tools"] = json!(tools);
        }
        if let Some(e) = &self.effort {
            body["output_config"] = json!({"effort": e});
        }
        body
    }

    async fn anthropic(
        &self,
        req: &Request,
        on_text: OnText<'_>,
        on_call: OnCall<'_>,
        cancel: &Cancel,
    ) -> Result<Answer, String> {
        let mut body = self.anthropic_body(req);
        let mut rb = self.post("/messages");
        // A refusal on the newest models is retried by the service on a fallback model.
        if ["claude-opus-5", "claude-fable-5", "claude-sonnet-5-5"].iter().any(|p| self.model.starts_with(p)) {
            rb = rb.header("anthropic-beta", "server-side-fallback-2026-07-01");
            body["fallbacks"] = json!("default");
        }
        let mut c = Collect::new(on_text);
        let mut blocks: Vec<Value> = Vec::new();
        let mut partial: BTreeMap<usize, String> = BTreeMap::new();
        let (mut usage, mut told) = (Usage::default(), false);
        let mut stop = String::new();
        let streamed = stream_lines(rb, &body, cancel, |line| {
            let Some(ev) = data(line) else { return Ok(true) };
            let i = ev["index"].as_u64().unwrap_or(0) as usize;
            match ev["type"].as_str().unwrap_or("") {
                "message_start" => {
                    let u = &ev["message"]["usage"];
                    usage.input =
                        u["input_tokens"].as_u64().unwrap_or(0) + u["cache_creation_input_tokens"].as_u64().unwrap_or(0);
                    usage.cached = u["cache_read_input_tokens"].as_u64().unwrap_or(0);
                }
                "content_block_start" => {
                    if blocks.len() <= i {
                        blocks.resize(i + 1, Value::Null);
                    }
                    blocks[i] = ev["content_block"].clone();
                    if blocks[i]["type"] == "tool_use" {
                        on_call(i, blocks[i]["name"].as_str().unwrap_or(""), "");
                    }
                }
                "content_block_delta" => {
                    let d = &ev["delta"];
                    let b = blocks.get_mut(i).ok_or("The AI sent a broken reply.")?;
                    match d["type"].as_str().unwrap_or("") {
                        "text_delta" => {
                            let t = d["text"].as_str().unwrap_or("");
                            c.text(t);
                            let old = b["text"].as_str().unwrap_or("").to_string();
                            b["text"] = json!(old + t);
                        }
                        "input_json_delta" => {
                            let p = partial.entry(i).or_default();
                            p.push_str(d["partial_json"].as_str().unwrap_or(""));
                            on_call(i, b["name"].as_str().unwrap_or(""), p);
                        }
                        "thinking_delta" => {
                            let old = b["thinking"].as_str().unwrap_or("").to_string();
                            b["thinking"] = json!(old + d["thinking"].as_str().unwrap_or(""));
                        }
                        "signature_delta" => b["signature"] = d["signature"].clone(),
                        _ => {}
                    }
                }
                "content_block_stop" => {
                    if let (Some(p), Some(b)) = (partial.remove(&i), blocks.get_mut(i)) {
                        b["input"] = parse_args(&p);
                    }
                }
                "message_delta" => {
                    if let Some(o) = ev["usage"]["output_tokens"].as_u64() {
                        (usage.output, told) = (o, true);
                    }
                    stop = ev["delta"]["stop_reason"].as_str().unwrap_or("").to_string();
                }
                "message_stop" => return Ok(false),
                "error" => return Err(format!("The AI failed: {}", ev["error"]["message"].as_str().unwrap_or("unknown error"))),
                _ => {}
            }
            Ok(true)
        });
        self.settle(streamed.await, usage)?;
        if stop == "refusal" {
            return self.settle(Err("The AI declined this request.".into()), usage).map(|_| Answer::default());
        }
        let calls = blocks
            .iter()
            .filter(|b| b["type"] == "tool_use")
            .map(|b| Call {
                id: b["id"].as_str().unwrap_or("").into(),
                name: b["name"].as_str().unwrap_or("").into(),
                args: b["input"].clone(),
            })
            .collect();
        blocks.retain(|b| !b.is_null());
        self.whole(req, stop == "max_tokens", self.finish(req, c, calls, (usage, told), Some(Value::Array(blocks))))
    }
}

// ---------- OpenAI Responses ----------

impl Http {
    pub(crate) fn responses_body(&self, req: &Request) -> Value {
        let mut input: Vec<Value> = Vec::new();
        for m in &req.msgs {
            match m {
                Msg::User(parts) => input.push(json!({"role": "user", "content": parts.iter().map(|p| match p {
                    Part::Text(t) => json!({"type": "input_text", "text": t}),
                    Part::Image { mime, data } => json!({"type": "input_image", "image_url": image_url(mime, data)}),
                }).collect::<Vec<_>>()})),
                Msg::Assistant { raw: Some(Value::Array(items)), .. } => input.extend(items.iter().cloned()),
                Msg::Assistant { text, calls, .. } => {
                    if !text.is_empty() {
                        input.push(json!({"role": "assistant", "content": [{"type": "output_text", "text": text}]}));
                    }
                    input.extend(calls.iter().map(
                        |k| json!({"type": "function_call", "call_id": k.id, "name": k.name, "arguments": args_text(&k.args)}),
                    ));
                }
                Msg::Results(r) => {
                    input.extend(r.iter().map(|(id, t)| json!({"type": "function_call_output", "call_id": id, "output": t})))
                }
            }
        }
        let mut body = json!({
            "model": self.model,
            "instructions": req.system,
            "input": input,
            "stream": true,
            "store": false,
            "include": ["reasoning.encrypted_content"],
            "max_output_tokens": req.max_tokens,
        });
        if !req.tools.is_empty() {
            body["tools"] = json!(
                req.tools
                    .iter()
                    .map(|t| json!({"type": "function", "name": t.name, "description": t.about, "parameters": t.schema}))
                    .collect::<Vec<_>>()
            );
        }
        if let Some(e) = &self.effort {
            body["reasoning"] = json!({"effort": e});
        }
        body
    }

    async fn responses(
        &self,
        req: &Request,
        on_text: OnText<'_>,
        on_call: OnCall<'_>,
        cancel: &Cancel,
    ) -> Result<Answer, String> {
        let body = self.responses_body(req);
        let mut c = Collect::new(on_text);
        let mut items: Vec<Value> = Vec::new();
        let mut open: BTreeMap<usize, (String, String)> = BTreeMap::new();
        let (mut usage, mut told, mut cut) = (Usage::default(), false, false);
        let streamed = stream_lines(self.post("/responses"), &body, cancel, |line| {
            let Some(ev) = data(line) else { return Ok(true) };
            match ev["type"].as_str().unwrap_or("") {
                "response.output_text.delta" => c.text(ev["delta"].as_str().unwrap_or("")),
                "response.output_item.added" => {
                    let i = ev["output_index"].as_u64().unwrap_or(0) as usize;
                    if ev["item"]["type"] == "function_call" {
                        let name = ev["item"]["name"].as_str().unwrap_or("").to_string();
                        on_call(i, &name, "");
                        open.insert(i, (name, String::new()));
                    }
                }
                "response.function_call_arguments.delta" => {
                    let i = ev["output_index"].as_u64().unwrap_or(0) as usize;
                    if let Some((name, args)) = open.get_mut(&i) {
                        args.push_str(ev["delta"].as_str().unwrap_or(""));
                        on_call(i, name, args);
                    }
                }
                "response.output_item.done" => items.push(ev["item"].clone()),
                kind @ ("response.completed" | "response.incomplete") => {
                    let why = ev["response"]["incomplete_details"]["reason"].as_str().unwrap_or("unknown reason");
                    cut = kind == "response.incomplete";
                    if cut && why != "max_output_tokens" {
                        return Err(format!("The answer was not finished: {why}."));
                    }
                    let u = &ev["response"]["usage"];
                    let cached = u["input_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0);
                    usage = Usage {
                        input: u["input_tokens"].as_u64().unwrap_or(0).saturating_sub(cached),
                        cached,
                        output: u["output_tokens"].as_u64().unwrap_or(0),
                    };
                    told = u["output_tokens"].is_u64();
                    return Ok(false);
                }
                "response.failed" | "error" => {
                    let e = if ev["error"].is_object() { &ev["error"] } else { &ev["response"]["error"] };
                    return Err(format!("The AI failed: {}", e["message"].as_str().unwrap_or("unknown error")));
                }
                _ => {}
            }
            Ok(true)
        });
        self.settle(streamed.await, usage)?;
        let calls = items
            .iter()
            .filter(|i| i["type"] == "function_call")
            .map(|i| Call {
                id: i["call_id"].as_str().unwrap_or("").into(),
                name: i["name"].as_str().unwrap_or("").into(),
                args: parse_args(i["arguments"].as_str().unwrap_or("")),
            })
            .collect();
        self.whole(req, cut, self.finish(req, c, calls, (usage, told), Some(Value::Array(items))))
    }
}

// ---------- OpenAI-compatible chat ----------

impl Http {
    pub(crate) fn chat_body(&self, req: &Request) -> Value {
        let mut msgs = vec![json!({"role": "system", "content": req.system})];
        for m in &req.msgs {
            match m {
                // Plain text stays a string: some local servers accept nothing else.
                Msg::User(parts) if parts.iter().all(|p| matches!(p, Part::Text(_))) => {
                    let t: Vec<&str> = parts.iter().map(|p| if let Part::Text(t) = p { t.as_str() } else { "" }).collect();
                    msgs.push(json!({"role": "user", "content": t.join("\n")}));
                }
                Msg::User(parts) => msgs.push(json!({"role": "user", "content": parts.iter().map(|p| match p {
                    Part::Text(t) => json!({"type": "text", "text": t}),
                    Part::Image { mime, data } => json!({"type": "image_url", "image_url": {"url": image_url(mime, data)}}),
                }).collect::<Vec<_>>()})),
                Msg::Assistant { text, calls, .. } => {
                    let mut a = json!({"role": "assistant", "content": text});
                    if !calls.is_empty() {
                        a["tool_calls"] = json!(calls.iter().map(|k| json!({"id": k.id, "type": "function", "function": {"name": k.name, "arguments": args_text(&k.args)}})).collect::<Vec<_>>());
                    }
                    msgs.push(a);
                }
                Msg::Results(r) => msgs.extend(r.iter().map(|(id, t)| json!({"role": "tool", "tool_call_id": id, "content": t}))),
            }
        }
        let mut body = json!({
            "model": self.model,
            "messages": msgs,
            "stream": true,
            "stream_options": {"include_usage": true},
            "max_tokens": req.max_tokens,
        });
        if !req.tools.is_empty() {
            body["tools"] = json!(req.tools.iter().map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.about, "parameters": t.schema}})).collect::<Vec<_>>());
        }
        if let Some(f) = &req.format {
            body["response_format"] =
                json!({"type": "json_schema", "json_schema": {"name": "answer", "strict": true, "schema": f}});
        }
        // r33p: a small local model gets fixed sampling (measured on exam 4); cloud models keep their own.
        if self.extras() {
            for (k, v) in SMALL_SAMPLING {
                body[k] = json!(v);
            }
            // A short answer never thinks, as with Ollama below (r33p2: the sorting word had no room for it).
            if req.max_tokens <= 512 {
                body["chat_template_kwargs"] = json!({"enable_thinking": false});
            }
        }
        body
    }

    async fn chat(&self, req: &Request, on_text: OnText<'_>, on_call: OnCall<'_>, cancel: &Cancel) -> Result<Answer, String> {
        let body = self.chat_body(req);
        let mut c = Collect::new(on_text);
        let mut parts: BTreeMap<u64, (String, String, String)> = BTreeMap::new();
        let (mut usage, mut told, mut cut) = (Usage::default(), false, false);
        let streamed = stream_lines(self.post("/chat/completions"), &body, cancel, |line| {
            if line.trim() == "data: [DONE]" {
                return Ok(false);
            }
            let Some(ev) = data(line) else { return Ok(true) };
            if let Some(e) = ev["error"]["message"].as_str() {
                return Err(format!("The AI failed: {e}"));
            }
            cut |= ev["choices"][0]["finish_reason"] == "length";
            let d = &ev["choices"][0]["delta"];
            c.text(d["content"].as_str().unwrap_or(""));
            for t in d["tool_calls"].as_array().into_iter().flatten() {
                let p = parts.entry(t["index"].as_u64().unwrap_or(0)).or_default();
                if let Some(id) = t["id"].as_str() {
                    p.0 = id.into();
                }
                p.1.push_str(t["function"]["name"].as_str().unwrap_or(""));
                p.2.push_str(t["function"]["arguments"].as_str().unwrap_or(""));
                on_call(t["index"].as_u64().unwrap_or(0) as usize, &p.1, &p.2);
            }
            let u = &ev["usage"];
            if u.is_object() {
                let cached = u["prompt_tokens_details"]["cached_tokens"].as_u64().unwrap_or(0);
                usage = Usage {
                    input: u["prompt_tokens"].as_u64().unwrap_or(0).saturating_sub(cached),
                    cached,
                    output: u["completion_tokens"].as_u64().unwrap_or(0),
                };
                told = u["completion_tokens"].is_u64();
            }
            Ok(true)
        });
        self.settle(streamed.await, usage)?;
        let calls = parts
            .into_iter()
            .map(|(i, (id, name, args))| Call {
                id: if id.is_empty() { format!("call_{i}") } else { id },
                name,
                args: parse_args(&args),
            })
            .collect();
        self.whole(req, cut, self.finish(req, c, calls, (usage, told), None))
    }
}

// ---------- Ollama ----------

/// Ollama's own default is 4096 and it drops the oldest messages without saying so. Every call must
/// use the same size: a different one makes Ollama load the whole model again.
const OLLAMA_WINDOW: u32 = 16384;
/// Sampling for a small local model: greedy. On exam 4 (r33p) it beat Qwen's own values (0.7 / 0.8 / 20): 213 right and
/// 12 wrong of 243, against 202 to 208 right and 19 to 20 wrong.
const SMALL_SAMPLING: [(&str, f64); 2] = [("temperature", 0.0), ("top_k", 1.0)];
/// A cold model may take minutes to load from disk (Holo4: 21 GB).
const LOAD_LIMIT: Duration = Duration::from_secs(600);

impl Http {
    pub(crate) fn ollama_body(&self, req: &Request) -> Value {
        let mut msgs = vec![json!({"role": "system", "content": req.system})];
        let mut names: BTreeMap<String, String> = BTreeMap::new();
        for m in &req.msgs {
            match m {
                Msg::User(parts) => {
                    let text: Vec<&str> =
                        parts.iter().filter_map(|p| if let Part::Text(t) = p { Some(t.as_str()) } else { None }).collect();
                    let images: Vec<&str> = parts
                        .iter()
                        .filter_map(|p| if let Part::Image { data, .. } = p { Some(data.as_str()) } else { None })
                        .collect();
                    let mut u = json!({"role": "user", "content": text.join("\n")});
                    if !images.is_empty() {
                        u["images"] = json!(images);
                    }
                    msgs.push(u);
                }
                Msg::Assistant { text, calls, .. } => {
                    names.extend(calls.iter().map(|k| (k.id.clone(), k.name.clone())));
                    let mut a = json!({"role": "assistant", "content": text});
                    if !calls.is_empty() {
                        a["tool_calls"] = json!(
                            calls.iter().map(|k| json!({"function": {"name": k.name, "arguments": k.args}})).collect::<Vec<_>>()
                        );
                    }
                    msgs.push(a);
                }
                Msg::Results(r) => msgs.extend(r.iter().map(
                    |(id, t)| json!({"role": "tool", "content": t, "tool_name": names.get(id).cloned().unwrap_or_default()}),
                )),
            }
        }
        let mut body = json!({
            "model": self.model,
            "messages": msgs,
            "stream": true,
            "keep_alive": "30m",
            "options": {"num_predict": req.max_tokens, "num_ctx": OLLAMA_WINDOW},
            // A short answer (one tool call, r33a) never thinks.
            "think": self.effort.is_some() && req.max_tokens > 512,
        });
        // r40a: a small model's own defaults in Ollama (qwen3.5: temperature 1, presence penalty 1.5) make it skip a step
        // that repeats a word of the one before, so a list of steps loses parts.
        if self.small() {
            for (k, v) in SMALL_SAMPLING.into_iter().chain([("presence_penalty", 0.0)]) {
                body["options"][k] = json!(v);
            }
        }
        if let Some(f) = &req.format {
            body["format"] = f.clone();
        }
        if !req.tools.is_empty() {
            body["tools"] = json!(req.tools.iter().map(|t| json!({"type": "function", "function": {"name": t.name, "description": t.about, "parameters": t.schema}})).collect::<Vec<_>>());
        }
        body
    }

    /// Ollama answers 500 when a small model wrote a broken tool call. The next try is usually fine.
    async fn ollama(&self, req: &Request, on_text: OnText<'_>, cancel: &Cancel) -> Result<Answer, String> {
        match self.ollama_once(req, on_text, cancel).await {
            Err(e) if broken_call(&e) => match self.ollama_once(req, on_text, cancel).await {
                Err(e) if broken_call(&e) => {
                    Err("The local AI could not write a correct step twice in a row. A larger model does this better.".into())
                }
                other => other,
            },
            other => other,
        }
    }

    async fn ollama_once(&self, req: &Request, on_text: OnText<'_>, cancel: &Cancel) -> Result<Answer, String> {
        let body = self.ollama_body(req);
        let mut c = Collect::new(on_text);
        let mut calls = Vec::new();
        let (mut usage, mut told, mut cut) = (Usage::default(), false, false);
        let rb = self.client.post(format!("{}/api/chat", self.base));
        let streamed = stream_lines(rb, &body, cancel, |line| {
            let Ok(ev) = serde_json::from_str::<Value>(line) else { return Ok(true) };
            if let Some(e) = ev["error"].as_str() {
                return Err(format!("Ollama failed: {e}"));
            }
            c.text(ev["message"]["content"].as_str().unwrap_or(""));
            for t in ev["message"]["tool_calls"].as_array().into_iter().flatten() {
                let name = t["function"]["name"].as_str().unwrap_or("").to_string();
                let args = match &t["function"]["arguments"] {
                    Value::String(s) => parse_args(s),
                    v => v.clone(),
                };
                calls.push(Call { id: format!("call_{}_{name}", calls.len()), name, args });
            }
            if ev["done"] == true {
                cut = ev["done_reason"] == "length";
                usage = Usage {
                    input: ev["prompt_eval_count"].as_u64().unwrap_or(0),
                    cached: 0,
                    output: ev["eval_count"].as_u64().unwrap_or(0),
                };
                told = ev["eval_count"].is_u64();
                return Ok(false);
            }
            Ok(true)
        });
        self.settle(streamed.await, usage)?;
        self.whole(req, cut, self.finish(req, c, calls, (usage, told), None))
    }
}

/// A tool call the model wrote wrong, as Ollama says it: asked once more.
fn broken_call(e: &str) -> bool {
    let low = e.to_lowercase();
    e.starts_with("The AI said 500")
        || e.starts_with("Ollama failed:")
            && ["syntax error", "tool call", "parsing", "unexpected eof"].iter().any(|w| low.contains(w))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Review 9b, #7: a call the service counted with no output costs no output; an uncounted one costs the most.
    #[test]
    fn confirmed_zero_output_is_zero() {
        let most = Usage { input: 1000, cached: 0, output: 4000 };
        let u = Usage { input: 100, cached: 0, output: 0 };
        assert_eq!(known(u, most, true).output, 0);
        assert_eq!(known(u, most, false).output, 4000);
        assert_eq!(known(Usage::default(), most, true), most);
    }

    /// r33y (r33f order 31): one broken tool call is asked again, whichever way Ollama says it; other failures are not.
    #[test]
    fn a_broken_tool_call_is_asked_again() {
        assert!(broken_call("The AI said 500: error parsing tool call"));
        assert!(broken_call("Ollama failed: XML syntax error on line 1: unexpected EOF"));
        assert!(broken_call("Ollama failed: error parsing tool call: raw='{\"name\"'"));
        assert!(!broken_call("Ollama failed: model 'qwen9' not found"));
        assert!(!broken_call("Could not reach the AI"));
    }

    /// r33p2: a local server is small only for a model under about 10B; unknown size goes by the name.
    #[test]
    fn a_big_local_model_is_not_small() {
        let local = |api, name: &str| Http::new(api, "http://127.0.0.1:11434", name, None).small();
        assert!(!local(Api::Ollama, "qwen3:32b") && !local(Api::Chat, "gpt-oss-120b") && !local(Api::Chat, "local"));
        assert!(local(Api::Ollama, "qwen3.5:4b") && local(Api::Chat, "Qwen3-8B-Q4_K_M") && local(Api::Ollama, "gemma3:2b"));
        assert!(!Http::new(Api::Chat, "https://api.example.com/v1", "tiny-4b", None).small(), "not on this PC");
    }

    /// r33p2: the size the server tells wins over the name, is asked once, and a silent server costs at most 300 ms.
    #[tokio::test]
    async fn the_server_tells_the_size_once() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let serve = |body: Option<&'static str>| async move {
            let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
            let port = l.local_addr().unwrap().port();
            let asked = std::sync::Arc::new(std::sync::atomic::AtomicUsize::new(0));
            let a = asked.clone();
            tokio::spawn(async move {
                while let Ok((mut c, _)) = l.accept().await {
                    a.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    let mut buf = [0u8; 4096];
                    let _ = c.read(&mut buf).await;
                    match body {
                        Some(b) => {
                            let r = format!(
                                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\n\r\n{b}",
                                b.len()
                            );
                            let _ = c.write_all(r.as_bytes()).await;
                        }
                        None => tokio::time::sleep(Duration::from_secs(5)).await,
                    }
                }
            });
            (format!("http://127.0.0.1:{port}"), asked)
        };
        let (base, asked) = serve(Some(r#"{"data":[{"id":"x","meta":{"n_params":32000000000}}]}"#)).await;
        let h = Http::new(Api::Chat, &format!("{base}/v1"), "renamed-4b", None);
        h.know_size().await;
        h.know_size().await;
        assert!(!h.small(), "32B by the server, whatever the name");
        // Once each: the window (`/props`) and the size (`/models`).
        assert_eq!(asked.load(std::sync::atomic::Ordering::SeqCst), 2, "asked once");
        let (base, _) = serve(None).await;
        let h = Http::new(Api::Ollama, &base, "qwen3.5:4b", None);
        let t = std::time::Instant::now();
        h.know_size().await;
        assert!(t.elapsed() < Duration::from_millis(600) && h.small(), "{:?}", t.elapsed());
    }

    /// r33p: only a small local model gets fixed sampling; a cloud body is as it was.
    #[test]
    fn only_a_local_model_gets_fixed_sampling() {
        let req = Request { system: "s".into(), tools: vec![], msgs: vec![], max_tokens: 9, format: None };
        let local = Http::new(Api::Chat, "http://127.0.0.1:8080/v1", "qwen3.5-4b", None).chat_body(&req);
        let cloud = Http::new(Api::Chat, "https://api.example.com/v1", "m", None).chat_body(&req);
        assert_eq!(local["temperature"], json!(0.0));
        assert_eq!(local["chat_template_kwargs"]["enable_thinking"], json!(false), "a short answer never thinks");
        assert!(cloud.get("temperature").is_none() && cloud.get("top_k").is_none());
        let ollama = |m: &str| Http::new(Api::Ollama, "http://127.0.0.1:11434", m, None).ollama_body(&req)["options"].clone();
        let small = ollama("qwen3.5:4b");
        assert_eq!((&small["temperature"], &small["presence_penalty"]), (&json!(0.0), &json!(0.0)));
        assert!(ollama("qwen3.5:122b").get("temperature").is_none());
    }

    /// A cloud model behind a local Ollama tells its size in trillions: it is not small.
    #[test]
    fn a_trillion_is_not_small() {
        assert_eq!(billions("1T"), Some(1000.0));
        assert_eq!(billions("4.0B"), Some(4.0));
        assert_eq!(billions("135M"), Some(0.135));
        assert_eq!(billions("big"), None);
    }

    /// A strict server that refuses top_k gets the request again without the small model's fields, and the order runs.
    #[tokio::test]
    async fn a_strict_server_still_answers() {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}/v1", l.local_addr().unwrap().port());
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                // The whole request: headers, then the body their length names.
                let (mut got, mut buf) = (String::new(), [0u8; 8192]);
                loop {
                    let n = c.read(&mut buf).await.unwrap_or(0);
                    got.push_str(&String::from_utf8_lossy(&buf[..n]));
                    let whole = got.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let head = head.to_lowercase();
                        let len = head.split("content-length:").nth(1).and_then(|v| v.lines().next());
                        body.len() >= len.and_then(|v| v.trim().parse().ok()).unwrap_or(0)
                    });
                    if n == 0 || whole {
                        break;
                    }
                }
                let r = if got.contains("top_k") || got.contains("chat_template_kwargs") {
                    let b = r#"{"error":{"message":"Unrecognized request argument supplied: top_k"}}"#;
                    format!(
                        "HTTP/1.1 400 Bad Request\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{b}",
                        b.len()
                    )
                } else {
                    let b = "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n";
                    format!(
                        "HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{b}",
                        b.len()
                    )
                };
                let _ = c.write_all(r.as_bytes()).await;
            }
        });
        let h = Http::new(Api::Chat, &base, "gemma-3-4b-it", None);
        let req = Request { system: "s".into(), tools: vec![], msgs: vec![], max_tokens: 4, format: None };
        let a = h.ask(&req, &mut |_| {}, &Cancel::default()).await;
        assert_eq!(a.map(|a| a.text), Ok("ok".to_string()));
        assert!(h.chat_body(&req).get("top_k").is_none(), "not sent again");
    }

    /// r35p: a request longer than the model's window: llama-server's 400 names the window, the request goes once
    /// more, shorter (the screen text cut first); a window the server told before is never passed at all.
    #[tokio::test]
    async fn a_request_too_long_for_the_model_is_cut_and_tried_once_more() {
        use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let base = format!("http://127.0.0.1:{}/v1", l.local_addr().unwrap().port());
        let refused = std::sync::Arc::new(AtomicUsize::new(0));
        let r2 = refused.clone();
        tokio::spawn(async move {
            while let Ok((mut c, _)) = l.accept().await {
                let (mut got, mut buf) = (String::new(), [0u8; 65536]);
                loop {
                    let n = c.read(&mut buf).await.unwrap_or(0);
                    got.push_str(&String::from_utf8_lossy(&buf[..n]));
                    let whole = got.split_once("\r\n\r\n").is_some_and(|(head, body)| {
                        let head = head.to_lowercase();
                        let len = head.split("content-length:").nth(1).and_then(|v| v.lines().next());
                        body.len() >= len.and_then(|v| v.trim().parse().ok()).unwrap_or(0)
                    });
                    if n == 0 || whole {
                        break;
                    }
                }
                let (status, kind, b) = if got.starts_with("GET /props") {
                    ("200 OK", "application/json", r#"{"default_generation_settings":{"n_ctx":4096}}"#.to_string())
                } else if got.len() > 25_000 {
                    r2.fetch_add(1, SeqCst);
                    let m = r#"{"error":{"code":400,"message":"request (8256 tokens) exceeds the available context size (8192 tokens), try increasing it","type":"exceed_context_size_error"}}"#;
                    ("400 Bad Request", "application/json", m.to_string())
                } else {
                    (
                        "200 OK",
                        "text/event-stream",
                        "data: {\"choices\":[{\"delta\":{\"content\":\"ok\"}}]}\n\ndata: [DONE]\n\n".into(),
                    )
                };
                let r = format!(
                    "HTTP/1.1 {status}\r\ncontent-type: {kind}\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{b}",
                    b.len()
                );
                let _ = c.write_all(r.as_bytes()).await;
            }
        });
        let screen = format!("open the second link\n<screen>{}</screen>", "Link: a page title here\n".repeat(1800));
        let req = Request {
            system: "s".into(),
            tools: vec![],
            msgs: vec![Msg::User(vec![Part::Text(screen)])],
            max_tokens: 200,
            format: None,
        };
        let h = Http::new(Api::Chat, &base, "remote-model", None);
        let a = h.ask(&req, &mut |_| {}, &Cancel::default()).await;
        assert_eq!(a.map(|a| a.text), Ok("ok".to_string()));
        assert_eq!(refused.load(SeqCst), 1, "refused once, then shorter");
        assert_eq!(h.window.load(SeqCst), 8192, "the window it named is kept");
        // A window told by `/props` is never passed.
        let h = Http::new(Api::Chat, &base, "local", None);
        h.know_size().await;
        assert_eq!(h.window.load(SeqCst), 4096);
        assert_eq!(h.ask(&req, &mut |_| {}, &Cancel::default()).await.map(|a| a.text), Ok("ok".to_string()));
        assert_eq!(refused.load(SeqCst), 1, "never refused");
        // r36c: the person's own long words: a window it knows says so without asking; an unknown one is asked.
        let words = Request {
            msgs: vec![Msg::User(vec![Part::Text("summarise this: ".to_string() + &"word ".repeat(5000))])],
            max_tokens: 200,
            ..Default::default()
        };
        let e = h.ask(&words, &mut |_| {}, &Cancel::default()).await.unwrap_err();
        assert!(e.starts_with("Your words are too long for this AI"), "{e}");
        assert_eq!(refused.load(SeqCst), 1, "not sent");
        let far = Http::new(Api::Chat, &base, "remote-model", None);
        let e = far.ask(&words, &mut |_| {}, &Cancel::default()).await.unwrap_err();
        assert!(e.starts_with("Your words are too long for this AI"), "{e}");
        assert_eq!(refused.load(SeqCst), 2, "asked once, then told");
        assert_eq!(crate::model::too_long(r#""n_ctx": 4096"#), Some(4096));
        assert_eq!(crate::model::too_long("The AI said 400: bad key"), None);
    }
}
