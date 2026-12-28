//! How a task starts: its approvals, how the person's trust setting applies to it, and how the person is asked.

use super::*;

impl Hands {
    /// Opens a task, once per id; while it is open the person's mouse and keys take over.
    pub(super) fn begin(&mut self, task: String, name: String, max_steps: u32) -> Result<Reply, String> {
        if self.tasks.contains_key(&task) {
            return Err("a task with this id is already open".into());
        }
        let t = self.task(&task, &name, max_steps)?;
        self.tasks.insert(task, t);
        hooks::set_active(true);
        Ok(Reply::Done)
    }

    /// Set once: a second message never widens what the person asked (r26a). A job run while the person is away
    /// keeps its words but not Full access (SEC-NEW-1).
    pub(super) fn take_words(&mut self, task: String, words: String, away: bool) -> Result<Reply, String> {
        let trust = self.settings.trust;
        let t = self.tasks.get_mut(&task).ok_or("there is no open task with this id")?;
        if !t.approvals.asked.0.is_empty() {
            return Err("this task already has the person's words".into());
        }
        t.approvals.asked = sc_core::rules::Asked(words);
        if !away {
            person_here(t, trust);
        }
        Ok(Reply::Done)
    }

    pub(super) fn task(&self, id: &str, name: &str, max_steps: u32) -> Result<Task, String> {
        let journal = Journal::create(&data_dir().join("journal"), id, name, 0).map_err(|e| e.to_string())?;
        let mut t = Task::new(self.stop.clone(), journal, max_steps);
        t.renew(self.came);
        t.blocked = self.settings.blocked_programs.clone();
        t.blind = self.settings.send_screen == SendScreen::Never;
        t.move_time = Duration::from_millis(self.settings.pointer_ms.min(1000) as u64);
        t.approvals.trust = task_trust(self.settings.trust, false);
        t.approvals.folders = self.settings.folders.clone();
        let tell = self.tell.clone();
        t.pointing = Some(Box::new(move |area, window, label| {
            let window = (window != 0).then(|| super::scope::area(window));
            let _ = tell.send(Event::Pointing { area, label: label.into(), window });
        }));
        let tell = self.tell.clone();
        t.activity = Some(Box::new(move |kind, at| _ = tell.send(Event::Activity { kind, at })));
        t.ask_front = Some(front_asker(self.tell.clone()));
        Ok(t)
    }
}

/// "Bring it to the front?": asked before a step takes the front from the person, unless they gave Full access (r25a).
pub(super) fn front_asker(tell: Sender<Event>) -> crate::act::AskFront {
    Box::new(move |window| {
        let title = format!("Bring {} to the front?", confirm(window, "").0);
        let details = [
            (
                "Why",
                "Windows takes mouse and keys only in the window in front, so this step cannot be done behind your window."
                    .into(),
            ),
            ("After", "I put back your window, the box you were in and the pointer.".into()),
        ];
        let _ = tell.send(Event::Asking { title: title.clone() });
        hooks::set_asking(true);
        let yes = approve::ask_text(&title, &details, "Nothing moves without your yes.", ANSWER_TIME);
        hooks::set_asking(false);
        let _ = tell.send(Event::Answered { yes });
        yes
    })
}

/// Shows the approval window and tells App while it is open.
pub(super) fn asker(tell: Sender<Event>) -> impl FnMut(&Question) -> bool {
    move |q| {
        let _ = tell.send(Event::Asking { title: q.title.clone() });
        hooks::set_asking(true);
        let yes = approve::ask(q, ANSWER_TIME);
        hooks::set_asking(false);
        let _ = tell.send(Event::Answered { yes });
        yes
    }
}

/// `asker` for a plain yes or no question.
pub(super) fn asker_text(tell: Sender<Event>) -> impl FnMut(&str) -> bool {
    move |title| {
        let _ = tell.send(Event::Asking { title: title.into() });
        hooks::set_asking(true);
        let yes = approve::ask_text(title, &[], "You asked for this. It cannot be undone from here.", ANSWER_TIME);
        hooks::set_asking(false);
        let _ = tell.send(Event::Answered { yes });
        yes
    }
}

/// A task starts with Full access capped to Standard: only the person's own words, sent while they are at the PC, lift
/// it (SEC-NEW-1). Settings changed during the task keep the cap.
pub(super) fn task_trust(setting: Trust, person_here: bool) -> Trust {
    match setting {
        Trust::Full if !person_here => Trust::Serious,
        t => t,
    }
}

/// The person asked for this task and is at the PC: their trust setting counts in full.
pub(super) fn person_here(t: &mut Task, setting: Trust) {
    t.person_here = true;
    t.approvals.trust = setting;
    // Full access (r25a): no question before a step takes the front; the person's window still comes back after.
    if setting == Trust::Full {
        t.ask_front = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::tests::temp_data;

    /// SEC-NEW-1: a task starts with Full access capped to Standard. The person's own words lift it (and take away the
    /// "Bring it to the front?" question, r25a); a job run while they are away keeps the cap, also after a Settings
    /// change. Their own instant commands get Full at once.
    #[test]
    fn full_access_counts_only_for_the_person_at_the_pc() {
        let _one = crate::teach::ONE_TAP.lock().unwrap_or_else(|e| e.into_inner());
        temp_data();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        assert!(h.task("front-std", "x", 1).unwrap().ask_front.is_some());
        h.settings.trust = Trust::Full;
        let trust = |h: &Hands, t: &str| h.tasks[t].approvals.trust;
        for (task, away) in [("here", false), ("away", true), ("agent", true)] {
            h.handle(Cmd::Begin { task: task.into(), name: "x".into(), max_steps: 5 }).unwrap();
            assert_eq!(trust(&h, task), Trust::Serious, "capped until the person's words come");
            if task != "agent" {
                h.handle(Cmd::Asked { task: task.into(), words: "press Send".into(), away }).unwrap();
            }
        }
        assert_eq!(trust(&h, "here"), Trust::Full);
        assert!(h.tasks["here"].ask_front.is_none());
        assert_eq!((trust(&h, "away"), trust(&h, "agent")), (Trust::Serious, Trust::Serious));
        assert!(h.tasks["away"].ask_front.is_some());
        h.handle(Cmd::Settings(h.settings.clone())).unwrap();
        assert_eq!((trust(&h, "here"), trust(&h, "away")), (Trust::Full, Trust::Serious), "Settings keep the cap");
        let instant = h.instant_task("press send").unwrap();
        assert_eq!((instant.approvals.trust, instant.ask_front.is_none()), (Trust::Full, true));
    }

    /// The person turns Full access off during their task: "Bring it to the front?" is asked again; turned back on,
    /// it is not.
    #[test]
    fn turning_full_access_off_brings_the_front_question_back() {
        let _one = crate::teach::ONE_TAP.lock().unwrap_or_else(|e| e.into_inner());
        temp_data();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.trust = Trust::Full;
        h.handle(Cmd::Begin { task: "off".into(), name: "x".into(), max_steps: 5 }).unwrap();
        h.handle(Cmd::Asked { task: "off".into(), words: "press Send".into(), away: false }).unwrap();
        assert!(h.tasks["off"].ask_front.is_none());
        let mut s = h.settings.clone();
        s.trust = Trust::Serious;
        h.handle(Cmd::Settings(s.clone())).unwrap();
        assert!(h.tasks["off"].ask_front.is_some(), "Full is off, yet the front is taken without asking");
        s.trust = Trust::Full;
        h.handle(Cmd::Settings(s)).unwrap();
        assert!(h.tasks["off"].ask_front.is_none());
    }

    /// The person's own system app command ("set an alarm for 7") gets their Full access, as every instant command does;
    /// the AI's does not.
    #[test]
    fn the_persons_system_app_command_gets_full_access() {
        temp_data();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.trust = Trust::Full;
        let of = |h: &Hands, person| {
            std::thread::sleep(Duration::from_millis(2));
            let t = h.app_task(person).unwrap();
            (t.approvals.trust, t.ask_front.is_none())
        };
        assert_eq!(of(&h, true), (Trust::Full, true));
        assert_eq!(of(&h, false), (Trust::Serious, false));
    }
}
