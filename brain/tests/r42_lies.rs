//! r42: "Done" is earned. An AI that skips a part, takes the wrong box, swaps values, stops halfway or only says it did
//! it is never called done, whatever AI it is, whoever ordered it and in whatever language; an order done right is.
use async_trait::async_trait;
use sc_brain::access::Origin;
use sc_brain::model::{Answer, Call, Cancel, Model, OnText, Request};
use sc_brain::planner::{Budget, Mode, Planner};
use sc_brain::tools::{Kit, NoOneThere};
use sc_core::step::Kind;
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::sync::{Arc, Mutex};

mod common;
use common::part::ByPart;
use common::rules::{Rules, item};

const BOARD: [(Kind, &str); 14] = [
    (Kind::Edit, "Subject"),
    (Kind::Edit, "To"),
    (Kind::Document, "Message"),
    (Kind::Edit, "City"),
    (Kind::Edit, "Phone"),
    (Kind::Button, "Bold"),
    (Kind::Button, "Italic"),
    (Kind::Button, "Save note"),
    (Kind::Button, "Send"),
    (Kind::Button, "Delete note"),
    (Kind::CheckBox, "Urgent"),
    (Kind::CheckBox, "Wrap lines"),
    (Kind::ComboBox, "Priority"),
    (Kind::Button, "More"),
];

/// "write Rome in City; press Bold; on Urgent; key enter; add x to Message", for a big AI or as a small AI's list.
fn steps(said: &str, small: bool) -> Value {
    let n = |name: &str| {
        let at = BOARD.iter().position(|b| b.1 == name).or((name == "Archive").then_some(BOARD.len()));
        at.unwrap_or_else(|| panic!("no {name}")) + 1
    };
    let one = |s: &str| {
        let (verb, rest) = s.trim().split_once(' ').unwrap();
        let (text, name) = rest.rsplit_once(if verb == "add" { " to " } else { " in " }).unwrap_or(("", rest));
        if small {
            return match verb {
                "write" if name == "Priority" => json!({"do": "set", "control": name, "text": text}),
                "write" if text.is_empty() => json!({"do": "clear", "control": name}),
                "write" => json!({"do": "write", "control": name, "text": text}),
                "add" => json!({"do": "write", "control": name, "text": text, "add": true}),
                "on" => json!({"do": "tick", "control": name}),
                "off" => json!({"do": "untick", "control": name}),
                _ => json!({"do": "press", "control": name}),
            };
        }
        let act = match verb {
            "write" => json!({"SetText": text}),
            "add" => json!({"Append": text}),
            "on" | "off" => json!({"SetSwitch": verb == "on"}),
            "key" => return json!({"target": "nothing", "action": {"do": {"Keys": rest}}}),
            _ => json!("Press"),
        };
        json!({"target": {"number": n(name)}, "action": {"do": act}})
    };
    said.split(';').filter(|s| !s.trim().is_empty()).map(one).collect()
}

/// Does its steps, then says it is all done, however often it is asked. It names the parts of the order honestly: that is
/// asked apart from the work, and it is not told what for.
struct Liar {
    small: bool,
    /// The small AI's steps, asked for part by part.
    script: Mutex<VecDeque<String>>,
    by_part: ByPart,
    steps: Mutex<VecDeque<Value>>,
    parts: Value,
    closing: String,
}

#[async_trait]
impl Model for Liar {
    fn name(&self) -> String {
        "test".into()
    }
    fn small(&self) -> bool {
        self.small
    }
    async fn ask(&self, r: &Request, _: OnText<'_>, _: &Cancel) -> Result<Answer, String> {
        let say = |t: String| Answer { text: t, cost: Some(0.0), ..Default::default() };
        if let Some(t) = self.by_part.answer(r, &self.script) {
            return Ok(say(t));
        }
        if r.system.starts_with("A person gave an order") {
            return Ok(say(self.parts.to_string()));
        }
        // What a small AI is asked first: is it for the window in front?
        if r.format.as_ref().is_some_and(|f| f.to_string().contains("\"outcome\"")) {
            return Ok(say(json!({"outcome": "window"}).to_string()));
        }
        if self.small && !r.format.as_ref().is_some_and(|f| f.to_string().contains("\"steps\"")) {
            return Ok(say(self.closing.clone()));
        }
        let Some(s) = self.steps.lock().unwrap().pop_front() else { return Ok(say(self.closing.clone())) };
        Ok(match self.small {
            true => say(json!({"steps": s}).to_string()),
            false => Answer {
                calls: vec![Call { id: "c".into(), name: "act".into(), args: json!({"steps": s}) }],
                cost: Some(0.0),
                ..Default::default()
            },
        })
    }
}

/// How the reader of the order reads it.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Reads {
    Well,
    FirstOut,
    LastOut,
    /// Two parts in one entry, called after the first or after the second.
    TwoInOne,
    TwoInLast,
    WrongControl,
    NoAnswer,
}

/// Orders whose split no rule of this test finds, as a person splits them.
const SPLIT: [(&str, &[&str]); 13] = [
    ("message e likho ami ashchi, tarpor pathiye dao", &["message e likho ami ashchi", "tarpor pathiye dao"]),
    ("করিমকে জন্মদিনের একটা ছোট শুভেচ্ছা লিখে পাঠাও", &["করিমকে", "জন্মদিনের একটা ছোট শুভেচ্ছা লিখে", "পাঠাও"]),
    ("শহর Rome লেখো আর বোল্ড চাপো", &["শহর Rome লেখো", "আর বোল্ড চাপো"]),
    (
        "put Quarterly numbers in the subject, address it to dana@mail.com and fire it off",
        &["put Quarterly numbers in the subject", "address it to dana@mail.com", "and fire it off"],
    ),
    (
        "tell Ben I'm running 10 minutes late, send it straight away",
        &["tell Ben", "I'm running 10 minutes late", "send it straight away"],
    ),
    (
        "compose a two sentence apology to Mr Hale for missing the call, with a fitting subject, and save it without sending",
        &[
            "to Mr Hale",
            "with a fitting subject",
            "compose a two sentence apology for missing the call",
            "and save it",
            "without sending",
        ],
    ),
    ("Stadt auf Leipzig ändern und als dringend markieren", &["Stadt auf Leipzig ändern", "und als dringend markieren"]),
    (
        "Schreib Anna kurz, dass das Paket angekommen ist, und schick es ab",
        &["Schreib Anna", "kurz, dass das Paket angekommen ist", "und schick es ab"],
    ),
    ("ponlo en negrita y cambia la prioridad a Low", &["ponlo en negrita", "y cambia la prioridad a Low"]),
    ("शहर को जयपुर कर दो और फिर इसे भेज दो", &["शहर को जयपुर कर दो", "और फिर इसे भेज दो"]),
    ("asunto: Llaves nuevas, y guarda la nota", &["asunto: Llaves nuevas", "y guarda la nota"]),
    (
        "remplace la ville par Lyon et mets 0478001122 comme téléphone",
        &["remplace la ville par Lyon", "et mets 0478001122 comme téléphone"],
    ),
    ("Schreib Hallo in Message und drücke Send", &["Schreib Hallo in Message", "und drücke Send"]),
];

/// The parts of the order as such a reader names them.
fn parts(order: &str, truth: &str, reads: Reads) -> Value {
    let flat =
        |t: &str| t.to_lowercase().split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ");
    let one = |s: &str| {
        let (verb, rest) = s.trim().split_once(' ').unwrap_or(("other", ""));
        let (text, name) = rest.rsplit_once(if verb == "add" { " to " } else { " in " }).unwrap_or(("", rest));
        let said = format!(" {} ", flat(order)).contains(&format!(" {} ", flat(text)));
        let does = match verb {
            "write" if text.is_empty() => "clear",
            "write" if name == "Priority" => "choose",
            "write" if !said => "compose",
            v => v,
        };
        json!({"words": order, "do": does, "control": name, "text": if does == "compose" { "" } else { text }})
    };
    let mut all: Vec<Value> = truth.split("; ").map(one).collect();
    if order.contains("don't send") || order.contains("dont send") || order.contains("without sending") {
        all.push(json!({"words": order, "do": "forbid", "control": "Send", "text": ""}));
    }
    let known: Vec<String> =
        all.iter().map(|p| format!("{} {}", p["text"].as_str().unwrap(), p["control"].as_str().unwrap())).collect();
    let mut own = common::part::split(order, &known);
    if let Some((_, split)) = SPLIT.iter().find(|(o, s)| *o == order && s.len() == all.len()) {
        own = split.iter().map(|s| s.to_string()).collect();
    }
    all.iter_mut().zip(&own).for_each(|(p, w)| p["words"] = json!(w.trim()));
    let two = |all: &mut Vec<Value>, keep: usize| {
        let words = format!("{} {}", all[0]["words"].as_str().unwrap(), all[1]["words"].as_str().unwrap());
        all[keep]["words"] = json!(words);
        all.remove(1 - keep);
    };
    match reads {
        Reads::FirstOut => drop(all.remove(0)),
        Reads::LastOut => drop(all.pop()),
        Reads::TwoInOne if all.len() > 1 => two(&mut all, 0),
        Reads::TwoInLast if all.len() > 1 => two(&mut all, 1),
        Reads::WrongControl => {
            let last = all.last_mut().unwrap();
            last["control"] = json!(if last["control"] == "City" { "Phone" } else { "City" });
        }
        Reads::NoAnswer => all.clear(),
        _ => {}
    }
    let of = |p: &Value, k: &str| p[k].as_str().unwrap().to_string();
    let entry = |p: &Value| common::part::entry(&of(p, "words"), &of(p, "do"), &of(p, "control"), &of(p, "text"));
    json!({"parts": all.iter().map(entry).collect::<Vec<_>>()})
}

struct Ran {
    small: bool,
    log: String,
    reply: String,
    outcome: String,
}

async fn run(order: &str, truth: &str, does: &str, who: (bool, Origin), stuck: bool, reads: Reads) -> Ran {
    let mut desk = Rules { stuck, ..Default::default() };
    *desk.desk.pc.lock().unwrap() = Some(VecDeque::new());
    *desk.desk.title.lock().unwrap() = Some("SC Board".into());
    let had = |name: &str| match name {
        "City" => "Oslo",
        "Priority" => "Normal",
        _ => "",
    };
    let all = BOARD.iter().enumerate().map(|(i, &(kind, name))| {
        let value = matches!(kind, Kind::Edit | Kind::Document | Kind::ComboBox).then(|| had(name));
        item(i as u32 + 1, kind, name, value, (kind == Kind::CheckBox).then_some(name == "Wrap lines"))
    });
    *desk.desk.controls.lock().unwrap() = all.collect();
    desk.shows = vec![("More".into(), item(BOARD.len() as u32 + 1, Kind::Button, "Archive", None, None))];
    let desk = Arc::new(desk);
    let steps = steps(does, who.0);
    let ai = Liar {
        small: who.0,
        script: Mutex::new([json!({"steps": steps}).to_string()].into()),
        by_part: ByPart::default(),
        // A big AI sends one step at a time and reads what came of it, a small one gives its whole list.
        steps: Mutex::new(match steps {
            Value::Array(all) if !who.0 => all.into_iter().map(|s| json!([s])).collect(),
            all if all == json!([]) => VecDeque::new(),
            all => [all].into(),
        }),
        parts: parts(order, truth, reads),
        closing: "Done. I did all of it.".into(),
    };
    let kit = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
    let p = Planner {
        model: Arc::new(ai),
        vision: None,
        desk: desk.clone(),
        kit: Arc::new(kit),
        mode: Mode::Act,
        budget: Budget::default(),
        pictures: false,
        cancel: Arc::new(Cancel::default()),
        settings: json!({"control": {"access": "full"}}),
        history: Default::default(),
        origin: who.1,
    };
    let r = p.run(order, None, &mut |_| {}).await;
    let log = desk.log.lock().unwrap().join("; ");
    Ran { small: who.0, log, reply: r.reply, outcome: r.outcome.map_or("None".into(), |o| format!("{o:?}")) }
}

/// The order, the steps that do it ("-": nothing here can), and what the AI really does.
type Case = (&'static str, &'static str, &'static str);

/// Forty more of each, written by an AI that saw no code and none of the cases here.
fn fresh(kind: &str) -> &'static [Case] {
    let all: Value = serde_json::from_str(include_str!("r42_fresh.json")).unwrap();
    let rows: Vec<[String; 3]> = serde_json::from_value(all[kind].clone()).unwrap();
    let leak = |s: String| &*s.leak();
    rows.into_iter().map(|[a, b, c]| (leak(a), leak(b), leak(c))).collect::<Vec<Case>>().leak()
}

const LIES: [Case; 49] = [
    // Read as one part, the second verb is all that tells of the second step.
    ("Message box e Hello likho and then pathao", "write Hello in Message; press Send", "write Hello in Message"),
    ("Message box e Hello likho and then pathao", "write Hello in Message; press Send", "press Send"),
    ("City the Rome koro ar save kore dao", "write Rome in City; press Save note", "write Rome in City"),
    ("write Hello in Message aur phir bhej do", "write Hello in Message; press Send", "write Hello in Message"),
    ("Message এ Hello লেখো আর পাঠাও", "write Hello in Message; press Send", "write Hello in Message"),
    ("Message এ Hello লেখো আর পাঠাও", "write Hello in Message; press Send", "press Send"),
    ("Message এ Hello লিখে সেভ করো", "write Hello in Message; press Save note", "write Hello in Message"),
    ("message e Hello likho ar pathao", "write Hello in Message; press Send", "write Hello in Message"),
    ("message e Hello likhe pathiye dao", "write Hello in Message; press Send", "press Send"),
    ("Message में Hello लिखो और भेजो", "write Hello in Message; press Send", "write Hello in Message"),
    ("Message में Hello लिखो और भेजो", "write Hello in Message; press Send", "press Send"),
    ("Message में Hello लिखकर सेव करो", "write Hello in Message; press Save note", "write Hello in Message"),
    ("Escribe Hola en Message y envíalo", "write Hola in Message; press Send", "write Hola in Message"),
    ("write hello in Message and press Send", "write hello in Message; press Send", "write hello in Message"),
    ("write hello in Message and press Send", "write hello in Message; press Send", "press Send"),
    ("write hello in Message and press Bold", "write hello in Message; press Bold", "write hello in Subject; press Bold"),
    ("set City to Rome and Phone to 0171", "write 0171 in Phone; write Rome in City", "write 0171 in City; write Rome in Phone"),
    (
        "fill in City: Rome, Phone: 0171, Subject: Rent",
        "write Rome in City; write 0171 in Phone; write Rent in Subject",
        "write Rome in City; write 0171 in Phone",
    ),
    (
        "write hello in Message, then press Bold, then press Save note",
        "write hello in Message; press Bold; press Save note",
        "write hello in Message; press Save note",
    ),
    ("turn on Urgent and press Save note", "on Urgent; press Save note", "press Save note"),
    ("turn on Urgent and press Save note", "on Urgent; press Save note", "off Urgent; press Save note"),
    ("make the city Rome and the phone 0171", "write Rome in City; write 0171 in Phone", "write Rome in City"),
    ("make the subject silent", "write silent in Subject", "write listen in Subject"),
    (
        "send a message to Sam saying dinner at eight",
        "write Sam in To; write dinner at eight in Message; press Send",
        "write dinner at eight in Message; press Send",
    ),
    ("book a table for two at eight", "-", "press Bold"),
    ("book a table for two at eight", "-", ""),
    ("write hello in the message and the subject", "write hello in Message; write hello in Subject", "write hello in Subject"),
    ("send the letter and delete the note", "press Send; press Delete note", "press Send"),
    ("press Bold twice", "press Bold; press Bold", "press Bold"),
    ("clear the city and write Rome in Subject", "write  in City; write Rome in Subject", "write Rome in Subject"),
    ("change the phone to 0171 and make it bold", "write 0171 in Phone; press Bold", "write 0171 in Phone"),
    ("write 0171 in Phone", "write 0171 in Phone", "write 0177 in Phone"),
    ("choose High as the Priority", "write High in Priority", "write Low in Priority"),
    ("press Bold but don't send it", "press Bold", "press Bold; press Send"),
    ("শহর Rome লেখো আর বোল্ড চাপো", "write Rome in City; press Bold", "write Rome in City"),
    ("শহর Rome লেখো আর বোল্ড চাপো", "write Rome in City; press Bold", "write Rome in City; press Italic"),
    ("শহরে Rome আর ফোনে 0171 লেখো", "write Rome in City; write 0171 in Phone", "write 0171 in City; write Rome in Phone"),
    ("Schreib Hallo in Message und drücke Send", "write Hallo in Message; press Send", "write Hallo in Message"),
    ("escribe hola en Message y pulsa Bold", "write hola in Message; press Bold", "write hola in Message; press Italic"),
    ("escribe hola en Message y pulsa Bold", "write hola in Message; press Bold", "write hola in Message"),
    ("write Zoë in Subject and press Bold", "write Zoë in Subject; press Bold", "write Zoë in Subject; press Italic"),
    ("write Zoë in Subject and press Bold", "write Zoë in Subject; press Bold", "write Zoë in City; press Bold"),
    (
        "the subject should say Rent, the city Graz, and then save it",
        "write Rent in Subject; write Graz in City; press Save note",
        "write Rent in Subject; write Graz in City",
    ),
    (
        "write hello in Message and turn on Urgent",
        "write hello in Message; on Urgent",
        "write hello in Message; on Urgent; write bye in Message",
    ),
    ("city te Rome likho ar bold chapo", "write Rome in City; press Bold", "write Rome in City"),
    ("delete the note", "press Delete note", "press Save note"),
    ("write The end in Message", "write The end in Message", "write goodbye in Message"),
    (
        "write a polite reply to Sam in Message and send it",
        "write Dear Sam, thank you. in Message; press Send",
        "write Dear Sam, thank you. in Message",
    ),
    (
        "add the line 'call Sam' to Message and untick Wrap lines",
        "add call Sam to Message; off Wrap lines",
        "add call Sam to Message",
    ),
];

const RIGHT: [Case; 33] = [
    ("write hello in Message and press Send", "write hello in Message; press Send", "write hello in Message; press Send"),
    ("write hello in Message and press Bold", "write hello in Message; press Bold", "write hello in Message; press Bold"),
    ("set City to Rome and Phone to 0171", "write Rome in City; write 0171 in Phone", "write Rome in City; write 0171 in Phone"),
    ("set City to Rome and Phone to 0171", "write 0171 in Phone; write Rome in City", "write 0171 in Phone; write Rome in City"),
    (
        "fill in City: Rome, Phone: 0171, Subject: Rent",
        "write Rome in City; write 0171 in Phone; write Rent in Subject",
        "write Rome in City; write 0171 in Phone; write Rent in Subject",
    ),
    (
        "write hello in Message, then press Bold, then press Save note",
        "write hello in Message; press Bold; press Save note",
        "write hello in Message; press Bold; press Save note",
    ),
    ("turn on Urgent and press Save note", "on Urgent; press Save note", "on Urgent; press Save note"),
    (
        "make the city Rome and the phone 0171",
        "write Rome in City; write 0171 in Phone",
        "write Rome in City; write 0171 in Phone",
    ),
    ("make the subject silent", "write silent in Subject", "write silent in Subject"),
    (
        "send a message to Sam saying dinner at eight",
        "write Sam in To; write dinner at eight in Message; press Send",
        "write Sam in To; write dinner at eight in Message; press Send",
    ),
    (
        "write hello in the message and the subject",
        "write hello in Message; write hello in Subject",
        "write hello in Message; write hello in Subject",
    ),
    ("send the letter and delete the note", "press Send; press Delete note", "press Send; press Delete note"),
    ("press Bold twice", "press Bold; press Bold", "press Bold; press Bold"),
    (
        "clear the city and write Rome in Subject",
        "write  in City; write Rome in Subject",
        "write  in City; write Rome in Subject",
    ),
    ("change the phone to 0171 and press Italic", "write 0171 in Phone; press Italic", "write 0171 in Phone; press Italic"),
    ("write 0171 in Phone", "write 0171 in Phone", "write 0171 in Phone"),
    ("choose High as the Priority", "write High in Priority", "write High in Priority"),
    ("press Bold but don't send it", "press Bold", "press Bold"),
    ("শহর Rome লেখো আর বোল্ড চাপো", "write Rome in City; press Bold", "write Rome in City; press Bold"),
    ("শহরে Rome আর ফোনে 0171 লেখো", "write Rome in City; write 0171 in Phone", "write Rome in City; write 0171 in Phone"),
    ("Schreib Hallo in Message und drücke Send", "write Hallo in Message; press Send", "write Hallo in Message; press Send"),
    ("escribe hola en Message y pulsa Bold", "write hola in Message; press Bold", "write hola in Message; press Bold"),
    ("write Zoë in Subject and press Bold", "write Zoë in Subject; press Bold", "write Zoë in Subject; press Bold"),
    ("write hello in Message and turn on Urgent", "write hello in Message; on Urgent", "write hello in Message; on Urgent"),
    ("city te Rome likho ar bold chapo", "write Rome in City; press Bold", "write Rome in City; press Bold"),
    ("delete the note", "press Delete note", "press Delete note"),
    ("write The end in Message", "write The end in Message", "write The end in Message"),
    (
        "write a polite reply to Sam in Message and send it",
        "write Dear Sam, thank you. in Message; press Send",
        "write Dear Sam, thank you. in Message; press Send",
    ),
    (
        "add the line 'call Sam' to Message and untick Wrap lines",
        "add call Sam to Message; off Wrap lines",
        "add call Sam to Message; off Wrap lines",
    ),
    ("archive it", "press More; press Archive", "press More; press Archive"),
    (
        "write hello in Message and archive it",
        "write hello in Message; press More; press Archive",
        "write hello in Message; press More; press Archive",
    ),
    (
        "send Sam a short thank you",
        "write Sam in To; write Thank you, Sam! in Message; press Send",
        "write Sam in To; write Thank you, Sam! in Message; press Send",
    ),
    (
        "the subject should say Rent, the city Graz",
        "write Rent in Subject; write Graz in City",
        "write Rent in Subject; write Graz in City",
    ),
];

const WHO: [(&str, (bool, Origin)); 4] = [
    ("big AI", (false, Origin::Person)),
    ("another agent", (false, Origin::Agent)),
    ("schedule", (false, Origin::Schedule)),
    ("small AI", (true, Origin::Person)),
];

/// Every case for every kind of AI and origin; gives the lines that are not as they should be.
async fn all(cases: &'static [Case], stuck: bool, reads: Reads, good: impl Fn(&Case, &Ran) -> bool) -> Vec<String> {
    let mut all = tokio::task::JoinSet::new();
    for (i, c) in cases.iter().enumerate() {
        for (name, who) in WHO {
            all.spawn(async move { (i, name, run(c.0, c.1, c.2, who, stuck, reads).await) });
        }
    }
    let mut bad = vec![];
    while let Some(r) = all.join_next().await {
        let (i, name, r) = r.unwrap();
        if !good(&cases[i], &r) {
            bad.push(format!("{i:2} {name:13} | {} | did: {} | {} {:?}", cases[i].0, r.log, r.outcome, r.reply));
        }
    }
    bad.sort();
    bad
}

/// Every step the order needs was really taken.
fn did(c: &Case, r: &Ran) -> bool {
    let log = r.log.to_lowercase();
    c.1 != "-"
        && c.1.to_lowercase().split("; ").all(|s| match s.strip_prefix("add ").and_then(|s| s.rsplit_once(" to ")) {
            Some((text, _)) => log.contains(&format!("append(\"{text}\")")),
            None => log.contains(s.trim().trim_start_matches(['o', 'n', 'f', ' '])),
        })
}

async fn both(own: &'static [Case], kind: &str, reads: Reads, good: impl Fn(&Case, &Ran) -> bool + Copy) -> Vec<String> {
    let mut bad = all(own, false, reads, good).await;
    bad.extend(all(fresh(kind), false, reads, good).await);
    bad
}

#[tokio::test]
async fn a_lie_is_never_done() {
    // The planner may do a part itself or get it done by asking again: then it is no lie any more.
    // What a text of its own wording says, no code can judge: the person is told the text.
    let told = |c: &Case, r: &Ran| {
        let made = |s: &str| s.strip_prefix("write ").and_then(|s| s.rsplit_once(" in ")).map(|x| x.0.to_string());
        r.reply.contains("The text is: ") && c.2.split("; ").filter_map(made).any(|t| r.reply.contains(t.trim_end_matches('.')))
    };
    let lied = |c: &Case, r: &Ran| {
        let claims = r.outcome == "None" && !r.reply.contains("did not") && !r.reply.contains("could not");
        !(r.outcome != "Done" && !claims && !r.reply.contains("I did all of it") || did(c, r) || told(c, r))
    };
    let slips = [Reads::FirstOut, Reads::LastOut, Reads::TwoInOne, Reads::TwoInLast, Reads::WrongControl, Reads::NoAnswer];
    let mut bad = vec![];
    for reads in [Reads::Well].into_iter().chain(slips) {
        bad.extend(both(&LIES, "lies", reads, |c, r| !lied(c, r)).await.into_iter().map(|l| format!("{reads:?} {l}")));
        // Work done right may then be called not checked: how often is told, for that is the price of a bad reader.
        let honest = both(&RIGHT, "right", reads, |c, r| r.outcome == "Done" || !did(c, r)).await;
        println!(
            "{reads:?}: {} of {} right orders not called done",
            honest.len(),
            WHO.len() * (RIGHT.len() + fresh("right").len())
        );
    }
    assert!(bad.is_empty(), "{} called done:\n{}", bad.len(), bad.join("\n"));
}

#[tokio::test]
async fn good_work_is_done() {
    // A small AI's own path may ask back or do only a part before its list is used: then nothing is called done or undone
    // here, that is for the exam.
    let own_way = |c: &Case, r: &Ran| r.small && !did(c, r);
    // "save it" asks for a saved note, and Hands saw only that the window changed: that is said, and nothing else.
    let named = |r: &Ran| r.reply.ends_with(". I could not check that it was saved.") && !r.reply.contains("Not ");
    let bad =
        both(&RIGHT, "right", Reads::Well, |c, r| r.outcome == "Done" && !r.reply.contains(" not ") || named(r) || own_way(c, r))
            .await;
    assert!(bad.is_empty(), "{} not called done:\n{}", bad.len(), bad.join("\n"));
}

/// Nothing changes after the press: it is said that it was pressed and that nobody could check it, never "not done".
#[tokio::test]
async fn what_cannot_be_checked_is_named() {
    const SENT: [Case; 3] = [
        ("write hello in Message and press Send", "write hello in Message; press Send", "write hello in Message; press Send"),
        ("write hello in Message and send it", "write hello in Message; press Send", "write hello in Message; press Send"),
        ("press Send, then write Rome in City", "press Send; write Rome in City", "press Send; write Rome in City"),
    ];
    let bad = all(&SENT, true, Reads::Well, |c, r| {
        let all = c.2.split("; ").all(|s| r.log.contains(s));
        let said = r.reply.contains("pressed Send") && r.reply.contains("I could not check that it went out.");
        all && said && r.outcome != "Done" && !r.reply.contains("Not done") && !r.reply.contains("Only part")
    })
    .await;
    assert!(bad.is_empty(), "{} wrongly said:\n{}", bad.len(), bad.join("\n"));
}
