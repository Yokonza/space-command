//! The words of PC orders, from `words.txt`: verbs, polite words, words that say no, Bangla. Text into words.

use super::WindowTo;
use std::sync::OnceLock;

#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) enum Act {
    Open,
    /// "go to", "switch to": as Open, and for tabs the one named.
    Go,
    Close,
    Kill,
    /// "stop": only a program or the browsers; "stop it" is the Stop of our own work.
    Stop,
    /// "turn off", "switch off": as Stop, and "turn them off" means what was just named.
    Off,
    Win(WindowTo),
    /// "bring", "snap", "move", "put": where to comes at the end.
    Move,
    Front,
    Reopen,
    Restart,
    Search,
    /// "google X": a search on Google.
    Google,
    Play,
    Maps,
    /// r35k: "keep only", "just keep": every other tab closes.
    Keep,
}

fn act(s: &str) -> Act {
    match s {
        "open" => Act::Open,
        "go" => Act::Go,
        "close" => Act::Close,
        "kill" => Act::Kill,
        "stop" => Act::Stop,
        "win:min" => Act::Win(WindowTo::Smallest),
        "win:max" => Act::Win(WindowTo::Largest),
        "win:restore" => Act::Win(WindowTo::Normal),
        "move" => Act::Move,
        "front" => Act::Front,
        "reopen" => Act::Reopen,
        "restart" => Act::Restart,
        "search" => Act::Search,
        "google" => Act::Google,
        "play" => Act::Play,
        "maps" => Act::Maps,
        "keep" => Act::Keep,
        other => panic!("words.txt: no act {other}"),
    }
}

type Phrases = Vec<(Vec<String>, Act)>;

#[derive(Default)]
pub(super) struct Lex {
    pub verbs: Phrases,
    pub split: Phrases,
    pub after: Phrases,
    pub same: Vec<(String, String)>,
    pub no: Vec<String>,
    pub asks: Vec<String>,
    pub lead: Vec<Vec<String>>,
    pub fill: Vec<Vec<String>>,
    pub force: Vec<Vec<String>>,
    pub front: Vec<String>,
    pub plain: Vec<String>,
    pub never: Vec<String>,
    pub programs: Vec<String>,
    pub said: Vec<(String, String)>,
}

pub(super) fn lex() -> &'static Lex {
    static LEX: OnceLock<Lex> = OnceLock::new();
    LEX.get_or_init(|| {
        let mut l = Lex::default();
        let mut part = "";
        let words = |s: &str| s.split(' ').map(String::from).collect::<Vec<_>>();
        for line in include_str!("words.txt").lines().map(str::trim).filter(|l| !l.is_empty() && !l.starts_with('#')) {
            if let Some(p) = line.strip_prefix('[') {
                part = p.trim_end_matches(']');
                continue;
            }
            let pair = line.split_once(" = ").map(|(a, b)| (a.to_string(), b.to_string()));
            match (part, pair) {
                ("verbs", Some((p, a))) => l.verbs.push((words(&p), act(&a))),
                ("split", Some((p, a))) => l.split.push((words(&p), act(&a))),
                ("after", Some((p, a))) => l.after.push((words(&p), act(&a))),
                ("same", Some((a, b))) => l.same.push((a, if b == "-" { String::new() } else { b })),
                ("said", Some(p)) => l.said.push(p),
                ("no", _) => l.no.extend(line.split(' ').map(String::from)),
                ("asks", _) => l.asks.extend(line.split(' ').map(String::from)),
                ("front", _) => l.front.extend(line.split(' ').map(String::from)),
                ("plain", _) => l.plain.extend(line.split(' ').map(String::from)),
                ("never", _) => l.never.extend(line.split(' ').map(String::from)),
                ("lead", _) => l.lead.push(words(line)),
                ("fill", _) => l.fill.push(words(line)),
                ("force", _) => l.force.push(words(line)),
                ("programs", _) => l.programs.push(line.to_string()),
                _ => panic!("words.txt: {line}"),
            }
        }
        // "turn off" and "switch off" may take "them" for what was just named; "stop" may not.
        for (p, a) in l.verbs.iter_mut().chain(l.split.iter_mut()) {
            if *a == Act::Stop && p[0] != "stop" {
                *a = Act::Off;
            }
        }
        for list in [&mut l.verbs, &mut l.after] {
            list.sort_by_key(|(p, _)| std::cmp::Reverse(p.len()));
        }
        l.lead.sort_by_key(|p| std::cmp::Reverse(p.len()));
        l.fill.sort_by_key(|p| std::cmp::Reverse(p.len()));
        l
    })
}

/// A word, and the place in the person's text of the word it came from.
pub(super) type Tok = (String, usize);

/// A Bangla or Hindi letter or sign: some signs count as no letter, and a word without them is another one.
pub(super) fn indic(c: char) -> bool {
    ('\u{0900}'..='\u{09FF}').contains(&c) && !matches!(c, '।' | '॥')
}

/// Lowercase words; a sentence mark becomes ",". Bangla, Hindi and Banglish words become the words of `[same]`.
pub(super) fn tokens(text: &str) -> Vec<Tok> {
    let bangla = |c: char| ('\u{0980}'..='\u{09FF}').contains(&c);
    let mut out = vec![];
    for (i, raw) in text.to_lowercase().replace(['\u{2019}', '\u{2018}'], "'").split_whitespace().enumerate() {
        // "+" and "#" stay inside a word: "notepad++" names Notepad++, not Notepad (r33rg).
        let w: String = raw.chars().filter(|c| c.is_alphanumeric() || indic(*c) || "'.-/:+#".contains(*c)).collect();
        let w = if w.chars().any(|c| c.is_alphanumeric()) { w } else { String::new() };
        let w = w.trim_matches(['.', '\'', '-', ':', '/']);
        match lex().same.iter().find(|(from, _)| from == w) {
            Some((_, to)) => out.extend(to.split_whitespace().map(|t| (t.to_string(), i))),
            None if w.chars().any(bangla) => out.extend(bangla_word(w).into_iter().map(|t| (t, i))),
            None if !w.is_empty() => out.push((w.to_string(), i)),
            None => {}
        }
        if raw.ends_with([',', '.', ';', '!', '?', ':']) {
            out.push((",".into(), i));
        }
    }
    spelled(out)
}

/// `tokens`, with every address as the person wrote it: an address is taken, opened and judged whole.
pub(super) fn said(text: &str) -> Vec<Tok> {
    let raw: Vec<&str> = text.split_whitespace().collect();
    let mut out: Vec<Tok> = vec![];
    for (w, i) in tokens(text) {
        match raw.get(i).filter(|_| w != ",").and_then(|r| as_written(r)) {
            // A Bangla word in it may have become two.
            Some(_) if out.last().is_some_and(|l| l.1 == i) => {}
            Some(a) => out.push((a, i)),
            None => out.push((w, i)),
        }
    }
    out
}

/// The text in small letters, its addresses as they were written.
pub(super) fn small(text: &str) -> String {
    text.split_whitespace().map(|w| as_written(w).unwrap_or_else(|| w.to_lowercase())).collect::<Vec<_>>().join(" ")
}

/// This word as an address: without the marks around it, the host in small letters. None: it is none.
fn as_written(word: &str) -> Option<String> {
    let mut w = word.trim_start_matches(['"', '\'', '(', '[', '{', '<', '\u{201C}', '\u{2018}']);
    // A ")" that was opened in the address is its own: "example.org/Tea_(drink)".
    let marks = ['.', ',', ';', ':', '!', '?', '"', '\'', ']', '}', '>', '\u{201D}', '\u{2019}', '\u{2026}'];
    while let Some(short) =
        w.strip_suffix(marks).or_else(|| w.strip_suffix(')').filter(|_| w.matches(')').count() > w.matches('(').count()))
    {
        w = short;
    }
    let from = w.find("://").map_or(0, |i| i + 3);
    let end = w[from..].find(['/', '?', '#']).map_or(w.len(), |i| from + i);
    let w = format!("{}{}", w[..end].to_lowercase(), &w[end..]);
    super::names::address(&w).then_some(w)
}

/// r36r: letters said one by one ("oh bee ess", "vee ell see", "chat gee pee tee") become the name they spell, only
/// when a program or site has that name or first word: "see you later" stays as it is.
fn spelled(w: Vec<Tok>) -> Vec<Tok> {
    static NAMES: OnceLock<Vec<String>> = OnceLock::new();
    let names = NAMES.get_or_init(|| {
        lex()
            .programs
            .iter()
            .chain(super::names::sites().iter().map(|s| &s.name))
            .flat_map(|n| [super::near::squash(n), n.split_whitespace().next().map(super::near::squash).unwrap_or_default()])
            .collect()
    });
    let mut out: Vec<Tok> = vec![];
    let mut i = 0;
    while i < w.len() {
        let hit = (2..=4).rev().find_map(|k| {
            let run: Vec<&str> = w.get(i..i + k)?.iter().map(|t| t.0.as_str()).collect();
            let l = super::near::letters(&run)?;
            let before = out.last().map(|t| format!("{}{l}", t.0));
            match () {
                _ if before.as_ref().is_some_and(|b| names.contains(b)) => Some((k, before?, true)),
                _ if names.contains(&l) => Some((k, l, false)),
                _ => None,
            }
        });
        match hit {
            Some((k, name, joined)) => {
                let at = if joined { out.pop().map_or(w[i].1, |t| t.1) } else { w[i].1 };
                out.push((name, at));
                i += k;
            }
            None => {
                out.push(w[i].clone());
                i += 1;
            }
        }
    }
    out
}

/// The phrase's words at the start of `w`: how many.
pub(super) fn at<S: AsRef<str>>(w: &[S], phrase: &[String]) -> Option<usize> {
    (w.len() >= phrase.len() && w.iter().zip(phrase).all(|(a, b)| a.as_ref() == b)).then_some(phrase.len())
}

/// Without the words that add nothing, and the polite ones at the start. "close and reopen" is one verb.
pub(super) fn strip(mut w: Vec<Tok>) -> Vec<Tok> {
    let l = lex();
    // Who is spoken to, at the very end: "play lofi beats chat", "close discord bro".
    while w.len() > 2
        && matches!(
            w[w.len() - 1].0.as_str(),
            "chat" | "bro" | "bruh" | "dude" | "man" | "guys" | "mate" | "buddy" | "pls" | "plz" | "please"
        )
    {
        w.pop();
    }
    for i in 0..w.len().saturating_sub(2) {
        if w[i].0 == "close" && w[i + 1].0 == "and" && matches!(w[i + 2].0.as_str(), "reopen" | "open" | "restart") {
            w[i].0 = "restart".into();
            w.drain(i + 1..i + 3);
            break;
        }
    }
    // The polite words at the start first: they hold words that are left out elsewhere ("please").
    w = lead(w);
    // r35a: "turn it off and on again", "switch discord off and on": a restart.
    if w.first().is_some_and(|t| matches!(t.0.as_str(), "turn" | "switch"))
        && let Some(i) = (1..w.len().saturating_sub(2)).find(|&i| w[i].0 == "off" && w[i + 1].0 == "and" && w[i + 2].0 == "on")
    {
        let end = i + 3 + usize::from(w.get(i + 3).is_some_and(|t| t.0 == "again"));
        w.drain(i..end);
        w[0].0 = "restart".into();
        if w.get(1).is_some_and(|t| t.0 == "it") {
            w.remove(1);
        }
    }
    // r35k: "just" next to "keep" or "leave" says only: "just keep this tab".
    for i in 0..w.len() {
        let keep = |j: Option<&Tok>| j.is_some_and(|t| matches!(t.0.as_str(), "keep" | "leave"));
        if w[i].0 == "just" && (keep(w.get(i + 1)) || i.checked_sub(1).is_some_and(|j| keep(w.get(j)))) {
            w[i].0 = "only".into();
        }
    }
    let mut i = 0;
    while i < w.len() {
        let rest: Vec<&str> = w[i..].iter().map(|t| t.0.as_str()).collect();
        match l.fill.iter().find_map(|f| at(&rest, f)) {
            Some(n) => drop(w.drain(i..i + n)),
            None => i += 1,
        }
    }
    lead(w)
}

/// Polite words before the order end with "could you", "if you could", "would you"... ("i wonder if you could open
/// youtube"): they are dropped when no verb or name stands before them.
fn asked_kindly(w: &[Tok]) -> Option<usize> {
    let all: Vec<&str> = w.iter().take(10).map(|t| t.0.as_str()).collect();
    let i = all
        .windows(2)
        .position(|p| matches!(p, ["could" | "would" | "can" | "will", "you"] | ["you", "could" | "would" | "can"]))?;
    (i > 0 && !all[..i].iter().any(|x| lex().verbs.iter().any(|(p, _)| p.len() == 1 && p[0] == *x))).then_some(i + 2)
}

fn lead(mut w: Vec<Tok>) -> Vec<Tok> {
    let l = lex();
    if let Some(n) = asked_kindly(&w) {
        w.drain(..n);
    }
    loop {
        let all: Vec<&str> = w.iter().map(|t| t.0.as_str()).collect();
        if let Some(n) = spoken_to(&w) {
            w.drain(..n);
            continue;
        }
        // "Computer band kar do": the PC itself, not who is spoken to.
        if super::power::ends_in_do_it(&all) {
            return w;
        }
        let n = if all.first() == Some(&",") { Some(1) } else { l.lead.iter().find_map(|p| at(&all, p)) };
        match n {
            Some(n) => drop(w.drain(..n)),
            None => return w,
        }
    }
}

/// "Computer, band karo", "hey computer band karo": the computer is spoken to, and what to close is not said. How many
/// words that takes.
pub(super) fn spoken_to(w: &[Tok]) -> Option<usize> {
    let is = |i: usize, l: &[&str]| w.get(i).is_some_and(|x| l.contains(&x.0.as_str()));
    let hey = is(0, &["hey", "hi", "hello"]);
    let at = if !hey {
        0
    } else if is(1, &[","]) {
        2
    } else {
        1
    };
    (is(at, &["computer"]) && (hey || is(at + 1, &[","]))).then_some(at + 1)
}

/// A Bangla verb at the end of the words.
pub(super) fn after<'a>(c: &[&'a str]) -> Option<(Act, Vec<&'a str>)> {
    let l = lex();
    let found = l.after.iter().find_map(|(p, a)| {
        let n = p.len();
        (c.len() > n && at(&c[c.len() - n..], p).is_some()).then(|| (*a, c[..c.len() - n].to_vec()))
    });
    // An English verb with "koro" or "kore dao": "discord ta restart koro"; r35k: or "korte chai" (I want to), and a
    // Bangla verb too: "ami discord open korte chai", "spotify bondho korte chai".
    found.or_else(|| {
        let two = |a: &str, b: &[&str]| c.len() > 2 && c[c.len() - 2] == a && b.contains(&c[c.len() - 1]);
        let end =
            ["koro", "karo", "koren", "kore"].iter().position(|k| c.last() == Some(k)).map(|_| c.len() - 1).or_else(|| {
                (two("kore", &["dao", "de", "dio"]) || two("korte", &["chai", "hobe", "parba"])).then(|| c.len() - 2)
            })?;
        let v = *c[..end].last()?;
        let one = |list: &Phrases| list.iter().find(|(p, _)| p.len() == 1 && p[0] == v).map(|(_, a)| *a);
        let a = one(&l.verbs).or_else(|| one(&l.after))?;
        (end > 1).then(|| (a, c[..end - 1].to_vec()))
    })
}

/// The verb and the words it acts on: "close discord", "turn discord off", "discord bondho koro", "the front window
/// close it".
pub(super) fn verb<'a>(c: &[&'a str]) -> Option<(Act, Vec<&'a str>)> {
    let l = lex();
    for (p, a) in &l.split {
        // Its first word, the name, and the rest: "make .. full size".
        let end = c.len().saturating_sub(p.len() - 1);
        if end > 1 && c[0] == p[0] && c[end..].iter().eq(&p[1..]) {
            return Some((*a, c[1..end].to_vec()));
        }
    }
    if let Some(v) = after(c) {
        return Some(v);
    }
    if let Some((n, a)) = l.verbs.iter().find_map(|(p, a)| at(c, p).map(|n| (n, *a))) {
        return Some((a, c[n..].to_vec()));
    }
    // r33y: "shop tab" is a tab's name, not "show".
    let tab = c.get(1).is_some_and(|w| matches!(*w, "tab" | "tabs"));
    if let Some(a) = c.first().filter(|_| !tab).and_then(|w| typo(w)) {
        return Some((a, c[1..].to_vec()));
    }
    // The site first, then search or play: "pinterest search kitchen ideas", "youtube e play koro tum hi ho".
    if let Some(k) = (1..c.len().min(4)).find(|&k| matches!(c[k], "search" | "play"))
        && k + 1 < c.len()
    {
        let site = c[..k].strip_suffix(&["e"]).unwrap_or(&c[..k]);
        let q = c[k + 1..].strip_prefix(&["koro"]).unwrap_or(&c[k + 1..]);
        return Some(match c[k] {
            "play" => (Act::Play, [q, &["on"], site].concat()),
            _ => (Act::Search, [site, &["for"], q].concat()),
        });
    }
    let one = |w: &str| l.verbs.iter().find(|(p, _)| p.len() == 1 && p[0] == w).map(|(_, a)| *a);
    // r35k: the name first and the verb last, with no word after it: "spotify close", "discord minimize".
    let last = |i: usize, a: Act| i + 1 == c.len() && matches!(a, Act::Close | Act::Kill | Act::Win(_) | Act::Restart);
    let i = (1..c.len()).find(|&i| one(c[i]).is_some_and(|a| matches!(&c[i + 1..], ["it" | "that" | "them"]) || last(i, a)))?;
    Some((one(c[i])?, c[..i].to_vec()))
}

/// A word that says something on its own: a verb, a polite or filler word, a common word.
pub(super) fn common(w: &str) -> bool {
    let l = lex();
    let has = |list: &Phrases| list.iter().any(|(p, _)| p.contains(&w.to_string()));
    let one = |list: &[Vec<String>]| list.iter().any(|p| p.contains(&w.to_string()));
    has(&l.verbs) || one(&l.fill) || one(&l.lead) || l.plain.iter().any(|p| p == w) || l.front.iter().any(|p| p == w)
}

/// A verb typed one letter off or with two letters swapped: "clos spotify", "opne notepad", "cloes the tab"; never
/// one said in the past ("closed").
pub(super) fn typo(w: &str) -> Option<Act> {
    let near = |p: &str| super::near::dist(w, p) == 1 || w.len() == p.len() && swapped(w, p);
    // "bina", "pay", "quiz" and "edit" are words of their own. A wrong guess may open or move a window; to send the person's
    // words out (a search, a video) or to close or end something, only two letters swapped ("plya", "clsoe") or one left out
    // of a long verb ("serch", "clse") count, which makes no other word.
    let mild = |a: &Act| matches!(a, Act::Open | Act::Go | Act::Move | Act::Front | Act::Reopen | Act::Win(_));
    let slip = |p: &str| w.len() == p.len() && swapped(w, p) || p.len() > 4 && w.len() < p.len();
    let fits = |p: &[String], a: &Act| {
        p.len() == 1 && p[0].len() >= 4 && p[0].chars().next() == w.chars().next() && near(&p[0]) && (mild(a) || slip(&p[0]))
    };
    (w.len() >= 3 && !w.ends_with('d')).then(|| lex().verbs.iter().find(|(p, a)| fits(p, a)).map(|(_, a)| *a)).flatten()
}

/// One pair of letters next to each other swapped: "opne" and "open".
fn swapped(a: &str, b: &str) -> bool {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let diff: Vec<usize> = (0..a.len()).filter(|&i| a[i] != b[i]).collect();
    matches!(diff.as_slice(), [i, j] if *j == i + 1 && a[*i] == b[*j] && a[*j] == b[*i])
}

/// Words after an order that only say why: "its frozen", "im busy", "the kids are coming", "so i can see".
/// `k`: where the reason starts in `obj`. Any condition in the words and nothing is left out.
pub(super) fn reason(obj: &[&str], k: usize) -> bool {
    let t = &obj[k..];
    const WHY: &[&str] = &["its", "it's", "im", "i'm", "because", "cause", "cuz", "coz", "since", "so", "as"];
    // "open youtube for the kids": who it is for.
    const FOR: &[&str] = &[
        "kids", "kid", "son", "daughter", "wife", "husband", "mom", "dad", "me", "us", "him", "her", "them", "baby", "children",
        "class", "meeting", "work", "school",
    ];
    if t.first() == Some(&"for") && t.len() <= 3 && t.last().is_some_and(|w| FOR.contains(w)) {
        return true;
    }
    const BE: &[&str] = &["is", "are", "am", "was", "were", "keeps"];
    // "discord froze kill it": how the thing is.
    const STATE: &[&str] = &[
        "froze", "frozen", "crashed", "stuck", "hanging", "hang", "lagging", "broke", "broken", "died", "loud", "slow",
        "freezing", "not",
    ];
    if t.first().is_some_and(|w| STATE.contains(w)) && !obj.iter().any(|w| ["if", "when", "unless"].contains(w)) {
        return true;
    }
    // A condition is never a reason: "close discord if it is open" waits for the AI.
    const IF: &[&str] = &["if", "when", "unless", "after", "before", "once", "while", "until", "whenever"];
    !obj.iter().any(|w| IF.contains(w))
        && (t.first().is_some_and(|w| WHY.contains(w))
            || t.get(1).is_some_and(|w| BE.contains(w))
            || t.get(2).is_some_and(|w| BE.contains(w)))
}

/// A Bangla word with its ending apart ("উইন্ডোটা" is window, "ইউটিউবে" is youtube e); else by sound.
fn bangla_word(w: &str) -> Vec<String> {
    let same = |w: &str| {
        lex().same.iter().find(|(f, _)| f == w).map(|(_, t)| t.split_whitespace().map(String::from).collect::<Vec<_>>())
    };
    for (end, add) in [("টা", None), ("টি", None), ("টাকে", None), ("ে", Some("e")), ("য়", Some("e"))] {
        if let Some(mut base) = w.strip_suffix(end).and_then(same) {
            base.extend(add.map(String::from));
            return base;
        }
    }
    vec![w.to_string()]
}

/// Where the next verb starts in the words, after the first word: "close discord close steam".
pub(super) fn next_verb(c: &[&str]) -> Option<usize> {
    (1..c.len()).find(|&i| lex().verbs.iter().any(|(p, _)| at(&c[i..], p).is_some()))
}
