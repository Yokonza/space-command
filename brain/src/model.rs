//! One small trait for every brain: API providers and signed-in command-line agents.

use async_trait::async_trait;
use serde_json::Value;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::time::{Duration, Instant};
use tokio::sync::Notify;

#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    /// A picture in base64, of type `mime` (image/jpeg or image/png).
    Image {
        mime: String,
        data: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Call {
    pub id: String,
    pub name: String,
    pub args: Value,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Msg {
    User(Vec<Part>),
    /// `raw` is the provider's own reply (thinking or reasoning items) to send back unchanged.
    Assistant {
        text: String,
        calls: Vec<Call>,
        raw: Option<Value>,
    },
    /// Answers to the calls of the message before, in order: (call id, text).
    Results(Vec<(String, String)>),
}

#[derive(Debug, Clone, PartialEq)]
pub struct Tool {
    pub name: String,
    pub about: String,
    pub schema: Value,
}

#[derive(Debug, Clone, Default)]
pub struct Request {
    /// Stable text first, so providers can cache it.
    pub system: String,
    pub tools: Vec<Tool>,
    pub msgs: Vec<Msg>,
    pub max_tokens: u32,
    /// r35s: a JSON schema the answer must follow (llama.cpp, LM Studio, OpenAI `response_format`; Ollama `format`).
    pub format: Option<serde_json::Value>,
}

impl Request {
    /// The most this request may use: its text at a generous 2 bytes a token (review 9, #12), 1600 tokens a picture,
    /// and every output token it allows. Held from the budget before a paid call (review 8b, #12).
    pub fn most(&self) -> Usage {
        let (mut chars, mut pics) = (self.system.len(), 0);
        chars += self.tools.iter().map(|t| t.name.len() + t.about.len() + t.schema.to_string().len()).sum::<usize>();
        for m in &self.msgs {
            match m {
                Msg::User(parts) => {
                    for p in parts {
                        match p {
                            Part::Text(t) => chars += t.len(),
                            Part::Image { .. } => pics += 1,
                        }
                    }
                }
                Msg::Assistant { text, calls, .. } => {
                    chars += text.len() + calls.iter().map(|c| c.name.len() + c.args.to_string().len()).sum::<usize>()
                }
                Msg::Results(r) => chars += r.iter().map(|(id, t)| id.len() + t.len()).sum::<usize>(),
            }
        }
        Usage { input: (chars / 2 + pics * 1600) as u64, cached: 0, output: self.max_tokens.into() }
    }

    /// r35p: the request within a model's window of `window` tokens (text at 2.5 bytes a token): the longest texts
    /// (the screen list, a page) are cut first, then the oldest turns, then this task's oldest steps, the tools last.
    /// Unchanged when it fits.
    /// r36c: only what we added is cut (tool results, `<screen>` and `<info>` blocks); the person's own words never.
    pub fn fit(&self, window: usize) -> Request {
        let mut r = self.clone();
        while !r.fits(window) {
            let mut texts: Vec<(&mut String, std::ops::Range<usize>)> = vec![];
            for m in &mut r.msgs {
                match m {
                    Msg::User(parts) => texts.extend(parts.iter_mut().filter_map(|p| match p {
                        Part::Text(t) => cuttable(t).map(|c| (t, c)),
                        Part::Image { .. } => None,
                    })),
                    Msg::Results(rs) => texts.extend(rs.iter_mut().map(|(_, t)| {
                        let all = 0..t.len();
                        (t, all)
                    })),
                    Msg::Assistant { .. } => {}
                }
            }
            let Some((t, c)) = texts.into_iter().max_by_key(|(_, c)| c.len()).filter(|(_, c)| c.len() > 1200) else { break };
            let keep = t.floor_char_boundary(c.start + c.len() / 2);
            t.replace_range(keep..c.end, "\n[cut to fit the model]\n");
        }
        // The person's request, the last user message before the first step, always stays (r39zf: Qwen's template
        // refuses a talk without one). Before it: the oldest turns, whole.
        let step = r.msgs.iter().position(|m| matches!(m, Msg::Assistant { calls, .. } if !calls.is_empty()));
        let user = |m: &Msg| matches!(m, Msg::User(_));
        let mut request = r.msgs[..step.unwrap_or(r.msgs.len())].iter().rposition(user).unwrap_or(0);
        while !r.fits(window) && request > 0 {
            let turn = r.msgs[1..].iter().position(user).map_or(request, |i| i + 1);
            r.msgs.drain(..turn);
            request -= turn;
        }
        // After it: the oldest steps, each call with its result; the last one stays.
        while !r.fits(window)
            && request == 0
            && let Some(next) = r.msgs.iter().skip(2).position(|m| matches!(m, Msg::Assistant { .. }))
        {
            r.msgs.drain(1..next + 2);
        }
        while !r.fits(window) && !r.tools.is_empty() {
            r.tools.pop();
        }
        r
    }

    /// Within a window of `window` tokens, with room for the answer.
    pub fn fits(&self, window: usize) -> bool {
        self.most().input as usize * 4 / 5 <= window.saturating_sub(self.max_tokens as usize + 256)
    }
}

/// The part of a text the person did not write: the longest `<screen ...>` or `<info ...>` block we wrapped.
fn cuttable(t: &str) -> Option<std::ops::Range<usize>> {
    let mut best: Option<std::ops::Range<usize>> = None;
    for (open, close) in [("<screen", "</screen>"), ("<info", "</info>")] {
        let mut from = 0;
        while let Some(i) = t[from..].find(open).map(|i| i + from) {
            let (Some(b), Some(e)) = (t[i..].find('>'), t[i..].find(close)) else { break };
            let (body, end) = (i + b + 1, i + e);
            if body <= end && best.as_ref().is_none_or(|x| end - body > x.len()) {
                best = Some(body..end);
            }
            from = i + e + close.len();
        }
    }
    best
}

/// r39zf: why an AI call failed, for the person: a server's own text (JSON, a template's code) is left out, its number
/// stays (the app's next step reads it: 401 is the key, 429 too many requests).
pub fn for_person(e: &str) -> String {
    const NO_NET: &str = "Could not reach the AI. Check your internet.";
    // A signed-in program's own words: "Please run /login" is nothing the person can do here.
    let agent = ["claude", "codex", "gemini", "opencode", "kimi"].iter().find_map(|a| e.strip_prefix(a));
    if let Some((_, why)) =
        agent.filter(|w| w.starts_with(" gave no answer") || w.starts_with(": ")).and_then(|w| w.split_once(": "))
    {
        let low = why.to_lowercase();
        let has = |l: &[&str]| l.iter().any(|x| low.contains(x));
        if has(&["unable to connect", "error sending request", "connection error"]) {
            return NO_NET.into();
        }
        if has(&["login", "logged in", "log out", "sign in", "oauth token", "access token", "authenticate", "api error: 401"]) {
            return "Your AI is signed out. Sign in again under Connections, AI models.".into();
        }
        if low.contains("hit your") {
            return why.into();
        }
    }
    if e.starts_with("Could not reach the AI: ") {
        return NO_NET.into();
    }
    if let Some(rest) = e.strip_prefix("The AI said ") {
        return format!("The AI had a problem (the AI said {}), so I stopped.", rest.split(':').next().unwrap_or(rest));
    }
    if ["The AI failed: ", "Ollama failed: "].iter().any(|p| e.starts_with(p)) {
        return "The AI had a problem, so I stopped.".into();
    }
    e.into()
}

/// r36c: how `too_long_words` begins, so the app can give the words back to the box.
pub const TOO_LONG: &str = "Your words are too long for this AI";

/// r36c: said when the person's own words alone are more than the AI in use takes at once.
pub fn too_long_words(window: usize) -> String {
    format!(
        "{TOO_LONG}: it takes about {} words at once. Choose a bigger AI in Settings, or save the text in a file and ask me to read that file.",
        window * 2 / 3 / 100 * 100
    )
}

/// r35p: the window a server named when it refused a request as too long: llama.cpp's "exceeds the available context
/// size (8192 tokens)" or its "n_ctx": 8192, Ollama's and others' "context length of 4096".
pub fn too_long(e: &str) -> Option<usize> {
    let num = |at: usize| -> Option<usize> {
        let d: String = e[at..].chars().skip_while(|c| !c.is_ascii_digit()).take_while(char::is_ascii_digit).collect();
        d.parse().ok()
    };
    ["context size", "\"n_ctx\"", "context length", "context window"]
        .iter()
        .find_map(|k| e.find(k).and_then(|i| num(i + k.len())))
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Usage {
    /// Uncached input tokens.
    pub input: u64,
    pub cached: u64,
    pub output: u64,
}

/// US dollars per million tokens. Prices change, so they come from settings, never from code.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Price {
    pub input: f64,
    pub cached: f64,
    pub output: f64,
}

impl Price {
    pub fn cost(&self, u: Usage) -> f64 {
        (u.input as f64 * self.input + u.cached as f64 * self.cached + u.output as f64 * self.output) / 1e6
    }
}

#[derive(Debug, Clone, Default)]
pub struct Answer {
    pub text: String,
    pub calls: Vec<Call>,
    pub usage: Usage,
    /// None when no price is known; signed-in agents cost nothing extra.
    pub cost: Option<f64>,
    pub first_token: Option<Duration>,
    pub raw: Option<Value>,
}

impl Answer {
    pub fn to_msg(&self) -> Msg {
        Msg::Assistant { text: self.text.clone(), calls: self.calls.clone(), raw: self.raw.clone() }
    }
}

/// Cancels a running request at once.
#[derive(Default)]
pub struct Cancel {
    on: AtomicBool,
    wake: Notify,
}

impl Cancel {
    pub fn cancel(&self) {
        self.on.store(true, SeqCst);
        self.wake.notify_waiters();
    }
    pub fn is_on(&self) -> bool {
        self.on.load(SeqCst)
    }
    pub async fn wait(&self) {
        loop {
            let woken = self.wake.notified();
            if self.is_on() {
                return;
            }
            woken.await;
        }
    }
}

pub const CANCELLED: &str = "Stopped.";

/// Qwen 3 and the models made from it (Holo, Deixis) point on a grid of 0 to 1000, also when asked for pixels. Measured (r41):
/// of 27 things in four pictures, Qwen 3.5 4B hit none read as pixels and 24 read as the grid.
pub fn on_grid(name: &str) -> bool {
    let n: String = name.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect();
    ["qwen3", "holo", "deixis"].iter().any(|w| n.contains(w))
}

/// Text pieces as they arrive. The planner speaks the first ones early.
pub type OnText<'a> = &'a mut (dyn FnMut(&str) + Send);

/// A tool call while it is still being written: (its place in the reply, its name, its arguments so far).
pub type OnCall<'a> = &'a mut (dyn FnMut(usize, &str, &str) + Send);

#[async_trait]
pub trait Model: Send + Sync {
    fn name(&self) -> String;
    /// Open connections or start a process before the request, while the person still talks.
    async fn warm(&self) {}
    /// Loads a cold local model before the first request, with its own longer wait; `tell` says why it takes long.
    async fn load(&self, _cancel: &Cancel, _tell: OnText<'_>) -> Result<(), String> {
        Ok(())
    }
    /// Ends the processes it started (spare and live), on normal Quit. A request still running holds them.
    async fn stop(&self) {}
    async fn ask(&self, req: &Request, on_text: OnText<'_>, cancel: &Cancel) -> Result<Answer, String>;
    /// Like `ask`, and also shows each tool call while it is written, so its first steps can start early.
    async fn ask_stream(
        &self,
        req: &Request,
        on_text: OnText<'_>,
        _on_call: OnCall<'_>,
        cancel: &Cancel,
    ) -> Result<Answer, String> {
        self.ask(req, on_text, cancel).await
    }
    /// Why there is no AI at all (none chosen, or it cannot be used): only orders that need none can run.
    fn absent(&self) -> Option<String> {
        None
    }
    /// False when pictures would only be dropped: then none is taken.
    fn sees_pictures(&self) -> bool {
        true
    }
    /// It gives places on a picture on a grid of 0 to 1000, not in pixels (`on_grid`).
    fn on_grid(&self) -> bool {
        on_grid(&self.name())
    }
    /// A small local model: gets shorter tool descriptions and plainer endings.
    fn small(&self) -> bool {
        false
    }
    /// Learns once whether the model is small, before a task asks `small` (r33p2). Quick after the first time.
    async fn know_size(&self) {}
    /// The most one call with `req` may cost in US dollars, held before it is made; 0 when it costs nothing extra.
    fn most(&self, _req: &Request) -> f64 {
        0.0
    }
    /// What a call with `req` that just failed with `why` may still cost, in US dollars: a stopped or broken call
    /// may be billed, so unknown counts as the most (review 9, #12).
    fn failed_cost(&self, req: &Request, _why: &str) -> f64 {
        self.most(req)
    }
}

/// No line from a server may be longer than this (review 8, bug 21).
pub(crate) const MAX_LINE: usize = 8 << 20;
pub(crate) const LINE_TOO_LONG: &str = "The server sent too much on one line, so I stopped reading it.";

/// Splits a byte stream into lines. Used for SSE and NDJSON.
#[derive(Default)]
pub(crate) struct Lines(Vec<u8>);

impl Lines {
    pub fn push(&mut self, bytes: &[u8]) -> Result<Vec<String>, String> {
        self.0.extend_from_slice(bytes);
        let mut out = Vec::new();
        while let Some(i) = self.0.iter().position(|b| *b == b'\n') {
            let line: Vec<u8> = self.0.drain(..=i).collect();
            out.push(String::from_utf8_lossy(&line).trim_end_matches(['\r', '\n']).to_string());
        }
        if self.0.len() > MAX_LINE {
            return Err(LINE_TOO_LONG.into());
        }
        Ok(out)
    }
    /// True when an unfinished line has grown past `MAX_LINE`.
    pub fn too_long(&self) -> bool {
        self.0.len() > MAX_LINE
    }
}

/// Times the first text piece and collects the whole text.
pub(crate) struct Collect<'a> {
    pub start: Instant,
    pub first: Option<Duration>,
    pub text: String,
    pub on_text: OnText<'a>,
}

impl<'a> Collect<'a> {
    pub fn new(on_text: OnText<'a>) -> Self {
        Self { start: Instant::now(), first: None, text: String::new(), on_text }
    }
    pub fn text(&mut self, t: &str) {
        if t.is_empty() {
            return;
        }
        self.first.get_or_insert_with(|| self.start.elapsed());
        self.text.push_str(t);
        (self.on_text)(t);
    }
}

/// How long a streaming AI may send nothing at all. A slow local model still sends a token every few seconds; a
/// long prompt on a CPU may take a minute before its first.
const QUIET: Duration = if cfg!(test) { Duration::from_millis(300) } else { Duration::from_secs(120) };
pub const STALLED: &str = "The AI stopped answering for 2 minutes, so I ended the wait. Nothing was lost. Try again.";

/// Sends a JSON POST and feeds each streamed line to `line` until it returns false.
/// The stream must end that way: a stream that just stops was cut off.
pub(crate) async fn stream_lines(
    rb: reqwest::RequestBuilder,
    body: &Value,
    cancel: &Cancel,
    mut line: impl FnMut(&str) -> Result<bool, String>,
) -> Result<(), String> {
    let send = rb.json(body).send();
    let mut resp = tokio::select! {
        r = send => r.map_err(|e| format!("Could not reach the AI: {e}"))?,
        _ = cancel.wait() => return Err(CANCELLED.into()),
        _ = tokio::time::sleep(QUIET) => return Err(STALLED.into()),
    };
    if !resp.status().is_success() {
        let status = resp.status();
        // Only the start of the error body, and only while not stopped.
        let mut text = Vec::new();
        while text.len() < 64 * 1024 {
            let c = tokio::select! {
                c = resp.chunk() => c,
                _ = cancel.wait() => return Err(CANCELLED.into()),
                _ = tokio::time::sleep(QUIET) => return Err(STALLED.into()),
            };
            let Ok(Some(c)) = c else { break };
            text.extend_from_slice(&c);
        }
        let text = String::from_utf8_lossy(&text);
        return Err(format!("The AI said {status}: {}", text.chars().take(300).collect::<String>()));
    }
    let mut lines = Lines::default();
    loop {
        let chunk = tokio::select! {
            c = resp.chunk() => c.map_err(|e| format!("The AI connection broke: {e}"))?,
            _ = cancel.wait() => return Err(CANCELLED.into()),
            // r35t: a server that goes silent part way never ended the answer; only Stop did.
            _ = tokio::time::sleep(QUIET) => return Err(STALLED.into()),
        };
        let Some(chunk) = chunk else { return Err("The answer was cut off.".into()) };
        for l in lines.push(&chunk)? {
            if !line(&l)? {
                return Ok(());
            }
        }
        if lines.too_long() {
            return Err("The AI sent a line that is too long.".into());
        }
    }
}

/// One shared HTTP client per provider: keeps connections open between requests. Windows' proxy is used,
/// except for a `base` on this PC or the home network.
pub(crate) fn http(base: &str) -> reqwest::Client {
    // The job asks for ring (no C build tools for aws-lc). Post-quantum key exchange waits for that.
    #[allow(deprecated)]
    let _ = rustls::crypto::ring::default_provider().install_default();
    let b = reqwest::Client::builder();
    let b = if sc_core::near::near(base) { b.no_proxy() } else { b };
    b
        // A key in a header must never follow a redirect to another address (SEC-010).
        .redirect(reqwest::redirect::Policy::none())
        .pool_idle_timeout(Duration::from_secs(300))
        .tcp_keepalive(Duration::from_secs(30))
        .tcp_nodelay(true)
        .connect_timeout(Duration::from_secs(10))
        .build()
        .expect("TLS setup")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_survive_split_chunks() {
        let mut l = Lines::default();
        assert!(l.push(b"data: a").unwrap().is_empty());
        assert_eq!(l.push(b"bc\r\n\ndata: d\n").unwrap(), ["data: abc", "", "data: d"]);
        assert_eq!(l.push(&vec![b'x'; MAX_LINE + 1]).unwrap_err(), LINE_TOO_LONG, "review 8, bug 21");
    }

    /// r35t: the AI server stalls in the middle of an answer (r36e: or of an error): the wait ends with a plain
    /// sentence, without Stop.
    #[tokio::test]
    async fn a_server_silent_part_way_ends_the_wait() {
        assert!(stalled("HTTP/1.1 200 OK\r\ncontent-type: text/event-stream\r\n\r\ndata: {}\n\n").await >= 1);
        assert_eq!(stalled("HTTP/1.1 500 Internal Server Error\r\ncontent-length: 100000\r\n\r\nslow").await, 0);
    }

    /// The lines seen before the wait ended.
    async fn stalled(head: &'static str) -> usize {
        use tokio::io::{AsyncReadExt, AsyncWriteExt};
        let l = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let url = format!("http://{}", l.local_addr().unwrap());
        tokio::spawn(async move {
            let (mut s, _) = l.accept().await.unwrap();
            let _ = s.read(&mut [0u8; 4096]).await;
            let _ = s.write_all(head.as_bytes()).await;
            tokio::time::sleep(Duration::from_secs(30)).await;
        });
        let mut seen = 0;
        let t = std::time::Instant::now();
        let r = tokio::time::timeout(
            Duration::from_secs(5),
            stream_lines(http(&url).post(url), &serde_json::json!({}), &Cancel::default(), |_| {
                seen += 1;
                Ok(true)
            }),
        )
        .await
        .expect("waited for ever");
        assert_eq!(r.unwrap_err(), STALLED);
        assert!(t.elapsed() < Duration::from_secs(2));
        seen
    }

    #[test]
    fn price() {
        let p = Price { input: 3.0, cached: 0.3, output: 15.0 };
        let c = p.cost(Usage { input: 1_000_000, cached: 1_000_000, output: 100_000 });
        assert!((c - 4.8).abs() < 1e-9);
    }
}

#[cfg(test)]
mod fit_tests {
    use super::*;

    /// r35p: the long screen text goes first, then the oldest turns; the tools stay while they can.
    #[test]
    fn a_long_request_loses_the_screen_text_then_old_turns_then_tools() {
        let tool = |n: &str| Tool { name: n.into(), about: "x".repeat(200), schema: serde_json::json!({}) };
        let req = Request {
            system: "s".into(),
            tools: vec![tool("act"), tool("look")],
            msgs: vec![
                Msg::User(vec![Part::Text("an old turn ".repeat(300))]),
                Msg::Assistant { text: "old answer".into(), calls: vec![], raw: None },
                Msg::User(vec![Part::Text(format!("pause it <screen>{}</screen>", "Button: Play\n".repeat(2000)))]),
            ],
            max_tokens: 200,
            format: None,
        };
        assert_eq!(req.fit(100_000).msgs, req.msgs, "a request that fits stays");
        let r = req.fit(3000);
        assert!(r.most().input as usize * 4 / 5 <= 3000, "fits");
        assert_eq!(r.tools.len(), 2, "tools last");
        let Some(Msg::User(p)) = r.msgs.last() else { panic!() };
        assert!(
            matches!(&p[0], Part::Text(t) if t.starts_with("pause it") && t.contains("[cut to fit the model]") && t.ends_with("</screen>"))
        );
        let r = req.fit(700);
        assert!(r.msgs.len() == 1 && r.tools.len() < 2, "old turns, then tools");
    }

    /// r39zf: in a long task the oldest steps go, never the person's request: Qwen's chat template refuses a talk with
    /// no user message ("No user query found in messages"). A call keeps its result.
    #[test]
    fn the_persons_request_stays_in_a_long_task() {
        let user = |t: &str| Msg::User(vec![Part::Text(t.into())]);
        let step = |n: usize| {
            let call = Call { id: format!("c{n}"), name: "act".into(), args: serde_json::json!({"x": "y".repeat(900)}) };
            [
                Msg::Assistant { text: String::new(), calls: vec![call], raw: None },
                Msg::Results(vec![(format!("c{n}"), "done ".repeat(200))]),
            ]
        };
        let mut msgs =
            vec![user("an old turn"), Msg::Assistant { text: "old".into(), calls: vec![], raw: None }, user("rename them")];
        msgs.extend([step(1), step(2)].concat());
        // A picture sent after a step is no request.
        msgs.push(user("the window now"));
        msgs.extend(step(3));
        let req = Request { msgs, max_tokens: 200, ..Default::default() };
        for window in [2300, 1500, 900, 300] {
            let r = req.fit(window);
            assert_eq!(r.msgs[0], user("rename them"), "{window}");
            assert_eq!(r.msgs[r.msgs.len() - 2..], step(3), "{window}: the last step stays whole");
            assert!(matches!(r.msgs[1], Msg::Assistant { .. }), "{window}: no result without its call");
        }
        assert_eq!(req.fit(900).msgs.len(), 3);
    }

    /// r39zf: a server's own error text is never shown; its number stays, for the one next step the app offers.
    #[test]
    fn a_servers_raw_text_is_not_for_the_person() {
        let raw = r#"The AI said 500 Internal Server Error: {"error":{"message":"raise_exception('No user query found"}}"#;
        assert_eq!(for_person(raw), "The AI had a problem (the AI said 500 Internal Server Error), so I stopped.");
        assert_eq!(for_person("The AI failed: bad {{ template"), "The AI had a problem, so I stopped.");
        assert_eq!(for_person("Ollama failed: unexpected EOF"), "The AI had a problem, so I stopped.");
        assert_eq!(for_person("Stopped."), "Stopped.");
        assert_eq!(for_person("Could not reach the AI: refused"), "Could not reach the AI. Check your internet.");
    }

    /// The signed-in programs' own words, as Claude Code and Codex hold them: what the person can do, never "/login".
    #[test]
    fn a_signed_out_program_says_where_to_sign_in() {
        for raw in [
            "claude gave no answer: Login expired \u{b7} Please run /login",
            "claude gave no answer: Not logged in \u{b7} Please run /login",
            "claude gave no answer: Session expired. Please run /login to sign in again.",
            "claude gave no answer: OAuth token revoked \u{b7} Please run /login",
            "claude gave no answer: Failed to authenticate. API Error: 401",
            "codex: Your access token could not be refreshed. Please log out and sign in again.",
            "codex gave no answer (exit code: 1): Not logged in",
        ] {
            assert_eq!(for_person(raw), "Your AI is signed out. Sign in again under Connections, AI models.", "{raw}");
        }
        for raw in [
            "Could not reach the AI: error sending request for url (https://api.example.com/v1/messages)",
            "claude gave no answer: Unable to connect to API (ConnectionRefused)",
            "claude gave no answer: Unable to connect to API: sign in to network or proxy.",
            "codex: stream disconnected before completion: error sending request for url (https://example.com)",
        ] {
            assert_eq!(for_person(raw), "Could not reach the AI. Check your internet.", "{raw}");
        }
        // Anything else keeps its own words: they say when the plan starts again.
        let limit = "claude gave no answer: You've hit your session limit \u{b7} resets 3pm";
        assert_eq!(for_person(limit), "You've hit your session limit \u{b7} resets 3pm");
        assert_eq!(for_person("claude gave no answer: it stopped"), "claude gave no answer: it stopped");
        assert_eq!(for_person("Could not reach the local AI: refused"), "Could not reach the local AI: refused");
    }

    /// r36c: the person's own words after the screen list are never cut; too long alone, the request does not fit.
    #[test]
    fn the_persons_words_are_never_cut() {
        let words = "summarise this: ".to_string() + &"a long pasted text ".repeat(400);
        let screen = format!("<screen window=\"1\" note=\"x\">\n{}</screen>\n\n", "Button: Play\n".repeat(2000));
        let req = Request { msgs: vec![Msg::User(vec![Part::Text(screen + &words)])], max_tokens: 200, ..Default::default() };
        let r = req.fit(6000);
        let Some(Msg::User(p)) = r.msgs.last() else { panic!() };
        assert!(
            matches!(&p[0], Part::Text(t) if t.ends_with(&words) && t.contains("[cut to fit the model]")),
            "screen cut, words kept"
        );
        assert!(r.fits(6000));
        let small = req.fit(2000);
        assert!(!small.fits(2000), "the words alone are too long: said, never cut");
        let Some(Msg::User(p)) = small.msgs.last() else { panic!() };
        assert!(matches!(&p[0], Part::Text(t) if t.ends_with(&words)));
        assert!(too_long_words(2000).starts_with("Your words are too long for this AI: it takes about 1300 words"));
    }
}
