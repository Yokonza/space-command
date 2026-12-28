//! r33a: time to the first action with a small local AI (qwen3.5:4b). The same test on r32l (db5b66f) gave the
//! "before" times in REPORT-r33a.md. Runs only when SC_OLLAMA names our second Ollama (http://127.0.0.1:11435); else it skips.

use async_trait::async_trait;
use sc_brain::desk::{Desk, FakeDesk};
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::providers::{Api, Http};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Cmd, Reply};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The FakeDesk, and when the first order that acts reached it.
struct Timed(Arc<FakeDesk>, Instant, Mutex<Option<(Duration, String)>>);

#[async_trait]
impl Desk for Timed {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        // The fixed-command probe with the person's own words is not an action of the AI.
        if acts(&cmd) {
            self.2.lock().unwrap().get_or_insert((self.1.elapsed(), format!("{cmd:?}")));
        }
        self.0.call(cmd).await
    }
}

/// An order that acts: a step, a PC order, a fixed command the AI sent. Reading and the probe with the person's own
/// words are not.
fn acts(cmd: &Cmd) -> bool {
    match cmd {
        Cmd::In { ask, .. } => acts(ask),
        Cmd::Pc(_) | Cmd::Step { .. } => true,
        Cmd::Instant { window, .. } => window.is_some(),
        _ => false,
    }
}

/// The provider as the app has it (small: a local model).
struct As(Http, bool);

#[async_trait]
impl Model for As {
    fn name(&self) -> String {
        self.0.name()
    }
    fn small(&self) -> bool {
        self.1
    }
    async fn ask(&self, req: &Request, on: OnText<'_>, c: &Cancel) -> Result<Answer, String> {
        self.0.ask(req, on, c).await
    }
    fn most(&self, r: &Request) -> f64 {
        self.0.most(r)
    }
}

#[tokio::test]
async fn time_to_the_first_action_with_a_small_local_ai() {
    let Ok(base) = std::env::var("SC_OLLAMA") else { return };
    let ask = ["open the app I chat with my friends on", "launch the adobe video effects program", "close the music app"];
    for small in [true] {
        for text in ask {
            let fake = Arc::new(FakeDesk::default());
            *fake.pc.lock().unwrap() = Some(VecDeque::new());
            let desk = Arc::new(Timed(fake, Instant::now(), Mutex::default()));
            let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
            let p = Planner {
                model: Arc::new(As(Http::new(Api::Ollama, &base, "qwen3.5:4b", None), small)),
                vision: None,
                desk: desk.clone(),
                kit: Arc::new(kit),
                mode: Mode::Act,
                budget: Budget::default(),
                pictures: false,
                cancel: Arc::new(Cancel::default()),
                settings: json!({"control": {"access": "standard"}}),
                history: Default::default(),
                origin: sc_brain::access::Origin::Person,
            };
            p.model.warm().await;
            let t = Instant::now();
            let desk2 = desk.clone();
            let rep = p.run(text, None, &mut |_| {}).await;
            let first = desk2.2.lock().unwrap().clone();
            let way = "r33a";
            println!("{way} | {text} | first action {:?} | all {:?} | {:?}", first.map(|f| (f.0, f.1)), t.elapsed(), rep.reply);
        }
    }
}
