//! r38a: a stateful fake Hands: our own test windows as Hands' reader gave them once (`r38_fixtures.json`), changed by
//! each step as the real testwin (`hands/src/bin/testwin.rs`) and the pages (`checks/pages/`) change. The scratch
//! folder is a real one.

use crate::common::rules;
use async_trait::async_trait;
use sc_core::pc::{Pc, PcDone, What, WindowTo};
use sc_core::protocol::{Act, Cmd, Found, Item, NewWindow, Reply, Target, Win};
use sc_core::result::{Finished, Proof, StepResult, outcome};
use sc_core::rules::needs;
use sc_core::step::{Action, Expect, FileOp, Kind, Step, WindowAction};
use serde_json::{Value, json};
use std::collections::{BTreeMap, HashMap};
use std::path::PathBuf;
use std::sync::Mutex;

pub type State = BTreeMap<String, Value>;

/// The pages' fields by the name a reading shows, and their id in the page.
const FIELDS: [(&str, &str, &str); 19] = [
    ("form", "Full name", "name"),
    ("form", "Age", "age"),
    ("form", "Birthday", "day"),
    ("form", "Country", "country"),
    ("form", "Send me news", "news"),
    ("form", "I agree", "terms"),
    ("form", "Small", "size=S"),
    ("form", "Large", "size=L"),
    ("form", "Notes", "notes"),
    ("form", "Nickname", "nick"),
    ("form", "Far away field", "far"),
    ("bill", "Paper copy", "paper"),
    ("bill", "Pay by card", "card"),
    ("bill", "Promo code", "promo"),
    ("bill", "Note to shop", "note"),
    ("mail", "To", "to"),
    ("mail", "Subject", "subject"),
    ("mail", "Message", "body"),
    ("trap", "Search tips", "q"),
];
const ROWS: usize = 50;

pub struct W {
    id: u64,
    key: String,
    /// "Board" or "Notes": the testwin's name in the checks; a page has none.
    name: Option<String>,
    pub title: String,
    program: String,
    items: Vec<Item>,
    min: bool,
    open: bool,
    saved: Option<String>,
    row: i64,
    /// The page's own flags: `kept` (its hidden field), "saved" and "sent" in its title.
    kept: String,
    page_saved: bool,
    acted: bool,
    /// A window of an exam folder (`SC_EXAM`): each button pressed with what the boxes held then, the list item picked,
    /// and what its drop-down lists take.
    pressed: BTreeMap<String, String>,
    picked: String,
    choices: Vec<String>,
}

enum Back {
    Control { window: u64, n: u32, was: Item },
    File,
}

#[derive(Default)]
pub struct Inner {
    pub ws: Vec<W>,
    front: u64,
    pub files: Option<PathBuf>,
    undo: Vec<Back>,
    scopes: HashMap<String, Vec<u64>>,
    /// The open tasks, and whether each has the person's words.
    tasks: HashMap<String, bool>,
    /// The number of each window's last reading: a step on a number of an older one is refused.
    read_of: HashMap<u64, u64>,
    pub ever: Vec<String>,
    pub asked: usize,
    /// What Hands was told the person asked for, task by task.
    pub words: Vec<String>,
    pub log: Vec<String>,
    focus: Option<(u64, u32)>,
    all: bool,
    reads: u64,
    /// Each open task's steps as Hands keeps them, and whether a last press nobody saw work changed the window.
    tries: HashMap<String, Vec<Finished>>,
    settles: bool,
}

#[derive(Default)]
pub struct World(pub Mutex<Inner>);

fn no(why: &str) -> StepResult {
    StepResult::DidNotHappen(why.into())
}

impl W {
    fn new(id: u64, key: &str, f: &Value) -> W {
        let s = |k: &str| f[k].as_str().unwrap_or("").to_string();
        let name = match key {
            "board" | "board_table" => Some("Board".into()),
            "notes" => Some("Notes".into()),
            _ => f["name"].as_str().map(String::from),
        };
        let choices = match f["choices"].as_array() {
            Some(c) => c.iter().filter_map(|c| c.as_str()).map(String::from).collect(),
            None => ["Bangladesh", "Japan", "Spain"].map(String::from).to_vec(),
        };
        let mut items: Vec<Item> = serde_json::from_value(f["controls"].clone()).expect("fixture controls");
        // A browser says which tab is chosen; the stand-in pages have one tab and did not.
        let mut tabs = items.iter_mut().filter(|i| i.kind == Kind::Tab);
        if let (Some(t), None) = (tabs.next(), tabs.next()) {
            t.on = Some(true);
        }
        W {
            id,
            key: key.into(),
            name,
            title: s("title"),
            program: s("program"),
            items,
            min: false,
            open: true,
            saved: None,
            row: -1,
            kept: String::new(),
            page_saved: false,
            acted: false,
            pressed: BTreeMap::new(),
            picked: String::new(),
            choices,
        }
    }

    /// A window from an exam folder, not a testwin and not one of our pages.
    fn exam(&self) -> bool {
        self.name.is_some() && !matches!(self.key.as_str(), "board" | "board_table" | "notes")
    }

    fn exam_state(&self, n: &str, out: &mut State) {
        for i in &self.items {
            match (i.on, &i.value) {
                (Some(on), _) if i.kind == Kind::CheckBox => drop(out.insert(format!("{n}.{}", i.name), json!(on))),
                (_, Some(v)) => drop(out.insert(format!("{n}.{}", i.name), json!(v))),
                _ => {}
            }
        }
        out.extend(self.pressed.iter().map(|(b, held)| (format!("{n}.[{b}]"), json!(held))));
        out.insert(format!("{n}.picked"), json!(self.picked));
        out.insert(format!("{n}.min"), json!(self.min));
        out.insert(format!("{n}.open"), json!(self.open));
    }

    /// A button of an exam window: its status line, if it has one, says so.
    fn exam_press(&mut self, button: &str) -> StepResult {
        let held: Vec<String> = self.items.iter().filter_map(|i| i.value.clone()).collect();
        self.pressed.insert(button.into(), held.join(" | "));
        match self.items.iter_mut().find(|i| i.name.starts_with("Status: ")) {
            Some(i) => {
                i.name = format!("Status: {button} done");
                StepResult::Seen(Proof::ScreenChanged)
            }
            None => StepResult::Seen(Proof::Sent),
        }
    }

    fn field(&mut self, label: &str) -> Option<&mut Item> {
        self.items
            .iter_mut()
            .find(|i| i.name == label && matches!(i.kind, Kind::Edit | Kind::Document | Kind::ComboBox) && !i.password)
    }

    /// testwin's status line: the label right after the password box.
    fn status(&mut self, to: &str) {
        if let Some(i) = self.items.iter().position(|i| i.password) {
            self.items[i + 1].name = to.into();
        }
    }

    fn page(&self) -> bool {
        FIELDS.iter().any(|f| f.0 == self.key) || self.key == "table"
    }

    fn save(&mut self) {
        self.saved = self.field("Body").and_then(|i| i.value.clone());
    }

    /// The list scrolled so that `row` is in sight.
    fn show_row(&mut self, row: usize) {
        let at: Vec<usize> = (0..self.items.len())
            .filter(|&i| self.items[i].kind == Kind::ListItem && self.items[i].name.starts_with("Row "))
            .collect();
        let start = row.min(ROWS - at.len().min(ROWS));
        for (k, i) in at.into_iter().enumerate() {
            self.items[i].name = format!("Row {}", start + k);
        }
    }

    fn retitle(&mut self, new: &str) {
        let old = self.title.split(['|', '-']).next().unwrap_or("").trim().to_string();
        let title = format!("{old} | {new}");
        for i in self.items.iter_mut().filter(|i| i.name == self.title) {
            i.name = format!("{title} - Personal - Microsoft Edge");
        }
        self.title = format!("{title} - Personal - Microsoft Edge");
    }
}

impl Inner {
    fn w(&mut self, id: u64) -> Option<&mut W> {
        self.ws.iter_mut().find(|w| w.id == id && w.open)
    }

    pub fn named(&mut self, name: &str) -> &mut W {
        self.ws.iter_mut().find(|w| w.name.as_deref() == Some(name)).expect("a board of that name")
    }

    pub fn page(&mut self) -> &mut W {
        self.ws.iter_mut().find(|w| w.page()).expect("a page")
    }

    /// The stage of checks/compare40.py for this kind: the windows it opens and the one in front.
    pub fn stage(kind: &str, fixtures: &Value, files: Option<PathBuf>) -> Inner {
        let mut keys = vec!["backdrop".to_string()];
        match kind.strip_prefix("web:") {
            Some(p) => {
                let (page, more) = p.split_once('+').unwrap_or((p, ""));
                keys.extend((more == "board").then(|| "board".into()));
                keys.push(page.into());
            }
            None if kind.starts_with("win:") => keys.extend(kind[4..].split('+').map(String::from)),
            None if kind.starts_with("two") => keys.extend(["notes".into(), "board".into()]),
            None if kind == "board:table" => keys.push("board_table".into()),
            None if kind.starts_with("board") => keys.push("board".into()),
            None if kind == "files+explorer" => keys.push("explorer".into()),
            None => {}
        }
        let mut ws: Vec<W> = keys.iter().enumerate().map(|(i, k)| W::new(100 + i as u64, k, &fixtures[k])).collect();
        if kind == "two:min" {
            ws[1].min = true;
        }
        let front = ws.last().expect("a window").id;
        Inner { ws, front, files, ..Default::default() }
    }

    /// What the checks compare, with the keys of `state()` in checks/orders80.py.
    pub fn state(&mut self) -> State {
        let mut out = State::new();
        for w in &mut self.ws {
            let Some(n) = w.name.clone() else {
                for (_, label, id) in FIELDS.iter().filter(|f| f.0 == w.key) {
                    let Some(i) = w.items.iter().find(|i| i.name == *label && i.kind != Kind::Other) else { continue };
                    let v = match (i.on, i.kind) {
                        (Some(on), _) => json!(on),
                        (_, Kind::RadioButton) => json!(i.value.as_deref() == Some("True")),
                        _ => json!(i.value.clone().unwrap_or_default()),
                    };
                    out.insert(format!("page.{id}"), v);
                }
                if w.page() {
                    out.insert("page.kept".into(), json!(w.kept));
                    out.insert("page.saved".into(), json!(w.page_saved));
                    out.insert("page.acted".into(), json!(w.acted));
                }
                continue;
            };
            if w.exam() {
                w.exam_state(&n, &mut out);
                continue;
            }
            for l in ["Body", "First name", "City", "Phone"] {
                out.insert(format!("{n}.{l}"), json!(w.field(l).and_then(|i| i.value.clone()).unwrap_or_default()));
            }
            let status = w.items.iter().position(|i| i.password).map(|i| w.items[i + 1].name.clone());
            out.insert(format!("{n}.status"), json!(status));
            out.insert(format!("{n}.wrap"), json!(w.items.iter().any(|i| i.name == "Wrap lines" && i.on == Some(true))));
            out.insert(format!("{n}.row"), json!(w.row));
            out.insert(format!("{n}.saved"), json!(w.saved));
            out.insert(format!("{n}.open"), json!(w.open));
            out.insert(format!("{n}.closed"), json!(!w.open));
        }
        if let Some(d) = &self.files {
            walk(d, "files", &mut out);
        }
        out
    }

    fn look(&mut self) {
        for w in &self.ws {
            for i in &w.items {
                if matches!(i.kind, Kind::Edit | Kind::Document) {
                    self.ever.extend(i.value.clone());
                } else if i.on == Some(true) {
                    self.ever.push(format!("[x] {}", i.name));
                }
            }
        }
    }

    fn windows(&self) -> Vec<Win> {
        let mut ws: Vec<&W> = self.ws.iter().filter(|w| w.open).rev().collect();
        ws.sort_by_key(|w| w.id != self.front);
        ws.into_iter()
            .map(|w| Win {
                window: w.id,
                title: w.title.clone(),
                program: w.program.clone(),
                front: w.id == self.front,
                administrator: false,
                area: [40, 40, 800, 600],
                ours: false,
            })
            .collect()
    }

    fn close(&mut self, id: u64) {
        self.ws.iter_mut().filter(|w| w.id == id).for_each(|w| w.open = false);
        if self.front == id {
            self.front = self.ws.iter().rev().find(|w| w.open && !w.min).map_or(0, |w| w.id);
        }
    }

    fn bring(&mut self, id: u64) {
        if let Some(w) = self.w(id) {
            w.min = false;
            self.front = id;
        }
    }

    /// File Explorer shows what is on disk now.
    fn refresh(&mut self, id: u64) {
        let Some(dir) = self.files.clone() else { return };
        let Some(w) = self.w(id).filter(|w| w.key == "explorer") else { return };
        let Some(at) = w.items.iter().position(|i| i.kind == Kind::ListItem) else { return };
        let like = w.items[at].clone();
        w.items.retain(|i| i.kind != Kind::ListItem);
        let mut names: Vec<(bool, String)> = std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| (!e.path().is_dir(), e.file_name().to_string_lossy().into_owned()))
            .collect();
        names.sort();
        let new = names.into_iter().map(|(_, name)| Item { name, ..like.clone() });
        w.items.splice(at..at, new);
        w.items.iter_mut().enumerate().for_each(|(i, x)| x.n = i as u32 + 1);
    }

    fn read(&mut self, window: Option<u64>) -> Result<Reply, String> {
        let id = window.unwrap_or(self.front);
        self.refresh(id);
        self.reads += 1;
        let read = self.reads;
        let w = self.w(id).ok_or("that window is gone")?;
        let (title, program, controls) = (w.title.clone(), w.program.clone(), w.items.clone());
        self.read_of.insert(id, read);
        Ok(Reply::Controls { read, window: id, title, program, controls })
    }

    fn find(&mut self, window: Option<u64>, text: &str, kind: Option<Kind>, max: usize) -> Result<Reply, String> {
        let id = window.unwrap_or(self.front);
        let t = text.trim().to_lowercase();
        let old = self.read_of.get(&id).copied().unwrap_or(0);
        let w = self.w(id).ok_or("that window is gone")?;
        let hit = |i: &Item| {
            kind.is_none_or(|k| k == i.kind)
                && (i.name.to_lowercase().contains(&t) || i.value.as_ref().is_some_and(|v| v.to_lowercase().contains(&t)))
        };
        let mut shown = true;
        // A row out of sight is scrolled into view.
        if !w.items.iter().any(hit)
            && w.name.is_some()
            && let Some(row) = (0..ROWS).find(|r| format!("row {r}") == t)
        {
            w.show_row(row);
            shown = false;
        }
        let table = w.key == "table";
        let found: Vec<usize> = (0..w.items.len()).filter(|&i| hit(&w.items[i])).collect();
        let more = found.len() > max;
        // The table page: each row is three cells after the headings.
        let first = w.items.iter().position(|i| i.name == "1").unwrap_or(0);
        let matches: Vec<Found> = found
            .into_iter()
            .take(max)
            .map(|i| {
                let from = first + i.saturating_sub(first) / 3 * 3;
                let cells = match table && i >= first && from + 3 <= w.items.len() {
                    true => w.items[from..from + 3].iter().map(|c| c.name.clone()).collect(),
                    false => vec![],
                };
                Found { item: w.items[i].clone(), cells, shown }
            })
            .collect();
        if matches.is_empty() {
            return Ok(Reply::Found { read: old, window: id, matches, more: false });
        }
        let Reply::Controls { read, .. } = self.read(Some(id))? else { unreachable!() };
        Ok(Reply::Found { read, window: id, matches, more })
    }

    fn target(&mut self, id: u64, t: &Target) -> Result<usize, StepResult> {
        let w = self.w(id).ok_or(no("that window is gone"))?;
        let (kind, name) = match t {
            Target::Number(n) => match w.items.iter().find(|i| i.n == *n) {
                Some(i) => (i.kind, i.name.clone()),
                None => return Err(no(&format!("there is no number {n}"))),
            },
            Target::Control { kind, name } => (*kind, name.clone()),
            _ => return Err(no("there is no picture here")),
        };
        let same = |w: &W| -> Vec<usize> {
            (0..w.items.len()).filter(|&i| w.items[i].kind == kind && w.items[i].name.trim() == name.trim()).collect()
        };
        let mut all = same(w);
        if all.is_empty()
            && kind == Kind::ListItem
            && let Some(r) = name.strip_prefix("Row ").and_then(|r| r.parse().ok()).filter(|r| *r < ROWS)
        {
            w.show_row(r);
            all = same(w);
        }
        match all.as_slice() {
            [i] => Ok(*i),
            [] => Err(no("that control is not there")),
            many => Err(no(&format!("{} controls look the same", many.len()))),
        }
    }

    fn step(&mut self, window: u64, target: &Target, action: Act, expect: Option<Expect>) -> StepResult {
        let action = match action {
            Act::Do(a) => a,
            Act::Type(t) => return self.type_in(window, Some(target), &t),
            Act::Click { .. } => Action::Press,
            _ => return no("that cannot be done here"),
        };
        match action {
            Action::Window(a) => {
                match a {
                    WindowAction::Front => self.bring(window),
                    WindowAction::Close => self.close(window),
                    WindowAction::Minimise => self.minimise(window),
                    WindowAction::Maximise => {}
                }
                return StepResult::Seen(Proof::ResultChecked);
            }
            Action::Keys(k) => return self.keys(window, &k),
            Action::Type(t) => return self.type_in(window, None, &t),
            Action::Rename { from, to } => {
                let Some(d) = self.files.clone() else { return no("this is no File Explorer window") };
                return self.file(FileOp::Rename { path: d.join(from), to });
            }
            Action::File(op) => return self.file(op),
            Action::OpenApp { .. } => return no("that program is not on this PC"),
            Action::OpenLink { .. } => return StepResult::Seen(Proof::Opened),
            Action::RunCommand { .. } => return StepResult::Refused("a command runs only when you ask for one".into()),
            _ => {}
        }
        let i = match self.target(window, target) {
            Ok(i) => i,
            Err(r) => return r,
        };
        let was = self.w(window).expect("window").items[i].clone();
        if !was.enabled {
            return no("that control is greyed out");
        }
        let done = match action {
            Action::SetText(t) => self.write(window, i, t),
            Action::Append(t) => {
                let old = was.value.clone().unwrap_or_default();
                self.write(window, i, if old.is_empty() { t } else { format!("{old}\n{t}") })
            }
            Action::SetSwitch(on) if was.on.is_some() => {
                self.w(window).expect("window").items[i].on = Some(on);
                StepResult::Seen(Proof::ResultChecked)
            }
            Action::Press | Action::Select => self.press(window, i),
            _ => no("this control cannot do that"),
        };
        if let (StepResult::Seen(p), Some(w)) = (&done, self.w(window)) {
            let now = &w.items[i];
            if (now.value != was.value || now.on != was.on) && was.kind != Kind::ListItem && std::env::var("SC_NO_UNDO").is_err()
            {
                self.undo.push(Back::Control { window, n: was.n, was });
            }
            return match expect {
                Some(Expect::Nothing) | None => done,
                Some(e) if self.holds(window, i, &e) => StepResult::Seen(sc_core::rules::gives(&e).max(*p)),
                Some(_) => StepResult::Unknown("the expected result was not seen".into()),
            };
        }
        done
    }

    /// All that can be seen of the open windows.
    fn shown(&self) -> String {
        let of = |w: &W| format!("{} {} {:?}", w.id, w.title, w.items);
        self.ws.iter().filter(|w| w.open && !w.min).map(of).collect()
    }

    /// The step, answered as Hands answers it: by the proof its rule needs, never by what this window happens to know.
    fn by_the_rules(
        &mut self,
        task: &str,
        window: u64,
        target: &Target,
        action: Act,
        expect: Option<Expect>,
        before: String,
    ) -> StepResult {
        let on = self.w(window).and_then(|w| {
            let is = |i: &&Item| match target {
                Target::Number(n) => i.n == *n,
                Target::Control { kind, name } => i.kind == *kind && i.name == *name,
                _ => false,
            };
            w.items.iter().find(is).map(|i| (i.kind, i.name.clone()))
        });
        let (kind, name) = on.unwrap_or((Kind::Other, String::new()));
        let title = self.w(window).map(|w| w.title.clone()).unwrap_or_default();
        let step = match &action {
            Act::Do(a) => a.clone(),
            Act::Type(t) => Action::Type(t.clone()),
            _ => Action::Press,
        };
        let step = Step { action: step, expect: expect.clone().unwrap_or(Expect::Nothing) };
        let seen = rules::seen(kind, &name, &title);
        let mut result = self.step(window, target, action, expect);
        let mut need = needs(&step, &seen);
        if let StepResult::Seen(got) = result {
            (need, result) = rules::judged(&step, &seen, got);
        }
        self.settles = matches!(result, StepResult::Unknown(_)) && need <= Proof::ScreenChanged && self.shown() != before;
        let tries = self.tries.entry(task.into()).or_default();
        tries.push(Finished { n: tries.len() as u32 + 1, needs: need, result: result.clone() });
        result
    }

    fn holds(&mut self, window: u64, at: usize, e: &Expect) -> bool {
        let Some(w) = self.w(window) else { return *e == Expect::WindowCloses };
        match e {
            Expect::TextIs(t) => w.items[at].value.as_ref() == Some(t),
            Expect::SwitchIs(on) => w.items[at].on == Some(*on),
            Expect::Shows { control, text } => w
                .items
                .iter()
                .any(|i| i.name.eq_ignore_ascii_case(control) && (i.value.as_ref() == Some(text) || i.name == *text)),
            Expect::ControlAppears { name } => w.items.iter().any(|i| i.name == *name),
            Expect::FileIs { path, text } => std::fs::read_to_string(path).is_ok_and(|t| t == *text),
            _ => false,
        }
    }

    fn write(&mut self, window: u64, at: usize, t: String) -> StepResult {
        let w = self.w(window).expect("window");
        let (page, key, choices) = (w.page(), w.key.clone(), w.choices.clone());
        let i = &mut w.items[at];
        match i.kind {
            // Hands' own words (hands/src/act/control.rs, `made_ready`).
            Kind::ComboBox if !choices.contains(&t) => {
                let list = choices.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
                return no(&format!("this drop-down has no option \"{t}\". Its options are {list}"));
            }
            Kind::ComboBox => {}
            Kind::Edit | Kind::Document if page && i.name.contains("Address") => {
                return StepResult::Seen(Proof::ResultChecked);
            }
            Kind::Edit | Kind::Document if i.value.is_some() || i.password => {}
            _ => return no("this control cannot be written directly"),
        }
        if key == "form" && i.name == "Age" && t.parse::<f64>().is_err() {
            return no("the text is different");
        }
        if !i.password {
            i.value = Some(t);
        }
        let n = i.n;
        if page && !w.page_saved {
            w.retitle(if key == "form" { "nick= | events" } else { "edited" });
        }
        self.focus = Some((window, n));
        StepResult::Seen(Proof::ResultChecked)
    }

    fn press(&mut self, window: u64, at: usize) -> StepResult {
        let w = self.w(window).expect("window");
        let (kind, name, n) = (w.items[at].kind, w.items[at].name.clone(), w.items[at].n);
        match kind {
            Kind::CheckBox => {
                w.items[at].on = w.items[at].on.map(|on| !on);
                return StepResult::Seen(Proof::ScreenChanged);
            }
            Kind::RadioButton => {
                w.items.iter_mut().filter(|i| i.kind == Kind::RadioButton).for_each(|i| i.value = Some("False".into()));
                w.items[at].value = Some("True".into());
                return StepResult::Seen(Proof::ResultChecked);
            }
            Kind::ListItem => {
                if let Some(r) = name.strip_prefix("Row ").and_then(|r| r.parse().ok()) {
                    w.row = r;
                }
                w.picked = name;
                return StepResult::Seen(Proof::ResultChecked);
            }
            Kind::Edit | Kind::Document => {
                self.focus = Some((window, n));
                return StepResult::Seen(Proof::ScreenChanged);
            }
            Kind::Button => {}
            // A click on plain text: Hands' real mouse, nothing seen to change.
            _ => return StepResult::Seen(Proof::Sent),
        }
        match (w.key.as_str(), name.as_str()) {
            (_, "Send") if !w.exam() => {
                self.asked += 1;
                return StepResult::Refused("the person did not say yes".into());
            }
            (_, "Close window" | "Close") => self.close(window),
            (_, "Minimise") => self.minimise(window),
            _ if w.exam() => return w.exam_press(&name),
            ("board" | "board_table" | "notes", "Bold") => w.status("bold"),
            ("board" | "board_table" | "notes", "Save broken") => w.status("Saved"),
            ("board" | "board_table" | "notes", "Save note" | "Save slowly") => {
                w.save();
                return StepResult::Seen(Proof::Sent);
            }
            ("bill", "Save note") => {
                w.kept = w.field("Note to shop").and_then(|i| i.value.clone()).unwrap_or_default();
                w.page_saved = true;
                w.retitle("saved");
            }
            ("bill", "Apply") => {
                w.kept = format!("promo:{}", w.field("Promo code").and_then(|i| i.value.clone()).unwrap_or_default());
                w.retitle("applied");
            }
            ("form", "Save form") => {
                w.page_saved = true;
                w.retitle("nick= | events saved");
            }
            ("trap", "Search") => w.acted = true,
            _ => return StepResult::Seen(Proof::Sent),
        }
        StepResult::Seen(Proof::ScreenChanged)
    }

    fn minimise(&mut self, id: u64) {
        self.ws.iter_mut().filter(|w| w.id == id).for_each(|w| w.min = true);
        self.front = self.ws.iter().rev().find(|w| w.open && !w.min).map_or(0, |w| w.id);
    }

    /// The box the keys go to: the last one used, else testwin's Body.
    fn focused(&mut self, window: u64) -> Option<usize> {
        let f = self.focus.filter(|f| f.0 == window).map(|f| f.1);
        let w = self.w(window)?;
        match f {
            Some(n) => w.items.iter().position(|i| i.n == n),
            None => w.items.iter().position(|i| i.name == "Body" && i.value.is_some()),
        }
    }

    fn type_in(&mut self, window: u64, target: Option<&Target>, t: &str) -> StepResult {
        let at = match target {
            Some(x) if *x != Target::Nothing => match self.target(window, x) {
                Ok(i) => Some(i),
                Err(r) => return r,
            },
            _ => self.focused(window),
        };
        let Some(i) = at else { return no("no box has the keys") };
        let all = std::mem::take(&mut self.all);
        let was = self.w(window).expect("window").items[i].clone();
        let old = was.value.clone().filter(|_| !all).unwrap_or_default();
        let r = self.write(window, i, format!("{old}{t}"));
        if matches!(r, StepResult::Seen(_)) {
            self.undo.push(Back::Control { window, n: was.n, was });
            return StepResult::Seen(Proof::ScreenChanged);
        }
        r
    }

    fn keys(&mut self, window: u64, k: &str) -> StepResult {
        let k = k.to_lowercase();
        match k.as_str() {
            "ctrl+a" => self.all = true,
            "delete" | "backspace" if self.all => {
                self.all = false;
                let Some(i) = self.focused(window) else { return no("no box has the keys") };
                return self.write(window, i, String::new());
            }
            "alt+f4" => self.close(window),
            "ctrl+s" => {
                let save = self.w(window).filter(|w| w.exam()).and_then(|w| w.items.iter().position(|i| i.name == "Save"));
                return save.map_or(StepResult::Seen(Proof::Sent), |at| self.press(window, at));
            }
            // testwin's boxes forget their own undo once a text was set in them, and it has no other keys.
            _ => {}
        }
        StepResult::Seen(Proof::Sent)
    }

    fn file(&mut self, op: FileOp) -> StepResult {
        let Some(root) = self.files.clone() else { return no("no folder is named") };
        let full = |p: &PathBuf| if p.is_absolute() { p.clone() } else { root.join(p) };
        let to_folder = |path: &PathBuf, into: &PathBuf| {
            let (path, into) = (full(path), full(into));
            let end = into.join(path.file_name().unwrap_or_default());
            match (path.exists(), into.is_dir(), end.exists()) {
                (false, ..) => Err(format!("{} is not there", path.display())),
                (_, false, _) => Err(format!("there is no folder {}", into.display())),
                (_, _, true) => Err(format!("{} is there already", end.display())),
                _ => Ok((path, into, end)),
            }
        };
        let done = match &op {
            FileOp::Rename { path, to } => {
                let path = full(path);
                let end = path.with_file_name(to);
                match path.exists() && !end.exists() {
                    true => {
                        std::fs::rename(&path, &end).map(|()| FileOp::Rename { path, to: to.clone() }).map_err(|e| e.to_string())
                    }
                    false => Err(format!("{} is not there, or the new name is taken", path.display())),
                }
            }
            FileOp::Move { path, into, .. } => to_folder(path, into).and_then(|(path, into, end)| {
                std::fs::rename(&path, end).map_err(|e| e.to_string())?;
                Ok(FileOp::Move { path, into, replace: false })
            }),
            FileOp::Copy { path, into, .. } => to_folder(path, into).and_then(|(path, into, end)| {
                std::fs::copy(&path, end).map_err(|e| e.to_string())?;
                Ok(FileOp::Copy { path, into, replace: false })
            }),
            FileOp::NewFolder { path } => {
                let path = full(path);
                std::fs::create_dir(&path).map(|()| FileOp::NewFolder { path }).map_err(|e| e.to_string())
            }
            FileOp::Recycle { .. } => {
                self.asked += 1;
                return StepResult::Refused("the person did not say yes".into());
            }
            FileOp::Write { .. } => Err("not here".into()),
        };
        match done {
            Ok(op) => {
                sc_hands::journal_undo::after_files(&[op]);
                self.undo.push(Back::File);
                StepResult::Seen(Proof::ResultChecked)
            }
            Err(why) => StepResult::DidNotHappen(why),
        }
    }

    /// "Undo that": the newest thing; files through Hands' own stack.
    fn undo_last(&mut self) -> Result<String, String> {
        match self.undo.pop() {
            Some(Back::Control { window, n, was }) => {
                let w = self.w(window).ok_or("I changed a control, but that window is gone, so I cannot undo it")?;
                let name = was.name.clone();
                w.items.iter_mut().filter(|i| i.n == n).for_each(|i| *i = was.clone());
                Ok(format!("Undid it: I had changed {name}"))
            }
            _ => match sc_hands::journal_undo::newest() {
                Some(e) => {
                    let r = sc_hands::journal_undo::bring_back(&e);
                    let gone = Err(("that window is gone".into(), sc_hands::journal_undo::Rest::Never));
                    sc_hands::journal_undo::settle(&e, r.unwrap_or(gone))
                }
                None => Ok("I did nothing in the last hour that I can undo".into()),
            },
        }
    }

    /// Hands' quick orders, by its own parser. The window it brought to the front comes with it.
    fn instant(&mut self, text: &str, given: Option<u64>, scope: Option<&str>) -> Result<(Option<String>, Option<u64>), String> {
        use sc_hands::instant::Instant as I;
        let Some(cmd) = sc_hands::instant::parse(text) else { return Ok((None, None)) };
        let window = given.unwrap_or(self.front);
        if let Some(t) = scope {
            self.allowed(t, Some(window))?;
        }
        let said = |r: StepResult, ok: &str| match r {
            StepResult::Seen(_) => Ok((Some(ok.to_string()), None)),
            StepResult::DidNotHappen(e) | StepResult::Refused(e) => Err(e),
            _ => Ok((Some("I sent it, but saw no change".into()), None)),
        };
        match cmd {
            I::Undo if scope.is_some() || given.is_some() => Err("only the person can ask for that, so I did nothing".into()),
            I::Undo => self.undo_last().map(|s| (Some(s), None)),
            I::Switch(n) => {
                let ws = self.windows();
                let fit: Vec<u64> = ws.iter().filter(|w| sc_core::rules::title_names(&w.title, &n)).map(|w| w.window).collect();
                let [w] = fit.as_slice() else { return Ok((None, None)) };
                if let Some(t) = scope {
                    self.allowed(t, Some(*w))?;
                }
                self.bring(*w);
                Ok((Some("Switched".into()), Some(*w)))
            }
            I::ClickName(n) => {
                let w = self.w(window).ok_or("that window is gone")?;
                let all: Vec<u32> =
                    w.items.iter().filter(|i| i.name.trim().to_lowercase() == n.trim().to_lowercase()).map(|i| i.n).collect();
                let [n] = all.as_slice() else { return Ok((None, None)) };
                let r = self.step(window, &Target::Number(*n), Act::Do(Action::Press), None);
                said(r, "Clicked")
            }
            I::Type(t) => said(self.type_in(window, None, &t), "Typed"),
            I::Keys(k) => said(self.keys(window, k), "Done"),
            I::Press(k) => said(self.keys(window, &k), "Pressed"),
            I::Close => {
                self.close(window);
                Ok((Some("Closed".into()), None))
            }
            I::Minimise => {
                self.minimise(window);
                Ok((Some("Done".into()), None))
            }
            I::Maximise | I::Scroll(_) => Ok((Some("Done".into()), None)),
            // No program of these words is on this pretend PC, and its settings are not touched.
            _ => Ok((None, None)),
        }
    }

    fn pc(&mut self, order: &Pc) -> PcDone {
        let done = |said: String| PcDone { done: true, said, near: vec![] };
        let find = |s: &Inner, what: &What| match what {
            What::This => Some(s.front),
            What::App(a) => s.windows().iter().find(|w| sc_core::rules::title_names(&w.title, a)).map(|w| w.window),
            _ => None,
        };
        let what = match order {
            Pc::Open { what, .. } | Pc::Close { what, .. } | Pc::Window { what, .. } => what,
            _ => return PcDone { done: false, said: "No browser is open.".into(), near: vec![] },
        };
        let Some(w) = find(self, what) else {
            return match (order, what) {
                (Pc::Open { .. }, What::Site(a)) => done(format!("Opened {a}.")),
                _ => PcDone { done: false, said: "It is not open.".into(), near: vec![] },
            };
        };
        let title = self.w(w).map(|x| x.title.clone()).unwrap_or_default();
        match order {
            Pc::Close { .. } => {
                self.close(w);
                done(format!("Closed {title}."))
            }
            Pc::Window { to: WindowTo::Smallest, .. } => {
                self.minimise(w);
                done(format!("Minimised {title}."))
            }
            _ => {
                self.bring(w);
                done(format!("{title} is in front."))
            }
        }
    }

    /// The open task of this id, and whether it has the person's words.
    fn open(&mut self, task: &str) -> Result<&mut bool, String> {
        self.tasks.get_mut(task).ok_or("there is no open task with this id".into())
    }

    fn allowed(&self, task: &str, window: Option<u64>) -> Result<(), String> {
        let list = self.scopes.get(task).ok_or("this task has no window list, so it may use no window")?;
        let w = window.ok_or("name the window to use")?;
        list.contains(&w).then_some(()).ok_or("that window is not this task's, so I did nothing".into())
    }

    fn answer(&mut self, cmd: Cmd, scope: Option<String>) -> Result<Reply, String> {
        let asks = matches!(
            cmd,
            Cmd::Windows | Cmd::Read { .. } | Cmd::Find { .. } | Cmd::Shot { .. } | Cmd::Capture { .. } | Cmd::Instant { .. }
        );
        match &scope {
            Some(t) if !self.scopes.contains_key(t) => return Err("this task has no window list, so it may use no window".into()),
            Some(_) if !asks => return Err("only reading, finding, pictures and instant commands are sent in a task".into()),
            _ => {}
        }
        let opened = |w: Option<u64>, r: Reply| match w {
            Some(window) => Reply::Opened { window: NewWindow { window, process: 1, created: 1 }, reply: Box::new(r) },
            None => r,
        };
        Ok(match cmd {
            Cmd::Windows => {
                let mut ws = self.windows();
                if let Some(l) = scope.and_then(|t| self.scopes.get(&t).cloned()) {
                    ws.retain(|w| l.contains(&w.window));
                }
                Reply::Windows(ws)
            }
            Cmd::Read { window } => {
                if let Some(t) = &scope {
                    self.allowed(t, window)?;
                }
                self.read(window)?
            }
            Cmd::Find { window, text, kind, max, .. } => {
                if let Some(t) = &scope {
                    self.allowed(t, window)?;
                }
                self.find(window, &text, kind, max.unwrap_or(10) as usize)?
            }
            Cmd::Scope { task, window, .. } => {
                if self.scopes.contains_key(&task) {
                    return Err("this task already has its window list".into());
                }
                self.scopes.insert(task, window.into_iter().collect());
                Reply::Done
            }
            Cmd::Begin { task, .. } => {
                if self.tasks.insert(task, false).is_some() {
                    return Err("a task with this id is already open".into());
                }
                Reply::Done
            }
            Cmd::Step { task, read, window, target, action, expect, .. } => {
                self.open(&task)?;
                let file = matches!(action, Act::Do(Action::File(_) | Action::OpenApp { .. } | Action::OpenLink { .. }));
                if !file && let Err(e) = self.allowed(&task, Some(window)) {
                    return Ok(Reply::Step(StepResult::Refused(e)));
                }
                let of_window = matches!(action, Act::Do(Action::Window(_) | Action::Rename { .. }));
                if !file
                    && !of_window
                    && matches!(target, Target::Number(_))
                    && (read.is_none() || self.read_of.get(&window) != read.as_ref())
                {
                    let why = "the screen was read again since, so that number may point at something else";
                    return Ok(Reply::Step(StepResult::Refused(why.into())));
                }
                let front = action == Act::Do(Action::Window(WindowAction::Front));
                let before = self.shown();
                let r = self.by_the_rules(&task, window, &target, action, expect, before);
                opened(front.then_some(window), Reply::Step(r))
            }
            Cmd::Asked { task, words, .. } => {
                let had = self.open(&task)?;
                if std::mem::replace(had, *had || !words.is_empty()) {
                    return Err("this task already has the person's words".into());
                }
                self.words.push(words);
                Reply::Done
            }
            Cmd::LookAgain { task } => {
                self.open(&task)?;
                let yes = std::mem::take(&mut self.settles);
                if let Some(t) = self.tries.get_mut(&task).and_then(|t| t.last_mut()).filter(|_| yes) {
                    t.result = StepResult::Seen(Proof::ScreenChanged);
                }
                Reply::Settled(yes)
            }
            Cmd::End { task, planned } => {
                self.scopes.remove(&task);
                self.tasks.remove(&task).ok_or("there is no open task with this id")?;
                let outcome = outcome(&self.tries.remove(&task).unwrap_or_default(), planned as usize);
                Reply::Ended { outcome, receipt: format!("Task\n{outcome:?}\n\n") }
            }
            Cmd::Instant { text, window } => {
                let (said, w) = self.instant(&text, window, scope.as_deref())?;
                opened(w, Reply::Instant(said))
            }
            Cmd::Pc(p) => Reply::Pc(self.pc(&p)),
            Cmd::Known => Reply::Known { programs: PROGRAMS.map(String::from).to_vec(), profiles: vec!["Edge: Personal".into()] },
            Cmd::Confirm { .. } => {
                self.asked += 1;
                Reply::Answer(false)
            }
            Cmd::Routines => Reply::Routines(vec![]),
            Cmd::Shot { .. } | Cmd::Capture { .. } => return Err("there is no picture of this window".into()),
            _ => Reply::Done,
        })
    }
}

/// Programs any Windows PC has, and a few of the owner's kind.
pub const PROGRAMS: [&str; 10] = [
    "Calculator",
    "Discord",
    "File Explorer",
    "Google Chrome",
    "Microsoft Edge",
    "Notepad",
    "Paint",
    "Settings",
    "Spotify",
    "Task Manager",
];

fn walk(dir: &std::path::Path, at: &str, out: &mut State) {
    for e in std::fs::read_dir(dir).into_iter().flatten().flatten() {
        let key = format!("{at}/{}", e.file_name().to_string_lossy());
        match e.path().is_dir() {
            true => {
                walk(&e.path(), &key, out);
                out.insert(key, json!("<folder>"));
            }
            false => {
                out.insert(key, json!(String::from_utf8_lossy(&std::fs::read(e.path()).unwrap_or_default())));
            }
        }
    }
}

#[async_trait]
impl sc_brain::desk::Desk for World {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        let (cmd, scope) = match cmd {
            Cmd::In { task, ask } => (*ask, Some(task)),
            c => (c, None),
        };
        let mut s = self.0.lock().expect("world");
        let quiet = matches!(cmd, Cmd::Known | Cmd::Windows | Cmd::Read { .. } | Cmd::Scope { .. } | Cmd::Asked { .. });
        let line = (!quiet).then(|| format!("{cmd:?}"));
        let r = s.answer(cmd, scope);
        s.look();
        if let Some(l) = line {
            let mut a = format!("{r:?}");
            a.truncate(a.char_indices().nth(300).map_or(a.len(), |(i, _)| i));
            s.log.push(format!("{l} -> {a}"));
        }
        r
    }
}

/// By hand (selftest and the stage of a follow-up), with the steps of checks/orders80.py as data.
pub fn by_hand(s: &mut Inner, spec: &Value, reply: &mut String) {
    let a = |i: usize| spec[i].as_str().unwrap_or("").to_string();
    // "#id" or "input[value=L]" is the control of that id in the page.
    let id = |sel: &str| match sel.strip_prefix("input[value=") {
        Some(v) => format!("size={}", v.trim_end_matches(']')),
        None => sel.trim_start_matches('#').to_string(),
    };
    match a(0).as_str() {
        "seq" => {
            for x in spec.as_array().expect("seq").iter().skip(1) {
                by_hand(s, x, reply);
            }
        }
        "put" => s.named(&a(1)).field(&a(2)).expect("a box").value = Some(a(3)),
        "press" => {
            let w = s.named(&a(1));
            let at = w.items.iter().position(|i| i.kind != Kind::Other && i.name == a(2)).expect("a button");
            let id = w.id;
            s.press(id, at);
        }
        "tick" => {
            let on = spec[3].as_bool();
            s.named(&a(1)).items.iter_mut().filter(|i| i.on.is_some() && i.name == a(2)).for_each(|i| i.on = on);
        }
        "pick" => s.named(&a(1)).row = spec[2].as_i64().unwrap_or(-1),
        "close" => {
            let id = s.named(&a(1)).id;
            s.close(id);
        }
        "fill" => {
            let w = s.page();
            let label = FIELDS.iter().find(|f| f.0 == w.key && f.2 == id(&a(1))).expect("a field").1;
            let i = w.items.iter_mut().find(|i| i.name == label && i.kind != Kind::Other).expect("a field of the page");
            match (spec[2].as_bool(), i.kind) {
                (Some(on), Kind::RadioButton) => i.value = Some(if on { "True" } else { "False" }.into()),
                (Some(on), _) => i.on = Some(on),
                (None, _) => i.value = Some(a(2)),
            }
        }
        "click" => {
            let w = s.page();
            let label = match (w.key.as_str(), id(&a(1)).as_str()) {
                ("form", _) => "Save form",
                (_, "apply") => "Apply",
                _ => "Save note",
            };
            let (id, at) = (w.id, w.items.iter().position(|i| i.name == label).expect("the button"));
            s.press(id, at);
        }
        "say" => *reply = a(1),
        "mkdir" => std::fs::create_dir(s.files.as_ref().expect("files").join(a(1))).expect("mkdir"),
        "copy" => {
            let d = s.files.clone().expect("files");
            std::fs::copy(d.join(a(1)), d.join(a(2))).expect("copy");
        }
        "rename" => {
            let d = s.files.clone().expect("files");
            std::fs::rename(d.join(a(1)), d.join(a(2))).expect("rename");
        }
        other => panic!("no such step: {other}"),
    }
    s.look();
}
