//! r46: an order over two programs, typed into our bar or with a window in front.

use async_trait::async_trait;
use sc_brain::desk::{Desk, FakeDesk, win};
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Act, Cmd, Item, Reply};
use sc_core::result::Outcome;
use sc_core::step::{Action, Kind, WindowAction};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

mod common;
use common::part::ByPart;

#[derive(Default)]
struct Small {
    answers: Mutex<VecDeque<String>>,
    by_part: ByPart,
    /// It finds no value in the other window.
    lost: bool,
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
        // Which line of the other window it is.
        let (line, value) = if self.lost { ("", "") } else { ("Name: Nadia Rahman", "Nadia Rahman") };
        let value = || json!({"line": line, "value": value}).to_string();
        let asked = req.system.starts_with("Give the one value").then(value);
        let text = asked.or_else(|| common::part::parts(req, &self.answers)).or_else(|| self.by_part.answer(req, &self.answers));
        let text = match text {
            Some(t) => t,
            None => self.answers.lock().unwrap().pop_front().ok_or("asked once too often")?,
        };
        Ok(Answer { text, cost: Some(0.0), ..Default::default() })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn item(n: u32, kind: Kind, name: &str) -> Item {
    let value = matches!(kind, Kind::Edit | Kind::Document).then(String::new);
    Item { n, kind, name: name.into(), value, area: [0, 0, 10, 10], enabled: true, on: None, password: false }
}

const FORM: &str = "Hotel desk";
const LIST: &str = "Vintora - Orders";

/// The form (window 7) and the list (window 30), one over the other. Our own bar is in front of both until one is brought
/// to the front, or it is not there.
struct Two {
    desk: Arc<FakeDesk>,
    list_on_top: bool,
    front: AtomicU64,
}

#[async_trait]
impl Desk for Two {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        let inner = if let Cmd::In { ask, .. } = &cmd { ask } else { &cmd };
        if let Cmd::Step { window, action: Act::Do(Action::Window(WindowAction::Front)), .. } = inner {
            self.front.store(*window, SeqCst);
        }
        let mut r = self.desk.call(cmd).await?;
        if let Reply::Windows(ws) = &mut r {
            ws.retain(|w| w.window != 9);
            ws.sort_by_key(|w| (w.window == 30) != self.list_on_top);
            ws.iter_mut().for_each(|w| w.front = w.window == self.front.load(SeqCst));
        }
        Ok(r)
    }
}

fn setup(list: &str, list_on_top: bool, bar: bool, lost: bool, answers: &[String]) -> (Planner, Arc<FakeDesk>) {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    *d.title.lock().unwrap() = Some(FORM.into());
    *d.controls.lock().unwrap() = vec![item(1, Kind::Edit, "Guest"), item(2, Kind::Edit, "Notes"), item(3, Kind::Button, "Save")];
    d.more.lock().unwrap().push(win(30, list, "chrome.exe", false));
    let lines =
        vec![item(1, Kind::Other, "Name: Nadia Rahman"), item(2, Kind::Other, "Total: 41.50"), item(3, Kind::Button, "Print")];
    d.others.lock().unwrap().push((30, lines));
    let front = AtomicU64::new(if bar {
        0
    } else if list_on_top {
        30
    } else {
        7
    });
    let ai = Arc::new(Small { lost, ..Default::default() });
    ai.answers.lock().unwrap().extend(answers.iter().cloned());
    let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(()))));
    let p = Planner {
        model: ai,
        vision: None,
        desk: Arc::new(Two { desk: d.clone(), list_on_top, front }),
        kit,
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "standard"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    (p, d)
}

async fn run(p: &Planner, text: &str) -> Report {
    p.run(text, None, &mut |_| {}).await
}

/// What stands in the Guest box at the end.
fn guest(d: &FakeDesk) -> String {
    d.controls.lock().unwrap()[0].value.clone().unwrap_or_default()
}

/// The AI's step: `text` for the Guest box, out of the other window `from` or of none.
fn writes(text: &str, from: &str) -> String {
    json!({"steps": [{"do": "write", "control": "Guest", "text": text, "from": from}]}).to_string()
}

/// The order from one start: what the Guest box holds then, whether the list was read, and the report.
async fn told(
    list: &str,
    list_on_top: bool,
    bar: bool,
    lost: bool,
    said: &str,
    text: &str,
    from: &str,
) -> (String, bool, Report) {
    let first = json!({"outcome": "window", "control": "Guest [box]", "text": text}).to_string();
    let mut answers = vec![first.clone(), writes(text, from), writes(text, from), first];
    if !list_on_top && !from.is_empty() {
        answers.insert(0, json!({"from": from}).to_string());
    }
    let (p, d) = setup(list, list_on_top, bar, lost, &answers);
    let rep = run(&p, said).await;
    let read = d.sent().iter().any(|c| format!("{c:?}").contains("Read { window: Some(30)"));
    (guest(&d), read, rep)
}

/// Words that say which text is meant are never typed for it, and it is not called done.
#[tokio::test]
async fn words_that_point_are_not_typed() {
    for (said, text, from) in [
        ("write the number into guest", "the number", ""),
        ("write that name into guest", "that name", ""),
        ("write it into guest", "it", ""),
        ("put the phone number into guest", "the phone number", ""),
        ("take the name from vintora and write it into guest", "it", LIST),
        ("take the name from the orders and write that name into guest", "that name", LIST),
    ] {
        for bar in [false, true] {
            // The list has a name, and the AI does not find it.
            let (p, d) = {
                let first = json!({"outcome": "window", "control": "Guest [box]", "text": text}).to_string();
                let mut answers = vec![first.clone(), writes(text, from), writes(text, from), first];
                if !from.is_empty() {
                    answers.insert(0, json!({"from": from}).to_string());
                }
                let (p, d) = setup(LIST, false, bar, true, &answers);
                d.others.lock().unwrap()[0].1.remove(0);
                (p, d)
            };
            let rep = run(&p, said).await;
            assert_eq!(guest(&d), "", "{said}, bar {bar}: {}", rep.reply);
            assert!(rep.outcome != Some(Outcome::Done) && !rep.reply.is_empty(), "{said}, bar {bar}: {}", rep.reply);
        }
    }
}

/// The same words as a text of their own are typed as ever.
#[tokio::test]
async fn a_real_text_with_such_words_is_typed() {
    for (said, text) in [
        ("write 'that name' into guest", "that name"),
        ("write \"the number\" into guest", "the number"),
        ("write that name is wrong into guest", "that name is wrong"),
        ("write The Number into guest", "The Number"),
        ("write into guest: the number", "the number"),
        ("write the number 7 into guest", "the number 7"),
        ("write name into guest", "name"),
        ("search for the time in guest", "the time"),
    ] {
        for bar in [false, true] {
            let (guest, _, rep) = told(LIST, false, bar, false, said, text, "").await;
            assert_eq!(guest, text, "{said}, bar {bar}: {}", rep.reply);
        }
    }
}

/// Seen: "jot down the invoice no and what we owe them" and "just the price into my note" put those words in the note.
#[tokio::test]
async fn words_that_describe_the_text_are_not_typed() {
    for (said, text) in [
        ("jot down the total and what we owe them in guest", "what we owe them"),
        ("how much was the rice cooker? just the price into guest", "just the price"),
        ("how much was the rice cooker? just the price into guest", "how much was the rice cooker?"),
        ("put the price of the rice cooker into guest", "the price of the rice cooker"),
        ("write down how many we sold in guest", "how many we sold"),
    ] {
        for bar in [false, true] {
            let (guest, _, rep) = told(LIST, false, bar, true, said, text, "").await;
            assert_eq!(guest, "", "{said}, bar {bar}: {}", rep.reply);
            assert!(rep.outcome != Some(Outcome::Done) && !rep.reply.is_empty(), "{said}, bar {bar}: {}", rep.reply);
        }
    }
    // The person's own words: in quotes, after "write", or no description at all.
    for (said, text) in [
        ("write what we owe them into guest", "what we owe them"),
        ("put 'just the price' into guest", "just the price"),
        ("put what a day into guest", "what a day"),
        ("put just kidding into guest", "just kidding"),
        ("type how much is the room? into guest", "how much is the room?"),
    ] {
        for bar in [false, true] {
            let (guest, _, rep) = told(LIST, false, bar, false, said, text, "").await;
            assert_eq!(guest, text, "{said}, bar {bar}: {}", rep.reply);
        }
    }
}
