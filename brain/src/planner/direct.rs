//! What runs without the AI: the person's own command, and steps the request names one by one.

use super::*;

impl Planner {
    /// The person's own command, done by Hands' fixed code. None: it ran or failed, and the task ends here.
    pub(super) async fn persons_command(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> Option<()> {
        // The person's own command acts in every mode, Guide and Ask included (refusal audit, row 6).
        // r33y: an agent's command too, sent in a task of its own so Hands' rules for a task's command hold: only the
        // window in front or the one named, and nothing only the person may ask for. If Hands says no, the AI tries.
        let agent = self.origin == Origin::Agent;
        let window = match agent {
            true => match self.agent_scope(run).await {
                Some(w) => Some(w),
                None => return Some(()),
            },
            false => run.bound,
        };
        if self.origin == Origin::Person || agent {
            let lost = |e: &str| e == TIMED_OUT || e == "Hands stopped." || e.starts_with("Could not reach Hands");
            // The person's own command acts in front, unless they named a window: then only there (review 16, #1).
            let done = match self.hands(Cmd::Instant { text: run.request.into(), window }).await.map(|r| r.opened().0) {
                Ok(Reply::Instant(None)) => None,
                Ok(Reply::Instant(Some(said))) => Some((said, None)),
                Err(_) if agent => None,
                // Outside Act the check is new (row 6): no Hands, or a refusal, means the AI answers instead.
                Err(_) if self.mode != Mode::Act => None,
                Err(e) if lost(&e) => {
                    let h = "I am not sure the command ran, so I did not try it again. Please check.".to_string();
                    Some((h.clone(), Some(h)))
                }
                Err(e) => {
                    let h = format!("I did not do that: {e}");
                    Some((h.clone(), Some(h)))
                }
                Ok(other) => {
                    let h = format!("Hands gave an unexpected answer: {other:?}");
                    Some((h.clone(), Some(h)))
                }
            };
            if let Some((said, halted)) = done {
                run.report.reply = said;
                run.report.halted = halted;
                on(Update::Say(run.report.reply.clone()));
                run.stage(on, "instant command");
                return None;
            }
        }

        Some(())
    }

    /// Words of the person's order that these steps do not stand for, looked for before anything is done.
    fn leaves_out(&self, run: &Running<'_>, steps: &[Value], s: &Screen) -> bool {
        // Files on disk have a check of their own (`proven::left_on_files`).
        let on_disk = steps.iter().any(|st| st["target"] == json!(Target::Nothing));
        if !self.model.small() || self.origin != Origin::Person || run.follow.is_some() || on_disk {
            return false;
        }
        // "write a polite reply in Body", "put today's date in Date": a text to make, not the words to type.
        let quoted = |t: &str| crate::effects::quoted(run.request).iter().any(|&(a, b)| run.request[a..b].contains(t));
        let mine = |t: &str| ["my ", "your ", "his ", "her ", "their ", "our "].iter().any(|w| t.to_lowercase().starts_with(w));
        let make = |e: &Effect| matches!(e, Effect::Write { text, .. } if (crate::effects::to_make(text) || mine(text)) && !quoted(text));
        if run.effects.iter().any(make) {
            return true;
        }
        let did: Vec<Did> = steps
            .iter()
            .filter_map(|st| {
                let action = serde_json::from_value::<Act>(st["action"].clone()).ok()?;
                let on = match serde_json::from_value::<Target>(st["target"].clone()).ok()? {
                    Target::Number(n) => s.controls.iter().find(|c| c.n == n)?.name.clone(),
                    _ => String::new(),
                };
                Some(Did { action, on, proof: sc_core::result::Proof::ResultChecked })
            })
            .collect();
        let also = proven::words(&format!("{} open", s.title));
        // "in sc board city Rome, then Save": the first part says more than where, and is work.
        let all = plan::cut(run.request);
        let place = |w: &String| {
            also.contains(w) || proven::SMALL.contains(&w.as_str()) || ["window", "page", "app"].contains(&w.as_str())
        };
        if all.len() > plan::clauses(run.request).len() && !proven::words(&all[0]).iter().all(place) {
            return true;
        }
        let seen = proven::Seen { screen: &s.controls, also: &also, unread: true, ..Default::default() };
        !proven::gaps(run.request, &did, &seen).left.is_empty()
    }

    /// r33y: the agent's task gets its window list now (the window named, else the one in front); that window. None:
    /// there is none, and the agent's words go on to the AI.
    async fn agent_scope(&self, run: &mut Running<'_>) -> Option<u64> {
        let w = run.bound.or_else(|| run.ws.iter().find(|w| w.front).map(|w| w.window));
        let id = super::screen::task_id();
        let scope = Cmd::Scope { task: id.clone(), window: w, reach: Reach::Listed, named: run.bound.is_some() };
        if w.is_none() || self.hands(scope).await.is_err() {
            return None;
        }
        *self.kit.scope.lock().expect("scope") = Some(id);
        w
    }

    /// Steps the request names one by one, run without the AI. Some(true): they did it all; None: the task ends here.
    pub(super) async fn direct_steps(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> Option<bool> {
        // r35a: "play X": the first result of the search just opened, by fixed steps.
        self.first_result(run, on).await?;
        // A request whose every part names one control on screen is run as checked steps without the AI (review 6,
        // #4): for a small model, which slips on numbers and order; for anyone, a rename in File Explorer (#17).
        // If Hands says no to a step, the AI gets the request with Hands' reason. A named button that is not
        // there is said, and nothing runs.
        let mut finished = false;
        // Only in Act (review 8, B16): Guide teaches and Ask reads, so neither runs steps by this route.
        let plain = match (self.mode, self.model.small()) {
            _ if run.follow.is_some() || !run.files.is_empty() => Some(run.effects.clone()),
            // r38b: "is wrap lines on?" switched it: a question runs no step.
            _ if run.asks() => None,
            // Nor do these steps know a value of another window, or what "close it" and "undo it" mean.
            _ if run.source.is_some() || self.model.small() && plan::follows(run.request) => None,
            // Nor a part they could not read: the list of steps does the whole order.
            _ if self.model.small()
                && plan::clauses(run.request).len() > 1
                && (plan::clauses(run.request).len() > run.effects.len() || !crate::effects::unparsed(&run.named).is_empty()) =>
            {
                None
            }
            (Mode::Act, _) if matches!(run.effects.as_slice(), [Effect::File(_)]) => Some(run.effects.clone()),
            (Mode::Act, true) => crate::effects::asked_all(&run.named),
            (Mode::Act, false) => Some(run.effects.clone()).filter(|e| matches!(e.as_slice(), [Effect::Rename { .. }])),
            _ => None,
        };
        // The window is named before any step, also when direct steps finish the task (review 9, #10).
        if let Some(t) = run.screen.as_ref().map(|s| clean(&s.title)) {
            run.target.clone_from(&t);
            on(Update::Target(t));
        }
        // File actions run with no window too (r39zi).
        let none = Screen::none();
        let on_disk = !run.effects.is_empty() && run.effects.iter().all(|e| matches!(e, Effect::File(_)));
        if let (Some(plain), Some(s)) = (plain, run.screen.as_ref().or(on_disk.then_some(&none))) {
            match direct(&plain, s) {
                // The steps would leave words of the order undone ("later", "in bold"): the AI reads all of it.
                Ok(steps) if self.leaves_out(run, &steps, s) => {}
                Ok(steps) => {
                    let (mut steps, mut left) = (steps, &plain[..]);
                    let flow = loop {
                        let (did, unseen, all) = (run.report.did.len(), run.report.unseen.len(), steps.len());
                        // The texts are looked at once before the button that finishes the work.
                        let look = finish_after_text(&steps, run.screen.as_ref());
                        let args = json!({ "steps": &steps[..look.as_ref().map_or(all, |l| l.0)] });
                        let (screen, task) = (&mut run.screen, &mut run.task);
                        let flow =
                            self.act(&args, Run::default(), screen, task, &mut run.limits, &mut run.report, run.request).await;
                        // r42: a press nobody saw work ends the list for a fresh look; the steps after it are still asked for.
                        let ran = run.report.did.len() - did;
                        left = left.get(ran..).filter(|_| all == left.len()).unwrap_or(&[]);
                        let looked = look.filter(|l| l.0 == ran && matches!(flow, Flow::Go(_)));
                        if let Some((_, button)) = &looked
                            && let Some(name) = by_parts::not_shown(run)
                        {
                            let why = format!("I do not see my text in {}. {}", clean(&name), self.not_pressed(run, button));
                            break Flow::Halt(why);
                        }
                        match run.screen.as_ref().map(|s| direct(left, s)) {
                            Some(Ok(next))
                                if matches!(flow, Flow::Go(_))
                                    && (looked.is_some() || run.report.unseen.len() > unseen)
                                    && !left.is_empty() =>
                            {
                                steps = next;
                            }
                            _ => break flow,
                        }
                    };
                    match flow {
                        Flow::Halt(why) | Flow::Finished { said: why, .. } => {
                            run.report.halted = Some(why);
                            finished = true;
                        }
                        Flow::Go(why) => {
                            let fresh = run.screen.as_ref().map_or(&[][..], |s| &s.controls[..]);
                            if crate::effects::missing(&run.effects, &run.order, &run.was, &run.report.did, fresh).is_empty() {
                                finished = true;
                            } else if !run.files.is_empty() {
                                // r39l: these are the whole order: what Hands could not do is said.
                                run.report.halted = Some(format!("I could not do it all. {}", small::why(&why)));
                                finished = true;
                            } else if let Some(Msg::User(parts)) = run.req.msgs.last_mut() {
                                parts.push(Part::Text(format!("These steps were tried first:\n{why}")));
                            }
                        }
                    }
                }
                // r37a: a fixed path never ends what the AI could do: in Act it goes on to the AI with the note.
                Err(Some(say)) if self.mode == Mode::Act => {
                    if let Some(Msg::User(parts)) = run.req.msgs.last_mut() {
                        parts.push(Part::Text(format!(
                            "\n(Fixed steps found: {say} A name may be misheard: look at the window.)"
                        )));
                    }
                }
                Err(Some(say)) => {
                    run.report.reply = say;
                    on(Update::Say(run.report.reply.clone()));
                    return None;
                }
                Err(None) => {
                    // r38a: a follow-up fixed steps cannot do ("do it again" where the box has another name).
                    if run.follow.is_some()
                        && let Some(Msg::User(parts)) = run.req.msgs.last_mut()
                    {
                        let todo: Vec<String> = plain.iter().map(|e| e.todo(false)).collect();
                        parts.push(Part::Text(format!("\n(This follows the last order. To do here: {}.)", todo.join(", then "))));
                    }
                }
            }
        }
        Some(finished)
    }
}

/// Where the first button that finishes something stands behind a text of these steps, and its name.
fn finish_after_text(steps: &[Value], s: Option<&Screen>) -> Option<(usize, String)> {
    let act = |st: &Value| serde_json::from_value::<Act>(st["action"].clone()).ok();
    let text = |st: &Value| matches!(act(st), Some(Act::Do(Action::SetText(_) | Action::Append(_))));
    let from = steps.iter().position(text)?;
    steps.iter().enumerate().skip(from + 1).find_map(|(i, st)| {
        let Ok(Target::Number(n)) = serde_json::from_value::<Target>(st["target"].clone()) else { return None };
        let name = s?.controls.iter().find(|c| c.n == n)?.name.clone();
        (matches!(act(st), Some(Act::Do(Action::Press))) && by_parts::finishes(&name)).then_some((i, name))
    })
}
