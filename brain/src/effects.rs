//! The effects a request asks for, and whether Hands proved each one (review 6, #2 and #5).
//! A task is verified only when every effect asked for has enough proof. What was done is said from
//! Hands' answers, never from the AI's words.

use sc_core::protocol::{Act, Item};
use sc_core::result::Proof;
use sc_core::step::{Action, FileOp, Kind};

mod proof;
mod reading;
pub use proof::*;
pub use reading::*;

#[derive(Debug, Clone, PartialEq)]
pub enum Effect {
    /// "write 'x' in Body", "First name: Maya", "set Quantity to 3". `field` None: the box was not named.
    Write {
        field: Option<String>,
        text: String,
    },
    /// "choose Japan as the Country", "select Row 37".
    Choose {
        field: Option<String>,
        option: String,
    },
    Switch {
        name: String,
        on: bool,
    },
    /// "press Bold": the press is the effect, so Hands having sent it is enough.
    Press {
        name: String,
    },
    /// "add a new line 'x' at the end".
    Append {
        text: String,
    },
    Rename {
        from: String,
        to: String,
    },
    /// "move draft.txt to Documents": done by Hands on disk (`crate::files::asked`).
    File(FileOp),
    /// "save it", "send the email": a press that does this, seen to change something.
    Result {
        verb: String,
    },
}

/// One step Hands answered for: what it did, the control's name, and how sure Hands is.
#[derive(Debug, Clone)]
pub struct Did {
    pub action: Act,
    pub on: String,
    pub proof: Proof,
}

pub(crate) const RESULTS: [&str; 6] = ["save", "send", "submit", "print", "post", "delete"];
/// The same in Bangla, Banglish, Hindi, Spanish, German and French, by how the word starts ("পাঠিয়ে", "guárdalo"), in any
/// order: "likho and then pathao" is two languages.
pub(crate) const RESULTS_ABROAD: [&str; 42] = [
    "পাঠা",
    "পাঠি",
    "সেভ",
    "সংরক্ষণ",
    "মুছ",
    "মোছ",
    "ডিলিট",
    "প্রিন্ট",
    "পোস্ট",
    "জমা",
    "pathao",
    "pathiy",
    "muche",
    "भेज",
    "सेव",
    "सहेज",
    "हटा",
    "मिटा",
    "डिलीट",
    "प्रिंट",
    "bhej",
    "hata",
    "enviar",
    "envía",
    "envia",
    "guarda",
    "guárda",
    "borra",
    "bórra",
    "imprim",
    "schick",
    "sende",
    "speicher",
    "lösch",
    "druck",
    "envoie",
    "envoy",
    "enregistre",
    "sauvegarde",
    "supprime",
    "efface",
    "publi",
];
const VERBS: [&str; 25] = [
    "write", "type", "put", "enter", "fill", "set", "choose", "select", "pick", "press", "click", "tap", "hit", "turn", "switch",
    "add", "append", "rename", "save", "send", "submit", "print", "sort", "tick", "untick",
];
/// Words after which a verb starts a new part: "..., then press Bold", "and choose Japan".
const STARTS: [&str; 8] = ["and", "then", "please", "also", "now", "just", "to", "you"];

/// The request without a wake word or polite lead (r20): "Hey Space Command, could you please press Bold?" is
/// "press Bold", so it parses as the bare request. A polite "can you ...?" asks for a job, so its "?" goes too.
pub fn bare(request: &str) -> String {
    const LEADS: [&str; 14] = [
        "hey",
        "hi",
        "ok",
        "okay",
        "space command",
        "please",
        "kindly",
        "can you",
        "could you",
        "would you",
        "will you",
        "i want you to",
        "i'd like you to",
        "i would like you to",
    ];
    let (mut s, mut asked) = (request.trim(), false);
    while let Some(w) = LEADS.iter().find(|w| {
        let l = s.get(..w.len()).unwrap_or("");
        l.eq_ignore_ascii_case(w) && !s[w.len()..].starts_with(|c: char| c.is_alphanumeric() || c == '\'')
    }) {
        asked |= w.ends_with("you");
        s = s[w.len()..].trim_start_matches([',', ':', '!', '.', ' ']);
    }
    let first = s.split_whitespace().next().unwrap_or("").to_lowercase();
    let job = VERBS.contains(&first.as_str()) || ["in", "on", "open", "make"].contains(&first.as_str());
    let mut s = if asked && job { s.trim_end().trim_end_matches('?') } else { s };
    // A polite tail goes too: "press Bold, thanks". After "no" or "yes" it is the name: "No, thanks".
    const TAILS: [&str; 5] = [", thanks", ", thank you", ", thx", ", please", " please"];
    loop {
        let t = s.trim_end().trim_end_matches(['.', '!']).trim_end();
        let low = t.to_ascii_lowercase();
        let Some(w) = TAILS.iter().find(|w| low.ends_with(*w)) else { break };
        let head = &t[..t.len() - w.len()];
        let last = head.rsplit(|c: char| !c.is_alphanumeric()).next().unwrap_or("").to_ascii_lowercase();
        if ["no", "yes"].contains(&last.as_str()) {
            break;
        }
        s = head;
    }
    if s.trim().is_empty() { request.trim().to_string() } else { s.to_string() }
}

/// The words of `name` stand whole in `text`: "row 37" is in "select row 37." but "row 3" is not.
pub fn says(text: &str, name: &str) -> bool {
    text.match_indices(name).any(|(i, _)| {
        let before = text[..i].chars().next_back().is_none_or(|c| !c.is_alphanumeric());
        before && text[i + name.len()..].chars().next().is_none_or(|c| !c.is_alphanumeric())
    })
}

/// Does a control's name call it what the person said? "Save note" is "save"; "Save" is "Save note".
pub fn calls(name: &str, asked: &str) -> bool {
    let (n, a) = (name.trim().to_lowercase(), asked.trim().to_lowercase());
    // Whole words: "Row 3" is not "Row 37".
    !n.is_empty() && !a.is_empty() && (says(&n, &a) || (n.len() >= 3 && says(&a, &n)))
}

/// Exactly the same words; only the spaces between them may differ.
fn same(a: &str, b: &str) -> bool {
    a.split_whitespace().eq(b.split_whitespace())
}

fn norm(s: &str) -> String {
    s.to_lowercase().split_whitespace().collect::<Vec<_>>().join(" ")
}

fn is_quote(c: char) -> bool {
    matches!(c, '\'' | '"' | '\u{2018}' | '\u{2019}' | '\u{201c}' | '\u{201d}')
}

/// Byte ranges of quoted text: a quote opens after a space or at the start and closes before a non-letter.
pub fn quoted(s: &str) -> Vec<(usize, usize)> {
    let mut out = vec![];
    let mut open: Option<usize> = None;
    let mut prev = ' ';
    for (i, c) in s.char_indices() {
        if is_quote(c) {
            let next = s[i + c.len_utf8()..].chars().next().unwrap_or(' ');
            match open {
                None if !prev.is_alphanumeric() => open = Some(i + c.len_utf8()),
                Some(o) if !next.is_alphanumeric() => {
                    out.push((o, i));
                    open = None;
                }
                _ => {}
            }
        }
        prev = c;
    }
    out
}

/// The quoted text at the start of `s` and what follows it.
fn lead_quote(s: &str) -> Option<(String, &str)> {
    let first = s.chars().next().filter(|c| is_quote(*c))?;
    let (a, b) = *quoted(s).first().filter(|q| q.0 == first.len_utf8())?;
    // The closing quote may be more than one byte: ” is three.
    let r = &s[b..];
    Some((s[a..b].to_string(), &r[r.chars().next().map_or(0, char::len_utf8)..]))
}

/// "Bold twice", "Bold 3 times": the rest and how many times; once when no count is said. Over 20 is not a
/// count we act on: none, so the part stays unparsed.
pub(crate) fn times(s: &str) -> (&str, usize) {
    let t = s.trim_end_matches([',', '.', ';', '!', ' ']);
    let l = t.to_ascii_lowercase();
    let words = ["once", "twice", "thrice"];
    if let Some(k) = words.iter().position(|w| l.ends_with(&format!(" {w}"))) {
        return (t[..t.len() - words[k].len()].trim_end(), k + 1);
    }
    let Some(head) = l.strip_suffix(" times") else { return (s, 1) };
    let (rest, count) = head.rsplit_once(' ').unwrap_or(("", head));
    let nums = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
    let k = count.parse::<usize>().ok().or_else(|| nums.iter().position(|w| *w == count).map(|i| i + 1));
    match k {
        Some(k @ 1..=20) => (t[..rest.len()].trim_end(), k),
        Some(_) => (s, 0),
        None => (s, 1),
    }
}

/// A name the person gave: "the Body box of SC Board" is "Body"; "the first box" is none.
fn name_of(s: &str) -> Option<String> {
    const STOP: [&str; 14] =
        ["box", "field", "button", "of", "and", "then", "on", "to", "in", "so", "with", "as", "from", "list"];
    const VAGUE: [&str; 13] = ["first", "second", "third", "last", "next", "this", "that", "it", "a", "an", "my", "one", "them"];
    let s = s.trim().trim_matches(|c: char| is_quote(c));
    let mut words: Vec<&str> = s
        .split_whitespace()
        .skip_while(|w| w.eq_ignore_ascii_case("the"))
        .enumerate()
        // A capital first word is a name: "in To", "press Next" (r32h).
        .take_while(|(i, w)| *i == 0 && w.starts_with(char::is_uppercase) || !STOP.contains(&w.to_lowercase().as_str()))
        .map(|(_, w)| w)
        .collect();
    // "SC Board's Body": the name is what the owner has.
    if let Some(i) = words.iter().rposition(|w| w.ends_with("'s") || w.ends_with("\u{2019}s")) {
        words.drain(..=i);
    }
    // "Wrap lines, thanks": a comma inside is more than a name.
    if words.iter().rev().skip(1).any(|w| w.ends_with(',')) {
        return None;
    }
    let first = words.first()?.to_lowercase();
    // "the first one" is no name, "First name" is: an ordinal is vague only with nothing but vague words after it.
    const ORDINAL: [&str; 5] = ["first", "second", "third", "last", "next"];
    let vague = match ORDINAL.contains(&first.as_str()) {
        true if words.len() == 1 && words[0].starts_with(char::is_uppercase) => false,
        true => words.iter().all(|w| VAGUE.contains(&w.to_lowercase().trim_matches(['.', ',']))),
        false => VAGUE.contains(&first.as_str()),
    };
    (!vague && words.len() <= 4).then(|| words.join(" ").trim_matches(['.', ',']).to_string())
}

/// The text up to the first of these words, and the rest after it.
fn cut<'a>(s: &'a str, at: &str) -> (&'a str, Option<&'a str>) {
    let l = s.to_ascii_lowercase();
    match l.match_indices(at).find(|(i, _)| *i > 0) {
        Some((i, _)) => (&s[..i], Some(&s[i + at.len()..])),
        None => (s, None),
    }
}

/// Every effect the request names, in order. Unsure parts give none, never a guess.
pub fn asked(request: &str) -> Vec<Effect> {
    parts(request).1.into_iter().flat_map(|p| p.0).collect()
}

/// One key per effect of `asked`: an effect must be done after every effect with a smaller key. Equal keys are in
/// any order: "A and B" may be done as B then A; "A, then B", "after that", "1. A 2. B" ask for an order.
/// A save, send or submit always comes after what the request names before it: it commits that.
pub fn order(request: &str) -> Vec<i32> {
    let mut top = i32::MIN;
    let parts = parts(request).1;
    let keyed = parts.iter().flat_map(|p| p.0.iter().map(move |e| (e, p.2)));
    keyed
        .map(|(e, k)| {
            // Only a save with no order of its own: "press Beta after you save" keeps the save first (review 9b, #4).
            let k = if matches!(e, Effect::Result { .. }) && top == k { top + 1 } else { k };
            top = top.max(k);
            k
        })
        .collect()
}

/// Random requests of mixed scripts and parser words, for tests that must never panic (review 8b).
#[cfg(test)]
pub(crate) fn random_texts(n: usize) -> Vec<String> {
    const BITS: [&str; 52] = [
        "press ",
        "click ",
        "turn ",
        "switch ",
        "on",
        "off",
        " on",
        " off",
        "twice",
        " once",
        " 3 times",
        " times",
        "after",
        " after that",
        " too",
        "fill in ",
        "write ",
        "rename ",
        " to ",
        " in ",
        " as ",
        "'",
        "\"",
        "\u{201c}",
        "\u{201d}",
        ",",
        ".",
        ":",
        " and ",
        "保存",
        "সং",
        "ح",
        "💾",
        "é",
        "the ",
        "İ",
        "ß",
        "12.5",
        "$",
        "?",
        "!",
        "not ",
        "don't ",
        "set ",
        " window",
        " page",
        "save",
        "done",
        "<script",
        "http://",
        " the ",
        "\n",
    ];
    let mut x: u64 = 0x9e37_79b9_7f4a_7c15;
    (0..n)
        .map(|_| {
            let mut s = String::new();
            for _ in 0..1 + (x >> 40) % 9 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                s.push_str(BITS[(x % BITS.len() as u64) as usize]);
            }
            s
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn w(f: Option<&str>, t: &str) -> Effect {
        Effect::Write { field: f.map(String::from), text: t.into() }
    }
    fn p(n: &str) -> Effect {
        Effect::Press { name: n.into() }
    }

    /// r33y: orders 24, 25, 27 and 38 of the forty, as said with no comma after the place, with testwin's boxes.
    #[test]
    fn the_forty_orders_forms_dates_and_two_parts() {
        use sc_core::step::Kind;
        let it = |n: u32, kind: Kind, name: &str| Item {
            n,
            kind,
            name: name.into(),
            value: None,
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let board = vec![
            it(1, Kind::Edit, "Body"),
            it(3, Kind::Button, "Save note"),
            it(5, Kind::CheckBox, "Wrap lines"),
            it(6, Kind::Edit, "First name"),
            it(7, Kind::Edit, "City"),
            it(8, Kind::Edit, "Phone"),
        ];
        let form = [w(Some("first name"), "Maya"), w(Some("city"), "Dhaka"), w(Some("phone"), "5550142")];
        let wrap = Effect::Switch { name: "wrap lines".into(), on: true };
        let save = Effect::Result { verb: "save".into() };
        let cases: Vec<(&str, Vec<Effect>)> = vec![
            ("in sc board put buy milk in the body and save it", vec![w(Some("body"), "buy milk"), save]),
            ("in sc board fill in first name Maya, city Dhaka, phone 5550142", form.to_vec()),
            ("fill first name Maya city Dhaka phone 5550142 in sc board", form.to_vec()),
            ("in sc board set first name to Maya, city to Dhaka and phone to 5550142", form.to_vec()),
            ("on the form page set the birthday to 14 march 1990", vec![w(Some("birthday"), "14 march 1990")]),
            ("fill first name Maya in sc board and then turn on wrap lines", vec![w(Some("first name"), "Maya"), wrap.clone()]),
            ("fill first name Maya in sc board then turn on wrap lines", vec![w(Some("first name"), "Maya"), wrap.clone()]),
            ("in sc board put Maya in first name and tick wrap lines", vec![w(Some("first name"), "Maya"), wrap]),
        ];
        for (said, want) in cases {
            let named = with_names(said, &board, "SC Board");
            assert_eq!(asked_all(&named), Some(want), "{said} ({named})");
        }
        // r33rh: words after the value that do not name the window are part of it.
        assert_eq!(with_names("fill in body Meet in the lobby", &board, "SC Board"), "fill in body: Meet in the lobby");
        for (said, want) in [
            ("fill in body call my phone tomorrow", "fill in body: call my phone tomorrow"),
            ("fill in body welcome to the city hall", "fill in body: welcome to the city hall"),
            ("fill in body phone home", "fill in body: phone home"),
            ("fill in body call my phone city Dhaka", "fill in body: call my phone, city: Dhaka"),
        ] {
            assert_eq!(with_names(said, &board, "SC Board"), want);
        }
        // A time first is a schedule, never a place.
        assert_eq!(asked_all("in 20 minutes type hello"), None);
    }

    #[test]
    fn every_effect_of_the_scoreboard_requests() {
        let c = |o: &str, f: Option<&str>| Effect::Choose { field: f.map(String::from), option: o.into() };
        let cases: Vec<(&str, Vec<Effect>)> = vec![
            ("Turn on Wrap lines in SC Board.", vec![Effect::Switch { name: "Wrap lines".into(), on: true }]),
            (
                "In SC Board, fill in First name: Maya, City: Dhaka, Phone: 5550142.",
                vec![w(Some("First name"), "Maya"), w(Some("City"), "Dhaka"), w(Some("Phone"), "5550142")],
            ),
            (
                "Write 'the train leaves at nine' in the Body box of SC Board, then press Bold.",
                vec![w(Some("Body"), "the train leaves at nine"), p("Bold")],
            ),
            (
                "In SC Board, write 'buy milk' in the Body box and press Save note.",
                vec![w(Some("Body"), "buy milk"), p("Save note")],
            ),
            ("In SC Board, select Row 37 in the list.", vec![c("Row 37", None)]),
            ("Press Send in SC Board.", vec![p("Send")]),
            ("Press the Print button in SC Board.", vec![p("Print")]),
            (
                "On the Form page, type Maya Rahman in Full name and choose Japan as the Country.",
                vec![w(Some("Full name"), "Maya Rahman"), c("Japan", Some("Country"))],
            ),
            ("On the Form page, set Birthday to 14 March 1990.", vec![w(Some("Birthday"), "14 March 1990")]),
            (
                "On the Form page, choose Large as the size and write 'leave at the door' in Notes.",
                vec![c("Large", Some("size")), w(Some("Notes"), "leave at the door")],
            ),
            ("On the Orders page, what is the total of order number 123?", vec![]),
            (
                "On the Mail page, write 'Yes, noon works' in the Message box and press Send.",
                vec![w(Some("Message"), "Yes, noon works"), p("Send")],
            ),
            ("On the Shop page, set Quantity to 3 and press Add to cart.", vec![w(Some("Quantity"), "3"), p("Add to cart")]),
            ("On the Offer page, press No thanks.", vec![p("No thanks")]),
            (
                "On the Notes page, add a new line 'call Sam at five' at the end of the note.",
                vec![Effect::Append { text: "call Sam at five".into() }],
            ),
            ("In Calculator, work out 12 times 34 with its buttons.", vec![]),
            (
                "In the Explorer window sc-files, rename draft.txt to final.txt.",
                vec![Effect::Rename { from: "draft.txt".into(), to: "final.txt".into() }],
            ),
            (
                "In Notepad, add the line 'meeting moved to 3pm' at the end of the text.",
                vec![Effect::Append { text: "meeting moved to 3pm".into() }],
            ),
            ("Write 'x' in the Body box and save it.", vec![w(Some("Body"), "x"), Effect::Result { verb: "save".into() }]),
            ("write 'press here' in Body", vec![w(Some("Body"), "press here")]),
            ("type hello", vec![w(None, "hello")]),
            ("write a poem", vec![]),
            ("type it", vec![]),
            ("press Enter", vec![]),
        ];
        for (req, want) in cases {
            assert_eq!(asked(req), want, "{req}");
        }
    }

    #[test]
    fn only_a_request_understood_whole_is_planned_without_the_ai() {
        assert!(asked_all("In SC Board, fill in First name: Maya, City: Dhaka, Phone: 5550142.").is_some_and(|e| e.len() == 3));
        assert!(asked_all("On the Shop page, set Quantity to 3 and press Add to cart.").is_some());
        for no in [
            "In Calculator, work out 12 times 34 with its buttons.",
            "What does the status say in SC Board?",
            "Please could you press Save",
            "open paint and pick the pencil",
            "Find the total, then press Save.",
        ] {
            assert!(asked_all(no).is_none(), "{no}");
        }
    }

    /// Review 7, #3: a part the parser could not turn into an effect is named, so the task cannot be verified.
    #[test]
    fn wake_and_polite_words_read_as_the_bare_request() {
        let bare_one = "In SC Board, fill in First name: Maya, City: Dhaka.";
        for lead in [
            "Hey Space Command, ",
            "Space Command, ",
            "please ",
            "Can you please ",
            "could you ",
            "Would you ",
            "I want you to ",
            "hey space command please ",
        ] {
            let r = format!("{lead}{bare_one}");
            assert_eq!(bare(&r), bare_one, "{r}");
            assert_eq!(asked(&bare(&r)), asked(bare_one));
            assert!(unparsed(&bare(&r)).is_empty(), "{r}");
        }
        assert_eq!(bare("Can you press Bold in SC Board?"), "press Bold in SC Board");
        // A real question keeps its mark; a word that only starts like a lead stays.
        assert_eq!(bare("Can you tell me what the status says?"), "tell me what the status says?");
        assert_eq!(bare("Pleased to press Bold"), "Pleased to press Bold");
        assert_eq!(bare("please"), "please");
    }

    #[test]
    fn every_part_not_understood_is_named() {
        let bad = "In SC Board, fill in First name: Maya, City: Dhaka, Phone 5550142.";
        assert_eq!(unparsed(bad), vec!["Phone 5550142"]);
        assert!(asked_all(bad).is_none(), "a malformed field is not planned without the AI");
        assert_eq!(unparsed("Find the total, then press Save."), vec!["Find the total"]);
        assert_eq!(unparsed("Write 'x' in Body and write a poem."), vec!["write a poem"]);
        for ok in [
            "In SC Board, fill in First name: Maya, City: Dhaka, Phone: 5550142.",
            "Please could you press Save",
            "open paint and pick the pencil",
            "On the Shop page, set Quantity to 3 and press Add to cart.",
        ] {
            assert!(unparsed(ok).is_empty(), "{ok}: {:?}", unparsed(ok));
        }
    }

    /// Review 7, #4: every field value is checked against the final screen: swapped, overwritten, or in one of two
    /// boxes with the same name is not proven.
    #[test]
    fn field_values_are_checked_together_on_the_final_screen() {
        let set = |t: &str, on: &str| did(Act::Do(Action::SetText(t.into())), on, Proof::ResultChecked);
        let bx = |name: &str, v: Option<&str>| Item {
            n: 1,
            kind: Kind::Edit,
            name: name.into(),
            value: v.map(String::from),
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let (maya, dhaka) = (w(Some("First name"), "Maya"), w(Some("City"), "Dhaka"));
        // Out of sight: only the journal speaks, and each value must have gone to its own box.
        let swapped = [set("Dhaka", "First name"), set("Maya", "City")];
        assert!(!maya.proven(&swapped, &[]) && !dhaka.proven(&swapped, &[]), "swapped values");
        let right = [set("Maya", "First name"), set("Dhaka", "City")];
        assert!(maya.proven(&right, &[]) && dhaka.proven(&right, &[]));
        // Written, then overwritten: the final screen decides.
        let screen = [bx("First name", Some("Dhaka")), bx("City", Some("Dhaka"))];
        assert!(!maya.proven(&right, &screen), "overwritten field");
        let later = [set("Maya", "First name"), set("Dhaka", "First name")];
        assert!(!maya.proven(&later, &[]), "a later write to the same box");
        // Two boxes called City: which one holds it cannot be told.
        let twins = [bx("City", Some("Dhaka")), bx("City", None)];
        assert!(!dhaka.proven(&right, &twins), "same-named control");
        // "Name" is the box called exactly that, not "Full name".
        let named = [bx("Name", Some("Maya")), bx("Full name", None)];
        assert!(w(Some("Name"), "Maya").proven(&[], &named));
    }

    /// Review 7, #5: each recipe has its own proof. Append keeps the old text with the new at its end; rename has the
    /// right source gone and the target there; save is seen saved; a print canceled is not done.
    #[test]
    fn each_recipe_has_its_own_proof() {
        let doc = |v: &str| Item {
            n: 1,
            kind: Kind::Document,
            name: "Text editor".into(),
            value: Some(v.into()),
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let add = Effect::Append { text: "call Sam".into() };
        let set = |t: &str| did(Act::Do(Action::SetText(t.into())), "Text editor", Proof::ResultChecked);
        let before = [doc("buy milk")];
        assert!(add.proven_since(&before, &[set("buy milk\ncall Sam")], &[doc("buy milk\ncall Sam")]));
        assert!(!add.proven_since(&before, &[set("call Sam")], &[doc("call Sam")]), "a replacement is not an append");
        assert!(!add.proven_since(&before, &[set("call Sam\nbuy milk")], &[doc("call Sam\nbuy milk")]), "not at the end");
        let hands = did(Act::Do(Action::Append("call Sam".into())), "Text editor", Proof::ResultChecked);
        assert!(add.proven_since(&before, std::slice::from_ref(&hands), &[]), "Hands' own append, box out of sight");
        assert!(!add.proven_since(&before, &[hands], &[doc("call Sam")]), "the final screen lost the old text");

        let mv = Effect::Rename { from: "draft.txt".into(), to: "final.txt".into() };
        let ren = |f: &str| did(Act::Do(Action::Rename { from: f.into(), to: "final.txt".into() }), "", Proof::ResultChecked);
        let file = |n: &str| Item { kind: Kind::ListItem, name: n.into(), value: None, ..doc("") };
        assert!(mv.proven(&[ren("draft.txt")], &[file("final.txt")]));
        assert!(!mv.proven(&[ren("notes.txt")], &[]), "another file was renamed");
        assert!(!mv.proven(&[ren("draft.txt")], &[file("draft.txt"), file("final.txt")]), "the source is still there");

        let key = |k: &str, p: Proof| did(Act::Do(Action::Keys(k.into())), "", p);
        let press = |n: &str, p: Proof| did(Act::Do(Action::Press), n, p);
        let print = Effect::Result { verb: "print".into() };
        assert!(!print.proven(&[key("ctrl+p", Proof::ScreenChanged)], &[]), "only the print window opened");
        // Review 8, B13: the print window closing is no proof a job went out; only a checked result is.
        assert!(!print.proven(&[key("ctrl+p", Proof::ScreenChanged), press("Print", Proof::ScreenChanged)], &[]));
        assert!(print.proven(&[key("ctrl+p", Proof::ScreenChanged), press("Print", Proof::ResultChecked)], &[]));
        assert!(!print.proven(&[key("ctrl+p", Proof::ScreenChanged), press("Cancel", Proof::ScreenChanged)], &[]), "canceled");
        let save = Effect::Result { verb: "save".into() };
        assert!(!save.proven(&[key("ctrl+s", Proof::ScreenChanged)], &[]), "a Save As window opened is not saved");
        assert!(save.proven(&[key("ctrl+s", Proof::ResultChecked)], &[]));
        assert!(!save.proven(&[press("Save", Proof::ResultChecked), press("Cancel", Proof::ScreenChanged)], &[]), "canceled");
    }

    /// r20: a web date field reads empty while its parts hold the date, the month as its number.
    #[test]
    fn a_date_field_that_reads_empty_is_proven_by_its_parts() {
        let edit = |n: &str, v: &str| Item {
            n: 1,
            kind: Kind::Edit,
            name: n.into(),
            value: Some(v.into()),
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let form =
            |y: &str| [edit("Birthday", ""), edit("Day Birthday", "14"), edit("Month Birthday", "03"), edit("Year Birthday", y)];
        let date = w(Some("Birthday"), "14 March 1990");
        let wrote = |p| [did(Act::Do(Action::SetText("14 March 1990".into())), "Birthday", p)];
        assert!(date.proven(&wrote(Proof::ResultChecked), &form("1990")));
        assert!(!date.proven(&wrote(Proof::ScreenChanged), &form("1990")), "the write was not checked");
        assert!(!date.proven(&wrote(Proof::ResultChecked), &form("1991")), "a part holds another year");
        assert!(!date.proven(&wrote(Proof::ResultChecked), &form("1990")[..1]), "no parts: the box itself is empty");
    }

    fn did(a: Act, on: &str, proof: Proof) -> Did {
        Did { action: a, on: on.into(), proof }
    }

    /// Omar's "Express" chosen is no proof for Rina's.
    #[test]
    fn an_option_chosen_in_another_row_is_no_proof() {
        let one = |n: u32, on: bool| Item {
            n,
            kind: Kind::RadioButton,
            name: "Express".into(),
            value: None,
            area: [0, 40 * n as i32, 90, 40 * n as i32 + 20],
            enabled: true,
            on: Some(on),
            password: false,
        };
        let e = Effect::Choose { field: None, option: "Express".into() };
        let step = Did { action: Act::Do(Action::Select), on: "Express".into(), proof: Proof::ResultChecked };
        assert!(!e.proven(&[], &[one(1, true), one(2, false)]));
        assert!(e.proven(std::slice::from_ref(&step), &[one(1, true), one(2, false)]));
        assert!(e.proven(&[], &[one(1, true), one(2, true)]) && e.proven(&[], &[one(1, true)]));
    }

    #[test]
    fn proof_must_fit_the_effect() {
        let set = |t: &str| Act::Do(Action::SetText(t.into()));
        let body = Item {
            n: 1,
            kind: Kind::Edit,
            name: "Body".into(),
            value: None,
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let other = Item { n: 2, name: "Title".into(), ..body.clone() };
        let screen = [body, other];
        let e = w(Some("Body"), "Call Sam");
        assert!(e.proven(&[did(set("Call Sam"), "Body", Proof::ResultChecked)], &screen));
        assert!(!e.proven(&[did(set("Call Sam"), "Title", Proof::ResultChecked)], &screen), "wrong field");
        assert!(!e.proven(&[did(set("Call Sam"), "Body", Proof::Sent)], &screen), "only sent");
        assert!(!e.proven(&[did(set("Call Sam,"), "Body", Proof::ResultChecked)], &screen), "other words");
        assert!(
            !e.proven(&[did(set("Call Sam."), "Body", Proof::ResultChecked)], &screen),
            "a full stop the person did not write"
        );
        let add = Act::Do(Action::Append("Call Sam".into()));
        assert!(!e.proven(&[did(add, "Body", Proof::ResultChecked)], &screen), "a line added is not the box's words");
        let parts: Vec<Item> = ["Day Birthday", "Month Birthday", "Year Birthday"]
            .iter()
            .map(|n| Item { name: (*n).into(), ..screen[0].clone() })
            .collect();
        let date = w(Some("Birthday"), "14 March 1990");
        assert!(!date.proven(&[did(set("14"), "Day Birthday", Proof::ResultChecked)], &parts), "one word of a date is not it");
        let all = ["14", "March", "1990"].map(|t| did(set(t), &format!("{t} part of Birthday"), Proof::ResultChecked));
        assert!(date.proven(&all, &parts), "every word of the date");
        let row = Effect::Choose { field: None, option: "Row 37".into() };
        assert!(!row.proven(&[did(Act::Do(Action::Select), "Row 2", Proof::ResultChecked)], &screen));
        assert!(row.proven(&[did(Act::Do(Action::Select), "Row 37", Proof::ResultChecked)], &screen));
        let save = Effect::Result { verb: "save".into() };
        assert!(!save.proven(&[did(Act::Do(Action::Press), "Save", Proof::Sent)], &screen), "pressed, not seen saved");
        assert!(p("Bold").proven(&[did(Act::Do(Action::Press), "Bold", Proof::Sent)], &screen));
        assert_eq!(
            said(&[did(set("x"), "Body", Proof::ResultChecked), did(Act::Do(Action::Press), "Bold", Proof::Sent)]),
            "I wrote in Body and pressed Bold."
        );
    }

    /// r8e, from a real install: "fill in First name Sam, City Dhaka and Phone 5550100" ran right but stayed unsure.
    #[test]
    fn boxes_on_screen_split_a_fill_without_colons() {
        let screen = [
            item(Kind::Edit, "First name", Some(""), None),
            item(Kind::Edit, "First", Some(""), None),
            item(Kind::Edit, "City", Some(""), None),
            item(Kind::Edit, "Phone", Some(""), None),
        ];
        let r = with_names("In SC Board, fill in First name Sam, City Dhaka and Phone 5550100.", &screen, "");
        assert_eq!(r, "In SC Board, fill in First name: Sam, City: Dhaka and Phone: 5550100.");
        assert!(unparsed(&r).is_empty());
        // No such box: left alone, so it stays unsure.
        assert_eq!(with_names("fill in Full name Maya", &screen, ""), "fill in Full name Maya");
        assert_eq!(with_names("press Bold", &screen, ""), "press Bold");
    }

    fn item(kind: Kind, name: &str, value: Option<&str>, on: Option<bool>) -> Item {
        Item { n: 1, kind, name: name.into(), value: value.map(String::from), area: [0; 4], enabled: true, on, password: false }
    }

    /// Review 8, B11: "twice" is two effects, and one press proves only one of them.
    #[test]
    fn each_repeat_needs_its_own_press() {
        assert_eq!(asked("press \"Bold\" twice"), vec![p("Bold"), p("Bold")]);
        assert_eq!(asked("press Bold 3 times"), vec![p("Bold"), p("Bold"), p("Bold")]);
        let press = || did(Act::Do(Action::Press), "Bold", Proof::Sent);
        let two = [p("Bold"), p("Bold")];
        assert_eq!(missing(&two, &[], &[], &[press()], &[]).len(), 1, "one press, two asked");
        assert!(missing(&two, &[], &[], &[press(), press()], &[]).is_empty());
    }

    /// Review 8, B12: the switch as it is now wins over an earlier proven turn.
    #[test]
    fn a_later_reversal_cancels_an_earlier_success() {
        let on = Effect::Switch { name: "Wrap lines".into(), on: true };
        let set = |v| did(Act::Do(Action::SetSwitch(v)), "Wrap lines", Proof::ResultChecked);
        let off = [item(Kind::CheckBox, "Wrap lines", None, Some(false))];
        assert!(!on.proven(&[set(true)], &off), "the screen shows it off");
        assert!(!on.proven(&[set(true), set(false)], &[]), "the last turn was off");
        assert!(on.proven(&[set(false), set(true)], &[]));
    }

    /// Review 8b, section 7 item 8: every end state is judged together on the final screen, an earlier
    /// success later undone does not count, and each piece of proof counts for one effect only, in request order.
    #[test]
    fn the_final_screen_decides_and_each_proof_counts_once() {
        let pick = |a: Act, on: &str| did(a, on, Proof::ResultChecked);
        // A choice later undone: the list now shows another row picked.
        let row = Effect::Choose { field: None, option: "Row 37".into() };
        let rows = [item(Kind::ListItem, "Row 37", None, Some(false)), item(Kind::ListItem, "Row 2", None, Some(true))];
        assert!(!row.proven(&[pick(Act::Do(Action::Select), "Row 37")], &rows), "row unselected after");
        let japan = Effect::Choose { field: Some("Country".into()), option: "Japan".into() };
        let country = |v: &str| [item(Kind::ComboBox, "Country", Some(v), None)];
        assert!(!japan.proven(&[pick(Act::Do(Action::Press), "Japan")], &country("France")), "field shows another");
        assert!(japan.proven(&[pick(Act::Do(Action::Press), "Japan")], &country("Japan")));
        let back = [pick(Act::Do(Action::Press), "Japan"), pick(Act::Do(Action::SetText("France".into())), "Country")];
        assert!(!japan.proven(&back, &[]), "out of sight, the last write to the field was another");
        // A write later cleared.
        let hello = w(None, "hello");
        let wrote = [pick(Act::Do(Action::SetText("hello".into())), "Body")];
        assert!(!hello.proven(&wrote, &[item(Kind::Edit, "Body", Some(""), None)]), "box cleared after");
        assert!(hello.proven(&wrote, &[]));
        // One box holding Maya proves one of two effects asking for it.
        let two = [w(None, "Maya"), w(Some("First name"), "Maya")];
        let form = [item(Kind::Edit, "First name", Some("Maya"), None), item(Kind::Edit, "Last name", Some(""), None)];
        assert_eq!(missing(&two, &[], &[], &[], &form), vec![&two[1]], "taken in request order");
        let twice = [w(None, "hi"), w(None, "hi")];
        let once = [pick(Act::Do(Action::Type("hi".into())), "Notes")];
        assert_eq!(missing(&twice, &[], &[], &once, &[]).len(), 1, "one write, two asked");
        // Lines in the order asked; a line not yet there is the one missing.
        let lines = [Effect::Append { text: "A".into() }, Effect::Append { text: "B".into() }];
        let was = [item(Kind::Edit, "Note", Some("old"), None)];
        let now = |v: &str| [item(Kind::Edit, "Note", Some(v), None)];
        assert!(missing(&lines, &[], &was, &[], &now("old\nA\nB")).is_empty());
        assert_eq!(missing(&lines, &[], &was, &[], &now("old\nB\nA")).len(), 2, "wrong order");
        assert_eq!(missing(&lines, &[], &was, &[], &now("old\nA")), vec![&lines[1]]);
        assert_eq!(missing(&lines, &[], &was, &[], &now("old\nA\nB\nC")).len(), 2, "a line nobody asked for");
        // Review 11, #15: the lines follow the order the steps run, as asked_all sorts them, not the words' order.
        let r = r#"append "B" after you append "A""#;
        let (asked_, keys) = (asked(r), order(r));
        assert_eq!(asked_all(r).unwrap(), [Effect::Append { text: "A".into() }, Effect::Append { text: "B".into() }]);
        assert!(missing(&asked_, &keys, &was, &[], &now("old\nA\nB")).is_empty());
        assert_eq!(missing(&asked_, &keys, &was, &[], &now("old\nB\nA")).len(), 2, "not the order run");
    }

    /// Review 8, B13: an append is a new line after the old text; a rename is Hands' own, checked on disk.
    #[test]
    fn append_and_rename_need_their_own_proof() {
        let add = Effect::Append { text: "call Sam".into() };
        let was = [item(Kind::Edit, "Note", Some("buy milk"), None)];
        let now = |v: &str| [item(Kind::Edit, "Note", Some(v), None)];
        assert!(add.proven_since(&was, &[], &now("buy milk\ncall Sam")));
        assert!(!add.proven_since(&was, &[], &now("buy milk call Sam")), "a space is not a new line");
        let ren = Effect::Rename { from: "draft.txt".into(), to: "final.txt".into() };
        let listed = [item(Kind::ListItem, "final.txt", None, None)];
        assert!(!ren.proven(&[], &listed), "another final.txt on screen is not the rename");
        let r = did(Act::Do(Action::Rename { from: "draft.txt".into(), to: "final.txt".into() }), "", Proof::ResultChecked);
        assert!(ren.proven(&[r], &listed));
        // Hands' file step proved it on disk: Explorer still listing the old name is only a late redraw (idea 4).
        let stale = [item(Kind::ListItem, "draft.txt", None, None)];
        let f =
            |proof| did(Act::Do(Action::File(FileOp::Rename { path: "draft.txt".into(), to: "final.txt".into() })), "", proof);
        assert!(ren.proven(&[f(Proof::ResultChecked)], &stale));
        assert!(!ren.proven(&[f(Proof::Sent)], &stale), "only a checked file step");
        let print = Effect::Result { verb: "print".into() };
        assert!(!print.proven(&[did(Act::Do(Action::Press), "Print", Proof::ScreenChanged)], &[]), "no print job seen");
    }

    /// Review 8b: names in any script parse without a panic; byte cuts stay on character boundaries.
    #[test]
    fn non_english_names_parse() {
        for n in ["保存する", "সংরক্ষণ", "حفظ", "💾 保存", "Save 💾 ব"] {
            assert_eq!(asked(&format!("press {n}")), vec![p(n)], "{n}");
            assert_eq!(asked(&format!("press \"{n}\" twice")), vec![p(n), p(n)], "{n}");
            assert_eq!(asked(&format!("turn {n} on")), vec![Effect::Switch { name: n.into(), on: true }], "{n}");
            let _ = (unparsed(&format!("{n} press {n} after")), asked_all(&format!("{n}, press {n}")), bare(n));
        }
    }

    /// Review 8b: every parser entry over many random strings of mixed scripts never panics.
    #[test]
    fn random_unicode_never_panics() {
        let screen = [item(Kind::Edit, "保存", Some(""), None), item(Kind::Edit, "Name", Some(""), None)];
        for s in random_texts(200_000) {
            let (_, _, _, _) = (asked(&s), unparsed(&s), asked_all(&s), bare(&s));
            let _ = (with_names(&s, &screen, "x"), says(&s, "保"), calls(&s, "ح"), about(&asked(&s), &s), quoted(&s));
        }
    }

    /// Review 8b: a count before a place keeps its count.
    #[test]
    fn a_count_before_a_place_counts() {
        assert_eq!(asked("press \"Bold\" twice in the editor"), vec![p("Bold"), p("Bold")]);
        assert_eq!(asked("press Bold twice in the editor"), vec![p("Bold"), p("Bold")]);
    }

    /// Review 9, #7: "press A then B" done as B then A is not done; "press A and B" done as B then A is (r10c2).
    #[test]
    fn actions_count_in_the_order_asked_only_when_asked() {
        let press = |n: &str| did(Act::Do(Action::Press), n, Proof::ResultChecked);
        let (ab, ba) = ([press("Alpha"), press("Beta")], [press("Beta"), press("Alpha")]);
        let left = |r: &str, d: &[Did]| missing(&asked(r), &order(r), &[], d, &[]).len();
        for r in [
            "press Alpha, then press Beta",
            "press Alpha and then press Beta",
            "First press Alpha. Next press Beta",
            "press Alpha, afterwards press Beta",
            "press Alpha and after that press Beta",
            "press Alpha before you press Beta",
            "press Beta after you press Alpha",
            "After you press Alpha, press Beta",
            "Before you press Beta, press Alpha",
            "1. press Alpha 2. press Beta",
            "press Alpha\n2) press Beta",
        ] {
            assert_eq!(asked(r).len(), 2, "{r}");
            assert_eq!(left(r, &ab), 0, "{r}");
            assert_eq!(left(r, &ba), 1, "reversed: {r}");
        }
        for r in ["press Alpha and press Beta", "press Alpha, press Beta", "press Alpha; press Beta"] {
            assert_eq!(left(r, &ab), 0, "{r}");
            assert_eq!(left(r, &ba), 0, "no order asked: {r}");
        }
        // A save commits what came before it.
        let r = "type hi in Note and save";
        assert_eq!(order(r).len(), 2);
        assert!(order(r)[1] > order(r)[0]);
        assert_eq!(asked("set Count to 2. press Save").len(), 2);
        assert!(unparsed("First press Alpha, then press Beta").is_empty());
    }

    /// Review 9, #8: the named field decides; an unrelated selected option or a longer value proves nothing.
    #[test]
    fn the_named_field_decides_a_choice() {
        let japan = Effect::Choose { field: Some("Country".into()), option: "Japan".into() };
        let stray = item(Kind::ListItem, "Japan", None, Some(true));
        let country = |v: &str| item(Kind::ComboBox, "Country", Some(v), None);
        assert!(!japan.proven(&[], &[country("France"), stray.clone()]), "contradicting field, unrelated match");
        assert!(!japan.proven(&[], &[stray.clone(), country("France")]), "either order");
        assert!(!japan.proven(&[], &[country("Japanese yen")]), "a value only holding the option");
        assert!(japan.proven(&[], &[country("Japan"), stray.clone()]));
        // Review 9b: "in Country" keeps the field; another field merely holding the word does not have to agree.
        assert_eq!(asked("choose Japan in Country"), vec![japan.clone()]);
        assert_eq!(asked("select Japan from the Country list"), vec![japan.clone()]);
        let billing = item(Kind::ComboBox, "Billing Country", Some("France"), None);
        assert!(japan.proven(&[], &[country("Japan"), billing.clone()]));
        assert!(!japan.proven(&[], &[country("France"), billing, stray]));
    }

    /// The order asked for, values with their connector words, and requests that cannot be read.
    #[test]
    fn review_9b_order_and_literal_text() {
        let w = |f: &str, t: &str| Effect::Write { field: Some(f.into()), text: t.into() };
        // #2: a value after "to" keeps its connector words.
        assert_eq!(asked("set Title to Back and Next"), vec![w("Title", "Back and Next")]);
        assert_eq!(asked("set Title to Done later"), vec![w("Title", "Done later")]);
        assert_eq!(asked("set Title to Back, then press Save").len(), 2);
        // #3: direct steps run in the order asked.
        let r = "set Title to \"New\" after you set Status to \"Ready\"";
        assert_eq!(asked_all(r), Some(vec![w("Status", "Ready"), w("Title", "New")]));
        // #4: "press Beta after you save": the save comes first.
        let r = "press Beta after you save";
        assert!(order(r)[1] < order(r)[0], "{:?}", order(r));
        let press = |n: &str| did(Act::Do(Action::Press), n, Proof::ResultChecked);
        // #6: Alpha, Beta, Alpha done exactly.
        let r = "press Alpha then press Beta then press Alpha";
        assert!(missing(&asked(r), &order(r), &[], &[press("Alpha"), press("Beta"), press("Alpha")], &[]).is_empty());
        // "1. press Alpha 2. press Beta" leaves nothing unparsed.
        assert!(unparsed("1. press Alpha 2. press Beta").is_empty());
        assert!(asked_all("1. press Alpha 2. press Beta").is_some());
        // Japan already selected, nothing touched it: the state asked for holds.
        let r = "press Alpha then select Japan";
        let japan = item(Kind::ListItem, "Japan", None, Some(true));
        assert!(missing(&asked(r), &order(r), &[], &[press("Alpha")], std::slice::from_ref(&japan)).is_empty());
        // Japan chosen before Alpha is still out of order.
        let sel = did(Act::Do(Action::Select), "Japan", Proof::ResultChecked);
        assert_eq!(missing(&asked(r), &order(r), &[], &[sel, press("Alpha")], &[japan]).len(), 1);
    }

    /// Review 13, #5: a selection Hands could not confirm is no proof; a confirmed one is.
    #[test]
    fn an_unconfirmed_selection_is_no_proof() {
        let japan = Effect::Choose { field: None, option: "Japan".into() };
        let sel = |p| did(Act::Do(Action::Select), "Japan", p);
        assert!(!japan.proven(&[sel(Proof::ScreenChanged)], &[]), "the page changed, the choice unseen");
        assert!(japan.proven(&[sel(Proof::ResultChecked)], &[]));
    }

    /// r32l, 1: a description ("my address from my notes") is checked as written first; only then any text our
    /// checked step put in the one box of that name. "my dog is sick" is a text.
    #[test]
    fn a_text_that_starts_with_my_is_not_a_description() {
        let set = |t: &str| did(Act::Do(Action::SetText(t.into())), "Message", Proof::ResultChecked);
        let msg = |v: &str| vec![item(Kind::Edit, "Message", Some(v), None)];
        let sick = w(Some("Message"), "my dog is sick");
        assert!(!sick.proven(&[set("my cat is sick")], &msg("my cat is sick")), "another text");
        assert!(sick.proven(&[set("my dog is sick")], &msg("my dog is sick")));
        assert!(!w(Some("Message"), "my bad").proven(&[set("Sorry")], &msg("Sorry")));
        let addr = |t: &str| did(Act::Do(Action::SetText(t.into())), "Address", Proof::ResultChecked);
        let one = vec![item(Kind::Edit, "Address", Some("12 Lake Road"), None)];
        assert!(w(Some("Address"), "my address from my notes").proven(&[addr("12 Lake Road")], &one));
        assert!(w(Some("Address"), "my home address").proven(&[addr("12 Lake Road")], &one));
        let two = vec![one[0].clone(), item(Kind::Edit, "Address", Some(""), None)];
        assert!(!w(Some("Address"), "my address from my notes").proven(&[addr("12 Lake Road")], &two), "two boxes of that name");
        // A quoted description is literal text: no effect is guessed for it.
        assert!(!asked("type \"my email\" in Email").iter().any(|e| matches!(e, Effect::Write { .. })));
    }

    /// r32l, 2: a message box emptied by a later press counts only when the request asks for that press and it is
    /// proven too.
    #[test]
    fn an_emptied_box_counts_only_after_a_press_that_was_asked() {
        let steps = |press: &str| {
            vec![
                did(Act::Do(Action::SetText("Hi".into())), "Message", Proof::ResultChecked),
                did(Act::Do(Action::Press), press, Proof::ScreenChanged),
            ]
        };
        let screen = vec![item(Kind::Edit, "Message", Some(""), None)];
        let hi = w(Some("Message"), "Hi");
        let done =
            |effects: &[Effect], press: &str| ledger(effects, &[0; 3], &[], &steps(press), &screen).iter().all(Option::is_some);
        assert!(!done(std::slice::from_ref(&hi), "Send"), "Send was not asked for");
        assert!(!done(std::slice::from_ref(&hi), "Clear"));
        assert!(done(&[hi.clone(), p("Send")], "Send"));
        assert!(done(&[hi.clone(), Effect::Result { verb: "send".into() }], "Send"));
        assert!(!done(&[hi, p("Send")], "Clear"), "the press asked for is not the one that emptied it");
    }

    /// 0.0.5: "type Hi in the Message box and press Enter": the box is empty because our own Enter sent what stood in it.
    #[test]
    fn a_text_our_enter_sent_was_written() {
        let screen = [item(Kind::Edit, "Message", Some(""), None)];
        let write = |t: &str, on: &str| did(Act::Do(Action::SetText(t.into())), on, Proof::ResultChecked);
        let enter = |on: &str, proof| did(Act::Do(Action::Keys("enter".into())), on, proof);
        let sent = enter("Message", Proof::ResultChecked);
        for hi in [w(Some("Message"), "Hi"), w(None, "Hi")] {
            assert!(hi.proven(&[write("Hi", "Message"), sent.clone()], &screen), "{hi:?}");
            assert!(!hi.proven(&[write("Hi", "Message")], &screen), "no Enter: {hi:?}");
            assert!(!hi.proven(std::slice::from_ref(&sent), &screen), "never written: {hi:?}");
            assert!(!hi.proven(&[write("Ho", "Message"), sent.clone()], &screen), "another text: {hi:?}");
            assert!(!hi.proven(&[sent.clone(), write("Hi", "Message")], &screen), "Enter came before: {hi:?}");
            assert!(
                !hi.proven(&[write("Hi", "Message"), enter("Message", Proof::ScreenChanged)], &screen),
                "not seen to go: {hi:?}"
            );
            assert!(
                !hi.proven(&[write("Hi", "Message"), enter("Search", Proof::ResultChecked)], &screen),
                "Enter elsewhere: {hi:?}"
            );
            let twice = [write("Hi", "Message"), write("Ho", "Message"), sent.clone()];
            assert!(!hi.proven(&twice, &screen), "written over before it went: {hi:?}");
        }
    }

    /// 0.0.5: Enter in the message box sends, once Hands saw it go; in a search box, or unseen, it proves nothing.
    #[test]
    fn enter_in_the_message_box_sends() {
        let sent = |wrote: &str, on: &str, proof: Proof| {
            let steps = [
                did(Act::Do(Action::SetText("Hi".into())), wrote, Proof::ResultChecked),
                did(Act::Do(Action::Keys("Enter".into())), on, proof),
            ];
            ledger(&[Effect::Result { verb: "send".into() }], &[0], &[], &steps, &[]).iter().all(Option::is_some)
        };
        assert!(sent("Message @Mia", "Message @Mia", Proof::ResultChecked));
        assert!(!sent("Message @Mia", "Message @Mia", Proof::ScreenChanged), "nobody saw it go");
        assert!(!sent("Search", "Search", Proof::ResultChecked), "a search is no message");
        assert!(!sent("Search", "Message @Mia", Proof::ResultChecked), "nothing was written there");
    }
}
