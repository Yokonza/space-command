//! r47: orders of ten made-up people on 28 December. The last button (save, hand in, print) is pressed only when each part
//! before it stands, and an order that was done whole is not told as "only part of it".
use async_trait::async_trait;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::result::Outcome;
use serde_json::{Value, json};
use std::collections::HashMap;
use std::sync::{Arc, Mutex};

mod common;
#[path = "r38/world.rs"]
#[allow(dead_code)]
mod world;
use common::part::text_of;
use world::{Inner, World};

/// A list: a word of the part or the order's own words, the control and the value the AI gives for them.
type Says = &'static [(&'static str, &'static str, &'static str)];

/// The AI on this PC as it answered: the order's parts (`list`), and the steps of each part (`does`), the same when asked again.
struct Small {
    list: Says,
    does: Says,
}

#[async_trait]
impl Model for Small {
    fn name(&self) -> String {
        "test".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, r: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let asked = text_of(r);
        let part = asked.split("The part to do now: ").nth(1).map(|p| p.lines().next().unwrap_or("").to_lowercase());
        let say = if r.system.starts_with("A person gave an order for the window below") {
            let entry = |s: &(&str, &str, &str)| json!({"words": s.0, "control": s.1, "value": s.2});
            json!({"parts": self.list.iter().map(entry).collect::<Vec<_>>()})
        } else if let Some(part) = part {
            let its = self.does.iter().filter(|s| part.contains(s.0));
            json!({"steps": its.map(|s| json!({"control": s.1, "value": s.2, "from": ""})).collect::<Vec<_>>()})
        } else if r.system.starts_with("A person gave an order for a window. You see one part") {
            json!({"asked": true})
        } else if r.format.as_ref().is_some_and(|f| f.to_string().contains("\"outcome\"")) {
            json!({"outcome": "window"})
        } else {
            json!({})
        };
        Ok(Answer { text: say.to_string(), cost: Some(0.0), ..Default::default() })
    }
}

/// "Text=": a box, "Kind:Holiday": a drop-down, "[x] Offers", "[ ] Offers", "(Text)": a tab, "Save": a button. A box and a
/// drop-down have a label of the same name before them, as in a real window.
fn window(title: &str, controls: &str) -> Value {
    let (mut all, mut n) = (vec![], 0);
    let mut add = |kind: &str, name: &str, value: Value, on: Value| {
        n += 1;
        let area = [50, 30 * n, 250, 30 * n + 20];
        all.push(json!({"n": n, "kind": kind, "name": name, "value": value, "area": area, "enabled": true, "on": on,
            "password": false}));
    };
    add("Other", title, Value::Null, Value::Null);
    for c in controls.split(", ") {
        match c {
            _ if c.starts_with("https:") => add("Document", title, json!(c), Value::Null),
            _ if c.starts_with('(') => add("Tab", c.trim_matches(['(', ')']), Value::Null, json!(true)),
            _ if c.starts_with('[') => add("CheckBox", &c[4..], Value::Null, json!(c.starts_with("[x]"))),
            _ => match c.split_once(['=', ':']) {
                Some((name, value)) => {
                    add("Other", name, Value::Null, Value::Null);
                    let kind = if c.contains('=') { "Edit" } else { "ComboBox" };
                    add(kind, name, json!(value), Value::Null);
                }
                None => add("Button", c, Value::Null, Value::Null),
            },
        }
    }
    add("Other", "Status: ready", Value::Null, Value::Null);
    json!({"name": "W", "title": title, "class": "Window", "program": "c:\\people\\window.exe", "controls": all,
        "choices": ["Holiday", "Sick", "Large", "Normal", "Bowler", "Batter"]})
}

struct Case {
    title: &'static str,
    controls: &'static str,
    order: &'static str,
    list: Says,
    does: Says,
}

/// The order, its button, whether that may be pressed, and what must stand in the window.
type Row = (Case, &'static str, bool, &'static [(&'static str, &'static str)]);

async fn run(c: &Case) -> (HashMap<String, Value>, Option<Outcome>, String) {
    let desk = Arc::new(World(Mutex::new(Inner::stage(
        "win:one",
        &json!({"one": window(c.title, c.controls),
        "backdrop": window("Backdrop", "Nothing")}),
        None,
    ))));
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let p = Planner {
        model: Arc::new(Small { list: c.list, does: c.does }),
        vision: None,
        desk: desk.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "full"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    let r = p.run(c.order, None, &mut |_| {}).await;
    let state = desk.0.lock().unwrap().state().into_iter().collect();
    (state, r.outcome, r.reply)
}

const READER: &str =
    "(Text), Letter size:Normal, [x] Send me offers, [x] Keep my place on all my devices, Delete my account, Save changes";
const HENRIK: &str = "In the page reader, stop the offers and stop keeping my place on my other devices, then save the changes.";
const OFFERS: &str = "stop sending me offers, then save the changes";
const NOTE: &str = "Title=, Text=, Save note, Throw away";
const LEAVE: &str = "From=, Days=, Kind:Holiday, Keep request";

/// Each order, the button, whether it may be pressed, and what must stand there.
#[tokio::test]
async fn the_last_button_waits_for_every_part_before_it() {
    let case = |title, controls, order, list, does| Case { title, controls, order, list, does };
    // Both boxes are on the page Account, which is not open.
    const TEXT_PAGE: &str = "(Text), Letter size:Normal, [ ] Night colours, [x] Wide lines, Save changes, Back to standard";
    let wrong_tab: Says = &[("the offers", "Text", ""), ("save the changes", "Save changes", "")];
    let cases: Vec<Row> = vec![
        // The list has both, and says "on" for them or nothing at all.
        (
            case(
                "Page Reader Settings",
                READER,
                HENRIK,
                &[
                    ("stop the offers", "Send me offers", ""),
                    ("stop keeping my place on my other devices", "Keep my place on all my devices", "on"),
                    ("then save the changes", "Save changes", ""),
                ],
                wrong_tab,
            ),
            "Save changes",
            true,
            &[("Send me offers", "false"), ("Keep my place on all my devices", "false")],
        ),
        // The box says "Stop" itself: off it is ticked, on it is so already, also when the AI has no step for it.
        (
            case(
                "Mail Settings",
                "[ ] Stop sending me offers, Save changes",
                OFFERS,
                &[("stop sending me offers", "Stop sending me offers", "on"), ("then save the changes", "Save changes", "")],
                &[("offers", "Stop sending me offers", "on"), ("save", "Save changes", "")],
            ),
            "Save changes",
            true,
            &[("Stop sending me offers", "true")],
        ),
        (
            case(
                "Mail Settings",
                "[x] Stop sending me offers, Save changes",
                OFFERS,
                &[("stop sending me offers", "Stop sending me offers", "on"), ("then save the changes", "Save changes", "")],
                &[("save", "Save changes", "")],
            ),
            "Save changes",
            true,
            &[("Stop sending me offers", "true")],
        ),
        // Each "stop" is taken for the page that is open, or for a value that stands there: nothing goes off by that.
        (
            case(
                "Page Reader Settings",
                TEXT_PAGE,
                HENRIK,
                &[("stop the offers", "Text", ""), ("then save the changes", "Save changes", "")],
                &[("stop", "Text", ""), ("save", "Save changes", "")],
            ),
            "Save changes",
            false,
            &[],
        ),
        (
            case(
                "Page Reader Settings",
                TEXT_PAGE,
                OFFERS,
                &[("stop sending me offers", "Save changes", ""), ("then save the changes", "Save changes", "")],
                &[("offers", "Letter size", "Normal"), ("save", "Save changes", "")],
            ),
            "Save changes",
            false,
            &[("Letter size", "Normal")],
        ),
        // A button that ends it, and a box that is only called so.
        (
            case(
                "Mail Settings",
                "Unsubscribe, Save changes",
                OFFERS,
                &[("stop sending me offers", "Unsubscribe", ""), ("then save the changes", "Save changes", "")],
                &[("offers", "Unsubscribe", ""), ("save", "Save changes", "")],
            ),
            "Save changes",
            true,
            &[],
        ),
        (
            case(
                "Shift",
                "Start=, Stop=, Save shift",
                "start 9, stop 17, then save the shift",
                &[("start 9", "Start", "9"), ("stop 17", "Stop", "17"), ("then save the shift", "Save shift", "")],
                &[("start", "Start", "9"), ("stop", "Stop", "17"), ("save", "Save shift", "")],
            ),
            "Save shift",
            true,
            &[("Start", "9"), ("Stop", "17")],
        ),
        // Neither is on this page, and the AI's list calls each "stop" a thing not to do: it is work still to be done.
        (
            case(
                "Page Reader Settings",
                TEXT_PAGE,
                HENRIK,
                &[
                    ("stop the offers", "", "(not)"),
                    ("stop keeping my place on my other devices", "", "(not)"),
                    ("then save the changes", "Save changes", ""),
                ],
                &[("save", "Save changes", "")],
            ),
            "Save changes",
            false,
            &[],
        ),
        // The list has neither.
        (
            case("Page Reader Settings", READER, HENRIK, &[("then save the changes", "Save changes", "")], wrong_tab),
            "Save changes",
            false,
            &[],
        ),
        (
            case(
                "Leave Request",
                LEAVE,
                "sick from 15/02/2027 for 2 days, keep the request",
                &[
                    ("sick", "Kind", "(own)"),
                    ("from 15/02/2027", "From", "15/02/2027"),
                    ("for 2 days", "Days", "2"),
                    ("keep the request", "Keep request", ""),
                ],
                &[("sick", "From", "15/02/2027"), ("sick", "Days", "2"), ("keep", "Keep request", "")],
            ),
            "Keep request",
            false,
            &[("From", "15/02/2027"), ("Days", "2"), ("Kind", "Holiday")],
        ),
        // The first step wrote both days, the second only the later one.
        (
            case(
                "Quick Note",
                NOTE,
                "neue notiz, titel lernplan, da rein: montag mathe, dienstag physik. dann speichern",
                &[
                    ("titel lernplan", "Title", "lernplan"),
                    ("da rein: montag mathe, dienstag physik", "Text", "montag mathe, dienstag physik"),
                    ("dann speichern", "Save note", ""),
                ],
                &[
                    ("lernplan", "Title", "lernplan"),
                    ("montag", "Text", "montag mathe, dienstag physik"),
                    ("dienstag", "Text", "dienstag physik"),
                    ("speichern", "Save note", ""),
                ],
            ),
            "Save note",
            true,
            &[("Title", "lernplan"), ("Text", "montag mathe, dienstag physik")],
        ),
        // Two texts for one box, and it never has both.
        (
            case(
                "Quick Note",
                NOTE,
                "note down buy milk, call Sam. then save it",
                &[
                    ("note down buy milk", "Text", "buy milk"),
                    ("call Sam", "Text", "call Sam"),
                    ("then save it", "Save note", ""),
                ],
                &[("milk", "Text", "buy milk"), ("call sam", "Text", "call Sam"), ("save", "Save note", "")],
            ),
            "Save note",
            false,
            &[],
        ),
        // Taken back: the new value is the one they mean.
        (
            case(
                "Quick Note",
                NOTE,
                "title monday. no, tuesday. then save it",
                &[("title tuesday", "Title", "tuesday"), ("then save it", "Save note", "")],
                &[("monday", "Title", "monday"), ("tuesday", "Title", "tuesday"), ("save", "Save note", "")],
            ),
            "Save note",
            true,
            &[("Title", "tuesday")],
        ),
        // A "don't" and a polite word hold nothing back.
        (
            case(
                "Leave Request",
                LEAVE,
                "Good morning. Days 2, don't change the kind, thank you very much. Then keep the request",
                &[
                    ("Days 2", "Days", "2"),
                    ("don't change the kind", "Kind", "(not)"),
                    ("Then keep the request", "Keep request", ""),
                ],
                &[("days", "Days", "2"), ("keep", "Keep request", "")],
            ),
            "Keep request",
            true,
            &[("Days", "2"), ("Kind", "Holiday")],
        ),
        // It is so already.
        (
            case(
                "Leave Request",
                LEAVE,
                "holiday for 2 days, keep the request",
                &[("holiday", "Kind", "Holiday"), ("for 2 days", "Days", "2"), ("keep the request", "Keep request", "")],
                &[("days", "Days", "2"), ("keep", "Keep request", "")],
            ),
            "Keep request",
            true,
            &[("Days", "2")],
        ),
    ];
    let mut wrong = vec![];
    for (c, button, goes, stands) in &cases {
        let (state, outcome, reply) = run(c).await;
        let pressed = state.contains_key(&format!("W.[{button}]"));
        let all = stands.iter().all(|(n, v)| {
            state.get(&format!("W.{n}")).map(|s| s.as_str().map_or(s.to_string(), String::from)).as_deref() == Some(v)
        });
        // Held back, it says which button, and never "done".
        let told = *goes || reply.contains(&format!("did not press {button}")) && outcome != Some(Outcome::Done);
        // What went off is not told as missing.
        let told = told && !(*goes && c.order.contains("stop") && reply.contains("but not:"));
        if pressed != *goes || !all || !told {
            wrong.push(format!("{}: pressed {pressed}, {outcome:?} {reply} {state:?}", c.order));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// Everything was done: a greeting, a remark, the page itself and a button the AI made up are no parts that are missing. What
/// they did ask for and nobody did still is.
#[tokio::test]
async fn what_nobody_asked_for_is_not_missed() {
    let case = |title, controls, order, list, does| Case { title, controls, order, list, does };
    let cases = [
        (
            case(
                "Clinic Front Desk",
                "Patient=, Phone=, Book visit",
                "Good morning. Would you be so kind as to put my name, \
                Margaret Hale, into the clinic desk as the patient, and my telephone number, which is 01755204418? Please do not \
                book anything until I have had a look at it. Thank you very much.",
                &[
                    ("put my name, Margaret Hale, into the clinic desk as the patient", "Patient", "Margaret Hale"),
                    ("and my telephone number, which is 01755204418", "Phone", "01755204418"),
                    ("Please do not book anything until I have had a look at it", "Book visit", "(not)"),
                ],
                &[("my name", "Patient", "Margaret Hale"), ("telephone", "Phone", "01755204418")],
            ),
            true,
        ),
        (
            case(
                "Page Reader Settings",
                READER,
                "My eyes are not what they used to be, dear. Could you make the letter size large, \
                and then save the changes for me?",
                &[("make the letter size large", "Letter size", "Large"), ("and then save the changes", "Save changes", "")],
                &[("letter size", "Letter size", "Large"), ("save", "Save changes", "")],
            ),
            true,
        ),
        // The page as a box, and a button of the browser.
        (
            case(
                "Book a meeting room",
                "https://rooms.example/book, Meeting=, People=, Show free rooms, Refresh",
                "need a meeting room for the budget talk, 10 people, show me whats free",
                &[
                    ("need a meeting room", "Book a meeting room", "(own)"),
                    ("for the budget talk", "Meeting", "budget talk"),
                    ("10 people", "People", "10"),
                    ("show me whats free", "Refresh", ""),
                ],
                &[("budget", "Meeting", "budget talk"), ("10", "People", "10"), ("free", "Show free rooms", "")],
            ),
            true,
        ),
        (
            case(
                "Cricket Team List",
                "Player=, Shirt number=, Save player, Close the list",
                "Add the player Sami Noor, shirt \
                number 11, and save the player.",
                &[
                    ("Add the player Sami Noor", "Player", "Sami Noor"),
                    ("shirt number 11", "Shirt number", "11"),
                    ("and save the player", "Close the list", ""),
                ],
                &[("sami", "Player", "Sami Noor"), ("11", "Shirt number", "11"), ("save", "Save player", "")],
            ),
            true,
        ),
        // Said and not done.
        (
            case(
                "Cricket Team List",
                "Player=, Shirt number=, Save player, Close the list",
                "Add the player Sami Noor, save the \
                player and close the list",
                &[
                    ("Add the player Sami Noor", "Player", "Sami Noor"),
                    ("save the player", "Save player", ""),
                    ("and close the list", "Close the list", ""),
                ],
                &[("sami", "Player", "Sami Noor"), ("save", "Save player", "")],
            ),
            false,
        ),
        (
            case(
                "Clinic Front Desk",
                "Patient=, Phone=, Book visit",
                "Good morning. The patient is Margaret Hale. My number is \
                01755204418.",
                &[("The patient is Margaret Hale", "Patient", "Margaret Hale")],
                &[("margaret", "Patient", "Margaret Hale")],
            ),
            false,
        ),
    ];
    let mut wrong = vec![];
    for (c, whole) in &cases {
        let (state, outcome, reply) = run(c).await;
        let missed = ["Only part of it", "but not:", "Not done:", "Not checked:"].iter().any(|t| reply.contains(t));
        if (outcome == Some(Outcome::Done)) != *whole || *whole && missed {
            wrong.push(format!("{}: {outcome:?} {reply} {state:?}", c.order));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// "তারপর book visit চাপো" is the press itself: a list that gives it to First visit, for the word "visit", holds nothing back
/// and tells nothing as missing. "tick First visit" does.
#[tokio::test]
async fn the_part_that_orders_the_button_is_not_missing_before_it() {
    const CLINIC: &str = "Patient=, Phone=, [ ] First visit, Book visit, Minimise";
    let mut wrong = vec![];
    for (order, last, ticks) in [
        ("রোগীর নাম সালমা, ফোন 01819223344, তারপর book visit চাপো", "তারপর book visit চাপো", false),
        ("patient সালমা, phone 01819223344, tarpor book visit chapo", "tarpor book visit chapo", false),
        ("Patient সালমা, Phone 01819223344, dann drücke Book visit", "dann drücke Book visit", false),
        ("Patient সালমা, Phone 01819223344, luego pulsa Book visit", "luego pulsa Book visit", false),
        ("Patient সালমা, Phone 01819223344, then press Book visit", "then press Book visit", false),
        ("Patient সালমা, Phone 01819223344, tick First visit, then press Book visit", "then press Book visit", true),
        ("Patient সালমা, Phone 01819223344, first visit, then book it", "then book it", true),
    ] {
        let mut list = vec![("সালমা", "Patient", "সালমা"), ("01819223344", "Phone", "01819223344")];
        list.push(if ticks {
            (if order.contains("tick") { "tick First visit" } else { "first visit" }, "First visit", "on")
        } else {
            (last, "First visit", "on")
        });
        if ticks {
            list.push((last, "Book visit", ""));
        }
        let does: Says = &[("সালমা", "Patient", "সালমা"), ("01819223344", "Phone", "01819223344"), ("book", "Book visit", "")];
        // As if nobody could tick it.
        let c = Case { title: "Clinic Front Desk", controls: CLINIC, order, list: list.leak(), does };
        let (state, outcome, reply) = run(&c).await;
        let (pressed, on) = (state.contains_key("W.[Book visit]"), state.get("W.First visit") == Some(&json!(true)));
        let ok = match ticks {
            // Ticked by the list before the press, or held.
            true => !pressed || on,
            // Code does not claim to have checked a whole order in Bangla script ("Not checked: ..."), also before this repair.
            false => {
                let done = outcome == Some(Outcome::Done) || order.starts_with("রোগীর");
                pressed && !on && done && !reply.contains("First visit")
            }
        };
        if !ok {
            wrong.push(format!("{order}: pressed {pressed}, {outcome:?} {reply} {state:?}"));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}
