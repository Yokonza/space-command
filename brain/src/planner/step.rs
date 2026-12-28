//! One step of an act call: what the person's words allow, the result it is to prove, Hands' answer and what is
//! recorded of it.

use super::*;

/// How Hands' reason ends when what was read is no longer where it was and nothing was done.
pub(super) const MOVED: &str = "read again";

impl Planner {
    /// One step of an act call. Some(flow) ends the whole call; a surprise sets `run.over`.
    #[allow(clippy::too_many_arguments)]
    pub(super) async fn step(
        &self,
        mut s: StepIn,
        run: &mut Run,
        screen: &mut Option<Screen>,
        task: &mut Option<String>,
        limits: &mut Limits,
        report: &mut Report,
        request: &str,
    ) -> Option<Flow> {
        if self.cancel.is_on() {
            return Some(Flow::Halt("Stopped.".into()));
        }
        let led = leads_page(&s, screen);
        // Review 8, B9: with Only this PC a link the person did not write is not opened: it could carry data away.
        if self.kit.device_only
            && let Act::Do(Action::OpenLink { url, .. }) = &s.action
            && !person_wrote(request, url)
        {
            return Some(Flow::Go(format!(
                "Not opened: the privacy setting says Only this PC, and the person did not write {url}."
            )));
        }
        // A file, a command, a link or a program needs no window: 0 (r39zi).
        let free = matches!(&s.action, Act::Do(a) if a.outside());
        let Some(window) = screen.as_ref().map(|s| s.window).or(free.then_some(0)) else {
            return Some(Flow::Halt("I cannot see a window.".into()));
        };
        let small = self.model.small();
        // Measured: of 12 orders with an "if" that did not hold, the small AI did 4 all the same. So it does none of them.
        let on = screen.as_ref().and_then(|sc| sc.controls.iter().find(|c| s.target == Target::Number(c.n)));
        if small
            && !free
            && !matches!(s.action, Act::Do(Action::Scroll { .. }))
            && let Some(why) = waits::all_of_it(request, on.map_or("", |c| c.name.trim()))
        {
            let name = on.map_or("", |c| c.name.trim());
            let how = match &s.action {
                _ if name.is_empty() || !waits::asks_for(request, name, &why) => "do it".into(),
                Act::Do(Action::Press | Action::Select) | Act::Click { .. } => format!("press {}", clean(name)),
                Act::Do(Action::SetText(_) | Action::Append(_) | Action::Type(_)) => format!("write in {}", clean(name)),
                _ => format!("change {}", clean(name)),
            };
            return Some(Flow::Halt(format!("I did not {how}: you said \"{why}\".")));
        }
        // Seen: "speichere nur bei einem Betrag unter 100" got no step when its parts were asked for, and the first answer pressed
        // Save all the same. Only an order that says nothing but this one step is still done.
        if small
            && !free
            && !matches!(s.action, Act::Do(Action::Scroll { .. }))
            && let Some(empty) = report.unlisted
        {
            let name = on.map_or("", |c| c.name.trim());
            let text = match &s.action {
                Act::Do(Action::SetText(t) | Action::Append(t) | Action::Type(t)) => t.as_str(),
                _ => "",
            };
            let not = parts::not_to_use(report.named.as_deref().unwrap_or(&[]), name);
            if not || empty && !strange(request, name, text, screen).is_empty() {
                // "whens the last day i can send it", pointed at "Closing date: 15 January": a line of the window is no button.
                let line = on.filter(|c| c.kind == Kind::Other && !c.password && !report.private && !name.is_empty());
                let shows = line.map_or(String::new(), |_| format!(" The window shows \"{}\".", clean(name)));
                return Some(Flow::Halt(format!("I could not do that.{shows}")));
            }
        }
        // Seen: "total 100 er kom hole save koro" itself went into the note.
        if small
            && let Act::Do(Action::SetText(t) | Action::Append(t) | Action::Type(t)) = &s.action
            && waits::the_order_itself(request, t)
        {
            return Some(Flow::Halt("I did not write your order itself as a text. Tell me what to write.".into()));
        }
        // Seen: "write that name into guest" put the words "that name" in the box, and it was called done.
        if small
            && let Act::Do(Action::SetText(t) | Action::Append(t) | Action::Type(t)) = &s.action
            && waits::only_points(request, t)
        {
            return Some(Flow::Halt(format!(
                "I did not write \"{}\": I do not know which text you mean by it.",
                clean(t.trim())
            )));
        }
        let t = match self.begin(task, request).await {
            Ok(t) => t,
            Err(e) => return Some(Flow::Halt(format!("Hands refused to start: {e}"))),
        };
        if let Err(why) = limits.start_step() {
            report.stalled = why == "three tries without progress";
            return Some(Flow::Halt(format!("I stopped: {why}.")));
        }
        report.steps += 1;
        report.first_step.get_or_insert_with(Instant::now);
        if let Some(sc) = screen.as_ref().filter(|_| report.window.is_none()) {
            report.window = Some((sc.program.clone(), sc.title.clone()));
        }
        run.n += 1;
        let n = run.n;
        let unsure = not_sure(n);
        let read = screen.as_ref().map(|s| s.read);
        if let Some(f) = self.vouch(&mut s.action, request) {
            return Some(f);
        }
        fill_words(&mut s, screen, request);
        expect_of(&mut s, run, screen, request);
        let entry = Entry::of(&s, screen, report, small, led, n);
        let here = moved::Was::of(screen.as_ref(), &s.target);
        // After "read again" a button of that name may stand beside somebody else.
        if let (Some(was), Some(h), Some(sc), Target::Number(at)) = (&report.was, &here, screen.as_ref(), &s.target)
            && was.is(h)
            && !was.may_use(*at, sc, request, small)
        {
            let why = was.why(Some(sc));
            return Some(if small { Flow::Halt(why) } else { Flow::Go(format!("Step {n}: not done. {why} Tell the person.")) });
        }
        let (result, proven, ran) = match self.send_step(s, &t, read, window, screen, report, &unsure, run.ours).await {
            Ok(r) => r,
            Err(f) => return Some(f),
        };
        match &result {
            StepResult::DidNotHappen(why) if why.ends_with(MOVED) => {
                // The row as it was at first, not as it changed since.
                if let Some(h) = here.filter(|h| report.was.as_ref().is_none_or(|w| !w.is(h))) {
                    report.was = Some(h);
                }
            }
            _ if here.as_ref().is_some_and(|h| report.was.as_ref().is_some_and(|w| w.is(h))) => report.was = None,
            _ => {}
        }
        self.outcome(result, proven, ran, entry, &t, run, screen, limits, report).await
    }

    /// Only the person's own words vouch for a link, a file step, a command or a program: the AI's cannot.
    fn vouch(&self, action: &mut Act, request: &str) -> Option<Flow> {
        // The AI cannot vouch for a link: only the person's own words can.
        if let Act::Do(Action::OpenLink { url, by_person }) = action {
            *by_person = person_wrote(request, url);
        }
        // Nor for a file step (review of r26b, 2): deleting for good, replacing, every matching file and writing over a
        // file only when the person said so.
        if let Act::Do(Action::File(op)) = action {
            // Whole words (SEC-012): "small" is not "all", "install" not "all". Writing over a file is Hands' check, on
            // the full path and the person's words (`Cmd::Asked`, SEC-011).
            let low = request.to_lowercase();
            let said = |ws: &[&str]| ws.iter().any(|w| says(&low, w));
            match op {
                FileOp::Recycle { permanent, .. } => *permanent &= said(&["permanently", "for good", "forever"]),
                FileOp::Move { replace, .. } | FileOp::Copy { replace, .. } => *replace &= said(&["replace", "overwrite"]),
                _ => {}
            }
            if op.pattern() && !said(&["all", "every"]) && !low.contains('*') {
                return Some(Flow::Go("Not done: the person did not ask for every matching file.".into()));
            }
        }
        // Nor for a command or a program (audit rows 1, 16): only what the person asked for runs.
        match action {
            Act::Do(Action::RunCommand { by_person, .. }) => *by_person = self.origin == Origin::Person && asked_command(request),
            Act::Do(Action::OpenApp { path, by_person }) => {
                *by_person = self.origin == Origin::Person && named_program(request, &path.to_string_lossy())
            }
            _ => {}
        }
        None
    }

    /// The step to Hands, in Hands' own numbers; refused while an earlier step is unknown, it is sent again after a look.
    #[allow(clippy::too_many_arguments)]
    async fn send_step(
        &self,
        s: StepIn,
        t: &str,
        read: Option<u64>,
        window: u64,
        screen: &Option<Screen>,
        report: &Report,
        unsure: &str,
        ours: bool,
    ) -> Result<(StepResult, Option<NewWindow>, Option<String>), Flow> {
        if std::env::var_os("SC_DEBUG").is_some() {
            eprintln!("brain: step {}", redact(&format!("{} {} {}", j(&s.target), j(&s.action), j(&s.expect))));
        }
        // Hands' own numbers for this reading; the AI was shown numbers kept from earlier readings.
        let hands = |t: Target| match screen.as_ref() {
            Some(sc) => sc.to_hands(t),
            None => t,
        };
        let action = match s.action {
            Act::Drag { to } => Act::Drag { to: Box::new(hands(*to)) },
            a => a,
        };
        let cmd = Cmd::Step {
            task: t.to_string(),
            n: report.proven + 1,
            read,
            window,
            target: hands(s.target),
            action,
            expect: s.expect,
        };
        let (mut result, mut proven, mut ran) = self.send(cmd.clone(), unsure).await?;
        // The chat the step before opened is not there yet: nothing was written, so the text is sent again. Our own
        // messages wait by themselves.
        for _ in 0..messages::OPENS {
            let late = matches!(&result, StepResult::DidNotHappen(why) if messages::may_be_slow(why));
            if ours || !late {
                break;
            }
            // Stop ends the wait at once: no look comes after it.
            tokio::select! {
                biased;
                _ = self.cancel.wait() => break,
                _ = tokio::time::sleep(messages::LOOK) => {}
            }
            (result, proven, ran) = self.send(cmd.clone(), unsure).await?;
        }
        // Hands refuses while an earlier step is still unknown: look again, then this step (it never ran).
        if let StepResult::Refused(why) = &result
            && why.contains("still unknown")
        {
            if !self.settled(t).await {
                return Err(Flow::Halt(unsure.into()));
            }
            return self.send(cmd, unsure).await;
        }
        Ok((result, proven, ran))
    }

    /// What Hands said of the step: recorded when it ran, told to the AI when it did not; Some(flow) ends the call.
    #[allow(clippy::too_many_arguments)]
    async fn outcome(
        &self,
        result: StepResult,
        proven: Option<NewWindow>,
        mut ran: Option<String>,
        entry: Entry,
        t: &str,
        run: &mut Run,
        screen: &mut Option<Screen>,
        limits: &mut Limits,
        report: &mut Report,
    ) -> Option<Flow> {
        let Entry { what, on, act, settles, pressed, opens, turns, led, n, small } = entry;
        let unsure = not_sure(n);
        // A command's output is for the AI to read and tell the person (audit row 1).
        let stopped = ran.is_some() && matches!(result, StepResult::Unknown(_));
        if let Some(out) = ran.take() {
            run.said.push_str(&out);
        }
        let surprise = match result {
            StepResult::Unknown(_) if stopped => Some(format!(
                "Step {n}: the command was stopped before it ended, so it may have done part of its work. Do not run it again unless the person asks.\n"
            )),
            StepResult::Seen(p) => {
                // "Opened" is Windows taking a link, not a window seen: no proof of where it went.
                if opens && p >= Proof::ScreenChanged {
                    run.opened = Some(proven);
                }
                run.turned |= turns;
                if led && let Some(sc) = screen.as_mut() {
                    sc.led = Some(Instant::now());
                }
                report.did.push(Did { action: act, on, proof: p });
                run.done.push(what.clone());
                report.ran.push((what, !matches!(p, Proof::Sent | Proof::Opened)));
                limits.progress(true);
                (report.proven, report.open) = (report.proven + 1, false);
                match (p, pressed) {
                    (Proof::ResultChecked | Proof::ConfirmedByService, words) => run.did.extend(words.filter(|_| small)),
                    // Sent and good enough: say only what was done, never a result nobody checked.
                    (Proof::Sent, Some(words)) => run.did.push(words),
                    _ => run.checked = false,
                }
                run.said.push_str(&format!("Step {n}: done ({p:?}).\n"));
                None
            }
            StepResult::Unknown(why) => {
                // Look at the real state, a few times while a program starts. Never repeat the step.
                let seen = self.settled(t).await;
                // r41: a press or a key that went through with no change seen: Hands lets other steps go on after it,
                // so the task does too, after a fresh look at the window.
                if !seen && (self.cancel.is_on() || !why.starts_with(SENT_ONLY)) {
                    return Some(Flow::Halt(unsure));
                }
                // A second look proves the open, but names no window: the task does not follow one (review 18, #1).
                if opens {
                    run.opened = Some(None);
                }
                run.turned |= turns;
                if led && let Some(sc) = screen.as_mut() {
                    sc.led = Some(Instant::now());
                }
                if !seen {
                    report.unseen.push(match &act {
                        Act::Do(Action::Keys(k)) => k.clone(),
                        _ => on.clone(),
                    });
                }
                let proof = if seen { settles.max(Proof::ScreenChanged) } else { Proof::Sent };
                report.did.push(Did { action: act, on, proof });
                run.done.push(what.clone());
                report.ran.push((what, seen));
                limits.progress(seen);
                report.moved = 0;
                (report.proven, report.open) = (report.proven + 1, false);
                if seen {
                    run.said.push_str(&format!("Step {n}: done, confirmed on a second look.\n"));
                    return None;
                }
                run.said.push_str(&format!(
                    "Step {n}: sent once, but the window shows no change yet. Never send it again. Look at the window, then go on or say it plainly.\n"
                ));
                (run.checked, run.over) = (false, true);
                None
            }
            // The row moved between the reading and the step: nothing was done, and the new list is on its way.
            StepResult::DidNotHappen(why) if why.ends_with(MOVED) && report.moved < 3 => {
                report.moved += 1;
                run.checked = false;
                run.over = true;
                run.said.push_str(&format!(
                    "Step {n}: nothing happened, the window changed since it was read. {} The new numbers are below. Reason:\n{}",
                    report.was.as_ref().map_or(String::new(), moved::Was::tell),
                    info("hands", &why)
                ));
                return None;
            }
            StepResult::DidNotHappen(why) => {
                Some(format!("Step {n}: did not happen. It is safe to try another way. Reason:\n{}", info("hands", &why)))
            }
            // A no, or no answer in time (Hands tells neither apart, r39zf): never ask the same thing again.
            StepResult::Refused(why) if why.contains("did not say yes") => {
                return Some(Flow::Halt("I did not get your yes, so I stopped.".into()));
            }
            StepResult::Refused(why) => Some(format!(
                "Step {n}: refused. Do not try to get around this; tell the person. Reason:\n{}",
                info("hands", &why)
            )),
            StepResult::Expired => return Some(Flow::Halt("The approval expired, so I stopped.".into())),
            StepResult::Stopped => return Some(Flow::Halt("Stopped.".into())),
        };
        if let Some(s) = surprise {
            run.checked = false;
            // Our own waiting for a slow chat, which has its own end, is no failed try.
            let waits = run.ours && super::messages::may_be_slow(&s);
            if !waits {
                limits.progress(false);
            }
            run.said.push_str(&s);
            if !waits && s.contains(": did not happen.") {
                report.failures += 1;
                run.said.push_str(after_failure(report.failures));
            }
            run.over = true;
        }
        None
    }

    /// One step to Hands. A lost answer stops everything, and the step is never repeated.
    /// With it, the window Hands proved the step opened (review 18, #1).
    /// The step's result, the window it proved, and what a command printed (r26b).
    async fn send(&self, cmd: Cmd, unsure: &str) -> Result<(StepResult, Option<NewWindow>, Option<String>), Flow> {
        match self.hands(cmd).await.map(Reply::opened) {
            Ok((Reply::Step(r), w)) => Ok((r, w, None)),
            Ok((Reply::Ran { code, output, saved, reply }, _)) => {
                let Reply::Step(r) = *reply else { return Err(Flow::Halt("Hands gave an unexpected answer.".into())) };
                let code = code.map_or("none: it was stopped before it ended".into(), |c| c.to_string());
                let saved = saved.map(|p| format!("\nThe whole output is saved in {p}.")).unwrap_or_default();
                Ok((
                    r,
                    None,
                    Some(format!("The command's exit code {code}. Its output:\n{}{saved}\n", info("command output", &output))),
                ))
            }
            Ok((other, _)) => Err(Flow::Halt(format!("Hands gave an unexpected answer: {other:?}"))),
            // No answer: the step may still happen. Stop everything; never repeat it.
            Err(e) if e == TIMED_OUT => {
                let _ = self.hands(Cmd::Stop).await;
                Err(Flow::Halt(format!(
                    "{unsure} Hands did not answer in time, so I paused everything until you press continue."
                )))
            }
            Err(_) => Err(Flow::Halt(unsure.into())),
        }
    }

    /// Asks Hands to look at an unknown step again: at once, then about 50, 150, 350 and 800 ms after the step
    /// (review 6, #22), then a second apart, about 4 s in all: a program can take longer to show its window than
    /// Hands waits (the Notepad run that ended unsure). Finishes as soon as Hands sees it.
    pub(super) async fn settled(&self, task: &str) -> bool {
        for wait in [0, 50, 100, 200, 450, 1000, 1000, 1000] {
            if wait > 0 {
                tokio::time::sleep(Duration::from_millis(wait)).await;
            }
            if self.cancel.is_on() {
                return false;
            }
            match self.hands(Cmd::LookAgain { task: task.into() }).await {
                Ok(Reply::Settled(true)) => return true,
                Ok(Reply::Settled(false)) => {}
                _ => return false,
            }
        }
        false
    }
}

/// "Type" into a named text box, and "add a line", become a whole write and an Append.
fn fill_words(s: &mut StepIn, screen: &Option<Screen>, request: &str) {
    // "Type" into a text box that was named means: put these words there.
    if let Act::Type(words) = &s.action
        && let Some(c) = screen.as_ref().and_then(|w| pointed(&s.target, &w.controls))
        && matches!(c.kind, Kind::Edit | Kind::Document)
        // Only when the whole text is known, so nothing of the person's can be lost.
        && let Some(there) = c.value.as_ref().filter(|v| v.chars().count() < 4000)
    {
        s.action = Act::Do(Action::SetText(format!("{there}{words}")));
        s.expect = None;
    }
    // "Add a line" becomes Hands' Append, which keeps what was there and proves it is still there.
    // SetText would replace everything; the old text the AI copied in front of the line is taken off.
    let lower = request.to_lowercase();
    let adds = (lower.split(|c: char| !c.is_alphanumeric()).any(|w| w == "add" || w == "append")
        && (lower.contains("line") || lower.contains("end")))
        || crate::effects::asked(request).iter().any(|e| matches!(e, Effect::Append { .. }));
    // An Append stays an Append (review 8, B6): turning it into a write could lose what was there. A fill
    // the AI wrongly appended is left unproven by the ledger, never made Done.
    if let Act::Do(Action::SetText(new)) = &s.action
        && adds
        && let Some(c) = screen.as_ref().and_then(|w| pointed(&s.target, &w.controls))
        && matches!(c.kind, Kind::Edit | Kind::Document)
    {
        let old = c.value.as_deref().unwrap_or("").trim_end();
        let line = new.strip_prefix(old).filter(|_| !old.is_empty()).unwrap_or(new).trim_start_matches(['\r', '\n', ' ']);
        if !line.is_empty() {
            s.action = Act::Do(Action::Append(line.to_string()));
            s.expect = None;
        }
    }
}

/// The result a step is to prove, cut to what this step and this window can show.
fn expect_of(s: &mut StepIn, run: &mut Run, screen: &Option<Screen>, request: &str) {
    // The change the AI expects, to tell it later whether it was seen.
    if let Some(e) = s.expect.as_ref().filter(|e| matches!(e, Expect::Shows { .. } | Expect::ControlAppears { .. })) {
        run.expected.push(e.clone());
    }
    // No step can prove a result that is already on screen (review 6, #10): Hands would refuse it.
    if let (Some(e), Some(sc)) = (&s.expect, screen.as_ref())
        && crate::diff::shows(e, &sc.controls) == Some(true)
    {
        s.expect = None;
    }
    // Words expected in a control Hands cannot find by that name are a guess it could never see: a label whose
    // name is its own text ("ready") changes name when its text changes. Dropped, so true work is not "unsure".
    if let (Some(Expect::Shows { control, .. }), Some(sc)) = (&mut s.expect, screen.as_ref()) {
        match sc.controls.iter().find(|c| c.name.trim().eq_ignore_ascii_case(control.trim())) {
            Some(c) if c.kind != Kind::Other || c.value.is_some() => *control = c.name.clone(),
            _ => s.expect = None,
        }
    }
    // A control the AI guesses will appear after a press the person named ("press Save note") is not needed:
    // being pressed is what was asked. Kept only when the request asks for a result ("save the note").
    if matches!(s.action, Act::Do(Action::Press | Action::Keys(_)) | Act::Click { .. })
        && matches!(s.expect, Some(Expect::ControlAppears { .. }))
        && !crate::effects::asked(request).iter().any(|e| matches!(e, Effect::Result { .. }))
    {
        s.expect = None;
    }
    // A press proves nothing about what a box holds or a switch shows: that would be unrelated evidence.
    if matches!(s.action, Act::Do(Action::Press | Action::Select | Action::Keys(_)) | Act::Click { .. })
        && matches!(s.expect, Some(Expect::TextIs(_) | Expect::SwitchIs(_)))
    {
        s.expect = None;
    }
    // "Press" on a checkbox means: switch it.
    if let Act::Do(Action::Press | Action::Select) = &s.action
        && let Some(c) = screen.as_ref().and_then(|w| pointed(&s.target, &w.controls))
        && let (Kind::CheckBox, Some(on)) = (c.kind, c.on)
    {
        s.action = Act::Do(Action::SetSwitch(!on));
        s.expect = None;
    }
    // Hands checks a selection itself (the item says it is selected); a guess beside it can only fail (r8e).
    if s.action == Act::Do(Action::Select) {
        s.expect = None;
    }
    s.expect = s.expect.take().or_else(|| own_result(&s.action));
}

/// How a step is written down once it runs, worked out before it is sent.
struct Entry {
    /// The step in words, for the person.
    what: String,
    /// The control's name.
    on: String,
    /// The action as sent.
    act: Act,
    /// The proof a second look gives.
    settles: Proof,
    /// Our own words for a press, said in place of the AI's.
    pressed: Option<String>,
    /// It opens a program or link.
    opens: bool,
    /// It turns the page.
    turns: bool,
    /// It leads to another page.
    led: bool,
    /// The step's number in this act call.
    n: usize,
    /// The model is small: it gets our words for every step.
    small: bool,
}

impl Entry {
    fn of(s: &StepIn, screen: &Option<Screen>, report: &mut Report, small: bool, led: bool, n: usize) -> Entry {
        report.open = true;
        let name = |t: &Target| match t {
            Target::Number(n) => screen.as_ref().and_then(|s| s.controls.iter().find(|c| c.n == *n)).map(|c| clean(&c.name)),
            Target::Control { name, .. } => Some(clean(name)),
            _ => s.on.clone(),
        };
        let pressed = match &s.action {
            Act::Click { .. } if s.on.is_none() => None,
            Act::Do(Action::Press | Action::Select) | Act::Click { .. } => {
                name(&s.target).filter(|n| !n.is_empty()).map(|n| format!("I pressed {n}."))
            }
            Act::Do(Action::Keys(k)) => Some(format!("I pressed {}.", clean(k))),
            // A small model's own closing words are often wrong, so it gets ours for every step.
            Act::Do(Action::SetText(_)) | Act::Type(_) if small => name(&s.target).map(|n| format!("I wrote it in {n}.")),
            Act::Do(Action::SetSwitch(on)) if small => {
                name(&s.target).map(|n| format!("{n} is {}.", if *on { "on" } else { "off" }))
            }
            _ => None,
        };
        if screen.as_ref().is_some_and(|sc| {
            sc_core::rules::private_window(&sc.program, &sc.title)
                || name(&s.target).is_some_and(|n| n.to_lowercase().contains("password"))
        }) {
            report.private = true;
        }
        let what = step_words(&s.action, name(&s.target));
        let turns = turns_page(s, screen);
        let opens = matches!(s.action, Act::Do(Action::OpenApp { .. } | Action::OpenLink { .. }));
        let on = name(&s.target).unwrap_or_default();
        let (act, settles) = (
            s.action.clone(),
            s.expect.as_ref().map_or(Proof::Sent, |e| match e {
                Expect::TextIs(_) | Expect::SwitchIs(_) | Expect::FileIs { .. } => Proof::ResultChecked,
                _ => Proof::ScreenChanged,
            }),
        );
        Entry { what, on, act, settles, pressed, opens, turns, led, n, small }
    }
}

/// Said when a step's result is unknown after a look.
fn not_sure(n: usize) -> String {
    format!("I am not sure step {n} worked, so I stopped instead of repeating it. Please check.")
}

/// The words of the order that are neither this step nor anything the window shows, and no small words: what a step that was
/// chosen without them may have overlooked ("nur bei", "shorte").
pub(super) fn strange(request: &str, name: &str, text: &str, screen: &Option<Screen>) -> Vec<String> {
    let shown = screen.iter().flat_map(|s| s.controls.iter().map(|c| c.name.as_str()).chain([s.title.as_str()]));
    let known: Vec<String> = shown.chain([name, text]).flat_map(facts::words_of).collect();
    // Small, but they begin what a step may have overlooked.
    const TIES: &str = "only when while before after once";
    let small = |w: &String| !facts::is_in(TIES, w) && [proven::SMALL, &proven::LOOKS].concat().contains(&w.as_str());
    // "saving" for Save.
    let saving = |w: &str, k: &str| k.len() > 2 && w.strip_suffix("ing").is_some_and(|w| w == k.trim_end_matches('e'));
    let all = facts::words_of(request).into_iter();
    all.filter(|w| !small(w) && !facts::orders_word(w) && !known.iter().any(|k| facts::alike(w, k) || saving(w, k))).collect()
}
