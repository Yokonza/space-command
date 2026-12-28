//! Asking: the queue of requests, and the money limits in the person's words. One request runs in `run.rs`.

use super::*;

/// "raise my daily limit to $5", "set the limit for each task to 1.50 dollars": the setting and the amount.
/// None when the words are something else; an error when the amount is not a plain one.
pub(super) fn money_limit(text: &str) -> Option<Result<(&'static str, f64), String>> {
    let l = text.trim().trim_end_matches(['.', '!']).to_lowercase();
    let (head, amount) = l.split_once(" to ")?;
    let (verb, rest) = head.split_once(' ')?;
    if !["raise", "set", "change", "increase", "lower", "make", "put"].contains(&verb) {
        return None;
    }
    let rest = rest.strip_prefix("my ").or_else(|| rest.strip_prefix("the ")).unwrap_or(rest);
    let path = match rest {
        "daily limit" | "daily spending limit" | "limit per day" => "limits.daily_usd",
        "task limit" | "per task limit" | "per-task limit" | "limit for each task" | "limit per task" => "limits.task_usd",
        _ => return None,
    };
    let a = amount.trim();
    let a = a.strip_suffix(" dollars").or_else(|| a.strip_suffix(" dollar")).unwrap_or(a);
    let a = a.strip_prefix('$').unwrap_or(a);
    // Only digits, optionally a point and one or two more: no "1e9", "inf" or "-5".
    let (whole, cents) = a.split_once('.').unwrap_or((a, "0"));
    let plain = !whole.is_empty()
        && whole.bytes().all(|b| b.is_ascii_digit())
        && (1..=2).contains(&cents.len())
        && cents.bytes().all(|b| b.is_ascii_digit());
    // Words after the amount ("... and open chrome") are not this phrase.
    if !plain && a.contains(' ') {
        return None;
    }
    Some(match a.parse::<f64>() {
        Ok(n) if plain && n > 0.0 => Ok((path, n)),
        _ => Err("Say the amount as a plain number above zero, like $5 or 5.50.".into()),
    })
}

/// The fix for a money-limit stop, in words the person can say.
pub(super) fn limit_hint(limit: f64, task: bool) -> String {
    let (which, least) = if task { ("task", 1.0) } else { ("daily", 5.0) };
    format!(" Say 'raise my {which} limit to ${}' or change it in Settings.", (limit * 2.0).ceil().max(least))
}

fn unix() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

const STARTING: &str = "One moment, I am starting.";
/// Said when the same request already waits in line.
const ALREADY: &str = "That is already waiting in line.";

/// Only a request that succeeded is a success to MCP and the command line (review 8, B15).
fn answered(answer: Option<Answer>, r: &Result<(String, &'static str), String>) {
    if let Some(a) = answer {
        let _ =
            a.send(r.clone().and_then(|(t, o)| if matches!(o, "Verified" | "Explained" | "Applied") { Ok(t) } else { Err(t) }));
    }
}

pub(super) const CRASHED: &str = "Something went wrong. Try again.";

/// A crash inside `work` as an error: what comes after it still runs, or the app counted as busy until its next start
/// and every later order waited in line.
async fn caught<T>(work: impl Future<Output = T>) -> Result<T, String> {
    use std::panic::{AssertUnwindSafe, catch_unwind};
    let mut work = std::pin::pin!(work);
    std::future::poll_fn(|cx| match catch_unwind(AssertUnwindSafe(|| work.as_mut().poll(cx))) {
        Ok(p) => p.map(Ok),
        Err(_) => std::task::Poll::Ready(Err(CRASHED.into())),
    })
    .await
}

impl App {
    /// The order that crashed ends on its card, in words and aloud, as any that failed, and stands in History: steps of it may
    /// be done. Its words are those of its card, without the private ones.
    fn crashed(&self, why: String, origin: Origin) -> Result<(String, &'static str), String> {
        let last = lock(&self.last_task).clone().filter(|t| t["status"] == "running").unwrap_or_default();
        let text = |k: &str| last[k].as_str().unwrap_or_default().to_string();
        let job = Self::new_job(text("id"), &text("title"), Instant::now(), origin);
        if !job.record.id.is_empty() {
            self.keep(&Done { outcome: "Unknown".into(), ..job.record.clone() });
        }
        self.fail(&job, why, &self.settings())
    }

    pub(super) fn say_starting(&self) {
        self.toast(STARTING, "info");
    }

    /// One request, typed or spoken. Streams `reply`, `task` and `mood` events.
    pub async fn ask(&self, text: &str) -> Result<(), String> {
        self.ask_as(text, None, Origin::Person).await
    }

    /// `ask`, and `answer` gets this request's own final reply (or error) once it has run.
    /// It is dropped unsent when the request is stopped before it runs.
    /// From a connected agent (MCP) or the command line.
    pub async fn ask_for(&self, text: &str, answer: Option<Answer>) -> Result<(), String> {
        self.ask_as(text, answer, Origin::Agent).await
    }

    pub async fn ask_as(&self, text: &str, answer: Option<Answer>, origin: Origin) -> Result<(), String> {
        self.ask_at(text, answer, self.halts.load(SeqCst), origin).await
    }

    /// `ask_for` for words heard or a guide's new look started before now: dropped when a Stop came
    /// since `halts` was read, so nothing said or planned before a Stop starts after it (review 8b, #6).
    pub(super) async fn ask_at(
        &self,
        text: &str,
        mut answer: Option<Answer>,
        halts: u64,
        mut origin: Origin,
    ) -> Result<(), String> {
        let text = text.trim();
        if text.is_empty() {
            return Err("Say or type what you need.".into());
        }
        // No request runs, but a window may be watched or a guide be open: this ends it as the Stop button does. In
        // a pause too: a shutdown that waits still comes.
        if origin == Origin::Person
            && crate::early::takes_back(text)
            && (lock(&self.cancel).is_none() || self.state().paused)
            && crate::schedule::power_waits(self)
        {
            let said = self.person_stops(self.spoken(text)).await.unwrap_or_else(|| "Stopped.".into());
            answered(answer, &Ok((said, "Applied")));
            return Ok(());
        }
        if lock(&self.saved).state.paused {
            return Err("Space Command is paused. Resume it first.".into());
        }
        if origin == Origin::Person
            && let Some(sc_hands::instant::Instant::Dictate(on)) = sc_hands::instant::parse(text)
        {
            return self.dictate_since(on, halts).await;
        }
        // r33x: "What can I say?", said or typed, opens the list; Hands answers in one sentence.
        if origin == Origin::Person && matches!(sc_hands::instant::parse(text), Some(sc_hands::instant::Instant::Help)) {
            self.ui.show_main("say");
        }
        let mut cancel = Arc::new(Cancel::default());
        // Said aloud twice ("volume up", "volume up") is meant twice; only typed or sent words wait once.
        let spoken = self.spoken(text);
        // Pressed again because nothing happened yet: one order.
        if !spoken
            && origin == Origin::Person
            && self.hands.starting()
            && lock(&self.cancel).is_some()
            && lock(&self.asked).eq_ignore_ascii_case(text)
        {
            answered(answer, &Ok((STARTING.into(), "")));
            self.say_starting();
            return Ok(());
        }
        if origin == Origin::Person && lock(&self.cancel).is_some() && self.quick_order(text).await {
            let stop = lock(&self.beside).clone();
            if self.halts.load(SeqCst) != halts {
                return Ok(());
            }
            // None: only the AI can do it, so it waits in line below.
            if let Some(r) = self.beside_a_task(text, stop).await {
                answered(answer, &r);
                return r.map(|_| ());
            }
        }
        let busy = {
            let mut c = lock(&self.cancel);
            // Under `cancel`'s lock: a `halt` after this check stops what is installed here.
            if self.halts.load(SeqCst) != halts {
                return Ok(());
            }
            match c.as_ref() {
                // Said while busy: stop, steer ("no, the other one") or wait in line. Never refused.
                Some(running) => {
                    // An agent that waits for its answer (MCP) has a `stop` of its own: its words never end or replace
                    // what runs, which may be the person's (A3).
                    let busy = match origin == Origin::Agent && answer.is_some() {
                        true => crate::quick::Busy::Queue,
                        false => crate::quick::busy(text),
                    };
                    let mut q = lock(&self.queue);
                    // Stopped by the agent that sent it: it neither runs nor counts as waiting.
                    q.retain(|w| !w.1.as_ref().is_some_and(|a| a.is_closed()));
                    // r35t: the same words again while they already wait (Enter pressed ten times) wait once.
                    if busy == crate::quick::Busy::Queue
                        && !spoken
                        && q.iter().any(|w| w.2 == origin && w.0.eq_ignore_ascii_case(text))
                    {
                        drop(q);
                        if let Some(a) = answer.take() {
                            let _ = a.send(Ok(ALREADY.into()));
                        }
                        self.toast(ALREADY, "info");
                        return Ok(());
                    }
                    match busy {
                        crate::quick::Busy::Stop => q.clear(),
                        crate::quick::Busy::Steer => q.push_front((text.into(), answer.take(), origin)),
                        crate::quick::Busy::Queue => {
                            // The person first: only what they asked before waits longer than an agent's.
                            let agents = q.iter().position(|w| w.2 == Origin::Agent).filter(|_| origin != Origin::Agent);
                            let at = agents.unwrap_or(q.len());
                            q.insert(at, (text.into(), answer.take(), origin));
                        }
                    }
                    // The running task's card shows the new count at once.
                    if let Some(mut v) = lock(&self.last_task).clone() {
                        v["waiting"] = json!(q.len());
                        self.ui.emit("task", v);
                    }
                    if busy != crate::quick::Busy::Queue {
                        running.cancel();
                    }
                    Some(busy)
                }
                None => {
                    *c = Some(cancel.clone());
                    self.agents.store(origin == Origin::Agent, SeqCst);
                    None
                }
            }
        };
        if let Some(busy) = busy {
            match busy {
                crate::quick::Busy::Stop if origin == Origin::Person => {
                    self.person_stops(spoken).await;
                }
                crate::quick::Busy::Stop => self.stop().await,
                crate::quick::Busy::Steer => self.toast("Okay, stopping that and doing this instead.", "info"),
                crate::quick::Busy::Queue => {
                    self.toast(&format!("Next, after this one: {}", crate::quick::kept(text, None)), "info")
                }
            }
            return Ok(());
        }
        let mut text = text.to_string();
        let mut first = None;
        loop {
            self.lost.store(false, SeqCst);
            self.hands.new_order();
            *lock(&self.asked) = text.clone();
            lock(&self.works_in).clear();
            text = lock(&self.again).words(&text, origin);
            let since = unix();
            let r = {
                // On the heap: a whole order is too big to pass on the stack.
                let run = async {
                    let r = caught(Box::pin(self.run(&text, origin, cancel.clone()))).await;
                    r.unwrap_or_else(|why| self.crashed(why, origin))
                };
                let mut run = std::pin::pin!(run);
                match answer.as_mut() {
                    // Nobody waits for the answer any more: that agent stopped it or went away, so it ends here.
                    Some(a) => tokio::select! {
                        r = &mut run => r,
                        _ = a.closed() => {
                            cancel.cancel();
                            run.await
                        }
                    },
                    None => run.await,
                }
            };
            let failed = r.as_ref().map_or(true, |(_, o)| matches!(*o, "Partial" | "Unknown"));
            lock(&self.again).remember(&text, failed, origin);
            // r36c: words too long for the AI in use go back into the box, never lost.
            if origin == Origin::Person && r.as_ref().map_or_else(|e| e, |(t, _)| t).contains(sc_brain::model::TOO_LONG) {
                self.ui.emit("keep_text", json!({ "text": text }));
            }
            self.control_off();
            answered(answer.take(), &r);
            if origin == Origin::Person {
                self.offer_undo(since).await;
            }
            let r = r.map(|_| ());
            match first {
                None => first = Some(r),
                Some(_) => {
                    if let Err(e) = r {
                        self.toast(&e, "warn");
                    }
                }
            }
            let next = {
                let mut c = lock(&self.cancel);
                let mut q = lock(&self.queue);
                q.retain(|w| !w.1.as_ref().is_some_and(|a| a.is_closed()));
                let next = q.pop_front().filter(|_| !lock(&self.saved).state.paused);
                drop(q);
                cancel = Arc::new(Cancel::default());
                *c = next.as_ref().map(|_| cancel.clone());
                self.agents.store(next.as_ref().is_some_and(|n| n.2 == Origin::Agent), SeqCst);
                next
            };
            match next {
                Some((n, a, o)) => (text, answer, origin) = (n, a, o),
                None => break,
            }
        }
        let held = std::mem::take(&mut *lock(&self.held));
        if !held.is_empty() {
            self.tell(&held.join(" "));
        }
        first.unwrap_or(Ok(()))
    }

    /// Whether fixed code does this order, with the programs and windows there are now, while the running request goes
    /// on. Beside an agent's request every such order; beside the person's own only what does not disturb it.
    async fn quick_order(&self, text: &str) -> bool {
        // Hands does not answer: the order waits for its turn, it is not lost.
        let Ok(Reply::Windows(mut ws)) = self.hands.call(Cmd::Windows).await else { return false };
        let mut known = (*sc_brain::planner::known_names()).clone();
        ws.retain(|w| !w.ours);
        known.windows = ws.iter().map(|w| w.title.clone()).collect();
        crate::schedule::quick_order(text, &known)
            && (self.agents.load(SeqCst) || crate::schedule::stands_alone(text, &known, &ws, &lock(&self.works_in)))
    }

    /// The person's own order that waited for its time, done by fixed code, beside whatever runs.
    pub(crate) async fn do_due(&self, text: &str) -> Result<(), String> {
        if lock(&self.saved).state.paused {
            return Err("Space Command is paused, so I did not do it.".into());
        }
        // Nothing else uses Hands: if it is just starting again, this order waits for it.
        if lock(&self.cancel).is_none() {
            self.hands.new_order();
        }
        let stop = lock(&self.beside).clone();
        match self.beside_a_task(text, stop).await {
            Some(r) => r.map(|_| ()),
            None => Err("only the AI can do that now, so I did not do it.".into()),
        }
    }

    /// The person's order that needs no AI, done at once while another request has the turn, which goes on. None: it
    /// needs the AI after all, and nothing was done.
    pub(super) async fn beside_a_task(&self, text: &str, stop: Arc<Cancel>) -> Option<Result<(String, &'static str), String>> {
        let _one = self.one_beside.lock().await;
        if stop.is_on() {
            return Some(Ok(("Stopped.".into(), "Canceled")));
        }
        let since = unix();
        let r = self.run_beside(text, stop).await?;
        // "Try again" stays about the person's own request while that still runs.
        if self.agents.load(SeqCst) {
            lock(&self.again).remember(text, matches!(r.1, "Partial" | "Unknown"), Origin::Person);
        }
        if lock(&self.cancel).is_none() {
            self.control_off();
        }
        self.offer_undo(since).await;
        Some(Ok(r))
    }

    /// One read or step of another agent, in the one place where work runs: never in the middle of the person's own
    /// request, and what the person asks meanwhile waits for it as for any request (A3).
    pub(crate) async fn agents_turn<T>(&self, work: impl std::future::Future<Output = T>) -> Result<T, String> {
        {
            let mut c = lock(&self.cancel);
            if c.is_some() {
                return Err("Space Command is busy with another request. Try again when it is done.".into());
            }
            *c = Some(Arc::default());
            self.agents.store(true, SeqCst);
        }
        let r = caught(work).await;
        let next = {
            let mut c = lock(&self.cancel);
            *c = None;
            lock(&self.queue).pop_front().filter(|_| !lock(&self.saved).state.paused)
        };
        if let Some((text, answer, origin)) = next {
            let (me, halts) = (self.me(), self.halts.load(SeqCst));
            tokio::spawn(async move {
                if let Err(e) = me.ask_at(&text, answer, halts, origin).await {
                    me.toast(&e, "warn");
                }
            });
        }
        r
    }

    /// Ends an agent's own running step: nothing else runs while it has the turn.
    pub(crate) async fn stop_agents_step(&self) {
        self.hands.stop().await;
        if !lock(&self.saved).state.paused {
            self.resume_hands().await;
        }
    }

    /// A money limit from the person's own words; nobody else may change it.
    pub(super) async fn set_money_limit(
        &self,
        m: Result<(&'static str, f64), String>,
        origin: Origin,
    ) -> Result<(String, &'static str), String> {
        let (path, usd) = m.clone().unwrap_or(("limits.daily_usd", 0.0));
        let which = if path == "limits.daily_usd" { "daily" } else { "task" };
        match (m, origin) {
            (Err(e), _) => Err(e),
            // A typo guard, not a cap: above $1000 the person says yes once.
            (_, Origin::Person)
                if usd > 1000.0
                    && !HandsApprover(self.hands.clone())
                        .approve(&format!("Set your {which} limit to ${usd:.2}?"), "That is more than $1000.")
                        .await =>
            {
                Err(format!("Your {which} limit was not changed."))
            }
            (_, Origin::Person) => {
                self.set(path, json!(usd)).await.map(|()| (format!("Your {which} limit is now ${usd:.2}."), "Applied"))
            }
            _ => Err(format!(
                "Only you can change the {which} limit, by typing or saying it yourself or in Settings. A connected app or a scheduled task cannot, so nothing changed."
            )),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    #[test]
    fn money_limit_stop_offers_the_fix_in_words() {
        assert_eq!(money_limit("Raise my daily limit to $5"), Some(Ok(("limits.daily_usd", 5.0))));
        assert_eq!(money_limit("set the limit for each task to 1.50 dollars."), Some(Ok(("limits.task_usd", 1.5))));
        assert_eq!(money_limit("raise my daily limit to $5 and open chrome"), None);
        assert_eq!(money_limit("what is my daily limit"), None);
        // Review r26il #1: only the limit's own words.
        assert_eq!(money_limit("set the task time limit to 30"), None);
        assert_eq!(money_limit("set a reminder to raise my daily limit to 5"), None);
        // #2a: a plain amount, at most 2 decimals; anything else gets a plain reason.
        for bad in ["1e9", "inf", "-5", "5.555", "$"] {
            assert!(money_limit(&format!("raise my daily limit to {bad}")).unwrap().is_err(), "{bad}");
        }
        assert!(limit_hint(2.0, false).contains("Say 'raise my daily limit to $5' or change it in Settings."));
        assert!(limit_hint(0.5, true).contains("Say 'raise my task limit to $1' or change it in Settings."));
        // #2d: never a value at or below the current one.
        for now in [0.0, 0.05, 1.0, 4.99, 5.0, 999.99, 1e7] {
            for task in [false, true] {
                let h = limit_hint(now, task);
                let v: f64 = h.split('$').nth(1).unwrap().split('\'').next().unwrap().parse().unwrap();
                assert!(v > now, "{h}");
            }
        }
    }

    /// Money limits change only from the person's own words, never from a connected agent (MCP).
    #[tokio::test]
    async fn only_the_person_raises_a_money_limit() {
        let dir = std::env::temp_dir().join(format!("sc-app-limit-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let e = crate::mcp_server::ask(&a, "raise my daily limit to $50").await.expect_err("refused");
        assert!(e.contains("Only you can change"), "{e}");
        assert_eq!(a.settings()["limits"]["daily_usd"], 2.0);
        a.ask_as("raise my daily limit to $60", None, Origin::Schedule).await.unwrap(); // ends as a failed task with the reason
        assert_eq!(a.settings()["limits"]["daily_usd"], 2.0);
        a.ask("raise my daily limit to $50").await.unwrap();
        assert_eq!(a.settings()["limits"]["daily_usd"], 50.0);
        // #2b: above $1000 asks once; with no yes (no Hands here), nothing changes.
        a.ask("raise my daily limit to $2000").await.unwrap();
        assert_eq!(a.settings()["limits"]["daily_usd"], 50.0);
        // SEC-005, the fixed phrases: a scheduled job's own words may change looks, another agent's may not.
        let _ = a.ask_as("dark mode", None, Origin::Agent).await;
        assert_ne!(a.settings()["look"]["theme"], "dark");
        // r36s: and an MCP ask hears why, never an empty answer.
        let said = crate::mcp_server::ask(&a, "dark mode").await.unwrap_or_else(|e| e);
        assert!(said.starts_with("Only you can change look.theme"), "{said}");
        a.ask_as("dark mode", None, Origin::Schedule).await.unwrap();
        assert_eq!(a.settings()["look"]["theme"], "dark");
        // SEC-003: only the person's words add a schedule.
        let _ = a.ask_as("in 20 minutes open notepad", None, Origin::Agent).await;
        let _ = a.ask_as("in 20 minutes open notepad", None, Origin::Schedule).await;
        assert!(
            crate::schedule::words("what is scheduled", &a.data_dir().join("schedules.json"))
                .unwrap()
                .unwrap()
                .0
                .contains("Nothing")
        );
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r36c (left 22 Dec): "undo that" just after "dark mode" puts the theme back; after another request it does not.
    #[tokio::test]
    async fn undo_that_takes_back_a_theme_change() {
        let dir = std::env::temp_dir().join(format!("sc-app-undo-theme-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let was = a.settings()["look"]["theme"].clone();
        a.ask("dark mode").await.unwrap();
        assert_eq!(a.settings()["look"]["theme"], "dark");
        for other in [Origin::Agent, Origin::Schedule] {
            let _ = a.ask_as("undo that", None, other).await;
            assert_eq!(a.settings()["look"]["theme"], "dark", "only the person takes their own change back");
        }
        a.ask("undo that").await.unwrap();
        assert_eq!(a.settings()["look"]["theme"], was, "back as it was");
        a.ask("dark mode").await.unwrap();
        let _ = a.ask("what is two plus two").await;
        let _ = a.ask("undo that").await;
        assert_eq!(a.settings()["look"]["theme"], "dark", "only the very next request undoes it");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r36c: a request of 5,000 words is never refused here: the AI in use decides (a pasted text to summarise).
    #[tokio::test]
    async fn a_request_of_5000_words_goes_to_the_ai() {
        let dir = std::env::temp_dir().join(format!("sc-app-long-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let e = a.ask_for(&format!("summarise this: {}", "word ".repeat(5000)), None).await.unwrap_err();
        assert!(e.contains("no AI is chosen"), "it went on to the AI: {e}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r35t: the same request ten times while busy waits in line once; the others are told so at once.
    #[tokio::test]
    async fn the_same_request_ten_times_waits_once() {
        let dir = std::env::temp_dir().join(format!("sc-app-same-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        *lock(&a.cancel) = Some(Arc::new(Cancel::default()));
        let mut waiting = vec![];
        for _ in 0..10 {
            let (tx, rx) = tokio::sync::oneshot::channel();
            waiting.push(rx);
            a.ask_for("Open notepad", Some(tx)).await.unwrap();
        }
        let (tx, rx) = tokio::sync::oneshot::channel();
        a.ask_for("open notepad", Some(tx)).await.unwrap();
        assert_eq!(rx.await.unwrap().unwrap(), ALREADY, "told at once, never left without a reply");
        a.ask_for("open paint", None).await.unwrap();
        let q: Vec<String> = lock(&a.queue).iter().map(|w| w.0.clone()).collect();
        assert_eq!(q, ["Open notepad", "open paint"], "once each, nothing else lost");
        *lock(&a.cancel) = None;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 4, point 15: a question that waits in line gets its own reply, only once it has run.
    #[tokio::test]
    async fn a_queued_question_gets_its_own_reply() {
        let dir = std::env::temp_dir().join(format!("sc-app-ask-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let busy = Arc::new(Cancel::default());
        *lock(&a.cancel) = Some(busy);
        // Review 5, point 15: through the MCP `ask`, a queued failure stays a failure.
        let me = a.clone();
        let second = tokio::spawn(async move { crate::mcp_server::ask(&me, "then tell me a joke").await });
        tokio::task::yield_now().await;
        assert!(!second.is_finished(), "no reply before it has run");
        *lock(&a.cancel) = None;
        let (tx, first) = tokio::sync::oneshot::channel();
        assert!(a.ask_for("what is two plus two", Some(tx)).await.is_err(), "no brain chosen here");
        assert!(first.await.unwrap().unwrap_err().contains("no AI is chosen"));
        let e = second.await.unwrap().expect_err("a failed queued request is an MCP error");
        assert!(e.contains("no AI is chosen"), "the queued one ran and answered for itself");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// One line to the open app as another agent, and the answer with that id.
    async fn agent_says<W, R>(to: &mut W, from: &mut tokio::io::Lines<R>, id: u64, name: &str, args: Value) -> (String, bool)
    where
        W: tokio::io::AsyncWrite + Unpin,
        R: tokio::io::AsyncBufRead + Unpin,
    {
        use tokio::io::AsyncWriteExt;
        let m = json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": {"name": name, "arguments": args}});
        to.write_all(format!("{m}\n").as_bytes()).await.unwrap();
        if id == 0 {
            return Default::default();
        }
        let line = tokio::time::timeout(Duration::from_secs(20), from.next_line()).await.expect("an answer").unwrap().unwrap();
        let v: Value = serde_json::from_str(&line).unwrap();
        (format!("{} {}", v["id"], v["result"]["content"][0]["text"].as_str().unwrap()), v["result"]["isError"] == true)
    }

    /// A3: with the app open, `--mcp` reaches it over its private pipe. What the agent stops is its own: the person's
    /// request goes on through an agent's "stop", both as the tool and as words, and an agent that goes takes its own along.
    #[tokio::test(flavor = "multi_thread")]
    async fn another_agent_works_with_the_open_app_and_stops_only_its_own() {
        use tokio::io::{AsyncBufReadExt, BufReader, duplex, split};
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("door", &ear, Slow(vec![(3000, "An answer.")]));
        let file = dir.join("door.json");
        crate::mcp_server::open_door(a.clone(), file.clone());
        let connect = || {
            let ((ours, theirs), file) = (duplex(1 << 16), file.clone());
            let (r, w) = split(theirs);
            tokio::spawn(async move { crate::mcp_server::carry(&file, Duration::from_secs(3), r, w).await });
            let (r, w) = split(ours);
            (BufReader::new(r).lines(), w)
        };
        // Two at once, each with a pipe of its own.
        let ((mut from, mut to), (mut from2, mut to2)) = (connect(), connect());
        let e = agent_says(&mut to2, &mut from2, 1, "do_step", json!({})).await;
        assert_eq!(e, ("1 Call read_window first.".into(), true));

        let me = a.clone();
        let person = tokio::spawn(async move { me.ask("what is the first thing").await });
        assert!(soon(|| lock(&a.cancel).is_some()).await);
        let e = agent_says(&mut to, &mut from, 1, "read_window", json!({})).await;
        assert!(e.1 && e.0.contains("busy"), "never in the middle of the person's request: {e:?}");
        agent_says(&mut to, &mut from, 0, "ask", json!({"text": "stop"})).await;
        agent_says(&mut to, &mut from, 0, "ask", json!({"text": "what is the second thing"})).await;
        assert!(soon(|| lock(&a.queue).len() == 2).await);
        agent_says(&mut to, &mut from, 0, "stop", json!({})).await;
        let mut said = vec![];
        for _ in 0..3 {
            said.push(tokio::time::timeout(Duration::from_secs(2), from.next_line()).await.expect("at once").unwrap().unwrap());
        }
        assert!(said.iter().all(|s| s.contains("Stopped.")), "{said:?}");
        assert!(!person.is_finished());
        person.await.unwrap().unwrap();
        assert!(soon(|| lock(&a.cancel).is_none()).await);
        let kept: Vec<(String, String)> = a.history.all().iter().map(|d| (d.text.clone(), d.outcome.clone())).collect();
        assert_eq!(kept, [("what is the first thing".to_string(), "Explained".to_string())]);

        // Its own running request ends with the agent: this brain only ever ends when stopped.
        *lock(&a.model) = Some(("slow".into(), Arc::new(Slow(vec![(u64::MAX, "")]))));
        agent_says(&mut to, &mut from, 0, "ask", json!({"text": "what is the third thing"})).await;
        assert!(soon(|| lock(&a.cancel).is_some()).await);
        drop((to, from));
        assert!(soon(|| lock(&a.cancel).is_none()).await, "it ended");

        // Without the word nothing is heard.
        let door: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        let bad = dir.join("bad.json");
        std::fs::write(&bad, json!({"pipe": door["pipe"], "secret": "guess"}).to_string()).unwrap();
        let (mut ours, theirs) = duplex(1 << 16);
        let (r, w) = split(theirs);
        tokio::spawn(async move { crate::mcp_server::carry(&bad, Duration::from_secs(3), r, w).await });
        let m = json!({"jsonrpc": "2.0", "id": 1, "method": "ping"});
        tokio::io::AsyncWriteExt::write_all(&mut ours, format!("{m}\n").as_bytes()).await.unwrap();
        let mut got = String::new();
        let r = tokio::time::timeout(Duration::from_secs(2), tokio::io::AsyncReadExt::read_to_string(&mut ours, &mut got)).await;
        assert!(got.is_empty(), "{r:?} {got}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The test below runs this as another process: an agent's `--mcp` with an AI that ends only when stopped.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_agents_mcp_process() {
        let Ok(lock_name) = std::env::var("SC_TEST_MCP") else { return };
        let (a, dir) = app_with("mcpchild", &Arc::new(Ear::default()), Slow(vec![(u64::MAX, "")]));
        let door = PathBuf::from(std::env::var("SC_TEST_DOOR").unwrap());
        let code = crate::mcp_server::serve_with(a, &lock_name, &door).await;
        let _ = std::fs::remove_dir_all(dir);
        std::process::exit(code);
    }

    /// The person's app starts while an agent's `--mcp` works alone: the agent's task ends and says why, the lock comes to
    /// the app in time, and the same agent goes on through the app, a line it was just writing included.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_agents_mcp_gives_way_to_the_starting_app() {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let lock_name = format!("test-yield-{}", std::process::id());
        let (a, dir) = app_with("mcpyield", &Arc::new(Ear::default()), Slow(vec![(0, "An answer.")]));
        let door = dir.join("door.json");
        let mut child = tokio::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "app::request::tests::an_agents_mcp_process", "--nocapture"])
            .envs([("SC_TEST_MCP", lock_name.as_str().as_ref()), ("SC_TEST_DOOR", door.as_os_str())])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .kill_on_drop(true)
            .spawn()
            .unwrap();
        let (mut to, mut from) = (child.stdin.take().unwrap(), BufReader::new(child.stdout.take().unwrap()).lines());
        let ask = |id: u32, text: &str| {
            let p = json!({"name": "ask", "arguments": {"text": text}});
            json!({"jsonrpc": "2.0", "id": id, "method": "tools/call", "params": p}).to_string() + "\n"
        };
        let mut said = async |id: u32| loop {
            let l = tokio::time::timeout(Duration::from_secs(15), from.next_line()).await.expect("in time").unwrap().unwrap();
            // The test's own lines may stand before it.
            let Some(v) = l.find("{\"").and_then(|i| serde_json::from_str::<Value>(&l[i..]).ok()) else { continue };
            assert_eq!(v["id"], id, "{l}");
            return (v["result"]["content"][0]["text"].as_str().unwrap_or("").to_string(), v["result"]["isError"].clone());
        };
        to.write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"ping\"}\n").await.unwrap();
        said(1).await;
        to.write_all(ask(2, "what is the first thing").as_bytes()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(500)).await;
        let next = ask(3, "what is the second thing");
        let (half, rest) = next.split_at(30);
        to.write_all(half.as_bytes()).await.unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;

        assert!(!crate::win::hold(&lock_name), "the agent's process has it");
        let (t, n) = (Instant::now(), lock_name.clone());
        let mine = tokio::task::spawn_blocking(move || crate::win::take_over(&n, Duration::from_secs(8))).await.unwrap();
        assert!(mine && t.elapsed() < Duration::from_secs(5), "{mine} {:?}", t.elapsed());
        assert_eq!(said(2).await, ("Stopped: the person opened Space Command.".into(), json!(true)));
        crate::mcp_server::open_door(a.clone(), door);
        to.write_all(rest.as_bytes()).await.unwrap();
        assert_eq!(said(3).await, ("An answer.".into(), json!(false)));
        drop(to);
        tokio::time::timeout(Duration::from_secs(5), child.wait()).await.expect("it ends with its agent").unwrap();

        // A holder that does not give way (`--run`) keeps it, and that is known soon.
        let t = Instant::now();
        assert!(!crate::win::take_over(&lock_name, Duration::from_secs(8)) && t.elapsed() < Duration::from_secs(2));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The person comes first: what they ask waits before every waiting request of an agent, and an order that needs no
    /// AI is done at once beside an agent's running request.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_person_comes_before_an_agent() {
        let (a, dir) = app_with("personfirst", &Arc::new(Ear::default()), Slow(vec![(u64::MAX, "")]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "control.mode", json!("act")).unwrap());
        let send = |text: &'static str, origin| {
            let (me, (tx, rx)) = (a.clone(), tokio::sync::oneshot::channel());
            tokio::spawn(async move { me.ask_as(text, Some(tx), origin).await });
            rx
        };
        let waiting = || lock(&a.queue).iter().map(|w| w.0.clone()).collect::<Vec<_>>();
        let mut kept = vec![send("what is the first thing", Origin::Agent)];
        assert!(soon(|| lock(&a.cancel).is_some()).await);
        for (i, (text, origin)) in [
            ("agent two", Origin::Agent),
            ("what is mine", Origin::Person),
            ("agent three", Origin::Agent),
            ("what is mine too", Origin::Person),
        ]
        .into_iter()
        .enumerate()
        {
            kept.push(send(text, origin));
            assert!(soon(|| waiting().len() == i + 1).await);
        }
        assert_eq!(waiting(), ["what is mine", "what is mine too", "agent two", "agent three"]);

        let did = super::super::run::tests::garden_hands(&a).await;
        let quick = send("Close garden diary", Origin::Person);
        let r = tokio::time::timeout(Duration::from_secs(3), quick).await.expect("at once").unwrap();
        assert!(r.is_ok() && lock(&did).len() == 1, "{r:?} {:?}", lock(&did));
        assert!(lock(&a.cancel).is_some() && waiting().len() == 4, "the agent's request goes on");
        a.stop().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The person's own long task and, beside it, `text`: what Hands was told to do, once `text` is done or in line.
    async fn beside_own_task(name: &str, brain: Slow) -> (Arc<App>, PathBuf, Events, Arc<Mutex<Vec<String>>>) {
        let (got, did) = (Events::default(), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui(name, Box::new(Rec(got.clone())), &Arc::new(Ear::default()), brain);
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.speak_replies", json!(false)).unwrap());
        let me = a.clone();
        tokio::spawn(async move { me.ask("what is the first thing").await });
        // With the AI: it asks the Hands below nothing.
        assert!(soon(|| lock(&got).iter().any(|e| e.starts_with("sending "))).await);
        a.edit(|s| store::set_setting(&mut s.state.settings, "control.mode", json!("act")).unwrap());
        let told = did.clone();
        let win = |window, title: &str| sc_core::protocol::Win {
            window,
            title: title.into(),
            program: r"c:\apps\pad.exe".into(),
            front: window == 1,
            administrator: false,
            area: [0, 0, 400, 300],
            ours: false,
        };
        let wins = vec![win(1, "Garden Diary"), win(2, "Shopping List")];
        fake_hands(&a, move |cmd| match cmd.inner() {
            Cmd::Hello { .. } | Cmd::Stop | Cmd::Resume | Cmd::Settings(_) | Cmd::ForgetUndo => Ok(Reply::Done),
            Cmd::Windows => Ok(Reply::Windows(wins.clone())),
            Cmd::Known => Ok(Reply::Known { programs: vec![], profiles: vec![] }),
            Cmd::Instant { text, .. } => {
                lock(&told).push(text.clone());
                Ok(Reply::Instant((text == "mute").then(|| "The sound is off.".into())))
            }
            Cmd::Pc(o) => {
                lock(&told).push(format!("{o:?}"));
                Ok(Reply::Pc(sc_core::pc::PcDone { done: true, said: "Closed it.".into(), near: vec![] }))
            }
            _ => Err("not here".into()),
        })
        .await;
        (a, dir, got, did)
    }
    type Events = Arc<Mutex<Vec<String>>>;

    /// The owner's rule: no work waits for other work. "mute" in the middle of the person's own task is done at once,
    /// and the task keeps its card, its conversation and its "try again".
    #[tokio::test(flavor = "multi_thread")]
    async fn a_quick_order_does_not_wait_for_the_persons_own_task() {
        let (a, dir, got, did) = beside_own_task("ownquick", Slow(vec![(0, "It is "), (6000, "the garden.")])).await;
        let id = lock(&a.last_task).as_ref().unwrap()["id"].clone();
        lock(&a.again).remember("send the list", true, Origin::Person);
        let from = lock(&got).len();
        tokio::time::timeout(Duration::from_secs(3), a.ask("mute")).await.expect("at once").unwrap();
        assert_eq!(*lock(&did), ["mute"]);
        assert!(lock(&a.cancel).is_some() && lock(&a.queue).is_empty(), "the task goes on");
        let card = lock(&a.last_task).clone().unwrap();
        assert!(card["id"] == id && card["status"] == "running", "{card}");
        let new = lock(&got)[from..].to_vec();
        assert!(new.iter().any(|e| e.starts_with("toast ") && e.contains("The sound is off.")), "{new:?}");
        assert!(!new.iter().any(|e| e.starts_with("task ") && !e.contains(id.as_str().unwrap())), "{new:?}");
        assert!(!new.iter().any(|e| e.starts_with("mood ") && e.contains("idle")), "{new:?}");
        assert_eq!(lock(&a.again).words("try again", Origin::Person), "send the list");
        assert_eq!(a.history.all()[0].text, "mute", "kept in History");

        assert!(soon(|| lock(&a.cancel).is_none()).await);
        let talk = || format!("{:?}", lock(&a.turns).1.msgs(Instant::now()));
        assert!(talk().contains("the garden.") && !talk().contains("mute"), "the task's own words: {}", talk());
        let (kit, by) = (a.kit().await, a.brain_now().1);
        let next = format!("{:?}", a.turns_for(&by, &kit, Origin::Person).msgs(Instant::now()));
        assert!(next.contains("the garden.") && next.contains("mute"), "the next request knows both: {next}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// What points at something, turns the PC off or closes the window the task works in waits, as before.
    #[tokio::test(flavor = "multi_thread")]
    async fn what_would_disturb_the_persons_own_task_waits() {
        let (a, dir, _, did) = beside_own_task("ownwaits", Slow(vec![(u64::MAX, "")])).await;
        *lock(&a.works_in) = "Garden Diary".into();
        let wait = ["close it", "shut down", "undo that", "minimise this", "close garden diary"];
        for (i, text) in wait.iter().enumerate() {
            a.ask(text).await.unwrap();
            assert!(lock(&did).is_empty() && lock(&a.queue).len() == i + 1, "{text}: {:?}", lock(&did));
        }
        a.ask("close shopping list").await.unwrap();
        assert!(lock(&did).len() == 1 && lock(&a.queue).len() == wait.len(), "another window: {:?}", lock(&did));
        // This Hands does not know it, so it is for the AI, which is busy with the task.
        a.ask("volume up").await.unwrap();
        assert!(lock(&a.queue).back().is_some_and(|w| w.0 == "volume up"), "{:?}", lock(&a.queue).len());
        assert_eq!(a.history.all().len(), 1, "only what was done is kept");
        a.stop().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The Undo button takes back exactly what it names: something newer, done by the running task or a quick order,
    /// is offered in its place. An old entry is not offered at all, and no agent is offered one.
    #[tokio::test(flavor = "multi_thread")]
    async fn undo_takes_back_only_what_its_button_names() {
        let got = Events::default();
        let (a, dir) = app_with_ui("offer", Box::new(Rec(got.clone())), &Arc::new(Ear::default()), Slow(vec![]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "control.mode", json!("act")).unwrap());
        let (newest, did) = (Arc::new(Mutex::new(("muted the sound", 5))), Arc::new(Mutex::new(vec![])));
        let (list, told) = (newest.clone(), did.clone());
        fake_hands(&a, move |cmd| match cmd.inner() {
            Cmd::Hello { .. } | Cmd::Stop | Cmd::Resume | Cmd::Settings(_) => Ok(Reply::Done),
            Cmd::Windows => Ok(Reply::Windows(vec![])),
            Cmd::Known => Ok(Reply::Known { programs: vec![], profiles: vec![] }),
            Cmd::CanUndo => {
                let (what, at) = *lock(&list);
                Ok(Reply::CanUndo { what: (at > 0).then(|| what.into()), at })
            }
            Cmd::Instant { text, .. } => {
                lock(&told).push(text.clone());
                Ok(Reply::Instant(Some("Done.".into())))
            }
            _ => Err("not here".into()),
        })
        .await;
        let offers = || lock(&got).iter().filter(|e| e.starts_with("undo ")).cloned().collect::<Vec<_>>();
        a.ask("mute").await.unwrap();
        assert!(offers().is_empty(), "done long before this order: {:?}", offers());
        lock(&newest).1 = unix() + 1;
        let _ = a.ask_for("mute", None).await;
        assert!(offers().is_empty(), "an agent's request");
        a.ask("mute").await.unwrap();
        assert!(offers().len() == 1 && offers()[0].contains("muted the sound"), "{:?}", offers());

        let (what, at) = *lock(&newest);
        *lock(&newest) = ("opened Calculator", at + 3);
        lock(&did).clear();
        a.undo_offered(what, at).await.unwrap();
        assert!(lock(&did).is_empty(), "nothing is taken back: {:?}", lock(&did));
        assert!(offers().last().unwrap().contains("opened Calculator"), "{:?}", offers());
        a.undo_offered("opened Calculator", at + 3).await.unwrap();
        assert_eq!(*lock(&did), ["undo that"]);
        lock(&newest).1 = 0;
        assert!(a.undo_offered("opened Calculator", at + 3).await.is_err() && lock(&did).len() == 1);
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Deleted while a task runs: what was there is gone, on disk and in the conversation; the money spent stays; the
    /// task goes on and is kept afterwards.
    #[tokio::test(flavor = "multi_thread")]
    async fn deleting_history_does_not_harm_a_running_task() {
        let (a, dir, _, _) = beside_own_task("forget", Slow(vec![(0, "It is "), (1500, "the garden.")])).await;
        let old = Done { usd: 0.4, ..App::new_job("t0".into(), "an old request", Instant::now(), Origin::Person).record };
        a.history.add(&old, 30).unwrap();
        lock(&a.said_beside).push(("mute".into(), "Muted.".into()));
        let routine = hands_dir(&dir).join("routines").join("Trip.json");
        std::fs::create_dir_all(routine.parent().unwrap()).unwrap();
        std::fs::write(&routine, "{}").unwrap();
        a.forget_history().await.unwrap();
        assert!(a.history.all().is_empty() && lock(&a.said_beside).is_empty());
        assert!((a.spent_today() - 0.4).abs() < 1e-9 && routine.exists());
        assert!(soon(|| lock(&a.cancel).is_none()).await);
        let kept: Vec<_> = a.history.all().iter().map(|d| (d.text.clone(), d.outcome.clone())).collect();
        assert_eq!(kept, [("what is the first thing".to_string(), "Explained".to_string())]);
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn stop_ends_the_task_and_the_quick_order_beside_it() {
        let (a, dir, _, did) = beside_own_task("ownstop", Slow(vec![(u64::MAX, "")])).await;
        let first = a.one_beside.lock().await; // an order before it still runs
        let me = a.clone();
        let quick = tokio::spawn(async move { me.ask("mute").await });
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert!(!quick.is_finished() && lock(&a.queue).is_empty(), "beside the task, not in line");
        a.stop().await;
        drop(first);
        quick.await.unwrap().unwrap();
        assert!(soon(|| lock(&a.cancel).is_none()).await, "the task ended");
        assert!(lock(&did).is_empty(), "{:?}", lock(&did));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33x, point 3: "What can I say?" said or typed opens the list; an agent's words do not.
    #[tokio::test(flavor = "multi_thread")]
    async fn what_can_i_say_opens_the_list() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("saylist", Box::new(Rec(got.clone())), &ear, Slow(vec![]));
        let _ = crate::mcp_server::ask(&a, "What can I say?").await;
        assert!(!lock(&got).iter().any(|e| e == "show_main say"));
        let _ = a.ask("What can I say?").await;
        assert!(lock(&got).iter().any(|e| e == "show_main say"), "{:?}", lock(&got));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 8, B15 and ranked #13: a request that did not succeed is one outcome everywhere: History,
    /// the UI's last task event and MCP.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_unsuccessful_request_is_never_mcp_success() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("outcome", Box::new(Rec(got.clone())), &ear, Slow(vec![]));
        let e = crate::mcp_server::ask(&a, "save that as a routine named \"Morning\"").await;
        assert!(e.is_err(), "{e:?}");
        assert_eq!(a.history.all()[0].outcome, "Partial");
        let last = lock(&got).iter().rev().find(|e| e.starts_with("task ")).cloned().unwrap();
        assert!(last.contains("\"outcome\":\"Partial\""), "{last}");
        let ok = crate::mcp_server::ask(&a, "what do you remember?").await;
        assert!(ok.is_ok(), "{ok:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 8b, #6: words heard before a Stop, or a guide's new look begun before it, never run after it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_turn_from_before_stop_never_runs() {
        let (a, dir) = app_with("turnstop", &Arc::new(Ear::default()), Slow(vec![(0, "Four.")]));
        let before = a.halts.load(SeqCst);
        a.stop().await;
        let (tx, rx) = tokio::sync::oneshot::channel();
        a.ask_at("what is two plus two", Some(tx), before, Origin::Agent).await.unwrap();
        assert!(rx.await.is_err(), "dropped unsent");
        assert!(a.history.all().is_empty());
        let _ = std::fs::remove_dir_all(dir);
    }
}
