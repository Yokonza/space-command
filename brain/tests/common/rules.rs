//! A pretend window that answers by the rules Hands itself uses (`sc_core::rules::{needs, gives}`, as `keep` and
//! `look_again` in hands/src/act.rs do; `sc_core::result::outcome` at the end), never by a made-up proof.
use async_trait::async_trait;
use sc_brain::desk::{Desk, FakeDesk};
use sc_core::protocol::{Act, Cmd, Item, Reply, Target};
use sc_core::result::{Finished, Outcome, Proof, SENT_ONLY, StepResult, outcome};
use sc_core::rules::{gives, needs};
use sc_core::step::{Action, Expect, Kind, Seen, Step};
use std::sync::Mutex;

pub fn item(n: u32, kind: Kind, name: &str, value: Option<&str>, on: Option<bool>) -> Item {
    Item { n, kind, name: name.into(), value: value.map(String::from), area: [0, 0, 10, 10], enabled: true, on, password: false }
}

/// What Hands knows of the control a step is for.
pub fn seen(kind: Kind, name: &str, title: &str) -> Seen {
    Seen {
        program: "app.exe".into(),
        process: 1,
        window: 7,
        window_title: title.into(),
        window_class: "W".into(),
        kind,
        name: name.into(),
        automation_id: String::new(),
        runtime_id: vec![],
        password: false,
        administrator: false,
        in_start_menu: false,
    }
}

/// The proof the step needs, and Hands' answer when `got` was seen.
pub fn judged(step: &Step, seen: &Seen, got: Proof) -> (Proof, StepResult) {
    let need = needs(step, seen);
    let less = || format!("{SENT_ONLY}: only \"{got:?}\" was seen, and this step needs \"{need:?}\"");
    (need, if got >= need { StepResult::Seen(got) } else { StepResult::Unknown(less()) })
}

#[derive(Default)]
pub struct Rules {
    pub desk: FakeDesk,
    /// The window never shows a change after a press or a key.
    pub stuck: bool,
    /// A press on the first name shows this control.
    pub shows: Vec<(String, Item)>,
    /// What Hands was made to do, in order.
    pub log: Mutex<Vec<String>>,
    pub tries: Mutex<Vec<Finished>>,
    pub waiting: Mutex<Option<(Step, Seen)>>,
}

impl Rules {
    fn keep(&self, needs: Proof, result: StepResult) -> Reply {
        let mut tries = self.tries.lock().unwrap();
        let n = tries.len() as u32 + 1;
        tries.push(Finished { n, needs, result: result.clone() });
        Reply::Step(result)
    }

    /// The window after the step, as a real one would show it.
    fn change(&self, name: &str, action: &Action) {
        let mut all = self.desk.controls.lock().unwrap();
        for c in all.iter_mut().filter(|c| c.name == name) {
            match action {
                Action::SetText(t) => c.value = Some(t.clone()),
                Action::Append(t) => {
                    let old = c.value.clone().unwrap_or_default();
                    c.value = Some(if old.is_empty() { t.clone() } else { format!("{old}\n{t}") });
                }
                Action::SetSwitch(on) => c.on = Some(*on),
                Action::Select => c.on = Some(true),
                _ => {}
            }
        }
        if *action == Action::Press {
            let new = self.shows.iter().filter(|s| s.0 == name && !all.iter().any(|c| c.name == s.1.name));
            let new: Vec<Item> = new.map(|s| s.1.clone()).collect();
            all.extend(new);
        }
    }
}

#[async_trait]
impl Desk for Rules {
    async fn call(&self, cmd: Cmd) -> Result<Reply, String> {
        let inner = match &cmd {
            Cmd::In { ask, .. } => (**ask).clone(),
            c => c.clone(),
        };
        match &inner {
            Cmd::LookAgain { .. } => {
                // A changed window proves a step only when its rule takes what can be seen.
                let waiting = self.waiting.lock().unwrap().take();
                let yes = !self.stuck && waiting.is_some_and(|(step, seen)| needs(&step, &seen) <= Proof::ScreenChanged);
                if let Some(t) = self.tries.lock().unwrap().last_mut().filter(|_| yes) {
                    t.result = StepResult::Seen(Proof::ScreenChanged);
                }
                return Ok(Reply::Settled(yes));
            }
            Cmd::End { planned, .. } => {
                let planned = *planned as usize;
                self.desk.call(cmd).await?;
                let outcome = outcome(&self.tries.lock().unwrap(), planned);
                let verdict = if outcome == Outcome::Done { "Done, and checked" } else { "Not all of it" };
                return Ok(Reply::Ended { outcome, receipt: format!("Task\n{verdict}\n\n") });
            }
            _ => {}
        }
        let Cmd::Step { target, action, expect, .. } = inner else { return self.desk.call(cmd).await };
        let item = self.desk.controls.lock().unwrap().iter().find(|c| matches!(&target, Target::Number(n) if c.n == *n)).cloned();
        let action = match action {
            Act::Do(a) => a,
            Act::Type(t) => Action::Type(t),
            _ => Action::Press,
        };
        if item.is_none() && matches!(target, Target::Number(_)) {
            return Ok(self.keep(Proof::Sent, StepResult::DidNotHappen("no such control".into())));
        }
        let seen = seen(item.as_ref().map_or(Kind::Edit, |i| i.kind), item.as_ref().map_or("", |i| &i.name), "SC Board");
        self.log.lock().unwrap().push(match &action {
            Action::Press => format!("press {}", seen.name),
            Action::Keys(k) => format!("key {k}"),
            Action::SetText(t) => format!("write {t} in {}", seen.name),
            Action::SetSwitch(on) => format!("turn {} {}", if *on { "on" } else { "off" }, seen.name),
            Action::Select => format!("choose {}", seen.name),
            a => format!("{a:?}"),
        });
        self.change(&seen.name, &action);
        let step = Step { action, expect: expect.unwrap_or(Expect::Nothing) };
        // The best case for the app: what was expected is seen.
        let got = match &step.action {
            Action::SetText(_) | Action::SetSwitch(_) | Action::Append(_) | Action::Select => Proof::ResultChecked,
            Action::Window(_) => Proof::ScreenChanged,
            _ if self.stuck => Proof::Sent,
            _ => gives(&step.expect),
        };
        let (need, answer) = judged(&step, &seen, got);
        *self.waiting.lock().unwrap() = matches!(answer, StepResult::Unknown(_)).then_some((step, seen));
        Ok(self.keep(need, answer))
    }
}
