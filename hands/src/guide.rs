//! Guide mode that teaches: one step at a time, watched through fresh readings until the person
//! has done it. It only reads; it never acts. The person may take another route: a step whose
//! goal comes to hold during the lesson is done, in any order, and a step whose control is gone ends the lesson
//! as `Lost`. A step counts only for a change the person made while the lesson ran (review 7 #15): a goal that
//! already held is not credited, nor is a press credited for a later goal, nor the rest of one press's effect.

use sc_core::protocol::{Act, Button, Item, Target};
use sc_core::step::{Action, Kind};
use serde_json::Value;

/// What shows that the person did a step.
#[derive(Debug, Clone, PartialEq)]
enum Want {
    Text(String),
    On(bool),
    /// Anything else in the window changed (a press, a key, a scroll).
    Change,
}

#[derive(Debug, Clone)]
struct Lesson {
    /// The control, as kind, name and where it was. None: nothing to point at (keys, open an app).
    control: Option<(Kind, String, [i32; 4])>,
    label: String,
    want: Want,
    done: bool,
    /// The plan named a control that is not in the window: the lesson is lost, never shown as "here".
    gone: bool,
    /// The control's state at the last look, and whether the goal held then: only a new state counts.
    last: Option<(Option<String>, Option<bool>)>,
    held: bool,
    /// A place on screen without a control (a picture point): shown as it is.
    fixed: Option<[i32; 4]>,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Seen {
    /// Show step `i` (from 1) of `of`: where its control is now, if it has one, and a short label.
    Show {
        area: Option<[i32; 4]>,
        label: String,
        i: usize,
        of: usize,
    },
    Finished,
    /// The control of the current step is no longer in the window: the person went another way.
    Lost(String),
}

pub struct Guide {
    steps: Vec<Lesson>,
    /// The reading when the current step began, to see a change.
    base: Vec<Item>,
    /// A change seen for a press step, counted once the next reading is the same (the window settled).
    settling: Option<Vec<Item>>,
    missing: u32,
    /// Idea 11: the steps are other guesses for one step. Each is shown in turn; the first one done ends it.
    either: bool,
    tick: usize,
}

/// Polls each guess of an `either` guide stays shown (2 s at the app's 400 ms).
const CYCLE: usize = 5;

/// Readings in a row without the control before the step counts as lost (a redraw can hide it once).
const LOST_AFTER: u32 = 3;

impl Guide {
    /// `plan`: the planner's guide steps (`target`, `action`, and `area`, `kind`, `name` from the reading the AI saw).
    /// `now`: a fresh reading of the same window. A numbered target is matched by what it was (kind and name,
    /// nearest its place) or its exact place, never by number alone: a fresh reading may number differently.
    pub fn new(plan: &Value, now: &[Item]) -> Guide {
        let steps = plan
            .as_array()
            .into_iter()
            .flatten()
            .map(|s| {
                let area: Option<[i32; 4]> = serde_json::from_value(s["area"].clone()).ok();
                let named = match serde_json::from_value::<Target>(s["target"].clone()) {
                    Ok(Target::Number(_)) => match (serde_json::from_value::<Kind>(s["kind"].clone()), s["name"].as_str()) {
                        (Ok(k), Some(n)) => Some(Some((k, n.to_string()))),
                        _ => Some(None),
                    },
                    Ok(Target::Control { kind, name }) => Some(Some((kind, name))),
                    _ => None,
                };
                let item = match &named {
                    Some(Some((k, n))) => find(now, *k, n, area.unwrap_or_default()),
                    Some(None) => now.iter().find(|i| Some(i.area) == area),
                    None => None,
                };
                let act = serde_json::from_value::<Act>(s["action"].clone()).ok();
                let name = item.map(|i| i.name.as_str()).or(named.as_ref().and_then(|n| n.as_ref().map(|n| n.1.as_str())));
                let (label, want) = teach(act.as_ref(), name.unwrap_or(""));
                let mut l = Lesson {
                    control: item.map(|i| (i.kind, i.name.clone(), i.area)),
                    label,
                    want,
                    done: false,
                    gone: named.is_some() && item.is_none(),
                    last: None,
                    held: false,
                    fixed: area.filter(|_| named.is_none()),
                };
                (l.last, l.held) = (state(&l, now), holds(&l, now));
                l
            })
            .collect();
        let either = plan.as_array().is_some_and(|a| !a.is_empty() && a.iter().all(|s| s["either"] == true));
        Guide { steps, base: now.to_vec(), settling: None, missing: 0, either, tick: 0 }
    }

    /// Looks at a fresh reading and says what to show now.
    pub fn poll(&mut self, now: &[Item]) -> Seen {
        // A step whose goal the person brought about is done, in any order: the goal holds now, and did not at
        // the last look or the control's state is new (typed again). A press before it is not credited.
        for s in self.steps.iter_mut().filter(|s| !s.done && s.want != Want::Change) {
            let (now_state, now_held) = (state(s, now), holds(s, now));
            if now_held && (!s.held || now_state != s.last) {
                s.done = true;
                self.base = now.to_vec();
                self.settling = None;
            }
            (s.last, s.held) = (now_state, now_held);
        }
        let Some(mut i) = self.steps.iter().position(|s| !s.done) else { return Seen::Finished };
        if self.either {
            if self.steps.iter().any(|s| s.done) {
                return Seen::Finished;
            }
            self.tick += 1;
            i = (self.tick / CYCLE) % self.steps.len();
        }
        if self.steps[i].gone {
            return Seen::Lost(self.steps[i].label.clone());
        }
        if self.steps[i].want == Want::Change {
            if !self.changed(now) {
                self.settling = None;
            } else if self.settling.as_deref().is_some_and(|was| key_of(was) == key_of(now)) {
                // The change began after this step was shown, and the window has settled: the rest of it is not
                // taken for the next step.
                self.steps[i].done = true;
                self.base = now.to_vec();
                self.settling = None;
                return self.poll(now);
            } else {
                self.settling = Some(now.to_vec());
            }
        }
        let s = &mut self.steps[i];
        let area = match &mut s.control {
            Some((kind, name, at)) => match find(now, *kind, name, *at) {
                Some(it) => {
                    *at = it.area;
                    self.missing = 0;
                    Some(it.area)
                }
                None => {
                    self.missing += 1;
                    if self.missing >= LOST_AFTER {
                        return Seen::Lost(name.clone());
                    }
                    Some(*at)
                }
            },
            None => s.fixed,
        };
        let label = if self.either { format!("Maybe this: {}", s.label) } else { s.label.clone() };
        Seen::Show { area, label, i: i + 1, of: self.steps.len() }
    }

    /// Something changed since the step began, apart from boxes a typing step fills (still being typed).
    fn changed(&self, now: &[Item]) -> bool {
        let typed = |i: &Item| {
            self.steps
                .iter()
                .any(|s| matches!((&s.want, &s.control), (Want::Text(_), Some((k, n, _))) if *k == i.kind && *n == i.name))
        };
        let key = |list: &[Item]| key_of(&list.iter().filter(|i| !typed(i)).cloned().collect::<Vec<_>>());
        key(&self.base) != key(now)
    }
}

/// What a reading shows, apart from where things are.
type Key = (String, String, Option<String>, Option<bool>, bool);
fn key_of(list: &[Item]) -> Vec<Key> {
    let mut v: Vec<_> =
        list.iter().map(|i| (format!("{:?}", i.kind), i.name.clone(), i.value.clone(), i.on, i.enabled)).collect();
    v.sort();
    v
}

/// The state of a step's control now.
fn state(s: &Lesson, now: &[Item]) -> Option<(Option<String>, Option<bool>)> {
    let (kind, name, at) = s.control.as_ref()?;
    find(now, *kind, name, *at).map(|i| (i.value.clone(), i.on))
}

/// The control with this kind and name nearest to where it was last.
fn find<'a>(now: &'a [Item], kind: Kind, name: &str, at: [i32; 4]) -> Option<&'a Item> {
    let d = |a: [i32; 4]| (a[0] - at[0]).abs() + (a[1] - at[1]).abs();
    now.iter().filter(|i| i.kind == kind && i.name == name).min_by_key(|i| d(i.area))
}

fn holds(s: &Lesson, now: &[Item]) -> bool {
    let Some((kind, name, at)) = &s.control else { return false };
    let Some(it) = find(now, *kind, name, *at) else { return false };
    match &s.want {
        Want::Text(t) => it.value.as_deref().is_some_and(|v| v.to_lowercase().contains(&t.trim().to_lowercase())),
        Want::On(b) => it.on == Some(*b),
        Want::Change => false,
    }
}

/// A short label for the step and what shows it was done.
fn teach(act: Option<&Act>, name: &str) -> (String, Want) {
    let name = if name.trim().is_empty() { "here".to_string() } else { short(name) };
    let typed = |t: &str| (format!("Type \"{}\" in {name}", short(t)), Want::Text(t.to_string()));
    match act {
        Some(Act::Do(Action::SetText(t)) | Act::Do(Action::Append(t)) | Act::Type(t)) => typed(t),
        Some(Act::Do(Action::SetSwitch(on))) => (format!("Turn {} {name}", if *on { "on" } else { "off" }), Want::On(*on)),
        Some(Act::Do(Action::Select)) => (format!("Choose {name}"), Want::Change),
        Some(Act::Do(Action::Keys(k))) => (format!("Press {}", short(k)), Want::Change),
        Some(Act::Do(Action::Scroll { down })) => (format!("Scroll {}", if *down { "down" } else { "up" }), Want::Change),
        Some(Act::Wheel { clicks }) => (format!("Scroll {}", if *clicks < 0 { "down" } else { "up" }), Want::Change),
        Some(Act::Do(Action::OpenApp { path, .. })) => (format!("Open {}", short(&path.to_string_lossy())), Want::Change),
        Some(Act::Click { button: Button::Right, .. }) => (format!("Right-click {name}"), Want::Change),
        Some(Act::Click { times: 2.., .. }) => (format!("Double-click {name}"), Want::Change),
        Some(Act::Hover) => (format!("Point at {name}"), Want::Change),
        Some(Act::Drag { .. }) => (format!("Drag {name}"), Want::Change),
        Some(Act::Copy { .. }) => (format!("Copy the text into {name}"), Want::Change),
        _ => (format!("Click {name}"), Want::Change),
    }
}

fn short(s: &str) -> String {
    let s = s.trim();
    if s.chars().count() <= 32 { s.to_string() } else { format!("{}...", s.chars().take(30).collect::<String>()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn item(n: u32, kind: Kind, name: &str, value: Option<&str>, on: Option<bool>, y: i32) -> Item {
        Item {
            n,
            kind,
            name: name.into(),
            value: value.map(Into::into),
            area: [0, y, 100, y + 20],
            enabled: true,
            on,
            password: false,
        }
    }
    fn screen(body: &str, wrap: bool, status: &str) -> Vec<Item> {
        vec![
            item(1, Kind::Edit, "Body", Some(body), None, 0),
            item(2, Kind::CheckBox, "Wrap lines", None, Some(wrap), 30),
            item(3, Kind::Button, "Bold", None, None, 60),
            item(4, Kind::Other, status, None, None, 90),
        ]
    }
    fn plan() -> Value {
        json!([
            {"target": {"number": 1}, "action": {"do": {"SetText": "Good morning"}}, "area": [0, 0, 100, 20]},
            {"target": {"number": 2}, "action": {"do": {"SetSwitch": true}}, "area": [0, 30, 100, 50]},
            {"target": {"control": {"kind": "Button", "name": "Bold"}}, "action": {"do": "Press"}},
        ])
    }
    fn label(s: Seen) -> (String, usize) {
        match s {
            Seen::Show { label, i, .. } => (label, i),
            s => panic!("{s:?}"),
        }
    }

    #[test]
    fn waits_for_each_step_then_moves_on() {
        let mut g = Guide::new(&plan(), &screen("", false, "ready"));
        let first = g.poll(&screen("", false, "ready"));
        assert_eq!(first, Seen::Show { area: Some([0, 0, 100, 20]), label: "Type \"Good morning\" in Body".into(), i: 1, of: 3 });
        // Half typed: still step 1, and the typing is not taken for the press of step 3.
        assert_eq!(label(g.poll(&screen("Good", false, "ready"))).1, 1);
        assert_eq!(label(g.poll(&screen("Good morning", false, "ready"))), ("Turn on Wrap lines".into(), 2));
        assert_eq!(label(g.poll(&screen("Good morning", true, "ready"))), ("Click Bold".into(), 3));
        assert_eq!(label(g.poll(&screen("Good morning!", true, "ready"))).1, 3, "more typing in the body is not the press");
        assert_eq!(label(g.poll(&screen("Good morning", true, "bold"))).1, 3, "counted once the window settled");
        assert_eq!(g.poll(&screen("Good morning", true, "bold")), Seen::Finished);
    }

    /// Idea 11: none of the AI's guesses checked out. Each place is shown in turn, a picture point too, and the
    /// first thing the person does ends it.
    #[test]
    fn either_shows_each_guess_in_turn_and_ends_on_the_first_done() {
        let press = json!({"target": {"control": {"kind": "Button", "name": "Bold"}}, "action": {"do": "Press"}, "either": true});
        let point = json!({"target": {"point": {"shot": "s1", "x": 5, "y": 5}}, "action": {"click": {"button": "left", "times": 1}},
            "area": [10, 10, 42, 42], "either": true});
        let now = screen("", false, "ready");
        let mut g = Guide::new(&json!([press, point]), &now);
        let shown: Vec<_> = (0..12).map(|_| g.poll(&now)).collect();
        assert!(matches!(&shown[0], Seen::Show { i: 1, of: 2, .. }), "{shown:?}");
        assert!(shown.iter().any(|s| matches!(s, Seen::Show { area: Some([10, 10, 42, 42]), i: 2, .. })), "{shown:?}");
        assert_ne!(g.poll(&screen("", false, "bold")), Seen::Finished);
        assert_eq!(g.poll(&screen("", false, "bold")), Seen::Finished, "one guess done ends it");
    }

    #[test]
    fn another_order_is_followed() {
        let mut g = Guide::new(&plan(), &screen("", false, "ready"));
        // The person turns on the switch first: step 1 is still shown, step 2 is already done.
        assert_eq!(label(g.poll(&screen("", true, "ready"))).1, 1);
        assert_eq!(label(g.poll(&screen("Good morning", true, "ready"))).1, 3);
    }

    /// Review 7 #15: a goal that already held is not credited; the person has to bring it about.
    #[test]
    fn a_goal_that_already_held_is_not_credited() {
        let mut g = Guide::new(&plan(), &screen("", true, "ready"));
        assert_eq!(label(g.poll(&screen("Good morning", true, "ready"))).1, 2, "the switch was on before");
        assert_eq!(label(g.poll(&screen("Good morning", false, "ready"))).1, 2);
        assert_eq!(label(g.poll(&screen("Good morning", true, "ready"))).1, 3);
    }

    /// Review 7 #15: a later goal does not credit the press before it, and the rest of one press's effect
    /// is not taken for the next press.
    #[test]
    fn a_press_counts_only_for_its_own_change() {
        let press = |name: &str| json!({"target": {"control": {"kind": "Button", "name": name}}, "action": {"do": "Press"}});
        let typing = json!({"target": {"number": 1}, "action": {"do": {"SetText": "Hi"}}, "area": [0, 0, 100, 20]});
        let mut g = Guide::new(&json!([press("Bold"), typing]), &screen("", false, "ready"));
        assert_eq!(label(g.poll(&screen("Hi", false, "ready"))).1, 1, "typing first does not press Bold");
        assert_eq!(label(g.poll(&screen("Hi", false, "ready"))).1, 1);

        let mut g = Guide::new(&json!([press("Bold"), press("Bold")]), &screen("", false, "ready"));
        assert_eq!(label(g.poll(&screen("", false, "busy"))).1, 1);
        assert_eq!(label(g.poll(&screen("", false, "bold"))).1, 1, "still changing");
        assert_eq!(label(g.poll(&screen("", false, "bold"))).1, 2);
        assert_eq!(label(g.poll(&screen("", false, "bold"))).1, 2, "the first press is not the second");
    }

    /// Review 7 #15: the guide stays on the control the AI saw. A fresh reading numbers differently and has a
    /// look-alike at the old number: the step follows kind and name, and a control that is not there is lost.
    #[test]
    fn the_guide_stays_on_the_control_the_ai_saw() {
        let step = json!([{"target": {"number": 3}, "kind": "Button", "name": "Bold", "action": {"do": "Press"}, "area": [0, 60, 100, 80]}]);
        let mut now = screen("", false, "ready");
        now[2].area = [0, 300, 100, 320];
        now[2].n = 7;
        now.push(item(3, Kind::Button, "Italic", None, None, 60));
        let mut g = Guide::new(&step, &now);
        assert!(matches!(g.poll(&now), Seen::Show { area: Some([0, 300, 100, 320]), .. }), "{:?}", g.poll(&now));
        let mut g = Guide::new(&step, &screen("", false, "ready")[..2]);
        assert_eq!(g.poll(&screen("", false, "ready")[..2]), Seen::Lost("Click Bold".into()));
    }

    #[test]
    fn a_moved_control_is_followed_and_a_gone_one_is_lost() {
        let mut g = Guide::new(&plan(), &screen("", false, "ready"));
        let mut moved = screen("", false, "ready");
        moved[0].area = [0, 200, 100, 220];
        moved[0].n = 9;
        assert!(matches!(g.poll(&moved), Seen::Show { area: Some([0, 200, 100, 220]), i: 1, .. }));
        let gone = &screen("", false, "ready")[1..];
        assert!(matches!(g.poll(gone), Seen::Show { i: 1, .. }), "one reading without it is not enough");
        g.poll(gone);
        assert_eq!(g.poll(gone), Seen::Lost("Body".into()));
    }
}
