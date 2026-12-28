//! Routines: saved files and their windows, editing, replay, Try it, and Show me once recording.

use super::*;
use crate::hands::{Fail, Halt, RunAt};

/// Routine names are file names, which Windows compares without letter case (review 9c, #7).
fn same_routine(a: &str, b: &str) -> bool {
    a.to_lowercase() == b.to_lowercase()
}

/// The window of the last "Show me once" recording, until it is saved.
static SHOWN_WINDOW: Mutex<Option<(String, String)>> = Mutex::new(None);

/// The one control of this kind and exactly this name, as replay finds it; two of them is none (review 9c, #10).
fn one_control<'a>(all: &'a [sc_core::protocol::Item], k: sc_core::step::Kind, n: &str) -> Option<&'a sc_core::protocol::Item> {
    let mut it = all.iter().filter(|c| c.kind == k && c.name == n);
    it.next().filter(|_| it.next().is_none())
}

/// Its steps as the rules see them, from the saved file only: never from a window, a table or the AI.
pub(super) fn as_seen(r: &Routine, title: &str) -> Vec<(sc_core::step::Step, sc_core::step::Seen)> {
    let saved = serde_json::to_value(r).unwrap_or_default();
    let one = |s: &Value| {
        let on = &s["place"]["Control"];
        let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
        let seen = sc_core::step::Seen {
            program: text(&s["program"]),
            process: 0,
            window: 0,
            window_title: title.into(),
            window_class: text(&s["window_class"]),
            kind: serde_json::from_value(on["kind"].clone()).unwrap_or(sc_core::step::Kind::Other),
            name: text(&on["name"]),
            automation_id: text(&s["automation_id"]),
            runtime_id: vec![],
            password: s["password"] == true,
            administrator: false,
            in_start_menu: false,
        };
        Some((serde_json::from_value(s["step"].clone()).ok()?, seen))
    };
    saved["steps"].as_array().into_iter().flatten().filter_map(one).collect()
}

/// What it presses in each run: buttons by name, and keys. Keys that Hands refuses today are not among them, so a
/// routine never opens a way that was closed.
pub(super) fn presses(r: &Routine, title: &str) -> Vec<String> {
    use sc_core::step::Action::*;
    let one = |(step, seen): (sc_core::step::Step, sc_core::step::Seen)| match &step.action {
        Press | Select | SetSwitch(_) | Click { .. } if !seen.name.trim().is_empty() => Some(seen.name),
        Keys(k) if !matches!(sc_core::rules::rule(&step, &seen), sc_core::rules::Rule::Never { .. }) => Some(k.clone()),
        _ => None,
    };
    let mut all: Vec<String> = as_seen(r, title).into_iter().filter_map(one).collect();
    let mut had = std::collections::HashSet::new();
    all.retain(|p| had.insert(p.clone()));
    all
}

/// The routine's own presses as an order in words, a sentence for each. A name cannot end its quotes and start words of
/// its own.
pub(super) fn own_words(r: &Routine, title: &str) -> String {
    let clean = |p: String| p.replace(['"', '“', '”', '«', '»', '\n', '\r', '+'], " ");
    presses(r, title).into_iter().map(|p| format!("press \"{}\". ", clean(p))).collect()
}

/// Each routine's own window: name -> (program, title).
fn routine_windows(dir: &Path) -> BTreeMap<String, (String, String)> {
    std::fs::read(dir.join("routine-windows.json")).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default()
}

/// The old list's entry for this routine, in any letter case.
fn take_window(all: &mut BTreeMap<String, (String, String)>, name: &str) -> Option<(String, String)> {
    let key = all.keys().find(|k| same_routine(k, name))?.clone();
    all.remove(&key)
}

fn save_routine_windows(dir: &Path, all: &BTreeMap<String, (String, String)>) -> Result<(), String> {
    let text = serde_json::to_vec_pretty(all).map_err(|e| e.to_string())?;
    store::write_safely(&dir.join("routine-windows.json"), &text)
        .map_err(|e| format!("Could not save the routine's window: {}", store::plain_io(&e)))
}

/// A stopped run as kept over a restart (A5): never what was typed or seen.
#[derive(serde::Serialize, serde::Deserialize)]
struct Stopped {
    name: String,
    step: u32,
    unsure: bool,
    /// It was given texts, which are asked for again.
    texts: bool,
    /// It was a row of a table (A8).
    #[serde(default)]
    row: bool,
    /// The routine's file then: another file is another routine.
    file: (u64, std::time::SystemTime),
}

fn file_stamp(f: &Path) -> Option<(u64, std::time::SystemTime)> {
    std::fs::metadata(f).and_then(|m| Ok((m.len(), m.modified()?))).ok()
}

fn stopped_file(dir: &Path) -> PathBuf {
    dir.join("stopped-run.json")
}

fn routines_dir(dir: &Path) -> PathBuf {
    hands_dir(dir).join("routines")
}

/// A run that stopped midway and can go on.
pub(super) struct StoppedRun {
    name: String,
    /// None: it was given texts, and a restart forgot them.
    texts: Option<Vec<String>>,
    /// The person chose to go on from this step (from 1), so "run X with ..." now goes on there.
    going_on: Option<u32>,
    /// It is a row of a table: once it ends well, that row is done.
    row: bool,
    /// Without a `task` (empty) after a restart: Hands knows the run no more.
    halt: Halt,
}

/// The run that was stopped when the app last ended.
pub(super) fn stopped_before(dir: &Path) -> Option<StoppedRun> {
    let s: Stopped = serde_json::from_slice(&std::fs::read(stopped_file(dir)).ok()?).ok()?;
    let same = file_stamp(&routines_dir(dir).join(format!("{}.json", s.name))) == Some(s.file);
    let why = "Space Command was closed".into();
    same.then(|| StoppedRun {
        name: s.name,
        texts: (!s.texts).then(Vec::new),
        going_on: None,
        row: s.row,
        halt: Halt { task: String::new(), step: s.step, window: 0, why, unsure: s.unsure },
    })
}

impl App {
    fn routine_file(&self, name: &str) -> Result<PathBuf, String> {
        if name.is_empty()
            || name.len() > 80
            || name.chars().any(|c| "\\/:*?\"<>|".contains(c) || c.is_control())
            || name.starts_with('.')
        {
            return Err("That is not a valid routine name.".into());
        }
        Ok(routines_dir(&self.dir).join(format!("{name}.json")))
    }

    pub(super) fn load_routine(&self, name: &str) -> Result<Routine, String> {
        let bytes = std::fs::read(self.routine_file(name)?).map_err(|_| "There is no routine with that name.")?;
        Routine::from_file(&bytes).map_err(|e| format!("{}{}.", e[..1].to_uppercase(), &e[1..]))
    }

    pub async fn routines(&self) -> Result<Vec<Value>, String> {
        let names = self.hands.routines().await?;
        // `unsure`: only the person can say whether that step worked, so they choose where to go on.
        let halted = lock(&self.halted).as_ref().map(|r| {
            let h = &r.halt;
            (r.name.clone(), json!({"step": h.step, "why": h.why, "unsure": h.unsure && h.task.is_empty()}))
        });
        Ok(names
            .into_iter()
            .map(|n| {
                let r = self.load_routine(&n).ok();
                let steps = r.as_ref().map_or(0, |r| r.len());
                let asks = r.is_some_and(|r| r.field_list().iter().any(|f| f.value.is_none()));
                let stopped = halted.as_ref().filter(|h| same_routine(&h.0, &n)).map(|h| &h.1);
                json!({"name": n, "steps": steps, "stopped": stopped, "asks": asks, "rows": self.rows_state(&n)})
            })
            .collect())
    }

    /// A routine's steps in plain words and its fields, for the Work page to edit.
    pub fn routine_open(&self, name: &str) -> Result<Value, String> {
        let r = self.load_routine(name)?;
        Ok(json!({"name": name, "steps": r.lines(), "fields": r.field_list()}))
    }

    /// Saves an edit (`Routine::edit`) over the routine, through the one save path: the old file is kept on any
    /// failure, and a run that stopped midway ends. The window's title keeps an old routine's privacy (review 9c, #6).
    pub async fn routine_edit(&self, name: &str, order: Vec<usize>, fields: Vec<Option<Field>>) -> Result<(), String> {
        let title = self.routine_place(name).map(|w| w.1).unwrap_or_default();
        let edited = self.load_routine(name)?.edit(&order, &fields, &title)?;
        let bytes = edited.to_file()?;
        self.store_routine(name, true, None, |n| async move {
            let file = self.routine_file(&n)?;
            let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(&file).map_err(|e| e.to_string())?;
            std::io::Write::write_all(&mut f, &bytes).map_err(|e| {
                let _ = std::fs::remove_file(&file);
                format!("Could not save {name}: {e}")
            })
        })
        .await
    }

    /// The routine's own window: (program, title), kept in its file. Routines saved before that keep it in the old list.
    pub(super) fn routine_place(&self, name: &str) -> Option<(String, String)> {
        let v = self
            .routine_file(name)
            .ok()
            .and_then(|f| std::fs::read(f).ok())
            .and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        match v.as_ref().and_then(|v| v.get("window")) {
            Some(w) => serde_json::from_value(w.clone()).ok().flatten(),
            None => take_window(&mut routine_windows(&self.dir), name),
        }
    }

    /// `own_words` of the saved routine; nothing when it cannot be read.
    pub(super) fn own_presses(&self, name: &str) -> String {
        let title = self.routine_place(name).map(|w| w.1).unwrap_or_default();
        self.load_routine(name).map(|r| own_words(&r, &title)).unwrap_or_default()
    }

    /// Closes a halted run (of `name` only, when given), so Hands keeps its receipt.
    pub(super) async fn end_halted(&self, name: Option<&str>) {
        let h = {
            let mut halted = lock(&self.halted);
            match (name, halted.as_ref()) {
                (Some(n), Some(r)) if !same_routine(n, &r.name) => None,
                _ => halted.take(),
            }
        };
        if h.is_some() {
            let _ = std::fs::remove_file(stopped_file(&self.dir));
        }
        if let Some(r) = h.filter(|r| !r.halt.task.is_empty()) {
            self.hands.end_task(&r.halt.task).await;
        }
    }

    /// A run stopped: it waits for "Continue from step N", over a restart too.
    fn keep_stopped(&self, name: &str, texts: Vec<String>, halt: Halt, row: bool) {
        if let Some(file) = self.routine_file(name).ok().and_then(|f| file_stamp(&f)) {
            let s = Stopped { name: name.into(), step: halt.step, unsure: halt.unsure, texts: !texts.is_empty(), row, file };
            // Not saved: it still goes on in this run of the app.
            let _ = serde_json::to_vec(&s).map(|b| store::write_safely(&stopped_file(&self.dir), &b));
        }
        *lock(&self.halted) = Some(StoppedRun { name: name.into(), texts: Some(texts), going_on: None, row, halt });
    }

    pub async fn run_routine(&self, name: &str) -> Result<(), String> {
        self.replay(name, vec![], false, Origin::Person).await?;
        self.toast(&format!("{name} finished."), "ok");
        Ok(())
    }

    /// "Continue from step N": the stopped run goes on in the same Hands task, after its window is found again. `from`:
    /// the step the person chose, for a run whose last step only they can judge.
    pub async fn continue_routine(&self, name: &str, from: Option<u32>) -> Result<(), String> {
        let steps = self.load_routine(name)?.len() as u32;
        let (last_done, row) = {
            let mut halted = lock(&self.halted);
            let r = halted.as_mut().filter(|r| same_routine(&r.name, name));
            let r = r.ok_or_else(|| format!("{name} has no stopped run to go on with. Run it from the start."))?;
            let n = r.halt.step;
            if r.halt.task.is_empty() {
                if r.halt.unsure && from.is_none() {
                    return Err(format!(
                        "Step {n} may already be done. Look at the window, then choose where to go on in Work, Routines."
                    ));
                }
                r.going_on = Some(from.filter(|f| r.halt.unsure && *f == n + 1).unwrap_or(n));
            }
            (r.going_on.is_some_and(|f| f > steps), r.row)
        };
        if last_done {
            self.end_halted(Some(name)).await;
            if row {
                self.row_done(name)?;
            }
        } else {
            self.replay(name, vec![], true, Origin::Person).await?;
        }
        self.toast(&format!("{name} finished."), "ok");
        if row { self.rows_go_on(name).await } else { Ok(()) }
    }

    /// Runs a saved routine without AI. Ok only when Hands says it is done. `go_on`: continue the stopped run.
    /// `origin`: who asked, which decides whether Full access counts for it.
    pub(super) async fn replay(&self, name: &str, texts: Vec<String>, go_on: bool, origin: Origin) -> Result<(), String> {
        Ok(self.replay_as(name, texts, go_on, origin, false).await?)
    }

    /// `row`: these texts are a row of a table (A8). A row that goes on later is still one, and is done when it ends well.
    pub(super) async fn replay_as(
        &self,
        name: &str,
        texts: Vec<String>,
        go_on: bool,
        origin: Origin,
        row: bool,
    ) -> Result<(), Fail> {
        if lock(&self.saved).state.paused {
            return Err("Space Command is paused. Resume it first.".to_string().into());
        }
        if self.get("/control/mode") != "act" {
            return Err("A routine acts on your PC. Set control to Act in Settings first.".to_string().into());
        }
        let of = self.load_routine(name).map_or(0, |r| r.len());
        // The texts asked for again after a restart: "run X with ..." goes on where the person chose to.
        let asked = |r: &StoppedRun| r.texts.is_none() && r.going_on.is_some();
        let go_on =
            go_on || !texts.is_empty() && lock(&self.halted).as_ref().is_some_and(|r| asked(r) && same_routine(&r.name, name));
        let mut earlier = match go_on {
            // Only this routine's stopped run is taken; another one stays as it is.
            true => match lock(&self.halted).take_if(|r| same_routine(&r.name, name)) {
                Some(r) => Some(r),
                None => return Err(format!("{name} has no stopped run to go on with. Run it from the start.").into()),
            },
            false => {
                self.end_halted(None).await;
                None
            }
        };
        if let Some(r) = earlier.as_mut().filter(|r| r.texts.is_none()) {
            if texts.is_empty() {
                let step = r.going_on.unwrap_or(r.halt.step);
                *lock(&self.halted) = earlier;
                return Err(format!("{} It then goes on from step {step}.", self.ask_for_texts(name, origin)).into());
            }
            r.texts = Some(texts.clone());
        }
        let max = limits(&self.settings()).0;
        let place = self.routine_place(name);
        // Going on: the window is checked again first; each step also checks it is the control it was saved with.
        let was = earlier.as_ref().filter(|r| !r.halt.task.is_empty()).map(|r| r.halt.window);
        let window = match self.hands.routine_window(name, place, was, true).await {
            Ok(w) => w.window,
            Err(e) => {
                if let Some(r) = earlier {
                    *lock(&self.halted) = Some(r);
                }
                return Err(e.into());
            }
        };
        let _ = std::fs::remove_file(stopped_file(&self.dir));
        // The person started it, so its own presses are their words: nothing else is, and a payment still asks each time.
        let own = if origin == Origin::Person { self.own_presses(name) } else { String::new() };
        let words = format!("{own}run the routine {name}");
        let went_on = earlier.as_ref().is_some_and(|r| r.row);
        let (texts, at) = match earlier {
            Some(r) if r.halt.task.is_empty() => (r.texts.unwrap_or_default(), RunAt::Step(r.going_on)),
            Some(r) => (r.texts.unwrap_or_default(), RunAt::Halted(r.halt.task)),
            None => (texts, RunAt::Step(None)),
        };
        let r = self.hands.run_routine(name, max, window, texts.clone(), at, origin, &words).await;
        self.hands.end_held().await;
        self.control_off();
        match r {
            Ok(None) if went_on => Ok(self.row_done(name)?),
            Ok(None) => Ok(()),
            Ok(Some(h)) => {
                let (n, why, may_be_done) = (h.step, h.why.clone(), h.step > 1 || h.unsure);
                self.keep_stopped(name, texts, h, row || went_on);
                let why = format!(
                    "{name} stopped at step {n} of {of}: {why}. Choose Continue from step {n} when ready. The steps before it are not done again."
                );
                Err(Fail { why, may_be_done })
            }
            // Texts typed in a mail, chat or password window were not saved: ask for them in the bar.
            Err(e) if e.why.contains("a text is missing") || e.why.contains("field's name") => {
                Err(self.ask_for_texts(name, origin).into())
            }
            Err(e) => Err(e),
        }
    }

    /// Opens the bar for a routine's texts that are not saved, and says how to give them. Never for a scheduled run or
    /// another agent's: the bar takes the keyboard, and the person may be typing elsewhere.
    pub(super) fn ask_for_texts(&self, name: &str, origin: Origin) -> String {
        if origin == Origin::Person {
            self.ui.show_bar(true);
        }
        // Each text goes in by its field's name, never by its place (review 9, #13).
        let asked: Vec<String> = self.load_routine(name).map_or(vec![], |r| {
            r.field_list().into_iter().filter(|f| f.value.is_none()).map(|f| format!("{}: your text", f.name)).collect()
        });
        let with = if asked.len() > 1 { asked.join("; ") } else { "your text".into() };
        format!("{name} types something that was not saved, because it was private. Say it in the bar: run {name} with {with}.")
    }

    /// "Try it": the guide marks show each step's control in the routine's own window, one after another. The click
    /// on Work put Work in front, so the window is brought forward first, through Hands' checked step (review 9c,
    /// #10). Nothing else is acted on. Says which steps could not be found.
    pub async fn try_routine(&self, name: &str) -> Result<String, String> {
        let r = self.load_routine(name)?;
        let w = self.hands.routine_window(name, self.routine_place(name), None, true).await?;
        // Try it is the switch itself: it stays.
        self.hands.end_held().await;
        let (program, controls) = match self.hands.call(Cmd::Read { window: Some(w.window) }).await? {
            Reply::Controls { program, controls, .. } => (program, controls),
            _ => return Err("Hands gave an odd answer.".into()),
        };
        let stop = Arc::new(Cancel::default());
        std::mem::replace(&mut *lock(&self.teaching), stop.clone()).cancel();
        let aims = r.aims();
        let mut missing = vec![];
        for (i, aim) in aims.iter().enumerate() {
            let label = format!("Step {} of {}: {}", i + 1, aims.len(), aim.line);
            let elsewhere = !aim.program.is_empty() && !aim.program.eq_ignore_ascii_case(&program);
            let found = aim.control.as_ref().map(|(k, n)| one_control(&controls, *k, n));
            let area = match (elsewhere, found) {
                (true, _) | (false, Some(None)) => {
                    missing.push(label);
                    continue;
                }
                (false, Some(Some(c))) => Some(c.area),
                (false, None) => None,
            };
            let (x, y) = crate::win::cursor();
            let pointer = area.map(|_| json!([x, y, x + 1, y + 1]));
            self.ui.emit("guide", json!({"area": area, "pointer": pointer, "label": label, "i": i + 1, "of": aims.len()}));
            tokio::select! {
                _ = tokio::time::sleep(Duration::from_millis(1200)) => {}
                _ = stop.wait() => break,
            }
        }
        self.ui.emit("guide", Value::Null);
        if stop.is_on() {
            return Ok("Stopped. Nothing was done.".into());
        }
        Ok(match missing.is_empty() {
            true => format!("All {} steps found in \"{}\". Nothing was done.", aims.len(), w.title),
            false => {
                format!("Not on screen now: {}. A step may need the one before it first. Nothing was done.", missing.join("; "))
            }
        })
    }

    /// `replace`: the person said yes to replacing a routine with this name.
    pub async fn save_routine(&self, task: &str, name: &str, replace: bool) -> Result<(), String> {
        self.routine_file(name)?;
        // The UI knows our task id; Hands knows its own.
        let done = self.history.all().iter().find(|d| d.id == task).cloned();
        let verified = done.as_ref().is_some_and(|d| d.outcome == "Verified");
        let Some((hands, private, window)) = done.and_then(|d| Some((d.hands_task?, d.private, d.window))) else {
            return Err("This task did no steps on your PC, so there is nothing to save.".into());
        };
        // The same outcome History, the UI and MCP show: only steps checked as done become a routine (review 8, #13).
        if !verified {
            return Err("I could not check that this task worked, so I did not save it as a routine.".into());
        }
        // Ordinary texts are kept so the routine runs alone; mail, chat and password windows keep none.
        self.store_routine(name, replace, Some(window), |n| async move { self.hands.save_routine(&hands, &n, !private).await })
            .await
    }

    /// "Show me once" (idea 8): start, or stop and give the steps for review. Nothing acts while recording.
    pub async fn record(&self, on: bool) -> Result<Value, String> {
        if on && lock(&self.saved).state.paused {
            return Err("Space Command is paused. Resume it first.".into());
        }
        if on && lock(&self.saved).state.controlling {
            return Err("Wait until the current task ends, then show me.".into());
        }
        // Ended already when the page went: what was shown then is what Stop gives now.
        if let (false, Some(v)) = (on, self.record_shown()) {
            return Ok(v);
        }
        match self.hands.record(on).await? {
            Reply::Recorded { steps, fields, left_out, window } => {
                *lock(&SHOWN_WINDOW) = window;
                let v = json!({"steps": steps, "fields": fields, "left_out": left_out});
                *lock(&self.shown) = Some(v.clone());
                Ok(v)
            }
            _ => {
                lock(&self.shown).take();
                Ok(Value::Null)
            }
        }
    }

    /// What was shown and is neither saved nor discarded yet, for the page that comes back to it (A5).
    pub fn record_shown(&self) -> Option<Value> {
        lock(&self.shown).clone()
    }

    /// The Work page went away or the window closed, and Stop with it: the recording ends (review 9, rank 1), and
    /// what was shown waits for the page to come back (A5).
    pub async fn record_end(&self) {
        if self.hands.record_state().await != Ok(true) {
            return;
        }
        match self.record(false).await {
            Ok(v) if v["steps"].as_array().is_some_and(|s| !s.is_empty()) => {
                self.toast("Recording ended. What you showed waits in Work, Routines.", "info");
            }
            _ => self.record_drop().await,
        }
    }

    /// Discard: nothing of what was shown is kept.
    pub async fn record_drop(&self) {
        let _ = self.hands.record_drop().await;
        lock(&self.shown).take();
        lock(&SHOWN_WINDOW).take();
    }

    /// Whether Hands is recording, asked without ending it, so the page shows what is true.
    pub async fn record_state(&self) -> Result<bool, String> {
        self.hands.record_state().await
    }

    /// Saves what was shown. `fields`: a name for each typed text; `keep`: which texts are saved with it.
    pub async fn save_recording(&self, name: &str, fields: Vec<String>, keep: Vec<bool>, replace: bool) -> Result<(), String> {
        let window = lock(&SHOWN_WINDOW).clone();
        self.store_routine(name, replace, Some(window), |n| async move { self.hands.save_recording(&n, fields, keep).await })
            .await?;
        // Hands keeps what was shown until the save is final, so Replace after a name in use still has it (review 10, #4).
        self.record_drop().await;
        Ok(())
    }

    /// The one way a routine is saved. Never replaces one without a yes (Kimi review 8, #8). The steps and the
    /// window are one file (review 9c, #9): written whole under a spare name, then renamed over the old file (or
    /// linked to a new name, which fails when it is taken) in one step, so any failure or crash leaves the old pair.
    /// `window`: the routine's window (`None`: keep the one it had). A stopped run of the old routine ends (#7).
    async fn store_routine<F: std::future::Future<Output = Result<(), String>>>(
        &self,
        name: &str,
        replace: bool,
        window: Option<Option<(String, String)>>,
        save: impl FnOnce(String) -> F,
    ) -> Result<(), String> {
        let file = self.routine_file(name)?;
        let spare = format!(
            "Saving {}",
            std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_nanos()
        );
        let spare_file = self.routine_file(&spare)?;
        save(spare).await?;
        // Any failure from here drops the spare, and says so when even that fails.
        let undo = |e: String| match std::fs::remove_file(&spare_file) {
            Ok(()) => e,
            Err(r) => format!("{e} A spare file was left in the routines folder: {r}"),
        };
        let old = || std::fs::read(&file).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok())?.get("window").cloned();
        let window = match window {
            Some(w) => Some(json!(w)),
            None => old(),
        };
        if let Some(w) = window {
            let add = || -> Result<(), String> {
                let mut v: Value =
                    serde_json::from_slice(&std::fs::read(&spare_file).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
                v.as_object_mut().ok_or("not a routine")?.insert("window".into(), w);
                std::fs::write(&spare_file, serde_json::to_vec_pretty(&v).map_err(|e| e.to_string())?).map_err(|e| e.to_string())
            };
            add().map_err(|e| undo(format!("Could not save {name} with its window, so nothing changed: {e}")))?;
        }
        if replace {
            std::fs::rename(&spare_file, &file)
                .map_err(|e| undo(format!("Could not replace {name}, so the old routine is kept: {e}")))?;
        } else {
            std::fs::hard_link(&spare_file, &file).map_err(|e| {
                undo(match e.kind() {
                    std::io::ErrorKind::AlreadyExists => {
                        format!("There is already a routine called {name}. Choose another name, or replace it.")
                    }
                    _ => format!("Could not save {name}: {e}"),
                })
            })?;
            std::fs::remove_file(&spare_file)
                .map_err(|e| format!("Saved {name}, but a spare file was left in the routines folder: {e}"))?;
        }
        self.end_halted(Some(name)).await;
        Ok(())
    }

    pub async fn delete_routine(&self, name: &str) -> Result<(), String> {
        self.routine_file(name)?;
        self.end_halted(Some(name)).await;
        self.drop_rows(name);
        self.hands
            .delete_routine(name)
            .await
            .map_err(|e| if e.contains("no routine") { "There is no routine with that name.".into() } else { e })?;
        // Only routines saved before review 9c have their window in the old list.
        let mut all = routine_windows(&self.dir);
        match take_window(&mut all, name) {
            Some(_) => save_routine_windows(&self.dir, &all),
            None => Ok(()),
        }
    }

    // ------------------------------------------------------------ memory
}

#[cfg(test)]
mod tests {
    use super::*;

    /// r36c (left 22 Dec): a save of the routines' windows that fails keeps the old file whole, leaves no temp file
    /// and says why. A read-only file stands in for a full disk.
    #[test]
    fn a_failed_save_of_routine_windows_keeps_the_old_file() {
        let dir = std::env::temp_dir().join(format!("sc-rw-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("routine-windows.json");
        std::fs::write(&f, r#"{"Old":["a.exe","A"]}"#).unwrap();
        let mut p = std::fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&f, p.clone()).unwrap();
        let all = BTreeMap::from([("New".to_string(), ("b.exe".to_string(), "B".to_string()))]);
        let r = save_routine_windows(&dir, &all);
        let (kept, tmp) = (routine_windows(&dir), dir.join("routine-windows.tmp").exists());
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        let _ = std::fs::set_permissions(&f, p);
        let _ = std::fs::remove_dir_all(&dir);
        assert!(r.as_ref().is_err_and(|e| e.starts_with("Could not save the routine's window")), "{r:?}");
        assert!(kept.contains_key("Old") && !kept.contains_key("New") && !tmp, "old file whole, nothing beside it");
    }
    use crate::app::tests::*;

    use sc_core::protocol::Item;
    use sc_core::step::Kind;

    /// A5: a run stopped at step 2 goes on there after a restart. Whether an unsure step is done again is the person's
    /// choice, texts are asked for again and never on disk, and an edited routine has no stopped run.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_stopped_run_waits_over_a_restart() {
        let (a, dir) = app_with("a5stop", &Arc::new(Ear::default()), Slow(vec![]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "control.mode", json!("act")).unwrap());
        let step = |name: &str, texts: Value| {
            json!({"place": {"Control": {"kind": "Edit", "name": name, "automation_id": ""}}, "program": "notepad.exe",
                "window_class": "W", "automation_id": "", "step": {"action": {"SetText": ""}, "expect": {"TextIs": ""}}, "texts": texts})
        };
        let form = json!({"name": "Form", "values": ["Maya", null], "steps": [step("Name", json!([0, 0])), step("City", json!([1, 1]))]});
        let file = a.routine_file("Form").unwrap();
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, form.to_string()).unwrap();
        let halt = |unsure| Halt { task: "t".into(), step: 2, window: 1, why: "SECRET title".into(), unsure };
        // The app started again, with a Hands that keeps what each replay was asked.
        let did = Arc::new(Mutex::new(vec![]));
        let restarted = async || {
            let (b, did) = (App::at(dir.clone(), Box::new(NoUi), Box::new(Mute)), did.clone());
            fake_hands(&b, move |cmd| match cmd {
                Cmd::Windows => Ok(Reply::Windows(vec![sc_core::protocol::Win {
                    window: 7,
                    title: "Form".into(),
                    program: "notepad.exe".into(),
                    front: true,
                    administrator: false,
                    area: [0, 0, 1, 1],
                    ours: false,
                }])),
                Cmd::Replay { from, texts, .. } => {
                    lock(&did).push((from, texts));
                    Ok(Reply::Replayed { last: 1 })
                }
                Cmd::End { .. } => Ok(Reply::Ended { outcome: sc_core::result::Outcome::Done, receipt: String::new() }),
                _ => Ok(Reply::Done),
            })
            .await;
            b
        };
        let waits = |a: &Arc<App>| lock(&a.halted).is_some();

        a.keep_stopped("Form", vec![], halt(false), false);
        let b = restarted().await;
        assert!(waits(&b));
        b.continue_routine("Form", None).await.unwrap();
        assert_eq!(std::mem::take(&mut *lock(&did)), [(Some(2), vec![])]);
        assert!(!waits(&b) && !waits(&restarted().await), "it ran");

        a.keep_stopped("Form", vec![], halt(true), false);
        let b = restarted().await;
        let e = b.continue_routine("Form", None).await.unwrap_err();
        assert!(e.starts_with("Step 2 may already be done.") && waits(&b) && lock(&did).is_empty(), "{e}");
        b.continue_routine("Form", Some(3)).await.unwrap();
        assert!(lock(&did).is_empty() && !waits(&restarted().await), "step 2 was the last");
        a.keep_stopped("Form", vec![], halt(true), false);
        restarted().await.continue_routine("Form", Some(2)).await.unwrap();
        assert_eq!(std::mem::take(&mut *lock(&did)), [(Some(2), vec![])], "the person chose to do it again");

        a.keep_stopped("Form", vec!["Dhaka 4471".into()], halt(false), false);
        let kept = std::fs::read_to_string(stopped_file(&dir)).unwrap();
        assert!(!kept.contains("4471") && !kept.contains("SECRET"), "{kept}");
        let b = restarted().await;
        let e = b.continue_routine("Form", None).await.unwrap_err();
        assert!(e.contains("run Form with your text") && e.ends_with("from step 2.") && waits(&b), "{e}");
        b.replay("Form", vec!["Khulna".into()], false, Origin::Person).await.unwrap();
        assert_eq!(std::mem::take(&mut *lock(&did)), [(Some(2), vec!["Khulna".to_string()])]);

        a.keep_stopped("Form", vec![], halt(false), false);
        std::fs::write(&file, form.to_string() + "\n").unwrap();
        assert!(!waits(&restarted().await), "another routine by now");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Job f26: a routine opens in plain words and is saved edited over the old file; a bad edit keeps the old one,
    /// and with no stopped run there is nothing to continue.
    #[tokio::test]
    async fn a_routine_is_edited_through_the_one_save_path() {
        let (a, dir) = app_with("f26edit", &Arc::new(Ear::default()), Slow(vec![]));
        let step = |kind: &str, name: &str, action: Value, expect: Value, texts: Value| {
            json!({"place": {"Control": {"kind": kind, "name": name, "automation_id": ""}}, "program": "notepad.exe",
                "window_class": "W", "automation_id": "", "step": {"action": action, "expect": expect}, "texts": texts})
        };
        let old = json!({"name": "Form", "values": ["Maya", null], "steps": [
            step("Edit", "Name", json!({"SetText": ""}), json!({"TextIs": ""}), json!([0, 0])),
            step("Edit", "City", json!({"SetText": ""}), json!({"TextIs": ""}), json!([1, 1])),
            step("Button", "Save", json!("Press"), json!("Nothing"), json!([])),
        ]})
        .to_string();
        let file = hands_dir(&dir).join("routines").join("Form.json");
        std::fs::create_dir_all(file.parent().unwrap()).unwrap();
        std::fs::write(&file, &old).unwrap();
        let open = a.routine_open("Form").unwrap();
        assert_eq!(open["steps"], json!(["Write [Text 1] in \"Name\"", "Write [Text 2] in \"City\"", "Press \"Save\""]));
        assert_eq!(open["fields"], json!([{"name": "Text 1", "value": "Maya"}, {"name": "Text 2", "value": null}]));
        let f = |n: &str, v: Option<&str>| Some(Field { name: n.into(), value: v.map(String::from) });
        let e = a.routine_edit("Form", vec![0, 1, 2], vec![None, f("City", None)]).await.unwrap_err();
        assert!(e.contains("Step 1 uses"), "{e}");
        assert_eq!(std::fs::read_to_string(&file).unwrap(), old, "a refused edit keeps the old routine");
        a.routine_edit("Form", vec![2, 1], vec![f("Who", Some("x")), f("Town", None)]).await.unwrap();
        let open = a.routine_open("Form").unwrap();
        assert_eq!(open["steps"], json!(["Press \"Save\"", "Write [Town] in \"City\""]));
        assert_eq!(open["fields"], json!([{"name": "Town", "value": null}]));
        let names: Vec<_> = std::fs::read_dir(file.parent().unwrap()).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, ["Form.json"], "no spare file is left");
        a.edit(|s| store::set_setting(&mut s.state.settings, "control.mode", json!("act")).unwrap());
        assert!(a.continue_routine("Form", None).await.unwrap_err().contains("no stopped run"));
    }

    /// Review 9, #16 and 9c, #9: a routine's steps and its window are one file, written whole to a spare and renamed
    /// over the old one, so a failure or a crash at any point leaves the old pair. The shared window list is not
    /// written. Review 9c, #7: a stopped run of a replaced routine is closed, so it can never go on.
    #[tokio::test]
    async fn a_routine_and_its_window_are_saved_together_or_not_at_all() {
        let (a, dir) = app_with("r10window", &Arc::new(Ear::default()), Slow(vec![]));
        let folder = hands_dir(&dir).join("routines");
        std::fs::create_dir_all(&folder).unwrap();
        let old = r#"{"name":"Form","values":[],"steps":[],"window":["old.exe","Old"]}"#;
        std::fs::write(folder.join("Form.json"), old).unwrap();
        let w = Some(Some(("notepad.exe".to_string(), "Notes".to_string())));
        let write = |text: &'static str| {
            let folder = folder.clone();
            move |n: String| {
                let f = folder.join(format!("{n}.json"));
                async move { std::fs::write(f, text).map_err(|e| e.to_string()) }
            }
        };
        // The steps written cannot take the window: nothing changes, no spare is left, the stopped run stays.
        a.keep_stopped("Form", vec![], Halt { task: "t".into(), step: 2, window: 1, why: "x".into(), unsure: false }, false);
        assert!(a.store_routine("Form", true, w.clone(), write("not json")).await.is_err());
        assert!(a.store_routine("Fresh", false, w.clone(), write("not json")).await.is_err());
        assert!(a.store_routine("Form", false, w.clone(), write("{}")).await.unwrap_err().contains("already a routine"));
        let names: Vec<_> = std::fs::read_dir(&folder).unwrap().flatten().map(|e| e.file_name()).collect();
        assert_eq!(names, ["Form.json"], "no new or spare routine is left");
        assert_eq!(std::fs::read_to_string(folder.join("Form.json")).unwrap(), old);
        assert!(lock(&a.halted).is_some());
        // A replacement carries its window in the same file; the stopped run of the old one is closed.
        a.store_routine("Form", true, w.clone(), write(r#"{"name":"Form"}"#)).await.unwrap();
        assert_eq!(a.routine_place("Form"), Some(("notepad.exe".into(), "Notes".into())));
        assert!(lock(&a.halted).is_none(), "the old run cannot go on with the new steps");
        // Review 9c, #7: the same routine named in other letter case (one file on Windows) also closes it.
        a.keep_stopped("Form", vec![], Halt { task: "t".into(), step: 2, window: 1, why: "x".into(), unsure: false }, false);
        a.store_routine("form", true, w.clone(), write(r#"{"name":"Form"}"#)).await.unwrap();
        assert!(lock(&a.halted).is_none(), "a case variant replaced the routine");
        assert!(!dir.join("routine-windows.json").exists(), "no second file to get out of step");
        // No window to save (an edit) keeps the one it had; no window at all is saved as none.
        a.store_routine("Form", true, None, write(r#"{"name":"Form"}"#)).await.unwrap();
        assert_eq!(a.routine_place("Form"), Some(("notepad.exe".into(), "Notes".into())));
        a.store_routine("Form", true, Some(None), write(r#"{"name":"Form"}"#)).await.unwrap();
        assert_eq!(a.routine_place("Form"), None);
        // A routine saved before: its window is still found in the old list.
        std::fs::write(folder.join("Old.json"), "{}").unwrap();
        std::fs::write(dir.join("routine-windows.json"), r#"{"Old":["a.exe","A"],"Form":["b.exe","B"]}"#).unwrap();
        assert_eq!(a.routine_place("Old"), Some(("a.exe".into(), "A".into())));
        assert_eq!(a.routine_place("old"), Some(("a.exe".into(), "A".into())), "named in other letter case");
        assert_eq!(a.routine_place("Form"), None, "a window in the file wins");
    }

    /// Review 9c, #6: a routine saved in a private window (known by its title) keeps no text through an edit.
    #[tokio::test]
    async fn an_edit_keeps_a_routines_private_title() {
        let (a, dir) = app_with("r12priv", &Arc::new(Ear::default()), Slow(vec![]));
        let folder = hands_dir(&dir).join("routines");
        std::fs::create_dir_all(&folder).unwrap();
        let step = json!({"place": {"Control": {"kind": "Edit", "name": "To", "automation_id": ""}}, "program": "chrome.exe",
            "window_class": "W", "automation_id": "", "step": {"action": {"SetText": ""}, "expect": {"TextIs": ""}}, "texts": [0, 0]});
        let r = json!({"name": "Mail", "values": [null], "steps": [step], "window": ["chrome.exe", "Inbox - Gmail"]});
        std::fs::write(folder.join("Mail.json"), r.to_string()).unwrap();
        let f = Some(Field { name: "To".into(), value: Some("x".into()) });
        assert!(a.routine_edit("Mail", vec![0], vec![f]).await.unwrap_err().contains("private"));
    }

    /// Review 9c, #10: Try it finds a step's control as replay does: one of that kind and name, never the first of two.
    #[test]
    fn try_it_finds_one_control_or_none() {
        let item = |n, name: &str| Item {
            n,
            kind: Kind::Button,
            name: name.into(),
            value: None,
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let all = [item(1, "Save"), item(2, "OK"), item(3, "OK"), item(4, "save")];
        assert_eq!(one_control(&all, Kind::Button, "Save").map(|c| c.n), Some(1));
        assert!(one_control(&all, Kind::Button, "OK").is_none(), "two of them");
        assert!(one_control(&all, Kind::Edit, "Save").is_none());
    }

    /// Review 6, #20: Hands is not there, so the routine lookup fails. No private field reaches
    /// the UI, history or the brain, and nothing runs.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_failed_routine_lookup_keeps_every_private_field_out() {
        let ear = Arc::new(Ear::default());
        let dir = std::env::temp_dir().join(format!("sc-app-routine-privacy-{}", std::process::id()));
        let seen = Arc::new(Mutex::new(vec![]));
        let b = App::at(dir.clone(), Box::new(Rec(seen.clone())), Box::new(ear.clone()));
        *lock(&b.model) = Some(("slow".into(), Arc::new(Slow(vec![(0, "The brain was asked.")]))));
        b.edit(|s| s.state.roles.insert("brain".into(), Some("slow".into())));
        b.ask("run Bench Note with Hi Sam secret; code 4471").await.unwrap();
        let events = lock(&seen).join("\n");
        let history = format!("{:?}", b.history.all());
        let said = format!("{:?}", lock(&ear.said));
        for leak in ["Sam secret", "4471"] {
            assert!(!events.contains(leak) && !history.contains(leak) && !said.contains(leak), "{leak}: {events}\n{history}");
        }
        assert!(events.contains("could not reach your saved routines") && !events.contains("brain was asked"), "{events}");
        assert!(history.contains("run Bench Note with your text"), "{history}");
        let _ = std::fs::remove_dir_all(dir);
    }
}
