//! Idea 3 bench: tokens per task and planning time on a scripted SC Board whose Hands numbers controls by place,
//! as real Hands does, and where some presses add controls (a banner on top, a new row, more options).
//! The fake model knows numbers only from what it was shown (full readings and diffs).
//! `cargo test -p sc-brain --test diff_bench -- --nocapture` prints the numbers for brain/REPORT-diff.md.

use async_trait::async_trait;
use sc_brain::desk::{Desk, win};
use sc_brain::model::{Answer, Call, Cancel, Model, Msg, OnText, Part, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::protocol::{Act, Cmd, Item, Reply, Target};
use sc_core::result::{Finished, Outcome, Proof, StepResult, outcome};
use sc_core::step::{Action, Expect, Kind};
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const BOARD: u64 = 7;

fn item(kind: Kind, name: &str, value: Option<&str>, on: Option<bool>) -> Item {
    Item { n: 0, kind, name: name.into(), value: value.map(String::from), area: [0; 4], enabled: true, on, password: false }
}

struct World {
    controls: Vec<Item>,
    read: u64,
    /// The reading Hands' numbers point into.
    last: Vec<Item>,
    tries: Vec<Finished>,
}

impl World {
    fn new() -> Self {
        let mut c = vec![
            item(Kind::Edit, "Title", Some(""), None),
            item(Kind::Document, "Body", Some("old text"), None),
            item(Kind::Button, "Bold", None, None),
            item(Kind::Button, "Save note", None, None),
            item(Kind::CheckBox, "Wrap lines", None, Some(false)),
            item(Kind::Edit, "First name", Some(""), None),
            item(Kind::Edit, "City", Some(""), None),
            item(Kind::Edit, "Phone", Some(""), None),
            item(Kind::Button, "Show more", None, None),
            item(Kind::Button, "Add row", None, None),
        ];
        c.extend((1..=30).map(|i| item(Kind::ListItem, &format!("Row {i}"), None, Some(false))));
        c.push(item(Kind::Other, "Status", Some("Ready"), None));
        Self { controls: c, read: 0, last: vec![], tries: vec![] }
    }
    fn get(&self, name: &str) -> Option<&Item> {
        self.controls.iter().find(|c| c.name == name)
    }
    fn val(&self, name: &str) -> &str {
        self.get(name).and_then(|c| c.value.as_deref()).unwrap_or("")
    }
    fn on(&self, name: &str) -> bool {
        self.get(name).and_then(|c| c.on) == Some(true)
    }

    fn step(&mut self, read: Option<u64>, target: Target, action: Act, expect: Option<Expect>, n: u32) -> StepResult {
        let needs = match &expect {
            Some(Expect::TextIs(_) | Expect::SwitchIs(_)) => Proof::ResultChecked,
            _ => Proof::Sent,
        };
        let r = self.apply(read, target, action, expect);
        if !matches!(r, StepResult::Refused(_)) {
            self.tries.push(Finished { n, needs, result: r.clone() });
        }
        r
    }

    fn apply(&mut self, read: Option<u64>, target: Target, action: Act, expect: Option<Expect>) -> StepResult {
        let name = match target {
            Target::Number(_) if read != Some(self.read) => {
                return StepResult::Refused("the screen was read again since, so that number may point at something else".into());
            }
            Target::Number(n) => match self.last.get((n as usize).wrapping_sub(1)) {
                Some(c) => c.name.clone(),
                None => return StepResult::DidNotHappen(format!("there is no number {n}")),
            },
            Target::Control { name, .. } => name,
            _ => return StepResult::DidNotHappen("no target".into()),
        };
        let Some(i) = self.controls.iter().position(|c| c.name == name) else {
            return StepResult::DidNotHappen("no such control".into());
        };
        let c = &mut self.controls[i];
        match action {
            Act::Do(Action::SetText(t)) if c.value.is_some() => {
                c.value = Some(t.clone());
                match expect {
                    Some(Expect::TextIs(w)) if w != t => StepResult::Unknown("the text is different".into()),
                    _ => StepResult::Seen(Proof::ResultChecked),
                }
            }
            Act::Do(Action::SetSwitch(on)) if c.on.is_some() => {
                c.on = Some(on);
                StepResult::Seen(Proof::ResultChecked)
            }
            Act::Do(Action::Select) if c.on.is_some() => {
                c.on = Some(true);
                StepResult::Seen(Proof::ResultChecked)
            }
            Act::Do(Action::Press) => {
                let at = |w: &World, n: &str| w.controls.iter().position(|c| c.name == n).unwrap_or(0);
                match name.as_str() {
                    "Save note" => {
                        self.controls.insert(0, item(Kind::Other, "Saved just now.", None, None));
                        self.controls.last_mut().unwrap().value = Some("Saved".into());
                    }
                    "Add row" => {
                        let i = at(self, "Row 1");
                        self.controls.insert(i, item(Kind::ListItem, "Row new", None, Some(false)));
                    }
                    "Show more" => {
                        let i = at(self, "Show more") + 1;
                        for (k, o) in ["Option A", "Option B", "Option C", "Option D"].iter().enumerate() {
                            self.controls.insert(i + k, item(Kind::CheckBox, o, None, Some(false)));
                        }
                    }
                    _ => {}
                }
                StepResult::Seen(Proof::ScreenChanged)
            }
            _ => StepResult::DidNotHappen("that does not fit this control".into()),
        }
    }
}

struct Hands(Mutex<World>);

#[async_trait]
impl Desk for Hands {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        // Hands' window lists are tested in desk.rs and hands; this world has one window.
        let cmd = match cmd {
            Cmd::In { ask, .. } => *ask,
            Cmd::Scope { .. } => return Ok(Reply::Done),
            c => c,
        };
        let mut w = self.0.lock().unwrap();
        Ok(match cmd {
            Cmd::Windows => Reply::Windows(vec![win(BOARD, "SC Board", "scboard.exe", true)]),
            Cmd::Read { .. } => {
                w.read += 1;
                let controls: Vec<Item> =
                    w.controls.iter().enumerate().map(|(i, c)| Item { n: i as u32 + 1, ..c.clone() }).collect();
                w.last = controls.clone();
                Reply::Controls { read: w.read, window: BOARD, title: "SC Board".into(), program: "scboard.exe".into(), controls }
            }
            Cmd::Step { read, target, action, expect, n, .. } => Reply::Step(w.step(read, target, action, expect, n)),
            Cmd::LookAgain { .. } => Reply::Settled(false),
            Cmd::End { planned, .. } => Reply::Ended { outcome: outcome(&w.tries, planned as usize), receipt: "r".into() },
            Cmd::Routines => Reply::Routines(vec![]),
            Cmd::Instant { .. } => Reply::Instant(None),
            Cmd::Confirm { .. } => Reply::Answer(false),
            _ => Reply::Done,
        })
    }
}

/// One step a person would write: what to do, on which control by name.
#[derive(Clone)]
enum Do {
    Write(&'static str, &'static str),
    Switch(&'static str, bool),
    Press(&'static str),
    Select(&'static str),
}

/// An honest model that does one step per turn and knows numbers only from the text it was sent.
struct Stepper {
    plan: Mutex<Vec<Do>>,
    /// Characters of every request's conversation, as a provider would be sent them.
    chars: Mutex<usize>,
    asks: Mutex<usize>,
}

fn texts(req: &Request) -> Vec<String> {
    let mut out = vec![];
    for m in &req.msgs {
        match m {
            Msg::User(parts) => out.extend(parts.iter().filter_map(|p| match p {
                Part::Text(t) => Some(t.clone()),
                _ => None,
            })),
            Msg::Results(rs) => out.extend(rs.iter().map(|(_, t)| t.clone())),
            Msg::Assistant { text, calls, .. } => {
                out.push(text.clone());
                out.extend(calls.iter().map(|c| c.args.to_string()));
            }
        }
    }
    out
}

/// The number a model would use for a name: the last line that showed it.
fn number(req: &Request, name: &str) -> Option<u32> {
    let mut at = HashMap::new();
    for t in texts(req) {
        for l in t.lines() {
            let l = l.trim().trim_start_matches("changed: ").trim_start_matches("new: ");
            let (gone, l) = match l.strip_prefix("gone: ") {
                Some(r) => (true, r),
                None => (false, l),
            };
            let Some((n, rest)) = l.split_once(' ') else { continue };
            let Ok(n) = n.parse::<u32>() else { continue };
            let Some(q) = rest.find('"') else { continue };
            let Some(end) = rest[q + 1..].find('"') else { continue };
            let nm = &rest[q + 1..q + 1 + end];
            if gone {
                at.remove(nm);
            } else {
                at.insert(nm.to_string(), n);
            }
        }
    }
    at.get(name).copied()
}

#[async_trait]
impl Model for Stepper {
    fn name(&self) -> String {
        "stepper".into()
    }
    async fn ask(&self, req: &Request, on_text: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        *self.asks.lock().unwrap() += 1;
        // The system text is the same each call (and cached); only the conversation is counted.
        *self.chars.lock().unwrap() += texts(req).iter().map(String::len).sum::<usize>();
        let next = {
            let mut p = self.plan.lock().unwrap();
            (!p.is_empty()).then(|| p.remove(0))
        };
        let Some(d) = next else {
            on_text("Done.");
            return Ok(Answer { text: "Done.".into(), cost: Some(0.0), ..Default::default() });
        };
        let name = match &d {
            Do::Write(n, _) | Do::Switch(n, _) | Do::Press(n) | Do::Select(n) => *n,
        };
        let target = number(req, name).map_or(json!({"kind": "Button", "name": name}), |n| json!({"number": n}));
        let step: Value = match d {
            Do::Write(_, t) => json!({"target": target, "action": {"do": {"SetText": t}}, "expect": {"TextIs": t}}),
            Do::Switch(_, on) => json!({"target": target, "action": {"do": {"SetSwitch": on}}, "expect": {"SwitchIs": on}}),
            Do::Press(_) => json!({"target": target, "action": {"do": "Press"}}),
            Do::Select(_) => json!({"target": target, "action": {"do": "Select"}}),
        };
        let call = Call { id: "c1".into(), name: "act".into(), args: json!({"steps": [step]}) };
        Ok(Answer { text: String::new(), calls: vec![call], cost: Some(0.0), ..Default::default() })
    }
}

struct Task {
    text: &'static str,
    plan: Vec<Do>,
    done: fn(&World) -> bool,
}

fn tasks() -> Vec<Task> {
    use Do::*;
    vec![
        Task {
            text: "In SC Board, fill in First name: Maya, City: Dhaka, Phone: 5550142.",
            plan: vec![Write("First name", "Maya"), Write("City", "Dhaka"), Write("Phone", "5550142")],
            done: |w| w.val("First name") == "Maya" && w.val("City") == "Dhaka" && w.val("Phone") == "5550142",
        },
        Task {
            text: "In SC Board, press Save note, then write 'hi' in Title.",
            plan: vec![Press("Save note"), Write("Title", "hi")],
            done: |w| w.val("Title") == "hi" && w.val("Status") == "Saved",
        },
        Task {
            text: "In SC Board, press Show more, then turn on Option C.",
            plan: vec![Press("Show more"), Switch("Option C", true)],
            done: |w| w.on("Option C") && !w.on("Option A"),
        },
        Task {
            text: "In SC Board, press Add row, then select Row 12 in the list.",
            plan: vec![Press("Add row"), Select("Row 12")],
            done: |w| w.on("Row 12") && !w.on("Row 11") && !w.on("Row new"),
        },
        Task {
            text: "In SC Board, turn on Wrap lines, write 'the train leaves at nine' in the Body box, then press Bold.",
            plan: vec![Switch("Wrap lines", true), Write("Body", "the train leaves at nine"), Press("Bold")],
            done: |w| w.on("Wrap lines") && w.val("Body") == "the train leaves at nine",
        },
        Task {
            text: "In SC Board, fill in Title: A, City: B, First name: C, Phone: D, press Save note, then select Row 3 in the list.",
            plan: vec![
                Write("Title", "A"),
                Write("City", "B"),
                Write("First name", "C"),
                Write("Phone", "D"),
                Press("Save note"),
                Select("Row 3"),
            ],
            done: |w| {
                w.val("Title") == "A"
                    && w.val("City") == "B"
                    && w.val("First name") == "C"
                    && w.val("Phone") == "D"
                    && w.on("Row 3")
            },
        },
    ]
}

/// Per task: truly done, ended Done, characters sent to the AI, AI calls, time in the brain.
async fn run(t: &Task) -> (bool, bool, usize, usize, Duration) {
    let world = Arc::new(Hands(Mutex::new(World::new())));
    let model = Arc::new(Stepper { plan: Mutex::new(t.plan.clone()), chars: Mutex::new(0), asks: Mutex::new(0) });
    let p = Planner {
        model: model.clone(),
        vision: None,
        desk: world.clone(),
        kit: Arc::new(Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())))),
        mode: Mode::Act,
        budget: Budget { max_calls: 12, ..Budget::default() },
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    let start = Instant::now();
    let rep = p.run(t.text, None, &mut |_| {}).await;
    let took = start.elapsed();
    let w = world.0.lock().unwrap();
    let chars = *model.chars.lock().unwrap();
    let asks = *model.asks.lock().unwrap();
    eprintln!("  {:?} {}: {:?} \"{}\"", (t.done)(&w), t.text, rep.outcome, rep.reply);
    ((t.done)(&w), rep.outcome == Some(Outcome::Done), chars, asks, took)
}

#[tokio::test]
async fn diff_bench_tokens_per_task() {
    let ts = tasks();
    let (mut truly, mut done, mut chars, mut asks, mut took) = (0, 0, 0, 0, Duration::ZERO);
    for t in &ts {
        let (a, b, c, n, d) = run(t).await;
        truly += a as usize;
        done += b as usize;
        chars += c;
        asks += n;
        took += d;
    }
    let tokens = chars / 4 / ts.len();
    eprintln!(
        "diff bench: {truly}/{} truly done, {done} ended Done, ~{tokens} conversation tokens per task, {asks} AI calls, brain {:.1} ms per task",
        ts.len(),
        took.as_secs_f64() * 1000.0 / ts.len() as f64
    );
    assert_eq!(truly, ts.len(), "every task truly done");
    assert_eq!(done, ts.len(), "every task ends Done");
    // Measured 2026-12-18: whole window after each step ~4586, place-keyed diff ~2542, kind-and-name diff ~2139.
    assert!(tokens < 2300, "a step sends only what changed: {tokens}");
}
