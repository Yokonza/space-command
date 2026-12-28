//! r33o: what was asked is never asked again. When the person's words order a kind of act and the AI picks the
//! target ("close the game"), it runs at both levels, politely, one per thing asked, and the receipt names it.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Approver, Kit};
use sc_core::pc::{Pc, What, WindowTo};
use sc_core::protocol::Cmd;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

struct Person(Mutex<usize>);

#[async_trait]
impl Approver for Person {
    async fn approve(&self, _: &str, _: &str) -> bool {
        *self.0.lock().unwrap() += 1;
        false
    }
}

/// An AI that makes these `pc` calls one by one, then answers.
struct Ai(Vec<Value>, Mutex<usize>);

#[async_trait]
impl Model for Ai {
    fn name(&self) -> String {
        "ai".into()
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let mut n = self.1.lock().unwrap();
        *n += 1;
        Ok(match self.0.get(*n - 1) {
            Some(a) => Answer {
                calls: vec![Call { id: n.to_string(), name: "pc".into(), args: a.clone() }],
                cost: Some(0.0),
                ..Default::default()
            },
            None => Answer { text: "Done.".into(), cost: Some(0.0), ..Default::default() },
        })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

async fn run(access: &str, text: &str, calls: Vec<Value>) -> (Vec<Pc>, usize, String) {
    let person = Arc::new(Person(Mutex::default()));
    let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), person.clone(), Arc::new(|_: &str, _: &Value| Ok(()))));
    let programs = ["Discord", "Steam", "Notepad", "Microsoft Word", "Google Chrome"];
    kit.pc.lock().unwrap().set_known(programs.map(String::from).to_vec(), vec![]);
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(Default::default());
    let p = Planner {
        model: Arc::new(Ai(calls, Mutex::new(0))),
        vision: None,
        desk: d.clone(),
        kit,
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": access}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    let r = p.run(text, None, &mut |_| {}).await;
    let sent = d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect();
    let asked = *person.0.lock().unwrap();
    (sent, asked, r.receipt.unwrap_or_default())
}

fn close(a: &str) -> Pc {
    Pc::Close { what: What::App(a.into()), force: false }
}

/// The three sentences, in both levels, and in Full after the AI read the window list: run, no question, named.
#[tokio::test]
async fn the_ai_picks_what_the_person_ordered_with_no_question() {
    let list = json!({"do": "what is open"});
    let cases = [
        ("close whatever uses the most memory", json!({"do": "close", "name": "steam"}), close("Steam")),
        // Force is not in the words: it closes politely.
        ("close the game", json!({"do": "end task", "name": "steam"}), close("Steam")),
        (
            "put the one I write in on the left",
            json!({"do": "left", "name": "word"}),
            Pc::Window { what: What::App("Microsoft Word".into()), to: WindowTo::Left },
        ),
    ];
    for access in ["standard", "full"] {
        for (text, call, want) in &cases {
            for read_first in [false, true] {
                let calls = if read_first { vec![list.clone(), call.clone()] } else { vec![call.clone()] };
                let (sent, asked, receipt) = run(access, text, calls).await;
                assert_eq!(sent, vec![want.clone()], "{access} {text} {read_first}");
                assert_eq!(asked, 0, "{access} {text}: asked");
                let name = if text.starts_with("put") { "Microsoft Word" } else { "Steam" };
                assert!(receipt.contains(name), "{receipt}");
            }
        }
    }
}

/// One target per thing asked: a second pick is beyond the request and takes the person's yes (here a no).
#[tokio::test]
async fn one_pick_per_thing_asked() {
    let calls = vec![json!({"do": "close", "name": "steam"}), json!({"do": "close", "name": "discord"})];
    let (sent, asked, _) = run("standard", "close the game", calls).await;
    assert_eq!(sent, vec![close("Steam")]);
    assert_eq!(asked, 1);
}
