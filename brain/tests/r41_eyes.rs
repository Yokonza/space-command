//! r41: an AI with eyes acts on what it sees. All three tests fail on 4eafee1f.
use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Call, Cancel, Model, Msg, OnText, Part, Request};
use sc_brain::planner::{Budget, Mode, Planner, Report};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Act, Button, Cmd, Item, Target};
use sc_core::result::{Outcome, Proof, StepResult};
use sc_core::step::Kind;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

struct Ai {
    name: &'static str,
    small: bool,
    answers: Mutex<VecDeque<Answer>>,
    asked: Mutex<Vec<Request>>,
}

#[async_trait]
impl Model for Ai {
    fn name(&self) -> String {
        self.name.into()
    }
    fn small(&self) -> bool {
        self.small
    }
    async fn ask(&self, r: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.asked.lock().unwrap().push(r.clone());
        self.answers.lock().unwrap().pop_front().ok_or("asked once too often".into())
    }
}

fn text(t: &str) -> Answer {
    Answer { text: t.into(), cost: Some(0.0), ..Default::default() }
}

fn act(steps: Value) -> Answer {
    Answer { calls: vec![Call { id: "c1".into(), name: "act".into(), args: json!({"steps": steps}) }], ..text("") }
}

fn player() -> Vec<Item> {
    vec![Item {
        n: 1,
        kind: Kind::Button,
        name: "Library".into(),
        value: None,
        area: [0, 0, 10, 10],
        enabled: true,
        on: None,
        password: false,
    }]
}

fn planner(model: Arc<dyn Model>, desk: Arc<FakeDesk>) -> Planner {
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    Planner {
        model,
        vision: None,
        desk,
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: true,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "full"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    }
}

async fn run(said: &str, name: &'static str, small: bool, answers: Vec<Answer>) -> (Report, Vec<(Target, Act)>, Vec<Request>) {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    *d.title.lock().unwrap() = Some("My player".into());
    *d.controls.lock().unwrap() = player();
    // What Hands says of a click on a spot: sent, with nothing to check it by.
    *d.script.lock().unwrap() = [StepResult::Seen(Proof::Sent)].into();
    let ai = Arc::new(Ai { name, small, answers: Mutex::new(answers.into()), asked: Mutex::default() });
    let r = planner(ai.clone(), d.clone()).run(said, None, &mut |_| {}).await;
    let steps =
        d.sent().into_iter().filter_map(|c| if let Cmd::Step { target, action, .. } = c { Some((target, action)) } else { None });
    let asked = ai.asked.lock().unwrap().clone();
    (r, steps.collect(), asked)
}

fn click() -> Act {
    Act::Click { button: Button::Left, times: 1 }
}

/// "window" is no decision, so the order goes on to the full path (r35s). The picture is 100 x 50 pixels.
#[tokio::test]
async fn a_small_ai_presses_what_it_sees_but_has_no_number() {
    let place = text(r#"{"shown": true, "x": 500, "y": 200}"#);
    let answers =
        vec![text("window"), act(json!([{"do": "press", "on": "the round play button"}])), place, text("I pressed it.")];
    let (r, steps, asked) = run("press the round play button", "qwen3.5-4b", true, answers).await;
    assert_eq!(
        steps,
        [(Target::Point { shot: "s1".into(), x: 50, y: 10 }, click())],
        "500, 200 of 1000 in a picture of 100 x 50"
    );
    assert_eq!((r.outcome, r.halted.as_deref()), (Some(Outcome::Done), None), "{}", r.reply);
    let Msg::User(parts) = &asked[2].msgs[0] else { panic!() };
    assert!(matches!(parts[0], Part::Image { .. }) && asked[2].tools.is_empty(), "one short question with the picture");
    assert!(format!("{parts:?}").contains("the round play button"));
}

#[tokio::test]
async fn what_the_picture_does_not_show_is_not_clicked() {
    let gone = text(r#"{"shown": false, "x": 0, "y": 0}"#);
    let answers = vec![
        text("window"),
        act(json!([{"do": "press", "on": "the round play button"}])),
        gone,
        text("I do not see a play button."),
    ];
    let (r, steps, asked) = run("press the round play button", "qwen3.5-4b", true, answers).await;
    assert!(steps.is_empty(), "{steps:?}");
    assert!(format!("{:?}", asked[3].msgs).contains("the picture does not show"), "the AI is told why");
    assert_ne!(r.outcome, Some(Outcome::Done));
    // What the person did not ask for is not looked for either: no picture question at all.
    let answers = vec![text("window"), act(json!([{"do": "press", "on": "the Buy now button"}])), text("I did not press it.")];
    let (_, steps, asked) = run("press the round play button", "qwen3.5-4b", true, answers).await;
    assert!(steps.is_empty() && asked.len() == 3, "{steps:?}");
}

#[tokio::test]
async fn a_place_on_the_grid_is_clicked_in_pixels() {
    let at =
        json!([{"target": {"point": {"shot": "s1", "x": 500, "y": 200}}, "action": {"click": {"button": "left", "times": 1}}}]);
    for (name, want) in [("qwen3-vl:32b", (50, 10)), ("gpt-5", (500, 200))] {
        let (_, steps, asked) = run("click the red circle", name, false, vec![act(at.clone()), text("Clicked.")]).await;
        assert_eq!(steps.first().map(|s| s.0.clone()), Some(Target::Point { shot: "s1".into(), x: want.0, y: want.1 }), "{name}");
        let told = format!("{:?}", asked[0].msgs);
        assert_eq!(told.contains("a grid from 0 to 1000"), name.starts_with("qwen"), "{name} is told how to give a place");
    }
}
