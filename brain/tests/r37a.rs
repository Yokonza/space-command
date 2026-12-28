//! r37a: the small AI does the whole order, sees the window for words about it, and reaches every tool.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, Msg, OnText, Part, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Act, Cmd, Item, Target};
use sc_core::step::{Action, Kind};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

mod common;
use common::part::ByPart;

#[derive(Default)]
struct Small {
    answers: Mutex<VecDeque<String>>,
    seen: Mutex<Vec<Request>>,
    by_part: ByPart,
}

#[async_trait]
impl Model for Small {
    fn name(&self) -> String {
        "small".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, req: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.seen.lock().unwrap().push(req.clone());
        if let Some(text) = common::part::parts(req, &self.answers).or_else(|| self.by_part.answer(req, &self.answers)) {
            return Ok(Answer { text, cost: Some(0.0), ..Default::default() });
        }
        let text = self.answers.lock().unwrap().pop_front().ok_or("asked once too often")?;
        Ok(Answer { text, cost: Some(0.0), ..Default::default() })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn setup(answers: &[&str]) -> (Planner, Arc<FakeDesk>, Arc<Small>) {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    let ai = Arc::new(Small::default());
    ai.answers.lock().unwrap().extend(answers.iter().map(|a| a.to_string()));
    let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(()))));
    let p = Planner {
        model: ai.clone(),
        vision: None,
        desk: d.clone(),
        kit,
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "standard"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    (p, d, ai)
}

async fn run(p: &Planner, text: &str) -> Report {
    p.run(text, None, &mut |_| {}).await
}

fn text_of(r: &Request) -> String {
    r.msgs
        .iter()
        .map(|m| match m {
            Msg::User(p) => p.iter().filter_map(|x| if let Part::Text(t) = x { Some(t.as_str()) } else { None }).collect(),
            _ => String::new(),
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn steps(d: &FakeDesk) -> Vec<(Target, Act)> {
    d.sent()
        .into_iter()
        .filter_map(|c| if let Cmd::Step { target, action, .. } = c { Some((target, action)) } else { None })
        .collect()
}

/// r38b: the list of steps for an order of two parts, with one of them left out.
const LIST: &str = r#"{"steps": [{"do": "write", "control": "Text editor", "text": "buy milk"}]}"#;

/// Point 1: a decided step that leaves part of the order undone is followed by a second decision with a fresh look,
/// "Done so far" and only what is left; the order ends done (order 24 of compare40 said "Not done: save it").
#[tokio::test]
async fn what_is_not_done_yet_is_decided_again() {
    let (p, d, ai) = setup(&[
        r#"{"outcome": "window", "control": "Text editor [box]", "text": "buy milk"}"#,
        LIST,
        r#"{"steps": [{"do": "press", "control": "Save"}]}"#,
    ]);
    let rep = run(&p, "type buy milk, then save it").await;
    let seen = ai.seen.lock().unwrap();
    assert_eq!(seen.len(), 4, "a decision, the parts of the order, the first part, the second part: {}", rep.reply);
    let second = text_of(&seen[3]);
    assert!(second.contains("Done already: type buy milk") && second.ends_with("The part to do now: save it"), "{second}");
    assert!(second.contains("holds \"buy milk\""), "a fresh look: {second}");
    let s = steps(&d);
    assert!(s.iter().any(|(t, a)| *t == Target::Number(4) && *a == Act::Do(Action::Press)), "{s:?}");
    assert!(!rep.reply.contains("Not done"), "{}", rep.reply);
}

/// Point 1: never the same step twice; a round that changes nothing ends the rounds.
#[tokio::test]
async fn the_same_step_is_never_taken_twice() {
    let w = r#"{"outcome": "window", "control": "Save", "text": ""}"#;
    let (p, d, ai) =
        setup(&[r#"{"outcome": "window", "control": "Text editor [box]", "text": "buy milk"}"#, LIST, LIST, w, w, w]);
    run(&p, "type buy milk, then save it").await;
    let presses = steps(&d).iter().filter(|(_, a)| *a == Act::Do(Action::Press)).count();
    assert!(presses <= 1 && ai.seen.lock().unwrap().len() <= 5, "{presses}");
}

fn status_window(d: &FakeDesk) {
    let item = |n, kind, name: &str, value: Option<&str>| Item {
        n,
        kind,
        name: name.into(),
        value: value.map(String::from),
        area: [0, 0, 10, 10],
        enabled: true,
        on: None,
        password: false,
    };
    *d.controls.lock().unwrap() = vec![
        item(1, Kind::Edit, "Field", Some("")),
        item(2, Kind::Other, "Status: 3 items waiting", None),
        item(3, Kind::Button, "Save", None),
    ];
}

/// Point 2: words about the window get what it shows, marked as information, with no tools; the answer is not a
/// question back (orders 31 and 32).
#[tokio::test]
async fn words_about_the_window_see_the_window() {
    let (p, d, ai) = setup(&[r#"{"outcome": "answer"}"#, "It says 3 items waiting."]);
    status_window(&d);
    let rep = run(&p, "what does the small status text next to the field box say?").await;
    let seen = ai.seen.lock().unwrap();
    assert_eq!(seen.len(), 2, "{}", rep.reply);
    let words = text_of(&seen[1]);
    assert!(words.contains("3 items waiting") && words.contains("information only"), "{words}");
    assert!(seen[1].tools.is_empty());
    assert!(rep.reply.contains("3 items waiting"), "{}", rep.reply);
}

/// Point 2: with "What it may see: Nothing" the window never goes with the words.
#[tokio::test]
async fn words_never_see_a_window_the_person_hid() {
    let (mut p, d, ai) = setup(&[r#"{"outcome": "answer"}"#, "I cannot see it."]);
    p.settings = json!({"control": {"access": "standard"}, "privacy": {"send_screen": "never"}});
    status_window(&d);
    run(&p, "what does the small status text next to the field box say?").await;
    let seen = ai.seen.lock().unwrap();
    assert!(seen.iter().all(|r| !text_of(r).contains("3 items waiting")));
}

/// Point 3: outcome "more" leaves the request to the full path, with its tools (order 30 pressed a backdrop).
#[tokio::test]
async fn more_reaches_the_tools() {
    let (p, _d, ai) = setup(&[r#"{"outcome": "more"}"#, "I looked."]);
    run(&p, "remind me to call mum at five").await;
    let seen = ai.seen.lock().unwrap();
    let schema = seen[0].format.as_ref().expect("a schema").to_string();
    assert!(schema.contains("\"more\""), "{schema}");
    assert!(seen.len() >= 2 && !seen[1].tools.is_empty(), "{}", seen.len());
}

fn list_window(d: &FakeDesk) {
    let item = |n, kind, name: &str| Item {
        n,
        kind,
        name: name.into(),
        value: None,
        area: [0, 0, 10, 10],
        enabled: true,
        on: None,
        password: false,
    };
    let mut c: Vec<Item> = (1..=40).map(|k| item(k, Kind::ListItem, &format!("Row {k}"))).collect();
    c.push(item(41, Kind::Button, "Save"));
    *d.controls.lock().unwrap() = c;
}

/// Point 4: a fixed path never ends an order the AI could do: a misheard name ("roe 37") is the one it sounds like,
/// and with an AI the order goes on to it (order 36 said "There is no "roe 37" here").
#[tokio::test]
async fn a_misheard_name_is_not_the_end() {
    let (p, d, _ai) = setup(&[r#"{"outcome": "window", "control": "Row 37", "text": ""}"#]);
    list_window(&d);
    let rep = run(&p, "select roe 37 in the list").await;
    let s = steps(&d);
    assert!(s.iter().any(|(t, _)| *t == Target::Number(37)), "{s:?} {}", rep.reply);
    assert!(!rep.reply.contains("There is no"), "{}", rep.reply);
}

/// Point 4: a name that is not there goes on to the AI; a press in its place is still refused.
#[tokio::test]
async fn a_name_not_there_goes_on_to_the_ai() {
    let (p, d, ai) = setup(&[r#"{"outcome": "window", "control": "Save", "text": ""}"#]);
    let rep = run(&p, "press publish").await;
    assert!((1..=3).contains(&ai.seen.lock().unwrap().len()), "{} calls: {}", ai.seen.lock().unwrap().len(), rep.reply);
    assert!(steps(&d).is_empty() && rep.reply.contains("publish"), "{}", rep.reply);
}

/// Point 1: what fixed steps did first is never done again (the save pressed but not proven is said as not checked).
#[tokio::test]
async fn what_fixed_steps_did_is_not_done_again() {
    let (p, d, ai) = setup(&[r#"{"outcome": "window", "control": "Text editor [box]", "text": "buy milk"}"#]);
    let rep = run(&p, "write 'buy milk' in the text editor and save it").await;
    let writes = steps(&d).iter().filter(|(_, a)| matches!(a, Act::Do(Action::SetText(_)))).count();
    assert_eq!(writes, 1, "{:?}", steps(&d));
    assert!(ai.seen.lock().unwrap().is_empty() && rep.reply.contains("I could not check that it was saved."), "{}", rep.reply);
}

// ---- r38b ----

fn wrap_on(d: &FakeDesk) {
    status_window(d);
    d.controls.lock().unwrap().push(Item {
        n: 4,
        kind: Kind::CheckBox,
        name: "Wrap lines".into(),
        value: None,
        area: [0, 90, 10, 100],
        enabled: true,
        on: Some(true),
        password: false,
    });
}

/// r38b point 1: a question never changes anything ("is wrap lines on?" switched it off), whatever the AI decides.
#[tokio::test]
async fn a_question_never_acts() {
    for decided in [
        r#"{"outcome": "window", "control": "Wrap lines", "text": ""}"#,
        r#"{"outcome": "do", "orders": [{"action": "close", "target": "this"}]}"#,
        r#"{"outcome": "ask", "text": "Which one?"}"#,
    ] {
        let (p, d, ai) = setup(&[decided, "Yes, Wrap lines is on."]);
        wrap_on(&d);
        let rep = run(&p, "is wrap lines on or off?").await;
        assert!(steps(&d).is_empty() && !d.sent().iter().any(|c| matches!(c, Cmd::Pc(_))), "{:?}", d.sent());
        assert!(rep.reply.contains("Yes, Wrap lines is on."), "{}", rep.reply);
        let seen = ai.seen.lock().unwrap();
        assert!(text_of(&seen[1]).contains("Wrap lines: check box, on"), "{}", text_of(&seen[1]));
    }
}

/// r38b point 2: "I cannot see your screen" is asked once more with the facts; said twice, it is no answer.
#[tokio::test]
async fn blind_words_are_asked_once_more() {
    let blind = "I don't have access to your screen.";
    let (p, d, ai) = setup(&[r#"{"outcome": "answer"}"#, blind, "Yes, it is on."]);
    wrap_on(&d);
    let rep = run(&p, "is wrap lines on or off?").await;
    assert_eq!(rep.reply.trim(), "Yes, it is on.");
    assert_eq!((ai.seen.lock().unwrap().len(), rep.verdict()), (3, None));
    let (p, d, _) = setup(&[r#"{"outcome": "answer"}"#, blind, blind]);
    wrap_on(&d);
    let rep = run(&p, "is wrap lines on or off?").await;
    assert!(!rep.reply.contains("access") && rep.verdict() == Some("not done"), "{}", rep.reply);
}

/// r38b point 5: a value the window does not show is no answer; one it shows, or the sum asked for, is.
#[tokio::test]
async fn a_made_up_value_is_no_answer() {
    let (p, d, _) = setup(&[r#"{"outcome": "answer"}"#, "There are 7 items waiting.", "There are 9 items waiting."]);
    status_window(&d);
    let rep = run(&p, "how many items are waiting?").await;
    assert!(!rep.reply.contains('7') && !rep.reply.contains('9') && rep.verdict() == Some("not done"), "{}", rep.reply);
    let (p, d, _) = setup(&[r#"{"outcome": "answer"}"#, "There are 3 items waiting."]);
    status_window(&d);
    let rep = run(&p, "how many items are waiting?").await;
    assert!(rep.reply.contains('3') && rep.verdict().is_none(), "{}", rep.reply);
}

/// r38b point 5: a question back is asked, "I could not" is not done.
#[tokio::test]
async fn a_question_back_is_not_done() {
    let (p, _d, _) = setup(&[r#"{"outcome": "ask", "text": "Which one do you mean?"}"#]);
    assert_eq!(run(&p, "sort out the thing").await.verdict(), Some("asked"));
    let (p, _d, _) = setup(&[r#"{"outcome": "refuse", "text": "I cannot do that from a PC."}"#]);
    assert_eq!(run(&p, "wash the car").await.verdict(), Some("not done"));
}

fn board(d: &FakeDesk) {
    let item = |n, kind, name: &str, value: Option<&str>, on| Item {
        n,
        kind,
        name: name.into(),
        value: value.map(String::from),
        area: [0, 0, 10, 10],
        enabled: true,
        on,
        password: false,
    };
    *d.title.lock().unwrap() = Some("SC Board".into());
    *d.controls.lock().unwrap() = vec![
        item(1, Kind::Document, "Body", Some(""), None),
        item(2, Kind::Edit, "City", Some("Oslo"), None),
        item(3, Kind::Button, "Save note", None, None),
        item(4, Kind::Button, "Bold", None, None),
        item(5, Kind::CheckBox, "Wrap lines", None, Some(false)),
    ];
    d.more.lock().unwrap().push(sc_core::protocol::Win {
        window: 20,
        title: "Bill - Personal - Microsoft Edge".into(),
        program: "msedge.exe".into(),
        front: false,
        administrator: false,
        area: [0, 0, 100, 100],
        ours: false,
    });
    let texts = ["Invoice number: ", "INV-2207", "Customer: Nadia"];
    let items = texts.iter().enumerate().map(|(k, t)| item(k as u32 + 1, Kind::Other, t, None, None)).collect();
    d.others.lock().unwrap().push((20, items));
}

fn value(d: &FakeDesk, n: u32) -> String {
    d.controls.lock().unwrap().iter().find(|c| c.n == n).and_then(|c| c.value.clone()).unwrap_or_default()
}

/// r38b point 3: a value of another window is read and typed by our code; the AI only says which one.
#[tokio::test]
async fn a_value_goes_from_one_window_to_another() {
    let (p, d, ai) = setup(&[
        r#"{"steps": [{"do": "copy", "control": "Body", "from": "Bill: Invoice number"}, {"do": "press", "control": "Save note"}]}"#,
    ]);
    board(&d);
    let rep = run(&p, "type the invoice number from the bill page into sc board's body and save it").await;
    assert_eq!(value(&d, 1), "INV-2207", "{}", rep.reply);
    assert!(steps(&d).iter().any(|(t, _)| *t == Target::Number(3)), "{:?}", steps(&d));
    let seen = ai.seen.lock().unwrap();
    assert!(text_of(&seen[1]).contains("Other windows: Bill"), "{}", text_of(&seen[1]));
    // Who names the order's parts sees the order and the names of the controls, and no other window.
    assert!(!text_of(&seen[0]).contains("INV-2207") && !text_of(&seen[0]).contains("Nadia"), "{}", text_of(&seen[0]));
    // The AI said which value; our code read it.
    assert!(seen.iter().all(|r| !text_of(r).contains("INV-2207") || text_of(r).contains("holds \"INV-2207\"")));
    assert!(!rep.reply.starts_with("Done."), "{}", rep.reply);
}

/// r38b point 4: "undo it", "clear it" and "close it" mean what was just used.
#[tokio::test]
async fn every_part_is_a_step_and_it_is_what_was_just_used() {
    let (p, d, _) = setup(&[
        r#"{"steps": [{"do": "write", "control": "City", "text": "Rome"}, {"do": "undo"}, {"do": "tick", "control": "Wrap lines"}, {"do": "close"}]}"#,
    ]);
    board(&d);
    let rep = run(&p, "in sc board write Rome in city, undo it, tick wrap lines and then close it").await;
    assert_eq!(value(&d, 2), "Oslo", "{}", rep.reply);
    let s = format!("{:?}", steps(&d));
    assert!(s.contains("SetSwitch(true)") && s.ends_with("Do(Window(Close)))]"), "{s}");
    assert_eq!(rep.outcome, Some(sc_core::result::Outcome::Done), "{}", rep.reply);
}

/// r38b point 4: words nobody said are never written, and the part left out is named.
#[tokio::test]
async fn words_nobody_said_are_not_written() {
    let (p, d, _) = setup(&[
        r#"{"steps": [{"do": "write", "control": "Body", "text": "Dear Sir"}]}"#,
        r#"{"outcome": "ask", "text": "What should the body say?"}"#,
    ]);
    board(&d);
    let rep = run(&p, "in sc board make the body nice and then clear it").await;
    assert_eq!(value(&d, 1), "");
    assert!(steps(&d).is_empty() && rep.reply.ends_with('?'), "{}", rep.reply);
}

/// r38b point 5: what a file says is never made up; nothing read it, so that is said.
#[tokio::test]
async fn a_file_nobody_read_is_not_quoted() {
    let (p, _, _) = setup(&[r#"{"outcome": "more"}"#, "It says: Total budget 5000."]);
    let rep = run(&p, "why is budget.txt so long").await;
    assert!(!rep.reply.contains("5000") && rep.verdict() == Some("not done"), "{} {:?}", rep.reply, rep.verdict());
}
