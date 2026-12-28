//! r35d: music that really plays: the first Play that fits, pressed by fixed steps on our own pretend pages.
//! Hands' own list, searches with no AI, and the fixed phrases still reached end to end.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::desk::win;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report, Update};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::pc::{Pc, Place, What};
use sc_core::protocol::{Cmd, Item, Target};
use sc_core::step::Kind;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

/// An AI that keeps what it was asked and answers "Done." once.
#[derive(Default)]
struct Ai(Mutex<Vec<Request>>);

#[async_trait]
impl Model for Ai {
    fn name(&self) -> String {
        "ai".into()
    }
    async fn ask(&self, req: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.0.lock().unwrap().push(req.clone());
        Ok(Answer { text: "Done.".into(), cost: Some(0.0), ..Default::default() })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn planner(d: &Arc<FakeDesk>) -> (Planner, Arc<Ai>) {
    let ai = Arc::new(Ai::default());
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
    (p, ai)
}

fn desk() -> Arc<FakeDesk> {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    d
}

fn orders(d: &FakeDesk) -> Vec<Pc> {
    d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect()
}

/// The reply, and every update in order as text.
async fn run(p: &Planner, text: &str) -> (Report, Vec<String>) {
    let mut seen = vec![];
    let rep = p
        .run(text, None, &mut |u| match u {
            Update::Say(s) => seen.push(format!("say {s}")),
            Update::Stage(s, _) => seen.push(format!("stage {s}")),
            _ => {}
        })
        .await;
    (rep, seen)
}

fn item(n: u32, kind: Kind, name: &str) -> Item {
    Item { n, kind, name: name.into(), value: None, area: [0, 0, 10, 10], enabled: true, on: None, password: false }
}

/// A pretend page in window 40, titled as the place names it, with these controls.
fn page(d: &FakeDesk, title: &str, controls: Vec<Item>) {
    d.more.lock().unwrap().push(win(40, title, r"C:\Program Files\Google\Chrome\Application\chrome.exe", true));
    *d.controls.lock().unwrap() = controls;
}

fn pressed(d: &FakeDesk) -> Vec<u32> {
    d.sent()
        .into_iter()
        .filter_map(|c| match c {
            Cmd::Step { target: Target::Number(n), window: 40, .. } => Some(n),
            _ => None,
        })
        .collect()
}

/// "play drake on spotify": the search opens, "Play Drake" (not the bar's own "Play") is pressed, the player shows
/// "Pause Drake", and that is said; the AI is never asked.
#[tokio::test]
async fn play_on_spotify_ends_with_music() {
    let d = desk();
    page(&d, "Spotify - Search", vec![item(1, Kind::Button, "Play"), item(2, Kind::Button, "Play Drake")]);
    d.leads.lock().unwrap().push_back(("Play Drake".into(), Box::new(|c: &mut Vec<Item>| c[1].name = "Pause Drake".into())));
    let (p, ai) = planner(&d);
    let (rep, _) = run(&p, "play drake on spotify").await;
    assert_eq!(rep.reply, "Playing Drake on Spotify.");
    assert_eq!(pressed(&d), vec![2]);
    assert!(ai.0.lock().unwrap().is_empty(), "the AI was asked");
}

/// Not signed in, nothing found, who is watching: one honest sentence, never "Done.".
#[tokio::test]
async fn what_cannot_play_is_said() {
    for (text, title, controls, want) in [
        ("play drake on spotify", "Spotify", vec![item(5, Kind::Button, "Log in")], "asks you to log in"),
        ("play lofi beats on soundcloud", "SoundCloud", vec![item(7, Kind::Other, "No results for lofi beats")], "found nothing"),
        ("play stranger things on netflix", "Netflix", vec![item(4, Kind::Other, "Who's watching?")], "who is watching"),
    ] {
        let d = desk();
        page(&d, title, controls);
        let (p, ai) = planner(&d);
        let (rep, seen) = run(&p, text).await;
        assert!(rep.reply.contains(want) && !rep.reply.contains("Done"), "{text}: {} {seen:?} {:?}", rep.reply, d.sent());
        assert!(pressed(&d).is_empty(), "{text}");
        assert!(ai.0.lock().unwrap().is_empty(), "{text}: the AI was asked");
    }
}

/// "play drake" after "open spotify" plays in the same place; "pause", "next song" and "what is playing" never open
/// a search.
#[tokio::test]
async fn play_after_open_spotify_and_media_keys_still_win() {
    let d = desk();
    let (p, _) = planner(&d);
    run(&p, "open spotify").await;
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    d.log.lock().unwrap().clear();
    run(&p, "play drake").await;
    // Spotify is in the built-in program list until Hands' own list comes: its own search address.
    assert_eq!(orders(&d), vec![Pc::Open { what: What::Site("spotify:search:drake".into()), place: Place::default() }]);
    for text in ["pause", "next song", "what is playing"] {
        let d = desk();
        let (p, _) = planner(&d);
        run(&p, text).await;
        assert!(orders(&d).is_empty(), "{text}: {:?}", orders(&d));
    }
}

/// "rename this file": one question from code, no AI; the answer finishes the order the AI then gets.
#[tokio::test]
async fn a_missing_name_is_asked_and_the_answer_finishes_the_order() {
    let d = desk();
    let (p, ai) = planner(&d);
    let (rep, _) = run(&p, "rename this file").await;
    assert_eq!(rep.reply, "What should the new name be?");
    assert!(ai.0.lock().unwrap().is_empty(), "the AI was asked");
    run(&p, "notes.txt").await;
    let first = format!("{:?}", ai.0.lock().unwrap().first().map(|a| a.msgs.clone()));
    assert!(first.contains("rename this file to notes.txt"), "{first}");
    let (rep, _) = run(&p, "type my password").await;
    assert!(rep.reply.starts_with("I never type passwords"));
    let (rep, _) = run(&p, "type my email address").await;
    assert_eq!(rep.reply, "What is your email address? Shall I remember it?");
    let (rep, _) = run(&p, "never mind").await;
    assert_eq!(rep.reply, "Okay, I left it.");
    // r35o: the no is for "shall I remember it?"; the address is still typed.
    run(&p, "type my email address").await;
    let before = ai.0.lock().unwrap().len();
    run(&p, "No, it's sam@mail.com").await;
    let asked = format!("{:?}", ai.0.lock().unwrap().get(before).map(|a| a.msgs.clone()));
    assert!(asked.replace('\\', "").contains("type \"sam@mail.com\""), "{asked}");
}

/// A small AI that only corrects text.
#[derive(Default)]
struct Small(Mutex<Vec<Request>>);

#[async_trait]
impl Model for Small {
    fn name(&self) -> String {
        "small".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, req: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.0.lock().unwrap().push(req.clone());
        Ok(Answer { text: "The cat sat.".into(), cost: Some(0.0), ..Default::default() })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

/// "fix the typo in this sentence" with a small AI: the box is read, only its text goes to the AI, the fix is
/// written back and checked; the AI never types the request into it.
#[tokio::test]
async fn a_typo_is_fixed_by_fixed_steps() {
    let d = desk();
    d.controls.lock().unwrap()[0].value = Some("Teh cat sat.".into());
    let small = Arc::new(Small::default());
    let (mut p, _) = planner(&d);
    p.model = small.clone();
    let (rep, _) = run(&p, "fix the typo in this sentence").await;
    assert_eq!(d.controls.lock().unwrap()[0].value.as_deref(), Some("The cat sat."), "{}", rep.reply);
    assert!(rep.reply.contains("\"Teh\" is now \"The\""), "{}", rep.reply);
    let asks = small.0.lock().unwrap();
    assert_eq!(asks.len(), 1, "{asks:?}");
    assert!(asks[0].tools.is_empty() && format!("{:?}", asks[0].msgs).contains("Teh cat sat."));
}
