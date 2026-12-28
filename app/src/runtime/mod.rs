//! Models the app runs by itself: finding them in a folder, and starting llama-server or Ollama hidden.

pub mod gguf;
mod job;
pub mod lmstudio;
pub mod ollama;
pub mod scan;
pub mod server;

use async_trait::async_trait;
use sc_brain::model::{Answer, CANCELLED, Cancel, Model, OnCall, OnText, Price, Request};
use sc_brain::providers::{Api, Http};
use std::sync::Arc;

/// A model file on this PC that the app runs with llama-server. The person never sees its address.
pub struct Local {
    pub spec: server::Spec,
    pub name: String,
    small: bool,
    http: tokio::sync::Mutex<Option<(String, Arc<Http>)>>,
}

impl Local {
    /// `params`: billions of parameters, when known. Up to 9B counts as small: shorter prompts, no thinking.
    pub fn new(name: &str, model: std::path::PathBuf, mmproj: Option<std::path::PathBuf>, params: Option<f64>) -> Self {
        let small = params.is_none_or(|p| p <= 9.5);
        let spec = server::Spec { model, mmproj, no_thinking: small };
        Self { spec, name: name.into(), small, http: Default::default() }
    }

    /// The running server's client, starting it first when needed. Loading goes on in its own task, so Stop ends
    /// the request at once and the next request finds the model further along.
    async fn http(&self, cancel: &Cancel) -> Result<Arc<Http>, String> {
        let spec = self.spec.clone();
        let loading = tokio::spawn(async move { server::ensure(&spec).await });
        let (base, key) = tokio::select! {
            r = loading => r.map_err(|e| e.to_string())??,
            _ = cancel.wait() => return Err(CANCELLED.into()),
        };
        let mut h = self.http.lock().await;
        if let Some((_, c)) = h.as_ref().filter(|(b, _)| *b == base) {
            return Ok(c.clone());
        }
        let mut c = Http::new(Api::Chat, &format!("{base}/v1"), "local", Some(key));
        c.price = Some(Price::default());
        let _ = c.sized.set(self.small);
        let c = Arc::new(c);
        *h = Some((base, c.clone()));
        Ok(c)
    }
}

/// Told only when it really starts: one that runs already is there at once, and the words stood before every answer.
async fn tell_if_it_starts<T>(there: impl Future<Output = T>, tell: OnText<'_>) -> T {
    let mut there = std::pin::pin!(there);
    if let Ok(t) = tokio::time::timeout(std::time::Duration::from_millis(300), &mut there).await {
        return t;
    }
    tell("Starting your model on this PC.");
    there.await
}

#[async_trait]
impl Model for Local {
    fn name(&self) -> String {
        self.name.clone()
    }
    async fn warm(&self) {
        let _ = self.http(&Cancel::default()).await;
    }
    async fn load(&self, cancel: &Cancel, tell: OnText<'_>) -> Result<(), String> {
        tell_if_it_starts(self.http(cancel), tell).await.map(drop)
    }
    async fn stop(&self) {
        server::stop().await;
    }
    async fn ask(&self, req: &Request, on_text: OnText<'_>, cancel: &Cancel) -> Result<Answer, String> {
        self.http(cancel).await?.ask(req, on_text, cancel).await
    }
    async fn ask_stream(
        &self,
        req: &Request,
        on_text: OnText<'_>,
        on_call: OnCall<'_>,
        cancel: &Cancel,
    ) -> Result<Answer, String> {
        self.http(cancel).await?.ask_stream(req, on_text, on_call, cancel).await
    }
    fn sees_pictures(&self) -> bool {
        self.spec.mmproj.is_some()
    }
    fn small(&self) -> bool {
        self.small
    }
}

/// The port of a server on this PC.
pub fn port_of(base: &str) -> Option<u16> {
    let u = reqwest::Url::parse(base).ok()?;
    matches!(u.host_str(), Some("localhost" | "127.0.0.1")).then(|| u.port())?
}

/// Ollama or LM Studio on this PC: started by the app first when it is installed but not running.
pub struct Woken {
    pub http: Http,
    /// The app chose its address (`ai_setup`), so it may start it there.
    pub ours: bool,
}

impl Woken {
    async fn wake(&self) -> Result<(), String> {
        match self.http.api {
            Api::Ollama => ollama::wake(&self.http.base, self.ours).await,
            _ => lmstudio::wake(&self.http.base, self.ours).await,
        }
    }
}

#[async_trait]
impl Model for Woken {
    fn name(&self) -> String {
        self.http.name()
    }
    async fn warm(&self) {
        if self.wake().await.is_ok() {
            self.http.warm().await;
        }
    }
    async fn load(&self, cancel: &Cancel, tell: OnText<'_>) -> Result<(), String> {
        self.wake().await?;
        self.http.load(cancel, tell).await
    }
    async fn stop(&self) {
        self.http.stop().await;
    }
    async fn ask(&self, req: &Request, on_text: OnText<'_>, cancel: &Cancel) -> Result<Answer, String> {
        self.wake().await?;
        self.http.ask(req, on_text, cancel).await
    }
    async fn ask_stream(
        &self,
        req: &Request,
        on_text: OnText<'_>,
        on_call: OnCall<'_>,
        cancel: &Cancel,
    ) -> Result<Answer, String> {
        self.wake().await?;
        self.http.ask_stream(req, on_text, on_call, cancel).await
    }
    fn sees_pictures(&self) -> bool {
        self.http.sees_pictures()
    }
    fn small(&self) -> bool {
        self.http.small()
    }
    async fn know_size(&self) {
        self.http.know_size().await;
    }
    fn most(&self, req: &Request) -> f64 {
        self.http.most(req)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_brain::model::{Msg, Part};
    use std::time::Instant;

    /// Sam and Rafsan (28 Dec): "Starting your model on this PC." stood before each answer of a model that ran.
    #[tokio::test]
    async fn only_a_model_that_starts_says_so() {
        let mut said = vec![];
        assert_eq!(tell_if_it_starts(async { 1 }, &mut |t| said.push(t.to_string())).await, 1);
        assert!(said.is_empty(), "{said:?}");
        let slow = async { tokio::time::sleep(std::time::Duration::from_millis(600)).await };
        tell_if_it_starts(slow, &mut |t| said.push(t.to_string())).await;
        assert_eq!(said, ["Starting your model on this PC."]);
    }

    /// Real run, not in the normal tests (it fetches llama.cpp once and loads 3.3 GB):
    /// `SC_APP_DATA=<folder> cargo test -p sc-app runtime::tests -- --ignored --nocapture`.
    /// The same question through our llama-server and through Ollama (started by us when it is not running).
    #[tokio::test]
    #[ignore]
    async fn the_qwen_files_run_here_and_answer_like_ollama() {
        let blob = |d: &str| std::path::PathBuf::from(format!(r"D:\build\models\ollama\blobs\sha256-{d}"));
        let model = blob("a9d0a3e1d8c91732a3812becd31f8d4a8ff57414903f226306069f0437e2ac50");
        let mmproj = blob("e56a899b1540860385465756dd308c84417410b94dbc1c380adffd20a921ca60");
        let req = Request {
            system: "Answer in one short sentence.".into(),
            msgs: vec![Msg::User(vec![Part::Text("What is the capital of France?".into())])],
            max_tokens: 64,
            ..Default::default()
        };
        let ollama = Woken { http: Http::new(Api::Ollama, "http://localhost:11434", "qwen3.5:4b", None), ours: false };
        let ours = Local::new("qwen3.5:4b", model, Some(mmproj), Some(4.2));
        for (who, m) in [("ours", &ours as &dyn Model), ("ollama", &ollama as &dyn Model)] {
            let t = Instant::now();
            m.load(&Cancel::default(), &mut |_| {}).await.unwrap();
            let load = t.elapsed();
            for i in 0..3 {
                let t = Instant::now();
                let a = m.ask(&req, &mut |_| {}, &Cancel::default()).await.unwrap();
                println!("{who} load {load:?} ask {i}: first word {:?}, all {:?}: {}", a.first_token, t.elapsed(), a.text.trim());
                assert!(a.text.contains("Paris"), "{who}: {}", a.text);
            }
        }
        // The key went through the environment: without it the server refuses, and it is not on the command line.
        let (base, key) = server::ensure(&ours.spec).await.unwrap();
        let no_key = crate::net::client(&base).get(format!("{base}/v1/models")).send().await.unwrap().status();
        let with_key =
            crate::net::client(&base).get(format!("{base}/v1/models")).bearer_auth(&key).send().await.unwrap().status();
        assert_eq!((no_key.as_u16(), with_key.as_u16()), (401, 200));
        ours.stop().await;
    }
}

#[cfg(test)]
mod agent_times {
    use sc_brain::model::{Cancel, Msg, Part, Request};
    use std::collections::BTreeMap;
    use std::time::{Duration, Instant};

    /// Real run with the signed-in tools on this PC (their own sign-in; a few words each):
    /// `cargo test -p sc-app runtime::agent_times -- --ignored --nocapture`. Warm: a spare process waits.
    #[tokio::test]
    #[ignore]
    async fn claude_and_chatgpt_answer_through_their_own_sign_in() {
        let req = Request {
            system: "Answer in one short sentence.".into(),
            msgs: vec![Msg::User(vec![Part::Text("What is the capital of France?".into())])],
            max_tokens: 64,
            ..Default::default()
        };
        for id in ["claude-code", "codex"] {
            let m = crate::net::make_model(id, &BTreeMap::new()).unwrap();
            m.warm().await;
            tokio::time::sleep(Duration::from_secs(8)).await;
            for i in 0..2 {
                let t = Instant::now();
                let a = m.ask(&req, &mut |_| {}, &Cancel::default()).await.unwrap();
                println!("{id} ask {i}: first word {:?}, all {:?}: {}", a.first_token, t.elapsed(), a.text.trim());
                m.warm().await;
                tokio::time::sleep(Duration::from_secs(8)).await;
            }
            m.stop().await;
        }
    }
}
