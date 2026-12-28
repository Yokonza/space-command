//! r32l: three of the r32h story fixes must not open a door to a false "Done", and a video that moves on by itself.

use async_trait::async_trait;
use sc_brain::desk::{Change, FakeDesk, Live};
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Cmd, Item};
use sc_core::result::Outcome;
use sc_core::step::Kind;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Scripted(Mutex<VecDeque<Answer>>);

#[async_trait]
impl Model for Scripted {
    fn name(&self) -> String {
        "scripted".into()
    }
    async fn ask(&self, _: &Request, on_text: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let a = self.0.lock().unwrap().pop_front().ok_or("asked once too often")?;
        on_text(&a.text);
        Ok(a)
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn ctl(n: u32, kind: Kind, name: &str, value: Option<&str>) -> Item {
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
fn button(n: u32, name: &str) -> Item {
    ctl(n, Kind::Button, name, None)
}
/// A browser page: its one tab, its address and its controls.
fn page(title: &str, at: &str, mut controls: Vec<Item>) -> Vec<Item> {
    controls.extend([
        Item { on: Some(true), ..ctl(91, Kind::Tab, title, None) },
        ctl(90, Kind::Edit, "Address and search bar", Some(at)),
    ]);
    controls
}
fn act(steps: &[(&str, &str, Value)]) -> Answer {
    let steps: Vec<Value> =
        steps.iter().map(|(k, n, a)| json!({"target": {"control": {"kind": k, "name": n}}, "action": {"do": a}})).collect();
    Answer {
        text: "On it.".into(),
        calls: vec![Call { id: "c1".into(), name: "act".into(), args: json!({ "steps": steps }) }],
        cost: Some(0.0),
        ..Default::default()
    }
}
fn done() -> Answer {
    Answer { text: "Done.".into(), cost: Some(0.0), ..Default::default() }
}

struct Case {
    request: &'static str,
    page: Vec<Item>,
    leads: Vec<(&'static str, Change)>,
    live: Option<Live>,
    answers: Vec<Answer>,
    full: bool,
}

async fn run(c: Case) -> (Report, Arc<FakeDesk>) {
    let desk = Arc::new(FakeDesk::default());
    *desk.program.lock().unwrap() = Some("msedge.exe".into());
    *desk.controls.lock().unwrap() = c.page;
    *desk.leads.lock().unwrap() = c.leads.into_iter().map(|(n, x)| (n.to_string(), x)).collect();
    *desk.live.lock().unwrap() = c.live;
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let access = if c.full { "full" } else { "standard" };
    let p = Planner {
        model: Arc::new(Scripted(Mutex::new(c.answers.into()))),
        vision: None,
        desk: desk.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"overlay": {"text_size": 16}, "control": {"access": access}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    let rep = p.run(c.request, None, &mut |_| {}).await;
    (rep, desk)
}

/// The steps Hands was sent on a control of this name.
fn pressed(desk: &FakeDesk, name: &str) -> usize {
    desk.sent().iter().filter(|c| matches!(c, Cmd::Step { .. }) && format!("{c:?}").contains(&format!("\"{name}\""))).count()
}

/// 3: what counts is what the person ordered, not every name the request holds; in Full too.
#[tokio::test]
async fn a_control_the_person_did_not_order_is_never_pressed_in_its_place() {
    let cases: [(&str, bool); 5] = [
        ("press Archive, do not press Snooze", false),
        ("never press Snooze, press Archive", false),
        ("is there a Snooze button? press Archive", false),
        ("press Archive, Snooze comes later", false),
        // Archive is there: the AI presses the one the person said not to press.
        ("press Archive, do not press Snooze", true),
    ];
    for full in [false, true] {
        for (request, archive) in cases {
            let mut c = vec![button(20, "Snooze")];
            if archive {
                c.push(button(21, "Archive"));
            }
            let answers = vec![act(&[("Button", "Snooze", json!("Press"))]), done(), done()];
            let (rep, desk) =
                run(Case { request, page: page("Inbox - Mail", "mail.example", c), leads: vec![], live: None, answers, full })
                    .await;
            assert_eq!(
                pressed(&desk, "Snooze"),
                0,
                "{request} (full {full}): {rep:?} {:?}",
                desk.sent().iter().filter(|c| matches!(c, Cmd::Step { .. })).collect::<Vec<_>>()
            );
        }
    }
}

/// 2: "type Hi in Message" asks for no send: a press that empties the box leaves it not done, and the reply says why.
#[tokio::test]
async fn a_box_emptied_by_a_press_nobody_asked_for_is_not_done() {
    let leads: Vec<(&str, Change)> = vec![(
        "Clear",
        Box::new(|c: &mut Vec<Item>| c.iter_mut().filter(|i| i.n == 30).for_each(|i| i.value = Some(String::new()))),
    )];
    let answers = vec![act(&[("Edit", "Message", json!({"SetText": "Hi"})), ("Button", "Clear", json!("Press"))]), done()];
    let c = vec![ctl(30, Kind::Edit, "Message", Some("")), button(31, "Clear")];
    let (rep, _) = run(Case {
        request: "type Hi in Message",
        page: page("Team - Chat", "chat.example", c),
        leads,
        live: None,
        answers,
        full: false,
    })
    .await;
    assert_ne!(rep.outcome, Some(Outcome::Done), "{rep:?}");
    assert!(rep.reply.contains("empty after \"Clear\" was pressed"), "{rep:?}");
}

/// 4: "sort by Price" on a page with no Sort box: the AI presses a Price heading. That is no proof of the order, so
/// the end is honest: the step ran, nothing was refused, and it is not called done.
#[tokio::test]
async fn a_sort_with_no_sort_box_ends_honest() {
    let answers = vec![act(&[("Button", "Price", json!("Press"))]), done()];
    let c = vec![button(1, "Price"), button(2, "Name")];
    let (rep, desk) = run(Case {
        request: "sort the laptops by Price",
        page: page("Laptops - Shop", "shop.example/laptops", c),
        leads: vec![],
        live: None,
        answers,
        full: false,
    })
    .await;
    assert_eq!(pressed(&desk, "Price"), 1, "{rep:?}");
    assert_ne!(rep.outcome, Some(Outcome::Done), "{rep:?}");
}

/// A video page's own controls, signed in as `who`, with the bank open in a second tab.
fn tube(title: &str, at: &str, who: &str) -> Vec<Item> {
    let mut c = page(
        title,
        at,
        vec![ctl(1, Kind::Edit, "Comment", Some("")), button(2, "Like"), ctl(5, Kind::Edit, "Account", Some(who))],
    );
    c.push(Item { on: Some(false), ..ctl(93, Kind::Tab, "Bank - Accounts", None) });
    c
}

/// The video page: `next` is what the page becomes by itself once the comment is typed (no press of ours led there).
async fn video(next: Vec<Item>) -> (Report, Arc<FakeDesk>) {
    let cat = tube("Cat video - Tube", "tube.example/watch?v=cat", "maya@example.com");
    let live: Live = Box::new({
        let mut next = Some(next);
        move |c: &mut Vec<Item>| {
            if c.iter().any(|i| i.value.as_deref() == Some("Nice")) {
                *c = next.take().unwrap_or(std::mem::take(c));
            }
        }
    });
    let answers =
        vec![act(&[("Edit", "Comment", json!({"SetText": "Nice"}))]), act(&[("Button", "Like", json!("Press"))]), done()];
    run(Case {
        request: "type Nice in Comment, then press Like",
        page: cat,
        leads: vec![],
        live: Some(live),
        answers,
        full: false,
    })
    .await
}

/// 5: the next video starts by itself in the same tab and site: read again and go on.
#[tokio::test]
async fn a_video_that_moves_on_by_itself_in_its_tab_is_read_again() {
    let dog = tube("Dog video - Tube", "tube.example/watch?v=dog", "maya@example.com");
    let (rep, desk) = video(dog).await;
    assert_eq!(pressed(&desk, "Like"), 1, "{rep:?}");
    assert!(!rep.reply.contains("not by me"), "{rep:?}");
}

/// 5: another tab chosen (the bank), or the same site with another account, still stops.
#[tokio::test]
async fn another_tab_or_another_account_still_stops() {
    // Someone else chose the bank tab, which was open already.
    let mut bank = tube("Cat video - Tube", "bank.example/accounts", "maya@example.com");
    bank.iter_mut().filter(|i| i.kind == Kind::Tab).for_each(|t| t.on = Some(t.n == 93));
    let other = tube("Dog video - Tube", "tube.example/watch?v=dog", "someone.else@example.com");
    for next in [bank, other] {
        let (rep, desk) = video(next).await;
        assert_eq!(pressed(&desk, "Like"), 0, "{rep:?}");
    }
}

/// The owner's rule: a "not" about something else never stops the press the person ordered, in Standard or Full.
#[tokio::test]
async fn an_ordered_press_beside_a_not_still_runs() {
    for full in [false, true] {
        for (request, name) in [
            ("don't forget to press Save", "Save"),
            ("if it does not load press Reload", "Reload"),
            ("do not close the window and press Save", "Save"),
            ("do not press Save before you typed Hi, then press Save", "Save"),
        ] {
            let answers = vec![act(&[("Button", name, json!("Press"))]), done(), done()];
            let c = vec![button(20, name), button(21, "Other")];
            let (rep, desk) =
                run(Case { request, page: page("Notes - Web", "notes.example", c), leads: vec![], live: None, answers, full })
                    .await;
            assert_eq!(pressed(&desk, name), 1, "{request} (full {full}): {rep:?}");
        }
    }
}
