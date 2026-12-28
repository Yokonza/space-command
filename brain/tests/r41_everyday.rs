//! r41: everyday orders end as they were asked. Each test here fails on 4eafee1f.
use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Act, Cmd, Item, Target};
use sc_core::result::Outcome;
use sc_core::step::{Action, Kind};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

struct Ai {
    small: bool,
    answers: Mutex<VecDeque<Answer>>,
    seen: Mutex<Vec<String>>,
}

#[async_trait]
impl Model for Ai {
    fn name(&self) -> String {
        "test".into()
    }
    fn small(&self) -> bool {
        self.small
    }
    async fn ask(&self, r: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.seen.lock().unwrap().push(format!("{:?}", r.msgs));
        self.answers.lock().unwrap().pop_front().ok_or("asked once too often".into())
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn text(t: impl Into<String>) -> Answer {
    Answer { text: t.into(), cost: Some(0.0), ..Default::default() }
}

fn item(n: u32, kind: Kind, name: &str, value: Option<&str>) -> Item {
    Item {
        n,
        kind,
        name: name.into(),
        value: value.map(String::from),
        area: [0, 0, 10, 10],
        enabled: true,
        on: None,
        password: false,
    }
}

fn board() -> Vec<Item> {
    let mut wrap = item(6, Kind::CheckBox, "Wrap lines", None);
    wrap.on = Some(true);
    vec![
        item(1, Kind::Document, "Body", Some("")),
        item(2, Kind::Edit, "City", Some("")),
        item(3, Kind::Edit, "Amount", Some("")),
        item(4, Kind::Edit, "Date", Some("")),
        item(5, Kind::Button, "Send", None),
        wrap,
    ]
}

/// The report, what Hands was sent, and what the AI was shown.
async fn run(said: &str, small: bool, answers: Vec<Answer>, controls: Vec<Item>) -> (Report, Vec<(Target, Act)>, Vec<String>) {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    *d.title.lock().unwrap() = Some("SC Board".into());
    *d.controls.lock().unwrap() = controls;
    let ai = Arc::new(Ai { small, answers: Mutex::new(answers.into()), seen: Mutex::default() });
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let p = Planner {
        model: ai.clone(),
        vision: None,
        desk: d.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "full"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    let r = p.run(said, None, &mut |_| {}).await;
    let steps =
        d.sent().into_iter().filter_map(|c| if let Cmd::Step { target, action, .. } = c { Some((target, action)) } else { None });
    let seen = ai.seen.lock().unwrap().clone();
    (r, steps.collect(), seen)
}

fn wrote(steps: &[(Target, Act)]) -> Vec<String> {
    steps.iter().filter_map(|s| if let Act::Do(Action::SetText(t)) = &s.1 { Some(t.clone()) } else { None }).collect()
}

#[tokio::test]
async fn a_text_to_make_or_a_time_to_wait_for_goes_to_the_ai_first() {
    for said in [
        "write a polite reply in Body",
        "put today's date in Date",
        "set City to the capital of France",
        "write 3 times 45 in Amount",
        "write my shopping list in Body",
        "write hello in Body in bold",
        "press Send later",
        "press Send in 10 minutes",
        "turn off wrap lines after saving",
    ] {
        let (_, steps, seen) = run(said, true, vec![text(r#"{"outcome":"ask","text":"asked"}"#)], board()).await;
        assert!(steps.is_empty() && !seen.is_empty(), "{said}: {steps:?}");
    }
    // Words to type as they are, and plain steps, still need no AI.
    for (said, want) in [
        ("write hello in Body", "hello"),
        ("write the meeting is at 5 in Body", "the meeting is at 5"),
        ("write \"a polite reply\" in Body", "a polite reply"),
    ] {
        let (r, steps, seen) = run(said, true, vec![], board()).await;
        assert_eq!((wrote(&steps), seen.len(), r.outcome), (vec![want.to_string()], 0, Some(Outcome::Done)), "{said}");
    }
    let (_, steps, _) = run("fill City with Dhaka and Amount with 20", true, vec![], board()).await;
    assert_eq!(wrote(&steps), ["Dhaka", "20"]);
}

#[tokio::test]
async fn a_text_a_strong_ai_made_is_done() {
    for (said, n, made) in [
        ("write a polite reply in Body", 1, "Dear Rina, I will be glad to come."),
        ("put today's date in Date", 4, "23 December 2026"),
    ] {
        let step = json!({"steps": [{"target": Target::Number(n), "action": Act::Do(Action::SetText(made.into()))}]});
        let call = Answer { calls: vec![Call { id: "c0".into(), name: "act".into(), args: step }], ..text("") };
        let (r, ..) = run(said, false, vec![call, text("I wrote it."), text("I wrote it.")], board()).await;
        assert_eq!(r.outcome, Some(Outcome::Done), "{said}: {}", r.reply);
    }
}

#[tokio::test]
async fn one_right_step_is_done_in_any_language() {
    let go = |said: &'static str, t: &'static str| async move {
        let a = json!({"outcome": "window", "control": "Body [box]", "text": t}).to_string();
        run(said, true, vec![text(&a), text(&a), text(&a), text(&a)], board()).await.0.outcome
    };
    for (said, t) in [
        ("escribe hola en Body", "hola"),
        ("schreib hallo in Body", "hallo"),
        ("écris bonjour dans Body", "bonjour"),
        ("Body में नमस्ते लिखो", "नमस्ते"),
        ("Bodyにこんにちはと書いて", "こんにちは"),
        ("Body তে হ্যালো লেখো", "হ্যালো"),
    ] {
        assert_eq!(go(said, t).await, Some(Outcome::Done), "{said}");
    }
    // A part left out, the opposite asked, a text nobody said, another box: never done.
    for said in [
        "escribe hola en Body y guarda la nota",
        "no escribas nunca hola en Body por favor",
        "escribe algo bonito en Body",
        "escribe hola en City",
    ] {
        assert_ne!(go(said, "hola").await, Some(Outcome::Done), "{said}");
    }
}

#[tokio::test]
async fn a_box_below_forty_lines_of_text_is_offered() {
    let mut c: Vec<Item> = (1..=60).map(|i| item(i, Kind::Other, &format!("Message {i} from Rina"), None)).collect();
    c.push(item(61, Kind::Edit, "Reply", Some("")));
    let a = r#"{"outcome":"window","control":"Reply [box]","text":"i will be late"}"#;
    let (.., seen) = run("tell her i will be late", true, vec![text(a), text(a), text(a), text(a)], c).await;
    assert!(seen.concat().contains("Reply [box]"), "the AI was never shown the box");
}
