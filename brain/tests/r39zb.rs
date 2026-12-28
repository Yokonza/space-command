//! r39zb: a search worded as a question that names its site is done; "this" said, with the program's name chosen by
//! the AI, is the window in front.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::pc::{Pc, What, WindowTo};
use sc_core::protocol::Cmd;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

struct Small(Mutex<VecDeque<String>>);

#[async_trait]
impl Model for Small {
    fn name(&self) -> String {
        "small".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let text = self.0.lock().unwrap().pop_front().ok_or("asked once too often")?;
        Ok(Answer { text, cost: Some(0.0), ..Default::default() })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

/// The PC orders sent when the AI decides `order` for `said` with a window titled `title` in front.
async fn sent(title: &str, said: &str, order: Value) -> Vec<Pc> {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    *d.title.lock().unwrap() = Some(title.into());
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let programs = ["Notepad", "Discord", "Google Chrome"].map(String::from).to_vec();
    kit.pc.lock().unwrap().set_known(programs, vec![]);
    let decided = json!({"outcome": "do", "orders": [order]}).to_string();
    let p = Planner {
        model: Arc::new(Small(Mutex::new([decided, "It is there.".into()].into()))),
        vision: None,
        desk: d.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "standard"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    p.run(said, None, &mut |_| {}).await;
    d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect()
}

fn search(site: &str, words: &str) -> Value {
    json!({"action": "search", "target": site, "words": words})
}

#[tokio::test]
async fn a_question_to_a_site_is_a_search_there() {
    let got = sent("Untitled - Notepad", "what does youtube have on bread", search("YouTube", "bread")).await;
    assert!(
        matches!(&got[..], [Pc::Open { what: What::Site(a), .. }] if a.contains("youtube") && a.contains("bread")),
        "{got:?}"
    );
}

#[tokio::test]
async fn a_question_about_the_window_in_front_stays_a_question() {
    for (title, said, words) in [
        ("Bread - YouTube - Google Chrome", "what does youtube have on bread", "bread"),
        ("Bread - Google Chrome", "what does this youtube page say about bread", "bread"),
        ("Bread - Google Chrome", "what is the youtube video on the screen about", "video"),
        ("Bread - Google Chrome", "is youtube playing bread", "bread"),
        ("Bread - Google Chrome", "what is in my youtube list", "list"),
        // The AI's own search, on a site nobody named.
        ("Untitled - Notepad", "what is bread made of", "bread"),
    ] {
        let got = sent(title, said, search("YouTube", words)).await;
        assert!(got.is_empty(), "{said}: {got:?}");
    }
    let close = json!({"action": "close", "target": "Discord"});
    assert!(sent("Untitled - Notepad", "is discord open", close).await.is_empty());
}

#[tokio::test]
async fn this_thing_is_the_window_in_front() {
    let order = |a: &str, t: &str| json!({"action": a, "target": t});
    let got = sent("Untitled - Notepad", "put this thing on the left", order("snap_left", "Notepad")).await;
    assert!(matches!(&got[..], [Pc::Window { what: What::This, to: WindowTo::Left }]), "{got:?}");
    for (said, o) in [
        // Not the one in front, no "this" said, or a close: asked back as before.
        ("put this thing on the left", order("snap_left", "Discord")),
        ("put the thing on the left", order("snap_left", "Notepad")),
        ("get rid of this thing", order("close", "Notepad")),
    ] {
        let got = sent("Untitled - Notepad", said, o).await;
        assert!(got.is_empty(), "{said}: {got:?}");
    }
}
