//! Matching the person's words to a `Skill`: numbers, durations, clock times and each app's phrases.

use super::*;

const FOLDERS: &[(&str, Folder)] = &[
    ("downloads", Folder::Downloads),
    ("download", Folder::Downloads),
    ("documents", Folder::Documents),
    ("my documents", Folder::Documents),
    ("desktop", Folder::Desktop),
    ("pictures", Folder::Pictures),
    ("my pictures", Folder::Pictures),
    ("music", Folder::Music),
    ("my music", Folder::Music),
    ("videos", Folder::Videos),
    ("my videos", Folder::Videos),
];

const SMALL: [&str; 20] = [
    "zero",
    "one",
    "two",
    "three",
    "four",
    "five",
    "six",
    "seven",
    "eight",
    "nine",
    "ten",
    "eleven",
    "twelve",
    "thirteen",
    "fourteen",
    "fifteen",
    "sixteen",
    "seventeen",
    "eighteen",
    "nineteen",
];
const TENS: [&str; 8] = ["twenty", "thirty", "forty", "fifty", "sixty", "seventy", "eighty", "ninety"];

/// A number at the start of `w`, in digits or words up to 99 ("twenty five", "twenty-five"), and how many words it took.
fn number(w: &[&str]) -> Option<(f64, usize)> {
    let first = *w.first()?;
    if let Ok(n) = first.parse::<f64>() {
        return n.is_finite().then_some((n, 1));
    }
    let small = |s: &str| SMALL.iter().position(|x| *x == s).map(|n| n as f64);
    if let Some((t, u)) = first.split_once('-') {
        let t = TENS.iter().position(|x| *x == t)?;
        return Some(((t as f64 + 2.0) * 10.0 + small(u).filter(|u| *u < 10.0)?, 1));
    }
    if let Some(t) = TENS.iter().position(|x| *x == first) {
        let tens = (t as f64 + 2.0) * 10.0;
        return Some(match w.get(1).and_then(|u| small(u)).filter(|u| (1.0..10.0).contains(u)) {
            Some(u) => (tens + u, 2),
            None => (tens, 1),
        });
    }
    small(first).map(|n| (n, 1))
}

fn unit(w: &str) -> Option<u32> {
    match w {
        "s" | "sec" | "secs" | "second" | "seconds" => Some(1),
        "m" | "min" | "mins" | "minute" | "minutes" => Some(60),
        "h" | "hr" | "hrs" | "hour" | "hours" => Some(3600),
        _ => None,
    }
}

/// Seconds named anywhere in `w` ("1 hour and 30 minutes", "a minute", "half an hour", "5 minute"), and the words used.
fn duration(w: &[&str]) -> Option<(u32, Vec<usize>)> {
    let (mut secs, mut used, mut i) = (0f64, vec![], 0);
    while i < w.len() {
        if w[i] == "half"
            && matches!(w.get(i + 1), Some(&"a" | &"an"))
            && let Some(u) = w.get(i + 2).and_then(|u| unit(u))
        {
            secs += u as f64 / 2.0;
            used.extend(i..i + 3);
            i += 3;
            continue;
        }
        let n = match w[i] {
            "a" | "an" if w.get(i + 2) == Some(&"timer") => None, // "a second timer" is not 1 s
            "a" | "an" => Some((1.0, 1)),
            _ => number(&w[i..]),
        };
        if let Some((n, k)) = n
            && let Some(u) = w.get(i + k).and_then(|u| unit(u))
        {
            let mut add = n * u as f64;
            let mut take = k + 1;
            // "an hour and a half"
            if w.get(i + k + 1..i + k + 4) == Some(&["and", "a", "half"]) {
                add += u as f64 / 2.0;
                take += 3;
            }
            secs += add;
            // "1 hour and 30 minutes": the "and" belongs to the time.
            if i >= 2 && w[i - 1] == "and" && used.contains(&(i - 2)) {
                used.push(i - 1);
            }
            used.extend(i..i + take);
            i += take;
            // "1 hour 30", "2 minutes 15": a bare number after a unit is in the next smaller unit.
            if u > 1
                && let Some((m, j)) = number(&w[i..]).filter(|(m, _)| *m < 60.0)
                && w.get(i + j).and_then(|x| unit(x)).is_none()
            {
                secs += m * (u / 60) as f64;
                used.extend(i..i + j);
                i += j;
            }
            continue;
        }
        // "1 and a half hours"
        if let Some((n, k)) = n
            && w.get(i + k..i + k + 3) == Some(&["and", "a", "half"])
            && let Some(u) = w.get(i + k + 3).and_then(|u| unit(u))
        {
            secs += (n + 0.5) * u as f64;
            used.extend(i..i + k + 4);
            i += k + 4;
            continue;
        }
        i += 1;
    }
    (1.0..100.0 * 3600.0).contains(&secs).then(|| (secs.round() as u32, used))
}

/// "7:30", "7.30", "730", "7 30", "seven thirty", "7", each with "am"/"pm"/"a.m."; "noon", "midnight". 24-hour result.
fn clock_time(w: &[&str]) -> Option<(u8, u8)> {
    let (mut w, mut half) = (w.to_vec(), None);
    match w.as_slice() {
        ["noon"] | ["midday"] => return Some((12, 0)),
        ["midnight"] => return Some((0, 0)),
        _ => {}
    }
    if let Some(last) = w.last().copied() {
        let (rest, h) = match last {
            "am" | "a.m" | "a.m." => ("", Some(false)),
            "pm" | "p.m" | "p.m." => ("", Some(true)),
            x if x.ends_with("am") && x.len() > 2 => (&x[..x.len() - 2], Some(false)),
            x if x.ends_with("pm") && x.len() > 2 => (&x[..x.len() - 2], Some(true)),
            _ => ("", None),
        };
        if h.is_some() {
            half = h;
            w.pop();
            if !rest.is_empty() {
                w.push(rest);
            }
        }
        if w.last() == Some(&"in") {
            return None;
        }
    }
    let w: Vec<&str> = w.into_iter().filter(|x| !["o'clock", "oclock"].contains(x)).collect();
    let (h, m) = match w.as_slice() {
        [one] if one.contains([':', '.']) => {
            let (h, m) = one.split_once([':', '.'])?;
            (h.parse::<u32>().ok()?, (m.len() == 2).then(|| m.parse::<u32>().ok()).flatten()?)
        }
        [one] if one.len() >= 3 && one.chars().all(|c| c.is_ascii_digit()) => {
            let n: u32 = one.parse().ok()?;
            (n / 100, n % 100)
        }
        _ => {
            let (h, k) = number(&w)?;
            let m = match &w[k..] {
                [] => 0.0,
                rest => match number(rest)? {
                    (m, j) if j == rest.len() => m,
                    _ => return None,
                },
            };
            (h as u32, m as u32)
        }
    };
    if m > 59 {
        return None;
    }
    let h = match half {
        Some(pm) if (1..=12).contains(&h) => h % 12 + if pm { 12 } else { 0 },
        Some(_) => return None,
        None if h <= 23 => h,
        None => return None,
    };
    Some((h as u8, m as u8))
}

/// "1 hour 5 minutes", "90 seconds" is "1 minute 30 seconds".
pub fn said_time(secs: u32) -> String {
    let part = |n: u32, w: &str| match n {
        0 => None,
        1 => Some(format!("1 {w}")),
        n => Some(format!("{n} {w}s")),
    };
    [part(secs / 3600, "hour"), part(secs / 60 % 60, "minute"), part(secs % 60, "second")]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join(" ")
}

/// Lower case, without "please", "can you" and closing punctuation, split in words.
fn clean(text: &str) -> String {
    let mut s = text.trim().to_lowercase();
    for p in ["please ", "can you ", "could you ", "would you ", "hey ", "ok ", "okay "] {
        while let Some(r) = s.strip_prefix(p) {
            s = r.trim_start().to_string();
        }
    }
    let s = s.trim_end_matches(['.', '!', '?', ' ']);
    let s = s.strip_suffix(", please").or(s.strip_suffix(" please")).unwrap_or(s).replace(',', "");
    // "1h", "6am", "6x7": a number and a word apart.
    let mut out = String::new();
    for c in s.chars() {
        let prev = out.chars().last().unwrap_or(' ');
        if (prev.is_ascii_digit() && c.is_alphabetic()) || (prev.is_alphabetic() && c.is_ascii_digit()) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}

/// Words that join two requests: such a sentence is for the AI.
fn joined(w: &[&str]) -> bool {
    w.iter().any(|x| ["and", "then", "after", "before", "but"].contains(x))
}

/// `None`: not one of these, so the usual instant commands or the AI take it.
pub fn parse(text: &str) -> Option<Skill> {
    // Note text keeps its own capitals.
    if let Some(n) = note(text) {
        return Some(n);
    }
    let s = clean(text);
    let w: Vec<&str> = s.split_whitespace().collect();
    let has = |x: &str| w.contains(&x);
    let clock = if has("timer") {
        timer(&w)
    } else if has("alarm") {
        alarm(&w)
    } else if has("stopwatch") {
        stopwatch(&w)
    } else if has("calculator") || has("calc") {
        calc(&w)
    } else {
        None
    };
    if clock.is_some() {
        return clock;
    }
    if matches!(
        w.as_slice(),
        ["new", "snip"] | ["take", "a", "snip"] | ["snip"] | ["new", "screen", "snip"] | ["start", "a", "snip"]
    ) {
        return Some(Skill::Snip);
    }
    let rest = ["open ", "launch ", "start "].iter().find_map(|p| s.strip_prefix(p))?;
    let rest = rest.strip_prefix("the ").unwrap_or(rest);
    let rest = rest.strip_suffix(" app").unwrap_or(rest);
    let rest = rest.strip_suffix(" folder").unwrap_or(rest);
    let rest = rest.strip_prefix("my ").filter(|r| FOLDERS.iter().any(|(n, _)| n == r)).unwrap_or(rest);
    if let Some((_, f)) = FOLDERS.iter().find(|(n, _)| *n == rest) {
        return Some(Skill::Folder(*f));
    }
    APPS.iter().find(|a| a.said.contains(&rest)).map(Skill::Open)
}

fn timer(w: &[&str]) -> Option<Skill> {
    if let Some((secs, used)) = duration(w) {
        // Only a request for a new timer: "cancel the 5 minute timer", "how do I set a timer ..." are not.
        let lead = ["set", "start", "make", "create", "add", "new", "a", "an", "timer", "put"];
        if !(used.contains(&0) || lead.contains(&w[0])) || (w[0] == "start" && matches!(w.get(1), Some(&"the" | &"my"))) {
            return None;
        }
        // A name: "called pasta", "named pasta", "for pasta", or "a pasta timer".
        let at = |x: &str| w.iter().position(|y| *y == x);
        let after = at("called").or(at("named")).or(at("labelled")).or(at("labeled"));
        let name = match after {
            Some(i) => {
                let end = w[i + 1..].iter().position(|x| ["for", "of"].contains(x)).map_or(w.len(), |e| i + 1 + e);
                Some(w[i + 1..end].join(" "))
            }
            None => {
                let t = at("timer")?;
                let skip = [
                    "a", "an", "the", "set", "start", "make", "new", "create", "add", "me", "up", "my", "minute", "second",
                    "hour",
                ];
                let before: Vec<&str> =
                    (0..t).filter(|i| !used.contains(i)).map(|i| w[i]).filter(|x| !skip.contains(x)).collect();
                let tail_for = w[t + 1..].iter().position(|x| *x == "for");
                // "a timer for 5 minutes for the pasta"
                let after_for = tail_for.and_then(|f| {
                    let rest: Vec<&str> = (t + 2 + f..w.len()).filter(|i| !used.contains(i)).map(|i| w[i]).collect();
                    let rest: Vec<&str> = rest.into_iter().filter(|x| !["the", "my", "for"].contains(x)).collect();
                    (!rest.is_empty()).then(|| rest.join(" "))
                });
                (!before.is_empty()).then(|| before.join(" ")).or(after_for)
            }
        }
        .filter(|n| !n.is_empty());
        if name.as_deref().is_some_and(|n| n.split(' ').any(|x| joined(&[x]))) || name.as_ref().is_some_and(|n| n.len() > 40) {
            return None;
        }
        // Only timer words may be left: "set a timer for 5 minutes and call mum" is for the AI.
        return Some(Skill::Timer { secs, name });
    }
    if joined(w) {
        return None;
    }
    ctl(w, &["timer"]).map(Skill::TimerDo)
}

/// "start the timer", "pause my timer", "reset timer": the verb and the thing only.
fn ctl(w: &[&str], thing: &[&str]) -> Option<Ctl> {
    let rest: Vec<&str> = w.iter().copied().filter(|x| !["the", "my", "a"].contains(x)).collect();
    let [verb, obj] = rest.as_slice() else { return None };
    if !thing.contains(obj) {
        return None;
    }
    match *verb {
        "start" | "resume" | "continue" | "restart" => Some(Ctl::Start),
        "pause" | "stop" | "halt" => Some(Ctl::Pause),
        "reset" | "clear" => Some(Ctl::Reset),
        _ => None,
    }
}

fn alarm(w: &[&str]) -> Option<Skill> {
    if joined(w) {
        return None;
    }
    let i = w.iter().position(|x| ["for", "at"].contains(x))?;
    let head: Vec<&str> =
        w[..i].iter().copied().filter(|x| !["set", "an", "a", "me", "my", "new", "create", "add", "make"].contains(x)).collect();
    if head != ["alarm"] {
        return None;
    }
    let (hour, minute) = clock_time(&w[i + 1..])?;
    Some(Skill::Alarm { hour, minute })
}

fn stopwatch(w: &[&str]) -> Option<Skill> {
    if joined(w) {
        return None;
    }
    ctl(w, &["stopwatch"]).map(Skill::Stopwatch)
}

/// "what is 23 times 17 in calculator", "calculate 5 plus 3 on the calculator", "use calculator to work out 9/3".
fn calc(w: &[&str]) -> Option<Skill> {
    let fill = [
        "what",
        "what's",
        "whats",
        "is",
        "calculate",
        "compute",
        "work",
        "out",
        "in",
        "on",
        "with",
        "using",
        "use",
        "the",
        "calculator",
        "calc",
        "to",
        "open",
        "and",
        "do",
        "type",
        "equals",
        "=",
        "how",
        "much",
    ];
    // Operators written without spaces: "23*17", "9/3".
    let spaced: String =
        w.join(" ").chars().flat_map(|c| if "*/+×÷".contains(c) { vec![' ', c, ' '] } else { vec![c] }).collect();
    let w: Vec<&str> = spaced.split_whitespace().filter(|x| !fill.contains(x)).map(|x| if x == "x" { "*" } else { x }).collect();
    let (a, k) = number(&w)?;
    let rest = &w[k..];
    let (op, n) = match rest {
        ["plus" | "+" | "add", ..] => ('+', 1),
        ["minus" | "-" | "subtract" | "less", ..] => ('-', 1),
        ["times" | "*" | "×", ..] => ('*', 1),
        ["multiplied" | "divided", "by", ..] => (if rest[0] == "divided" { '/' } else { '*' }, 2),
        ["over" | "/" | "÷", ..] => ('/', 1),
        _ => return None,
    };
    let (b, j) = number(&rest[n..])?;
    (n + j == rest.len()).then_some(Skill::Calc { a, op, b })
}

/// "write <text> in a new note", "new note <text>", "write <text> in notepad", "note down <text>".
fn note(text: &str) -> Option<Skill> {
    use sc_core::text::{after, before};
    let t = text.trim().trim_end_matches(['.', '!']);
    let body =
        |s: &str| Some(Skill::Note(s.trim().trim_matches(['"', '\'']).to_string())).filter(|s| *s != Skill::Note(String::new()));
    for p in ["write ", "type ", "put ", "add "] {
        if let Some(rest) = after(t, p) {
            for end in [" in a new note", " into a new note", " in a note", " in notepad", " into notepad", " in a new notepad"] {
                if let Some(s) = before(rest, end) {
                    return body(s);
                }
            }
        }
    }
    for p in ["new note ", "make a note ", "note down ", "take a note "] {
        if let Some(rest) = after(t, p) {
            if let Some(s) = after(rest, "saying ") {
                return body(s);
            }
            // "make a note to email my boss in Outlook", "take a note of this page": not text for Notepad.
            let lower = rest.to_lowercase();
            let about = ["of ", "to ", "in ", "on ", "about ", "for ", "from ", "this ", "that ", "what ", "everything"];
            let other = [" in outlook", " in onenote", " in sticky notes", " in word", " in teams", " on my phone"];
            if about.iter().any(|a| lower.starts_with(a)) || other.iter().any(|o| lower.contains(o)) {
                return None;
            }
            return body(rest);
        }
    }
    None
}
