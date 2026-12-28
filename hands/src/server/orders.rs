//! The person's PC orders (r33b), done at once: never asked about, in any mode. The never-touch list counts, a Stop
//! ends the keys, and a program's window is checked after the answer.

use super::*;
use crate::pc::Later;
use sc_core::result::Proof;
use std::time::Duration;

impl Hands {
    pub(super) fn pc_order(&mut self, order: &sc_core::pc::Pc) -> Reply {
        if let sc_core::pc::Pc::Field(f) = order {
            return Reply::Pc(self.field_order(f));
        }
        self.pc_run(order, true)
    }

    /// `keep`: put how to take it back on the stack of "undo that"; an undo itself is not put there (r33x).
    pub(super) fn pc_run(&mut self, order: &sc_core::pc::Pc, keep: bool) -> Reply {
        crate::instant::forget();
        let Some(ticket) = self.stop.ticket() else {
            return Reply::Pc(sc_core::pc::PcDone { done: false, said: "Stopped.".into(), near: vec![] });
        };
        let list = self.settings.blocked_programs.clone();
        let blocked = |w: u64| {
            let (program, _) = crate::reader::program_of(crate::reader::window_process(w));
            let title = windows().into_iter().find(|x| x.window == w).map(|x| x.title).unwrap_or_default();
            sc_core::rules::never_touch(&list, &program, &title).is_some()
        };
        let stop = self.stop.clone();
        let press = |k: &str| crate::input::keys(k, &|| stop.allows(ticket)).is_ok();
        let cx = crate::pc::Ctx {
            index: &self.pc,
            blocked: &blocked,
            reach: &|w| crate::pc::own::allowed(crate::pc::pid_of(w)),
            press: &press,
        };
        let before = (crate::pc::front(), hooks::person_pressed());
        if let sc_core::pc::Pc::Open { .. } = order {
            let _ = self.tell.send(Event::Activity { kind: sc_core::protocol::Doing::Opening, at: None });
        }
        let (done, later, back) = crate::pc::run(order, &cx);
        if let Some((what, undo)) = back.filter(|_| keep) {
            crate::journal_undo::push(what, undo);
        }
        let started = matches!(later, Later::Started(_));
        let (mut j, n) = match journal(order, &done, started) {
            Ok(j) => j,
            Err(e) => {
                let said = format!("{} The journal could not be written: {e}.", done.said);
                return Reply::Pc(sc_core::pc::PcDone { said, ..done });
            }
        };
        let tell = self.tell.clone();
        match later {
            Later::Nothing => {}
            Later::Started(app) => {
                _ = std::thread::spawn(move || {
                    if crate::pc::came(&app, Duration::from_secs(20)) {
                        crate::pc::in_sight(&app, || (crate::pc::front(), hooks::person_pressed()) == before);
                        let _ = j.settle(n, Proof::ResultChecked);
                        return;
                    }
                    let said = format!("{} did not open a window.", app.name);
                    let _ = j.way(n, &said, true);
                    let _ = tell.send(Event::Pc(sc_core::pc::PcDone { done: false, said, near: vec![] }));
                })
            }
            // Their windows are gone and they finish on their own: only looked at, for the journal.
            Later::Ending(list) => {
                _ = std::thread::spawn(move || {
                    let t = std::time::Instant::now();
                    let pids: Vec<u32> = list.iter().flat_map(|(_, p)| p.clone()).collect();
                    while !crate::pc::ended(&pids) && t.elapsed() < Duration::from_secs(30) {
                        std::thread::sleep(Duration::from_millis(250));
                    }
                    let names: Vec<&str> = list.iter().map(|(n, _)| n.as_str()).collect();
                    let note = match crate::pc::ended(&pids) {
                        true => format!("{} ended by itself after {} s", names.join(", "), t.elapsed().as_secs()),
                        false => format!("{} still runs 30 s after its windows closed; left as it is", names.join(", ")),
                    };
                    let _ = j.way(n, &note, true);
                })
            }
        }
        Reply::Pc(done)
    }
}

/// The step as the journal keeps it, for every order: what was asked and how it ended.
fn step(order: &sc_core::pc::Pc) -> Step {
    use sc_core::pc::{Pc, What};
    let action = match order {
        Pc::Open { what: What::Site(s), .. } => Action::OpenLink { url: s.clone(), by_person: true },
        Pc::Open { what, .. } => Action::OpenApp { path: format!("{what:?}").into(), by_person: true },
        Pc::Close { .. } => Action::Window(WindowAction::Close),
        Pc::Window { .. } => Action::Window(WindowAction::Front),
        Pc::Tab { to, .. } => Action::Keys(format!("tab {to:?}")),
        Pc::Power(p) => Action::Keys(format!("power {p:?}")),
        Pc::Field(f) => Action::Keys(format!("field {f:?}")),
    };
    Step { action, expect: Expect::Nothing }
}

fn journal(
    order: &sc_core::pc::Pc,
    done: &sc_core::pc::PcDone,
    started: bool,
) -> std::io::Result<(sc_core::journal::Journal, u32)> {
    let mut j = sc_core::journal::Journal::create(&data_dir().join("journal"), &format!("pc-{}", n_ms()), "PC order", 1)?;
    let seen = sc_core::step::Seen {
        program: format!("{order:?}"),
        process: 0,
        window: 0,
        window_title: String::new(),
        window_class: String::new(),
        kind: sc_core::step::Kind::Other,
        name: String::new(),
        automation_id: String::new(),
        runtime_id: vec![],
        password: false,
        administrator: false,
        in_start_menu: false,
    };
    let n = j.begin(&step(order), &seen, Proof::ResultChecked)?;
    j.end(n, first_result(done, started))?;
    Ok((j, n))
}

/// What the journal knows when the answer goes out. `started`: a program was started, its window not yet seen.
fn first_result(done: &sc_core::pc::PcDone, started: bool) -> StepResult {
    match (done.done, started) {
        (true, true) => StepResult::Unknown("started; its window is not seen yet".into()),
        (true, false) => StepResult::Seen(Proof::ResultChecked),
        (false, _) => StepResult::DidNotHappen(done.said.clone()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// r33i, point 9: "Opening X" is only "started" until its window is seen.
    #[test]
    fn a_start_is_not_checked_before_its_window_came() {
        let d = sc_core::pc::PcDone { done: true, said: "Opening Padr.".into(), near: vec![] };
        assert!(matches!(first_result(&d, true), StepResult::Unknown(_)), "{:?}", first_result(&d, true));
        assert_eq!(first_result(&d, false), StepResult::Seen(Proof::ResultChecked));
    }
}
