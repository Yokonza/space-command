//! r35d: an AI never makes up what only the person knows. A rename, a save-as, a new message or a payment with no
//! new name, place or receiver gets one short question from code, before any AI step; the answer finishes the order.
//! "my email", "my address", "my phone number" come from the person's notes, else one question. Passwords and card
//! numbers are never typed.

use super::*;

#[derive(Debug, Clone, PartialEq)]
pub(super) enum Gap {
    Name,
    SaveAs,
    To,
    Pay,
    /// (the words said, as "my email address"; what it is, as "email address").
    Mine(String, &'static str),
    Secret,
}

const WRITE: &[&str] = &["type", "write", "enter", "fill", "put", "paste", "insert"];
/// How long a question waits for its answer: later words are a new matter.
const WAITS: Duration = Duration::from_secs(180);

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !(c.is_alphanumeric() || c == '\'' || c == '-'))
        .map(|w| w.trim_matches(['\'', '-']))
        .filter(|w| !w.is_empty())
        .map(String::from)
        .collect()
}

/// `phrase` is what the order writes ("type my email here", "fill in my address"), with nothing said after it that is
/// the thing itself ("my pin 4471") or another thing ("my password manager", "my email signature").
fn written(w: &[&str], phrase: &str) -> bool {
    const BEFORE: &[&str] = &["in", "out", "down", "with", "also"];
    const AFTER: &[&str] = &[
        "here", "there", "in", "into", "on", "to", "at", "and", "for", "from", "please", "now", "then", "again", "with", "below",
    ];
    let p: Vec<&str> = phrase.split(' ').collect();
    w.iter().any(|x| WRITE.contains(x))
        && w.windows(p.len()).enumerate().any(|(i, run)| {
            run == p.as_slice()
                && i > 0
                && (WRITE.contains(&w[i - 1]) || BEFORE.contains(&w[i - 1]))
                && w.get(i + p.len()).is_none_or(|next| AFTER.contains(next))
        })
}

/// What the order lacks that only the person knows. None: nothing, or it is not such an order.
pub(super) fn gap(request: &str) -> Option<Gap> {
    let w = words(request);
    let w: Vec<&str> = w.iter().map(String::as_str).collect();
    let has = |x: &str| w.contains(&x);
    const SECRET: &[&str] =
        &["my password", "my pin", "my card number", "my credit card", "my credit card number", "my cvv", "my cvc"];
    if SECRET.iter().any(|s| written(&w, s)) {
        return Some(Gap::Secret);
    }
    // "type my address from my notes": the person says where it is, and the AI reads it there.
    if !["notes", "note", "memory", "file", "contacts", "clipboard"].iter().any(|x| has(x)) {
        const MINE: &[(&str, &str)] = &[
            ("my email address", "email address"),
            ("my e-mail address", "email address"),
            ("my email", "email address"),
            ("my e-mail", "email address"),
            ("my phone number", "phone number"),
            ("my mobile number", "phone number"),
            ("my home address", "address"),
            ("my address", "address"),
        ];
        if let Some((p, what)) = MINE.iter().find(|(p, _)| written(&w, p)) {
            return Some(Gap::Mine(p.to_string(), what));
        }
    }
    const THING: &[&str] = &["this", "the", "that", "it", "file", "folder", "document", "my", "selected", "one", "please"];
    match w.as_slice() {
        ["rename", rest @ ..] if rest.iter().all(|x| THING.contains(x)) => Some(Gap::Name),
        [.., "save" | "file" | "document" | "it" | "this", "as"] if has("save") => Some(Gap::SaveAs),
        ["save", "a", "copy"] | ["save", "a", "copy", "of", "this"] => Some(Gap::SaveAs),
        ["send", "a" | "an" | "new", rest @ ..]
            if rest.iter().all(|x| matches!(*x, "new" | "message" | "email" | "e-mail" | "mail" | "text" | "quick")) =>
        {
            Some(Gap::To)
        }
        ["pay"] | ["pay", "someone"] | ["make", "a", "payment"] | ["send" | "transfer", "money" | "some"] => Some(Gap::Pay),
        ["send" | "transfer", "some", "money"] => Some(Gap::Pay),
        _ => None,
    }
}

pub(super) fn question(g: &Gap) -> String {
    match g {
        Gap::Name => "What should the new name be?".into(),
        Gap::SaveAs => "What name should I save it as?".into(),
        Gap::To => "Who should I send it to?".into(),
        Gap::Pay => "Who should I pay, and how much?".into(),
        Gap::Mine(_, what) => format!("What is your {what}? Shall I remember it?"),
        Gap::Secret => "I never type passwords or card numbers. Please type it yourself.".into(),
    }
}

/// The answer, without "yes, remember it": (the value, whether to remember it).
fn plain_answer(answer: &str) -> (String, bool) {
    // Whole words, and only at the end: "1200 Yesler Way" is an address, not "1200" and a yes.
    let w = words(answer);
    let low = w.join(" ");
    let keep = ["yes", "remember", "sure"].iter().any(|k| w.iter().any(|x| x == k))
        || ["save it", "please do"].iter().any(|k| low.contains(k));
    let mut v = answer.trim().trim_end_matches(['.', '!']).to_string();
    for tail in [", and remember it", " and remember it", ", remember it", " remember it", ", yes", " yes"] {
        if v.to_lowercase().ends_with(tail) && v.is_char_boundary(v.len() - tail.len()) {
            v.truncate(v.len() - tail.len());
        }
    }
    for head in ["yes, ", "yes ", "it's ", "it is ", "my email is ", "the name is "] {
        if v.to_lowercase().starts_with(head) {
            v = v[head.len()..].to_string();
        }
    }
    (v.trim().trim_end_matches(',').trim().to_string(), keep)
}

/// The order finished by the answer: "rename this file" and "notes.txt" are "rename this file to notes.txt".
pub(super) fn finish(order: &str, g: &Gap, value: &str) -> String {
    let order = order.trim().trim_end_matches(['.', '?', '!']);
    match g {
        Gap::Name | Gap::To => format!("{order} to {value}"),
        Gap::SaveAs if order.to_lowercase().ends_with(" as") => format!("{order} {value}"),
        Gap::SaveAs => format!("{order} as {value}"),
        Gap::Pay => format!("{order} {value}"),
        Gap::Mine(p, _) => match order.to_lowercase().find(p.as_str()) {
            Some(i) => format!("{}\"{value}\"{}", &order[..i], &order[i + p.len()..]),
            None => format!("{order} \"{value}\""),
        },
        Gap::Secret => order.to_string(),
    }
}

/// What the person saved in their notes for "email address", "phone number" or "address".
pub(super) fn saved(facts: &[String], what: &str) -> Option<String> {
    let clean = |t: &str| t.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
    for f in facts {
        let low = f.to_lowercase();
        let found = match what {
            "email address" => f.split_whitespace().map(clean).find(|t| t.contains('@') && t.contains('.')),
            "phone number" if low.contains("phone") || low.contains("number") => {
                let run: String = f.chars().skip_while(|c| !c.is_ascii_digit() && *c != '+').collect();
                let n: String = run.chars().take_while(|c| c.is_ascii_digit() || " +-()".contains(*c)).collect();
                Some(n.trim().to_string()).filter(|n| n.chars().filter(char::is_ascii_digit).count() >= 7)
            }
            "address" if low.contains("address") && !low.contains("email") && !f.contains('@') => low
                .find("address is ")
                .map(|i| i + 11)
                .or_else(|| low.find("address:").map(|i| i + 8))
                .map(|i| f[i..].trim().trim_end_matches('.').to_string())
                .filter(|a| !a.is_empty()),
            _ => None,
        };
        if found.is_some() {
            return found;
        }
    }
    None
}

/// r35d: what an AI step would type or name a file with that only the person can know, when it is in neither their
/// words nor what the AI was given: an email address, a phone number they spoke of, a file name they never hinted at.
/// Some: what the AI is told instead. Anything else it may write itself: a poem, a sum, today's date, a translation.
pub(super) fn made_up(request: &str, given: &str, args: &Value) -> Option<String> {
    let asked = words(request);
    let has = |any: &[&str]| asked.iter().any(|w| any.contains(&w.as_str()));
    let known = format!("{request} {given}").to_lowercase();
    let digits = |t: &str| t.chars().filter(char::is_ascii_digit).collect::<String>();
    let all_digits = digits(&known);
    let steps = args["steps"].as_array().cloned().unwrap_or_else(|| vec![args.clone()]);
    for st in steps {
        let st = if st["do"].is_string() { super::screen::from_simple(&st).unwrap_or(st) } else { st };
        let bad = match serde_json::from_value::<Act>(st["action"].clone()) {
            Ok(Act::Do(Action::SetText(t) | Action::Append(t))) => {
                let mail = |x: &&str| x.split_once('@').is_some_and(|(a, b)| !a.is_empty() && b.contains('.'));
                let new = |x: &&str| !known.contains(&x.to_lowercase());
                let bare = |x: &'_ str| x.trim_matches(|c: char| !c.is_alphanumeric()).to_string();
                let phone = has(&["phone", "mobile"]) && digits(&t).len() >= 7 && !all_digits.contains(&digits(&t));
                match t.split_whitespace().map(bare).find(|x| mail(&x.as_str()) && new(&x.as_str())) {
                    None if phone => Some(t),
                    found => found,
                }
            }
            // "rename it to today's date" leaves the name to the AI.
            Ok(Act::Do(Action::Rename { to, .. }))
                if !has(&["to", "as", "called", "named", "name", "something", "with", "by", "after", "date"]) =>
            {
                words(&to).iter().any(|w| w.len() > 1 && !words(&known).contains(w)).then_some(to)
            }
            _ => None,
        };
        if let Some(bad) = bad {
            return Some(format!(
                "Not done: \"{}\" is not in the person's words or on the screen. Never make it up: ask them for it in one \
                 short question.",
                clean(&bad)
            ));
        }
    }
    None
}

/// What a question's answer says no with: the whole answer, or followed by a comma or by an order.
const NO: &[&str] = &[
    "no thank you",
    "no thanks",
    "no need",
    "nope",
    "nah",
    "no",
    "stop",
    "cancel",
    "never mind",
    "nevermind",
    "forget about it",
    "forget it",
    "leave it",
    "don't",
    "dont",
    "not now",
    "skip it",
];

/// Some(""): the answer is a no; Some(rest): a no, and the rest is a new order. None: it may be the answer, also
/// when it starts like a no ("No Country for Old Men.txt", "stop motion notes").
fn no(answer: &str) -> Option<&str> {
    let a = answer.trim().trim_end_matches(['.', '!']);
    NO.iter().find_map(|n| {
        let rest = a.get(n.len()..).filter(|_| a.get(..n.len()).is_some_and(|p| p.eq_ignore_ascii_case(n)))?;
        match rest.strip_prefix(',') {
            _ if rest.is_empty() => Some(""),
            Some(r) => Some(r.trim()),
            None if rest.starts_with(' ') && new_matter(rest.trim()) => Some(rest.trim()),
            None => None,
        }
    })
}

/// Words said after a question that are not its answer: another order, a question of their own, or only thanks.
fn new_matter(request: &str) -> bool {
    // "how to cook.txt" is a file name.
    let ext = |w: &str| w.rsplit_once('.').is_some_and(|(a, e)| !a.is_empty() && (2..=5).contains(&e.len()));
    if request.split_whitespace().last().is_some_and(ext) {
        return false;
    }
    const ASKS: &[&str] = &["what", "what's", "who", "when", "where", "why", "how", "can", "could", "is", "are", "do", "does"];
    const DOES: &[&str] = &[
        "play", "pause", "type", "write", "scroll", "click", "press", "search", "find", "show", "take", "turn", "set", "send",
        "make", "stop", "go", "undo", "tell", "give", "copy", "paste", "read", "remind",
    ];
    const TALK: &[&str] = &["thanks", "thank you", "ok", "okay", "hello", "hi", "hey", "good", "great", "nice", "cool"];
    let w = words(request);
    let first = w.first().map_or("", String::as_str);
    request.trim_end().ends_with('?')
        || w.len() > 2 && ASKS.contains(&first)
        || w.len() > 1 && DOES.contains(&first)
        || TALK.contains(&w.join(" ").as_str())
        || sc_core::pc::sounds_like_order(request)
        || gap(request).is_some()
}

impl Planner {
    /// Before the task: the answer to the question asked last finishes that order; an order missing what only the
    /// person knows asks for it. Ok: the request to run (maybe finished); Err: the sentence that ends this turn.
    pub(super) fn missing(&self, request: &str, on: &mut (dyn FnMut(Update) + Send)) -> Result<String, String> {
        if self.origin != crate::access::Origin::Person || self.mode != Mode::Act {
            return Ok(request.into());
        }
        let mut request = request;
        let pending = self.kit.pc.lock().expect("pc").missing.take();
        if let Some((order, g, _)) = pending.filter(|p| p.2.elapsed() < WAITS) {
            match no(request) {
                Some("") => return Err("Okay, I left it.".into()),
                // "What is your email? Shall I remember it?" "No, it's sam@mail.com": typed, not remembered.
                Some(rest) if matches!(g, Gap::Mine(..)) && !new_matter(rest) => {
                    return Ok(finish(&order, &g, &plain_answer(rest).0));
                }
                // "no, open chrome": the rest is the new order.
                Some(rest) => request = rest,
                None if !new_matter(request) => {
                    let (value, keep) = plain_answer(request);
                    if let (Gap::Mine(_, what), true, Some(m)) = (&g, keep, self.kit.memory.as_ref()) {
                        let fact = format!("My {what} is {value}.");
                        if m.remember(&fact).is_ok() {
                            on(Update::Say(format!("Saved to your notes: {fact}")));
                        }
                    }
                    return Ok(finish(&order, &g, &value));
                }
                None => {}
            }
        }
        let Some(g) = gap(request) else { return Ok(request.into()) };
        if let Gap::Mine(_, what) = &g
            && let Some(m) = self.kit.memory.as_ref()
        {
            let mut facts = m.inbox();
            facts.extend(m.search(what, 5).into_iter().map(|f| f.text));
            if let Some(v) = saved(&facts, what) {
                on(Update::Say(format!("I used your saved {what} from your notes: {v}.")));
                return Ok(finish(request, &g, &v));
            }
        }
        if g != Gap::Secret {
            self.kit.pc.lock().expect("pc").missing = Some((request.to_string(), g.clone(), Instant::now()));
        }
        Err(question(&g))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_only_the_person_knows_is_asked() {
        for (text, want) in [
            ("rename this file", Some(Gap::Name)),
            ("Rename it.", Some(Gap::Name)),
            ("save it as", Some(Gap::SaveAs)),
            ("send a new email", Some(Gap::To)),
            ("make a payment", Some(Gap::Pay)),
            ("type my email address", Some(Gap::Mine("my email address".into(), "email address"))),
            ("type my address here", Some(Gap::Mine("my address".into(), "address"))),
            ("type my password", Some(Gap::Secret)),
            ("type my card number from my notes", Some(Gap::Secret)),
            ("Write hello, my PIN is 4471, in the note", None),
            ("type my email is sam@mail.com", None),
            ("type my address from my notes into the Address box", None),
            ("fill in my email and press Next", Some(Gap::Mine("my email".into(), "email address"))),
            // Another thing, or not what is written (22 Dec).
            ("open my email and write to bob", None),
            ("open my password manager and type github", None),
            ("type my password hunter2", None),
            ("enter my pin 4471", None),
            ("put my phone on silent", None),
            ("add my phone to the bluetooth list", None),
            ("insert my email signature", None),
            ("change my password and write it down in the book", None),
            // Never: the name, place or receiver is said, or nothing is missing.
            ("rename this file to notes.txt", None),
            ("save this document", None),
            ("send this email", None),
            ("send a message to sam", None),
            ("what is my email address", None),
            ("pay the electricity bill on the site", None),
        ] {
            assert_eq!(gap(text), want, "{text}");
        }
        assert_eq!(finish("rename this file", &Gap::Name, "notes.txt"), "rename this file to notes.txt");
        assert_eq!(finish("save it as", &Gap::SaveAs, "report"), "save it as report");
        let mine = Gap::Mine("my email address".into(), "email address");
        assert_eq!(finish("type my email address here", &mine, "a@b.co"), "type \"a@b.co\" here");
        assert_eq!(plain_answer("a@b.co, yes remember it"), ("a@b.co".into(), true));
        assert_eq!(plain_answer("notes.txt"), ("notes.txt".into(), false));
        // r35g: a word that only starts like "yes" is part of the answer, and is no yes.
        assert_eq!(plain_answer("1200 Yesler Way"), ("1200 Yesler Way".into(), false));
        assert_eq!(plain_answer("Ensure plan.docx"), ("Ensure plan.docx".into(), false));
        assert_eq!(gap("paste my email from the clipboard"), None);
        let facts =
            vec!["I like tea".to_string(), "My email is sam@mail.com.".into(), "My phone number is +880 1711-000000".into()];
        assert_eq!(saved(&facts, "email address").as_deref(), Some("sam@mail.com"));
        assert_eq!(saved(&facts, "phone number").as_deref(), Some("+880 1711-000000"));
        assert_eq!(saved(&facts, "address"), None);
    }

    #[test]
    fn a_no_is_never_the_answer_but_a_name_may_start_like_one() {
        for (answer, want) in [
            ("no thanks", Some("")),
            ("Nope.", Some("")),
            ("never mind", Some("")),
            ("Forget it!", Some("")),
            ("don't", Some("")),
            ("cancel", Some("")),
            ("no, open chrome", Some("open chrome")),
            ("never mind, play drake", Some("play drake")),
            ("no thanks play drake", Some("play drake")),
            ("No Country for Old Men.txt", None),
            ("stop motion notes", None),
            ("Nothing Else Matters", None),
        ] {
            assert_eq!(no(answer), want, "{answer}");
        }
    }

    #[test]
    fn only_an_answer_finishes_the_order() {
        for new in ["thank you", "Thanks!", "what time is it", "is it raining?", "play drake", "open discord", "type my address"]
        {
            assert!(new_matter(new), "{new}");
        }
        for answer in
            ["notes.txt", "how to cook.txt", "Report 2026", "Sam", "sam@mail.com", "to sam", "play list.txt", "12 Main Street"]
        {
            assert!(!new_matter(answer), "{answer}");
        }
    }

    #[test]
    fn an_ai_never_types_what_nobody_said() {
        let step = |t: &str| json!({"steps": [{"do": "write", "number": 1, "text": t}]});
        let rename = json!({"steps": [{"do": "rename", "from": "Untitled - Notepad", "text": "My Notes.txt"}]});
        let screen = "Untitled - Notepad Text editor Save";
        assert!(made_up("rename this file", screen, &rename).is_some());
        assert!(made_up("type my email address", screen, &step("sam@mail.com")).is_some());
        // Never: the words are the person's, on screen, or asked-for writing.
        assert!(made_up("type hello world", screen, &step("hello world")).is_none());
        assert!(made_up("add a new line 'call Sam' at the end", screen, &step("call Sam")).is_none());
        assert!(made_up("put the window title in the box", screen, &step("Untitled - Notepad")).is_none());
        assert!(made_up("write a poem about rain", screen, &step("Rain falls soft on tin")).is_none());
        // What the AI works out itself is not made up (owner rule: never block what was asked).
        assert!(made_up("type today's date", screen, &step("22 December 2026")).is_none());
        assert!(made_up("work out 12345 times 6789 and put it in the box", screen, &step("83810205")).is_none());
        assert!(made_up("type hello in bangla", screen, &step("হ্যালো")).is_none());
        let dated = json!({"steps": [{"do": "rename", "from": "a.txt", "text": "2026-12-22.txt"}]});
        assert!(made_up("rename this file to today's date", screen, &dated).is_none());
        assert!(made_up("rename it with today's date", screen, &dated).is_none());
        assert!(made_up("type my phone number", screen, &step("01711 000000")).is_some());
        assert!(made_up("type my phone number", "My phone number is 01711 000000", &step("01711-000000")).is_none());
        assert!(made_up("fix the typo in this sentence", screen, &step("The cat sat.")).is_none());
    }
}
