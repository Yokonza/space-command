//! r42: an order done in parts ("... and the same in sc notes") is one order: one budget, and every part's receipt.
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::result::Outcome;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

mod common;
#[path = "r38/world.rs"]
#[allow(dead_code)]
mod world;
use world::{Inner, World};

struct Quiet;

#[async_trait::async_trait]
impl Model for Quiet {
    fn name(&self) -> String {
        "test".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, _: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        Ok(Answer { text: "I cannot.".into(), cost: Some(0.01), ..Default::default() })
    }
}

async fn run(budget: Budget) -> (Report, Vec<bool>) {
    let fixtures: Value = serde_json::from_str(include_str!("r38_fixtures.json")).unwrap();
    let desk = World(Mutex::new(Inner::stage("two", &fixtures, None)));
    let desk = Arc::new(desk);
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let p = Planner {
        model: Arc::new(Quiet),
        vision: None,
        desk: desk.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget,
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "full"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    let r = p.run("write team lunch in the body of sc board and the same in sc notes", None, &mut |_| {}).await;
    let state = desk.0.lock().unwrap().state();
    let log = ["Board.Body", "Notes.Body"].map(|b| state[b] == "team lunch").to_vec();
    (r, log)
}

#[tokio::test]
async fn every_part_keeps_its_receipt_and_task() {
    let (r, log) = run(Budget::default()).await;
    assert_eq!((log.as_slice(), r.outcome), (&[true, true][..], Some(Outcome::Done)), "{log:?} {}", r.reply);
    assert_eq!(r.parts.len(), 2);
    assert_ne!(r.parts[0].task, r.parts[1].task);
    assert!(r.parts.iter().all(|p| p.outcome == Outcome::Done), "{:?}", r.parts);
    assert_eq!(r.task.as_ref(), Some(&r.parts[1].task));
    let receipt = r.receipt.unwrap();
    assert_eq!(receipt.matches("Done").count(), 2, "{receipt}");
}

#[tokio::test]
async fn the_parts_share_the_steps() {
    let (r, log) = run(Budget { max_steps: 1, ..Budget::default() }).await;
    assert_eq!(log, [true, false], "a second part with steps of its own: {log:?}");
    assert_ne!(r.outcome, Some(Outcome::Done), "{}", r.reply);
    // Each part keeps its own result, not the order's.
    let own: Vec<bool> = r.parts.iter().map(|p| p.outcome == Outcome::Done).collect();
    assert_eq!((own.first(), own.iter().skip(1).any(|d| *d)), (Some(&true), false), "{:?}", r.parts);
}
