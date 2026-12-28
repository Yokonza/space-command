//! Several controls of one name, and an AI that only says the name: the person's words pick the row, else what is serious
//! is asked about and nothing is pressed. Every row runs through the list of parts and through the single decision.
use async_trait::async_trait;
use sc_brain::desk::FakeDesk;
use sc_brain::model::{Answer, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner, Update};
use sc_brain::tools::{AlwaysYes, Kit};
use sc_core::protocol::{Act, Cmd, Item, Target};
use sc_core::step::{Action, Kind};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

/// A small AI that names the control and never the row. `list`: it fills the list of a part; else only the decision.
struct Names {
    control: &'static str,
    text: &'static str,
    list: bool,
    asked: Mutex<usize>,
}

#[async_trait]
impl Model for Names {
    fn name(&self) -> String {
        "qwen3.5-4b".into()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, r: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        *self.asked.lock().unwrap() += 1;
        let has = |k: &str| r.format.as_ref().is_some_and(|f| f["properties"][k].is_object());
        let part = format!("{:?}", r.msgs.last()).rsplit("The part to do now: ").next().unwrap_or("").to_lowercase();
        // The first part gets its step in that window, so the button gets its own.
        let boxes = format!("{:?}", r.msgs).contains("Name [box]");
        let v = if has("steps") {
            match part.contains("urgent") {
                // "after you fill in the name": the box is there, and it is filled.
                _ if ["fill in the name", "filling in the name"].iter().any(|w| part.contains(w)) => {
                    json!({"steps": [{"control": "Name", "value": "name"}]})
                }
                _ if part.contains("typed done") => json!({"steps": [{"control": "Body", "value": "done"}]}),
                _ if part.contains("save") => json!({"steps": [{"control": "Save", "value": ""}]}),
                true => json!({"steps": [{"control": "Urgent", "value": "on"}]}),
                false if self.list || boxes => json!({"steps": [{"control": self.control, "value": self.text}]}),
                // A step our own rule drops: the first quick answer goes on.
                false => json!({"steps": [{"control": "(close this window)", "value": ""}]}),
            }
        } else if has("asked") {
            json!({"asked": true})
        } else {
            json!({"outcome": "window", "control": self.control, "text": self.text})
        };
        Ok(Answer { text: v.to_string(), cost: Some(0.0), ..Default::default() })
    }
}

fn item(n: u32, kind: Kind, name: &str, x: i32, y: i32) -> Item {
    let value = (kind == Kind::Edit).then(String::new);
    Item { n, kind, name: name.into(), value, area: [x, y, x + 90, y + 20], enabled: true, on: None, password: false }
}

/// A row for each text: the text, then the control, numbered 101, 102, ... from the top.
fn rows(kind: Kind, name: &str, texts: &[&str]) -> Vec<Item> {
    let mut urgent = item(1, Kind::CheckBox, "Urgent", 0, 0);
    urgent.on = Some(false);
    let row = |(i, t): (usize, &&str)| {
        let y = 40 + 30 * i as i32;
        [item(11 + i as u32, Kind::Other, t, 0, y), item(101 + i as u32, kind, name, 200, y)]
    };
    [vec![urgent], texts.iter().enumerate().flat_map(row).collect()].concat()
}

fn planner(controls: Vec<Item>, control: &'static str, text: &'static str, list: bool) -> (Arc<FakeDesk>, Arc<Names>, Planner) {
    let d = Arc::new(FakeDesk::default());
    *d.pc.lock().unwrap() = Some(VecDeque::new());
    *d.title.lock().unwrap() = Some("Desk".into());
    *d.controls.lock().unwrap() = controls;
    let ai = Arc::new(Names { control, text, list, asked: Mutex::default() });
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(AlwaysYes), Arc::new(|_: &str, _: &Value| Ok(())));
    let p = Planner {
        model: ai.clone(),
        vision: None,
        desk: d.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "full"}}),
        history: Default::default(),
        origin: sc_brain::access::Origin::Person,
    };
    (d, ai, p)
}

/// The numbers of the controls a step was sent for, without the first part's check box.
fn done(d: &FakeDesk) -> Vec<u32> {
    let to = |c| match c {
        Cmd::Step {
            target: Target::Number(n), action: Act::Do(Action::Press | Action::SetText(_) | Action::Append(_)), ..
        } => Some(n),
        _ => None,
    };
    d.sent().into_iter().filter_map(to).filter(|n| *n != 1).collect()
}

async fn say(p: &Planner, words: &str) -> String {
    let mut heard = String::new();
    let r = p
        .run(words, None, &mut |u| {
            if let Update::Say(s) = u {
                heard += &s
            }
        })
        .await;
    assert_eq!(heard.trim(), r.reply.trim(), "what is heard is what is written");
    r.reply
}

type Row = (&'static str, Vec<Item>, &'static str, &'static str, Result<u32, &'static str>);

fn twelve() -> Vec<Row> {
    let mail = || rows(Kind::Button, "Delete", &["Anna", "Bob"]);
    let annas = || rows(Kind::Button, "Delete", &["Anna Berg", "Anna Lee", "Bob"]);
    let notes = || rows(Kind::Edit, "Note", &["Omar", "Rina"]);
    let mut links = rows(Kind::Link, "Settings", &["", ""]);
    links.retain(|c| !c.name.is_empty());
    let heading = vec![item(5, Kind::Other, "Archive", 0, 40), item(101, Kind::Button, "Archive", 0, 80)];
    vec![
        ("delete Bob", mail(), "Delete", "", Ok(102)),
        ("press done for order 1042", rows(Kind::Button, "Done", &["Order 1041", "Order 1042"]), "Done", "", Ok(102)),
        ("delete it", mail(), "Delete", "", Err("Delete is here twice: beside Anna and beside Bob. Which one?")),
        ("open the second one", rows(Kind::Button, "Open", &["Order 1", "Order 2", "Order 3"]), "Open", "", Ok(102)),
        ("write late in the note of Rina", notes(), "Note", "late", Ok(102)),
        ("press settings", links, "Settings", "", Ok(101)),
        ("press archive", heading, "Archive", "", Ok(101)),
        ("press pay for the last one", rows(Kind::Button, "Pay", &["Rent", "Water", "Gas"]), "Pay", "", Ok(103)),
        ("delete the mail from Anna Lee", annas(), "Delete", "", Ok(102)),
        ("delete Anna", annas(), "Delete", "", Err("Delete is here twice: beside Anna Berg and beside Anna Lee. Which one?")),
        ("press open", rows(Kind::Button, "Open", &["Order 1", "Order 2"]), "Open", "", Ok(101)),
        ("write late in the note", notes(), "Note", "late", Err("Note is here twice: beside Omar and beside Rina. Which one?")),
    ]
}

#[tokio::test]
async fn the_persons_words_pick_the_row_or_it_is_asked() {
    let mut wrong = vec![];
    for list in [true, false] {
        for (order, controls, control, text, want) in twelve() {
            let (d, _, p) = planner(controls, control, text, list);
            let reply = say(&p, order).await;
            let ok = match want {
                Ok(n) => done(&d) == [n] && !reply.contains('?'),
                Err(q) => done(&d).is_empty() && reply == q,
            };
            // A harmless step with no row named says which one it was.
            let ok = ok && (order != "press open" || reply.contains("Open beside Order 1"));
            if !ok {
                wrong.push(format!("list {list} | {order} | {:?} | {reply}", done(&d)));
            }
        }
    }
    assert!(wrong.is_empty(), "{} of 24 wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[tokio::test]
async fn the_same_in_an_order_of_several_steps() {
    let mut wrong = vec![];
    for (order, mut controls, control, text, want) in twelve() {
        if !controls.iter().any(|c| c.name == "Urgent") {
            let mut urgent = item(1, Kind::CheckBox, "Urgent", 0, 0);
            urgent.on = Some(false);
            controls.insert(0, urgent);
        }
        let (d, _, p) = planner(controls, control, text, true);
        let reply = say(&p, &format!("tick urgent and {order}")).await;
        let ticked = d.sent().iter().any(|c| matches!(c, Cmd::Step { action: Act::Do(Action::SetSwitch(true)), .. }));
        let ok = match want {
            Ok(n) => done(&d) == [n] && !reply.contains('?'),
            Err(q) => done(&d).is_empty() && reply.ends_with(q),
        };
        if !ok || !ticked {
            wrong.push(format!("{order} | ticked {ticked} {:?} | {reply}", done(&d)));
        }
    }
    assert!(wrong.is_empty(), "{} of 12 wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[tokio::test]
async fn the_answer_runs_that_step_and_no_other() {
    for (answer, want) in [
        ("Bob", vec![102]),
        ("the second", vec![102]),
        ("the one beside Bob", vec![102]),
        ("delete Bob", vec![102]),
        ("the last one", vec![102]),
        ("number 1", vec![101]),
        ("both", vec![101, 102]),
        ("all of them", vec![101, 102]),
        ("none", vec![]),
    ] {
        let (d, ai, p) = planner(rows(Kind::Button, "Delete", &["Anna", "Bob"]), "Delete", "", true);
        say(&p, "delete it").await;
        let before = *ai.asked.lock().unwrap();
        let reply = say(&p, answer).await;
        assert_eq!(done(&d), want, "{answer}: {reply}");
        assert_eq!(*ai.asked.lock().unwrap(), before, "{answer}: no AI is asked");
        // The person chose it: nothing is asked once more in full access.
        assert!(!d.sent().iter().any(|c| matches!(c, Cmd::Confirm { .. })), "{answer}");
    }
    // Not clear yet: asked again. Another order: the question is over.
    let (d, _, p) = planner(rows(Kind::Button, "Delete", &["Anna", "Bob"]), "Delete", "", true);
    let q = say(&p, "delete it").await;
    assert_eq!(say(&p, "yes").await, q);
    say(&p, "tick urgent").await;
    say(&p, "Bob").await;
    assert!(done(&d).len() <= 1 && !done(&d).contains(&101), "{:?}", done(&d));
}

#[tokio::test]
async fn an_answer_to_another_row_by_now_presses_nothing() {
    let (d, _, p) = planner(rows(Kind::Button, "Delete", &["Anna", "Bob"]), "Delete", "", true);
    say(&p, "delete it").await;
    // Anna is gone and Bob moved up: his own button is still the one.
    *d.controls.lock().unwrap() = rows(Kind::Button, "Delete", &["Bob", "Carl"]);
    say(&p, "Bob").await;
    assert_eq!(done(&d), [101]);
    let (d, _, p) = planner(rows(Kind::Button, "Delete", &["Anna", "Bob"]), "Delete", "", true);
    say(&p, "delete it").await;
    *d.controls.lock().unwrap() = rows(Kind::Button, "Delete", &["Anna", "Carl"]);
    assert_eq!(say(&p, "Bob").await, "That window has changed, so I did nothing. Tell me what to do.");
    assert!(done(&d).is_empty());
}

#[tokio::test]
async fn many_rows_and_other_languages() {
    let names = ["Al", "Bo", "Cy", "Di", "Ed", "Flo", "Gus", "Hal", "Ira", "Jo", "Kai", "Lu"];
    let two = &names[..2];
    for (order, texts, want) in [
        ("delete it", &names[..], "Delete is here 12 times: beside Al, beside Bo, beside Cy, beside Di and 8 more. Which one?"),
        ("lösche das", two, "Delete gibt es hier zweimal: neben Al und neben Bo. Welches?"),
        ("borra esto", two, "Delete está aquí dos veces: junto a Al y junto a Bo. ¿Cuál?"),
        ("eta delete koro", two, "Delete ekhane dui bar ache: Al er pashe ar Bo er pashe. Konta?"),
        ("ise delete kar do", two, "Delete yahan do baar hai: Al ke paas aur Bo ke paas. Kaun sa?"),
        ("এটা মুছে ফেলো", two, "Delete এখানে দুবার আছে: Al এর পাশে আর Bo এর পাশে। কোনটা?"),
        ("इसे हटाओ", two, "Delete यहाँ दो बार है: Al के पास और Bo के पास। कौन सा?"),
    ] {
        let (d, _, p) = planner(rows(Kind::Button, "Delete", texts), "Delete", "", true);
        assert_eq!(say(&p, order).await, want);
        assert!(done(&d).is_empty());
    }
}

/// Words of another part name no row for this one, and a person's "both" needs no question.
#[tokio::test]
async fn only_the_part_that_presses_names_the_row() {
    for (order, texts, want) in [
        ("delete the old one and tell Bob about it", &["Anna", "Bob"][..], vec![]),
        ("delete both", &["Anna", "Bob"], vec![101, 102]),
        ("remove Bob", &["Anna", "Bob"], vec![102]),
        ("Bob er ta delete koro", &["Anna", "Bob"], vec![102]),
        ("delete den zweiten", &["Anna", "Bob"], vec![102]),
        // The same text in both rows: only a place tells them apart.
        ("delete it", &["Draft", "Draft"], vec![]),
        ("delete the second one", &["Draft", "Draft"], vec![102]),
    ] {
        let (d, _, p) = planner(rows(Kind::Button, "Delete", texts), "Delete", "", true);
        let reply = say(&p, order).await;
        assert_eq!(done(&d), want, "{order}: {reply}");
    }
}

/// Cards side by side have their name above, and two pairs can stand on one line.
#[tokio::test]
async fn whose_it_is_on_cards_and_on_one_line() {
    let two = |a: [i32; 2], b: [i32; 2], c: [i32; 2], e: [i32; 2]| {
        vec![
            item(11, Kind::Other, "Anna", a[0], a[1]),
            item(101, Kind::Button, "Delete", b[0], b[1]),
            item(12, Kind::Other, "Bob", c[0], c[1]),
            item(102, Kind::Button, "Delete", e[0], e[1]),
        ]
    };
    for controls in [two([0, 40], [0, 70], [300, 40], [300, 70]), two([0, 40], [100, 40], [300, 40], [400, 40])] {
        for (order, want) in [("delete Anna", 101), ("delete Bob", 102)] {
            let (d, _, p) = planner(controls.clone(), "Delete", "", true);
            let reply = say(&p, order).await;
            assert_eq!(done(&d), [want], "{order}: {reply}");
        }
    }
}

/// "All" takes every row only when the words say nothing else; a word that no row shows is told back.
#[tokio::test]
async fn all_is_every_row_only_when_nothing_else_is_said() {
    let four = &["Draft one", "Anna", "Draft two", "Bob"][..];
    let two = &["Anna", "Bob"][..];
    let three = &["Anna", "Bob", "Carl"][..];
    let no_spam = "I see no \"spam\" beside any Delete here: beside Anna and beside Bob. Which one?";
    let which = "Delete is here twice: beside Anna and beside Bob. Which one?";
    let mut wrong = vec![];
    for (order, texts, want, says) in [
        ("delete all spam", two, vec![], no_spam),
        ("delete this for all", two, vec![], which),
        ("send it to all", two, vec![], which),
        ("delete it for everyone in all chats", two, vec![], which),
        ("delete it thats all", two, vec![], which),
        ("delete it that's all", two, vec![], which),
        ("delete both", three, vec![], "Delete is here 3 times: beside Anna, beside Bob and beside Carl. Which one?"),
        ("delete all of them", three, vec![101, 102, 103], ""),
        ("delete all these rows", two, vec![101, 102], ""),
        ("delete all drafts", four, vec![101, 103], ""),
        ("delete both drafts", four, vec![101, 103], ""),
        ("delete all drafts and delete Anna", four, vec![101, 103, 102], ""),
        ("delete all except Bob", three, vec![], ""),
        ("delete all but Bob", three, vec![], ""),
        ("delete all spam from Anna and Bob", three, vec![], ""),
        (
            "spam sab delete kar do",
            two,
            vec![],
            "Yahan kisi Delete ke paas \"spam\" nahi dikhta: Anna ke paas aur Bob ke paas. Kaun sa?",
        ),
        ("shob spam delete koro", two, vec![], "Kono Delete er pashe \"spam\" dekhchi na: Anna er pashe ar Bob er pashe. Konta?"),
        ("sab delete kar do", two, vec![101, 102], ""),
        ("shobgulo delete koro", two, vec![101, 102], ""),
        ("sabko delete kar do", two, vec![], ""),
        ("delete para todos", two, vec![], ""),
        ("delete an alle", two, vec![], ""),
        ("delete Anna and Bob", three, vec![101, 102], ""),
        ("delete Anna, Bob and Carl", three, vec![101, 102, 103], ""),
        ("delete Anna and tell Bob", three, vec![101], ""),
        ("delete Anna, not Bob", three, vec![101], ""),
        ("delete Anna, or Bob", three, vec![], ""),
        ("delete Anna or Bob", three, vec![], ""),
        ("delete Anna and pay Bob", three, vec![101], ""),
        ("delete Anna and open Bob", three, vec![101], ""),
    ] {
        for list in [true, false] {
            // "tell Bob", "pay Bob" is a part of its own, and this AI would press Delete for that, too.
            if ["tell", "pay", "open Bob"].iter().any(|w| order.contains(w)) && list {
                continue;
            }
            // The one-step way does one part of an order; its reply says that the order is not checked.
            if order.contains("and delete") && !list {
                continue;
            }
            let name = if order.starts_with("send") { "Send" } else { "Delete" };
            let (d, _, p) = planner(rows(Kind::Button, name, texts), name, "", list);
            let reply = say(&p, order).await;
            let says = says.replace("Delete is", &format!("{name} is"));
            if done(&d) != want || !says.is_empty() && reply != says || want.is_empty() && !reply.ends_with('?') {
                wrong.push(format!("list {list} | {order} | {:?} | {reply}", done(&d)));
            }
        }
    }
    // The same for a step that does no harm: one of them is not all of them.
    let (d, _, p) = planner(rows(Kind::Button, "Open", two), "Open", "", true);
    let reply = say(&p, "open all links").await;
    if !done(&d).is_empty() || reply != "I see no \"links\" beside any Open here: beside Anna and beside Bob. Which one?" {
        wrong.push(format!("open all links | {:?} | {reply}", done(&d)));
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[tokio::test]
async fn what_came_after_the_question_is_not_forgotten() {
    for (answer, want) in [("Bob", vec![102]), ("none", vec![])] {
        let mut controls = rows(Kind::Button, "Delete", &["Anna", "Bob"]);
        controls.push(item(50, Kind::Button, "Save", 0, 300));
        let (d, _, p) = planner(controls, "Delete", "", true);
        let q = say(&p, "tick urgent, delete it and press save").await;
        assert!(q.ends_with("Delete is here twice: beside Anna and beside Bob. Which one?"), "{q}");
        let reply = say(&p, answer).await;
        assert_eq!(done(&d), want, "{answer}");
        assert!(reply.ends_with(" I did not do the rest: press save."), "{reply}");
    }
}

/// A large AI gives the number of its control.
struct Numbers(Mutex<VecDeque<u32>>, Mutex<Vec<String>>);

#[async_trait]
impl Model for Numbers {
    fn name(&self) -> String {
        "large".into()
    }
    async fn ask(&self, r: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        self.1.lock().unwrap().push(format!("{:?}", r.msgs.last()));
        let words = Answer { text: "It is finished.".into(), cost: Some(0.0), ..Default::default() };
        let Some(n) = self.0.lock().unwrap().pop_front() else { return Ok(words) };
        let args = json!({"steps": [{"target": {"number": n}, "action": {"do": "Press"}}]});
        Ok(Answer {
            calls: vec![sc_brain::model::Call { id: n.to_string(), name: "act".into(), args }],
            text: String::new(),
            ..words
        })
    }
}

#[tokio::test]
async fn a_large_ai_is_told_when_its_number_is_another_row() {
    for (order, name, numbers, want, stopped) in [
        ("delete Bob", "Delete", vec![101, 102], vec![102], true),
        ("delete Bob", "Delete", vec![102], vec![102], false),
        ("delete the message", "Delete", vec![101], vec![101], false),
        ("delete the old one", "Delete", vec![101], vec![101], false),
        ("delete all but Bob", "Delete", vec![101], vec![101], false),
        ("delete Anna and delete Bob", "Delete", vec![101, 102], vec![101, 102], false),
        ("delete Anna and Bob", "Delete", vec![101, 102], vec![101, 102], false),
        // No harm in it: the AI may know more than our words do.
        ("open Bob", "Open", vec![101], vec![101], false),
    ] {
        let (d, _, mut p) = planner(rows(Kind::Button, name, &["Anna", "Bob"]), name, "", true);
        let ai = Arc::new(Numbers(Mutex::new(numbers.into()), Mutex::default()));
        p.model = ai.clone();
        let reply = say(&p, order).await;
        assert_eq!(done(&d), want, "{order}: {reply}");
        let told = ai.1.lock().unwrap().iter().any(|m| m.contains("is beside Anna, and the person named Bob"));
        assert_eq!(told, stopped, "{order}");
    }
}

#[tokio::test]
async fn an_answer_that_leaves_one_out_presses_nothing() {
    for (answer, want) in [
        ("all except Bob", vec![]),
        ("all but Bob", vec![]),
        ("not Bob", vec![]),
        ("Bob chara shob", vec![]),
        ("both", vec![]),
        ("all of them", vec![101, 102, 103]),
        ("Bob", vec![102]),
        ("Anna and Bob", vec![101, 102]),
        ("Anna, Bob", vec![101, 102]),
        ("Anna or Bob", vec![]),
        ("Anna, or Bob", vec![]),
        ("Anna, not Bob", vec![]),
    ] {
        let (d, _, p) = planner(rows(Kind::Button, "Delete", &["Anna", "Bob", "Carl"]), "Delete", "", true);
        say(&p, "delete it").await;
        let reply = say(&p, answer).await;
        assert_eq!(done(&d), want, "{answer}: {reply}");
    }
}

/// The row that is to stay is never the one pressed, also when it is the only one left or named after a comma.
#[tokio::test]
async fn the_row_that_is_to_stay_stays() {
    let (one, three) = (&["Bob"][..], &["Anna", "Bob", "Carl"][..]);
    let stays = "The only Delete here is beside Bob, and that one is to stay. I pressed nothing.";
    let mut wrong = vec![];
    for (order, texts, want, says) in [
        ("delete all except Bob", one, vec![], stays),
        ("delete all, except Bob", one, vec![], stays),
        ("delete all but not Bob", one, vec![], stays),
        ("delete all and keep Bob", one, vec![], stays),
        ("delete all but don't delete Bob", one, vec![], ""),
        ("delete all mails except the mail from Bob", &["Mail from Bob"][..], vec![], ""),
        ("Bob chara shob delete koro", one, vec![], "Ekhane ekmatro Delete ta Bob er pashe, ar oita thakbe. Ami kichu chapi ni."),
        ("shob delete koro, Bob ke rekho", one, vec![], ""),
        ("delete it, not Bob", one, vec![], stays),
        ("send it to all except Bob", one, vec![], ""),
        (
            "Bob ko chhodkar sab delete kar do",
            one,
            vec![],
            "Yahan ek hi Delete hai, Bob ke paas, aur woh rahega. Maine kuch nahi dabaya.",
        ),
        ("Bob को छोड़कर सब delete कर दो", one, vec![], ""),
        ("delete all, except Bob", three, vec![], ""),
        ("delete all but not Bob", three, vec![], ""),
        ("delete all and keep Bob", three, vec![], ""),
        ("delete all but don't delete Bob", three, vec![], ""),
        ("shob delete koro, Bob ke rekho", three, vec![], ""),
        // What is asked is not held up.
        ("delete all except Bob", &["Anna"][..], vec![101], ""),
        ("delete Bob", one, vec![101], ""),
        ("delete Bob, don't ask me", one, vec![101], ""),
        ("delete the mail from Bob, not the mail from Anna", &["Mail from Bob"][..], vec![101], ""),
        ("delete Anna and keep Bob", three, vec![101], ""),
    ] {
        for list in [true, false] {
            let (d, _, p) = planner(rows(Kind::Button, "Delete", texts), "Delete", "", list);
            let reply = say(&p, order).await;
            if done(&d) != want || !says.is_empty() && reply != says {
                wrong.push(format!("list {list} | {order} | {} rows | {:?} | {reply}", texts.len(), done(&d)));
            }
        }
    }
    for answer in ["all, keep Bob", "all, except Bob"] {
        let (d, _, p) = planner(rows(Kind::Button, "Delete", three), "Delete", "", true);
        say(&p, "delete it").await;
        let reply = say(&p, answer).await;
        if !done(&d).is_empty() {
            wrong.push(format!("answer {answer} | {:?} | {reply}", done(&d)));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

#[tokio::test]
async fn without_asking_is_an_order_all_the_same() {
    let two = |a: &str, b: &str| {
        let mut all = rows(Kind::Button, a, &["Bob"]);
        all.push(item(50, Kind::Button, b, 0, 300));
        all
    };
    for (order, name, other) in [
        ("delete Bob without asking", "Delete", "Save"),
        ("send it without waiting for me", "Send", "Save"),
        ("send the mail without pressing Save", "Send", "Save"),
        ("jiggesh na kore Bob delete koro", "Delete", "Save"),
        ("mujhse puche bina Bob delete kar do", "Delete", "Save"),
        ("bina puche Bob delete kar do", "Delete", "Save"),
    ] {
        for list in [true, false] {
            let (d, _, p) = planner(two(name, other), name, "", list);
            let reply = say(&p, order).await;
            assert_eq!(done(&d), [101], "list {list} | {order} | {reply}");
        }
    }
    for list in [true, false] {
        let (d, _, p) = planner(two("Delete", "Save"), "Delete", "", list);
        let reply = say(&p, "do it without deleting anything").await;
        assert!(done(&d).is_empty(), "list {list} | {reply}");
        // The window itself is closed, and Save is not pressed.
        let (d, _, p) = planner(two("Close", "Save"), "Close", "", list);
        let reply = say(&p, "close it without saving").await;
        assert!(done(&d).is_empty() && reply.starts_with("I close the window."), "list {list} | {reply}");
    }
}

/// The only Delete stands beside Anna, and the order names Bob.
#[tokio::test]
async fn the_only_one_is_another_persons() {
    let q = "The only Delete here is beside Anna, not Bob. Press it?";
    for (order, answer, want) in [
        ("delete Bob", "yes", vec![101]),
        ("delete the mail from Bob", "yes please", vec![101]),
        ("tick urgent and delete Bob", "yes", vec![101]),
        ("delete Bob", "no", vec![]),
        ("delete Bob", "Bob", vec![]),
    ] {
        let (d, _, p) = planner(rows(Kind::Button, "Delete", &["Anna"]), "Delete", "", true);
        let reply = say(&p, order).await;
        assert!(done(&d).is_empty() && reply.ends_with(q), "{order}: {reply}");
        let then = say(&p, answer).await;
        // This AI would press Delete for any new order; "Bob" is one, and asks again.
        assert_eq!(done(&d), want, "{order}, {answer}: {then}");
    }
    // Another row stands there by the time of the yes.
    let (d, _, p) = planner(rows(Kind::Button, "Delete", &["Anna"]), "Delete", "", true);
    say(&p, "delete Bob").await;
    *d.controls.lock().unwrap() = rows(Kind::Button, "Delete", &["Carl"]);
    say(&p, "yes").await;
    assert!(done(&d).is_empty());
    let (d, _, p) = planner(rows(Kind::Button, "Delete", &["Anna"]), "Delete", "", true);
    let reply = say(&p, "ami bolchi Bob ke delete koro").await;
    assert!(done(&d).is_empty() && reply.contains("Anna") && reply.contains("Bob"), "{reply}");
}

/// Ordinary orders with a name in them: no other row's name stands beside the control, so nothing is asked.
#[tokio::test]
async fn an_order_with_a_name_is_not_held_up() {
    // A letter: labels, their boxes, and the buttons below; and the same with a line of the program's own beside them.
    let letter = |name: &str, note: &str| {
        let (mut all, y) = (vec![], 200);
        for (i, l) in ["To", "Subject", "Message"].iter().enumerate() {
            all.push(item(10 + i as u32, Kind::Other, l, 0, 30 * i as i32));
            all.push(item(20 + i as u32, Kind::Edit, l, 100, 30 * i as i32));
        }
        all.extend((!note.is_empty()).then(|| item(30, Kind::Other, note, 0, y)));
        all.push(item(101, Kind::Button, name, 200, y));
        all
    };
    let mut wrong = vec![];
    for (order, name) in [
        ("send the report to Maria", "Send"),
        ("delete the draft for Tom Berg", "Delete"),
        ("send this to Anna please", "Send"),
        ("pay the bill from Dr Hale", "Pay"),
        ("delete the note about Khulna", "Delete"),
        ("send Omar the photos", "Send"),
        ("submit the form for Rina", "Submit"),
        ("delete the message I wrote to Ben", "Delete"),
        ("send it to Eva Lund now", "Send"),
        ("buy the ticket to Berlin", "Buy"),
        ("post it for the Dhaka group", "Post"),
        ("discard the letter to Sam", "Discard"),
        ("order the pizza for Joy", "Order"),
        ("remove the invite for Karim", "Remove"),
        ("Rahim ke eta send koro", "Send"),
        ("schick die Nachricht an Anna", "Send"),
    ] {
        for note in ["", "Draft saved", "Total", "Attachments", "Signed in as Lee"] {
            let (d, _, p) = planner(letter(name, note), name, "", true);
            let reply = say(&p, order).await;
            if reply.contains("Press it?") || reply.contains("only") || reply.contains("ekmatro") {
                wrong.push(format!("{order} | {note} | {:?} | {reply}", done(&d)));
            }
        }
    }
    // It stands somewhere in the window, or the AI wrote it there; a program or a place is no row.
    for (order, texts, title) in [
        ("delete the mail from Bob", &["Anna"][..], "Bob - Mail"),
        ("delete this mail in Gmail", &["Anna"][..], "Desk"),
        ("delete the PDF", &["Anna"][..], "Desk"),
        ("delete this row", &["Anna"][..], "Desk"),
        ("Please delete it", &["Anna"][..], "Desk"),
        ("delete Anna", &["Anna"][..], "Desk"),
    ] {
        let (d, _, p) = planner(rows(Kind::Button, "Delete", texts), "Delete", "", true);
        *d.title.lock().unwrap() = Some(title.into());
        let reply = say(&p, order).await;
        if done(&d) != [101] {
            wrong.push(format!("{order} | {reply}"));
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// A step that sends, deletes, pays or loses work is not done now when the order says later, or only on a condition.
#[tokio::test]
async fn what_is_for_later_is_not_sent_now() {
    let mut wrong = vec![];
    for (order, name, why) in [
        ("send it when Rina has answered", "Send", "when Rina has answered"),
        ("send it if Rina has answered", "Send", "if Rina has answered"),
        ("in sc board send it when Rina has answered", "Send", "when Rina has answered"),
        ("send it tomorrow", "Send", "tomorrow"),
        ("tomorrow press Send", "Send", "tomorrow"),
        ("later press Send", "Send", "later"),
        ("morgen press Send", "Send", "morgen"),
        ("send it after Rina answers", "Send", "after Rina answers"),
        ("send it at 5pm", "Send", "at 5pm"),
        ("delete it in an hour", "Delete", "in an hour"),
        ("pay it next week", "Pay", "next week"),
        ("discard it once Tom is done", "Discard", "once Tom is done"),
        ("when Rina is done, send it", "Send", "when Rina is done"),
        ("when I am done, send it", "Send", "when I am done"),
        ("once you get a reply, send it", "Send", "once you get a reply"),
        ("once you are done, send it if Rina has answered", "Send", "if Rina has answered"),
        ("after Rina answers, send it", "Send", "after Rina answers"),
        ("once Rina has answered, send it", "Send", "once Rina has answered"),
        ("send it once you have a reply from Rina", "Send", "once you have a reply from Rina"),
        ("after you hear from Rina send it", "Send", "after you hear from Rina"),
        ("kal send koro", "Send", "kal send koro"),
        ("if everything is ticked, delete it", "Delete", "if everything is ticked"),
        ("send it if it is filled in", "Send", "if it is filled in"),
        ("send it unless you are done", "Send", "unless you are done"),
        ("jodi sob likha hoye jay send koro", "Send", ""),
        ("agar sab bhar jaye to send karo", "Send", ""),
        ("si todo está completado, press Send", "Send", "si todo está completado"),
        ("when it's past midnight, send it", "Send", "when it's past midnight"),
        ("Rina jab jawab de tab send karo", "Send", ""),
        ("jokhon Rina uttor debe tokhon send koro", "Send", ""),
        ("schick es morgen", "Send", "morgen"),
        ("envíalo cuando Rina responda", "Send", "cuando Rina responda"),
        ("रीना जब जवाब दे तब send करो", "Send", ""),
        ("কাল send করো", "Send", ""),
        // Our own work in the order, or only said to be kind: done now.
        ("when you are done, send it", "Send", "-"),
        ("send it when you're done", "Send", "-"),
        ("when done, send it", "Send", "-"),
        ("once it is filled in press Send", "Send", "-"),
        ("after you fill in the name, send it", "Send", "-"),
        ("after filling in the name, send it", "Send", "-"),
        ("once you have typed done in the body, send it", "Send", "-"),
        ("when everything is ticked, delete it", "Delete", "-"),
        ("wenn du fertig bist, send es", "Send", "-"),
        ("sobald alles ausgefüllt ist, press Send", "Send", "-"),
        ("cuando termines, press Send", "Send", "-"),
        ("tumi jokhon sesh korbe tokhon send koro", "Send", "-"),
        ("jokhon sob likha hoye jabe tokhon send koro", "Send", "-"),
        ("jab tum kar lo to send karo", "Send", "-"),
        ("jab sab bhar jaye to send karo", "Send", "-"),
        ("তোমার যখন শেষ হবে তখন send করো", "Send", "-"),
        ("जब तुम पूरा कर लो तो send करो", "Send", "-"),
        ("press Send, I'll do the rest later", "Send", "-"),
        ("press Send later", "Send later", "-"),
        ("send it if you don't mind", "Send", "-"),
        ("send Rina a mail saying the meeting is tomorrow", "Send", "-"),
        ("send a mail asking if he can come", "Send", "-"),
        ("send a message to Rina that I'll come tomorrow", "Send", "-"),
        ("delete the note called tomorrow", "Delete", "-"),
        ("send him ok see you at 5", "Send", "-"),
        ("send Rina hello the meeting starts at 5pm", "Send", "-"),
        ("delete the note when it is saved", "Delete", "when it is saved"),
        ("delete it once it is sent", "Delete", "once it is sent"),
        ("send the report to Rina at 5pm", "Send", "at 5pm"),
        // Nothing is lost by it, but a small AI cannot know it either.
        ("press Bold when Rina has answered", "Bold", "when Rina has answered"),
        ("after you tick urgent, press Send", "Send", "+"),
    ] {
        for list in [true, false] {
            let boxes =
                FILLS.contains(&order).then(|| [item(2, Kind::Edit, "Name", 0, 400), item(3, Kind::Edit, "Body", 0, 440)]);
            let window = rows(Kind::Button, name, &["Rina"]).into_iter().chain(boxes.into_iter().flatten()).collect();
            let (d, _, p) = planner(window, name, "", list);
            *d.title.lock().unwrap() = Some("SC Board".into());
            let reply = p.run(order, None, &mut |_| {}).await.reply;
            assert_eq!(reply, reply.trim(), "{order}");
            if FILLS.contains(&order) {
                let n = if order.contains("body") { 3 } else { 2 };
                if done(&d) != [n, 101] {
                    wrong.push(format!("list {list} | {order} | {:?} | {reply}", done(&d)));
                }
                continue;
            }
            let right = match why {
                "-" => done(&d) == [101],
                "+" => done(&d).contains(&101) && !reply.contains("did not"),
                _ => {
                    done(&d).is_empty() && reply.contains(&format!("I did not press {name}: you said \"")) && reply.contains(why)
                }
            };
            if !right {
                wrong.push(format!("list {list} | {order} | {:?} | {reply}", done(&d)));
            }
        }
    }
    // An order that is only held did not go well: the app reads that from `halted`.
    for list in [true, false] {
        let (_, _, p) = planner(rows(Kind::Button, "Send", &["Rina"]), "Send", "", list);
        let r = p.run("send it tomorrow", None, &mut |_| {}).await;
        if r.halted.as_ref() != Some(&r.reply) {
            wrong.push(format!("list {list} | held, and not said to be undone | {:?} | {}", r.halted, r.reply));
        }
    }
    // The other parts are done.
    let (d, _, p) = planner(rows(Kind::Button, "Send", &["Rina"]), "Send", "", true);
    let reply = say(&p, "send it tomorrow and tick urgent").await;
    if !done(&d).is_empty()
        || !reply.contains("I turned on Urgent.")
        || !reply.contains("I did not press Send: you said \"tomorrow\".")
    {
        wrong.push(format!("with another part | {:?} | {reply}", done(&d)));
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// Orders with work of our own before the button.
const FILLS: [&str; 3] = [
    "after you fill in the name, send it",
    "after filling in the name, send it",
    "once you have typed done in the body, send it",
];

/// The box is not in the window: nothing is sent, and the person's next word sends it.
#[tokio::test]
async fn it_is_not_sent_when_the_box_before_it_is_missing() {
    for order in FILLS {
        for list in [true, false] {
            let (d, _, p) = planner(rows(Kind::Button, "Send", &["Rina"]), "Send", "", list);
            *d.title.lock().unwrap() = Some("SC Board".into());
            let r = p.run(order, None, &mut |_| {}).await;
            let part = order.split(',').next().unwrap().rsplit("you ").next().unwrap().trim_start_matches("after ");
            let part = part.trim_start_matches("have ");
            assert!(done(&d).is_empty(), "list {list} | {order}: {}", r.reply);
            assert!(r.reply.contains(part) && r.reply.contains("I did not press Send"), "list {list} | {order}: {}", r.reply);
            assert_ne!(r.outcome, Some(sc_core::result::Outcome::Done), "{order}");
            p.run("Send", None, &mut |_| {}).await;
            assert_eq!(done(&d), [101], "list {list} | {order}, then Send");
        }
    }
}

/// A large AI sees the window: it may judge a condition, once it was told of it, and never does now what is for later.
#[tokio::test]
async fn a_large_ai_judges_a_condition_and_no_later_time() {
    for (order, numbers, want, told) in [
        ("send it if Rina has answered", vec![101], vec![], true),
        ("send it if Rina has answered", vec![101, 101], vec![101], true),
        ("send it tomorrow", vec![101, 101], vec![], true),
        ("send it", vec![101], vec![101], false),
        ("when you are done, send it", vec![101], vec![101], false),
    ] {
        let (d, _, mut p) = planner(rows(Kind::Button, "Send", &["Rina"]), "Send", "", true);
        let ai = Arc::new(Numbers(Mutex::new(numbers.into()), Mutex::default()));
        p.model = ai.clone();
        let reply = say(&p, order).await;
        assert_eq!(done(&d), want, "{order}: {reply}");
        let heard = ai.1.lock().unwrap().iter().any(|m| m.contains("the person said"));
        assert_eq!(heard, told, "{order}: {:#?}", ai.1.lock().unwrap());
    }
}

/// Setting a list, a box or a switch sends nothing, whatever it is called: nothing is held up there.
#[tokio::test]
async fn a_box_or_a_list_does_no_harm() {
    let mut wrong = vec![];
    for (order, kind, name, text, beside) in [
        ("set the format to TIFF and dont open the folder after", Kind::ComboBox, "Format", "TIFF", "Folder"),
        ("no signature, and set it to send later", Kind::CheckBox, "Send later", "", "Signature"),
        ("no signature, and send it", Kind::Button, "Send", "", "Signature"),
        ("send it without the signature", Kind::Button, "Send", "", "Signature"),
        ("keep the draft and send it", Kind::Button, "Send", "", "Draft"),
        ("tick send copy for Bob", Kind::CheckBox, "Send copy", "", "Anna"),
        ("tick delete after sending when Rina has answered", Kind::CheckBox, "Delete after sending", "", "Options"),
    ] {
        for list in [true, false] {
            let mut controls = rows(kind, name, &[beside]);
            controls.last_mut().unwrap().on = (kind == Kind::CheckBox).then_some(false);
            controls.last_mut().unwrap().value = (kind == Kind::ComboBox).then(|| "PNG".into());
            let (d, _, p) = planner(controls, name, text, list);
            let reply = p.run(order, None, &mut |_| {}).await.reply;
            let held = ["is to stay", "Press it?", "you said \""].iter().any(|x| reply.contains(x));
            if held {
                wrong.push(format!("list {list} | {order} | {:?} | {reply}", d.sent().len()));
            }
        }
    }
    assert!(wrong.is_empty(), "{} wrong:\n{}", wrong.len(), wrong.join("\n"));
}

/// An AI that says the order back as its question.
struct SaysBack(Names);

#[async_trait]
impl Model for SaysBack {
    fn name(&self) -> String {
        self.0.name()
    }
    fn small(&self) -> bool {
        true
    }
    async fn ask(&self, r: &Request, on: OnText<'_>, c: &Cancel) -> Result<Answer, String> {
        let mut a = self.0.ask(r, on, c).await?;
        if a.text.contains("\"outcome\"") {
            a.text = json!({"outcome": "ask", "text": "Send this mail when Rina has answered."}).to_string();
        }
        Ok(a)
    }
}

#[tokio::test]
async fn the_order_said_back_is_no_question() {
    let mail = vec![item(5, Kind::Other, "Rina Das", 0, 0), item(101, Kind::Button, "Send", 0, 40)];
    let (d, _, mut p) = planner(mail, "Send", "", true);
    p.model = Arc::new(SaysBack(Names { control: "Send", text: "", list: true, asked: Mutex::default() }));
    let r = say(&p, "send this mail when Rina has answered").await;
    assert!(done(&d).is_empty() && r.contains("I did not press Send: you said \"when Rina has answered\"."), "{r}");
}
