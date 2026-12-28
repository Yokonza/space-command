//! The end of a task: Hands' End, the ledger of what it proved against what was asked, and the reply.

use super::*;

/// What the ledger found, for the reply.
pub(super) struct Ledger {
    /// Hands ran a task in Act: what was done is said from its answers.
    ran: bool,
    /// Nothing in the request could be checked.
    unchecked: bool,
    /// " Not done: ...", or empty.
    not: String,
    /// " Not checked: ..." and " I could not check that it went out.", or empty.
    unsure: String,
    /// r39x: what the person's words hold that no step stands for, and what nobody asked for.
    gaps: proven::Gaps,
}

/// What nobody could see of a press, in plain words.
fn not_seen(name: &str) -> String {
    let is = |verb: &str| {
        let own = proven::words(name);
        own.iter().any(|w| w == verb || ["send", "post"].contains(&verb) && crate::access::means(verb).contains(&w.as_str()))
    };
    match () {
        _ if is("save") => "that it was saved".into(),
        _ if is("print") => "that it was printed".into(),
        _ if ["send", "post", "submit"].iter().any(|v| is(v)) => "that it went out".into(),
        _ => format!("what {} did", clean(name)),
    }
}

/// The AI claimed a step that never ran.
pub(super) const NOT_DONE: &str = "I did not do that.";

impl Planner {
    /// Hands' task ends; the reading that checks the effects is made before it, in the task.
    pub(super) async fn end_task(&self, run: &mut Running<'_>) -> Result<Reply, String> {
        if run.report.halted.is_none()
            && run.report.calls >= self.budget.max_calls
            && matches!(run.req.msgs.last(), Some(Msg::Results(_)) | Some(Msg::User(_)))
        {
            run.report.halted = Some("This task reached its limit of AI replies.".into());
        }
        run.report.task = run.task.clone();
        // The reading that checks the effects is made in the task, before End closes its window list (review 20, #2).
        let check = match (&run.task, run.screen.as_ref()) {
            _ if run.closed.is_some() => run.closed.take().unwrap_or(Err(String::new())),
            (Some(_), Some(s)) if self.mode == Mode::Act && !(run.effects.is_empty() && run.report.did.is_empty()) => {
                self.hands(Cmd::Read { window: Some(s.window) }).await
            }
            _ => Err("no final reading".into()),
        };
        if let Some(t) = run.task.clone() {
            match self.hands(Cmd::End { task: t, planned: run.report.proven + u32::from(run.report.open) }).await {
                Ok(Reply::Ended { outcome, receipt }) => {
                    run.report.outcome = Some(outcome);
                    run.report.receipt = Some(receipt);
                }
                _ => {
                    run.report.outcome = Some(Outcome::Unknown);
                    run.report.halted = Some(match run.report.halted.take() {
                        Some(h) => format!("{h} {END_LOST}"),
                        None => END_LOST.into(),
                    });
                }
            }
        }
        check
    }

    /// The window as it is at the end, and whether another tab took its place.
    pub(super) fn at_the_end(&self, run: &mut Running<'_>, check: Result<Reply, String>) -> (Option<Screen>, bool) {
        // r42: every step went through, and of some nobody saw what they did: judged like any other, and those are named.
        if run.report.task.is_some()
            && self.mode == Mode::Act
            && run.report.outcome == Some(Outcome::Unknown)
            && run.report.halted.is_none()
            && !run.report.unseen.is_empty()
        {
            run.report.outcome = Some(Outcome::Done);
        }
        // An older screen could show a state since undone.
        let fresh = match run.screen.as_ref() {
            Some(s) => check.and_then(as_screen).ok().filter(|f| f.window == s.window && f.program == s.program),
            // Done on disk with no window: nothing on screen to read (r39zi).
            None if !run.report.did.is_empty()
                && run.report.did.iter().all(|d| matches!(&d.action, Act::Do(a) if a.outside())) =>
            {
                Some(Screen::none())
            }
            None => None,
        };
        // f28: another tab came to the front after the last look: its values prove nothing.
        let moved = fresh.as_ref().zip(run.screen.as_ref()).is_some_and(|(f, s)| !still_ours(s, f));
        (fresh.filter(|_| !moved), moved)
    }

    /// Parts of the request no effect stands for (review 7, #3).
    fn unparsed(&self, run: &Running<'_>, title: &str) -> Vec<String> {
        // "in sc board" only says where: nothing to check.
        let here = clean(title).to_lowercase();
        let place = |u: &str| {
            let l = u.to_lowercase();
            let l = l.trim_end_matches([',', ':']).trim_end_matches(" page").trim_end_matches(" window");
            ["in ", "on "].iter().any(|p| l.strip_prefix(p).is_some_and(|r| here.starts_with(r.trim_start_matches("the "))))
        };
        // r41: "press Enter": that key was sent, and nobody can check a key.
        let key = |u: &str| {
            let ran = |d: &Did| matches!(&d.action, Act::Do(Action::Keys(k)) if crate::effects::says(&u.to_lowercase(), &k.to_lowercase()));
            run.report.did.iter().any(ran)
        };
        let parts = if run.covered { vec![] } else { crate::effects::unparsed(&run.named) };
        parts.iter().filter(|u| !place(u) && !key(u)).map(|u| clean(u)).collect()
    }

    /// Code alone accounts for every word of the order and every effect has its proof, or this is no order to judge so.
    pub(super) fn accounted(&self, run: &Running<'_>, now: Option<&Screen>) -> bool {
        let Some(mut gaps) = self.gaps(run, now) else { return true };
        let none = Screen::none();
        let f = now.unwrap_or(&none);
        let left = crate::effects::missing(&run.effects, &run.order, &run.was, &run.report.did, &f.controls);
        let left: Vec<_> = left.into_iter().filter(|e| !e.tried(&run.report.did)).collect();
        // Every word was read and what is missing names a control that is here: that part is really not done.
        let here = |e: &&Effect| {
            let on = match e {
                Effect::Write { field, .. } => field.as_deref(),
                Effect::Press { name } | Effect::Switch { name, .. } => Some(name.as_str()),
                Effect::Result { .. } => return true,
                _ => None,
            };
            on.is_some_and(|n| f.controls.iter().any(|c| crate::effects::calls(&c.name, n)))
        };
        let real = !left.is_empty() && left.iter().all(here);
        if real {
            gaps.told(&left.iter().map(|e| e.todo(false)).collect::<Vec<_>>());
        }
        !self.unread(run)
            && self.unparsed(run, &f.title).is_empty()
            && (gaps.none() && left.is_empty() || real && gaps.left.is_empty())
    }

    /// The ledger: what Hands proved of each effect asked for, and Hands' verdict line when the ledger changed it.
    pub(super) fn ledger(&self, run: &mut Running<'_>, (fresh, moved): (Option<Screen>, bool)) -> Ledger {
        // The ledger: Hands' Done is verified only when every effect asked for has its proof, from the
        // journal or, failing that, from the window as it is now.
        let ran = self.mode == Mode::Act && run.report.task.is_some();
        let hands_said = run.report.outcome;
        let gaps = self.gaps(run, fresh.as_ref());
        let said = gaps.as_ref().is_some_and(proven::Gaps::none);
        let done = run.report.outcome == Some(Outcome::Done);
        let (todo, mut parts, mut unseen) = match ran && done && !run.effects.is_empty() {
            true => self.verify(run, fresh, moved, said),
            false => (vec![], vec![], vec![]),
        };
        if ran && done && run.report.outcome != Some(Outcome::Unknown) {
            match &run.parts {
                Some(p) if run.report.private && !p.unsure.is_empty() => parts.push("a part of your request".into()),
                Some(p) => parts.extend(p.unsure.iter().map(|u| format!("\"{}\"", clean(u)))),
                None if self.unread(run) => parts.push("every word of your order".into()),
                None => {}
            }
        }
        if ran && done {
            unseen.extend(run.report.unseen.iter().map(|n| not_seen(n)));
        }
        unseen.sort();
        unseen.dedup();
        if (!parts.is_empty() || !unseen.is_empty()) && run.report.outcome == Some(Outcome::Done) {
            run.report.outcome = Some(Outcome::PartlyDone);
        }
        // Hands did not finish: what its journal alone proves.
        if ran && run.report.checks.is_empty() && !run.effects.is_empty() {
            let failed = run.report.outcome == Some(Outcome::Failed);
            run.report.checks = crate::receipt::checks(
                &run.effects,
                &run.order,
                &[],
                &run.was,
                &run.report.did,
                Some(&[]),
                failed,
                run.report.private,
            );
        }
        // Nothing in the request could be checked: Hands proved the steps, not that they were what was asked.
        // PC orders carry Hands' own word for each (r33h).
        // r39n: the list stopped at a step it could not do: what came before it is not the whole order.
        if run.stuck && run.report.outcome == Some(Outcome::Done) {
            run.report.outcome = Some(Outcome::PartlyDone);
        }
        let unchecked = ran
            && run.report.outcome == Some(Outcome::Done)
            && run.effects.is_empty()
            && run.pc_steps.is_empty()
            && !run.covered
            && !said;
        if unchecked {
            run.report.outcome = Some(Outcome::Unknown);
            run.report.halted.get_or_insert_with(|| UNCHECKED.into());
        }
        let mut gaps = gaps.unwrap_or_default();
        if !gaps.none() && run.report.outcome == Some(Outcome::Done) {
            run.report.outcome = Some(Outcome::PartlyDone);
        }
        gaps.told(&todo);
        let not = if todo.is_empty() { String::new() } else { format!(" Not done: {}.", todo.join(", ")) };
        let mut unsure = if parts.is_empty() { String::new() } else { format!(" Not checked: {}.", parts.join(", ")) };
        if !unseen.is_empty() {
            unsure += &format!(" I could not check {}.", unseen.join(" or "));
        }
        // One result for speech, cards, history, routines and MCP (review 7, #9): Hands' receipt keeps its steps,
        // and its verdict line becomes ours when the ledger changed it.
        if let Some(r) = run.report.receipt.as_mut().filter(|_| ran && hands_said != run.report.outcome)
            && let Some((name, rest)) = r.split_once('\n')
        {
            let verdict = match run.report.outcome {
                Some(Outcome::PartlyDone) => format!("Partly done.{not}{unsure}{}", gaps.said(run.report.private)),
                _ => "Unknown: please check the result yourself".into(),
            };
            let steps = rest.split_once('\n').map_or("", |x| x.1);
            *r = format!("{name}\n{verdict}\n{steps}");
        }
        Ledger { ran, unchecked, not, unsure, gaps }
    }

    /// The order is in letters these checks do not read, and nobody named its parts.
    fn unread(&self, run: &Running<'_>) -> bool {
        let screen = run.screen.as_ref().map_or(&[][..], |s| &s.controls);
        let judged = run.follow.is_none() && !run.whole && !run.report.did.is_empty() && !typo::asked(run.request);
        judged && !run.request.is_ascii() && proven::foreign(run.request, &run.report.did, screen, false)
    }

    /// r39x, r42: the order's words against the steps that ran and the window as it is now, for every AI and whoever gave
    /// the order. A follow-up ("the second one") and a typo fix have words that name no step: None.
    fn gaps(&self, run: &Running<'_>, now: Option<&Screen>) -> Option<proven::Gaps> {
        let ended = matches!(run.report.outcome, Some(Outcome::Done | Outcome::PartlyDone)) && run.report.halted.is_none();
        if self.mode != Mode::Act || !ended || run.report.did.is_empty() || run.follow.is_some() || typo::asked(run.request) {
            return None;
        }
        let screen = now.or(run.screen.as_ref()).map_or(&[][..], |s| &s.controls);
        // r42: the AI named the order's parts: those not done have their effect, so only what nobody asked for is left.
        if let Some(p) = &run.parts {
            // What was taken back was written for the order.
            let did: Vec<Did> = run.report.did.iter().filter(|d| !run.undid.contains(&d.on)).cloned().collect();
            let mut extra = p.extra(run.request, &did, screen, &run.was);
            extra.extend(p.notes.clone());
            return Some(proven::Gaps { left: p.left.clone(), extra });
        }
        // One step did all of a short order in another language ("escribe hola en Body").
        if run.whole && proven::foreign(run.request, &run.report.did, screen, true) {
            return Some(proven::Gaps::default());
        }
        let did = &proven::standing(&run.report.did, now.map_or(&[][..], |s| &s.controls));
        let request = run.request;
        if did.iter().all(|d| matches!(d.action, Act::Do(Action::File(_)))) {
            let mut known: Vec<String> = did.iter().flat_map(proven::told_by).collect();
            known.extend(run.then_look.iter().flat_map(proven::by_look));
            return Some(proven::Gaps { left: proven::left_on_files(request, &known), ..Default::default() });
        }
        let mut also = run.pc_said.join(" ");
        also += &run.done_first.as_ref().map_or(String::new(), |d| format!(" {} {} ", d.said, d.rest));
        // The window it was done in is open.
        also += run.screen.as_ref().map_or("", |s| &s.title);
        also += " open khulo khule";
        if !run.undid.is_empty() {
            also += " undo undone back revert ferot delete remove";
        }
        // What an effect of the order has its proof for is said and done: "Japan as the Country".
        if !run.covered {
            let proofs = crate::effects::ledger(&run.effects, &run.order, &run.was, did, screen);
            for (e, _) in run.effects.iter().zip(proofs).filter(|(_, p)| p.is_some()) {
                also += &format!(" {}", e.words().join(" "));
            }
        }
        let mut copied = vec![];
        for (key, value) in run.source.iter().flat_map(|s| &s.values) {
            for d in did {
                // An answer added at the end of a page is one, too (B6).
                let other = matches!(d.action, Act::Do(Action::Append(_))) && run.report.value.is_none();
                if let Act::Do(Action::SetText(t) | Action::Append(t)) = &d.action
                    && !other
                    && (t == value || t.split(", ").any(|x| x == value))
                {
                    also += &format!(" {key}");
                    // "what it costs", "her message": how a sum and a long text are asked for; "the orders page": where.
                    let sum = value.chars().any(|c| c.is_ascii_digit()) && value.contains('.');
                    also += if sum { " cost price amount much dam" } else { "" };
                    also += if value.contains(':') { " time" } else { "" };
                    also += if value.split(' ').count() > 3 { " message mail" } else { "" };
                    also.extend(plan::page_word(&run.request.to_lowercase()).map(|w| format!(" {}", w.0)));
                    copied.push(t.clone());
                }
            }
        }
        let said = facts::own_rows(request, screen);
        let also = proven::words(&also);
        let seen = proven::Seen { screen, was: &run.was, also: &also, copied: &copied, unread: self.unread(run) };
        let mut gaps = proven::gaps(&said, did, &seen);
        // Every part of the order was read and none asks for a text, yet one was written.
        let wants = |e: &Effect| matches!(e, Effect::Write { .. } | Effect::Append { .. } | Effect::Choose { .. });
        let text = plan::clauses(request).iter().any(|c| proven::asks_text(&proven::words(c)));
        if !text
            && !run.covered
            && !run.effects.is_empty()
            && !run.effects.iter().any(wants)
            && crate::effects::unparsed(&run.named).is_empty()
        {
            let there = |on: &str| run.was.iter().any(|c| c.name == on);
            let writes = |a: &Act| matches!(a, Act::Do(Action::SetText(t) | Action::Append(t)) if !t.is_empty());
            let wrote = did.iter().filter(|d| writes(&d.action) && there(&d.on));
            gaps.extra.extend(wrote.map(|d| format!("You did not ask me to write in {}.", clean(&d.on))));
        }
        // Another window was named and never read.
        if let (None, Some(s)) = (&run.source, &run.screen) {
            let (all, low) = (run.ws.iter().map(|w| w.title.as_str()).collect::<Vec<_>>(), plan::unquoted(run.request));
            let mut other = run.ws.iter().filter(|w| w.window != s.window);
            if let Some(w) = other.find(|w| plan::part_at(&low, &w.title, &all).is_some()) {
                gaps.extra.push(format!("I did not look in {}.", clean(w.title.split(" - ").next().unwrap_or(&w.title))));
            }
        }
        Some(gaps)
    }

    /// Every value against one fresh read of the same window and program at the end (review 8, #11 and B12); without that
    /// read nothing is verified. Gives what is not done, the parts nothing could check, and what nobody saw of a press.
    /// `said`: every word of the order has its step.
    fn verify(
        &self,
        run: &mut Running<'_>,
        fresh: Option<Screen>,
        moved: bool,
        said: bool,
    ) -> (Vec<String>, Vec<String>, Vec<String>) {
        let (mut todo, mut unsure, mut unseen) = (vec![], vec![], vec![]);
        match fresh {
            None => {
                run.report.outcome = Some(Outcome::Unknown);
                let h = match moved {
                    true => "Another tab is shown in this window now, so I cannot say it worked. Please check.",
                    false => "I could not read the window at the end, so I cannot say it worked. Please check.",
                };
                run.report.halted = Some(run.report.halted.take().map_or(h.to_string(), |o| format!("{o} {h}")));
                run.report.checks = crate::receipt::checks(
                    &run.effects,
                    &run.order,
                    &[],
                    &run.was,
                    &run.report.did,
                    None,
                    false,
                    run.report.private,
                );
            }
            Some(f) => {
                let left = crate::effects::missing(&run.effects, &run.order, &run.was, &run.report.did, &f.controls);
                // r35k: a Save pressed but not proven was done, not checked.
                let (tried, left): (Vec<_>, Vec<_>) = left.into_iter().partition(|e| e.tried(&run.report.did));
                let verb = |e: &&Effect| if let Effect::Result { verb } = e { Some(not_seen(verb)) } else { None };
                unseen = tried.iter().filter_map(verb).collect();
                todo = left
                    .iter()
                    .map(|e| {
                        let t = clean(&e.todo(run.report.private));
                        // Said plainly what emptied it: a press the person did not ask for (r32l).
                        match e.emptied_by(&run.report.did, &f.controls).filter(|_| !run.report.private) {
                            Some(b) => format!("{t} (the box is empty after \"{}\" was pressed)", clean(&b)),
                            None => t,
                        }
                    })
                    .collect();
                let parts = if said { vec![] } else { self.unparsed(run, &f.title) };
                run.report.checks = crate::receipt::checks(
                    &run.effects,
                    &run.order,
                    &parts,
                    &run.was,
                    &run.report.did,
                    Some(&f.controls),
                    false,
                    run.report.private,
                );
                unsure = match run.report.private {
                    true if !parts.is_empty() => vec!["a part of your request".into()],
                    true => vec![],
                    false => parts.iter().map(|u| format!("\"{u}\"")).collect(),
                };
                if !todo.is_empty() || !unsure.is_empty() {
                    run.report.outcome = Some(Outcome::PartlyDone);
                }
            }
        }
        (todo, unsure, unseen)
    }

    /// The reply: what was done, said from Hands' answers, or that nothing was, then the stop reason.
    pub(super) fn reply(&self, run: &mut Running<'_>, ledger: &Ledger, on: &mut (dyn FnMut(Update) + Send)) {
        let no_chat = super::messages::no_chat(run);
        let nothing = match self.mode {
            Mode::Ask => None,
            Mode::Act => (run.task.is_none() && !run.acted).then(|| no_chat.as_deref().unwrap_or(NOT_DONE)),
            Mode::Guide => (!run.acted).then_some("I did not show any steps."),
        };
        // Held Ask words are checked whole against the last read before they are said.
        if let (Some(at), Some(seen)) = (run.held_at, run.screen.as_ref().filter(|_| self.mode == Mode::Ask).map(shown))
            && let Some(t) = run.report.reply.get(at..)
        {
            let kept: String = sentences(t).into_iter().filter(|x| unseen(x, &seen, &run.asked_flat).is_none()).collect();
            run.report.reply.truncate(at);
            run.report.reply.push_str(&kept);
        }
        let rest = run.held_at.map(|at| run.report.reply.split_off(at));
        // Review 12, #4: an Ask run that stopped never releases words held back for checking.
        let rest = rest.filter(|_| self.mode != Mode::Ask || run.report.halted.is_none());
        if ledger.ran {
            self.say_done(run, ledger, rest, on);
        } else if let Some(rest) = rest {
            self.say_not_done(run, nothing, rest, on);
        }
        let done = run.report.outcome == Some(Outcome::Done);
        if done && run.report.stalled {
            run.report.halted = None;
        }
        if (run.closing.is_some() || ledger.ran)
            && !matches!(run.report.outcome, Some(Outcome::Done | Outcome::PartlyDone))
            && run.report.halted.is_none()
        {
            run.report.halted = Some("I am not sure it all worked. Please check.".into());
        }
        if let Some(h) = &run.report.halted {
            let tail = if run.report.reply.is_empty() { h.clone() } else { format!(" {h}") };
            on(Update::Say(tail.clone()));
            run.report.reply.push_str(&tail);
        }
    }

    /// What was done is said from Hands' answers; the AI's own words only for questions and explanations.
    fn say_done(&self, run: &mut Running<'_>, ledger: &Ledger, rest: Option<String>, on: &mut (dyn FnMut(Update) + Send)) {
        let Ledger { unchecked, not, unsure, gaps, .. } = ledger;
        // What was done is said from Hands' answers; the AI's own words only for questions and explanations.
        let whole = gaps.none() || run.report.private;
        let mut did = if whole { crate::effects::said(&run.report.did) } else { proven::said(&run.report.did, run.request) };
        if !run.undid.is_empty() && !run.report.private {
            did.push_str(&format!(" Then I put {} back as it was.", clean(&run.undid.join(" and "))));
        }
        // r42: a text the person left to the AI: that it stands there is proven, that it says the right thing no code can
        // tell, so its words are said.
        for text in parts::made(&run.effects, &run.report.did).filter(|_| !run.report.private) {
            let (short, more) = (text.chars().take(120).collect::<String>(), if text.chars().count() > 120 { "..." } else { "" });
            did.push_str(&format!(" The text is: \"{}{more}\"", clean(&short)));
        }
        for t in run.parts.iter().flat_map(|p| &p.taken).filter(|_| !run.report.private) {
            did.push_str(&format!(" {t}"));
        }
        // r39s: two windows were named: which one was written in, so that a slip is seen.
        if run.source.is_some()
            && !run.report.private
            && let Some(s) = run.screen.as_ref().filter(|_| did.ends_with('.'))
        {
            did = format!("{}, in {}.", did.trim_end_matches('.'), clean(s.title.split(" - ").next().unwrap_or(&s.title)));
        }
        if let Some((w, title)) = run.picked.as_ref().filter(|_| !run.report.private)
            && run.beside.iter().any(|s| s.window == *w)
        {
            did.push_str(&format!(" I read {title}."));
        }
        let gap = gaps.said(run.report.private);
        let mut say = match run.report.outcome {
            Some(Outcome::Done) => did,
            Some(Outcome::PartlyDone) if !gap.is_empty() => {
                let did = if gap.starts_with(',') { did.trim_end_matches('.') } else { &did };
                format!("{did}{gap}{not}{unsure}")
            }
            // r35k: nothing left undone, only not checked: never "only part".
            Some(Outcome::PartlyDone) if not.is_empty() && !unsure.is_empty() => format!("{did}{unsure}"),
            Some(Outcome::PartlyDone) => format!("Only part of it was done. {did}{not}{unsure}"),
            Some(Outcome::Failed) => "That did not work.".into(),
            Some(Outcome::Unknown) if *unchecked => did,
            // Hands could not confirm the result: the stop reason says so; no words of what was done.
            _ => String::new(),
        };
        if !say.is_empty() {
            let rest = rest.as_deref().map(no_claims).unwrap_or_default();
            let kept = rest
                .split_inclusive(['.', '!', '?'])
                .filter(|x| x.trim().ends_with('?') || !crate::effects::about(&run.effects, x));
            say.push_str(&kept.collect::<String>());
        }
        let say = say.trim().to_string();
        if !say.is_empty() {
            let say = if run.report.reply.is_empty() || run.report.reply.ends_with(' ') { say } else { format!(" {say}") };
            on(Update::Say(say.clone()));
            run.report.reply.push_str(&say);
        }
    }

    /// No Hands task ran: the AI's words, without claims of what Hands did not do.
    fn say_not_done(&self, run: &mut Running<'_>, nothing: Option<&str>, rest: String, on: &mut (dyn FnMut(Update) + Send)) {
        match run.report.outcome {
            // No step ran: say so, then only the AI's questions and explanations.
            _ if nothing.is_some() => {
                let kept = no_claims(&not_about(&rest, &run.effects));
                // Words that claim nothing are said as they are: a chat gets no word about what was not done.
                let mut say = if kept.trim() == rest.trim() { rest } else { format!("{}{kept}", nothing.unwrap_or_default()) };
                if !run.report.reply.is_empty() && !run.report.reply.ends_with(' ') {
                    say.insert(0, ' ');
                }
                on(Update::Say(say.clone()));
                run.report.reply.push_str(&say);
            }
            // Only memory or settings tools ran: still no press that Hands did not run.
            _ => {
                let rest = match self.mode {
                    // No Hands task ran: tools such as MCP cannot prove what was asked on the screen. In Ask mode too,
                    // once a setting, a reminder or a note changed: "I did not change anything" is then untrue.
                    m if m == Mode::Act || run.acted => {
                        let kept = no_claims(&not_about(&journal_only(&rest, &run.report.ran), &run.effects));
                        // r33a: what PC orders did is said in Hands' own words.
                        let hands = run.pc_said.join(" ");
                        match (kept.trim() == rest.trim(), hands.is_empty()) {
                            (_, false) => format!("{hands} {}", kept.trim()).trim().to_string(),
                            (true, true) => rest,
                            (false, true) => format!("{} Nothing changed on the screen.", kept.trim()).trim().to_string(),
                        }
                    }
                    // Asked to act in Ask mode: nothing was done, whatever the AI says.
                    _ if run.spoken.is_empty() && (question(run.request) || !claims(&rest)) => rest,
                    _ => format!("In Ask mode I only answer.{}", no_claims(&not_about(&rest, &run.spoken))),
                };
                // What was opened first was said when it opened.
                let first = run.done_first.as_ref().map_or("", |d| &d.said);
                on(Update::Say(rest.strip_prefix(first).unwrap_or(&rest).to_string()));
                run.report.reply.push_str(&rest);
            }
        }
    }
}
