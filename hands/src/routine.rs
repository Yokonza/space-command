//! Routines: a proven task, saved and replayed without AI (plan, layer 2 of speed; B2, C9).
//!
//! Replaying uses the same `Task::step` as everything else, so every rule, question, journal
//! line and check still applies. If anything looks different, it stops.

use crate::act::{Ask, Did, NOT_SAVED, Task, say};
use crate::reader::{Place, ReadError, Where};
use sc_core::result::{Outcome, SENT_ONLY, StepResult};
use sc_core::rules::{Rule, rule};
use sc_core::step::{Action, Expect, Seen, Step};
use serde::{Deserialize, Serialize};
use std::io;
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
struct Saved {
    place: Where,
    /// What the control and its window looked like. Anything else means: stop.
    program: String,
    window_class: String,
    automation_id: String,
    /// Texts are blank here. `texts` says which value fills each one, in order.
    step: Step,
    texts: Vec<usize>,
    /// A password box: its text is never kept, not even by an edit.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    password: bool,
    /// A mail, chat or money window, by its program or title when it was saved; the title itself is not kept.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    private: bool,
}

/// A routine's text as the Work page shows and edits it. `value: None`: asked each time it runs.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Field {
    pub name: String,
    pub value: Option<String>,
}

/// For "Try it": what a step does, in which program, and the control it acts on, if it has one.
pub struct Aim {
    pub line: String,
    pub program: String,
    pub control: Option<(sc_core::step::Kind, String)>,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Routine {
    pub name: String,
    /// `None` means the person gives this text each time.
    pub values: Vec<Option<String>>,
    /// The person's name for each value, when the routine was shown (`crate::teach`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub fields: Vec<String>,
    steps: Vec<Saved>,
}

/// Every text in a step that could hold something private.
fn texts(step: &mut Step) -> Vec<&mut String> {
    let mut all = vec![];
    if let Action::SetText(t) | Action::Type(t) | Action::Append(t) = &mut step.action {
        all.push(t);
    }
    if let Expect::TextIs(t) | Expect::FileIs { text: t, .. } | Expect::Shows { text: t, .. } = &mut step.expect {
        all.push(t);
    }
    all
}

impl Routine {
    /// The file format. Raise it when an older version would read a new file wrongly.
    const V: u64 = 1;

    pub fn to_file(&self) -> Result<Vec<u8>, String> {
        let mut v = serde_json::to_value(self).map_err(|e| e.to_string())?;
        v["v"] = Self::V.into();
        serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())
    }

    /// Files from before 0.0.4 have no number and are read as they are.
    pub fn from_file(bytes: &[u8]) -> Result<Self, &'static str> {
        const DAMAGED: &str = "this routine file is damaged";
        let v: serde_json::Value = serde_json::from_slice(bytes).map_err(|_| DAMAGED)?;
        if v["v"].as_u64().is_some_and(|n| n > Self::V) {
            return Err("a newer Space Command saved this routine; update Space Command first");
        }
        serde_json::from_value(v).map_err(|_| DAMAGED)
    }

    /// Only a proven task can become a routine. Typed text is kept only when the person says so.
    pub fn save(name: &str, task: &Task, keep_texts: bool) -> Result<Self, &'static str> {
        if task.outcome() != Outcome::Done {
            return Err("only a proven task can become a routine");
        }
        if task.did().is_empty() {
            return Err("this task has no steps that can be saved");
        }
        let did = task.did().iter().map(|Did { place, seen, step }| (place, seen, step));
        Ok(Self::from_steps(name, did, |_| keep_texts))
    }

    /// Steps as they were done or shown. A text written and then checked in one step is one value; the same
    /// sample in two steps is two fields (review 9, #13). `keep(i)`: value `i` is saved.
    pub(crate) fn from_steps<'a>(
        name: &str,
        did: impl Iterator<Item = (&'a Where, &'a sc_core::step::Seen, &'a Step)>,
        keep: impl Fn(usize) -> bool,
    ) -> Self {
        let (mut values, mut written): (Vec<String>, Vec<&Where>) = (vec![], vec![]);
        let mut steps = vec![];
        for (place, seen, step) in did {
            let mut step = step.clone();
            // A step that writes no text only checks one: an earlier text it equals is the same field (review 9c, #8).
            let writes = matches!(step.action, Action::SetText(_) | Action::Type(_) | Action::Append(_));
            let (mut used, start) = (vec![], if writes { values.len() } else { 0 });
            for text in texts(&mut step) {
                let text = std::mem::take(text);
                // Of equal samples, the one written where this step reads, else the latest (review 10, #9).
                let same = (start..values.len()).rev().filter(|&i| values[i] == text).min_by_key(|&i| written[i] != place);
                used.push(same.unwrap_or_else(|| {
                    values.push(text);
                    written.push(place);
                    values.len() - 1
                }));
            }
            steps.push(Saved {
                place: place.clone(),
                program: seen.program.clone(),
                window_class: seen.window_class.clone(),
                automation_id: seen.automation_id.clone(),
                step,
                texts: used,
                password: seen.password,
                private: sc_core::rules::private_window(&seen.program, &seen.window_title),
            });
        }
        let values = values.into_iter().enumerate().map(|(i, v)| keep(i).then_some(v)).collect();
        Self { name: name.into(), values, fields: vec![], steps }
    }

    pub fn len(&self) -> usize {
        self.steps.len()
    }
    pub fn is_empty(&self) -> bool {
        self.steps.is_empty()
    }

    /// Each text's name, as given when it was shown, else "Text 1", "Text 2".
    pub fn field_list(&self) -> Vec<Field> {
        let name = |i: usize| self.fields.get(i).cloned().unwrap_or_else(|| format!("Text {}", i + 1));
        self.values.iter().enumerate().map(|(i, v)| Field { name: name(i), value: v.clone() }).collect()
    }

    /// One plain line per step. A text shows as its field's name in brackets, never as what it holds.
    pub fn lines(&self) -> Vec<String> {
        let names = self.field_list();
        self.steps
            .iter()
            .map(|s| {
                let on = match &s.place {
                    Where::Control(p) if !p.name.is_empty() => format!("\"{}\"", p.name),
                    Where::Control(_) => "an unnamed control".into(),
                    Where::Point(p) => format!("the point {}, {}", p[0], p[1]),
                    Where::Focus => "the box in use".into(),
                    Where::Window => "the window".into(),
                };
                let name = |i: Option<&usize>| i.and_then(|i| names.get(*i)).map(|f| format!("[{}]", f.name));
                let writes = matches!(s.step.action, Action::SetText(_) | Action::Type(_) | Action::Append(_));
                let text = name(s.texts.first().filter(|_| writes)).unwrap_or("a text".into());
                // A checked text that is not the written one shows too, so the editor shows its field.
                let check = name(s.texts.last().filter(|&i| !writes || s.texts.first() != Some(i)))
                    .map_or(String::new(), |f| format!(" and check {f}"));
                let line = match &s.step.action {
                    Action::SetText(_) | Action::Type(_) => format!("Write {text} in {on}"),
                    Action::Append(_) => format!("Add {text} at the end of {on}"),
                    Action::SetSwitch(v) => format!("Turn {on} {}", if *v { "on" } else { "off" }),
                    Action::Select => format!("Choose {on}"),
                    Action::Keys(k) => format!("Press the keys {k}"),
                    Action::Scroll { down } => format!("Scroll {} in {on}", if *down { "down" } else { "up" }),
                    Action::Window(w) => format!("{w:?} the window"),
                    Action::File(op) => format!("On disk: {}", op.said()),
                    Action::OpenApp { path, .. } => format!("Open {}", path.display()),
                    Action::OpenLink { url, .. } => format!("Open {url}"),
                    _ => format!("Press {on}"),
                };
                line + &check
            })
            .collect()
    }

    /// Each step's line, program and control, for "Try it".
    pub fn aims(&self) -> Vec<Aim> {
        self.lines()
            .into_iter()
            .zip(&self.steps)
            .map(|(line, s)| Aim {
                line,
                program: s.program.clone(),
                control: match &s.place {
                    Where::Control(p) if !matches!(s.step.action, Action::File(_)) => Some((p.kind, p.name.clone())),
                    _ => None,
                },
            })
            .collect()
    }

    /// The Work page's edit. `order`: the steps kept, as old positions, in their new order. `fields`: each old
    /// field's new name and value, or `None` to remove it. A field a kept step uses must stay; a field no kept
    /// step uses is dropped, so no step ever points at a missing field. Private texts are never kept. `title`: the
    /// routine's window title, for routines saved before each step kept its own privacy.
    pub fn edit(&self, order: &[usize], fields: &[Option<Field>], title: &str) -> Result<Routine, String> {
        let mut used = vec![false; self.steps.len()];
        if order.is_empty() || order.iter().any(|&i| i >= used.len() || std::mem::replace(&mut used[i], true)) {
            return Err("a routine needs at least one step, each step once".into());
        }
        if fields.len() != self.values.len() {
            return Err("the fields do not match this routine".into());
        }
        let (mut values, mut names, mut steps) = (vec![], vec![], vec![]);
        let (mut new_at, mut old_of): (Vec<Option<usize>>, Vec<usize>) = (vec![None; fields.len()], vec![]);
        for (n, &old) in order.iter().enumerate() {
            let mut s = self.steps[old].clone();
            for i in s.texts.iter_mut() {
                let gone = || format!("Step {} uses the field {}. Remove that step first.", n + 1, self.field_list()[*i].name);
                let f = fields.get(*i).ok_or("this routine file is damaged")?.as_ref().ok_or_else(gone)?;
                if new_at[*i].is_none() {
                    new_at[*i] = Some(values.len());
                    old_of.push(*i);
                    values.push(f.value.clone());
                    names.push(f.name.trim().to_string());
                }
                *i = new_at[*i].unwrap_or_default();
            }
            steps.push(s);
        }
        check_names(&names)?;
        // A newly kept text never goes where private text is typed: a password box, mail, chat, a bank.
        for s in steps.iter().filter(|s| s.password || s.private || sc_core::rules::private_window(&s.program, title)) {
            if s.texts.iter().any(|&i| values[i].is_some() && values[i] != self.values[old_of[i]]) {
                return Err("This step types into a private place, so its text is asked each time and never kept.".into());
            }
        }
        Ok(Routine { name: self.name.clone(), values, fields: names, steps })
    }

    /// Gets ready to replay. `given` fills the values that were not saved, each by its field's name
    /// ("City: Dhaka", review 9, #13), or all unnamed, one per field in the order recorded.
    pub fn replay(&self, given: &[&str]) -> Result<Replay, &'static str> {
        let names = self.field_list();
        let asked: Vec<usize> = (0..self.values.len()).filter(|&i| self.values[i].is_none()).collect();
        let named = |g: &str| -> Option<(usize, String)> {
            asked.iter().find_map(|&i| {
                let n = names[i].name.as_str();
                let rest = g.get(..n.len()).filter(|p| p.eq_ignore_ascii_case(n)).and(g.get(n.len()..))?;
                Some((i, rest.trim_start().strip_prefix(':')?.trim().to_string()))
            })
        };
        let mut values = self.values.clone();
        // No text named: they fill the fields by place, in the order recorded, only when the counts match (review 10).
        if given.iter().all(|g| named(g).is_none()) {
            if given.len() != asked.len() {
                return Err("give one text for each field, in order, or each with its field's name, like \"City: Dhaka\"");
            }
            for (&i, g) in asked.iter().zip(given) {
                values[i] = Some(g.trim().to_string());
            }
        } else {
            for g in given {
                let Some((i, text)) = named(g) else {
                    return Err("each text needs its field's name, like \"City: Dhaka\"");
                };
                if values[i].replace(text).is_some() {
                    return Err("a field was given twice, or it is saved and never asked");
                }
            }
        }
        let values: Vec<String> = values.into_iter().collect::<Option<_>>().ok_or("a text is missing")?;
        let mut steps = self.steps.clone();
        for s in &mut steps {
            let places = texts(&mut s.step);
            if places.len() != s.texts.len() {
                return Err("this routine file is damaged");
            }
            for (text, i) in places.into_iter().zip(&s.texts) {
                *text = values.get(*i).ok_or("this routine file is damaged")?.clone();
            }
        }
        static RUNS: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);
        Ok(Replay { steps, first: 0, next: 0, id: RUNS.fetch_add(1, std::sync::atomic::Ordering::SeqCst), base: None })
    }
}

/// Each field has its own short name, never one another field has in any case (review 9c, #11).
pub fn check_names(names: &[String]) -> Result<(), String> {
    for (i, n) in names.iter().map(|n| n.trim()).enumerate() {
        // A colon ends a name when a run is given "City: Dhaka", so no name holds one (review 10, #10).
        if n.is_empty() || n.len() > 40 || n.contains(':') || names[..i].iter().any(|m| m.trim().eq_ignore_ascii_case(n)) {
            return Err(format!("Give each field its own short name, without a colon (\"{n}\")."));
        }
    }
    Ok(())
}

/// H9: where the control of step `at` is now, when it was moved or renamed. Only when exactly one control fits by its
/// name or by its id, the step has a result that can be checked, and it is not a serious one.
fn healed(steps: &[Saved], at: usize, now: &[&Seen]) -> Option<Place> {
    let s = &steps[at];
    let Where::Control(old) = &s.place else { return None };
    let id = Some(s.automation_id.as_str()).filter(|i| !i.is_empty()).unwrap_or(&old.automation_id);
    // An id with letters and digits ("input-17") is often counted out anew by a web page, so it names nothing.
    let lasting = !id.is_empty() && (id.chars().all(|c| c.is_ascii_digit()) || !id.contains(|c: char| c.is_ascii_digit()));
    let named = !old.name.trim().is_empty();
    let mut fits = now.iter().filter(|c| {
        (&c.program, &c.window_class, c.kind) == (&s.program, &s.window_class, old.kind)
            && (named && c.name.trim() == old.name.trim() || lasting && c.automation_id == id)
    });
    let (Some(new), None) = (fits.next(), fits.next()) else { return None };
    // Another step's own control is that one, not this one renamed.
    let taken = |o: &Saved| matches!(&o.place, Where::Control(p) if p.kind == new.kind && p.name.trim() == new.name.trim());
    let serious = |name: &str| matches!(rule(&s.step, &Seen { name: name.into(), ..(*new).clone() }), Rule::AlwaysAsk { .. });
    let ok = s.step.expect != Expect::Nothing
        && new.password == s.password
        && (new.name.trim() == old.name.trim() || !steps.iter().any(taken))
        && !serious(&old.name)
        && !serious(&new.name);
    ok.then(|| Place { kind: new.kind, name: new.name.clone(), automation_id: new.automation_id.clone(), row: None })
}

/// One run of a routine. It can stop in the middle and go on later without repeating a step.
pub struct Replay {
    steps: Vec<Saved>,
    /// Where this run began (from 0): the steps before it were done by a run Hands no longer knows.
    first: usize,
    next: usize,
    /// This run. A step left unknown is settled only by the same run at the same position.
    id: u64,
    /// Position `i` is logical step `base + i - first + 1`, so two identical steps in a row both run.
    base: Option<u32>,
}

#[derive(Debug, PartialEq)]
pub enum Run {
    /// Every step went through. One that showed no sign of it is unproven in the task's outcome.
    Finished,
    /// Stopped before this step (counted from 0) was proven.
    Halted { step: usize, why: StepResult },
}

impl Replay {
    /// The same run, begun at `step` (from 1).
    pub fn beginning_at(mut self, step: u32) -> Result<Self, &'static str> {
        let first = (step as usize).checked_sub(1).filter(|i| *i == 0 || *i < self.steps.len());
        self.first = first.ok_or("this routine has no step with that number")?;
        self.next = self.first;
        Ok(self)
    }

    /// The program the next step must be done in.
    pub fn next_program(&self) -> Option<&str> {
        self.steps.get(self.next).map(|s| s.program.as_str())
    }

    /// Runs until the end or the first surprise. Call it again to go on from the same step.
    pub fn run(&mut self, task: &mut Task, window: u64, ask: Ask) -> io::Result<Run> {
        if matches!(task.waiting(), Some(Some((id, at))) if id == self.id && at < self.next) {
            // An earlier key or press that showed no sign: the person saw where it stopped and went on.
            if !task.look_again()? {
                task.went_on();
            }
        }
        // A step that was unknown may have worked after all. Look, never repeat.
        if let Some(tag) = task.waiting() {
            // Only this run's unknown step at this position may be settled here (review 2).
            if tag != Some((self.id, self.next)) {
                let why = StepResult::Unknown("an earlier step of this task is still unknown".into());
                return Ok(Run::Halted { step: self.next, why });
            }
            if !task.look_again()? {
                let why = StepResult::Unknown("I still cannot tell whether this step worked".into());
                return Ok(Run::Halted { step: self.next, why });
            }
            self.next += 1;
        }
        let base = *self.base.get_or_insert_with(|| task.last_number());
        while let Some(s) = self.steps.get(self.next) {
            let same = |seen: &sc_core::step::Seen| {
                seen.program == s.program && seen.window_class == s.window_class && seen.automation_id == s.automation_id
            };
            task.tag = Some((self.id, self.next));
            let n = base + (self.next - self.first) as u32 + 1;
            // File steps are done by Hands on disk, with their own rules and proof, not on a control.
            let r = match &s.step.action {
                Action::File(op) => task.file(n, op.clone(), window, ask),
                _ => {
                    let r = task.step_if(Some(n), window, &s.place, &s.step, ask, &same)?;
                    // Both words mean that nothing was done yet.
                    let gone = matches!(&r, StepResult::DidNotHappen(w) if *w == NOT_SAVED || *w == say(&ReadError::NotFound));
                    let all = gone.then(|| task.controls(window)).flatten().unwrap_or_default();
                    match healed(&self.steps, self.next, &all.iter().map(|c| &c.seen).collect::<Vec<_>>()) {
                        Some(p) => {
                            let same = |c: &Seen| {
                                (&c.program, &c.window_class, &c.automation_id) == (&s.program, &s.window_class, &p.automation_id)
                            };
                            task.step_if(Some(n), window, &Where::Control(p.clone()), &s.step, ask, &same)
                        }
                        None => Ok(r),
                    }
                }
            };
            task.tag = None;
            match r? {
                StepResult::Seen(_) => self.next += 1,
                // H7: a key or press that promised nothing went through. As with the AI's own steps, look for a
                // moment what it did and go on; a serious step after it still waits.
                StepResult::Unknown(why) if why.starts_with(SENT_ONLY) && s.step.expect == Expect::Nothing => {
                    let until = Instant::now() + Duration::from_millis(600);
                    while !task.look_again()? && Instant::now() < until {
                        std::thread::sleep(Duration::from_millis(100));
                    }
                    self.next += 1;
                }
                why => return Ok(Run::Halted { step: self.next, why }),
            }
        }
        Ok(Run::Finished)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use sc_core::step::{Kind, Seen};

    /// A file of a newer version asks for the update; one from before the number still runs.
    #[test]
    fn a_routine_file_says_which_version_wrote_it() {
        let r = three("notepad.exe", false);
        let mut v: serde_json::Value = serde_json::from_slice(&r.to_file().unwrap()).unwrap();
        assert_eq!(v["v"], 1);
        let read = |v: &serde_json::Value| Routine::from_file(v.to_string().as_bytes());
        assert_eq!(read(&v).unwrap(), r);
        v.as_object_mut().unwrap().remove("v");
        assert_eq!(read(&v).unwrap(), r);
        v["steps"] = serde_json::json!([{"a step": "of tomorrow"}]);
        assert!(read(&v).unwrap_err().contains("damaged"));
        v["v"] = 2.into();
        assert!(read(&v).unwrap_err().contains("newer"));
    }

    /// A5: a run can begin at any step the routine has, and says that step's number in the whole routine.
    #[test]
    fn a_run_begins_at_a_step_the_routine_has() {
        let at = |step| three("notepad.exe", false).replay(&["b"]).unwrap().beginning_at(step);
        assert_eq!((at(1).unwrap().next, at(3).unwrap().next), (0, 2));
        assert!(at(0).is_err() && at(4).is_err());
    }

    /// H9: which changes a routine finds its control through, and which stop it.
    #[test]
    fn a_moved_or_renamed_control_is_found_only_when_nothing_is_in_doubt() {
        let one = |kind, name: &str, id: &str| Seen { automation_id: id.into(), ..seen("form.exe", kind, name, false) };
        let write = Step { action: Action::SetText("x".into()), expect: Expect::TextIs("x".into()) };
        let press = |expect| Step { action: Action::Press, expect };
        let shows = || Expect::Shows { control: "Status".into(), text: "ok".into() };
        let routine = |did: &[(&Seen, &Step)]| {
            let did: Vec<_> =
                did.iter().map(|(s, st)| (Where::Control(Place::named(s.kind, &s.name)), (*s).clone(), (*st).clone())).collect();
            Routine::from_steps("r", did.iter().map(|(w, s, st)| (w, s, st)), |_| true).steps
        };
        let found = |old: &Seen, step: &Step, now: &[&Seen]| healed(&routine(&[(old, step)]), 0, now).map(|p| p.name);
        let (city, zip) = (one(Kind::Edit, "City", "txtCity"), one(Kind::Edit, "Zip", "txtZip"));
        let some = |n: &str| Some(n.to_string());

        assert_eq!(found(&city, &write, &[&zip, &one(Kind::Edit, "Town", "txtCity")]), some("Town"), "renamed");
        assert_eq!(found(&city, &write, &[&zip, &one(Kind::Edit, "City", "txtPlace")]), some("City"), "a new id");
        let win32 = one(Kind::Button, "Save note", "202");
        assert_eq!(found(&win32, &press(shows()), &[&one(Kind::Button, "Save draft", "202")]), some("Save draft"));

        assert_eq!(found(&city, &write, &[&zip]), None, "gone");
        assert_eq!(found(&city, &write, &[&one(Kind::Edit, "City", "a"), &one(Kind::Edit, "City", "b")]), None, "two by name");
        let (by_id, by_name) = (one(Kind::Edit, "Town", "txtCity"), one(Kind::Edit, "City", "txtPlace"));
        assert_eq!(found(&city, &write, &[&by_id, &by_name]), None, "one by name, one by id");
        assert_eq!(found(&city, &write, &[&one(Kind::Button, "Town", "txtCity")]), None, "another kind");
        assert_eq!(
            found(&city, &write, &[&Seen { password: true, ..one(Kind::Edit, "Town", "txtCity") }]),
            None,
            "a password box"
        );
        assert_eq!(found(&city, &write, &[&Seen { window_class: "Other".into(), ..by_id.clone() }]), None, "another window");
        // A web page that counts its ids anew gives City's old one to Zip.
        let counted = one(Kind::Edit, "City", "input-3");
        assert_eq!(found(&counted, &write, &[&one(Kind::Edit, "Zip", "input-3"), &one(Kind::Edit, "Town", "input-4")]), None);
        // The id now belongs to the control of another step.
        let two = routine(&[(&city, &write), (&zip, &write)]);
        assert_eq!(healed(&two, 0, &[&one(Kind::Edit, "Zip", "txtCity")]), None);
        assert_eq!(found(&win32, &press(Expect::Nothing), &[&one(Kind::Button, "Save draft", "202")]), None, "no proof");
        let send = one(Kind::Button, "Send", "7");
        assert_eq!(found(&send, &press(shows()), &[&one(Kind::Button, "Go", "7")]), None, "it was serious");
        assert_eq!(found(&win32, &press(shows()), &[&one(Kind::Button, "Delete", "202")]), None, "it is serious now");
    }

    /// Review 8, B5 / Kimi 3: an appended line is private text like a written one, so a routine saved without
    /// texts keeps none of it and asks for it on replay.
    #[test]
    fn appended_text_is_never_kept_in_a_private_routine() {
        let mut step = Step { action: Action::Append("SAMPLE".into()), expect: Expect::TextIs("old\nSAMPLE".into()) };
        for t in texts(&mut step) {
            std::mem::take(t);
        }
        assert!(!format!("{step:?}").contains("SAMPLE"), "{step:?}");
    }

    fn seen(program: &str, kind: Kind, name: &str, password: bool) -> Seen {
        Seen {
            program: program.into(),
            process: 0,
            window: 0,
            window_title: String::new(),
            window_class: "W".into(),
            kind,
            name: name.into(),
            automation_id: String::new(),
            runtime_id: vec![],
            password,
            administrator: false,
            in_start_menu: false,
        }
    }

    /// Write "a" in Name, write "b" in City, press Save. "a" is kept, "b" is asked each time.
    pub(crate) fn three(program: &str, password: bool) -> Routine {
        let at = |k, n: &str| Where::Control(crate::reader::Place::named(k, n));
        let write = |t: &str| Step { action: Action::SetText(t.into()), expect: Expect::TextIs(t.into()) };
        let press = Step { action: Action::Press, expect: Expect::Nothing };
        let did = [
            (at(Kind::Edit, "Name"), seen(program, Kind::Edit, "Name", password), write("a")),
            (at(Kind::Edit, "City"), seen(program, Kind::Edit, "City", false), write("b")),
            (at(Kind::Button, "Save"), seen(program, Kind::Button, "Save", false), press),
        ];
        Routine::from_steps("Form", did.iter().map(|(w, s, t)| (w, s, t)), |i| i == 0)
    }
    fn field(name: &str, value: Option<&str>) -> Option<Field> {
        Some(Field { name: name.into(), value: value.map(String::from) })
    }

    /// Job f26: steps read as plain words, with each text shown as its field.
    #[test]
    fn steps_read_in_plain_words() {
        let r = three("notepad.exe", false);
        assert_eq!(r.lines(), ["Write [Text 1] in \"Name\"", "Write [Text 2] in \"City\"", "Press \"Save\""]);
        assert_eq!(r.field_list(), [field("Text 1", Some("a")).unwrap(), field("Text 2", None).unwrap()]);
    }

    /// Job f26: rename, reorder, remove, change a value, make one a field; the edit replays as edited.
    #[test]
    fn an_edited_routine_replays_as_edited() {
        let r = three("notepad.exe", false);
        let e = r.edit(&[2, 0], &[field("Who", None), field("City", None)], "").unwrap();
        assert_eq!(e.lines(), ["Press \"Save\"", "Write [Who] in \"Name\""]);
        // City is used by no step now, so it is gone: no step can point at it, and it is never asked for.
        assert_eq!(e.field_list(), [field("Who", None).unwrap()]);
        assert!(e.replay(&[]).is_err(), "Who is asked each time now");
        assert!(e.replay(&["x", "y"]).is_err(), "City is no longer asked");
        let run = e.replay(&["Maya"]).unwrap();
        assert!(matches!(&run.steps[1].step.action, Action::SetText(t) if t == "Maya"));
        assert!(matches!(&run.steps[1].step.expect, Expect::TextIs(t) if t == "Maya"));

        let kept = r.edit(&[0, 1, 2], &[field("Name", Some("Jon")), field("City", Some("Dhaka"))], "").unwrap();
        let run = kept.replay(&[]).unwrap();
        assert!(matches!(&run.steps[0].step.action, Action::SetText(t) if t == "Jon"));
        assert!(matches!(&run.steps[1].step.action, Action::SetText(t) if t == "Dhaka"));
    }

    /// Job f26: a field a step uses cannot be removed; bad orders and names are refused.
    #[test]
    fn edits_that_break_the_routine_are_refused() {
        let r = three("notepad.exe", false);
        let both = [field("A", Some("a")), field("B", None)];
        assert!(r.edit(&[0, 1, 2], &[None, field("B", None)], "").unwrap_err().contains("Step 1 uses"));
        assert!(r.edit(&[1, 2], &[None, field("B", None)], "").is_ok(), "a removed step frees its field");
        assert!(r.edit(&[], &both, "").is_err());
        assert!(r.edit(&[0, 0], &both, "").is_err());
        assert!(r.edit(&[3], &both, "").is_err());
        assert!(r.edit(&[0, 1], &both[..1], "").is_err());
        assert!(r.edit(&[0, 1], &[field("Same", None), field("same", None)], "").is_err());
        assert!(r.edit(&[0, 1], &[field(" ", None), field("B", None)], "").is_err());
    }

    /// Review 9, #13: the same sample in two fields is two fields, and replay fills each by its name, in any order.
    #[test]
    fn same_sample_in_two_fields_stays_two_and_fills_by_name() {
        let at = |n: &str| Where::Control(crate::reader::Place::named(Kind::Edit, n));
        let write = |t: &str| Step { action: Action::SetText(t.into()), expect: Expect::TextIs(t.into()) };
        let did = [
            (at("From"), seen("app.exe", Kind::Edit, "From", false), write("x")),
            (at("To"), seen("app.exe", Kind::Edit, "To", false), write("x")),
        ];
        let mut r = Routine::from_steps("Trip", did.iter().map(|(w, s, t)| (w, s, t)), |_| false);
        assert_eq!(r.values.len(), 2, "two fields, not one");
        r.fields = vec!["From".into(), "To".into()];
        let run = r.replay(&["to: Paris", "From: Rome"]).unwrap();
        let typed: Vec<_> = run.steps.iter().map(|s| format!("{:?}", s.step.action)).collect();
        assert_eq!(typed, [r#"SetText("Rome")"#, r#"SetText("Paris")"#]);
        // Review 10, section 1: texts given by place fill the fields in the order they were recorded.
        let run = r.replay(&["Rome", "Paris"]).unwrap();
        let typed: Vec<_> = run.steps.iter().map(|s| format!("{:?}", s.step.action)).collect();
        assert_eq!(typed, [r#"SetText("Rome")"#, r#"SetText("Paris")"#]);
        for wrong in [&["Rome"][..], &["Rome", "Paris", "Oslo"]] {
            assert!(r.replay(wrong).err().unwrap_or_default().contains("one text for each field"), "{wrong:?}");
        }
        assert!(r.replay(&["From: Rome", "Paris"]).is_err(), "named and by place in one go is not guessed");
        assert!(r.replay(&["From: Rome", "From: Oslo"]).is_err(), "one field given twice");
        assert!(r.replay(&["From: Rome"]).is_err(), "To is missing");
        // One field asked: its text needs no name, even one with a colon in it.
        r.values[0] = Some("Rome".into());
        let run = r.replay(&["Time: 5"]).unwrap();
        assert!(matches!(&run.steps[1].step.action, Action::SetText(t) if t == "Time: 5"));
    }

    /// Job f26: a text typed in a password box or a private program is never kept by an edit.
    #[test]
    fn private_texts_stay_fields() {
        let pw = three("notepad.exe", true);
        assert!(pw.edit(&[0, 1, 2], &[field("A", Some("secret")), field("B", None)], "").is_err());
        let mail = three(r"c:\program files\microsoft office\outlook.exe", false);
        assert!(mail.edit(&[1, 2], &[None, field("B", Some("x"))], "").is_err());
        assert!(mail.edit(&[1, 2], &[None, field("B", None)], "").is_ok());
    }

    /// Review 9c, #6: a step in a private window, known by its title alone, keeps no text through an edit.
    #[test]
    fn a_private_title_is_kept_through_an_edit() {
        let at = Where::Control(crate::reader::Place::named(Kind::Edit, "To"));
        let mut s = seen("chrome.exe", Kind::Edit, "To", false);
        s.window_title = "Inbox - Gmail".into();
        let write = Step { action: Action::SetText("a".into()), expect: Expect::TextIs("a".into()) };
        let r = Routine::from_steps("Mail", [(&at, &s, &write)].into_iter(), |_| false);
        assert!(r.edit(&[0], &[field("To", Some("x"))], "").is_err(), "the Gmail title is still known");
        let back: Routine = serde_json::from_str(&serde_json::to_string(&r).unwrap()).unwrap();
        assert!(back.edit(&[0], &[field("To", Some("x"))], "").is_err(), "and survives a save");
    }

    /// Review 9c, #8: a later proof of a written text is the same field, so an edit changes both, and it shows.
    #[test]
    fn a_proof_of_a_written_text_follows_its_field() {
        let at = |k, n: &str| Where::Control(crate::reader::Place::named(k, n));
        let write = Step { action: Action::SetText("hi".into()), expect: Expect::TextIs("hi".into()) };
        let save = Step { action: Action::Press, expect: Expect::FileIs { path: "n.txt".into(), text: "hi".into() } };
        let did = [
            (at(Kind::Edit, "Body"), seen("notepad.exe", Kind::Edit, "Body", false), write),
            (at(Kind::Button, "Save"), seen("notepad.exe", Kind::Button, "Save", false), save),
        ];
        let r = Routine::from_steps("Note", did.iter().map(|(w, s, t)| (w, s, t)), |_| true);
        assert_eq!(r.values.len(), 1, "one field");
        assert_eq!(r.lines()[1], "Press \"Save\" and check [Text 1]");
        let run = r.edit(&[0, 1], &[field("Text 1", Some("yo"))], "").unwrap().replay(&[]).unwrap();
        assert!(matches!(&run.steps[1].step.expect, Expect::FileIs { text, .. } if text == "yo"));
    }

    /// Review 9c, #11 and 9 #13: two fields with one name are refused when saved.
    #[test]
    fn two_fields_with_one_name_are_refused() {
        assert!(check_names(&["City".into(), " city".into()]).is_err());
        assert!(check_names(&["City".into(), " ".into()]).is_err());
        assert!(check_names(&["From".into(), "To".into()]).is_ok());
        // Review 10, #10: "City: East: Paris" would fill City first, so no name holds a colon.
        assert!(check_names(&["City".into(), "City: East".into()]).is_err());
        assert!(check_names(&["Time: start".into()]).is_err());
    }

    /// Review 10, #9: the same sample written in A and in B, then A checked: the check is A's field, not the latest.
    #[test]
    fn a_proof_follows_the_field_its_step_read() {
        let at = |n: &str| Where::Control(crate::reader::Place::named(Kind::Edit, n));
        let write = Step { action: Action::SetText("x".into()), expect: Expect::Nothing };
        let check = Step { action: Action::Press, expect: Expect::TextIs("x".into()) };
        let did = [
            (at("A"), seen("app.exe", Kind::Edit, "A", false), write.clone()),
            (at("B"), seen("app.exe", Kind::Edit, "B", false), write),
            (at("A"), seen("app.exe", Kind::Edit, "A", false), check),
        ];
        let r = Routine::from_steps("Two", did.iter().map(|(w, s, t)| (w, s, t)), |_| true);
        assert_eq!(r.steps[2].texts, [0], "the check of A follows A");
    }
}
