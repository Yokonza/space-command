//! r32b: outsider bug hunt on browser pages (`same_print`, `own_turn`, `still_ours`, `here`, `led`, `ran`).

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Call, Cancel, Model, Msg, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Cmd, Item};
use sc_core::step::Kind;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Scripted {
    answers: Mutex<VecDeque<Answer>>,
    seen: Mutex<Vec<Request>>,
}

#[async_trait]
impl Model for Scripted {
    fn name(&self) -> String {
        "scripted".into()
    }
    async fn ask(&self, req: &Request, on_text: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.seen.lock().unwrap().push(req.clone());
        let a = self.answers.lock().unwrap().pop_front().ok_or("asked once too often")?;
        on_text(&a.text);
        Ok(a)
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn say(text: &str, calls: &[(&str, Value)]) -> Answer {
    Answer {
        text: text.into(),
        calls: calls
            .iter()
            .enumerate()
            .map(|(i, (n, a))| Call { id: format!("c{i}"), name: (*n).into(), args: a.clone() })
            .collect(),
        cost: Some(0.0),
        ..Default::default()
    }
}

fn planner(answers: Vec<Answer>) -> (Planner, Arc<Scripted>, Arc<FakeDesk>) {
    let model = Arc::new(Scripted { answers: Mutex::new(answers.into()), ..Default::default() });
    let desk = Arc::new(FakeDesk::default());
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let p = Planner {
        model: model.clone(),
        vision: None,
        desk: desk.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: true,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"overlay": {"text_size": 16}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    *desk.program.lock().unwrap() = Some("msedge.exe".into());
    (p, model, desk)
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

fn tab(n: u32, name: &str, on: bool) -> Item {
    Item { on: Some(on), ..ctl(n, Kind::Tab, name, None) }
}

fn steps(desk: &FakeDesk) -> usize {
    let sent = desk.sent();
    let switch =
        |t: &String| sent.iter().any(|c| matches!(c, Cmd::Begin { task, name, .. } if task == t && name.contains("front")));
    sent.iter().filter(|c| matches!(c, Cmd::Step { task, .. } if !switch(task))).count()
}

fn results(m: &Scripted) -> String {
    m.seen
        .lock()
        .unwrap()
        .iter()
        .flat_map(|r| r.msgs.clone())
        .filter_map(|m| if let Msg::Results(r) = m { Some(format!("{r:?}")) } else { None })
        .collect()
}

/// P1: a plain Enter (or any click) lets the task read and act on a tab someone else chose: `turned` skips the
/// check, though Enter never brings an already-open tab to the front.
#[tokio::test]
async fn enter_does_not_make_a_tab_someone_else_chose_ours() {
    let enter = json!({"steps": [{"target": {"number": 1}, "action": {"do": {"Keys": "Enter"}}}]});
    let (p, model, desk) = planner(vec![say("Pressing.", &[("act", enter)]), say("Done.", &[])]);
    let mut c = FakeDesk::default().controls.into_inner().unwrap();
    c.extend([tab(5, "Orders", true), tab(6, "Bank", false)]);
    let mut after = c.clone();
    let n = after.len();
    (after[n - 2].on, after[n - 1].on) = (Some(false), Some(true));
    *desk.controls.lock().unwrap() = c;
    *desk.person_changes.lock().unwrap() = Some(after);
    let rep = p.run("press Enter in the text box", None, &mut |_| {}).await;
    let seen = format!("{:?}", model.seen.lock().unwrap());
    assert!(!seen.contains("Bank\\\" [on]"), "the AI was shown the tab someone else chose: {rep:?}");
    assert!(rep.halted.is_some(), "{rep:?}");
}

/// P2: our own press in the same tab moved the page to another address (an Edit form): the private text the person
/// asked for is refused, though reread would have accepted that page as ours (`ran`).
#[tokio::test]
async fn private_text_after_our_own_press_in_the_same_tab() {
    let dir = std::env::temp_dir().join(format!("sc-r32b-private-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let notes = ("search_memory", json!({"query": "address"}));
    let act = json!({"steps": [
        {"target": {"number": 9}, "action": {"do": "Press"}},
        {"target": {"number": 5}, "action": {"do": {"SetText": "12 Larkspur Lane"}}},
    ]});
    let (mut p, _, desk) = planner(vec![say("Looking.", &[notes]), say("Typing.", &[("act", act)]), say("Done.", &[])]);
    let mut c = FakeDesk::default().controls.into_inner().unwrap();
    c.extend([
        ctl(5, Kind::Edit, "Address", Some("")),
        ctl(8, Kind::Edit, "Address and search bar", Some("shop.example/profile")),
        ctl(9, Kind::Button, "Edit", None),
        tab(10, "Profile", true),
    ]);
    let mut after = c.clone();
    after.iter_mut().find(|x| x.n == 8).unwrap().value = Some("shop.example/profile/edit".into());
    *desk.controls.lock().unwrap() = c;
    *desk.person_changes.lock().unwrap() = Some(after);
    let mut kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let m = sc_brain::memory::Memory::open(Some(&dir), &[]).unwrap();
    m.remember("My home address is 12 Larkspur Lane").ok();
    kit.memory = Some(Arc::new(m));
    p.kit = Arc::new(kit);
    let rep = p.run("Press Edit, then type my address from my notes into the address box", None, &mut |_| {}).await;
    let _ = std::fs::remove_dir_all(&dir);
    assert_eq!(steps(&desk), 2, "{rep:?}");
    assert!(rep.halted.is_none(), "{rep:?}");
}

/// P3: choosing a sort order in a drop-down loads the sorted page (new title and address). That choice is not a
/// `led` step, so the task's own result is called "another page, not by me" and the task stops.
#[tokio::test]
async fn a_drop_down_choice_that_loads_a_page_is_ours() {
    let choose = json!({"steps": [{"target": {"number": 11}, "action": {"do": {"SetText": "Price"}}}]});
    let (p, model, desk) = planner(vec![say("Sorting.", &[("act", choose)]), say("Sorted.", &[])]);
    let mut c = FakeDesk::default().controls.into_inner().unwrap();
    c.extend([
        ctl(8, Kind::Edit, "Address and search bar", Some("shop.example/laptops")),
        ctl(11, Kind::ComboBox, "Sort by", Some("Relevance")),
        tab(12, "Laptops - Shop", true),
        tab(13, "Mail", false),
    ]);
    let mut after = c.clone();
    after.iter_mut().find(|x| x.n == 8).unwrap().value = Some("shop.example/laptops?sort=price".into());
    after.iter_mut().find(|x| x.n == 11).unwrap().value = Some("Price".into());
    after.iter_mut().find(|x| x.n == 12).unwrap().name = "Laptops by price - Shop".into();
    *desk.controls.lock().unwrap() = c;
    *desk.person_changes.lock().unwrap() = Some(after);
    let rep = p.run("sort the laptops by Price", None, &mut |_| {}).await;
    assert_eq!(steps(&desk), 1, "{rep:?}");
    assert!(!results(&model).contains("Another page") && rep.halted.is_none(), "{rep:?}");
}
