//! The AI for a request: which brain and model, its earlier turns, its tools, and the task limits.

use super::*;

impl App {
    /// Full access asks nothing, not even the brain's own questions (r25a review, bug 3); Stop still works.
    fn approver(&self, s: &Value) -> Arc<dyn sc_brain::tools::Approver> {
        match s["control"]["access"] == "full" {
            true => Arc::new(sc_brain::tools::AlwaysYes),
            false => Arc::new(HandsApprover(self.hands.clone())),
        }
    }
}

/// Steps and AI replies per task, from Settings (refusal audit, rows 7-8). Full access lifts them to 400 and 200.
pub(super) fn limits(settings: &Value) -> (u32, u32) {
    let get = |k: &str, d: u64| settings["control"][k].as_u64().unwrap_or(d) as u32;
    let (steps, replies) = (get("max_steps", 60), get("max_replies", 30));
    match settings["control"]["access"] == "full" {
        true => (steps.max(400), replies.max(200)),
        false => (steps, replies),
    }
}

impl App {
    /// Earlier turns go only to the brain that heard them: another brain or connection starts afresh (review 8, B10).
    /// Another brain starts a new thread: facts kept for a task go too, so they never reach it (review 9, #4), also
    /// the first change, from no brain (review 9c, #3).
    pub(super) fn turns_for(&self, brain: &str, kit: &Kit, origin: Origin) -> sc_brain::planner::History {
        let mut t = lock(self.turns_of(origin));
        let h = std::mem::take(&mut t.1);
        let mut h = if t.0 == brain {
            h
        } else {
            if origin != Origin::Agent {
                kit.end_thread();
            }
            Default::default()
        };
        if origin == Origin::Person {
            for (asked, said) in std::mem::take(&mut *lock(&self.said_beside)) {
                h.add(&asked, &said, Instant::now());
                h.order_over();
            }
            // Read again each time: what is deleted from History is forgotten here too.
            h.recall(self.past());
        }
        h
    }

    /// The person's last orders, oldest first.
    fn past(&self) -> Vec<sc_brain::planner::Past> {
        use sc_brain::planner::{Ended, Past};
        if self.history_days() == 0 {
            return vec![];
        }
        let all = self.history.all(); // newest first
        let orders = all.iter().filter(|d| d.person && !d.text.is_empty()).take(50);
        let mut last: Vec<Past> = orders
            .map(|d| Past {
                asked: d.text.clone(),
                ended: match d.outcome.as_str() {
                    "Verified" | "Applied" | "Explained" => Ended::Done,
                    "Unknown" => Ended::Unsure,
                    _ => Ended::Not,
                },
            })
            .collect();
        last.reverse();
        last
    }

    /// The chosen brain, and the brain with its connection, which owns the task thread (empty: none chosen).
    pub(super) fn brain_now(&self) -> (String, String) {
        let saved = lock(&self.saved);
        let brain = saved.state.roles.get("brain").cloned().flatten().unwrap_or_default();
        let conn = brain.split_once(':').map_or(brain.as_str(), |(c, _)| c);
        let heard_by = format!("{brain} {:?}", saved.fields.get(conn));
        (brain, heard_by)
    }

    /// The chosen brain, made once and kept until the connection or role changes.
    pub(super) fn model(&self) -> Result<Arc<dyn Model>, String> {
        let (role, fields) = {
            let s = lock(&self.saved);
            (s.state.roles.get("brain").cloned().flatten(), s.fields.clone())
        };
        let role = role.ok_or("I can't think yet: no AI is chosen. Short commands like \"scroll down\" work now. Choose one in Connections, AI models.")?;
        if self.get("/privacy/device_only") == true {
            net::on_this_pc(&role, &fields)?;
        }
        let mut kept = lock(&self.model);
        if let Some((r, m)) = kept.as_ref()
            && *r == role
        {
            return Ok(m.clone());
        }
        let m = net::make_model(&role, &fields)?;
        *kept = Some((role, m.clone()));
        Ok(m)
    }

    /// The model chosen to see pictures for the brain ("See with it"), if any. A broken choice is said, not hidden.
    /// None when it is the brain itself: that one gets the picture, not a second call that tells it in words (r41).
    pub(super) fn vision(&self) -> Option<Arc<dyn Model>> {
        let (role, fields) = {
            let s = lock(&self.saved);
            let role = |r: &str| s.state.roles.get(r).cloned().flatten();
            (role("vision").filter(|v| Some(v) != role("brain").as_ref())?, s.fields.clone())
        };
        let made = if self.get("/privacy/device_only") == true { net::on_this_pc(&role, &fields) } else { Ok(()) }
            .and_then(|_| net::make_model(&role, &fields));
        made.map_err(|e| self.toast(&format!("The seeing AI is not used: {e}"), "warn")).ok()
    }

    /// Gets the brain ready ahead of a request: at start, when the bar opens, when the talk key goes down.
    pub fn warm(&self) {
        if lock(&self.saved).state.paused {
            return;
        }
        if let Ok(m) = self.model() {
            let (me, role) = (self.me(), self.brain_now().0);
            tokio::spawn(async move {
                let r = m.load(&Cancel::default(), &mut |_| {}).await;
                if r.is_ok() {
                    m.warm().await;
                }
                me.started(&role, r);
            });
        }
    }

    pub(super) async fn kit(&self) -> Arc<Kit> {
        let coder = lock(&self.saved).state.roles.get("code").cloned().flatten();
        let mut k = self.kit.lock().await;
        // A new "Give it coding work" choice makes a new kit.
        if let Some(k) = k.as_ref().filter(|k| k.coder == coder) {
            return k.clone();
        }
        let me = self.me.clone();
        let on_setting: sc_brain::tools::OnSetting = Arc::new(move |p: &str, v: &Value| {
            let Some(a) = me.upgrade() else { return Err("The app is closing.".into()) };
            // The brain already checked that the AI may change this one; a refusal goes back to the AI to say.
            a.apply(p, v.clone())?;
            let p = p.to_string();
            tokio::spawn(async move { a.after_setting(&p).await });
            Ok(())
        });
        let s = self.settings();
        let mut kit = Kit::new(Arc::new(sc_brain::keys::CredentialManager), self.approver(&s), on_setting);
        // What `access::decide` asks is a real question, also in Full access (r31a2).
        kit.asker = Arc::new(HandsApprover(self.hands.clone()));
        kit.memory = self.memory().ok();
        kit.device_only = s["privacy"]["device_only"] == true;
        kit.folders = crate::hands::folder_rules(&s);
        kit.clipboard = Some(crate::win::clipboard_text);
        kit.jobs = self.jobs.clone();
        kit.agents = Arc::new(sc_brain::cli_agent::RealAgents);
        kit.coder = coder;
        let me = self.me.clone();
        kit.on_card = Some(Arc::new(move |title: &str, text: &str, end: &str| {
            if let Some(a) = me.upgrade() {
                a.card(title, text, end);
            }
        }));
        let me = self.me.clone();
        kit.own = Some(Arc::new(own::Me(self.me.clone())));
        kit.presses = Some(Arc::new(move |name: &str| me.upgrade().map(|a| a.own_presses(name)).unwrap_or_default()));
        let me = self.me.clone();
        kit.on_marks = Some(Arc::new(move |window, list| {
            if let Some(a) = me.upgrade() {
                a.show_marks(window, list);
            }
        }));
        let (conns, fields) = {
            let s = lock(&self.saved);
            (s.state.connections.clone(), s.fields.clone())
        };
        for (id, c) in conns {
            if c.status == "ready" && net::connector(&id).is_some_and(|c| c.kind == "app") {
                match net::mcp(&id, fields.get(&id).unwrap_or(&BTreeMap::new()), kit.device_only).await {
                    Ok(Some(m)) => kit.mcp.push(m),
                    Ok(None) => {}
                    Err(e) => self.toast(&format!("{id}: {e}"), "warn"),
                }
            }
        }
        let kit = Arc::new(kit);
        *k = Some(kit.clone());
        kit
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    /// A brain that writes down what each request showed it.
    struct Seen(Arc<Mutex<Vec<String>>>);
    #[async_trait::async_trait]
    impl Model for Seen {
        fn name(&self) -> String {
            "seen".into()
        }
        async fn ask(
            &self,
            req: &sc_brain::model::Request,
            on_text: sc_brain::model::OnText<'_>,
            _: &Cancel,
        ) -> Result<sc_brain::model::Answer, String> {
            lock(&self.0).push(format!("{:?}", req.msgs));
            on_text("Okay.");
            Ok(sc_brain::model::Answer { text: "Okay.".into(), ..Default::default() })
        }
    }

    /// Review 8, B10: a new brain starts a fresh conversation; earlier words stay with the brain that heard them.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_new_brain_gets_no_earlier_conversation() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("newbrain", &ear, Slow(vec![]));
        let (one, two) = (Arc::new(Mutex::new(vec![])), Arc::new(Mutex::new(vec![])));
        *lock(&a.model) = Some(("slow".into(), Arc::new(Seen(one.clone()))));
        a.ask("my code word is PURPLE42, just say okay").await.unwrap();
        a.ask("say okay again").await.unwrap();
        assert!(lock(&one)[1].contains("PURPLE42"), "the same brain keeps the conversation");
        a.edit(|s| s.state.roles.insert("brain".into(), Some("other".into())));
        *lock(&a.model) = Some(("other".into(), Arc::new(Seen(two.clone()))));
        a.ask("what is two plus two").await.unwrap();
        assert!(!lock(&two)[0].contains("PURPLE42"), "{:?}", lock(&two));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r25a review, bug 3: under Full the brain's own questions (web search, notes, agents) get a yes without asking;
    /// otherwise they go to Hands' window, and with no Hands that is a no.
    #[tokio::test]
    async fn full_access_answers_the_brains_questions_itself() {
        let dir = std::env::temp_dir().join(format!("sc-app-yes-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let mut s = store::defaults();
        s["control"]["access"] = json!("standard");
        assert!(!a.approver(&s).approve("Search the web with this?", "cats").await);
        s["control"]["access"] = json!("full");
        assert!(a.approver(&s).approve("Search the web with this?", "cats").await);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Refusal audit, rows 7-8: limits come from Settings; Full access lifts them.
    #[test]
    fn task_limits_follow_settings_and_full_access() {
        let mut s = store::defaults();
        s["control"]["access"] = json!("standard");
        assert_eq!(limits(&s), (60, 30));
        s["control"]["max_replies"] = json!(50);
        assert_eq!(limits(&s), (60, 50));
        s["control"]["access"] = json!("full");
        assert_eq!(limits(&s), (400, 200));
    }
}
