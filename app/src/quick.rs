//! Choices and answers that need no AI: words said while busy, a recap from history, routines by name.

use crate::store::Done;
use sc_core::text::{after, find};

#[derive(Debug, PartialEq)]
pub enum Busy {
    /// "stop": end the running request and drop the queue.
    Stop,
    /// "no, the other one": end the running request and do this next, with the earlier turns.
    Steer,
    /// Anything else waits its turn.
    Queue,
}

fn words(text: &str) -> String {
    text.trim().trim_end_matches(['.', '!', '?']).to_lowercase().replace('\u{2019}', "'")
}

pub fn busy(text: &str) -> Busy {
    const STOP: &[&str] = &["stop", "stop it", "cancel", "never mind", "nevermind", "forget it", "stop that"];
    const STEER: &[&str] = &[
        "no ",
        "no,",
        "nope",
        "not that",
        "not this",
        "wait",
        "instead",
        "actually",
        "the other",
        "wrong",
        "rather",
        "stop and",
    ];
    let t = words(text);
    if STOP.contains(&t.as_str()) {
        Busy::Stop
    } else if STEER.iter().any(|s| t.starts_with(s)) {
        Busy::Steer
    } else {
        Busy::Queue
    }
}

/// Seconds since 1970 of "2026-12-17T07:30:00Z" (the inverse of `store::iso`).
fn epoch(iso: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| iso.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    let (h, mi, s) = (n(11..13)?, n(14..16)?, n(17..19)?);
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (if m > 2 { m - 3 } else { m + 9 }) + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    Some((era * 146_097 + doe - 719_468) * 86_400 + h * 3600 + mi * 60 + s)
}

/// Today without the word, and of a long day only its last orders.
fn so_far(t: &str) -> bool {
    [
        "what did you do so far",
        "what have you done so far",
        "what have you done",
        "what did you just do",
        "what have you just done",
    ]
    .contains(&t)
}

fn is_recap(t: &str) -> Option<i64> {
    let asks = [
        "what did you do",
        "what have you done",
        "what did we do",
        "what you did",
        "what did you just do",
        "what have you just done",
    ]
    .iter()
    .any(|a| t.contains(a));
    match () {
        _ if !asks => None,
        _ if t.contains("yesterday") => Some(1),
        _ if t.contains("today") => Some(0),
        _ if so_far(t) => Some(0),
        _ => None,
    }
}

/// "What did you do yesterday?" answered from history. `now` and the entries are UTC; `offset` turns them local.
pub fn recap(text: &str, all: &[Done], now: i64, offset: i64) -> Option<String> {
    let back = is_recap(&words(text))?;
    let day = |s: i64| (s + offset).div_euclid(86_400);
    let want = day(now) - back;
    let label = if back == 1 { "Yesterday" } else { "Today" };
    // `all` is newest first; the recap reads in the order things happened.
    let mut done: Vec<&Done> = all
        .iter()
        .filter(|d| !d.text.is_empty() && is_recap(&words(&d.text)).is_none())
        .filter(|d| epoch(&d.when).is_some_and(|s| day(s) == want))
        .collect();
    done.reverse();
    let far = so_far(&words(text));
    if done.is_empty() && far {
        return Some("Nothing yet today that is in your history.".into());
    }
    if done.is_empty() {
        return Some(format!("{label} I did nothing that is in your history."));
    }
    let how = |o: &str| match o {
        "Verified" => "checked",
        "Applied" => "done",
        "Explained" => "answered",
        "Asked" => "asked you",
        "Partial" => "partly done",
        "Canceled" => "stopped",
        _ => "result unknown",
    };
    let n = done.len();
    let first = if far { n.saturating_sub(5) } else { 0 };
    let list: Vec<String> = done
        .iter()
        .skip(first)
        .take(6)
        .map(|d| format!("{} ({})", d.text.trim_end_matches(['.', '?', '!']), how(&d.outcome)))
        .collect();
    if first > 0 {
        return Some(format!("{label} I did {n} things. The last 5: {}.", list.join("; ")));
    }
    let more = if done.len() > 6 { format!(", and {} more", done.len() - 6) } else { String::new() };
    Some(format!("{label} I did {n} thing{}: {}{more}.", if n == 1 { "" } else { "s" }, list.join("; ")))
}

/// "run Bench Note", "replay bench note", "do bench note again": the saved routine's exact name.
/// "run Bench Note with Hi Sam" also gives the text it did not keep, as written.
pub fn routine_named(text: &str, names: &[String]) -> Option<(String, Vec<String>)> {
    let t = words(text);
    let rest = ["run the routine ", "run routine ", "run ", "replay ", "do "].iter().find_map(|p| t.strip_prefix(p))?;
    let rest = rest.trim_start_matches("the ");
    for n in names {
        let key = format!("{} with ", n.to_lowercase());
        if rest.starts_with(&key) {
            let at = find(text, &key)?.end;
            return Some((n.clone(), fields(text.get(at..)?)));
        }
    }
    let rest = rest.trim_end_matches(" again").trim_end_matches(" routine").trim();
    names.iter().find(|n| n.to_lowercase() == rest).map(|n| (n.clone(), vec![]))
}

/// "run Bench Note for each row", "... for every row of the table I copied": the saved routine's exact name.
pub fn for_each_row(text: &str, names: &[String]) -> Option<String> {
    let t = words(text);
    let t = t.strip_suffix(" i copied").unwrap_or(&t);
    let of = [" of the table", " in the table", " of my table", " in the clipboard"].iter().find_map(|s| t.strip_suffix(s));
    let run = [" for each row", " for every row"].iter().find_map(|s| of.unwrap_or(t).strip_suffix(s))?;
    routine_named(run, names).filter(|(_, texts)| texts.is_empty()).map(|(n, _)| n)
}

/// The private texts after "with": several are split at ";", each as "Field: text" (Hands fills them by name).
fn fields(rest: &str) -> Vec<String> {
    rest.split(';').map(str::trim).filter(|t| !t.is_empty()).map(String::from).collect()
}

/// What history, the task title and the UI keep of a request: for "run X with <text>" the routine's
/// name only, since that text was private when the routine was saved. Anything else shaped like
/// "run X with ..." is cut too (an unknown or misspelt routine name may still carry private text;
/// review 7, #2). `names`: the saved routines, None when the lookup failed.
pub fn kept(text: &str, names: Option<&[String]>) -> String {
    if let Some((name, texts)) = names.and_then(|n| routine_named(text, n)) {
        return if texts.is_empty() { text.into() } else { format!("run {name} with your text") };
    }
    let rest = ["run ", "replay ", "do "].iter().find_map(|p| after(text.trim_start(), p));
    match rest.and_then(|r| find(r, " with ").map(|w| &r[..w.start])) {
        // "do the same with Rafi" is about the last order, no routine.
        Some(name) if after(text.trim_start(), "do ").is_some() && back(name) => text.into(),
        Some(name) => format!("run {} with your text", name.trim()),
        None => text.into(),
    }
}

/// "the same", "it", "that": the last order, unless a routine is named ("that routine").
fn back(name: &str) -> bool {
    let w = words(name);
    ["the same", "it", "that"].iter().any(|b| w.strip_prefix(b).is_some_and(|r| r.is_empty() || r.starts_with(' ')))
        && !w.contains("routine")
}

/// What History keeps of a request: a fact given "for this task" is the task's only, so it is cut (review 8b, #11).
pub fn for_history(shown: &str) -> String {
    match find(shown, "for this task") {
        Some(at) => format!("{}: your text", &shown[..at.end]),
        None => shown.into(),
    }
}

/// A "run X with <text>" that names no saved routine (or the list could not be read): its text is kept here,
/// never sent to the AI (review 8, B4).
pub fn unmatched(text: &str, names: Option<&[String]>) -> bool {
    kept(text, names) != text && names.is_none_or(|n| routine_named(text, n).is_none())
}

/// "save that as a routine called Bench Note": the name, as the person wrote it.
pub fn save_named(text: &str) -> Option<String> {
    let t = text.trim().trim_end_matches(['.', '!']);
    let low = t.to_lowercase();
    if !low.starts_with("save ") || !low.contains("routine") {
        return None;
    }
    let at = ["routine called ", "routine named ", "routine as "].iter().find_map(|k| find(t, k).map(|r| r.end))?;
    let name = t[at..].trim().trim_matches(['"', '\'', '\u{201c}', '\u{201d}']).trim();
    (!name.is_empty()).then(|| name.to_string())
}

/// Memory said in words, handled with no AI.
#[derive(Debug, PartialEq)]
pub enum Mem {
    /// The line to keep, with its scope tag ("[project] ...") unless it is about the person.
    Save(String),
    List,
    ForgetLast,
}

pub fn memory(text: &str) -> Option<Mem> {
    const LIST: &[&str] = &["what do you remember", "what do you know about me", "what have you saved", "what did you save"];
    let w = words(text);
    if LIST.contains(&w.as_str()) {
        return Some(Mem::List);
    }
    if w == "forget that" {
        return Some(Mem::ForgetLast);
    }
    if text.trim_end().ends_with('?') {
        return None;
    }
    let t = text.trim().trim_end_matches(['.', '!']);
    let mut t = ["please remember", "remember"].iter().find_map(|p| after(t, p))?;
    let mut tag = "";
    for (k, s) in [(" for this project", "[project] "), (" for the project", "[project] "), (" for this task", "[task] ")] {
        if let Some(rest) = after(t, k) {
            (t, tag) = (rest, s);
        }
    }
    t = t.trim_start_matches([':', ',', ' ']);
    t = after(t, "that ").unwrap_or(t);
    const ASKS: &[&str] = &["what", "when", "where", "who", "how", "why", "if ", "whether", "to "];
    if t.trim().is_empty() || ASKS.iter().any(|a| after(t, a).is_some()) {
        return None;
    }
    Some(Mem::Save(format!("{tag}{}", t.trim())))
}

/// A kept line's scope and its words: "[project] x" is ("this project", "x"); an untagged line is about the person.
pub fn scope(line: &str) -> (&'static str, &str) {
    for (tag, name) in [("[project] ", "this project"), ("[task] ", "this task")] {
        if let Some(rest) = line.strip_prefix(tag) {
            return (name, rest);
        }
    }
    ("you", line)
}

#[cfg(test)]
mod tests {
    #[test]
    fn an_unknown_routine_keeps_its_text_private_even_when_the_list_was_read() {
        let names = vec!["Bench Note".to_string()];
        assert_eq!(super::kept("run Bench Nots with my PIN is 4417", Some(&names)), "run Bench Nots with your text");
        assert_eq!(super::kept("open notepad", Some(&names)), "open notepad");
    }

    use super::*;

    #[test]
    fn a_task_only_fact_stays_out_of_history() {
        assert_eq!(for_history("Remember for this task: the code is 4471"), "Remember for this task: your text");
        assert_eq!(
            for_history("fill the form, remember FOR THIS TASK that I am Jo"),
            "fill the form, remember FOR THIS TASK: your text"
        );
        assert_eq!(for_history("open notepad"), "open notepad");
    }

    /// Review 8, B4: a misspelt routine with private text never goes on to the AI, also when the list was read.
    #[test]
    fn an_unknown_routine_with_text_is_kept_local() {
        let names = vec!["Bench Note".to_string()];
        assert!(unmatched("run Bench Ntoe with SAMPLE", Some(&names)));
        assert!(unmatched("run Bench Note with SAMPLE", None));
        assert!(!unmatched("run Bench Note with SAMPLE", Some(&names)), "a known routine runs");
        assert!(!unmatched("open notepad", Some(&names)));
    }

    /// Review 8, B4: offsets are taken from the text itself, never from a lowercased copy ("İ" grows when lowercased).
    #[test]
    fn names_with_letters_that_change_length_cut_at_the_right_place() {
        let names = vec!["İnci Note".to_string()];
        assert_eq!(routine_named("run İnci Note with Hi Sam", &names), Some(("İnci Note".into(), vec!["Hi Sam".into()])));
        assert_eq!(kept("run İİ Nöte with Hi Sam", Some(&names)), "run İİ Nöte with your text");
        assert_eq!(save_named("Save İİ as a routine called Morning"), Some("Morning".into()));
    }

    #[test]
    fn words_while_busy_stop_steer_or_wait() {
        assert_eq!(busy("Stop."), Busy::Stop);
        assert_eq!(busy("No, the other one"), Busy::Steer);
        assert_eq!(busy("actually use the blue file"), Busy::Steer);
        assert_eq!(busy("then open notepad"), Busy::Queue);
        assert_eq!(busy("nothing else"), Busy::Queue, "\"no\" must be a word of its own");
    }

    fn done(text: &str, when: &str, outcome: &str) -> Done {
        Done {
            id: "t".into(),
            text: text.into(),
            when: when.into(),
            outcome: outcome.into(),
            ms: 1,
            usd: 0.0,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        }
    }

    #[test]
    fn a_recap_lists_local_yesterday_in_order() {
        assert_eq!(epoch("1970-01-02T00:00:01Z"), Some(86_401));
        assert_eq!(
            epoch(&crate::store::iso(std::time::UNIX_EPOCH + std::time::Duration::from_secs(1_797_500_123))),
            Some(1_797_500_123)
        );
        let now = epoch("2026-12-17T10:00:00Z").unwrap();
        // Newest first, as History::all gives them. UTC+6: 2026-12-15T20:00Z is already the 16th locally.
        let all = vec![
            done("what did you do yesterday", "2026-12-16T12:00:00Z", "Explained"),
            done("Click Bold in SC Bench", "2026-12-16T09:00:00Z", "Verified"),
            done("", "2026-12-16T08:00:00Z", "Applied"),
            done("Save the note.", "2026-12-15T20:00:00Z", "Partial"),
            done("too old", "2026-12-15T10:00:00Z", "Applied"),
        ];
        let r = recap("What did you do yesterday?", &all, now, 6 * 3600).unwrap();
        assert_eq!(r, "Yesterday I did 2 things: Save the note (partly done); Click Bold in SC Bench (checked).");
        assert_eq!(recap("what did you do today", &all, now, 6 * 3600).unwrap(), "Today I did nothing that is in your history.");
        assert_eq!(recap("what did you do to the file", &all, now, 0), None);
        // Meera, no AI chosen: today's last ones, with no "today" in the question.
        for t in ["what did you do so far", "What have you done?", "what did you just do"] {
            assert_eq!(recap(t, &[], now, 0).as_deref(), Some("Nothing yet today that is in your history."), "{t}");
        }
        let many: Vec<Done> = (1..=7).rev().map(|i| done(&format!("open {i}"), "2026-12-17T01:00:00Z", "Applied")).collect();
        let last = epoch("2026-12-17T02:00:00Z").unwrap();
        assert_eq!(
            recap("what did you do so far", &many, last, 0).unwrap(),
            "Today I did 7 things. The last 5: open 3 (done); open 4 (done); open 5 (done); open 6 (done); open 7 (done)."
        );
        assert_eq!(recap("what have you done", &many[..1], last, 0).unwrap(), "Today I did 1 thing: open 7 (done).");
        assert_eq!(recap("what have you done to the file", &all, now, 0), None);
    }

    #[test]
    fn routines_are_found_by_their_name() {
        let names = vec!["Bench Note".to_string(), "Morning".to_string()];
        let named = |t| routine_named(t, &names);
        assert_eq!(named("Run Bench Note."), Some(("Bench Note".into(), vec![])));
        assert_eq!(named("do the morning routine again"), Some(("Morning".into(), vec![])));
        assert_eq!(named("run notepad"), None);
        assert_eq!(named("Bench Note"), None);
        // Review 4, point 9: the private text the routine did not keep.
        assert_eq!(
            named("run Bench Note with Hi Sam, see you at 5."),
            Some(("Bench Note".into(), vec!["Hi Sam, see you at 5.".into()]))
        );
        // Review 5, point 9: history keeps the name, never the private text.
        assert_eq!(kept("run Bench Note with Hi Sam", Some(&names)), "run Bench Note with your text");
        assert_eq!(kept("run Bench Note", Some(&names)), "run Bench Note");
        // Review 6, #20: several private fields, split at ";", and none of them kept when the lookup failed.
        assert_eq!(
            named("run Bench Note with Hi Sam; see you at 5"),
            Some(("Bench Note".into(), vec!["Hi Sam".into(), "see you at 5".into()]))
        );
        assert_eq!(kept("Run Bench Note with Hi Sam; secret 2", None), "run Bench Note with your text");
        // Review 7, #2: shaped like a routine but not one: cut anyway, the name may be misspelt.
        assert_eq!(kept("do the dishes with Sam", Some(&names)), "run the dishes with your text");
        for again in ["do the same with Rafi", "do it with Rafi", "Do that with the other one"] {
            assert_eq!(kept(again, Some(&names)), again, "the last order, no routine");
            assert!(!unmatched(again, None));
        }
        assert_eq!(kept("do that routine with my secret", Some(&names)), "run that routine with your text");
        assert_eq!(kept("run Bench Note", None), "run Bench Note");
        assert_eq!(save_named("Save the steps you just used as a routine called Bench Note.").as_deref(), Some("Bench Note"));
        assert_eq!(save_named("save that as a routine named \"Morning\"").as_deref(), Some("Morning"));
        assert_eq!(save_named("save the note in SC Bench"), None);
    }

    #[test]
    fn memory_in_words_with_its_scope() {
        let save = |t: &str| memory(t).and_then(|m| if let Mem::Save(l) = m { Some(l) } else { None });
        assert_eq!(save("Remember that I like short replies.").as_deref(), Some("I like short replies"));
        assert_eq!(save("please remember: my dog is Rex").as_deref(), Some("my dog is Rex"));
        assert_eq!(save("Remember for this project, the repo is on D:").as_deref(), Some("[project] the repo is on D:"));
        assert_eq!(save("remember for this task that the file is report.txt").as_deref(), Some("[task] the file is report.txt"));
        // FUNC-006: letters whose lower case has another length move no cut.
        assert_eq!(save("REMEMBER for this tas\u{212A} İİ İstanbul").as_deref(), Some("[task] İİ İstanbul"));
        assert_eq!(kept("Run İİ Trip ẞ with my secret", None), "run İİ Trip ẞ with your text");
        // Questions and reminders are for the AI.
        assert_eq!(memory("remember what I said about the dog?"), None);
        assert_eq!(memory("remember to call mum at five"), None);
        assert_eq!(memory("do you remember my dog"), None);
        assert_eq!(memory("remember"), None);
        assert_eq!(memory("What do you remember?"), Some(Mem::List));
        assert_eq!(memory("Forget that."), Some(Mem::ForgetLast));
        assert_eq!(scope("[project] the repo is on D:"), ("this project", "the repo is on D:"));
        assert_eq!(scope("[task] x"), ("this task", "x"));
        assert_eq!(scope("I like short replies"), ("you", "I like short replies"));
    }

    /// Review 8b: every quick parser over random mixed-script text never panics.
    #[test]
    fn random_unicode_never_panics() {
        const BITS: [&str; 24] = [
            "run ",
            "do ",
            "replay ",
            " with ",
            "remember",
            " for this task",
            ": ",
            "that ",
            "save ",
            "routine called ",
            "İ",
            "ß",
            "保存",
            "সং",
            "ح",
            "💾",
            "\"",
            "\u{201c}",
            ";",
            " again",
            "what did i do",
            " today",
            "?",
            "Bench Note",
        ];
        let names = vec!["Bench Note".to_string(), "İstanbul".to_string(), "保存".to_string()];
        let mut x: u64 = 0x2545_f491_4f6c_dd1d;
        for _ in 0..50_000 {
            let mut t = String::new();
            for _ in 0..1 + (x >> 40) % 8 {
                x ^= x << 13;
                x ^= x >> 7;
                x ^= x << 17;
                t.push_str(BITS[(x % BITS.len() as u64) as usize]);
            }
            let _ = (busy(&t), recap(&t, &[], 0, 0), routine_named(&t, &names), kept(&t, Some(&names)), kept(&t, None));
            let _ = (unmatched(&t, None), save_named(&t), memory(&t), scope(&t));
        }
    }
}
