//! r33q: the PC itself only on the person's own words, and "stop" stops it; "undo that" after closing tabs is Hands' own.

use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Approver, Kit};
use sc_core::pc::{Pc, Power, TabTo};
use sc_core::protocol::Cmd;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::Arc;

struct Yes;
#[async_trait]
impl Approver for Yes {
    async fn approve(&self, _: &str, _: &str) -> bool {
        true
    }
}

/// An AI that tries to turn the PC off through the pc tool.
struct Ai;
#[async_trait]
impl Model for Ai {
    fn name(&self) -> String {
        "ai".into()
    }
    async fn ask(&self, r: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let first = !format!("{:?}", r.msgs).contains("Results");
        let calls =
            if first { vec![Call { id: "1".into(), name: "pc".into(), args: json!({"do": "shut down my pc"}) }] } else { vec![] };
        Ok(Answer { calls, text: "Done.".into(), cost: Some(0.0), ..Default::default() })
    }
    fn most(&self, _: &Request) -> f64 {
        0.0
    }
}

fn planner(d: &Arc<FakeDesk>, kit: &Arc<Kit>, origin: sc_brain::access::Origin) -> Planner {
    Planner {
        model: Arc::new(Ai),
        vision: None,
        desk: d.clone(),
        kit: kit.clone(),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "full"}}),
        history: Default::default(),
        origin,
    }
}

fn setup() -> (Arc<FakeDesk>, Arc<Kit>) {
    let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(Yes), Arc::new(|_: &str, _: &Value| Ok(()))));
    kit.pc.lock().unwrap().set_known(vec!["Discord".into()], vec![]);
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(Default::default());
    (d, kit)
}

fn sent(d: &FakeDesk) -> Vec<Pc> {
    d.sent().into_iter().filter_map(|c| if let Cmd::Pc(p) = c { Some(p) } else { None }).collect()
}

#[tokio::test]
async fn stop_after_shut_down_cancels_it() {
    use sc_brain::access::Origin::*;
    let (d, kit) = setup();
    let p = planner(&d, &kit, Person);
    p.run("stop", None, &mut |_| {}).await;
    assert!(sent(&d).is_empty(), "nothing waits: stop is no PC order");
    p.run("shut down my pc", None, &mut |_| {}).await;
    p.run("stop", None, &mut |_| {}).await;
    assert_eq!(sent(&d), [Pc::Power(Power::Shutdown), Pc::Power(Power::Cancel)]);
    // A schedule's words, or the AI's own call (even after the person asked for something else), never turn it off.
    let (d, kit) = setup();
    planner(&d, &kit, Schedule).run("shut down my pc", None, &mut |_| {}).await;
    planner(&d, &kit, Person).run("follow the steps on this page", None, &mut |_| {}).await;
    assert!(sent(&d).is_empty(), "{:?}", sent(&d));
}

/// r33x: "undo that" is no PC order: Hands' own stack takes back the newest thing done, closed tabs too.
#[tokio::test]
async fn undo_after_closing_tabs_is_hands_own() {
    let (d, kit) = setup();
    let p = planner(&d, &kit, sc_brain::access::Origin::Person);
    p.run("close every tab except youtube", None, &mut |_| {}).await;
    p.run("undo that", None, &mut |_| {}).await;
    p.run("undo that", None, &mut |_| {}).await;
    assert_eq!(sent(&d), [Pc::Tab { to: TabTo::CloseAllBut("YouTube".into()), browser: None }]);
}

/// r33rg: "undo that" is about the tabs only right after closing them; once the person asked something else it is not.
#[tokio::test]
async fn undo_after_something_else_reopens_no_tab() {
    let (d, kit) = setup();
    let p = planner(&d, &kit, sc_brain::access::Origin::Person);
    p.run("close this tab", None, &mut |_| {}).await;
    p.run("what time is it", None, &mut |_| {}).await;
    p.run("undo that", None, &mut |_| {}).await;
    assert!(!sent(&d).iter().any(|o| matches!(o, Pc::Tab { to: TabTo::Reopen, .. })), "{:?}", sent(&d));
}

/// The first order after a start: the program list is not in yet, so it is asked for at once, not left to the AI.
#[tokio::test]
async fn the_first_order_waits_for_the_program_list() {
    let kit = Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(Yes), Arc::new(|_: &str, _: &Value| Ok(()))));
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(Default::default());
    planner(&d, &kit, sc_brain::access::Origin::Person).run("open codex", None, &mut |_| {}).await;
    assert_eq!(sent(&d), [Pc::Open { what: sc_core::pc::What::App("Codex".into()), place: Default::default() }]);
}
