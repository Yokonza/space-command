//! One task from the request to the reply: the loop that asks the AI, runs its calls and checks
//! the result.

use super::*;

/// What fixed code did of the order before the AI, in one sentence, and what is left for it.
#[derive(Debug, Clone)]
pub(super) struct DoneFirst {
    pub(super) said: String,
    pub(super) rest: String,
}

/// One task while it runs: what the steps of `run_task` read and change.
pub(super) struct Running<'a> {
    /// The words of the task: the person's, a scheduled job's or another agent's.
    pub(super) request: &'a str,
    /// When the task began: stages are timed from it.
    pub(super) start: Instant,
    /// An earlier turn showed the AI outside text (r31j).
    pub(super) earlier_outside: bool,
    /// What it may see is set to Nothing.
    pub(super) blind: bool,
    /// Pictures may be taken and sent to a model that sees them.
    pub(super) pictures: bool,
    /// The last picture taken.
    pub(super) pic: Option<Pic>,
    /// What the task did and will say, built up as it runs.
    pub(super) report: Report,
    /// The order just before this one, if it was one a follow-up can change.
    pub(super) last: Option<super::follow::Last>,
    /// r38a: the request changes one thing of the last order.
    pub(super) follow: Option<(super::follow::Follow, super::follow::Last)>,
    /// r39l: file actions the small AI made out of free words, checked by `files::told`, and what is asked after them.
    pub(super) files: Vec<sc_core::step::FileOp>,
    pub(super) then_look: Vec<crate::files::Look>,
    /// What the request changes of the last order, and the words it repeats.
    pub(super) again: (Option<super::follow::Follow>, Option<&'a str>),
    /// The windows Hands listed at the start.
    pub(super) ws: Vec<sc_core::protocol::Win>,
    /// The window the task is bound to: the one named, or switched to.
    pub(super) bound: Option<u64>,
    /// The window the person named in Act.
    pub(super) name: Option<String>,
    /// The last read of the task's window.
    pub(super) screen: Option<Screen>,
    /// r39zi: why the window in front could not be read; the order went on without it.
    pub(super) unseen: Option<String>,
    /// r38b: another window the person named, to copy from.
    pub(super) source: Option<super::plan::Source>,
    /// r42: other windows the person named by a word of their title, read before the task's window list was opened.
    pub(super) beside: Vec<Screen>,
    /// The window an AI picked by its title because the order names none; only read, and said so.
    pub(super) picked: Option<(u64, String)>,
    /// Another window's title fits the order's words, and the AI took none of them.
    pub(super) offered: bool,
    /// The reading made just before the task closed its own window, as asked.
    pub(super) closed: Option<Result<Reply, String>>,
    /// The list of steps has one for every part of the order, so the ledger's effects are those steps.
    pub(super) covered: bool,
    /// One step did the whole order: its text and its box stand in it.
    pub(super) whole: bool,
    /// The list of steps stopped at one it could not do, though Hands did every step it was given.
    pub(super) stuck: bool,
    /// The boxes and switches the list put back ("undo it").
    pub(super) undid: Vec<String>,
    /// Of several controls of one name the first was taken: which one that was.
    pub(super) beside_said: Vec<String>,
    /// The parts that were asked for and the AI named no step for.
    pub(super) unlisted: Vec<String>,
    /// The parts that got no step, for the quick decision after them.
    pub(super) open: Vec<String>,
    /// Buttons of the list that wait for a part before them, as it is said.
    pub(super) not_pressed: Vec<String>,
    /// Names that several controls had when a step went to one of them, and those where each of them had its step.
    pub(super) twinned: Vec<String>,
    pub(super) swept: Vec<String>,
    /// Lines a search found for what the request names and the reading did not show.
    pub(super) found: String,
    /// The request read with the boxes on screen ("City Dhaka" as "City: Dhaka").
    pub(super) named: String,
    /// r42: the parts of the order as the AI named them, for the last check only.
    pub(super) parts: Option<super::parts::Read>,
    /// Every effect the request names: the task is verified only when Hands proved each one.
    pub(super) effects: Vec<Effect>,
    /// The order the request asks for, one key per effect.
    pub(super) order: Vec<i32>,
    /// What the person asked for, in any mode: words about it wait until Hands has answered.
    pub(super) spoken: Vec<Effect>,
    /// The window's controls at the start: an append must keep what was there (review 7, #5).
    pub(super) was: Vec<Item>,
    /// The request in lower case without commas, to check the values an answer states.
    pub(super) asked_flat: String,
    /// The facts the person kept for this task, as sent with the first message.
    pub(super) kept: String,
    /// What the AI is sent: system text, tools and messages.
    pub(super) req: Request,
    /// How many of the messages are earlier turns.
    pub(super) earlier: usize,
    /// Hands' step limits for the task.
    pub(super) limits: Limits,
    /// Hands' task, once a step began one.
    pub(super) task: Option<String>,
    /// Hands' closing sentence, said only after End confirms it.
    pub(super) closing: Option<String>,
    /// Text after a step waits for Hands' final result (End): it may claim what End withdraws.
    pub(super) held_at: Option<usize>,
    /// The time of the first step was reported.
    pub(super) told_first: bool,
    /// A tool that may have changed something ran (Guide: steps were shown).
    pub(super) acted: bool,
    /// The AI was told once what Hands' journal shows.
    pub(super) told_journal: bool,
    /// Ask with a window read: values in the answer must be in what was read (idea 6). Told the AI once.
    pub(super) told_unseen: bool,
    /// The last reply's calls, how often in a row they came with no new step done, and how many steps were done.
    pub(super) same: (String, u32, u64),
    /// The window title last shown to the person.
    pub(super) target: String,
    /// r33a: Hands' sentences for the PC orders the `pc` tool got done.
    pub(super) pc_said: Vec<String>,
    /// r33g: the first orders of the request, done at once before the AI; it is told so and does the rest.
    pub(super) done_first: Option<DoneFirst>,
    /// The end of the wait for what was opened first, once it began (messages.rs, LOADS).
    pub(super) loads: Option<tokio::time::Instant>,
    /// The window in front when the AI got the order.
    pub(super) front: Option<super::messages::Front>,
    /// While our own code sends the person's message: the page they gave the order on.
    pub(super) direct: Option<super::messages::Front>,
    /// 0.0.5: the order's messages to people and what became of each.
    pub(super) sending: Vec<(super::messages::Message, super::messages::End)>,
    /// How many of the steps are those of our own messages, not of the AI.
    pub(super) own_steps: usize,
    /// r33h: each PC order done in this task, with Hands' sentence: steps of the report and its receipt.
    pub(super) pc_steps: Vec<super::pc::PcStep>,
    /// r35p: a small AI's task ends or says why by this time (`SMALL_LIMIT`, `FIRST_LIMIT`; a load does not count).
    pub(super) until: Option<tokio::time::Instant>,
    /// The AI answered nothing in this order so far.
    pub(super) first: bool,
    /// r33o: PC orders the AI picked, by kind (open, close, window, tab): no more than the person's words asked for.
    pub(super) pc_picked: [usize; 5],
    /// r35d: the addresses opened in this task: a second open brings that page to the front.
    pub(super) opened: Vec<String>,
}

impl Running<'_> {
    /// B6: what the question before this order found. A source, so no step that knows no value runs first; none of the
    /// order's words count as done until `write_answer` wrote it.
    fn carry(&mut self, value: Option<String>) {
        self.source = value.clone().map(|v| super::plan::Source { values: vec![(String::new(), v)], price: None });
        self.report.value = value;
    }

    /// After the first answer the small AI's 20 s begin.
    pub(super) fn answered(&mut self) {
        if let Some(u) = self.until.as_mut().filter(|_| self.first) {
            (*u, self.first) = (tokio::time::Instant::now() + SMALL_LIMIT, false);
        }
    }

    pub(super) fn stage(&self, on: &mut (dyn FnMut(Update) + Send), s: &str) {
        on(Update::Stage(s.into(), self.start.elapsed()));
    }

    /// r33w: the pictures sent to the seeing AI, as stages: after each tool call (so the pill lights and a send just
    /// before Stop is listed, r34a) and before each AI call.
    pub(super) fn tell_seen(&mut self, on: &mut (dyn FnMut(Update) + Send)) {
        for s in self.pic.as_mut().map(|p| std::mem::take(&mut p.seen)).unwrap_or_default() {
            self.stage(on, &s);
        }
    }
}

/// r35p: the most a small AI's whole request may take (one took 51 s on exam 7, its calls one after another).
const SMALL_LIMIT: Duration = Duration::from_secs(20);
/// The most its first answer may take, before that: a PC with no graphics card reads the first question so long.
pub(super) const FIRST_LIMIT: Duration = Duration::from_secs(60);
const TOO_SLOW: &str = "The AI on this PC took too long, so I stopped.";

/// r42: what one order may use, however many parts it has: Hands' steps, AI replies, money and a small AI's time.
pub(super) struct Left {
    limits: Limits,
    calls: u32,
    cost: f64,
    until: Option<tokio::time::Instant>,
    /// B6: what the question before this order found in the window. Only `write_answer` uses it, as text.
    pub(super) value: Option<String>,
}

impl Planner {
    pub(super) fn budget(&self) -> Left {
        Left { limits: Limits::new(self.budget.max_steps), calls: 0, cost: 0.0, until: None, value: None }
    }

    /// One part of an order. The report's calls and cost are the order's so far.
    pub(super) async fn run_task(
        &self,
        request: &str,
        again: (Option<super::follow::Follow>, Option<&str>),
        held: &mut Option<String>,
        left: &mut Left,
        on: &mut (dyn FnMut(Update) + Send),
    ) -> Report {
        self.model.know_size().await;
        let request = &decide::crossed_out(request);
        let mut run = Running { again, ..self.running(request) };
        std::mem::swap(&mut run.limits, &mut left.limits);
        (run.report.calls, run.report.cost, run.until) = (left.calls, left.cost, left.until);
        run.first = run.until.is_none();
        run.carry(left.value.take());
        self.whole_task(&mut run, held, on).await;
        *left = Left { limits: run.limits, calls: run.report.calls, cost: run.report.cost, until: run.until, value: None };
        if let (Some(task), Some(receipt)) = (&run.report.task, &run.report.receipt) {
            let outcome = run.report.outcome.unwrap_or(Outcome::Unknown);
            run.report.parts.push(Ran { task: task.clone(), receipt: receipt.clone(), outcome });
        }
        run.report
    }

    async fn whole_task(
        &self,
        run: &mut Running<'_>,
        held: &mut Option<String>,
        on: &mut (dyn FnMut(Update) + Send),
    ) -> Option<()> {
        let until = run.until;
        let mut sent = self.before_the_ai(run, held, on).await?;
        let finished = sent || self.direct_steps(run, on).await?;
        // A task the direct steps finished never waits for a load (review 9, #10).
        // r35d: a typo with a small AI is fixed by fixed steps; the AI only corrects the text.
        if !finished && self.load_model(run, on).await && !self.fix_typo(run, on).await {
            let now = tokio::time::Instant::now();
            // A question about files may have waited for the first answer already.
            let limit = || if run.first { run.until.unwrap_or(now + FIRST_LIMIT) } else { now + SMALL_LIMIT };
            run.until = until.or_else(|| self.model.small().then(limit));
            // r35s: a small local AI decides in one answer; only words to answer, or no decision, go on.
            on(Update::Activity("thinking"));
            if !self.decide(run).await {
                self.converse(run, on).await;
                if self.model.small() && run.file_made_up(&run.report.reply) {
                    run.report.reply = "I could not read that from the file.".into();
                    run.held_at = run.held_at.map(|_| 0);
                }
            }
        }
        sent = sent || self.messages(run).await;
        let check = self.end_task(run).await;
        let last = check.clone().and_then(as_screen).ok();
        self.hold_unsent(run, last.as_ref());
        if sent {
            self.say_sent(run, on);
            run.stage(on, "finished");
            return Some(());
        }
        super::pc::pc_verdict(run);
        super::pc::only_opened(run);
        let now = self.at_the_end(run, check);
        self.read_parts(run, now.0.as_ref()).await;
        let ledger = self.ledger(run, now);
        self.keep_last(run);
        if !super::messages::left_said(run, last.as_ref(), on) {
            self.reply(run, &ledger, on);
        }
        super::messages::not_sent(run, on);
        self.say_beside(run, on);
        self.look_after(run, on).await;
        run.stage(on, "finished");
        Some(())
    }

    /// A new task: Hands' journal and the Kit start afresh; nothing is shown yet but the person's words.
    pub(super) fn running<'a>(&self, request: &'a str) -> Running<'a> {
        let start = Instant::now();
        self.kit.start_task(request, self.mode, self.origin);
        // Nothing is shown yet but the person's words, and earlier turns as they were.
        let earlier_outside = self.history.lock().expect("history").outside;
        self.kit.saw(earlier_outside);
        self.kit.settings_now(&self.settings);
        let blind = blind(&self.settings);
        let pictures = !blind && self.pictures && (self.vision.is_some() || self.model.sees_pictures());
        Running {
            request,
            start,
            earlier_outside,
            blind,
            pictures,
            pic: None,
            report: Report::default(),
            last: self.history.lock().expect("history").last_order.take(),
            follow: None,
            files: vec![],
            then_look: vec![],
            again: (None, None),
            ws: vec![],
            bound: None,
            name: None,
            screen: None,
            unseen: None,
            source: None,
            beside: vec![],
            picked: None,
            offered: false,
            closed: None,
            covered: false,
            whole: false,
            stuck: false,
            undid: vec![],
            beside_said: vec![],
            unlisted: vec![],
            open: vec![],
            not_pressed: vec![],
            twinned: vec![],
            swept: vec![],
            found: String::new(),
            parts: None,
            named: String::new(),
            effects: vec![],
            order: vec![],
            spoken: vec![],
            was: vec![],
            asked_flat: String::new(),
            kept: String::new(),
            req: Request::default(),
            earlier: 0,
            limits: Limits::new(self.budget.max_steps),
            task: None,
            closing: None,
            held_at: None,
            told_first: false,
            acted: false,
            told_journal: false,
            told_unseen: false,
            same: (String::new(), 0, 0),
            target: String::new(),
            pc_said: vec![],
            done_first: None,
            loads: None,
            front: None,
            direct: None,
            sending: vec![],
            own_steps: 0,
            pc_steps: vec![],
            until: None,
            first: true,
            pc_picked: [0; 5],
            opened: vec![],
        }
    }

    /// Everything before the AI is asked: fixed phrases, which window, the person's own command, the window read,
    /// what the request asks for and the first message. None: the task ended here; true: only messages to people, all dealt with.
    async fn before_the_ai(
        &self,
        run: &mut Running<'_>,
        held: &mut Option<String>,
        on: &mut (dyn FnMut(Update) + Send),
    ) -> Option<bool> {
        self.fixed_phrases(run, on)?;
        self.marked_text(run, on).await?;
        if !self.follow_up(run, held).await {
            self.chat_there(run, held).await;
            self.pc_orders(run, on).await?;
            if !self.chat_app(run, on).await {
                self.which_window(run, held, on).await?;
            }
            self.persons_command(run, on).await?;
            self.file_question(run, on).await?;
        }
        self.named_to_read(run, on)?;
        let (mut tools, earlier) = self.read_window(run, on).await?;
        run.front = run.screen.as_ref().map(super::messages::front);
        self.what_was_asked(run);
        self.followed(run, on)?;
        if self.messages(run).await {
            return Some(true);
        }
        let found = self.search_named(run, &mut tools, on).await?;
        self.first_message(run, tools, earlier, &found, on).await;
        run.found = found;
        Some(false)
    }

    /// The loop: ask the AI, check its answer, run each call and look again, until it answers, a limit is reached or
    /// the task stops.
    async fn converse(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) {
        while run.report.calls < self.budget.max_calls {
            if !self.may_ask(run, on) {
                break;
            }
            let Some((answer, before)) = self.ask_ai(run, on).await else {
                break;
            };
            self.unseen_beside_calls(run, &answer, before);
            if answer.calls.is_empty() {
                if self.answer_alone(run, &answer, before).await {
                    continue;
                }
                break;
            }
            if same_again(run, &answer, self.model.small()) {
                break;
            }
            let bound_title = run.screen.as_ref().map(|s| s.title.clone());
            let began = Instant::now();
            let called = self.run_calls(run, &answer, on).await;
            // r39zf: the limit is the AI's: steps, and a question the person takes long to answer, do not count.
            run.until = run.until.map(|u| u + began.elapsed());
            if self.after_calls(run, called, bound_title, on).await {
                break;
            }
        }
    }

    /// Fixed phrases first, no AI; a stop or a blind question about the screen ends the task too (None).
    pub(super) fn fixed_phrases(&self, run: &mut Running, on: &mut (dyn FnMut(Update) + Send)) -> Option<()> {
        // Layer 1: fixed phrases, no AI.
        if let Some(changes) = crate::selfedit::instant(run.request, &self.settings)
            .filter(|c| c.iter().all(|(p, _)| crate::access::may_set(self.origin, p).is_ok()))
        {
            run.report.reply = "Done.".into();
            for (path, value) in changes {
                match (self.kit.on_setting)(path, &value) {
                    Ok(()) => on(Update::Setting(path.into(), value)),
                    Err(e) => run.report.reply = e,
                }
            }
            on(Update::Say(run.report.reply.clone()));
            run.stage(on, "instant setting");
            return None;
        }
        // Only a clear "no fixed command" goes on to the AI. A lost answer may have acted: never again.
        if self.cancel.is_on() {
            run.report.halted = Some("Stopped.".into());
            return None;
        }
        if run.blind && (about_screen(run.request) || page_named(run.request).is_some()) {
            run.report.reply = BLIND.into();
            on(Update::Say(run.report.reply.clone()));
            return None;
        }
        Some(())
    }

    /// f28: a cold local model is loaded first, with its own longer wait and Stop; the person hears why it is slow.
    /// False: it could not be loaded, and the stop reason says why.
    pub(super) async fn load_model(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> bool {
        let loaded = self
            .model
            .load(&self.cancel, &mut |t: &str| {
                on(Update::Say(format!("{t} ")));
            })
            .await;
        if let Err(e) = loaded {
            run.report.halted = Some(e);
            run.report.no_plan = run.report.calls == 0;
            return false;
        }
        true
    }

    /// After the calls of a reply: the steps and times are told, a window that closed stops the task, and the results
    /// go to the AI. True: the task is done or stops.
    pub(super) async fn after_calls(
        &self,
        run: &mut Running<'_>,
        called: Called,
        bound_title: Option<String>,
        on: &mut (dyn FnMut(Update) + Send),
    ) -> bool {
        let Called { results, extra, mut halt, finished } = called;
        for (what, proven) in run.report.ran[run.report.told..].iter().cloned() {
            on(Update::Step { what, proven });
        }
        run.report.told = run.report.ran.len();
        if !run.told_first
            && let Some(at) = run.report.first_step
        {
            run.told_first = true;
            on(Update::Stage(format!("first step sent after {} ms", (at - run.start).as_millis()), run.start.elapsed()));
        }
        run.stage(on, &format!("tools of reply {} done", run.report.calls));
        if finished {
            return true;
        }
        // The named window closed: nothing more can be done in it.
        if halt.is_none()
            && let (Some(w), Some(n)) = (run.bound, &run.name)
            && let Ok(Reply::Windows(ws)) = self.hands(Cmd::Windows).await
            && !ws.iter().any(|x| x.window == w)
        {
            halt = Some(format!("\"{}\" was closed, so I stopped.", clean(n)));
        }
        // f28: the task's window closed or showed another tab, not by this task: stop and say so.
        if halt.is_none()
            && run.screen.is_none()
            && let Some(t) = &bound_title
        {
            halt = Some(format!("The window or tab \"{}\" changed or closed, so I stopped.", clean(t)));
        }
        run.req.msgs.push(Msg::Results(results));
        if let Some(m) = extra {
            drop_old_pictures(&mut run.req.msgs);
            run.req.msgs.push(m);
        }
        if let Some(h) = halt {
            if self.mode != Mode::Guide {
                run.report.halted = Some(h);
            }
            return true;
        }
        false
    }

    /// Before each AI call: the window's title is shown when it changed; the cost limit and Stop end the task (false).
    pub(super) fn may_ask(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> bool {
        if let Some(t) = run.screen.as_ref().map(|s| clean(&s.title)).filter(|t| *t != run.target) {
            run.target.clone_from(&t);
            on(Update::Target(t));
        }
        // r36g2: words act on nothing and show only once whole: never cut for time, or the whole answer is lost.
        if run
            .until
            .filter(|_| !run.req.tools.is_empty())
            .is_some_and(|u| tokio::time::Instant::now() + Duration::from_secs(2) >= u)
        {
            run.report.halted = Some(TOO_SLOW.into());
            return false;
        }
        if run.report.cost >= self.budget.task_usd {
            run.report.halted = Some(format!("This task reached its cost limit of ${:.2}.", self.budget.task_usd));
            return false;
        }
        // The most the next call may cost is held first, so one call never passes the limit (review 8b, #12).
        if run.report.cost + self.model.most(&run.req) > self.budget.task_usd {
            run.report.halted = Some(format!(
                "The next AI call could pass this task's cost limit of ${:.2}, so I stopped.",
                self.budget.task_usd
            ));
            return false;
        }
        if self.cancel.is_on() {
            run.report.halted = Some("Stopped.".into());
            return false;
        }
        // r36p: a page only a person may get past: say so and wait, spending nothing; their "go on" runs it again.
        if self.mode == Mode::Act
            && run.screen.as_ref().is_some_and(|s| super::person::wants_person(&s.title, &s.controls, run.request))
        {
            let piece = if run.report.reply.trim().is_empty() {
                super::person::PERSON.to_string()
            } else {
                format!(" {}", super::person::PERSON)
            };
            run.report.reply.push_str(&piece);
            run.report.halted = Some(super::person::PERSON.into());
            on(Update::Say(piece));
            return false;
        }
        true
    }

    /// One AI call: its words are spoken as they stream, one word behind, until they claim what Hands must prove;
    /// from there they wait for End. Gives the answer and where its words begin in the reply. None: the call failed.
    pub(super) async fn ask_ai(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> Option<(Answer, usize)> {
        run.tell_seen(on);
        on(Update::Activity("thinking"));
        let hold = run.task.is_some() || run.held_at.is_some();
        let seen = run.screen.as_ref().filter(|_| self.mode == Mode::Ask).map(shown);
        // B6: "it is ticked", "the mail was sent" answer a question: only "I sent it" claims something then.
        let asks = run.asks();
        let claimed = |x: &str| if asks { claims_own(x) } else { holds(x, &run.spoken) };
        let held = |x: &str| claimed(x) || seen.as_deref().is_some_and(|s| unseen(x, s, &run.asked_flat).is_some());
        // Words stream one word behind until the AI claims it is finished; from there they wait for End.
        let mut gate = (String::new(), 0usize, false);
        on(Update::Stage(sent_stage(&run.req), run.start.elapsed()));
        // No step starts before the whole reply is in and checked (review 7, #17), not even bringing a window
        // to the front.
        let asked = {
            let gate = &mut gate;
            let mut on_text = |t: &str| {
                if hold || gate.2 {
                    return;
                }
                gate.0.push_str(t);
                let cut = match self.mode {
                    Mode::Ask => gate.0.rfind(char::is_whitespace).unwrap_or(0),
                    _ => sentence_end(&gate.0),
                }
                .max(gate.1);
                if held(&gate.0[gate.1..cut]) {
                    gate.2 = true;
                } else if cut > gate.1 {
                    on(Update::Say(gate.0[gate.1..cut].into()));
                    gate.1 = cut;
                }
            };
            // The one place that knows everything the AI is sent (r31j).
            // A connected server's own tool names and descriptions are its text, not the person's (r31s bug 1).
            let theirs = run.req.tools.iter().any(|t| t.name.starts_with("mcp__"));
            self.kit.saw(run.earlier_outside || theirs || outside(&run.req.msgs, run.earlier, run.request));
            let mut no_call = |_: usize, _: &str, _: &str| {};
            let ask = self.model.ask_stream(&run.req, &mut on_text, &mut no_call, &self.cancel);
            match run.until.filter(|_| !run.req.tools.is_empty()) {
                Some(u) => tokio::time::timeout_at(u, ask).await.unwrap_or_else(|_| Err(TOO_SLOW.into())),
                None => ask.await,
            }
        };
        let answer: Answer = match asked {
            Ok(a) => a,
            Err(e) => {
                run.report.cost += self.model.failed_cost(&run.req, &e);
                run.report.halted = Some(crate::model::for_person(&e));
                run.report.no_plan = run.report.calls == 0 && e != TOO_SLOW;
                return None;
            }
        };
        run.report.calls += 1;
        run.report.cost += answer.cost.unwrap_or(0.0);
        let words = answer.first_token.map(|ft| format!(", first words after {} ms", ft.as_millis())).unwrap_or_default();
        on(Update::Stage(format!("AI reply {} ended{words}", run.report.calls), run.start.elapsed()));
        let before = run.report.reply.len();
        if !answer.text.is_empty() {
            if hold {
                run.held_at.get_or_insert(run.report.reply.len());
            }
            if !run.report.reply.is_empty() {
                run.report.reply.push(' ');
                if !hold {
                    on(Update::Say(" ".into()));
                }
            }
            if !hold {
                let said = gate.1.min(answer.text.len());
                let rest = answer.text.get(said..).unwrap_or("");
                if gate.2 || held(rest) {
                    run.held_at.get_or_insert(run.report.reply.len() + said);
                } else if !rest.is_empty() {
                    on(Update::Say(rest.into()));
                }
            }
            run.report.reply.push_str(&answer.text);
        }
        run.answered();
        run.req.msgs.push(answer.to_msg());
        Some((answer, before))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct NoAi;

    #[async_trait::async_trait]
    impl Model for NoAi {
        fn name(&self) -> String {
            "none".into()
        }
        async fn ask(&self, _: &Request, _: crate::model::OnText<'_>, _: &Cancel) -> Result<Answer, String> {
            Err("not asked".into())
        }
    }

    fn planner(desk: Arc<crate::desk::FakeDesk>) -> Planner {
        let kit = Kit::new(
            Arc::new(std::collections::HashMap::new()),
            Arc::new(crate::tools::AlwaysYes),
            Arc::new(|_: &str, _: &Value| Ok(())),
        );
        Planner {
            model: Arc::new(NoAi),
            vision: None,
            desk,
            kit: Arc::new(kit),
            mode: Mode::Act,
            budget: Budget::default(),
            pictures: false,
            cancel: Default::default(),
            settings: json!({"control": {"access": "full"}}),
            history: Default::default(),
            origin: Origin::Person,
        }
    }

    /// The step was the AI's idea: what sends, deletes or pays is asked about first in Standard. In Full access
    /// "do it" was the yes to the button we named; a payment of which neither item nor sum is known is asked there too. A
    /// control's name is never read as an order.
    #[tokio::test]
    async fn an_offered_send_or_delete_asks_first() {
        for (name, asks) in [
            ("Delete", true),
            ("Pay now", true),
            ("Buy", true),
            ("Don't save", true),
            ("Close", true),
            ("Close without saving", true),
            ("Save, then press Send", true),
            ("Bold, then press Italic", false),
            ("Bold", false),
        ] {
            for (access, yes) in [("standard", true), ("standard", false), ("full", true), ("full", false)] {
                let asks = asks && (access == "standard" || ["Pay now", "Buy"].contains(&name));
                let item = |n: u32, name: &str| Item {
                    n,
                    kind: Kind::Button,
                    name: name.into(),
                    value: None,
                    area: [0, 30 * n as i32, 90, 30 * n as i32 + 20],
                    enabled: true,
                    on: None,
                    password: false,
                };
                let d = Arc::new(crate::desk::FakeDesk::default());
                *d.title.lock().unwrap() = Some("Bistro - Google Chrome".into());
                *d.controls.lock().unwrap() = vec![item(1, name), item(2, "Send"), item(3, "Italic")];
                d.yes.store(yes, std::sync::atomic::Ordering::SeqCst);
                let mut p = planner(d.clone());
                p.settings = json!({"control": {"access": access}});
                let screen = p.hands(Cmd::Read { window: None }).await.and_then(as_screen).unwrap();
                let steps: Vec<StepIn> =
                    serde_json::from_value(json!([{"target": {"number": 1}, "action": {"do": "Press"}}])).unwrap();
                let offer = facts::Offer::of("what does it do?", &steps, Some(&screen)).unwrap();
                assert!(offer.said().ends_with(&format!("I press {name} in Bistro.")));
                p.history.lock().unwrap().offer = Some(offer);
                let r = p.run("do it", None, &mut |_| {}).await;
                let sent = d.sent();
                assert_eq!(
                    sent.iter().filter(|c| matches!(c, Cmd::Confirm { .. })).count(),
                    usize::from(asks),
                    "{name} {access}"
                );
                let ran: Vec<&Target> =
                    sent.iter().filter_map(|c| if let Cmd::Step { target, .. } = c { Some(target) } else { None }).collect();
                assert_eq!(ran.len(), usize::from(yes || !asks), "{name} {access} {yes}: {}", r.reply);
                assert!(ran.iter().all(|t| matches!(t, Target::Number(1))), "{ran:?}");
            }
        }
    }

    /// The same "Delete" in the same place, and another person's row by now: beside it, or above it on a card.
    #[tokio::test]
    async fn an_offer_ends_when_another_row_stands_there() {
        let item = |n: u32, kind: Kind, name: &str, [x, y]: [i32; 2]| Item {
            n,
            kind,
            name: name.into(),
            value: None,
            area: [x, y, x + 90, y + 20],
            enabled: true,
            on: None,
            password: false,
        };
        let row = |who: &str| vec![item(1, Kind::Button, "Delete", [200, 50]), item(2, Kind::Other, who, [0, 50])];
        let card = |who: &str| {
            let edit = item(3, Kind::Button, "Edit", [0, 80]);
            vec![item(1, Kind::Button, "Delete", [100, 80]), edit, item(2, Kind::Other, who, [100, 50])]
        };
        for (access, at_first, then, runs) in [
            (row("Anna"), row("Anna"), true),
            (row("Anna"), row("Bob"), false),
            (card("Anna"), card("Anna"), true),
            (card("Anna"), card("Bob"), false),
        ]
        .into_iter()
        .flat_map(|(a, b, runs)| ["standard", "full"].map(|access| (access, a.clone(), b.clone(), runs)))
        {
            let d = Arc::new(crate::desk::FakeDesk::default());
            *d.title.lock().unwrap() = Some("Mail".into());
            *d.controls.lock().unwrap() = at_first;
            d.yes.store(true, std::sync::atomic::Ordering::SeqCst);
            let mut p = planner(d.clone());
            p.settings = json!({"control": {"access": access}});
            let screen = p.hands(Cmd::Read { window: None }).await.and_then(as_screen).unwrap();
            let steps: Vec<StepIn> =
                serde_json::from_value(json!([{"target": {"number": 1}, "action": {"do": "Press"}}])).unwrap();
            let offer = facts::Offer::of("what does Delete do?", &steps, Some(&screen)).unwrap();
            assert_eq!(offer.said(), "Say \"do it\" and I press Delete beside Anna in Mail.");
            p.history.lock().unwrap().offer = Some(offer);
            *d.controls.lock().unwrap() = then;
            let r = p.run("do it", None, &mut |_| {}).await;
            let sent = d.sent();
            let asked: Vec<&str> = sent
                .iter()
                .filter_map(|c| if let Cmd::Confirm { title, .. } = c { Some(title.as_str()) } else { None })
                .collect();
            assert_eq!(
                asked,
                if runs && access == "standard" { vec!["Press Delete beside Anna in Mail?"] } else { vec![] },
                "{}",
                r.reply
            );
            assert_eq!(sent.iter().any(|c| matches!(c, Cmd::Step { .. })), runs);
            assert_eq!(r.reply.starts_with("That window has changed"), !runs, "{}", r.reply);
        }
    }

    /// "Do it" is the only yes in Full access: the offer says what is paid, in the words the question in Standard has. A
    /// heading is neither item nor sum: then it is asked in Full too.
    #[tokio::test]
    async fn an_offered_payment_says_what_for() {
        for (button, beside, control, clear) in [
            ("Buy now", &["Kettle", "$49.00"][..], "Buy now beside Kettle, $49.00", true),
            ("Buy now", &["Kettle"], "Buy now beside Kettle", true),
            ("Pay", &["Total: 1.299 €"], "Pay beside Total: 1.299 €", true),
            ("Pay", &["৳500"], "Pay beside ৳500", true),
            ("Pay $49.00", &[], "Pay $49.00", true),
            ("Buy the kettle", &[], "Buy the kettle", true),
            ("Pay now", &["Checkout"], "Pay now", false),
            ("Place order", &["Your order", "2"], "Place order", false),
        ] {
            for access in ["standard", "full"] {
                let item = |n: u32, kind: Kind, name: &str, x: i32| Item {
                    n,
                    kind,
                    name: name.into(),
                    value: None,
                    area: [x, 50, x + 90, 70],
                    enabled: true,
                    on: None,
                    password: false,
                };
                let d = Arc::new(crate::desk::FakeDesk::default());
                *d.title.lock().unwrap() = Some("Shop".into());
                let mut all = vec![item(1, Kind::Button, button, 500)];
                all.extend(beside.iter().zip(2..).map(|(t, n)| item(n, Kind::Other, t, n as i32 * 100 - 200)));
                *d.controls.lock().unwrap() = all;
                d.yes.store(true, std::sync::atomic::Ordering::SeqCst);
                let mut p = planner(d.clone());
                p.settings = json!({"control": {"access": access}});
                let screen = p.hands(Cmd::Read { window: None }).await.and_then(as_screen).unwrap();
                let steps: Vec<StepIn> =
                    serde_json::from_value(json!([{"target": {"number": 1}, "action": {"do": "Press"}}])).unwrap();
                let offer = facts::Offer::of("what does it cost?", &steps, Some(&screen)).unwrap();
                assert_eq!(offer.said(), format!("Say \"do it\" and I press {control} in Shop."));
                p.history.lock().unwrap().offer = Some(offer);
                p.run("do it", None, &mut |_| {}).await;
                let sent = d.sent();
                let asked: Vec<String> = sent
                    .iter()
                    .filter_map(|c| if let Cmd::Confirm { title, .. } = c { Some(title.clone()) } else { None })
                    .collect();
                let want = if access == "full" && clear { vec![] } else { vec![format!("Press {control} in Shop?")] };
                assert_eq!(asked, want, "{button} {beside:?} {access}");
                assert!(sent.iter().any(|c| matches!(c, Cmd::Step { .. })), "{button} {access}");
            }
        }
    }

    /// The value was written, but not by `write_answer`: the order's own wish ("in capital letters") is still open.
    #[test]
    fn a_carried_value_counts_no_word_of_the_order_as_done() {
        let p = planner(Default::default());
        let mut run = p.running("put it in the note in capital letters");
        run.carry(Some("10.70".into()));
        let action = Act::Do(Action::SetText("10.70".into()));
        run.report.did.push(Did { action, on: "Note".into(), proof: Proof::ResultChecked });
        (run.report.task, run.report.outcome) = (Some("t".into()), Some(Outcome::Done));
        p.ledger(&mut run, (None, false));
        assert_ne!(run.report.outcome, Some(Outcome::Done));
    }
}
