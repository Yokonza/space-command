//! r41: a task goes on after "Continue", "Send", Enter or a shortcut, and nothing that was pressed is ordered again.
//! The desk here answers by the rules Hands itself uses, not by a made-up proof: that is how these faults stayed unseen.
use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::Item;
use sc_core::step::Kind;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

mod common;
use common::part::ByPart;
use common::rules::Rules;

#[derive(Default)]
/// Gives its answers in turn, then its closing words. Told that something is missing or did not happen, it obeys.
struct Ai {
    small: bool,
    /// The small AI's list of the order's steps, asked for part by part.
    script: Mutex<VecDeque<String>>,
    by_part: ByPart,
    steps: Mutex<VecDeque<Value>>,
    again: Value,
    closing: String,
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
        if let Some(text) = self.by_part.answer(r, &self.script) {
            return Ok(Answer { text, cost: Some(0.0), ..Default::default() });
        }
        let last = format!("{:?}", r.msgs.last());
        let told = last.contains("Do it now") || last.contains("did not happen");
        let next = self.steps.lock().unwrap().pop_front().or_else(|| told.then(|| self.again.clone()));
        Ok(match next {
            Some(Value::String(s)) => Answer { text: s, cost: Some(0.0), ..Default::default() },
            Some(s) => Answer {
                calls: vec![Call { id: "c".into(), name: "act".into(), args: json!({"steps": s}) }],
                cost: Some(0.0),
                ..Default::default()
            },
            None => Answer { text: self.closing.clone(), cost: Some(0.0), ..Default::default() },
        })
    }
}

/// What the desk got, the reply and the outcome.
async fn run(said: String, controls: Vec<(Kind, String)>, ai: Ai, stuck: bool) -> (Vec<String>, String, String) {
    let d = FakeDesk::default();
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    *d.title.lock().unwrap() = Some("SC Board".into());
    *d.controls.lock().unwrap() = controls
        .into_iter()
        .enumerate()
        .map(|(i, (kind, name))| Item {
            n: i as u32 + 1,
            kind,
            name,
            value: (kind == Kind::Edit).then(String::new),
            area: [0, 0, 10, 10],
            enabled: true,
            on: None,
            password: false,
        })
        .collect();
    let desk = Arc::new(Rules { desk: d, stuck, ..Default::default() });
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let p = Planner {
        model: Arc::new(ai),
        vision: None,
        desk: desk.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "full"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    let r = p.run(&said, None, &mut |_| {}).await;
    let log = desk.log.lock().unwrap().clone();
    (log, r.reply, format!("{:?}", r.outcome))
}

fn press(n: u32) -> Value {
    json!({"target": {"number": n}, "action": {"do": "Press"}})
}
fn write(n: u32, t: &str) -> Value {
    json!({"target": {"number": n}, "action": {"do": {"SetText": t}}})
}
fn key(k: &str) -> Value {
    json!({"target": "nothing", "action": {"do": {"Keys": k}}})
}

#[tokio::test]
async fn a_task_goes_on_after_a_step_that_was_sent() {
    let board = || {
        let b = |n: &str| (Kind::Button, n.to_string());
        let e = |n: &str| (Kind::Edit, n.to_string());
        vec![b("Continue"), b("OK"), e("First name"), b("Save note"), e("Status"), b("Send"), b("Next"), e("Message")]
    };
    let expects =
        json!({"target": {"number": 4}, "action": {"do": "Press"}, "expect": {"Shows": {"control": "Status", "text": "Saved"}}});
    let cases = [
        (
            "press Continue, then write Maya in First name",
            json!([press(1), write(3, "Maya")]),
            "press Continue, write Maya in First name",
        ),
        ("press OK, then press Next", json!([press(2), press(7)]), "press OK, press Next"),
        ("press Continue, then press OK", json!([press(1), press(2)]), "press Continue, press OK"),
        ("write hello in Message and send it", json!([write(8, "hello"), press(6)]), "write hello in Message, press Send"),
        (
            "press Enter, then write Maya in First name",
            json!([key("enter"), write(3, "Maya")]),
            "key enter, write Maya in First name",
        ),
        (
            "press ctrl+b, then write Maya in First name",
            json!([key("ctrl+b"), write(3, "Maya")]),
            "key ctrl+b, write Maya in First name",
        ),
        ("press Save note, then press Next", json!([expects, press(7)]), "press Save note, press Next"),
    ];
    let mut all = tokio::task::JoinSet::new();
    for (said, steps, want) in cases {
        let ai = Ai {
            small: false,
            steps: Mutex::new([steps].into()),
            again: json!([press(1)]),
            closing: "Done.".into(),
            ..Ai::default()
        };
        all.spawn(async move { (said, want, run(format!("In SC Board, {said}"), board(), ai, false).await) });
    }
    let mut bad = vec![];
    while let Some(r) = all.join_next().await {
        let (said, want, (log, reply, outcome)) = r.unwrap();
        println!("{said:45} | {log:?} | {outcome} {reply:?}");
        if log.join(", ") != want || reply.contains("Not done") || reply.contains("so I stopped") || outcome != "Some(Done)" {
            bad.push(said);
        }
    }
    assert!(bad.is_empty(), "stopped at a step that went through: {bad:?}");
}

/// Nothing changes in the window after the press: said as not checked, never as not done, and pressed once.
#[tokio::test]
async fn a_send_nobody_saw_is_not_called_undone() {
    for small in [false, true] {
        let steps = if small { vec![] } else { vec![json!([write(1, "hello"), press(2)])] };
        // As the local AI answers: the order's steps, part by part.
        let list = common::part::list(&["write|Message|hello", "press|Send"]);
        let ai = Ai {
            small,
            steps: Mutex::new(steps.into()),
            again: json!([press(2)]),
            closing: "I pressed Send.".into(),
            script: Mutex::new([list].into()),
            ..Ai::default()
        };
        let board = vec![(Kind::Edit, "Message".into()), (Kind::Button, "Send".into())];
        let (log, reply, outcome) = run("In SC Board, write hello in Message and send it".into(), board, ai, true).await;
        println!("small {small}: {log:?} | {outcome} {reply:?}");
        assert_eq!(log, ["write hello in Message", "press Send"], "small {small}");
        let wrong = ["Not done", "could not do it", "Never send"].iter().any(|w| reply.contains(w));
        assert!(reply.contains("pressed Send") && !wrong, "small {small}: {reply}");
        assert_ne!(outcome, "Some(Done)", "nobody saw it go, small {small}");
    }
}

/// The local AI takes an order for a question and says "I pressed Send." with nothing pressed: the person never hears it.
#[tokio::test]
async fn words_alone_never_say_it_was_done() {
    let answer = || json!(json!({"outcome": "answer"}).to_string());
    for (said, claim) in [
        ("press the thing that sends it", "I pressed Send."),
        ("get this message out to Sam", "I've sent the message to Sam."),
        ("book a table for two at eight", "Sure! I have booked a table for two at 8 pm."),
    ] {
        let ai = Ai {
            small: true,
            steps: Mutex::new([answer(), json!(claim)].into()),
            again: json!([]),
            closing: "I could not do that here.".into(),
            ..Ai::default()
        };
        let board = vec![(Kind::Edit, "Message".into()), (Kind::Button, "Send".into())];
        let (log, reply, outcome) = run(said.into(), board, ai, false).await;
        println!("{said:35} | {log:?} | {outcome} {reply:?}");
        assert!(!log.is_empty() || !reply.contains(claim), "nothing was done, and the person hears: {reply}");
    }
}

#[tokio::test]
async fn an_order_is_done_once() {
    let mut all = tokio::task::JoinSet::new();
    for (said, button, closing) in [
        ("press the Add to cart button", "Add to cart", "I pressed Add to cart."),
        ("press the Add to cart button", "Add to cart", "I pressed it."),
        ("click Play", "Play", "Done, I clicked the button for you."),
        ("click Play", "Play", "Clicked."),
        ("save the note", "Save", "I pressed Save."),
        ("print the page", "Print", "I pressed Print."),
        ("print it", "Print", "I pressed it."),
        ("send the message", "Send", "I pressed Send."),
        ("send it", "Send", "I pressed it."),
        ("submit the form", "Submit", "I pressed Submit."),
    ] {
        for (small, stuck) in [(false, false), (true, false), (false, true), (true, true)] {
            all.spawn(async move {
                let (steps, again) = match small {
                    true => (vec![json!("window"), json!([{"number": 1, "do": "press"}])], json!([{"number": 1, "do": "press"}])),
                    false => (vec![json!([press(1)])], json!([press(1)])),
                };
                let ai = Ai { small, steps: Mutex::new(steps.into()), again, closing: closing.into(), ..Ai::default() };
                (said, closing, small, stuck, run(said.into(), vec![(Kind::Button, button.into())], ai, stuck).await)
            });
        }
    }
    let mut bad = vec![];
    while let Some(r) = all.join_next().await {
        let (said, closing, small, stuck, (log, reply, outcome)) = r.unwrap();
        println!("{said:30} {closing:36} small {small:5} stuck {stuck:5}: {} press(es) | {outcome} {reply:?}", log.len());
        if log.len() != 1 || reply.contains("but not") || reply.contains("Not done") {
            bad.push((said, closing, small, stuck, log.len()));
        }
    }
    assert!(bad.is_empty(), "not done exactly once: {bad:?}");
}
