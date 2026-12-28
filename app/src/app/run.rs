//! One request from start to reply, in named steps: read the words, answer with no AI where it can, then run
//! the AI, show and speak its progress, and keep the record.

use super::*;

/// Task status and history outcome. A request that halted without a Hands result did not succeed.
fn result_of(r: &sc_brain::planner::Report, lost: bool) -> (&'static str, &'static str) {
    match r.outcome {
        _ if lost && r.steps > 0 => ("failed", "Unknown"),
        None if r.halted.as_deref() == Some("Stopped.") => ("stopped", "Canceled"),
        None if r.halted.as_deref().is_some_and(|h| h.contains("not sure")) => ("failed", "Unknown"),
        None if r.halted.is_some() => ("failed", "Partial"),
        // r38b: a question back is asked and "I could not ..." is not done: neither is a claim of done.
        None => match r.verdict() {
            Some("asked") => ("asked", "Explained"),
            Some(_) => ("failed", "Partial"),
            None => ("done", "Explained"),
        },
        Some(o) => ending(o),
    }
}

/// What Hands says of a task, as the task's status and History's word.
fn ending(o: Outcome) -> (&'static str, &'static str) {
    match o {
        Outcome::Done => ("done", "Verified"),
        Outcome::PartlyDone | Outcome::Failed => ("failed", "Partial"),
        Outcome::Stopped | Outcome::Expired => ("stopped", "Canceled"),
        Outcome::Unknown => ("failed", "Unknown"),
    }
}

/// A brain on this PC that does not answer, said plainly: what is missing, what works meanwhile, the fix (r31y).
fn brain_down(halted: &str, brain: &str) -> Option<String> {
    let id = brain.split(':').next()?;
    if !halted.starts_with("Could not reach the") || !net::connector(id)?.local {
        return None;
    }
    let name = shown(id);
    Some(format!(
        "{name} is not running, so I can't think yet. Short commands like \"scroll down\" work now. Start {name}, then ask again."
    ))
}

/// r33m 5: the brain's "sent: picture, 84 KB" with to whom: the pill line ("Window to Claude") and the Activity line.
/// The signed-in agents (Codex, Claude Code...) run on this PC but send to their company.
fn sent_lines(stage: &str, brain: &str) -> Option<(String, String)> {
    // r34a: a picture to the seeing AI lights the pill too; its line names the model already.
    if stage.starts_with("Sent to the seeing AI") {
        return Some(("Window to the seeing AI".into(), stage.into()));
    }
    let (what, size) = stage.strip_prefix("sent: ")?.split_once(", ")?;
    let id = brain.split(':').next().unwrap_or_default();
    let to = match id {
        "anthropic" | "claude-code" => "Claude",
        "openai" | "codex" => "OpenAI",
        "gemini" | "gemini-cli" => "Gemini",
        "kimi" | "kimi-code" => "Kimi",
        "deepseek" => "DeepSeek",
        "qwen" => "Qwen",
        "glm" => "GLM",
        "grok" => "Grok",
        "mistral" => "Mistral",
        "openrouter" => "OpenRouter",
        "groq" => "Groq",
        "opencode" => "OpenCode",
        _ if net::connector(id).is_some_and(|c| c.local) => "",
        other => other,
    };
    let picture = what == "picture";
    let kind = if picture { "text and a picture" } else { "text only" };
    Some(match to {
        "" => ("Stays on this PC".into(), format!("Stays on this PC: {kind}, {size}")),
        to => (format!("{} to {to}", if picture { "Window" } else { "Text" }), format!("Sent to {to}: {kind}, {size}")),
    })
}

/// What the AI is asked: the person's own words. Only a saved routine's private texts (and a "run X with ..." whose
/// routine list could not be read) stay out; the shortened `shown` is for titles, history and the UI. Review 7's
/// routine fix had sent every "do X with Y" to the AI as "run X with your text".
fn for_ai<'a>(original: &'a str, shown: &'a str, private: bool) -> &'a str {
    if private { shown } else { original }
}

/// A request's words as `run` reads them, before anything runs.
struct Wording {
    /// For titles, history and the UI: the private text of "run X with ..." is out of it.
    shown: String,
    /// It names a saved routine that is not there.
    unchecked: bool,
    /// The saved routines could be read.
    looked: bool,
    names: Vec<String>,
    /// The saved routine it runs, with its private texts.
    given: Option<(String, Vec<String>)>,
    /// The saved routine it runs for each row of a table.
    rows: Option<String>,
    private: bool,
}

/// One request while it runs: its task line in every window, and the record History keeps of it.
pub(super) struct Running {
    id: String,
    origin: Origin,
    title: String,
    start: Instant,
    pub(super) record: Done,
    /// One button under the reply, for a request that did not fail.
    pub(super) next: Option<Value>,
}

/// How a request speaks while the AI works. `line`: the status line the timer may show, whether words came
/// already, and whether steps act on the PC.
#[derive(Clone)]
struct Live {
    line: Arc<Mutex<(String, bool, bool)>>,
    speak: bool,
    cut: u64,
    replies: bool,
}

impl Live {
    /// Spoken only while the person has not cut in since this request began.
    fn may_speak(&self, me: &App) -> bool {
        self.speak && lock(&me.cut).0 == self.cut && !lock(&me.saved).state.paused
    }
}

/// What the AI's updates gave so far: the words, the stages and steps, and when each happened.
struct Progress {
    said: String,
    /// How much of `said` was spoken. After the first step on the PC, words wait for the end result.
    spoken: usize,
    stepped: bool,
    guide: Option<(Value, Option<u64>)>,
    stages: Vec<(String, u64)>,
    last: Duration,
    last_step: Option<String>,
    shown_line: String,
    /// Review 6, #14: when each stage of this request happened, in ms since it was heard.
    trace: Vec<(String, u64)>,
}

impl Progress {
    fn new() -> Self {
        Progress {
            said: String::new(),
            spoken: 0,
            stepped: false,
            guide: None,
            stages: vec![],
            last: Duration::ZERO,
            last_step: None,
            shown_line: String::new(),
            trace: vec![("heard".into(), 0)],
        }
    }

    /// Notes when `name` first happened; later times of it are not kept.
    fn mark_first(&mut self, name: &str, start: Instant) {
        if !self.trace.iter().any(|m| m.0 == name) {
            self.trace.push((name.into(), ms(start)));
        }
    }

    /// Notes when `name` last happened.
    fn mark_last(&mut self, name: &str, start: Instant) {
        match self.trace.iter_mut().find(|m| m.0 == name) {
            Some(m) => m.1 = ms(start),
            None => self.trace.push((name.into(), ms(start))),
        }
    }
}

/// The final reply from the AI's report. Stop wins: an answer that ended after Stop, before any step was proven,
/// is a stopped request, and its last words say so (review 8, #13; seen once in the 100 Stop cycles).
/// `left`: what today's limit had left when the request began.
fn final_reply(report: &mut sc_brain::planner::Report, cancel: &Cancel, settings: &Value, left: f64) -> String {
    if cancel.is_on() && report.halted.is_none() && report.outcome.is_none() {
        report.halted = Some("Stopped.".into());
    }
    // Audit row 31: a cost stop names the limit that stopped it and how to raise it.
    if let Some(h) = report.halted.as_mut().filter(|h| h.contains("cost limit")) {
        let task_usd = settings["limits"]["task_usd"].as_f64().unwrap_or(0.5);
        let daily = settings["limits"]["daily_usd"].as_f64().unwrap_or(2.0);
        let hint = match left < task_usd {
            true => limit_hint(daily, false),
            false => limit_hint(task_usd, true),
        };
        h.push_str(&hint);
        // The planner's own words already end with the stop, so the person reads and hears how to go on too.
        if !report.reply.is_empty() {
            report.reply = format!("{}{hint}", report.reply.trim());
        }
    }
    match (&report.reply, &report.halted) {
        (r, h) if r.is_empty() => h.clone().unwrap_or_default(),
        // The planner already ends with it when it saw the Stop itself.
        (r, Some(h)) if h == "Stopped." && !r.trim_end().ends_with(h.as_str()) => format!("{} Stopped.", r.trim_end()),
        (r, _) => r.trim().to_string(),
    }
}

fn mode(settings: &Value) -> Mode {
    match settings["control"]["mode"].as_str() {
        Some("act") => Mode::Act,
        Some("ask") => Mode::Ask,
        _ => Mode::Guide,
    }
}

/// Stands in when no AI can be used: orders that need none run as always; any other request ends with why.
struct NoAi(String);

#[async_trait::async_trait]
impl Model for NoAi {
    fn name(&self) -> String {
        "none".into()
    }
    async fn load(&self, _: &Cancel, _: sc_brain::model::OnText<'_>) -> Result<(), String> {
        Err(self.0.clone())
    }
    fn absent(&self) -> Option<String> {
        Some(self.0.clone())
    }
    async fn ask(
        &self,
        _: &sc_brain::model::Request,
        _: sc_brain::model::OnText<'_>,
        _: &Cancel,
    ) -> Result<sc_brain::model::Answer, String> {
        Err(self.0.clone())
    }
    fn sees_pictures(&self) -> bool {
        false
    }
}

impl App {
    /// The reply and its outcome as History keeps it; an error when it ended before it had a result.
    pub(super) async fn run(
        &self,
        original: &str,
        origin: Origin,
        cancel: Arc<Cancel>,
    ) -> Result<(String, &'static str), String> {
        let start = Instant::now();
        std::mem::take(&mut *lock(&self.teaching)).cancel();
        // Numbers and marks on screen last until the next order.
        self.ui.emit("numbers", Value::Null);
        self.show_marks(None, vec![]);
        let id = format!("t{}", sc_core::new_id());
        let asked = self.read_request(original).await;
        // From here on, the private text of "run X with ..." is out of the title and history.
        let text = asked.shown.as_str();
        let mut job = self.open_task(id, text, start, origin);
        let settings = self.reply_voice(original, self.settings());
        // r36c: "undo that" just after a setting changed by its words (dark mode) puts the old value back here;
        // anything else goes on to Hands' undo as before. Only the person's very next request may undo it: a
        // connected app or a scheduled job neither uses it nor takes it away.
        let undo = if origin == Origin::Person { lock(&self.undo_setting).take() } else { None };
        if let (Some(old), Some(sc_hands::instant::Instant::Undo)) = (undo, sc_hands::instant::parse(text)) {
            let r = self.undo_settings(old).await;
            return self.close_without_ai(&mut job, r, &settings);
        }
        if let Some(r) = self.set_by_phrase(&mut job, text, &settings, origin).await {
            return r;
        }
        let mut fixed = self.answer_in_words(text, origin).await;
        if fixed.is_none() {
            fixed = self.answer_by_routine(&mut job, &asked, origin).await;
        }
        if let Some(r) = fixed {
            return self.close_without_ai(&mut job, r, &settings);
        }
        // "mute for 10 minutes": mute goes on as the order, unmute comes then (schedule.rs).
        let a_while = if origin == Origin::Person { crate::schedule::split(text) } else { None };
        let left = self.money_left(&settings);
        let (planner, heard_by) = self.planner_for(&settings, left.clone(), origin, &cancel).await;
        let no_ai = planner.model.absent();
        let warm = planner.warm();
        let (live, timer) = self.start_status(&job.id, text, &settings, planner.mode);
        let mut p = Progress::new();
        let mut report = planner
            .run(a_while.as_ref().map_or_else(|| for_ai(original, text, asked.private), |w| &w.0), Some(warm), &mut |u| {
                // Said once, by the end of the request.
                if !matches!(&u, Update::Say(t) if no_ai.as_deref() == Some(t.trim())) {
                    self.on_update(u, &job, text, &live, &mut p)
                }
            })
            .await;
        timer.abort();
        self.keep_conversation(heard_by, &planner, live.cut);
        // Guide mode: teach the steps one at a time, where the AI saw them.
        if let Some((g, window)) = p.guide.take() {
            self.teach(g, window, original, &cancel, origin);
        }
        // Nothing ran and there is no AI to go on with: it ends here, as any request that cannot reach the AI.
        if let Some(why) = no_ai.filter(|w| report.steps == 0 && report.halted.as_ref() == Some(w)) {
            return self.fail(&job, why, &settings);
        }
        if let Some(h) = report.halted.as_mut()
            && let Some(plain) = brain_down(h, &self.brain_now().0)
        {
            *h = plain;
        }
        let mut reply = final_reply(&mut report, &cancel, &settings, left.unwrap_or(0.0));
        if let Some((_, later)) = a_while
            && result_of(&report, self.lost.load(SeqCst)).0 == "done"
        {
            let then = crate::schedule::take_back(self, later).unwrap_or_else(|e| e);
            reply = format!("{reply} {then}").trim().into();
        }
        self.close_task(job, report, p, reply, &settings, &live)
    }

    /// The person's order done by fixed code while another request has the turn. That one keeps the task card, the mood,
    /// the AI and the conversation; this one's answer is a short note, spoken too when it was said aloud. None: only the
    /// AI can do it, and nothing was done.
    pub(super) async fn run_beside(&self, text: &str, cancel: Arc<Cancel>) -> Option<(String, &'static str)> {
        const NO_AI: &str = "I need the AI for the rest of this, and it is busy with your other request.";
        let mut job = Self::new_job(format!("t{}", sc_core::new_id()), text, Instant::now(), Origin::Person);
        let settings = self.settings();
        let planner = Planner {
            model: Arc::new(NoAi(NO_AI.into())),
            vision: None,
            desk: self.hands.clone(),
            kit: self.kit().await,
            mode: mode(&settings),
            budget: Budget { max_steps: limits(&settings).0, max_calls: 1, task_usd: 0.0 },
            pictures: false,
            cancel: cancel.clone(),
            settings: settings.clone(),
            history: Mutex::default(),
            origin: Origin::Person,
        };
        let a_while = crate::schedule::split(text);
        let mut p = Progress::new();
        let order = a_while.as_ref().map_or(text, |w| &w.0);
        let mut report = planner
            .run(order, None, &mut |u| {
                if let Update::Stage(what, _) | Update::Step { what, .. } = u {
                    p.stages.push((what, 0));
                }
            })
            .await;
        if report.steps == 0 && report.halted.as_deref() == Some(NO_AI) {
            return None;
        }
        lock(&self.undo_setting).take(); // "undo that" is now about this order
        let mut reply = final_reply(&mut report, &cancel, &settings, f64::MAX);
        let (status, outcome) = result_of(&report, false);
        if let Some((_, later)) = a_while.filter(|_| status == "done") {
            let then = crate::schedule::take_back(self, later).unwrap_or_else(|e| e);
            reply = format!("{reply} {then}").trim().into();
        }
        self.toast(&reply, if status == "failed" { "warn" } else { "ok" }); // the main window
        self.ui.emit("reply", json!({"id": job.id, "text": reply, "done": true})); // the character and the bar
        let aloud = self.reply_voice(text, settings)["voice"]["speak_replies"] == true;
        if aloud && self.voice.speak_level().is_none() {
            let _ = self.speak(&reply);
        }
        lock(&self.said_beside).push((text.into(), reply.clone()));
        job.record.outcome = outcome.into();
        self.keep_record(job, report, p, status, outcome);
        Some((reply, outcome))
    }

    /// Reads the words: the text to show and keep, and a saved routine they name. Only "run", "replay" and "do"
    /// ask Hands for the routines' names.
    async fn read_request(&self, original: &str) -> Wording {
        let lower = original.trim_start().to_lowercase();
        let names = if ["run ", "replay ", "do "].iter().any(|p| lower.starts_with(p)) {
            self.hands.routines().await.ok()
        } else {
            Some(vec![])
        };
        let shown = crate::quick::kept(original, names.as_deref());
        // A "run X with ..." that is not a saved routine runs nothing and sends its text nowhere (review 8, B4).
        let unchecked = crate::quick::unmatched(original, names.as_deref());
        let looked = names.is_some();
        let names = names.unwrap_or_default();
        let given = crate::quick::routine_named(original, &names);
        let rows = crate::quick::for_each_row(original, &names).filter(|_| given.is_none());
        let private = given.is_some() || unchecked;
        Wording { shown, unchecked, looked, names, given, rows, private }
    }

    /// The task line and the mood show that the request was heard; History's record of it starts.
    fn open_task(&self, id: String, text: &str, start: Instant, origin: Origin) -> Running {
        let job = Self::new_job(id, text, start, origin);
        // A newer mood replaces a reaction at once, so "thinking" waits a moment, unless another mood came first.
        if self.react(Moment::Heard(text)) {
            let (me, n) = (self.me(), self.moods.load(SeqCst));
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(800)).await;
                if me.moods.load(SeqCst) == n {
                    me.mood("thinking");
                }
            });
        } else {
            self.mood("thinking");
        }
        self.show_task(&job, "running", (0, 1), "Reading the request");
        job
    }

    pub(super) fn new_job(id: String, text: &str, start: Instant, origin: Origin) -> Running {
        let title: String =
            if text.chars().count() > 60 { text.chars().take(57).collect::<String>() + "..." } else { text.into() };
        let record = Done {
            id: id.clone(),
            text: crate::quick::for_history(text),
            when: store::now(),
            outcome: "Explained".into(),
            ms: 0,
            usd: 0.0,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: origin == Origin::Person,
            window: None,
            checks: vec![],
        };
        Running { id, origin, title, start, record, next: None }
    }

    /// The task line in every window. `waiting`: requests in line behind this one, from any window or voice.
    fn show_task(&self, job: &Running, status: &str, at: (usize, usize), detail: &str) {
        self.show_task_with(job, status, at, detail, None, None);
    }

    pub(super) fn row_line(&self, job: &Running, at: (usize, usize), n: usize) {
        self.show_task(job, "running", at, &format!("Row {n}"));
    }

    /// `show_task` with what only some events carry. `proven` only on Hands' steps. `outcome` only on the last
    /// event: the same value History keeps (review 8, #13). `checks` on the last event too: the receipt's list,
    /// for the bar's last line.
    fn show_task_with(
        &self,
        job: &Running,
        status: &str,
        (step, steps): (usize, usize),
        detail: &str,
        proven: Option<bool>,
        outcome: Option<(&str, &[Check])>,
    ) {
        let mut v = json!({"id": job.id, "title": job.title, "status": status, "step": step, "steps": steps, "detail": detail,
        "waiting": lock(&self.queue).len()});
        if let Some(p) = proven {
            v["proven"] = json!(p);
        }
        if let Some((o, checks)) = outcome {
            v["outcome"] = json!(o);
            if !checks.is_empty() {
                v["checks"] = json!(checks);
            }
        }
        *lock(&self.last_task) = Some(v.clone());
        self.ui.emit("task", v);
    }

    /// Fixed phrases change settings in milliseconds, even with no brain chosen.
    async fn set_by_phrase(
        &self,
        job: &mut Running,
        text: &str,
        settings: &Value,
        origin: Origin,
    ) -> Option<Result<(String, &'static str), String>> {
        let changes = sc_brain::selfedit::instant(text, settings)?;
        // SEC-005: another agent's "dark mode" is refused here, in one sentence, never handed on to an AI that
        // answered nothing (r36s).
        if let Some(why) = changes.iter().find_map(|(p, _)| sc_brain::access::may_set(origin, p).err()) {
            return Some(self.close_without_ai(job, Err(why), settings));
        }
        let line = changed_line(&changes);
        let before = self.settings();
        let old = changes
            .iter()
            .map(|(p, _)| (*p, before.pointer(&format!("/{}", p.replace('.', "/"))).cloned().unwrap_or(Value::Null)));
        *lock(&self.undo_setting) = Some(old.collect());
        for (p, v) in changes {
            if let Err(e) = self.set(p, v).await {
                return Some(self.close_without_ai(job, Err(e), settings));
            }
        }
        self.ui.emit("reply", json!({"id": job.id, "text": line, "done": true}));
        self.show_task_with(job, "done", (1, 1), "Changed a setting", None, Some(("Applied", &[])));
        job.record.outcome = "Applied".into();
        job.record.ms = ms(job.start);
        self.keep(&job.record);
        self.mood("idle");
        Some(Ok((line, "Applied")))
    }

    /// Puts back the settings the last request changed, and says what they are now.
    async fn undo_settings(&self, old: Vec<(&'static str, Value)>) -> Result<(String, &'static str), String> {
        for (p, v) in &old {
            self.set(p, v.clone()).await?;
        }
        Ok((format!("Undone. {}", changed_line(&old)), "Applied"))
    }

    /// From history, memory, money limits and schedules, with no AI: "what did you do yesterday".
    async fn answer_in_words(&self, text: &str, origin: Origin) -> Option<Result<(String, &'static str), String>> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64);
        let mut fixed =
            crate::quick::recap(text, &self.history.all(), now, crate::win::local_offset()).map(|r| Ok((r, "Explained")));
        if fixed.is_none()
            && let Some(m) = crate::quick::memory(text)
        {
            fixed = match m {
                // Review 8, B7: a fact for this task never reaches the notes; the next request gets it, then it goes.
                crate::quick::Mem::Save(line) if crate::quick::scope(&line).0 == "this task" => {
                    let t = crate::quick::scope(&line).1;
                    // The fact belongs to the brain chosen now: any other brain ends it (review 9c, #3).
                    let (kit, by) = (self.kit().await, self.brain_now().1);
                    let h = self.turns_for(&by, &kit, origin);
                    *lock(self.turns_of(origin)) = (by, h);
                    kit.keep_for_next_task(t);
                    Some(Ok((format!("Remembering for this task: {t}."), "Applied")))
                }
                m => self.memory_words(m),
            };
        }
        // "raise my daily limit to $5": the person's own words, so it works even when today's limit is used up.
        if fixed.is_none()
            && let Some(m) = money_limit(text)
        {
            fixed = Some(self.set_money_limit(m, origin).await);
        }
        // "in 20 minutes run Fill Name", "what is scheduled", "cancel the 9:00 one" (schedule.rs).
        if fixed.is_none() {
            fixed = crate::schedule::heard(self, text, origin);
        }
        if fixed.is_none() {
            fixed = self.marks(text).await;
        }
        fixed
    }

    /// A saved routine named in the words, run with no AI ("run Bench Note"), or the last task saved as one.
    async fn answer_by_routine(
        &self,
        job: &mut Running,
        asked: &Wording,
        origin: Origin,
    ) -> Option<Result<(String, &'static str), String>> {
        if asked.unchecked {
            job.record.private = true;
            return Some(Err(match asked.looked {
                false => "I could not reach your saved routines, so I ran nothing. Try again in a moment.".into(),
                true if asked.names.is_empty() => {
                    "You have no saved routines yet, so I ran nothing and sent your text nowhere.".into()
                }
                true => format!(
                    "No saved routine has that name, so I ran nothing and sent your text nowhere. Yours: {}.",
                    asked.names.join(", ")
                ),
            }));
        }
        if let Some((name, texts)) = asked.given.clone() {
            self.show_task(job, "running", (1, 2), &format!("Running {name}"));
            self.mood("acting");
            job.record.private |= !texts.is_empty();
            return Some(self.replay(&name, texts, false, origin).await.map(|_| (format!("{name} finished."), "Applied")));
        }
        if let Some(name) = &asked.rows {
            self.mood("acting");
            return Some(self.each_row(job, name, origin).await);
        }
        let name = crate::quick::save_named(&asked.shown)?;
        // The newest request that acted on the PC.
        let last = self.history.all().iter().find(|d| d.hands_task.is_some()).cloned();
        Some(match last {
            Some(d) => self
                .save_routine(&d.id, &name, false)
                .await
                .map(|_| (format!("Saved as {name}: {}.", d.text.trim_end_matches('.')), "Applied")),
            None => Err("Nothing I did acted on your PC yet, so there is nothing to save.".into()),
        })
    }

    /// The end of a request answered with no AI: the reply shown and spoken, and kept in History.
    fn close_without_ai(
        &self,
        job: &mut Running,
        r: Result<(String, &'static str), String>,
        settings: &Value,
    ) -> Result<(String, &'static str), String> {
        lock(self.turns_of(job.origin)).1.order_over();
        // The person's own Stop is no failure: a table or a routine stopped on the way says how far it came.
        let stopped = lock(&self.cancel).as_ref().is_some_and(|c| c.is_on());
        let (reply, outcome) = r.unwrap_or_else(|e| (e, if stopped { "Canceled" } else { "Partial" }));
        let mut shown = repair::reply(&job.id, &reply, (outcome == "Partial").then_some(reply.as_str()), false);
        if let Some(next) = job.next.take() {
            shown["next"] = next;
        }
        self.ui.emit("reply", shown);
        let status = match outcome {
            "Partial" => "failed",
            "Canceled" => "stopped",
            _ => "done",
        };
        // The step it ended at gets the page's cross or square: the row after the last one that is done.
        let rows = &job.record.steps;
        let at = rows.len() + usize::from(status != "done" && rows.last().is_some_and(|s| s.outcome == "Applied"));
        self.show_task_with(job, status, (at.max(1), at.max(1)), &reply, None, Some((outcome, &[])));
        if settings["voice"]["speak_replies"] == true {
            let _ = self.speak(&reply);
        }
        job.record.outcome = outcome.into();
        job.record.ms = ms(job.start);
        self.keep(&job.record);
        self.mood("idle");
        Ok((reply, outcome))
    }

    /// A request that cannot go to the AI ends here, with why; History does not keep it.
    pub(super) fn fail(&self, job: &Running, why: String, settings: &Value) -> Result<(String, &'static str), String> {
        self.ui.emit("reply", repair::reply(&job.id, &why, Some(&why), false));
        self.show_task(job, "failed", (0, 1), &why);
        if settings["voice"]["speak_replies"] == true {
            let _ = self.speak(&why);
        }
        self.mood("idle");
        Err(why)
    }

    /// What today's limit has left, or why nothing is left.
    pub(super) fn money_left(&self, settings: &Value) -> Result<f64, String> {
        let daily = settings["limits"]["daily_usd"].as_f64().unwrap_or(2.0);
        let spent = self.spent_today();
        if spent >= daily {
            return Err(format!("Today's limit of ${daily:.2} is used up.{}", limit_hint(daily, false)));
        }
        Ok(daily - spent)
    }

    /// The planner for this request: the chosen brain and the AI that sees for it, its tools, its earlier turns and
    /// its limits. Also who answered before, for the conversation kept afterwards.
    async fn planner_for(
        &self,
        settings: &Value,
        left: Result<f64, String>,
        origin: Origin,
        cancel: &Arc<Cancel>,
    ) -> (Planner, String) {
        let (brain, heard_by) = self.brain_now();
        // A brain that cannot see gets no picture: it reads the window's controls, unless a seeing AI looks for it.
        let caps = match brain.strip_prefix("ollama:") {
            Some(name) => {
                let base = net::ollama_base(&lock(&self.saved).fields);
                net::ollama_caps(&base, name).await
            }
            None => None,
        };
        // r39t, r39v: with no AI to use (none chosen, today's limit used up, a model that cannot act), the built-in
        // orders still run; only what needs the AI says why it cannot. They cost nothing, so no money limit ends them.
        let ai = left.and_then(|left| Ok((self.model()?, net::brain_sees(&brain, caps.as_deref())?, left)));
        let able = ai.is_ok();
        let (model, sees, left) = ai.unwrap_or_else(|why| (Arc::new(NoAi(why)), false, f64::MAX));
        let vision = if able { self.vision() } else { None };
        let pictures = settings["privacy"]["send_screen"] != "never" && (vision.is_some() || sees);
        let kit = self.kit().await;
        let history = Mutex::new(self.turns_for(&heard_by, &kit, origin));
        let planner = Planner {
            model,
            vision,
            desk: self.hands.clone(),
            kit,
            mode: mode(settings),
            budget: Budget {
                max_steps: limits(settings).0,
                max_calls: limits(settings).1,
                // A task stops at today's limit too, not only at its own (review 8, B24).
                task_usd: settings["limits"]["task_usd"].as_f64().unwrap_or(0.5).min(left),
            },
            pictures,
            cancel: cancel.clone(),
            settings: settings.clone(),
            history,
            origin,
        };
        (planner, heard_by)
    }

    /// Human rule 4: after 700 ms with nothing said, "Thinking"; after 2.5 s "One moment." aloud; after 10 s, say it
    /// goes on.
    fn start_status(&self, id: &str, text: &str, settings: &Value, mode: Mode) -> (Live, tokio::task::JoinHandle<()>) {
        let first_line = sc_brain::planner::status_line("starting", text, None);
        let line = Arc::new(Mutex::new((first_line, false, mode == Mode::Act)));
        let speak = settings["voice"]["speak_replies"] == true;
        if speak {
            self.voice.ready();
        }
        let live = Live { line, speak, cut: lock(&self.cut).0, replies: settings["overlay"]["replies"] != false };
        let timer = {
            let (me, live, id) = (self.me(), live.clone(), id.to_string());
            tokio::spawn(async move {
                tokio::time::sleep(Duration::from_millis(700)).await;
                let said = || lock(&live.line).1;
                // One word, never the request said back (r33c): "Closing the top window" read as an echo.
                if !said() && live.replies {
                    me.ui.emit("reply", json!({"id": id, "text": "Thinking", "done": false}));
                }
                // Aloud only when it takes long, or a quick answer cuts it off; never the request read back.
                tokio::time::sleep(Duration::from_millis(1800)).await;
                if !said() && live.may_speak(&me) {
                    let _ = me.speak("One moment.");
                }
                tokio::time::sleep(Duration::from_millis(7500)).await;
                // In Act mode steps pause when the person uses the mouse, so only the other modes go on unseen.
                if !lock(&live.line).2 {
                    me.toast("This takes a while. Carry on with other things; the answer will show here.", "ok");
                }
            })
        };
        (live, timer)
    }

    /// One update from the AI at work, shown, spoken and noted as it comes.
    fn on_update(&self, u: Update, job: &Running, text: &str, live: &Live, p: &mut Progress) {
        match u {
            Update::Say(t) => self.on_words(t, job, live, p),
            Update::Stage(s, at) => self.on_stage(s, at, job, text, live, p),
            Update::Guide { steps, window } => p.guide = Some((steps, window)),
            Update::Setting(..) => {}
            Update::Watch { window, title, until } => self.watch(window, title, until),
            // The pop-up shows the exact text and time; the AI is told the same.
            Update::Schedule(a, done) => {
                let said = crate::schedule::asked(self, &a);
                self.toast(&said, "info");
                let _ = done.set(said);
            }
            Update::Activity(kind) => self.activity(json!(kind), None),
            // f28: the bar's target lock.
            Update::Target(t) => {
                lock(&self.works_in).clone_from(&t);
                self.ui.emit("target", json!({"id": job.id, "title": t}));
            }
            Update::Step { what, proven } => {
                p.stepped = true;
                p.mark_first("first step", job.start);
                p.mark_last("last step", job.start);
                let at = (p.stages.len() + 1, p.stages.len() + 2);
                self.show_task_with(job, "running", at, &what, Some(proven), None);
                p.stages.push((what.clone(), 0));
                p.last_step = Some(what);
            }
        }
    }

    /// Words of the reply as they stream: shown, and spoken sentence by sentence until a step acts on the PC.
    fn on_words(&self, t: String, job: &Running, live: &Live, p: &mut Progress) {
        if p.said.is_empty() {
            self.mood("speaking");
            lock(&live.line).1 = true;
        }
        if !p.stepped && live.may_speak(self) {
            if p.said.is_empty() {
                self.voice.hush();
            }
            match self.speak_more(&t, p.said.is_empty()) {
                Ok(_) => p.mark_first("first sound", job.start),
                Err(e) => self.toast(&e, "warn"),
            }
            p.spoken = p.said.len() + t.len();
        }
        p.said.push_str(&t);
        if live.replies {
            self.ui.emit("reply", json!({"id": job.id, "text": p.said, "done": false}));
        }
    }

    /// A stage of the AI's work: the mood, and one status line on the task line for each new thing it does.
    fn on_stage(&self, s: String, at: Duration, job: &Running, text: &str, live: &Live, p: &mut Progress) {
        if let Some((pill, line)) = sent_lines(&s, &self.brain_now().0) {
            self.ui.emit("sending", json!({"text": pill}));
            p.stages.push((line, (at - p.last).as_millis() as u64));
            p.last = at;
            return;
        }
        if s.starts_with("AI reply") {
            self.ui.emit("sending", Value::Null);
        }
        let mood = if s.contains("read") || s.contains("look") {
            "searching"
        } else if s.contains("step") {
            "acting"
        } else {
            "thinking"
        };
        if p.said.is_empty() || mood != "thinking" {
            self.mood(mood);
        }
        let line = sc_brain::planner::status_line(&s, text, p.last_step.as_deref());
        // Several stages give the same line ("Looking for the Bold button"): one step line each.
        if p.shown_line != line {
            self.show_task(job, "running", (p.stages.len() + 1, p.stages.len() + 2), &line);
            p.shown_line.clone_from(&line);
        }
        lock(&live.line).0 = line;
        if s.starts_with("AI reply 1 ended") {
            p.mark_first("planned", job.start);
        }
        p.stages.push((s, (at - p.last).as_millis() as u64));
        p.last = at;
    }

    /// The conversation goes on with the next request; what the person said over the reply is part of it.
    fn keep_conversation(&self, heard_by: String, planner: &Planner, cut: u64) {
        let turns = self.turns_of(planner.origin);
        *lock(turns) = (heard_by, std::mem::take(&mut *lock(&planner.history)));
        let (cuts, heard) = *lock(&self.cut);
        if cuts != cut {
            lock(turns).1.heard(heard);
        }
    }

    /// The end of a request the AI ran: the reply in every window, a notification and a reaction, the rest of
    /// the reply out loud, then the record in History.
    fn close_task(
        &self,
        job: Running,
        report: sc_brain::planner::Report,
        mut p: Progress,
        reply: String,
        settings: &Value,
        live: &Live,
    ) -> Result<(String, &'static str), String> {
        {
            let mut s = lock(&self.saved);
            let role = s.state.roles.get("brain").cloned().flatten().unwrap_or_default();
            if answered(&mut s.state.connections, &role, &report) {
                drop(s);
                self.changed();
            }
        }
        let (status, outcome) = result_of(&report, self.lost.load(SeqCst));
        if report.calls > 0 && report.halted.is_none() && !report.reply.is_empty() {
            self.started(&self.brain_now().0, Ok(()));
        } else if report.calls == 0 && status == "failed" && !self.brain_down() {
            self.warm(); // the AI may be what failed: a start tells, and one that runs answers at once
        }
        let failed = (status == "failed").then(|| report.halted.as_deref().unwrap_or("A step did not work.")); // never the AI's own words: "sign in" there is no key problem
        if failed.is_some_and(|why| why.contains(crate::runtime::server::WONT_START)) {
            self.look_again_at_the_brain();
        }
        lock(&self.again).acted = report.steps > 0;
        self.ui.emit("reply", repair::reply(&job.id, &reply, failed, report.steps > 0));
        // A failed order with no reason of its own has it in the reply, and the pages have one word for its end.
        let detail = report.halted.clone().unwrap_or_else(|| if status == "failed" { "" } else { outcome }.to_string());
        let n = p.stages.len().max(1);
        self.show_task_with(&job, status, (n, n), &detail, None, Some((outcome, &report.checks)));
        if let Some((t, x)) =
            notice(settings["general"]["notifications"] != false, self.locked(), Some((status, job.start.elapsed())), &job.title)
        {
            self.ui.notify(t, &x);
        }
        self.react(match status {
            "done" | "asked" => Moment::Done { steps: report.steps as usize },
            "stopped" => Moment::Stopped,
            _ => Moment::Failed,
        });
        if !reply.is_empty() && live.may_speak(self) && status != "stopped" {
            self.speak_rest(&reply, &job, &mut p);
        }
        self.keep_record(job, report, p, status, outcome);
        self.mood("idle");
        Ok((reply, outcome))
    }

    /// What was spoken is not said again; speak only what the final reply adds, or all of it if it differs.
    fn speak_rest(&self, reply: &str, job: &Running, p: &mut Progress) {
        p.mark_first("first sound", job.start);
        // Compared without the spaces at both ends: the final reply is trimmed, the streamed words are not.
        let heard = p.said[..p.spoken].trim();
        let r = match reply.trim().strip_prefix(heard) {
            Some(rest) if !heard.is_empty() => self.speak_more(rest, false).map(|_| self.voice.say_end()),
            _ => self.speak(reply),
        };
        if let Err(e) = r {
            self.toast(&e, "warn");
        }
    }

    /// History's record of a request the AI ran: its time, cost, steps, stages and receipt.
    fn keep_record(&self, mut job: Running, report: sc_brain::planner::Report, p: Progress, status: &str, outcome: &'static str) {
        let record = &mut job.record;
        record.outcome = if status == "asked" { "Asked" } else { outcome }.into();
        record.ms = ms(job.start);
        record.usd = report.cost;
        // Stages before the last happened; the last one carries how the request ended.
        let last = p.stages.len().saturating_sub(1);
        record.steps = p
            .stages
            .iter()
            .enumerate()
            .map(|(i, (s, ms))| StepLine {
                text: s.clone(),
                outcome: if i == last && status != "done" { outcome } else { "Applied" }.into(),
                ms: *ms,
            })
            .collect();
        // Each part of the order Hands ran as its own task, with how that part ended.
        for r in report.parts.into_iter().filter(|r| !r.receipt.is_empty()) {
            record.steps.push(StepLine { text: r.receipt, outcome: ending(r.outcome).1.into(), ms: 0 });
        }
        record.stages = p.stages;
        record.trace = p.trace;
        record.hands_task = report.task.clone();
        record.private = report.private;
        record.window = report.window.clone();
        record.checks = report.checks.clone();
        self.keep(record);
    }

    /// Adds to History; a failure is said, never dropped (r35t: a full disk while saving).
    pub(super) fn keep(&self, record: &Done) {
        if let Err(e) = self.history.add(record, self.history_days()) {
            self.toast(&format!("Could not save this in History: {}", crate::store::plain_io(&e)), "warn");
        }
    }

    // ------------------------------------------------------------ connections
}

#[cfg(test)]
pub(super) mod tests {
    use super::*;

    use crate::app::tests::*;

    use sc_brain::planner::Report;
    #[test]
    fn the_ai_gets_the_persons_words_unless_they_are_a_routines_private_text() {
        let names = vec!["Bench Note".to_string()];
        let ask = "do the dishes with Sam";
        assert_eq!(for_ai(ask, &crate::quick::kept(ask, Some(&names)), false), ask);
        let run = "run Bench Note with my PIN 4417";
        assert_eq!(for_ai(run, &crate::quick::kept(run, Some(&names)), true), "run Bench Note with your text");
    }

    /// An order done as two Hands tasks keeps both receipts, each with its own ending, whatever the whole order's is.
    #[test]
    fn every_part_of_an_order_is_in_its_receipt() {
        let dir = std::env::temp_dir().join(format!("sc-app-parts-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        let part = |n: u32| sc_brain::planner::Ran {
            task: format!("h{n}"),
            receipt: format!("receipt {n}"),
            outcome: if n == 1 { Outcome::PartlyDone } else { Outcome::Done },
        };
        let mut r = Report::default();
        (r.parts, r.task, r.receipt) = (vec![part(1), part(2)], Some("h2".into()), Some("receipt 1\nreceipt 2".into()));
        let job = App::new_job("t1".into(), "press Bold, then press Save", Instant::now(), Origin::Person);
        a.keep_record(job, r, Progress::new(), "failed", "Partial");
        let d = a.history.all()[0].clone();
        let steps: Vec<_> = d.steps.iter().map(|s| (s.text.as_str(), s.outcome.as_str())).collect();
        assert_eq!(steps, [("receipt 1", "Partial"), ("receipt 2", "Verified")]);
        assert_eq!(d.hands_task.as_deref(), Some("h2"), "a routine is made from the last");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Seen in the room: "open discord" with no Discord there said "Failed" and beside it "Partial", our own name for the end.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_end_of_a_failed_order_never_shows_our_own_word_for_it() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("endword", Box::new(Rec(got.clone())), &ear, Slow(vec![]));
        let mut r = Report::default();
        r.outcome = Some(Outcome::Failed);
        let job = App::new_job("t1".into(), "open discord", Instant::now(), Origin::Person);
        let live = Live { line: Arc::default(), speak: false, cut: 0, replies: true };
        a.close_task(job, r, Progress::new(), "I found no Discord on this PC.".into(), &a.settings(), &live).unwrap();
        let last = lock(&got).iter().rev().find(|e| e.starts_with("task ")).cloned().unwrap();
        assert!(last.contains("\"detail\":\"\"") && last.contains("\"outcome\":\"Partial\""), "{last}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 3, point 6: a refusal or a failed AI request is never shown as done.
    #[test]
    fn what_goes_to_which_ai_is_said() {
        let s = |stage: &str, brain: &str| sent_lines(stage, brain).unwrap();
        assert_eq!(
            s("sent: picture, 84 KB", "anthropic:claude"),
            ("Window to Claude".into(), "Sent to Claude: text and a picture, 84 KB".into())
        );
        assert_eq!(s("sent: text, 2 KB", "codex"), ("Text to OpenAI".into(), "Sent to OpenAI: text only, 2 KB".into()));
        assert_eq!(s("sent: picture, 9 KB", "ollama:qwen3.5:4b").0, "Stays on this PC");
        assert!(sent_lines("AI reply 1 ended", "anthropic").is_none());
        let seen = "Sent to the seeing AI (gpt-4o): text and a picture, 84 KB";
        assert_eq!(s(seen, "ollama:qwen3.5:4b"), ("Window to the seeing AI".into(), seen.into()));
    }

    #[test]
    fn halted_requests_are_not_done() {
        let r = |halted: Option<&str>, outcome| {
            let mut r = Report::default();
            (r.halted, r.outcome) = (halted.map(String::from), outcome);
            r
        };
        assert_eq!(result_of(&r(None, None), false), ("done", "Explained"));
        let said = |t: &str| {
            let mut r = Report::default();
            r.reply = t.into();
            r
        };
        assert_eq!(result_of(&said("Which window do you mean?"), false), ("asked", "Explained"));
        assert_eq!(result_of(&said("I could not find that in this window."), false), ("failed", "Partial"));
        assert_eq!(result_of(&said("It is due on 3 January."), false), ("done", "Explained"));
        assert_eq!(result_of(&r(Some("I did not do that: blocked"), None), false), ("failed", "Partial"));
        assert_eq!(result_of(&r(Some("I am not sure the command ran."), None), false), ("failed", "Unknown"));
        assert_eq!(result_of(&r(Some("Stopped."), None), false), ("stopped", "Canceled"));
        assert_eq!(result_of(&r(None, Some(Outcome::Done)), false), ("done", "Verified"));
    }

    /// Review 8, #13 (seen in the 100 Stop cycles): a request stopped mid-answer ends saying it was stopped.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reply_stopped_midway_says_stopped() {
        // Also stopped before the first word (the soak's "Stopped. Stopped.").
        for (name, said) in [("midstop", vec![(0, "1 2 3 "), (3000, "4 5 6")]), ("cut", vec![(u64::MAX, "")])] {
            let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
            let (a, dir) = app_with_ui(name, Box::new(Rec(got.clone())), &ear, Slow(said));
            let me = a.clone();
            let run = tokio::spawn(async move { me.ask("count to six").await });
            // Mid-answer: after the first words, long before the rest.
            let first = || lock(&got).iter().any(|e| e.starts_with("reply ") && e.contains("1 2 3"));
            if name == "midstop" {
                assert!(soon(first).await, "{:?}", lock(&got));
            }
            tokio::time::sleep(Duration::from_millis(300)).await;
            a.stop().await;
            run.await.unwrap().unwrap();
            let last = lock(&got).iter().rev().find(|e| e.starts_with("reply ") && e.contains("\"done\":true")).cloned().unwrap();
            assert_eq!(last.matches("Stopped.").count(), 1, "said once: {last}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Human rule 1 and 3: "One moment." aloud, once, when an answer takes long; a quick one is all that is heard, and
    /// the request is never read back.
    #[tokio::test(flavor = "multi_thread")]
    async fn only_a_slow_answer_is_announced_and_never_with_the_persons_words() {
        for (name, after, want) in [("status", 4000, vec!["One moment."]), ("quick", 1400, vec![])] {
            let ear = Arc::new(Ear::default());
            let (a, dir) = app_with(name, &ear, Slow(vec![(after, "It is sunny today.")]));
            a.ask("open the weather in Paris").await.unwrap();
            let said = lock(&ear.said).clone();
            let first = said.iter().position(|s| s.contains("sunny")).expect("the answer is spoken");
            assert_eq!(said[..first], want, "{said:?}");
            assert_eq!(said.iter().filter(|s| *s == "One moment.").count(), want.len(), "{said:?}");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// Review 6, #14: a request keeps when it was heard, planned and first spoken, and its receipt shows it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_request_keeps_its_timing_trace() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("trace", &ear, Slow(vec![(60, "Four.")]));
        a.ask("what is two plus two").await.unwrap();
        let id = a.history.all()[0].id.clone();
        let trace = a.receipt(&id).unwrap()["trace"].clone();
        let at = |s: &str| trace.as_array().and_then(|t| t.iter().find(|m| m[0] == s)).and_then(|m| m[1].as_u64());
        assert_eq!(at("heard"), Some(0), "{trace}");
        assert!(at("planned").is_some_and(|p| p >= 60), "{trace}");
        assert!(at("first sound").is_some_and(|f| f >= at("planned").unwrap_or(0) - 60), "{trace}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// The face shows what it heard ("haha" laughs) before it thinks: "thinking" waits about 800 ms, the request does not.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_reaction_shows_before_thinking() {
        let (ear, seen) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let brain = Slow(vec![(4000, "Why did the chicken cross the road?")]);
        let (a, dir) = app_with_ui("react", Box::new(Rec(seen.clone())), &ear, brain);
        let me = a.clone();
        let run = tokio::spawn(async move { me.ask("haha tell me a joke").await });
        let moods = || lock(&seen).iter().filter(|e| e.starts_with("mood ")).cloned().collect::<Vec<_>>();
        assert!(soon(|| !moods().is_empty()).await);
        let m = moods();
        assert!(m.len() == 1 && m[0].contains("laughing"), "the reaction stays up: {m:?}");
        assert!(soon(|| moods().len() > 1).await);
        let m = moods();
        assert!(!run.is_finished(), "the request is still running");
        assert!(m.len() == 2 && m[1].contains("\"thinking\""), "thinking follows: {m:?}");
        run.await.unwrap().unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A paid brain whose every answer breaks off after the service began: each call is billed `0.3`.
    struct Breaks(Arc<Mutex<f64>>);
    #[async_trait::async_trait]
    impl Model for Breaks {
        fn name(&self) -> String {
            "breaks".into()
        }
        async fn ask(
            &self,
            r: &sc_brain::model::Request,
            _: sc_brain::model::OnText<'_>,
            _: &Cancel,
        ) -> Result<sc_brain::model::Answer, String> {
            *lock(&self.0) += self.most(r);
            Err("The answer was cut off.".into())
        }
        fn most(&self, _: &sc_brain::model::Request) -> f64 {
            0.3
        }
        fn failed_cost(&self, r: &sc_brain::model::Request, _: &str) -> f64 {
            self.most(r)
        }
    }

    /// Review 9, #12: repeated interrupted calls are each charged, so together they never pass the daily cap.
    #[tokio::test(flavor = "multi_thread")]
    async fn interrupted_calls_never_pass_the_daily_cap() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("dailycap", &ear, Slow(vec![]));
        let billed = Arc::new(Mutex::new(0.0));
        *lock(&a.model) = Some(("slow".into(), Arc::new(Breaks(billed.clone()))));
        a.edit(|s| store::set_setting(&mut s.state.settings, "limits.daily_usd", json!(1.0)).unwrap());
        for _ in 0..6 {
            let _ = a.ask("what is two plus two").await;
        }
        let billed = *lock(&billed);
        assert!(billed > 0.0 && billed <= 1.0, "billed {billed}");
        assert!((a.spent_today() - billed).abs() < 1e-9, "spent {} billed {billed}", a.spent_today());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31l: every early end of `run`, and the cost-limit hint, pinned before `run` was split into steps.
    #[tokio::test(flavor = "multi_thread")]
    async fn each_end_of_a_request_keeps_its_reply_and_record() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("runends", Box::new(Rec(got.clone())), &ear, Slow(vec![]));
        let go = |t: &'static str| a.run(t, Origin::Person, Arc::new(Cancel::default()));
        let ok = |r: &str, o: &'static str| Ok((r.to_string(), o));
        let set = |p: &str, v: f64| a.edit(|s| store::set_setting(&mut s.state.settings, p, json!(v)).unwrap());
        assert_eq!(go("hide text background").await, ok("Background is now none.", "Applied"));
        assert_eq!(go("what did you do today").await, ok("Today I did 1 thing: hide text background (done).", "Explained"));
        let none = "Nothing I did acted on your PC yet, so there is nothing to save.";
        assert_eq!(go("save that as a routine called Foo").await, ok(none, "Partial"));
        let model = lock(&a.model).take();
        a.edit(|s| s.state.roles.insert("brain".into(), None));
        assert_eq!(go("what is two plus two").await, Err("I can't think yet: no AI is chosen. Short commands like \"scroll down\" work now. Choose one in Connections, AI models.".into()));
        assert_eq!(go("stop").await, ok("Nothing is running.", "Explained"));
        // A watched window holds a copy of its stop: something runs, so that is not said.
        let watch = lock(&a.watches).clone();
        assert!(go("stop").await.is_err());
        drop(watch);
        a.edit(|s| s.state.roles.insert("brain".into(), Some("slow".into())));
        *lock(&a.model) = model;
        assert_eq!(go("what is two plus two").await, ok("", "Explained"));
        *lock(&a.model) = Some(("slow".into(), Arc::new(Breaks(Arc::new(Mutex::new(0.0))))));
        assert_eq!(go("what is three plus three").await, ok("The answer was cut off.", "Partial"));
        // A cost stop: the task's own limit, then today's, each with its fix in words in the reply and on the task line.
        set("limits.task_usd", 0.2);
        let stop = |usd: &str, raise: &str| {
            let why = format!("The next AI call could pass this task's cost limit of ${usd}, so I stopped.");
            Ok((format!("{why} Say '{raise}' or change it in Settings."), "Partial"))
        };
        assert_eq!(go("what is four plus four").await, stop("0.20", "raise my task limit to $1"));
        let hint = |which: &str| lock(&got).iter().rev().find(|l| l.starts_with("task ")).unwrap().contains(which);
        assert!(hint("Say 'raise my task limit to $1'"), "{:?}", lock(&got));
        set("limits.task_usd", 0.5);
        set("limits.daily_usd", 0.4);
        assert_eq!(go("what is five plus five").await, stop("0.10", "raise my daily limit to $5"));
        assert!(hint("Say 'raise my daily limit to $5'"), "{:?}", lock(&got));
        set("limits.daily_usd", 0.3);
        let used = "Today's limit of $0.30 is used up. Say 'raise my daily limit to $5' or change it in Settings.";
        assert_eq!(go("what is six plus six").await, Err(used.into()));
        let kept: Vec<(String, String)> = a.history.all().iter().map(|d| (d.text.clone(), d.outcome.clone())).collect();
        let want = [
            ("what is five plus five", "Partial"),
            ("what is four plus four", "Partial"),
            ("what is three plus three", "Partial"),
            ("what is two plus two", "Explained"),
            ("stop", "Explained"),
            ("save that as a routine called Foo", "Partial"),
            ("what did you do today", "Explained"),
            ("hide text background", "Applied"),
        ];
        assert_eq!(kept, want.map(|(t, o)| (t.to_string(), o.to_string())));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31s bug 6 (outsider's test): an answer that ends in a newline is spoken once, even though the reply is trimmed.
    #[tokio::test(flavor = "multi_thread")]
    async fn r31s_6_an_answer_is_spoken_once() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("r31s6", &ear, Slow(vec![(0, "It is four. "), (0, "Easy one.\n")]));
        a.ask("what is two plus two").await.unwrap();
        let said = lock(&ear.said).join("|");
        assert_eq!(said.matches("Easy one").count(), 1, "{said}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31s bug 12: a fixed phrase whose setting cannot be saved ends its task like every other end: the card
    /// says it failed, the reply says why, and the mood goes back.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_phrase_setting_that_cannot_be_saved_ends_the_task() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("phrasefail", Box::new(Rec(got.clone())), &ear, Slow(vec![]));
        // No such setting any more: saving it fails.
        a.edit(|s| s.state.settings["overlay"] = json!("broken"));
        let r = a.run("hide text background", Origin::Person, Arc::new(Cancel::default())).await;
        assert_eq!(r, Ok(("Unknown setting: overlay.background".into(), "Partial")));
        let last = |kind: &str| lock(&got).iter().rev().find(|e| e.starts_with(kind)).cloned().unwrap_or_default();
        assert!(last("task ").contains("\"status\":\"failed\""), "{}", last("task "));
        assert!(last("mood ").contains("idle"), "{}", last("mood "));
        assert!(last("reply ").contains("Unknown setting"), "{}", last("reply "));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A Hands with one window, "Garden Diary": it answers like the real one and keeps the PC orders it was given.
    pub(crate) async fn garden_hands(a: &App) -> Arc<Mutex<Vec<sc_core::pc::Pc>>> {
        use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
        let (ours, theirs) = tokio::io::duplex(1 << 16);
        let did = Arc::new(Mutex::new(vec![]));
        let got = did.clone();
        tokio::spawn(async move {
            let (r, mut w) = tokio::io::split(theirs);
            let mut lines = BufReader::new(r).lines();
            while let Ok(Some(l)) = lines.next_line().await {
                let sc_core::protocol::Ask { id, cmd } = serde_json::from_str(&l).unwrap();
                let ok = match cmd {
                    Cmd::Hello { .. } => Reply::Done,
                    Cmd::Windows => Reply::Windows(vec![sc_core::protocol::Win {
                        window: 1,
                        title: "Garden Diary".into(),
                        program: "Garden Diary.exe".into(),
                        front: true,
                        administrator: false,
                        area: [0, 0, 400, 300],
                        ours: false,
                    }]),
                    Cmd::Instant { .. } => Reply::Instant(None),
                    Cmd::Known => Reply::Known { programs: vec![], profiles: vec![] },
                    Cmd::Pc(o) => {
                        lock(&got).push(o);
                        Reply::Pc(sc_core::pc::PcDone { done: true, said: "Closed Garden Diary.".into(), near: vec![] })
                    }
                    _ => {
                        let no = sc_core::protocol::Tell::Failed { id, why: "not here".into() };
                        w.write_all((serde_json::to_string(&no).unwrap() + "\n").as_bytes()).await.unwrap();
                        continue;
                    }
                };
                let t = sc_core::protocol::Tell::Reply { id, ok };
                w.write_all((serde_json::to_string(&t).unwrap() + "\n").as_bytes()).await.unwrap();
            }
        });
        a.hands.stand_in(sc_brain::hands_client::HandsClient::over(ours, "x").await.unwrap().0);
        did
    }

    /// r39t, owner's point 9: closing a named window needs no AI, so it is done with none chosen, spoken or typed.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_window_is_closed_with_no_ai_chosen() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("noai", &ear, Slow(vec![]));
        *lock(&a.model) = None;
        a.edit(|s| {
            s.state.roles.insert("brain".into(), None);
            store::set_setting(&mut s.state.settings, "control.mode", json!("act")).unwrap();
            store::set_setting(&mut s.state.settings, "voice.mode", json!("hands_free")).unwrap();
        });
        let did = garden_hands(&a).await;
        assert_eq!(a.ask("Close garden diary").await, Ok(()), "typed");
        assert_eq!(lock(&did).len(), 1, "typed: {:?}", lock(&did));
        a.talk(true).await.unwrap();
        lock(&ear.heard).push_back(Ok("Close garden diary".into()));
        assert!(soon(|| lock(&did).len() == 2).await, "spoken: {:?}", lock(&did));
        a.talk(false).await.unwrap();
        assert!(soon(|| lock(&a.cancel).is_none()).await, "the spoken order ended");
        // What does need an AI still says so, once, and nothing is done.
        let why = a.ask("what is two plus two").await.unwrap_err();
        assert!(why.contains("no AI is chosen"), "{why}");
        assert_eq!(lock(&did).len(), 2);
        let said = lock(&ear.said).join("|");
        assert_eq!(said.matches("no AI is chosen").count(), 1, "{said}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A question back is no answer: History says "Asked", as the page does, and its list carries the checks.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_question_back_stands_in_history_as_asked() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("asked", &ear, Slow(vec![(0, "Where will you be?")]));
        assert_eq!(a.ask("what should I wear tomorrow").await, Ok(()));
        let h = a.history("");
        assert_eq!((&h[0]["outcome"], h[0]["checks"].is_array()), (&json!("Asked"), true), "{h:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r39v: a used-up daily limit, or a brain that cannot be one, stops only what needs the AI.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_window_is_closed_when_the_ai_may_not_run() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("overlimit", &ear, Slow(vec![(0, "Four.")]));
        a.edit(|s| {
            store::set_setting(&mut s.state.settings, "control.mode", json!("act")).unwrap();
            store::set_setting(&mut s.state.settings, "limits.daily_usd", json!(0.0)).unwrap();
        });
        let did = garden_hands(&a).await;
        assert_eq!(a.ask("Close garden diary").await, Ok(()));
        assert_eq!(lock(&did).len(), 1);
        let why = a.ask("what is two plus two").await.unwrap_err();
        assert!(why.starts_with("Today's limit of $0.00 is used up."), "{why}");
        let said = lock(&ear.said).join("|");
        assert_eq!(said.matches("is used up").count(), 1, "{said}");
        assert!(!said.contains("Four."), "the limit holds: {said}");
        // Ollama says this model has no tools.
        let base = net::tests::fake_ollama(|_, _| (200, vec![r#"{"capabilities":["completion"]}"#.into()])).await;
        a.edit(|s| {
            store::set_setting(&mut s.state.settings, "limits.daily_usd", json!(2.0)).unwrap();
            s.state.roles.insert("brain".into(), Some("ollama:tiny".into()));
            s.fields.entry("ollama".into()).or_default().insert("server".into(), base);
        });
        assert_eq!(a.ask("Close garden diary").await, Ok(()));
        assert_eq!(lock(&did).len(), 2);
        let why = a.ask("what is two plus two").await.unwrap_err();
        assert!(why.contains("cannot use tools"), "{why}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r31y point 4: a brain on this PC that does not answer is said plainly; any other error stays as it is.
    #[test]
    fn a_local_brain_that_is_not_running_is_said_plainly() {
        let said = brain_down("Could not reach the AI: error sending request", "ollama:qwen3.5:9b");
        assert_eq!(
            said.as_deref(),
            Some(
                "Ollama is not running, so I can't think yet. Short commands like \"scroll down\" work now. Start Ollama, then ask again."
            )
        );
        assert_eq!(brain_down("Could not reach the AI: x", "openai:gpt-5"), None);
        assert_eq!(brain_down("Stopped.", "ollama:m"), None);
    }
}
