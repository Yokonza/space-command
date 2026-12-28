//! r33g: an order with more behind it (the first part at once, the AI the rest), questions about the PC from
//! Hands' own list, searches with no AI, and the fixed phrases still reached end to end.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report, Update};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::pc::{Pc, Place, What};
use sc_core::protocol::Cmd;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};
use std::time::Instant;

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

/// "open notepad and write hello": Notepad opens and is said before the AI is asked; the AI is told it is done and
/// gets the rest, with the window list as it is now.
#[tokio::test]
async fn the_first_order_is_done_at_once_and_the_ai_gets_the_rest() {
    let d = desk();
    let (p, ai) = planner(&d);
    let t = Instant::now();
    let (_, seen) = run(&p, "open notepad and write hello").await;
    assert_eq!(orders(&d), vec![Pc::Open { what: What::App("Notepad".into()), place: Place::default() }]);
    let said = seen.iter().position(|s| s.starts_with("say Done: open Notepad")).expect("Hands' sentence said");
    let asked = seen.iter().position(|s| s.contains("asking") || s.contains("AI")).unwrap_or(usize::MAX);
    assert!(said < asked, "{seen:?}");
    let asks = ai.0.lock().unwrap();
    assert!(!asks.is_empty(), "the AI never got the rest");
    let first = format!("{:?}", asks[0].msgs.first());
    assert!(first.contains("Already done at once") && first.contains("Do only the rest: write hello"), "{first}");
    assert!(!asks[0].tools.is_empty() && asks[0].tools.iter().any(|t| t.name != "pc"), "only the pc tool for typing");
    println!("first order said after {:?}", t.elapsed());
}

/// Questions about the PC: one sentence from Hands' list of windows, no AI, no order.
#[tokio::test]
async fn questions_about_the_pc_are_answered_from_hands_list() {
    for (text, want) in [
        ("is notepad open", "Yes, Notepad is open"),
        ("is discord open?", "No, Discord is not open."),
        ("what is open right now", "Open now: Notepad"),
        ("which browsers are open", "No browser is open."),
        ("how many tabs do i have open", "No browser is in front, so I could not count tabs."),
    ] {
        let d = desk();
        let (p, ai) = planner(&d);
        let (rep, _) = run(&p, text).await;
        assert!(rep.reply.starts_with(want), "{text}: {}", rep.reply);
        assert!(ai.0.lock().unwrap().is_empty(), "{text}: the AI was asked");
        assert!(orders(&d).is_empty(), "{text}");
    }
}

/// A search is one address opened by Hands, the person's words in it, with no AI; "play" opens the results and
/// the AI starts the first video.
#[tokio::test]
async fn searches_need_no_ai_and_play_starts_the_first_video() {
    let d = desk();
    let (p, ai) = planner(&d);
    run(&p, "search youtube for lofi beats").await;
    let site = |u: &str| vec![Pc::Open { what: What::Site(u.into()), place: Place::default() }];
    assert_eq!(orders(&d), site("https://www.youtube.com/results?search_query=lofi+beats"));
    assert!(ai.0.lock().unwrap().is_empty());

    let d = desk();
    let (p, ai) = planner(&d);
    run(&p, "play lofi on youtube").await;
    assert_eq!(orders(&d), site("https://www.youtube.com/results?search_query=lofi"));
    let asks = ai.0.lock().unwrap();
    assert!(format!("{:?}", asks[0].msgs.first()).contains(sc_core::pc::PLAY));
}

/// Fixed phrases Hands already knows still reach it whole: "open settings", "open my downloads folder".
#[tokio::test]
async fn settings_and_the_downloads_folder_reach_hands() {
    for text in ["open settings", "open my downloads folder"] {
        let d = desk();
        let (p, ai) = planner(&d);
        run(&p, text).await;
        let sent = d.sent();
        let reached = sent.iter().any(|c| match c {
            Cmd::Instant { text: t, .. } => t == text,
            Cmd::Pc(Pc::Open { what: What::App(a), .. }) => a == "Settings",
            _ => false,
        });
        assert!(reached, "{text}: {sent:?}");
        assert!(ai.0.lock().unwrap().is_empty(), "{text}: the AI was asked");
    }
}

/// An AI that calls `pc` once to open Discord, then answers.
#[derive(Default)]
struct Eager(Mutex<usize>);

#[async_trait]
impl Model for Eager {
    fn name(&self) -> String {
        "eager".into()
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let mut n = self.0.lock().unwrap();
        *n += 1;
        let call = sc_brain::model::Call { id: "1".into(), name: "pc".into(), args: json!({"do": "open", "name": "discord"}) };
        Ok(match *n {
            1 => Answer { calls: vec![call], cost: Some(0.0), ..Default::default() },
            _ => Answer { text: "I left it.".into(), cost: Some(0.0), ..Default::default() },
        })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

/// Words that say no, ask, set a condition or leave a choice: the `pc` tool does nothing, whatever the AI chose.
#[tokio::test]
async fn the_pc_tool_never_acts_on_words_that_hold_back() {
    for text in ["dont open discord", "should i open discord", "if discord is closed open it", "discord or steam"] {
        let d = desk();
        let (mut p, _) = planner(&d);
        p.model = Arc::new(Eager::default());
        run(&p, text).await;
        assert!(orders(&d).is_empty(), "{text}: {:?}", orders(&d));
    }
    // The same AI on an open the rules did not understand acts: the person asked to open something.
    let d = desk();
    let (mut p, _) = planner(&d);
    p.model = Arc::new(Eager::default());
    run(&p, "open the chat thing").await;
    assert_eq!(orders(&d), vec![Pc::Open { what: What::App("Discord".into()), place: Place::default() }]);
}

/// r35a: "play lofi on youtube" on our own fake page of search results: the first video is pressed by fixed steps
/// (the ad and the filter link skipped), the player's page is seen in the address bar, and no AI is asked.
#[tokio::test]
async fn play_presses_the_first_video_without_the_ai() {
    use sc_core::protocol::{Act, Item, Target};
    use sc_core::step::{Action, Kind};
    let item = |n, kind, name: &str, value: &str, y| Item {
        n,
        kind,
        name: name.into(),
        value: Some(value.into()),
        area: [0, y, 10, 10],
        enabled: true,
        on: None,
        password: false,
    };
    let bar = |url: &str| item(1, Kind::Edit, "Address and search bar", url, 0);
    let d = desk();
    *d.controls.lock().unwrap() = vec![
        bar("youtube.com/results?search_query=lofi"),
        item(2, Kind::Link, "Sponsored: lofi headphones", "https://www.googleadservices.com/pagead/aclk?a=1", 90),
        item(3, Kind::Link, "Filters", "https://www.youtube.com/results?search_query=lofi&sp=1", 100),
        item(4, Kind::Link, "lofi hip hop radio", "https://www.youtube.com/watch?v=jfKfPfyJRdk", 200),
        item(5, Kind::Link, "Chill lofi mix", "https://www.youtube.com/watch?v=abc", 300),
    ];
    *d.person_changes.lock().unwrap() = Some(vec![bar("youtube.com/watch?v=jfKfPfyJRdk")]);
    let (p, ai) = planner(&d);
    let (rep, _) = run(&p, "play lofi on youtube").await;
    let pressed: Vec<Target> = d
        .sent()
        .into_iter()
        .filter_map(|c| match c {
            Cmd::Step { target, action: Act::Do(Action::Press), .. } => Some(target),
            _ => None,
        })
        .collect();
    assert_eq!(pressed, vec![Target::Number(4)], "{}", rep.reply);
    assert!(rep.reply.contains("Playing lofi hip hop radio"), "{}", rep.reply);
    assert!(ai.0.lock().unwrap().is_empty(), "no AI was needed");
}
