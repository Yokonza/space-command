//! r39x: the last word on "done". Every word of the order that asks for something is held against the steps Hands saw
//! work; what no step stands for is said ("..., but not ..."), and so is a step nobody asked for. No AI, no question.

use super::*;
use sc_core::step::{FileOp, WindowAction};

/// Words that ask for nothing by themselves: where, how politely, and the plain verbs of writing, whose text and box
/// are checked instead.
#[rustfmt::skip]
pub(super) const SMALL: &[&str] = &[
    "a", "an", "the", "this", "that", "these", "those", "it", "its", "them", "they", "i", "im", "id", "ive", "me", "my", "you",
    "your", "we", "us", "our", "he", "she", "his", "her", "is", "are", "was", "be", "been", "am", "do", "does", "did", "done",
    "in", "into", "on", "onto", "to", "at", "of", "for", "from", "with", "by", "as", "off", "up", "out", "over", "there", "here",
    "and", "then", "also", "too", "so", "but", "or", "plus", "after", "before", "next", "now", "first", "finally", "last",
    "lastly", "once", "again", "well", "just", "only", "please", "pls", "plz", "kindly", "can", "could", "would", "will", "should", "shall",
    "must", "mind", "need", "needs", "want", "wants", "like", "lets", "let", "have", "has", "got", "get", "goes", "go", "going", "hey",
    "hi", "ok", "okay", "thanks", "thank", "much", "lot", "alright", "right", "yeah", "yes", "um", "uh", "actually", "oh",
    "space", "command", "one", "some", "any", "same", "thing", "things", "word", "words", "text", "value", "says", "say", "saying",
    "said", "lives", "write", "writing", "written", "type", "typing", "typed", "put", "putting", "enter", "entering", "fill", "filling",
    "filled", "set", "setting", "use", "using", "change", "make", "making", "give", "note", "jot", "down", "leave", "keep",
    "box", "boxes", "field", "fields", "window", "page", "tab", "app", "form", "screen", "button", "option", "row", "list",
    "item", "called", "named", "which", "what", "whatever", "where", "who", "when", "while", "press", "pressing", "click",
    "clicking", "hit", "tap", "push", "choose", "select", "pick", "choosing", "selecting", "picking", "chosen", "find", "look",
    "take", "grab", "read", "see", "show", "copy", "copied", "paste", "bring", "number", "wrote", "belongs", "missing", "each",
    "e", "te", "er", "r", "ar", "ta", "ti", "ke", "o", "tarpor", "tar", "age", "pore", "theke", "ja", "jeta", "ache", "nai",
    "likho", "lekho", "likhe", "likhun", "lekhen", "dao", "daw", "den", "diye", "din", "koro", "koren", "kore", "korun", "korte",
    "boshao", "bosao", "boshiye", "chap", "chapo", "ei", "oi", "eta", "ota", "seta", "oita", "eita", "amar", "amake", "ami",
    "tumi", "apni", "ektu", "hobe", "hoy", "holo", "ghor", "ghore", "bhai", "nao", "ekta", "moddhe", "shathe", "drop", "stick", "pop", "place", "insert", "mark", "sathe", "ekhane", "nothing", "else",
];
/// "the big box": how a box looks, not what it is called.
pub(super) const LOOKS: [&str; 7] = ["big", "large", "small", "main", "empty", "input", "other"];
/// Words that ask for something to be done to a file.
#[rustfmt::skip]
const ON_FILES: &[&str] = &[
    "move", "copy", "duplicate", "backup", "rename", "delete", "remove", "recycle", "trash", "erase", "muche", "create", "make",
    "banao", "count", "read", "poro", "list",
];

/// r39zd: how, how soon and how politely: asks for nothing, but where it can be part of a text.
#[rustfmt::skip]
const HOW: &[&str] = &[
    "quickly", "quick", "fast", "faster", "asap", "soon", "real", "really", "very", "maybe", "perhaps", "carefully", "properly",
    "nicely", "immediately", "urgently", "urgent", "ahead", "chance", "possible", "hurry", "plz", "pls", "bro", "jaldi", "joldi",
    "taratari", "ekhoni", "ekhon",
];

/// "quickly", "for my mom" at the end: said beside the order. Next to what was written it may be text that was left out.
fn aside(ws: &[String], i: usize, texts: &[String]) -> bool {
    let how = |w: &String| HOW.contains(&w.as_str());
    let whose = i > 1 && ws[i - 2] == "for" && ["my", "our"].contains(&ws[i - 1].as_str());
    let last = ws[i + 1..].iter().all(how) && !ws[i].contains(|c: char| c.is_ascii_digit());
    let before = ws[..i].iter().rev().find(|w| !how(w) && !["for", "my", "our"].contains(&w.as_str()));
    let after = ws[i + 1..].iter().find(|w| !how(w));
    (how(&ws[i]) || whose && last) && !before.into_iter().chain(after).any(|w| texts.contains(w))
}

/// What the last check found.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Gaps {
    /// Parts of the order no step stands for, in the person's words.
    pub(super) left: Vec<String>,
    /// What was done that the order does not say: whole short sentences.
    pub(super) extra: Vec<String>,
}

impl Gaps {
    /// All of the order was done, and nothing against it.
    pub(super) fn none(&self) -> bool {
        self.left.is_empty() && self.extra.is_empty()
    }

    /// `l` is told as not done by these lines already.
    pub(super) fn told(&mut self, lines: &[String]) {
        let same = |l: &String, t: &String| {
            let t = words(t);
            words(l).iter().any(|w| !SMALL.contains(&w.as_str()) && t.contains(w))
        };
        self.left.retain(|l| !lines.iter().any(|t| same(l, t)));
    }

    /// ", but not: "send it". You did not ask for Bold, but I used it." Private: no words of the order.
    pub(super) fn said(&self, private: bool) -> String {
        if *self == Self::default() {
            return String::new();
        }
        if private {
            return ", but not all of it was as you asked.".into();
        }
        let left: Vec<String> = self.left.iter().map(|l| quoted(l)).collect();
        let left = if left.is_empty() { String::new() } else { format!(", but not: {}.", left.join(", ")) };
        self.extra.iter().fold(left, |t, e| format!("{t} {e}"))
    }
}

/// What was done with the text it was done with, so that a slip is seen: "I wrote "hi" in Body."
/// r39zd: a password or a code said in the order is never said back.
fn secret(t: &str) -> bool {
    let has = |l: &[&str]| words(t).iter().any(|w| l.contains(&w.as_str()));
    has(&["password", "passcode", "cvv", "cvc"]) || has(&["pin", "otp"]) && t.contains(|c: char| c.is_ascii_digit())
}

/// Words of the order as they are told back.
pub(super) fn quoted(t: &str) -> String {
    if secret(t) { "the part with your password or code".into() } else { format!("\"{t}\"") }
}

/// Only the person's own words: what was copied out of a window is not read aloud.
pub(super) fn said(did: &[Did], request: &str) -> String {
    let own = if secret(request) { vec![] } else { words(request) };
    let mut all: Vec<String> = vec![];
    for d in did {
        let w = match &d.action {
            Act::Do(Action::SetText(t)) if !t.trim().is_empty() && words(t).iter().all(|w| own.contains(w)) => {
                format!("wrote \"{}\" in {}", clean(&t.chars().take(60).collect::<String>()), clean(&d.on))
            }
            _ => crate::effects::step_said(d),
        };
        if !all.contains(&w) {
            all.push(w);
        }
    }
    match all.as_slice() {
        [] => String::new(),
        [one] => format!("I {one}."),
        [rest @ .., last] => format!("I {} and {last}.", rest.join(", ")),
    }
}

pub(super) fn words(t: &str) -> Vec<String> {
    let t = t.to_lowercase().replace('\u{2019}', "'").replace("'s ", " ").replace('\'', "");
    t.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
}

/// The words a step stands for: what it was done with and how such a step is asked for.
pub(super) fn told_by(d: &Did) -> Vec<String> {
    let mut out = words(&d.on);
    let how = match &d.action {
        Act::Do(Action::SetText(t)) if t.trim().is_empty() => {
            "clear cleared empty delete erase remove wipe blank all everything muche mucho fele felo whole old"
        }
        Act::Do(Action::SetText(t) | Action::Type(t) | Action::Append(t)) | Act::Type(t) => {
            out.extend(words(t));
            "add append line new end bottom replace instead choose"
        }
        Act::Do(Action::Press) => "run start open show",
        // "size large", "red colour": what kind of choice it is.
        Act::Do(Action::Select) => "size colour color kind type sort choice scroll",
        Act::Do(Action::SetSwitch(true)) => "tick ticked check checked turn switch on enable mark activate",
        Act::Do(Action::SetSwitch(false)) => {
            "untick unticked uncheck turn switch off disable remove unmark clear tule tick bondho"
        }
        Act::Do(Action::Window(WindowAction::Close)) => "close closed closing shut exit quit bondho",
        Act::Do(Action::Window(w)) => {
            out.extend(words(&format!("{w:?}")));
            "bring front switch smaller bigger hide full"
        }
        Act::Do(Action::Keys(k)) => {
            out.extend(words(k));
            match k.to_lowercase().as_str() {
                "ctrl+s" => "save saved saving",
                "ctrl+p" => "print",
                "ctrl+z" => "undo back",
                _ => "key keys",
            }
        }
        Act::Do(Action::OpenLink { url, .. }) => {
            out.extend(words(url));
            "open opened start launch khulo go visit"
        }
        Act::Do(Action::OpenApp { .. }) => "open opened start launch khulo",
        Act::Do(Action::RunCommand { command, .. }) => {
            out.extend(words(command));
            "run command"
        }
        Act::Do(Action::File(op)) => return by_file(op),
        Act::Do(Action::Rename { from, to }) => {
            out.extend(words(&format!("{from} {to}")));
            "rename call"
        }
        _ => "",
    };
    out.extend(how.split(' ').map(String::from));
    out
}

fn by_file(op: &FileOp) -> Vec<String> {
    let (paths, how) = match op {
        FileOp::Rename { path, to } => (format!("{} {to}", path.display()), "rename make"),
        FileOp::Move { path, into, .. } => (format!("{} {}", path.display(), into.display()), "move"),
        FileOp::Copy { path, into, .. } => {
            (format!("{} {}", path.display(), into.display()), "copy duplicate backup make create")
        }
        FileOp::NewFolder { path } => (path.display().to_string(), "make create banao"),
        FileOp::Recycle { path, .. } => (path.display().to_string(), "delete remove recycle trash erase muche"),
        FileOp::Write { path, .. } => (path.display().to_string(), "make create"),
    };
    words(&paths).into_iter().chain(how.split(' ').map(String::from)).collect()
}

/// What a look on disk answers.
pub(super) fn by_look(l: &crate::files::Look) -> Vec<String> {
    let mut out = words(&format!("{:?}", l.ask));
    out.extend("count read poro list".split(' ').map(String::from));
    out
}

/// A slip of one letter, or the word's other endings ("saving", "saved" for Save).
fn meant(said: &str, own: &str) -> bool {
    let stem = |w: &str| ["ing", "ed", "es", "s", "e"].iter().find_map(|e| w.strip_suffix(e)).unwrap_or(w).to_string();
    let numbers = |w: &str| w.contains(|c: char| c.is_ascii_digit());
    // "recipt" for receipt, "titel" for title: two letters beside each other changed places, never "listen" for "silent".
    let swapped = || {
        let (a, b): (Vec<char>, Vec<char>) = (said.chars().collect(), own.chars().collect());
        let off: Vec<usize> = a.iter().zip(&b).enumerate().filter(|(_, (x, y))| x != y).map(|(i, _)| i).collect();
        a.len() == b.len() && matches!(off[..], [i, j] if j == i + 1 && a[i] == b[j] && a[j] == b[i])
    };
    let slip = said.len().min(own.len()) > 4 && (crate::files::told::apart(said, own) <= 1 || swapped());
    let same = facts::alike(said, own) || slip || stem(said).len() > 2 && stem(said) == stem(own);
    said == own || !numbers(said) && !numbers(own) && same
}

/// Files: the words of the parts that ask for a file step or name a file, and that nothing done stands for.
pub(super) fn left_on_files(request: &str, known: &[String]) -> Vec<String> {
    let stands = |w: &str| known.iter().any(|k| meant(w, k));
    let file = |t: &str| {
        t.trim_matches(|c: char| !c.is_alphanumeric())
            .rsplit_once('.')
            .is_some_and(|(n, e)| !n.is_empty() && (2..=4).contains(&e.len()) && e.chars().all(|c| c.is_ascii_alphabetic()))
    };
    let missed = |c: &String| {
        words(c).iter().any(|w| ON_FILES.contains(&w.as_str()) && !stands(w))
            || c.split_whitespace().filter(|t| file(t)).any(|t| !words(t).iter().all(|w| stands(w)))
    };
    plan::clauses(request).into_iter().filter(|c| !plan::forbids(c)).filter(missed).map(|c| tidy(&c, request)).collect()
}

fn tidy(c: &str, request: &str) -> String {
    let c = c.trim_matches([' ', ',', '.', ';', '!', '?']);
    // As the person wrote it: "city Rome", not "city rome".
    let own = request.to_ascii_lowercase().find(c).and_then(|i| request.get(i..i + c.len()));
    clean(own.unwrap_or(c))
}

/// The order is in another language than the English and Banglish these checks read: most of the words that no step
/// and no control stands for are strange, or one is in other letters. `whole`: one step did all but a word or two.
pub(super) fn foreign(request: &str, did: &[Did], screen: &[Item], whole: bool) -> bool {
    let mut known: Vec<String> = did.iter().flat_map(told_by).collect();
    known.extend(screen.iter().flat_map(|c| words(&c.name)));
    let rest: Vec<String> = words(&plan::unquoted(request)).into_iter().filter(|w| !known.iter().any(|k| meant(w, k))).collect();
    let strange = rest.iter().filter(|w| !SMALL.contains(&w.as_str()) && !number(w)).count();
    rest.iter().any(|w| !w.is_ascii())
        || strange > usize::from(!whole) && strange * 2 + usize::from(whole) > rest.len() && !small::english(request)
}

fn number(w: &str) -> bool {
    w.chars().all(|c| c.is_ascii_digit())
}

/// What still stands at the end: not a text or a switch that a later step or the last look at the window took back.
pub(super) fn standing(did: &[Did], screen: &[Item]) -> Vec<Did> {
    let flat = |t: &str| words(t).join(" ");
    let stands = |(i, d): (usize, &Did)| {
        let later = || did[i + 1..].iter();
        match &d.action {
            Act::Do(Action::SetText(t)) => {
                let again = later()
                    .any(|l| l.on == d.on && matches!(&l.action, Act::Do(Action::SetText(n)) if !flat(n).contains(&flat(t))));
                let mut shown = screen.iter().filter(|c| c.name == d.on).filter_map(|c| c.value.as_deref());
                // A box that a later press emptied was sent.
                let kept = match (shown.next(), shown.next()) {
                    (Some(v), None) if flat(v).is_empty() => flat(t).is_empty() || later().next().is_some(),
                    (Some(v), None) => flat(v).contains(&flat(t)),
                    _ => true,
                };
                // "clear the city and write Rome in it": both were asked, so an emptied box counts as emptied.
                flat(t).is_empty() || !again && kept
            }
            Act::Do(Action::SetSwitch(on)) => {
                !later().any(|l| l.on == d.on && matches!(l.action, Act::Do(Action::SetSwitch(n)) if n != *on))
            }
            _ => true,
        }
    };
    did.iter().enumerate().filter(|x| stands(*x)).map(|x| x.1.clone()).collect()
}

/// The clause asks for a text to be written or sent.
pub(super) fn asks_text(ws: &[String]) -> bool {
    const WRITES: [&str; 7] = ["write", "type", "put", "add", "draft", "compose", "note"];
    ws.iter().any(|w| WRITES.contains(&w.as_str()) || crate::access::means("send").contains(&w.as_str()))
}

/// The places in a clause whose words the presses stand for besides the control's own name: the same order said with
/// another verb ("mail it" for Send), and the thing pressed for ("send the letter", "archive the thread").
fn by_presses(ws: &[String], did: &[Did]) -> Vec<bool> {
    const POINTS: [&str; 15] =
        ["the", "this", "that", "these", "those", "a", "an", "my", "your", "his", "her", "our", "their", "all", "it"];
    let points = |i: usize| ws.get(i).is_some_and(|w| POINTS.contains(&w.as_str()));
    let press = |d: &&Did| matches!(d.action, Act::Do(Action::Press) | Act::Click { .. });
    let names: Vec<String> = did.iter().filter(press).flat_map(|d| words(&d.on)).collect();
    let mut out = vec![false; ws.len()];
    for i in 0..ws.len() {
        let verb = |n: &String| meant(&ws[i], n) || crate::access::means(n).contains(&ws[i].as_str());
        if SMALL.contains(&ws[i].as_str()) || i > 0 && points(i - 1) || !names.iter().any(verb) {
            continue;
        }
        out[i] = true;
        if points(i + 1) {
            let thing = ws[i + 2..].iter().take_while(|w| !SMALL.contains(&w.as_str()) && !number(w)).count();
            out[i + 2..i + 2 + thing.min(3)].fill(true);
        }
    }
    out
}

/// What the last check knows besides the order and the steps.
#[derive(Default)]
pub(super) struct Seen<'a> {
    /// The window now, and as it was before the first step.
    pub(super) screen: &'a [Item],
    pub(super) was: &'a [Item],
    /// Words other things stand for: the window's name, a copied value's name, what was opened first.
    pub(super) also: &'a [String],
    /// Texts copied out of another window.
    pub(super) copied: &'a [String],
    /// The order holds words of another language that nobody put in English: they are not judged here.
    pub(super) unread: bool,
}

/// A press nobody asked for that did something: not one on the way (a menu, a dialog's button, a cookie bar), and not one
/// that left everything as it was, which is only told of ("I ... and pressed File.").
pub(super) fn uninvited(i: usize, did: &[Did], screen: &[Item], was: &[Item]) -> bool {
    let on = did[i].on.as_str();
    // It was not there before, or a control used after it was not; or its own press took it away.
    let new = |on: &str| !was.is_empty() && !on.is_empty() && !was.iter().any(|c| c.name == on);
    let gone = !screen.is_empty() && !screen.iter().any(|c| c.name == on);
    if did[i..].iter().any(|d| new(&d.on)) || gone {
        return false;
    }
    let wrote = |on: &str| did.iter().any(|d| d.on == on && matches!(d.action, Act::Do(Action::SetText(_) | Action::Append(_))));
    let holds = |c: &Item| matches!(c.kind, Kind::Edit | Kind::Document | Kind::ComboBox) && !c.password;
    // The control itself, or a box no step of ours wrote in, is not as it was before the first step.
    let marked = |w: &Item| {
        let now = screen.iter().find(|c| c.name == w.name && c.kind == w.kind);
        now.is_some_and(|c| w.name == on && c.on != w.on || holds(c) && !wrote(&w.name) && c.value != w.value)
    };
    sc_core::rules::changes(on) || was.is_empty() || was.iter().any(marked)
}

/// The order against what was done in the window.
pub(super) fn gaps(request: &str, did: &[Did], seen: &Seen) -> Gaps {
    let Seen { screen, was, also, copied, unread } = *seen;
    let mut out = Gaps::default();
    let mut known: Vec<String> = also.to_vec();
    known.extend(did.iter().flat_map(told_by));
    let on = |d: &Did| did.iter().filter(|x| x.on == d.on && matches!(x.action, Act::Do(Action::Press))).count();
    if did.iter().any(|d| on(d) > 1) {
        known.extend(["twice", "times", "two", "three", "2", "3"].map(String::from));
    }
    let low = words(request).join(" ");
    // "clear the city and write Rome": the new text took the place of the old. Cleared after it: a step of its own.
    const CLEAR: [&str; 6] = ["clear", "empty", "delete", "erase", "remove", "muche"];
    for d in did {
        if let Act::Do(Action::SetText(t)) = &d.action
            && let Some(at) = Some(words(t).join(" ")).filter(|t| !t.is_empty()).and_then(|t| low.rfind(&t))
        {
            known.extend(CLEAR.iter().filter(|c| low.rfind(*c).is_some_and(|i| i < at)).map(|c| c.to_string()));
        }
    }
    // r39zd: "the subject box" for Title: people call a box by another name. It is used, and the reply says which.
    let mut other: Vec<(String, String)> = vec![];
    for d in did {
        let Act::Do(Action::SetText(t) | Action::Append(t)) = &d.action else { continue };
        if words(&d.on).iter().any(|w| words(request).iter().any(|s| meant(s, w))) || copied.contains(t) {
            continue;
        }
        let known = |w: &String| {
            SMALL.contains(&w.as_str())
                || known.iter().any(|k| meant(w, k))
                || screen.iter().any(|c| words(&c.name).iter().any(|n| meant(w, n)))
        };
        for ws in plan::clauses(request).iter().map(|c| words(c)).filter(|ws| words(t).iter().any(|w| ws.contains(w))) {
            let is = |i: usize, l: &[&str]| ws.get(i).is_some_and(|w| l.contains(&w.as_str()));
            let led = |i: usize| i > 0 && is(i - 1, &["in", "into", "as"]);
            let at =
                |i: usize| is(i + 1, &["box", "field", "e", "te"]) || led(i) || i > 0 && is(i - 1, &["the", "my"]) && led(i - 1);
            other.extend(ws.iter().enumerate().filter(|(i, w)| at(*i) && !known(w)).map(|(_, w)| (w.clone(), d.on.clone())));
        }
    }
    for (name, on) in &other {
        known.push(name.clone());
        if !LOOKS.contains(&name.as_str()) {
            out.extra.push(format!("I see no {} box here, so I used {}.", clean(name), clean(on)));
        }
    }
    let stands = |w: &str| unread && !w.is_ascii() || SMALL.contains(&w) || known.iter().any(|k| meant(w, k));
    let all: Vec<String> = plan::clauses(request).into_iter().filter(|c| !plan::forbids(c)).collect();
    let texts: Vec<String> = did
        .iter()
        .filter_map(|d| if let Act::Do(Action::SetText(t) | Action::Append(t)) = &d.action { Some(words(t)) } else { None })
        .flatten()
        .collect();
    // Texts the AI made up: each stands for one part that asks for a text ("write a polite reply").
    let own = words(request);
    let made = |t: &String| !copied.contains(t) && words(t).iter().any(|w| !own.iter().any(|o| meant(o, w)));
    let mut made: Vec<(&str, &String)> = did
        .iter()
        .filter_map(|d| match &d.action {
            Act::Do(Action::SetText(t) | Action::Append(t) | Action::Type(t)) | Act::Type(t) if made(t) => {
                Some((d.on.as_str(), t))
            }
            _ => None,
        })
        .collect();
    let a_box = |w: &String| screen.iter().any(|c| words(&c.name).contains(w));
    for c in &all {
        let ws = words(c);
        let pressed = by_presses(&ws, did);
        // "order 123", "room 12": the number done says which.
        let counted = |i: usize| ws.get(i + 1).is_some_and(|n| number(n) && stands(n));
        // "a short thank you": how the text that was written should be.
        let how = |i: usize| {
            i > 0
                && ["a", "an", "some"].contains(&ws[i - 1].as_str())
                && ws.get(i + 1).is_some_and(|n| texts.contains(n))
                && asks_text(&ws)
        };
        let left =
            |i: usize, w: &str| !stands(w) && !pressed[i] && !counted(i) && !how(i) && (a_box(&ws[i]) || !aside(&ws, i, &texts));
        let mut missed: Vec<String> = ws.iter().enumerate().filter(|(i, w)| left(*i, w)).map(|(_, w)| w.clone()).collect();
        if !missed.is_empty() && !made.is_empty() && asks_text(&ws) {
            made.remove(0);
            // What it is about cannot be held against its words; a number or a box that was named can.
            missed.retain(|w| number(w) && !crate::effects::to_make(c) || a_box(w));
        }
        let some = ws.iter().enumerate().any(|(i, w)| !SMALL.contains(&w.as_str()) && (stands(w) || pressed[i]));
        match (missed.is_empty(), some || all.len() == 1) {
            (true, _) => {}
            (_, true) => out.left.push(missed.join(" ")),
            _ => out.left.push(tidy(c, request)),
        }
    }
    // What was written, box by box, against the box named for it.
    let parts: Vec<String> = all.iter().map(|c| words(c).join(" ")).collect();
    let whole = |hay: &str, n: &str| !n.is_empty() && format!(" {hay} ").contains(&format!(" {n} "));
    let said = |n: &str| parts.iter().any(|p| whole(p, n));
    let mut boxes: Vec<String> = vec![];
    for c in screen.iter().filter(|c| matches!(c.kind, Kind::Edit | Kind::Document | Kind::ComboBox) && !c.password) {
        let n = words(&c.name).join(" ");
        if !n.is_empty() && !boxes.contains(&n) {
            boxes.push(n);
        }
    }
    let wrote = |on: &str| did.iter().any(|d| d.on == on && matches!(d.action, Act::Do(Action::SetText(_) | Action::Append(_))));
    let main = screen
        .iter()
        .find(|c| c.kind == Kind::Document && !c.password)
        .map(|c| words(&c.name).join(" "))
        .or(boxes.first().cloned());
    let is_main = |d: &Did| wrote(&d.on) && Some(words(&d.on).join(" ")) == main;
    // "mail it" for Send.
    let said_so = |w: &str, on: &str| words(on).iter().any(|n| crate::access::means(n).contains(&w));
    for (i, d) in did.iter().enumerate() {
        let name = words(&d.on).join(" ");
        let drop = screen.iter().any(|c| c.kind == Kind::ComboBox && c.name == d.on);
        // Words nobody could read may name it: "বোল্ড চাপো" is Bold.
        let named = unread
            || words(&d.on).iter().any(|w| words(request).iter().any(|s| meant(s, w)))
            // "lives in Graz" names the City box.
            || low.contains("lives in ") && words(&d.on).iter().any(|w| w == "city" || w == "town");
        // Added below an old text or put in its place: which of the two the order says.
        let old = was.iter().find(|c| c.name == d.on).and_then(|c| c.value.as_deref()).filter(|v| !v.trim().is_empty());
        let asks = |l: &[&str]| own.iter().any(|w| l.contains(&w.as_str()));
        match (&d.action, old) {
            (Act::Do(Action::Append(t)), Some(_))
                if !copied.contains(t)
                    && !asks(&["add", "append", "line", "new", "end", "bottom", "below", "under", "also", "too"]) =>
            {
                out.extra.push(format!("I put it below what was in {} already.", clean(&d.on)));
            }
            (Act::Do(Action::SetText(t)), Some(o))
                if ["add", "append"].iter().any(|a| low.contains(&format!("{a} {}", words(t).join(" "))))
                    && !words(t).is_empty()
                    && !t.contains(o) =>
            {
                out.extra.push(format!("What was in {} before is gone.", clean(&d.on)));
            }
            _ => {}
        }
        match &d.action {
            Act::Do(Action::SetText(t) | Action::Append(t)) if !t.trim().is_empty() && !copied.contains(t) => {
                // "wants that as its item": a word that only points is no text, unless it is in quotes.
                const POINTS: [&str; 12] =
                    ["it", "its", "that", "this", "them", "these", "those", "as", "the", "same", "well", "one"];
                let quoted = crate::effects::quoted(request).iter().any(|&(a, b)| request[a..b].eq_ignore_ascii_case(t));
                if !quoted && words(t).iter().all(|w| POINTS.contains(&w.as_str())) {
                    out.extra.push(format!("The text I wrote is \"{}\".", clean(t)));
                }
                let t = words(t).join(" ");
                // "city Khulna", "Khulna in the city box": the box beside the text is the one meant.
                let beside = |b: &str| {
                    let near = ["", "is ", "to ", "box ", "field ", "e ", "te ", "ta ", "box e "];
                    let after = ["in ", "in the ", "into ", "into the ", "on the ", "as ", "as the "];
                    near.iter().any(|n| said(&format!("{b} {n}{t}"))) || after.iter().any(|a| said(&format!("{t} {a}{b}")))
                };
                let has = |b: &str| {
                    did.iter().any(|x| {
                        words(&x.on).join(" ") == b && matches!(&x.action, Act::Do(Action::SetText(o)) if words(o).join(" ") == t)
                    })
                };
                if let Some(b) = boxes.iter().find(|b| **b != name && beside(b) && !has(b)).filter(|_| !beside(&name)) {
                    out.extra.push(format!("You said {b}, but it went in {}.", clean(&d.on)));
                } else if !named
                    && !drop
                    && did
                        .iter()
                        .any(|x| x.on != d.on && matches!(&x.action, Act::Do(Action::SetText(o)) if words(o).join(" ") == t))
                {
                    // "the city should be Rome, change it": Rome in City, and once more in a box nobody named.
                    out.extra.push(format!("It went in {} too, which you did not name.", clean(&d.on)));
                } else if !named && !drop && !other.iter().any(|o| o.1 == d.on) && boxes.len() > 1 && !did.iter().any(is_main) {
                    // Beside a text in the large box, a name in To is no guess.
                    out.extra.push(format!("You did not name a box; I used {}.", clean(&d.on)));
                }
            }
            Act::Do(Action::Press | Action::Select | Action::SetSwitch(_)) | Act::Click { .. } if !d.on.trim().is_empty() => {
                if plan::forbidden(request, &d.on) {
                    out.extra.push(format!("I pressed {}, though you said not to.", clean(&d.on)));
                } else if !named && !words(request).iter().any(|w| said_so(w, &d.on)) && uninvited(i, did, screen, was) {
                    out.extra.push(format!("You did not ask for {}, but I used it.", clean(&d.on)));
                } else if let Act::Do(Action::SetSwitch(to)) = d.action {
                    // "urgent off", "wrap off": the words beside its name say which way.
                    let off = ["off", "untick", "unticked", "uncheck", "disable", "unmark", "tule", "bondho"];
                    let about = all.iter().map(|c| words(c)).find(|c| words(&d.on).iter().any(|n| c.iter().any(|w| meant(w, n))));
                    if about.is_some_and(|c| c.iter().any(|w| off.contains(&w.as_str())) == to) {
                        out.extra.push(format!(
                            "I turned {} {}, and you said the other way.",
                            clean(&d.on),
                            if to { "on" } else { "off" }
                        ));
                    }
                }
            }
            _ => {}
        }
    }
    out.extra.dedup();
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_value_goes_in_the_one_box_named() {
        let item = |n, kind, name: &str| Item {
            n,
            kind,
            name: name.into(),
            value: None,
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let screen = [item(1, Kind::Document, "Body"), item(2, Kind::Edit, "City"), item(3, Kind::Edit, "Phone")];
        let wrote =
            |on: &str, t: &str| Did { action: Act::Do(Action::SetText(t.into())), on: on.into(), proof: Proof::ResultChecked };
        let check = |said: &str, did: &[Did]| gaps(said, did, &Seen { screen: &screen, ..Default::default() });
        let twice = check("the city should be Rome, change it", &[wrote("City", "Rome"), wrote("Body", "Rome")]);
        assert_eq!(twice.extra, ["It went in Body too, which you did not name."]);
        let wrong = check("phone 0171 and city Rome", &[wrote("Phone", "0171"), wrote("Phone", "Rome")]);
        assert_eq!(wrong.extra, ["You said city, but it went in Phone."]);
        assert_eq!(check("city Rome, phone 0171", &[wrote("City", "Rome"), wrote("Phone", "0171")]), Gaps::default());
        assert_eq!(check("write Rome", &[wrote("Body", "Rome")]), Gaps::default());
    }

    fn boxes() -> [Item; 5] {
        let item = |n, kind, name: &str| Item {
            n,
            kind,
            name: name.into(),
            value: None,
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let (body, edit, button) = (Kind::Document, Kind::Edit, Kind::Button);
        [
            item(1, body, "Body"),
            item(2, edit, "City"),
            item(3, edit, "Title"),
            item(4, button, "Bold"),
            item(5, button, "Save note"),
        ]
    }
    fn wrote(on: &str, t: &str) -> Did {
        Did { action: Act::Do(Action::SetText(t.into())), on: on.into(), proof: Proof::ResultChecked }
    }
    fn pressed(on: &str) -> Did {
        Did { action: Act::Do(Action::Press), on: on.into(), proof: Proof::ResultChecked }
    }

    #[test]
    fn an_order_in_bangla_letters_gets_no_reproach() {
        let did = [wrote("City", "Rome"), pressed("Bold")];
        assert_eq!(
            gaps("শহর Rome লেখো আর বোল্ড চাপো", &did, &Seen { screen: &boxes(), unread: true, ..Default::default() }),
            Gaps::default()
        );
    }

    #[test]
    fn words_beside_the_order_ask_for_nothing() {
        let note = |said: &str, did: &[Did]| gaps(said, did, &Seen { screen: &boxes(), ..Default::default() });
        let body = [wrote("Body", "hello")];
        for said in [
            "quickly write hello in the body",
            "write hello in the body for my mom",
            "write hello in the body real fast please",
            "body te hello likho taratari",
        ] {
            assert_eq!(note(said, &body), Gaps::default(), "{said}");
        }
        assert_eq!(
            note("write hello in the body asap and press bold", &[wrote("Body", "hello"), pressed("Bold")]),
            Gaps::default()
        );
        assert_eq!(note("write rent recipt in the titel", &[wrote("Title", "rent receipt")]), Gaps::default());
        let form = [wrote("Title", "Nina"), wrote("City", "Graz")];
        assert_eq!(note("fill it out for me. title's Nina, lives in Graz", &form), Gaps::default());
        // A text cut short is still told.
        assert_eq!(note("write come quickly in the body", &[wrote("Body", "come")]).left, ["quickly"]);
        assert_eq!(note("write really good in the body", &[wrote("Body", "good")]).left, ["really"]);
        assert_eq!(note("write hello for my mom", &body).left, ["mom"]);
        assert_eq!(note("write hello in the body and mail it to my mom", &body).left, ["mail it to my mom"]);
    }

    #[test]
    fn a_copied_value_is_not_read_aloud() {
        let order = "copy the balance into the body and mail it";
        assert_eq!(said(&[wrote("Body", "48,210.55")], order), "I wrote in Body.");
        assert_eq!(said(&[wrote("Body", "hello")], "write Hello in the body"), "I wrote \"hello\" in Body.");
    }

    #[test]
    fn a_password_said_is_not_said_back() {
        let order = "write hello in the body and password hunter2";
        let did = [wrote("Body", "hello")];
        let all = said(&did, order) + &gaps(order, &did, &Seen { screen: &boxes(), ..Default::default() }).said(false);
        assert_eq!(all, "I wrote in Body., but not: the part with your password or code.");
        assert_eq!(said(&[wrote("Body", "my pin is 1234")], "write my pin is 1234 in the body"), "I wrote in Body.");
    }
}
