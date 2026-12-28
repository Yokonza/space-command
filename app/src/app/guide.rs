//! Guide mode: the card on screen, watching a window, and teaching a plan step by step.

use super::*;

impl App {
    /// A background agent job ended: a card in the bar, a short spoken line, and a history entry.
    pub(super) fn card(&self, title: &str, text: &str, end: &str) {
        self.ui.emit("card", json!({"title": title, "text": text}));
        let (kind, outcome) = match end {
            "done" => ("ok", "Explained"),
            "stopped" => ("info", "Canceled"),
            _ => ("warn", "Unknown"),
        };
        self.toast(title, kind);
        self.tell(title);
        let mut d = Done {
            id: format!("card{}", sc_core::new_id()),
            text: format!("{title}\n{text}"),
            when: store::now(),
            outcome: outcome.into(),
            ms: 0,
            usd: 0.0,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        };
        d.text.truncate(d.text.floor_char_boundary(4000));
        self.keep(&d);
    }

    /// Reads the window every 2 s and says once when it changed (or `until` showed or went), for up to an hour.
    /// It skips reads while a request runs, so it never makes that request's read old.
    pub(super) fn watch(&self, window: u64, title: String, until: String) {
        let (me, stop) = (self.me(), lock(&self.watches).clone());
        tokio::spawn(async move {
            let read = || async {
                match me.hands.call(Cmd::Read { window: Some(window) }).await {
                    Ok(Reply::Controls { controls, .. }) => Some(controls),
                    _ => None,
                }
            };
            let Some(before) = read().await else {
                return me.toast(&format!("I could not read {title}, so I am not watching it."), "warn");
            };
            let tell = |text: String| {
                me.toast(&text, "ok");
                me.tell(&text);
            };
            let end = Instant::now() + Duration::from_secs(3600);
            while Instant::now() < end {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_secs(2)) => {}
                    _ = stop.wait() => return,
                }
                if lock(&me.cancel).is_some() || lock(&me.saved).state.paused {
                    continue;
                }
                let Some(now) = read().await else {
                    return tell(format!("{title} closed, so I stopped watching it."));
                };
                if let Some(what) = sc_brain::planner::watch_hit(&before, &now, &until) {
                    return tell(format!("{title} changed: {what}"));
                }
            }
            me.toast(&format!("I watched {title} for an hour and nothing changed, so I stopped."), "info");
        });
    }

    /// Guide mode that teaches: the overlay shows one step at a time (highlight, arrow from the
    /// pointer, label) and waits, through Hands' readings, until the person has done it. Another order
    /// is followed. A gone control means the person went another way: the AI is asked once more.
    /// `window`: where the AI planned; the guide reads only it, never whatever came to the front since.
    /// `asked`: the request's own stop. Checked after the guide's stop is in place, so a Stop or a newer
    /// request at any moment ends it: `halt` stops the request before it replaces `teaching` (review 8b).
    pub(super) fn teach(&self, plan: Value, window: Option<u64>, request: &str, asked: &Cancel, origin: Origin) {
        const AGAIN: &str = " (I went another way. Show the steps left from what is on screen now.)";
        let (me, stop, request) = (self.me(), Arc::new(Cancel::default()), request.to_string());
        let halts = self.halts.load(SeqCst);
        std::mem::replace(&mut *lock(&self.teaching), stop.clone()).cancel();
        if asked.is_on() {
            return stop.cancel();
        }
        tokio::spawn(async move {
            let read = |window| {
                let me = me.clone();
                async move {
                    match me.hands.call(Cmd::Read { window }).await {
                        Ok(Reply::Controls { window, controls, .. }) => Some((window, controls)),
                        _ => None,
                    }
                }
            };
            let Some((window, first)) = read(window).await else { return };
            let mut guide = sc_hands::guide::Guide::new(&plan, &first);
            let (end, mut shown) = (Instant::now() + Duration::from_secs(900), Value::Null);
            let said = loop {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(400)) => {}
                    _ = stop.wait() => break None,
                }
                if Instant::now() > end {
                    break Some("I stopped guiding after 15 minutes.".to_string());
                }
                let seen = match read(Some(window)).await {
                    Some((_, now)) => guide.poll(&now),
                    None => sc_hands::guide::Seen::Lost(String::new()),
                };
                let show = match seen {
                    sc_hands::guide::Seen::Show { area, label, i, of } => {
                        let (x, y) = crate::win::cursor();
                        let pointer = area.map(|_| json!([x, y, x + 1, y + 1]));
                        json!({"area": area, "pointer": pointer, "label": label, "i": i, "of": of})
                    }
                    sc_hands::guide::Seen::Finished => break Some("That was the last step. Well done.".into()),
                    sc_hands::guide::Seen::Lost(_) if request.ends_with(AGAIN) => {
                        break Some("You went another way, so I stopped guiding. Ask me again from here.".into());
                    }
                    sc_hands::guide::Seen::Lost(_) => {
                        me.ui.emit("guide", Value::Null);
                        me.toast("You went another way. I am looking again.", "info");
                        let _ = me.ask_at(&format!("{request}{AGAIN}"), None, halts, origin).await;
                        return;
                    }
                };
                if show != shown {
                    me.ui.emit("guide", show.clone());
                    shown = show;
                }
            };
            me.ui.emit("guide", Value::Null);
            if let Some(t) = said {
                me.toast(&t, "ok");
                me.tell(&t);
            }
        });
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    /// Review 8b: a Guide plan that comes back after Stop never starts teaching.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_guide_planned_before_stop_never_teaches() {
        let (a, dir) = app_with("guidestop", &Arc::new(Ear::default()), Slow(vec![]));
        let asked = Cancel::default();
        a.halt();
        asked.cancel();
        a.teach(json!({"steps": []}), Some(1), "show me how", &asked, Origin::Person);
        assert!(lock(&a.teaching).is_on(), "the guide's own stop is already on");
        let _ = std::fs::remove_dir_all(dir);
    }
}
