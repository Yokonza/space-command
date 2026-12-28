//! B1b: several plain orders in one sentence go to Hands whole, not the first at once and the rest to the AI.

use async_trait::async_trait;
use sc_brain::access::Origin;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::Cmd;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Duration;

#[derive(Default)]
struct NoAi(Mutex<usize>, bool);

#[async_trait]
impl Model for NoAi {
    fn name(&self) -> String {
        "no ai".into()
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        *self.0.lock().unwrap() += 1;
        Err("the AI was asked".into())
    }
    fn small(&self) -> bool {
        self.1
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn planner(desk: &Arc<FakeDesk>, kit: &Arc<Kit>, origin: Origin) -> (Planner, Arc<NoAi>) {
    let ai = Arc::new(NoAi::default());
    let p = Planner {
        model: ai.clone(),
        vision: None,
        desk: desk.clone(),
        kit: kit.clone(),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "standard"}}),
        history: Default::default(),
        origin,
    };
    (p, ai)
}

fn kit() -> Arc<Kit> {
    Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(()))))
}

fn desk() -> Arc<FakeDesk> {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    d
}

#[tokio::test]
async fn several_plain_orders_go_to_hands_as_one() {
    let k = kit();
    // Hands has said what is installed (asked in the background on the first request).
    planner(&desk(), &k, Origin::Person).0.run("hello", None, &mut |_| {}).await;
    tokio::time::sleep(Duration::from_millis(20)).await;
    let sent = async |text: &str, hands_does_it: bool| {
        let d = desk();
        // What Hands answers ends the request there.
        *d.instant_error.lock().unwrap() = hands_does_it.then(|| "the test ends here".into());
        let (p, ai) = planner(&d, &k, Origin::Person);
        p.run(text, None, &mut |_| {}).await;
        let whole = d.sent().iter().any(|c| matches!(c, Cmd::Instant { text: t, .. } if t == text));
        let split = d.sent().iter().any(|c| matches!(c, Cmd::Pc(_)));
        (whole, split, *ai.0.lock().unwrap())
    };
    for t in ["close notepad and lock the pc", "open notepad and mute", "mute and lock"] {
        assert_eq!(sent(t, true).await, (true, false, 0), "{t}");
    }
    // The rest is for the AI: the first order at once, as before.
    assert!(sent("open notepad and write a poem about rain", false).await.1);
}
