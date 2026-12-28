//! Approvals (plan, section 8; B8, C6). A yes belongs to one exact step on one exact control.

use crate::rules::{Access, Rule, Trust, access, private_window, rule_asked};
use crate::step::{Action, FileOp, Seen, Step};
use std::collections::HashSet;
use std::time::{Duration, Instant};

/// What the approval window shows. Built by Hands from the real step, never from AI text.
#[derive(Debug, Clone, PartialEq)]
pub struct Question {
    pub id: u64,
    pub title: String,
    pub details: Vec<(&'static str, String)>,
    pub why: String,
    step: Step,
    seen: Seen,
    /// What else the window showed: its text fields and file names. A yes needs them unchanged.
    context: Option<Vec<(&'static str, String)>>,
    scope: Option<String>,
    expires: Instant,
}

#[derive(Debug, PartialEq)]
pub enum Gate {
    Go,
    Ask(Box<Question>),
    Refused(&'static str),
}

/// The approvals of one task. A new task starts with none.
#[derive(Default)]
pub struct Approvals {
    last_id: u64,
    open: Option<Question>,
    /// A single-use yes for one exact step.
    exact: Option<Question>,
    scopes: HashSet<String>,
    /// The person's `control.trust` setting.
    pub trust: Trust,
    /// The person's folder settings (`rules::folder_rules`), for file steps.
    pub folders: Vec<(String, Access)>,
    /// Windows the person asked for, the task's own (r26b): a terminal among them takes keys (`rules::asked_terminal`).
    pub asked_windows: Vec<u64>,
    /// The person's own words for this task (r26a): what they named exactly does not ask.
    pub asked: crate::rules::Asked,
}

pub const ANSWER_TIME: Duration = Duration::from_secs(60);

impl Approvals {
    /// Ask this again right before acting, with a fresh look at the control.
    pub fn check(&mut self, step: &Step, seen: &Seen, now: Instant) -> Gate {
        self.check_in(step, seen, None, now)
    }

    /// Like `check`, with what the window shows around a serious step (review 3).
    /// `Some(empty)` means: nothing readable, and the question says so.
    pub fn check_in(&mut self, step: &Step, seen: &Seen, context: Option<&[(&'static str, String)]>, now: Instant) -> Gate {
        let rule = match self.folder_rule(step, seen).unwrap_or_else(|| rule_asked(step, seen, self.trust, &self.asked)) {
            Rule::Never { why } if why == crate::rules::TERMINAL_ONLY && self.asked_windows.contains(&seen.window) => {
                crate::rules::trusted(step, seen, self.trust, crate::rules::asked_terminal(step, seen))
            }
            r => r,
        };
        let (scope, why) = match rule {
            Rule::Free => return Gate::Go,
            Rule::Never { why } => return Gate::Refused(why),
            Rule::AskOnce { scope } if self.scopes.contains(&scope) => return Gate::Go,
            Rule::AskOnce { scope } => {
                let why = format!("One yes covers this task: {scope}");
                (Some(scope), why)
            }
            Rule::AlwaysAsk { why } => (None, why.to_string()),
        };
        // `take` makes the yes single-use, even when it does not match.
        if let Some(yes) = self.exact.take()
            && yes.step == *step
            && yes.seen == *seen
            && yes.context.as_deref() == context
            && now < yes.expires
        {
            return Gate::Go;
        }
        self.last_id += 1;
        let (title, mut details) = describe(step, seen);
        match context {
            Some([]) => details.push(("In this window", "nothing I can read".into())),
            Some(c) => details.extend(c.iter().map(|(label, v)| (*label, short(v)))),
            None => {}
        }
        // Review 3, point 3: no readable recipient in mail or chat, or nothing readable at all.
        if let Some(c) = context {
            let has = |l: &str| c.iter().any(|(label, v)| *label == l && !v.trim().is_empty());
            if !has("To") && (!has("Text") || private_window(&seen.program, &seen.window_title)) {
                details.insert(0, ("Warning", "I cannot see who this goes to".into()));
            }
        }
        let q = Question {
            id: self.last_id,
            title,
            details,
            why,
            step: step.clone(),
            seen: seen.clone(),
            context: context.map(<[_]>::to_vec),
            scope,
            expires: now + ANSWER_TIME,
        };
        self.open = Some(q.clone());
        Gate::Ask(Box::new(q))
    }

    /// A file step in a folder the person set: Never is refused, Always is free and Ask asks once per folder and
    /// task, unless `trust` is "Ask every time". Deleting and what the general rules always ask about still ask.
    fn folder_rule(&self, step: &Step, seen: &Seen) -> Option<Rule> {
        let Action::File(op) = &step.action else { return None };
        let set: Vec<_> = op.paths().iter().map(|p| access(p, &self.folders)).collect();
        // The first path is what the step changes and the last where it lands: a Never folder at or inside either
        // would go along with it or be made again (review 10, section 1).
        let paths = op.paths();
        let carried =
            [paths.first(), paths.last()].into_iter().flatten().find_map(|p| crate::rules::never_under(p, &self.folders));
        if carried.is_some() || set.iter().flatten().any(|(_, a)| *a == Access::Never) {
            return Some(Rule::Never { why: "you set this folder to Never in Settings, Privacy" });
        }
        // Full access: no folder question either; a delete still goes to the Recycle Bin (r25a).
        if self.trust == Trust::Full {
            return Some(rule_asked(step, seen, self.trust, &self.asked));
        }
        // "Ask every time" is the person's strictest word: no folder setting loosens it (review 9, #5).
        if self.trust == Trust::Always {
            return Some(match rule_asked(step, seen, self.trust, &self.asked) {
                r @ Rule::Never { .. } => r,
                _ => Rule::AlwaysAsk { why: "you asked me to ask before every change" },
            });
        }
        let risky = match op {
            FileOp::Recycle { .. } => true,
            FileOp::Rename { to, .. } => crate::rules::runnable(to),
            _ => false,
        };
        if !risky && set.iter().all(|s| matches!(s, Some((_, Access::Always)))) {
            return Some(Rule::Free);
        }
        let general = rule_asked(step, seen, self.trust, &self.asked);
        let mut ask: Vec<&str> = set.iter().flatten().filter(|(_, a)| *a == Access::Ask).map(|(n, _)| n.as_str()).collect();
        ask.dedup();
        // Every place is a folder the person set: their Ask replaces "outside your user folders".
        let all_set = !risky && set.iter().all(Option::is_some);
        Some(match general {
            Rule::Never { .. } => general,
            Rule::AlwaysAsk { .. } if !all_set => general,
            // A file the person named exactly is theirs: no folder question (refusal audit, row 26).
            r if self.asked.names_step(step, seen) => r,
            _ if !ask.is_empty() => Rule::AskOnce { scope: format!("change files in {}", ask.join(" and ")) },
            r => r,
        })
    }

    /// Returns false when the question is old or no longer open. Silence is never a yes.
    pub fn answer(&mut self, id: u64, yes: bool, now: Instant) -> bool {
        let Some(q) = self.open.take_if(|q| q.id == id) else { return false };
        if !yes || now >= q.expires {
            return false;
        }
        match q.scope.clone() {
            Some(scope) => {
                self.scopes.insert(scope);
            }
            None => self.exact = Some(q),
        }
        true
    }

    /// Focus moved away, a monitor was unplugged, or the person stopped: unused answers die.
    pub fn cancel(&mut self) {
        self.open = None;
        self.exact = None;
    }
}

/// A question made by App about something outside the desktop (`Cmd::Confirm`). Answered like any
/// other, but it can never be used as a yes for a step.
pub fn confirm(title: &str, detail: &str) -> (String, Vec<(&'static str, String)>) {
    (visible(title), vec![("Details", visible(detail))])
}

/// Long texts are cut, with their full length, so the window stays readable.
fn short(v: &str) -> String {
    let n = v.chars().count();
    let v = visible(v);
    if n <= 120 { v } else { format!("{}... ({n} characters)", v.chars().take(120).collect::<String>()) }
}

/// Shows hidden characters, so a question cannot be disguised.
pub fn visible(s: &str) -> String {
    s.chars()
        .map(|c| match c {
            '\n' | '\t' => c.to_string(),
            c if c.is_control() || matches!(c as u32, 0xAD | 0x200B..=0x200F | 0x202A..=0x202E | 0x2060..=0x2069 | 0xFEFF) => {
                format!("[U+{:04X}]", c as u32)
            }
            c => c.to_string(),
        })
        .collect()
}

fn describe(step: &Step, seen: &Seen) -> (String, Vec<(&'static str, String)>) {
    let on = visible(&seen.name);
    let mut d = vec![];
    let title = match &step.action {
        Action::Press | Action::Select => format!("Press \"{on}\"?"),
        Action::SetSwitch(v) => format!("Turn \"{on}\" {}?", if *v { "on" } else { "off" }),
        Action::SetText(t) => {
            d.push(("Text", visible(t)));
            d.push(("Length", format!("{} characters", t.chars().count())));
            format!("Replace the text in \"{on}\"?")
        }
        Action::Append(t) => {
            d.push(("Text", visible(t)));
            d.push(("Length", format!("{} characters", t.chars().count())));
            format!("Add this text at the end of \"{on}\"?")
        }
        Action::Rename { from, to } => {
            d.push(("Folder", visible(&seen.window_title)));
            format!("Rename \"{}\" to \"{}\"?", visible(from), visible(to))
        }
        Action::File(op) => {
            d.push(("Paths", op.paths().iter().map(|p| visible(&p.to_string_lossy())).collect::<Vec<_>>().join("\n")));
            let said = visible(&op.said());
            format!("{}{}?", said[..1].to_uppercase(), &said[1..])
        }
        Action::Scroll { .. } => "Scroll?".into(),
        Action::Keys(k) => format!("Press the keys {}?", visible(k)),
        Action::OpenApp { path, .. } => {
            d.push(("Program", visible(&path.to_string_lossy())));
            "Open this program?".into()
        }
        Action::OpenLink { url, .. } => {
            d.push(("Address", visible(url)));
            "Open this web address?".into()
        }
        Action::RunCommand { command, folder, cmd, timeout_s, .. } => {
            d.push(("Command", visible(command)));
            d.push(("Folder", visible(&folder.to_string_lossy())));
            d.push(("In", if *cmd { "cmd" } else { "PowerShell" }.into()));
            d.push(("Time limit", format!("{} s", if *timeout_s == 0 { 60 } else { (*timeout_s).min(3600) })));
            return ("Run this command?".into(), d);
        }
        Action::Type(t) => {
            d.push(("Text", visible(t)));
            d.push(("Length", format!("{} characters", t.chars().count())));
            format!("Type this text into \"{on}\"?")
        }
        Action::Click { at, button, times } => {
            d.push(("Point", format!("{}, {} on the screen", at[0], at[1])));
            if *button != crate::protocol::Button::Left || *times != 1 {
                d.push(("Button", format!("{button:?}, {times} times").to_lowercase()));
            }
            if on.is_empty() { "Click a spot without a name?".into() } else { format!("Click \"{on}\"?") }
        }
        Action::Hover { at } => {
            d.push(("Point", format!("{}, {} on the screen", at[0], at[1])));
            format!("Point at \"{on}\"?")
        }
        Action::Drag { from, to } => {
            d.push(("From", format!("{}, {} on the screen", from[0], from[1])));
            d.push(("To", format!("{}, {} on the screen", to[0], to[1])));
            format!("Drag \"{on}\"?")
        }
        Action::Wheel { .. } => "Scroll?".into(),
        Action::HoldKeys { keys, ms } => format!("Hold the keys {} for {:.1} s?", visible(keys), *ms as f64 / 1000.0),
        Action::HoldButton { at, button, ms } => {
            d.push(("Point", format!("{}, {} on the screen", at[0], at[1])));
            format!("Hold the {} button on \"{on}\" for {:.1} s?", format!("{button:?}").to_lowercase(), *ms as f64 / 1000.0)
        }
        Action::Window(w) => {
            format!("{} \"{}\"?", format!("{w:?}").replace("Front", "Bring to the front"), visible(&seen.window_title))
        }
    };
    if !matches!(step.action, Action::OpenApp { .. } | Action::OpenLink { .. }) {
        d.push(("Window", visible(&seen.window_title)));
        d.push(("Program", seen.program.clone()));
    }
    (title, d)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::{seen, step};
    use crate::step::{FileOp, Kind};

    /// Idea 5: Never is refused, Ask asks once per folder and task, Always never asks except to delete.
    #[test]
    fn folder_settings_never_ask_always() {
        use crate::rules::{Access, folder_rules};
        use std::path::PathBuf;
        let home = PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let (docs, pics, work) = (home.join("Documents"), home.join("Pictures"), PathBuf::from(r"D:\Work"));
        let rename = |d: &PathBuf, n: &str| step(Action::File(FileOp::Rename { path: d.join(n), to: format!("new {n}") }));
        let w = seen(Kind::Other, "");
        let rules = folder_rules(&[r"D:\Work".into()], &["Pictures".into()], &["Documents".into()]);
        assert_eq!(crate::rules::access(&docs.join("a\\b.txt"), &rules), Some(("Documents".into(), Access::Never)));
        let t = Instant::now();
        let mut a = Approvals { folders: rules, ..Default::default() };
        assert!(matches!(a.check(&rename(&docs, "a.txt"), &w, t), Gate::Refused(_)), "Never is refused");
        let into_docs = step(Action::File(FileOp::Move { path: pics.join("p.png"), into: docs.clone(), replace: false }));
        assert!(matches!(a.check(&into_docs, &w, t), Gate::Refused(_)), "Never also as the place to go");
        assert_eq!(a.check(&rename(&pics, "p.png"), &w, t), Gate::Go, "Always does not ask");
        let bin = step(Action::File(FileOp::Recycle { path: pics.join("p.png"), permanent: false }));
        assert!(matches!(a.check(&bin, &w, t), Gate::Ask(_)), "deleting still asks in an Always folder");
        for task in 0..2 {
            let mut a = Approvals { folders: a.folders.clone(), ..Default::default() };
            let q = ask(&mut a, &rename(&work, "w.txt"), &w, t);
            assert!(q.why.contains(r"D:\Work"), "{}", q.why);
            assert!(a.answer(q.id, true, t));
            assert_eq!(a.check(&rename(&work, "x.txt"), &w, t), Gate::Go, "task {task}: one yes for the folder");
            let q = ask(&mut a, &rename(&home.join("Music"), "m.mp3"), &w, t);
            assert!(q.why.contains("Music"), "a known folder not set is Ask, also when trust is Serious");
        }
    }

    /// Review 9, #2: a Never folder inside an Always one stays protected when its parent is renamed, moved,
    /// copied or put in the Recycle Bin.
    #[test]
    fn a_never_child_stays_protected_when_its_parent_moves() {
        use crate::rules::folder_rules;
        let (w, t) = (seen(Kind::Other, ""), Instant::now());
        let rules = folder_rules(&[], &[r"D:\Work".into()], &[r"D:\Work\Secret".into()]);
        let mut a = Approvals { folders: rules, ..Default::default() };
        let work = std::path::PathBuf::from(r"D:\Work");
        for op in [
            FileOp::Rename { path: work.clone(), to: "Old".into() },
            FileOp::Move { path: work.clone(), into: r"E:\Out".into(), replace: false },
            FileOp::Copy { path: work.clone(), into: r"E:\Out".into(), replace: false },
            FileOp::Recycle { path: work.clone(), permanent: false },
        ] {
            assert!(matches!(a.check(&step(Action::File(op.clone())), &w, t), Gate::Refused(_)), "{op:?}");
        }
        let fine = step(Action::File(FileOp::Rename { path: work.join("a.txt"), to: "b.txt".into() }));
        assert_eq!(a.check(&fine, &w, t), Gate::Go, "a file beside the Never folder is still Always");
        // Review 10, section 1: a step that makes the Never folder, or its parent, again touches it too.
        let out = std::path::PathBuf::from(r"E:\Out");
        for op in [
            FileOp::Move { path: out.join("Secret"), into: work.clone(), replace: false },
            FileOp::Copy { path: out.join("Secret"), into: work.clone(), replace: false },
            FileOp::Move { path: out.join("Work"), into: r"D:\".into(), replace: false },
            FileOp::Copy { path: out.join("Work"), into: r"D:\".into(), replace: false },
            FileOp::Rename { path: r"D:\Other".into(), to: "Work".into() },
            FileOp::Rename { path: work.join("Old"), to: "Secret".into() },
            FileOp::NewFolder { path: work.join("Secret") },
            FileOp::NewFolder { path: work.clone() },
        ] {
            assert!(matches!(a.check(&step(Action::File(op.clone())), &w, t), Gate::Refused(_)), "{op:?}");
        }
    }

    /// Review 9, #5: "Ask every time" asks before every file change, whatever a folder says.
    #[test]
    fn ask_every_time_wins_over_folder_settings() {
        use crate::rules::folder_rules;
        let (w, t) = (seen(Kind::Other, ""), Instant::now());
        let home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let rules = folder_rules(&[], &["Pictures".into()], &[]);
        let mut a = Approvals { folders: rules, trust: Trust::Always, ..Default::default() };
        let pics = step(Action::File(FileOp::Rename { path: home.join("Pictures\\p.png"), to: "q.png".into() }));
        assert!(matches!(a.check(&pics, &w, t), Gate::Ask(_)), "an Always folder still asks");
        let docs = |n: &str| step(Action::File(FileOp::Rename { path: home.join("Documents").join(n), to: "z.txt".into() }));
        let q = ask(&mut a, &docs("a.txt"), &w, t);
        assert!(q.scope.is_none(), "no yes for the whole folder: {q:?}");
        assert!(a.answer(q.id, true, t));
        assert!(matches!(a.check(&docs("b.txt"), &w, t), Gate::Ask(_)), "the second change asks again");
    }

    /// Audit row 2 (r26b): keys in a terminal the person asked for (on the task's list) ask once; elsewhere refused;
    /// Full access asks nothing.
    #[test]
    fn a_terminal_the_person_asked_for_takes_keys() {
        let t = Instant::now();
        let mut term = seen(Kind::Document, "");
        (term.program, term.window) = (r"c:\windows\system32\cmd.exe".into(), 77);
        let enter = step(Action::Keys("enter".into()));
        let mut a = Approvals::default();
        assert!(matches!(a.check(&enter, &term, t), Gate::Refused(_)), "not asked for");
        a.asked_windows = vec![77];
        assert_eq!(a.check(&enter, &term, t), Gate::Go, "a key: one yes per task, none in Standard");
        let dir = step(Action::Type("dir".into()));
        let Gate::Ask(q) = a.check(&dir, &term, t) else { panic!("a typed command shows and asks") };
        assert!(a.answer(q.id, true, t));
        assert_eq!(a.check(&dir, &term, t), Gate::Go);
        assert!(matches!(a.check(&dir, &term, t), Gate::Ask(_)), "each command asks again");
        let full = &mut Approvals { trust: Trust::Full, asked_windows: vec![77], ..Default::default() };
        assert_eq!(full.check(&step(Action::Type("dir".into())), &term, t), Gate::Go);
    }

    /// r25a: Full access asks nothing, not for Submit nor a delete to the Recycle Bin; what is refused stays refused.
    #[test]
    fn full_access_asks_nothing_and_refuses_what_is_refused() {
        use crate::rules::folder_rules;
        let t = Instant::now();
        let home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let mut a = Approvals {
            folders: folder_rules(&[], &[], &[home.join("Secret").to_string_lossy().into()]),
            trust: Trust::Full,
            ..Default::default()
        };
        assert_eq!(a.check(&step(Action::Press), &seen(Kind::Button, "Submit"), t), Gate::Go);
        let recycle = |p: std::path::PathBuf| step(Action::File(FileOp::Recycle { path: p, permanent: false }));
        assert_eq!(a.check(&recycle(home.join("Documents\\a.txt")), &seen(Kind::Other, ""), t), Gate::Go);
        assert!(matches!(a.check(&recycle(home.join("Secret\\a.txt")), &seen(Kind::Other, ""), t), Gate::Refused(_)));
        let mut admin = seen(Kind::Button, "OK");
        admin.administrator = true;
        assert!(matches!(a.check(&step(Action::Press), &admin, t), Gate::Refused(_)), "administrator windows");
    }

    /// Refusal audit, row 26 (r26a): a file the person named goes to the Recycle Bin without a question; one they did
    /// not name still asks.
    #[test]
    fn a_named_file_is_recycled_without_a_question() {
        use crate::rules::{Asked, folder_rules};
        let t = Instant::now();
        let home = std::path::PathBuf::from(std::env::var("USERPROFILE").unwrap());
        let mut a =
            Approvals { folders: folder_rules(&[], &[], &[]), asked: Asked("delete report.txt".into()), ..Default::default() };
        let recycle = |n: &str| step(Action::File(FileOp::Recycle { path: home.join("Documents").join(n), permanent: false }));
        assert_eq!(a.check(&recycle("report.txt"), &seen(Kind::Other, ""), t), Gate::Go);
        ask(&mut a, &recycle("budget.txt"), &seen(Kind::Other, ""), t);
    }

    fn ask(a: &mut Approvals, s: &Step, w: &Seen, t: Instant) -> Question {
        match a.check(s, w, t) {
            Gate::Ask(q) => *q,
            other => panic!("expected a question, got {other:?}"),
        }
    }

    #[test]
    fn an_exact_yes_works_once() {
        let (mut a, t) = (Approvals::default(), Instant::now());
        let (s, w) = (step(Action::Press), seen(Kind::Button, "Send"));
        let q = ask(&mut a, &s, &w, t);
        assert!(a.answer(q.id, true, t));
        assert_eq!(a.check(&s, &w, t), Gate::Go);
        ask(&mut a, &s, &w, t);
    }

    /// SC01 and B8: anything different needs a new yes, and the old one is gone.
    #[test]
    fn a_yes_never_moves_to_another_window_control_or_text() {
        let w = seen(Kind::Button, "Send");
        let changed = [
            Seen { window: 2, ..w.clone() },
            Seen { window_title: "Other chat".into(), ..w.clone() },
            Seen { runtime_id: vec![9], ..w.clone() },
            Seen { process: 8, ..w.clone() },
        ];
        for other in changed {
            let (mut a, t, s) = (Approvals::default(), Instant::now(), step(Action::Press));
            let q = ask(&mut a, &s, &w, t);
            assert!(a.answer(q.id, true, t));
            ask(&mut a, &s, &other, t);
            ask(&mut a, &s, &w, t);
        }
        let run = |c: &str| {
            step(Action::RunCommand { command: c.into(), folder: "C:/".into(), by_person: true, cmd: false, timeout_s: 0 })
        };
        let (mut a, t) = (Approvals::default(), Instant::now());
        let q = ask(&mut a, &run("dir"), &w, t);
        // Review of r26b: the question says which shell and how long it may run.
        assert!(q.details.contains(&("In", "PowerShell".into())) && q.details.contains(&("Time limit", "60 s".into())), "{q:?}");
        assert!(a.answer(q.id, true, t));
        ask(&mut a, &run("del *"), &w, t);
    }

    /// SC08: silence, lateness and old questions are all "no".
    #[test]
    fn silence_is_no() {
        let (mut a, t) = (Approvals::default(), Instant::now());
        let (s, w) = (step(Action::Press), seen(Kind::Button, "Send"));
        let q = ask(&mut a, &s, &w, t);
        assert!(!a.answer(q.id, true, t + ANSWER_TIME));
        let old = ask(&mut a, &s, &w, t);
        let new = ask(&mut a, &s, &w, t);
        assert!(!a.answer(old.id, true, t), "an old question was answered");
        assert!(a.answer(new.id, true, t));
        // A yes that was not used in time also expires.
        assert!(matches!(a.check(&s, &w, t + ANSWER_TIME), Gate::Ask(_)));
        let q = ask(&mut a, &s, &w, t);
        assert!(a.answer(q.id, true, t));
        a.cancel();
        assert!(matches!(a.check(&s, &w, t), Gate::Ask(_)));
    }

    #[test]
    fn one_yes_covers_edits_in_that_program_but_not_sending() {
        let (mut a, t) = (Approvals { trust: Trust::EachApp, ..Default::default() }, Instant::now());
        let edit = |x: &str| step(Action::SetText(x.into()));
        let w = seen(Kind::Edit, "Body");
        let q = ask(&mut a, &edit("one"), &w, t);
        assert!(a.answer(q.id, true, t));
        assert_eq!(a.check(&edit("two"), &w, t), Gate::Go);
        ask(&mut a, &edit("two"), &Seen { process: 99, ..w.clone() }, t);
        ask(&mut a, &step(Action::Press), &seen(Kind::Button, "Send"), t);
    }

    #[test]
    fn one_yes_covers_many_clicks_on_a_canvas_but_not_another_window() {
        let (mut a, t) = (Approvals { trust: Trust::EachApp, ..Default::default() }, Instant::now());
        let click = |x| step(Action::Click { at: [x, 10], button: crate::protocol::Button::Left, times: 1 });
        let w = seen(Kind::Other, "");
        let q = ask(&mut a, &click(1), &w, t);
        assert!(a.answer(q.id, true, t));
        for x in 2..50 {
            assert_eq!(a.check(&click(x), &w, t), Gate::Go);
        }
        ask(&mut a, &click(1), &Seen { window: 2, ..w }, t);
    }

    /// Review 3: a yes for Send covers exactly what the window showed.
    #[test]
    fn a_send_yes_needs_the_same_draft() {
        let (mut a, t) = (Approvals::default(), Instant::now());
        let (s, w) = (step(Action::Press), seen(Kind::Button, "Send"));
        let draft = [("Text", "To: sam@example.com".to_string()), ("File", "report.pdf".to_string())];
        let Gate::Ask(q) = a.check_in(&s, &w, Some(&draft), t) else { panic!() };
        assert!(q.details.iter().any(|d| d.1.contains("sam@example.com")));
        assert!(a.answer(q.id, true, t));
        let changed = [("Text", "To: eve@example.com".to_string()), ("File", "report.pdf".to_string())];
        assert!(matches!(a.check_in(&s, &w, Some(&changed), t), Gate::Ask(_)), "a changed recipient kept the yes");
        let Gate::Ask(q) = a.check_in(&s, &w, Some(&[]), t) else { panic!() };
        assert!(q.details.iter().any(|d| d.1 == "nothing I can read"));
        assert_eq!(q.details[0].0, "Warning", "nothing readable: say so first");
        // Review 3, point 3: a readable recipient takes the warning away; text alone does not in mail.
        let warned = |a: &mut Approvals, c: &[(&'static str, String)], w: &Seen| {
            let Gate::Ask(q) = a.check_in(&s, w, Some(c), t) else { panic!() };
            q.details.iter().any(|d| d.0 == "Warning")
        };
        assert!(!warned(&mut a, &[("To", "sam@example.com".into())], &w));
        assert!(!warned(&mut a, &[("Text", "Name: Sam".into())], &w), "a form with text");
        let mail = Seen { program: r"c:\x\outlook.exe".into(), ..w.clone() };
        assert!(warned(&mut a, &[("Text", "Hi Sam".into())], &mail));
        assert!(warned(&mut a, &[("To", " ".into()), ("Text", "Hi".into())], &mail), "an empty To field");
        assert!(short(&"x".repeat(500)).ends_with("(500 characters)"));
    }

    /// The trust setting changes only what would ask once; serious steps ask in every level.
    #[test]
    fn trust_frees_only_what_would_ask_once() {
        let t = Instant::now();
        let edit = step(Action::SetText("hi".into()));
        let w = seen(Kind::Edit, "Body");
        let at = |trust| Approvals { trust, ..Default::default() };
        assert_eq!(at(Trust::Serious).check(&edit, &w, t), Gate::Go);
        // Each app: one yes, then free. Always: every time.
        let mut a = at(Trust::EachApp);
        let q = ask(&mut a, &edit, &w, t);
        assert!(a.answer(q.id, true, t));
        assert_eq!(a.check(&edit, &w, t), Gate::Go);
        let mut a = at(Trust::Always);
        let q = ask(&mut a, &edit, &w, t);
        assert!(a.answer(q.id, true, t));
        assert_eq!(a.check(&edit, &w, t), Gate::Go, "the exact yes works once");
        ask(&mut a, &edit, &w, t);
        for trust in [Trust::Serious, Trust::EachApp, Trust::Always] {
            ask(&mut at(trust), &step(Action::Press), &seen(Kind::Button, "Send"), t);
        }
    }

    #[test]
    fn questions_show_everything_including_hidden_characters() {
        let (mut a, t) = (Approvals::default(), Instant::now());
        let s = step(Action::RunCommand {
            command: "dir\u{202e} & del x".into(),
            folder: "C:/work".into(),
            by_person: true,
            cmd: false,
            timeout_s: 0,
        });
        let q = ask(&mut a, &s, &seen(Kind::Other, ""), t);
        assert_eq!(q.details[0].1, "dir[U+202E] & del x");
        assert_eq!(q.details[1].1, "C:/work");
    }
}
