//! Every step is written to disk BEFORE it happens (plan, section 2; C2, C3, A8, B3).
//!
//! One file per task, one JSON line per event. If the PC stops between "begin" and "end",
//! the step is unknown until someone checks. Typed text is never stored, only its length
//! and fingerprint.

use crate::result::{Finished, Outcome, Proof, StepResult, outcome};
use crate::step::{Action, Expect, Seen, Step};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::fs::{File, OpenOptions};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

/// Enough to recognise a text again without keeping it.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Mark {
    pub characters: usize,
    pub sha256: String,
}
impl Mark {
    /// Line ends and a leading BOM do not count, exactly like the live check.
    pub fn of(text: &str) -> Self {
        let text = &text.trim_start_matches('\u{feff}').replace("\r\n", "\n").replace('\r', "\n");
        let sha256 = Sha256::digest(text.as_bytes()).iter().map(|b| format!("{b:02x}")).collect();
        Self { characters: text.chars().count(), sha256 }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
enum Check {
    File { path: PathBuf, mark: Mark },
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Begun {
    /// The logical step. A retry keeps its number.
    #[serde(default)]
    logical: u32,
    what: String,
    window: String,
    program: String,
    check: Check,
    needs: Proof,
}

impl Begun {
    /// What the file keeps: the kind of step and the program's file name. Titles, addresses, commands and control
    /// names stay in memory for the receipt (review 8b, ranked #11). A file check keeps its path: a crash needs it.
    fn on_disk(&self, step: &Step) -> Begun {
        let kind = format!("{:?}", step.action);
        let kind = &kind[..kind.find(|c: char| !c.is_alphanumeric()).unwrap_or(kind.len())];
        let program = Path::new(&self.program).file_name().map_or(String::new(), |f| f.to_string_lossy().into());
        Begun { what: format!("A {kind} step"), window: String::new(), program, ..self.clone() }
    }
}

#[derive(Debug, Serialize, Deserialize)]
enum Line {
    Task {
        name: String,
        planned: usize,
    },
    Begin {
        n: u32,
        at: u64,
        step: Begun,
    },
    End {
        n: u32,
        at: u64,
        result: StepResult,
    },
    /// A step that never ran: refused, expired, stopped or impossible. One line, so a crash
    /// can never turn it into "done".
    Skip {
        n: u32,
        at: u64,
        step: Begun,
        result: StepResult,
    },
    /// How many logical steps the final plan had.
    Plan {
        planned: usize,
    },
    /// How step `n` acted: "background" (UI Automation, no focus or pointer) or "foreground: <why>" (real input).
    /// `kept`: the window in front and the pointer were the same after it as before.
    Way {
        n: u32,
        way: String,
        kept: bool,
    },
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

fn describe(step: &Step, seen: &Seen) -> String {
    let on = if seen.name.is_empty() { "an unnamed control" } else { &seen.name };
    match &step.action {
        Action::Press => format!("Pressed \"{on}\""),
        Action::Select => format!("Selected \"{on}\""),
        Action::SetText(t) => format!("Wrote {} characters in \"{on}\"", t.chars().count()),
        Action::SetSwitch(v) => format!("Turned \"{on}\" {}", if *v { "on" } else { "off" }),
        Action::Scroll { down } => format!("Scrolled {}", if *down { "down" } else { "up" }),
        Action::Keys(k) => format!("Pressed the keys {k}"),
        Action::OpenApp { path, .. } => format!("Opened {}", path.display()),
        Action::OpenLink { url, .. } => format!("Opened {url}"),
        Action::RunCommand { command, folder, .. } => format!("Ran `{command}` in {}", folder.display()),
        Action::Click { at, .. } => format!("Clicked \"{on}\" at {}, {}", at[0], at[1]),
        Action::Hover { at } => format!("Pointed at \"{on}\" at {}, {}", at[0], at[1]),
        Action::Drag { from, to } => format!("Dragged from {}, {} to {}, {}", from[0], from[1], to[0], to[1]),
        Action::HoldKeys { keys, ms } => format!("Held the keys {keys} for {ms} ms"),
        Action::HoldButton { at, button, ms } => format!("Held the {button:?} button at {}, {} for {ms} ms", at[0], at[1]),
        Action::Type(t) => format!("Typed {} characters in \"{on}\"", t.chars().count()),
        Action::Wheel { clicks, .. } => format!("Turned the wheel {clicks}"),
        Action::Window(w) => format!("{w:?} the window"),
        Action::Append(t) => format!("Added {} characters at the end of \"{on}\"", t.chars().count()),
        Action::Rename { from, to } => format!("Renamed {from} to {to}"),
        Action::File(op) => format!("Hands did: {}", op.said()),
    }
}

struct Entry {
    began: u64,
    ended: Option<u64>,
    step: Begun,
    result: Option<StepResult>,
}

pub struct Journal {
    file: File,
    name: String,
    planned: usize,
    steps: Vec<Entry>,
    broken: Option<String>,
}

impl Journal {
    /// `id` becomes the file name, so only simple characters are allowed.
    pub fn create(folder: &Path, id: &str, name: &str, planned: usize) -> io::Result<Self> {
        if id.is_empty() || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "task id may only use letters, digits and -"));
        }
        std::fs::create_dir_all(folder)?;
        let file = OpenOptions::new().read(true).write(true).create_new(true).open(folder.join(format!("{id}.jsonl")))?;
        file.try_lock()?;
        let mut j = Self { file, name: name.into(), planned, steps: vec![], broken: None };
        j.write(&Line::Task { name: name.into(), planned })?;
        Ok(j)
    }

    fn next_logical(&self) -> u32 {
        self.steps.last().map_or(1, |e| e.step.logical + 1)
    }
    fn begun(logical: u32, step: &Step, seen: &Seen, needs: Proof) -> Begun {
        let check = match &step.expect {
            Expect::FileIs { path, text } => Check::File { path: path.clone(), mark: Mark::of(text) },
            _ => Check::Other,
        };
        Begun {
            logical,
            what: describe(step, seen),
            window: seen.window_title.clone(),
            program: seen.program.clone(),
            check,
            needs,
        }
    }

    /// Must succeed before the action is sent. If it fails, do not act. Each call is a new logical step.
    pub fn begin(&mut self, step: &Step, seen: &Seen, needs: Proof) -> io::Result<u32> {
        self.begin_n(self.next_logical(), step, seen, needs)
    }

    /// Like `begin`, for logical step `logical`.
    pub fn begin_n(&mut self, logical: u32, step: &Step, seen: &Seen, needs: Proof) -> io::Result<u32> {
        self.usable()?;
        let begun = Self::begun(logical, step, seen, needs);
        let (n, at) = (self.steps.len() as u32, now());
        self.write(&Line::Begin { n, at, step: begun.on_disk(step) })?;
        self.steps.push(Entry { began: at, ended: None, step: begun, result: None });
        Ok(n)
    }

    /// A step that never ran, written as one line.
    pub fn skip(&mut self, logical: u32, step: &Step, seen: &Seen, needs: Proof, result: StepResult) -> io::Result<()> {
        self.usable()?;
        let (n, at, begun) = (self.steps.len() as u32, now(), Self::begun(logical, step, seen, needs));
        self.write(&Line::Skip { n, at, step: begun.on_disk(step), result: result.clone() })?;
        self.steps.push(Entry { began: at, ended: Some(at), step: begun, result: Some(result) });
        Ok(())
    }

    /// The final plan's number of logical steps, given when the task ends.
    pub fn set_planned(&mut self, planned: usize) -> io::Result<()> {
        self.usable()?;
        self.write(&Line::Plan { planned })?;
        self.planned = planned;
        Ok(())
    }

    /// Which way step `n` acted, and whether the front window and pointer stayed as they were.
    pub fn way(&mut self, n: u32, way: &str, kept: bool) -> io::Result<()> {
        self.usable()?;
        self.write(&Line::Way { n, way: way.into(), kept })
    }

    /// After one failed write the file can no longer be trusted, so nothing more may be done.
    pub fn broken(&self) -> Option<&str> {
        self.broken.as_deref()
    }
    fn usable(&self) -> io::Result<()> {
        match &self.broken {
            Some(why) => Err(io::Error::other(format!("the journal could not be written earlier: {why}"))),
            None => Ok(()),
        }
    }

    /// Disk first, then memory: a result the disk does not hold is never shown (review 2).
    pub fn end(&mut self, n: u32, result: StepResult) -> io::Result<()> {
        if self.steps.get(n as usize).is_none_or(|e| e.result.is_some()) {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "this step is not open"));
        }
        self.write_end(n, result)
    }

    /// A later look at the real result may settle an unknown or weakly proven step, only with
    /// the proof its rule needs (A15, review 2).
    pub fn settle(&mut self, n: u32, proof: Proof) -> io::Result<()> {
        let open = self.steps.get(n as usize).is_some_and(|e| match &e.result {
            Some(StepResult::Unknown(_)) => true,
            Some(StepResult::Seen(p)) => *p < e.step.needs,
            _ => false,
        });
        if !open || proof < self.steps[n as usize].step.needs {
            return Err(io::Error::new(io::ErrorKind::InvalidInput, "only an unproven step can be settled, with enough proof"));
        }
        self.write_end(n, StepResult::Seen(proof))
    }
    fn write_end(&mut self, n: u32, result: StepResult) -> io::Result<()> {
        let at = now();
        self.usable()?;
        self.write(&Line::End { n, at, result: result.clone() })?;
        let e = &mut self.steps[n as usize];
        (e.ended, e.result) = (Some(at), Some(result));
        Ok(())
    }

    fn write(&mut self, line: &Line) -> io::Result<()> {
        let mut bytes = serde_json::to_vec(line)?;
        bytes.push(b'\n');
        let written = self.file.write_all(&bytes).and_then(|_| self.file.sync_data());
        if let Err(e) = &written {
            self.broken = Some(e.to_string());
        }
        written
    }

    /// Opens a task after a crash. Fails if the task is still running somewhere.
    pub fn recover(path: &Path) -> io::Result<Self> {
        let bad = |m: &str| io::Error::new(io::ErrorKind::InvalidData, m);
        let mut file = OpenOptions::new().read(true).write(true).open(path)?;
        file.try_lock()?;
        let mut bytes = vec![];
        file.read_to_end(&mut bytes)?;

        let (mut head, mut steps, mut good_end, mut start) = (None, Vec::<Entry>::new(), 0, 0);
        for end in bytes.iter().enumerate().filter(|(_, b)| **b == b'\n').map(|(i, _)| i + 1) {
            let line: Line = serde_json::from_slice(&bytes[start..end]).map_err(|_| bad("the journal is damaged"))?;
            match line {
                Line::Task { name, planned } if head.is_none() => head = Some((name, planned)),
                Line::Begin { n, at, step } => {
                    if n as usize != steps.len() {
                        return Err(bad("the journal has a missing step"));
                    }
                    steps.push(Entry { began: at, ended: None, step, result: None });
                }
                Line::End { n, at, result } => {
                    let e = steps.get_mut(n as usize).ok_or_else(|| bad("the journal ends a step that never began"))?;
                    (e.ended, e.result) = (Some(at), Some(result));
                }
                Line::Skip { n, at, step, result } => {
                    if n as usize != steps.len() {
                        return Err(bad("the journal has a missing step"));
                    }
                    steps.push(Entry { began: at, ended: Some(at), step, result: Some(result) });
                }
                Line::Plan { planned } => {
                    if let Some(h) = head.as_mut() {
                        h.1 = planned;
                    }
                }
                Line::Way { .. } => {}
                Line::Task { .. } => return Err(bad("the journal holds two tasks")),
            }
            good_end = end;
            start = end;
        }
        // Whatever follows the last full line was cut off while being written.
        file.set_len(good_end as u64)?;
        file.seek(SeekFrom::End(0))?;
        let (name, planned) = head.ok_or_else(|| bad("the journal has no task"))?;
        let mut j = Self { file, name, planned, steps, broken: None };
        for n in 0..j.steps.len() {
            if j.steps[n].result.is_none() {
                let result = look(&j.steps[n].step.check);
                j.end(n as u32, result)?;
            }
        }
        Ok(j)
    }

    pub fn outcome(&self) -> Outcome {
        let finished: Vec<_> = self
            .steps
            .iter()
            .map(|e| Finished {
                n: e.step.logical,
                needs: e.step.needs,
                result: e.result.clone().unwrap_or_else(|| StepResult::Unknown("still running".into())),
            })
            .collect();
        match outcome(&finished, self.planned) {
            Outcome::Done if self.broken.is_some() => Outcome::Unknown,
            o => o,
        }
    }

    /// The receipt a person can read.
    pub fn receipt(&self) -> String {
        // A step only sent, or only opened by Windows, was never looked at: name it.
        let unchecked: Vec<_> = self
            .steps
            .iter()
            .filter(|e| matches!(e.result, Some(StepResult::Seen(Proof::Sent | Proof::Opened))))
            .map(|e| e.step.what.as_str())
            .collect();
        let done = match unchecked.is_empty() {
            true => "Done, and checked".to_string(),
            false => format!("Done. Not checked: {}", unchecked.join("; ")),
        };
        let outcome = match self.outcome() {
            Outcome::Done => done.as_str(),
            Outcome::PartlyDone => "Partly done",
            Outcome::Stopped => "Stopped",
            Outcome::Failed => "Failed",
            Outcome::Expired => "Expired: nobody answered",
            Outcome::Unknown => "Unknown: please check the result yourself",
        };
        let mut out = format!("{}\n{outcome}\n\n", self.name);
        for (i, e) in self.steps.iter().enumerate() {
            let result = match &e.result {
                Some(StepResult::Seen(Proof::Sent)) => "sent, not checked".into(),
                Some(StepResult::Seen(Proof::Opened)) => "Windows opened it, not checked".into(),
                Some(StepResult::Seen(Proof::ScreenChanged)) => "the screen changed as expected".into(),
                Some(StepResult::Seen(Proof::ResultChecked)) => "the result was read back and is right".into(),
                Some(StepResult::Seen(Proof::ConfirmedByService)) => "confirmed by the service".into(),
                Some(StepResult::DidNotHappen(why)) => format!("did not happen: {why}"),
                Some(StepResult::Unknown(why)) => format!("unknown: {why}"),
                Some(StepResult::Refused(why)) => format!("refused: {why}"),
                Some(StepResult::Expired) => "nobody answered, so it was not done".into(),
                Some(StepResult::Stopped) => "stopped before it was sent".into(),
                None => "still running".into(),
            };
            let time = e.ended.map_or(String::new(), |t| format!(", {} ms", t.saturating_sub(e.began)));
            out += &format!("{}. {} in \"{}\": {result}{time}\n", i + 1, e.step.what, e.step.window);
        }
        out
    }
}

/// After a crash: look at the real result first (A15). Only a file can be checked without the app.
fn look(check: &Check) -> StepResult {
    if let Check::File { path, mark } = check
        && let Ok(text) = std::fs::read_to_string(path)
        && Mark::of(&text) == *mark
    {
        return StepResult::Seen(Proof::ResultChecked);
    }
    StepResult::Unknown("it was cut off before the result could be checked".into())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::{seen, step};
    use crate::step::Kind;

    struct Dir(PathBuf);
    impl Dir {
        fn new(name: &str) -> Self {
            let p = std::env::temp_dir().join(format!("sc-test-{name}-{}", std::process::id()));
            let _ = std::fs::remove_dir_all(&p);
            std::fs::create_dir_all(&p).unwrap();
            Self(p)
        }
    }
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }
    const OK: StepResult = StepResult::Seen(Proof::ResultChecked);

    fn begin(j: &mut Journal) -> u32 {
        let s = step(Action::SetText("my secret text".into()));
        j.begin(&s, &seen(Kind::Edit, "Body"), Proof::ResultChecked).unwrap()
    }

    /// Review 8b, ranked #11: the file on disk keeps no window title, address, command or control name; the
    /// receipt in memory still names them.
    #[test]
    fn the_journal_on_disk_keeps_no_private_details() {
        let d = Dir::new("private");
        let mut j = Journal::create(&d.0, "t", "A task request", 3).unwrap();
        let mut s = seen(Kind::Button, "Pay Jane Doe");
        s.window_title = "Statement 4471 - Bank".into();
        let link = Action::OpenLink { url: "https://bank.example/?acct=4471".into(), by_person: false };
        let cmd = Action::RunCommand {
            command: "del secret.txt".into(),
            folder: "C:/Users/me/Private".into(),
            by_person: false,
            cmd: false,
            timeout_s: 0,
        };
        for a in [Action::Press, link, cmd] {
            let n = j.begin(&step(a), &s, Proof::ScreenChanged).unwrap();
            j.end(n, OK).unwrap();
        }
        assert!(j.receipt().contains("Pay Jane Doe") && j.receipt().contains("Statement 4471"));
        drop(j);
        let disk = std::fs::read_to_string(d.0.join("t.jsonl")).unwrap();
        for private in ["4471", "Jane", "bank.example", "secret", "Private", "Statement"] {
            assert!(!disk.contains(private), "{private}: {disk}");
        }
        assert_eq!(Journal::recover(&d.0.join("t.jsonl")).unwrap().outcome(), Outcome::Done);
    }

    /// Phase 0, test 9: cut the file at every single byte.
    #[test]
    fn a_cut_anywhere_is_never_done() {
        let d = Dir::new("cut");
        let mut j = Journal::create(&d.0, "t", "Two steps", 2).unwrap();
        for _ in 0..2 {
            let n = begin(&mut j);
            j.end(n, OK).unwrap();
        }
        assert_eq!(j.outcome(), Outcome::Done);
        drop(j);
        let all = std::fs::read(d.0.join("t.jsonl")).unwrap();
        let cut = d.0.join("cut.jsonl");
        for len in 0..all.len() {
            std::fs::write(&cut, &all[..len]).unwrap();
            let begun = all[..len].split(|b| *b == b'\n').filter(|l| l.starts_with(b"{\"Begin\"") && l.ends_with(b"}}")).count();
            let Ok(j) = Journal::recover(&cut) else {
                assert_eq!(begun, 0, "lost a started step at {len}");
                continue;
            };
            assert_ne!(j.outcome(), Outcome::Done, "cut at {len} was called done");
            let (ends, lines) = (all[..len].windows(6).filter(|w| w == b"{\"End\"").count(), all[..len].ends_with(b"\n"));
            if lines && begun > ends {
                assert_eq!(j.outcome(), Outcome::Unknown, "cut at {len}");
            }
            let first = j.receipt();
            drop(j);
            assert_eq!(Journal::recover(&cut).unwrap().receipt(), first, "recovering twice must not change it");
        }
        std::fs::write(&cut, &all).unwrap();
        assert_eq!(Journal::recover(&cut).unwrap().outcome(), Outcome::Done);
    }

    /// Review 4: a refusal is one line, so a crash and a matching file never make it "done".
    /// Recovery compares like the live check: line ends and a BOM do not count.
    #[test]
    fn a_refusal_stays_a_refusal_and_recovery_normalizes() {
        let d = Dir::new("skip");
        let target = d.0.join("note.txt");
        let s = Step { action: Action::Press, expect: Expect::FileIs { path: target.clone(), text: "a\nb".into() } };
        std::fs::write(&target, "\u{feff}a\r\nb").unwrap();
        let mut j = Journal::create(&d.0, "r", "Refused", 1).unwrap();
        j.skip(1, &s, &seen(Kind::Button, "Send"), Proof::ResultChecked, StepResult::Refused("no".into())).unwrap();
        drop(j);
        assert_eq!(Journal::recover(&d.0.join("r.jsonl")).unwrap().outcome(), Outcome::Failed);
        let mut j = Journal::create(&d.0, "b", "Begun", 1).unwrap();
        j.begin(&s, &seen(Kind::Button, "Save"), Proof::ResultChecked).unwrap();
        drop(j);
        assert_eq!(Journal::recover(&d.0.join("b.jsonl")).unwrap().outcome(), Outcome::Done);
    }

    /// Review 2: after one failed write nothing more is written, and it can never end as done.
    #[test]
    fn a_broken_journal_refuses_everything_after() {
        let d = Dir::new("broken");
        let mut j = Journal::create(&d.0, "t", "T", 1).unwrap();
        let n = begin(&mut j);
        j.broken = Some("disk full".into());
        assert!(j.end(n, OK).is_err());
        assert_ne!(j.outcome(), Outcome::Done, "the disk does not hold this result");
        assert!(j.set_planned(1).is_err(), "a plan that was not written is passed on");
        j.steps[0].result = Some(OK);
        assert_ne!(j.outcome(), Outcome::Done, "a broken journal is never done");
        let s = step(Action::SetText("x".into()));
        assert!(j.begin(&s, &seen(Kind::Edit, "Body"), Proof::ResultChecked).is_err());
        assert!(j.skip(2, &s, &seen(Kind::Edit, "Body"), Proof::Sent, StepResult::Stopped).is_err());
    }

    /// Review 2: weak proof is settled only by the proof its rule needs, on disk too.
    #[test]
    fn weak_proof_settles_only_with_enough_proof() {
        let d = Dir::new("weak");
        let mut j = Journal::create(&d.0, "w", "Weak", 1).unwrap();
        let n = begin(&mut j);
        j.end(n, StepResult::Seen(Proof::ScreenChanged)).unwrap();
        assert_eq!(j.outcome(), Outcome::Unknown);
        assert!(j.settle(n, Proof::ScreenChanged).is_err(), "the same weak sign is not enough");
        j.settle(n, Proof::ResultChecked).unwrap();
        assert_eq!(j.outcome(), Outcome::Done);
        assert!(j.settle(n, Proof::ResultChecked).is_err(), "a proven step is settled once");
        drop(j);
        assert_eq!(Journal::recover(&d.0.join("w.jsonl")).unwrap().outcome(), Outcome::Done, "upgraded on disk");
    }

    /// A15: the saved file itself settles it.
    #[test]
    fn after_a_crash_the_real_file_decides() {
        let d = Dir::new("file");
        let target = d.0.join("note.txt");
        let s = Step { action: Action::Press, expect: Expect::FileIs { path: target.clone(), text: "hello".into() } };
        for (id, content, want) in
            [("a", Some("hello"), Outcome::Done), ("b", Some("other"), Outcome::Unknown), ("c", None, Outcome::Unknown)]
        {
            let _ = std::fs::remove_file(&target);
            let mut j = Journal::create(&d.0, id, "Save", 1).unwrap();
            j.begin(&s, &seen(Kind::Button, "Save"), Proof::ResultChecked).unwrap();
            drop(j);
            if let Some(c) = content {
                std::fs::write(&target, c).unwrap();
            }
            assert_eq!(Journal::recover(&d.0.join(format!("{id}.jsonl"))).unwrap().outcome(), want, "{id}");
        }
    }

    #[test]
    fn typed_text_is_not_stored() {
        let d = Dir::new("secret");
        let mut j = Journal::create(&d.0, "t", "Write", 1).unwrap();
        let n = begin(&mut j);
        j.end(n, OK).unwrap();
        assert!(j.receipt().contains("Wrote 14 characters in \"Body\""));
        drop(j);
        assert!(!std::fs::read_to_string(d.0.join("t.jsonl")).unwrap().contains("secret"));
    }

    #[test]
    fn a_step_only_sent_is_named_and_not_called_checked() {
        let d = Dir::new("sent");
        let mut j = Journal::create(&d.0, "t", "Two", 2).unwrap();
        let n = begin(&mut j);
        j.end(n, OK).unwrap();
        let press = step(Action::Press);
        let n = j.begin(&press, &seen(Kind::Button, "OK"), Proof::Sent).unwrap();
        j.end(n, StepResult::Seen(Proof::Sent)).unwrap();
        assert_eq!(j.outcome(), Outcome::Done);
        let r = j.receipt();
        assert!(!r.contains("checked\n") && r.contains("Done. Not checked: Pressed"), "{r}");
    }

    #[test]
    fn a_running_task_cannot_be_taken_over_and_ids_stay_inside() {
        let d = Dir::new("lock");
        let _j = Journal::create(&d.0, "t", "Busy", 1).unwrap();
        assert!(Journal::recover(&d.0.join("t.jsonl")).is_err());
        assert!(Journal::create(&d.0, "t", "Again", 1).is_err());
        assert!(Journal::create(&d.0, "..\\x", "Escape", 1).is_err());
    }

    #[test]
    fn damage_is_reported_and_a_step_ends_once() {
        let d = Dir::new("damage");
        let mut j = Journal::create(&d.0, "t", "T", 2).unwrap();
        let (a, b) = (begin(&mut j), begin(&mut j));
        j.end(a, OK).unwrap();
        assert!(j.end(a, OK).is_err());
        j.end(b, OK).unwrap();
        drop(j);
        let p = d.0.join("t.jsonl");
        let text = std::fs::read_to_string(&p).unwrap();
        let mut lines: Vec<_> = text.lines().collect();
        lines.remove(1);
        std::fs::write(&p, lines.join("\n") + "\n").unwrap();
        assert!(Journal::recover(&p).is_err());
    }

    /// Run with: .\dev.ps1 test --release -- --ignored --nocapture
    #[test]
    #[ignore = "speed measurement"]
    fn speed() {
        let d = Dir::new("speed");
        let mut j = Journal::create(&d.0, "t", "Speed", 300).unwrap();
        let mut t: Vec<u128> = (0..300)
            .map(|_| {
                let s = std::time::Instant::now();
                let n = begin(&mut j);
                let took = s.elapsed().as_micros();
                j.end(n, OK).unwrap();
                took
            })
            .collect();
        t.sort();
        println!("write to disk before acting: middle {} us, slow 5% {} us, worst {} us", t[150], t[285], t[299]);
    }
}
