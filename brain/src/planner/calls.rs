//! Running each call of the AI's reply: which function does each tool, in which mode.

use super::*;

impl Planner {
    /// One call of the AI, handed to the function for its tool. `to`: the place on screen the person named for their
    /// private text, when this call writes there. A picture for the AI goes in `extra`.
    pub(super) async fn call_tool(
        &self,
        run: &mut Running<'_>,
        call: &crate::model::Call,
        to: Option<(Vec<String>, Vec<String>)>,
        extra: &mut Option<Msg>,
        on: &mut (dyn FnMut(Update) + Send),
    ) -> Flow {
        match call.name.as_str() {
            "find" | "web_search" | "find_files" | "search_memory" => on(Update::Activity("searching")),
            "read_file" | "read_clipboard" | "open_page" | "look" | "zoom" => on(Update::Activity("reading")),
            _ => {}
        }
        // r41: places given on a grid become pixels of the picture, for our own tools that take them.
        let mut call = call.clone();
        if let Some(p) = run
            .pic
            .as_ref()
            .filter(|_| self.eyes().on_grid() && ["act", "hold", "mark", "screenshot", "zoom"].contains(&call.name.as_str()))
        {
            if call.name == "act" && call.args["steps"].is_string() {
                call.args["steps"] = steps_of(&call.args);
            }
            super::look::in_pixels(&mut call.args, p);
        }
        let call = &call;
        match call.name.as_str() {
            "schedule" => self.schedule(call, on).await,
            n if run.blind && !self.kit.has(n) => Flow::Go(BLIND.into()),
            "act" if self.mode == Mode::Guide => {
                run.acted = true;
                let window = run.screen.as_ref().map(|s| s.window);
                on(Update::Guide { steps: Self::guide_areas(steps_of(&call.args), run.screen.as_ref()), window });
                Flow::Halt("The steps are shown to the person.".into())
            }
            "act" if self.mode == Mode::Act => {
                let args = match self.seen_places(run, &call.args).await {
                    Ok(a) => a,
                    Err(why) => return Flow::Go(why),
                };
                let how = Run { pic: run.pic.clone(), to, ..Run::default() };
                self.act_in(run, &args, how).await
            }
            "screenshot" if self.mode == Mode::Act => self.screenshot(&call.args, run.screen.as_ref(), run.pic.as_ref()).await,
            // Audit row 19: a text file the person asked for, written by Hands' checked file step.
            "write_file" if self.mode == Mode::Act => match write_step(&call.args, &self.kit) {
                Ok(a) => self.act_in(run, &a, Run::default()).await,
                Err(e) => Flow::Go(format!("{e} Nothing was written.")),
            },
            "hold" if self.mode == Mode::Act => match hold_step(
                &call.args,
                run.pic.as_ref(),
                self.settings["limits"]["hold_s"].as_u64().filter(|&s| s > 0).unwrap_or(60),
            ) {
                Ok(a) => self.act_in(run, &a, Run::default()).await,
                Err(e) => Flow::Go(format!("{e} Nothing was run.")),
            },
            "run_routine" if self.mode == Mode::Act => {
                self.routine(&call.args, &mut run.screen, &mut run.task, &mut run.report, run.request).await
            }
            // r35k: "how do i open task manager" is a question: Windows apps and settings wait, as PC orders do.
            "system_app" | "system_setting"
                if self.mode == Mode::Act && self.origin == Origin::Person && sc_core::pc::held_back(run.request) =>
            {
                Flow::Go(super::pc::HELD.into())
            }
            // r35p: opening or switching to a program needs no task window: with none seen, it is a PC order.
            // Only a program the rules know: "start recording" or "open a private window" stay Hands' own commands.
            "computer"
                if self.mode == Mode::Act
                    && run.screen.is_none()
                    && opens(&call.args)
                        .is_some_and(|(v, n)| sc_core::pc::orders(&format!("{v} {n}"), &super::pc::known_names()).is_some()) =>
            {
                let (what, name) = opens(&call.args).unwrap_or_default();
                self.pc_call(run, &serde_json::json!({"do": what, "name": name})).await
            }
            "computer" | "system_app" if self.mode == Mode::Act => {
                run.acted = true;
                self.computer(&call.args, &mut run.screen).await
            }
            // "track this parcel": the address was judged as any other the AI chose (`held_back`), and opens as a link.
            "pc" if self.mode == Mode::Act
                && self.origin.full(&self.settings)
                && call.args["do"] == "open"
                && call.args["name"].as_str().is_some_and(|n| n.starts_with("https://"))
                && super::privacy::looks_up(run.request) =>
            {
                let link = json!({"steps": [{"target": "nothing", "action": {"do": {"OpenLink": {"url": call.args["name"]}}}}]});
                self.act_in(run, &link, Run::default()).await
            }
            "pc" if self.mode == Mode::Act => self.pc_call(run, &call.args).await,
            "system_setting" if self.mode == Mode::Act => self.system_setting(run, call).await,
            "watch" if self.mode != Mode::Ask => watch(run, call, on),
            "look" if run.pictures && self.mode != Mode::Ask => self.look_call(run, call, extra).await,
            "find" => self.find_call(run, call).await,
            "zoom" if run.pictures && self.mode != Mode::Ask => {
                match self.zoom(&call.args, &mut run.pic, &mut run.report.cost).await {
                    Ok(m) => {
                        *extra = Some(m);
                        Flow::Go("The sharp crop follows.".into())
                    }
                    Err(e) => Flow::Go(e),
                }
            }
            // r33w: draws only, so it never counts as acting.
            "mark" if self.kit.has("mark") => {
                let controls = run.screen.as_ref().map_or(&[][..], |s| &s.controls[..]);
                let pic = run.pic.as_ref().map(|p| (p.source, p.width, p.height));
                let seen = crate::tools::Seen { window: run.screen.as_ref().map(|s| s.window), controls, pic };
                Flow::Go(self.kit.mark(&call.args, &seen))
            }
            // Kimi review 8, #2: a search that carries words from the screen, notes or files waits for a yes.
            "web_search" if self.kit.has("web_search") => {
                run.acted = true;
                Flow::Go(self.kit.run("web_search", &call.args, &self.cancel).await)
            }
            n if self.kit.has(n) => {
                run.acted = true;
                Flow::Go(self.kit.run(n, &call.args, &self.cancel).await)
            }
            n => Flow::Go(format!("There is no tool called {n} in this mode.")),
        }
    }

    /// Steps run by Hands in the task's window.
    pub(super) async fn act_in(&self, run: &mut Running<'_>, args: &Value, how: Run) -> Flow {
        match self.act(args, how, &mut run.screen, &mut run.task, &mut run.limits, &mut run.report, run.request).await {
            Flow::Go(why) => self.send_unread(run, why).await,
            f => f,
        }
    }

    /// SEC-003: saved only when the person's own words order it; the AI learns what really happened.
    async fn schedule(&self, call: &crate::model::Call, on: &mut (dyn FnMut(Update) + Send)) -> Flow {
        match self.kit.cleared("schedule", false, &call.args).await {
            Err(why) => Flow::Go(why),
            Ok(()) => {
                let done = Arc::new(OnceLock::new());
                on(Update::Schedule(call.args.clone(), done.clone()));
                Flow::Go(done.get().cloned().unwrap_or_else(|| "Nothing changed: the schedule could not be reached.".into()))
            }
        }
    }

    /// r25d: Hands runs it with fixed code and reads the value back; the window only keeps it in the task.
    async fn system_setting(&self, run: &mut Running<'_>, call: &crate::model::Call) -> Flow {
        run.acted = true;
        let phrase = call.args["phrase"].as_str().unwrap_or("");
        let window = run.screen.as_ref().map(|s| s.window);
        // Owner, 19 Dec: one the person's request names is theirs, so it goes outside the task (Full
        // asks nothing); one the AI chose stays in the task, where Hands always asks.
        // 0.0.5: under Full nothing is asked. What the PC itself does last runs on the person's own words, by the same rule
        // as a PC order (`pc_may`), and is left out without them.
        let mut theirs = persons_final(run.request, phrase);
        if self.origin.full(&self.settings) && is_final(phrase) {
            use sc_core::pc::{Heard, Known, Pc};
            let power = match sc_core::pc::heard(phrase, &Known::default(), None) {
                Some(Heard::Do(o)) => o.into_iter().find_map(|o| if let Pc::Power(p) = o { Some(p) } else { None }),
                _ => None,
            };
            theirs = match power {
                Some(p) => sc_core::pc::power_said(run.request, p),
                None if phrase.to_lowercase().contains("recycle") => empties_bin(run.request),
                None => theirs,
            };
            if !theirs {
                return Flow::Go(format!(
                    "Nothing was done: only the person's own plain words order \"{}\". Leave it out and go on with the rest of their order.",
                    clean(phrase)
                ));
            }
            if let Some(p) = power
                && let Some((said, _)) = self.pc_do(run, vec![Pc::Power(p)]).await
            {
                return Flow::Go(said);
            }
        }
        let sent = match theirs {
            true => self.desk.call(Cmd::Instant { text: phrase.into(), window: None }).await,
            false => self.hands(Cmd::Instant { text: phrase.into(), window }).await,
        };
        Flow::Go(match sent {
            Ok(Reply::Instant(Some(said))) => said,
            Ok(_) => format!("There is no fixed system command for \"{}\".", clean(phrase)),
            Err(e) => e,
        })
    }

    /// A picture of the window, or of the screen or a part of it the AI names.
    async fn look_call(&self, run: &mut Running<'_>, call: &crate::model::Call, extra: &mut Option<Msg>) -> Flow {
        let got = match call.args["screen"].as_str() {
            Some(s) => match self.screen_area(s).await {
                Ok((area, _)) => self.picture(area, 1440, false, "of the screen", &mut run.pic, &mut run.report.cost).await,
                Err(e) => Err(e),
            },
            None => self.look(run.screen.as_ref(), &mut run.pic, &mut run.report.cost).await,
        };
        match got {
            Ok(m) => {
                *extra = Some(m);
                Flow::Go("The picture follows.".into())
            }
            Err(e) => Flow::Go(e),
        }
    }

    /// Text in the window, also out of sight.
    async fn find_call(&self, run: &mut Running<'_>, call: &crate::model::Call) -> Flow {
        match (run.screen.as_mut(), call.args["text"].as_str().map(str::trim).filter(|t| !t.is_empty())) {
            (Some(s), Some(t)) => {
                let kind = serde_json::from_value(call.args["kind"].clone()).ok();
                match self.find_in(t, kind, call.args["within"].as_str(), s, true).await {
                    Ok(out) if out.is_empty() => {
                        Flow::Go(format!("Nothing called \"{}\" in this window, also out of sight.", clean(t)))
                    }
                    Ok(out) => Flow::Go(out),
                    Err(e) => Flow::Halt(e),
                }
            }
            _ => Flow::Go("Give the text to look for.".into()),
        }
    }

    /// The calls of one reply, in order: none when the same calls came twice already with nothing changed, none
    /// after a stop, each after its privacy question.
    pub(super) async fn run_calls(&self, run: &mut Running<'_>, answer: &Answer, on: &mut (dyn FnMut(Update) + Send)) -> Called {
        let mut results = Vec::new();
        // Not run, but its reread still meets the halts below: a lost screen stops here (review 11, #7).
        let repeat = run.same.1 == 2;
        if repeat {
            let now = self.reread(&mut run.screen, None, false).await;
            let no = format!(
                "Not run: you asked for exactly this twice already and nothing changed. Do something else, or ask the person one short question.{now}"
            );
            results = answer.calls.iter().map(|c| (c.id.clone(), no.clone())).collect();
        }
        let mut extra: Option<Msg> = None;
        let mut halt = None;
        let mut finished = false;
        for call in answer.calls.iter().filter(|_| !repeat) {
            if halt.is_none() && self.cancel.is_on() {
                halt = Some("Stopped.".to_string());
            }
            if halt.is_some() {
                results.push((call.id.clone(), "Not run: the task stopped before this.".into()));
                continue;
            }
            // The place on screen the person named for their private text, if this call writes there.
            let place = crate::tools::asked_out(run.request).filter(|_| call.name == "act");
            let there = place.as_ref().is_some_and(|w| goes_to(&call.name, &call.args, w, run.screen.as_ref()));
            // r35d: what a small AI may type is what it was given: the window, and what it read (notes, files, results).
            let mut seen = run.screen.as_ref().map_or(String::new(), |s| {
                let all = s.controls.iter().map(|c| format!("{} {}", c.name, c.value.as_deref().unwrap_or("")));
                format!("{} {}", s.title, all.collect::<Vec<_>>().join(" "))
            });
            for m in &run.req.msgs {
                match m {
                    Msg::User(parts) => parts.iter().for_each(|p| {
                        if let Part::Text(t) = p {
                            seen.push_str(t)
                        }
                    }),
                    Msg::Results(r) => r.iter().for_each(|(_, t)| seen.push_str(t)),
                    Msg::Assistant { .. } => {}
                }
                seen.push(' ');
            }
            if call.name == "act"
                && self.mode == Mode::Act
                && self.model.small()
                && let Some(why) = super::missing::made_up(run.request, &seen, &call.args)
            {
                results.push((call.id.clone(), why));
                continue;
            }
            if let Some(held) = self.held_back(run, call, there).await {
                results.push((call.id.clone(), held.into()));
                continue;
            }
            let flow = self.call_tool(run, call, place.filter(|_| there), &mut extra, on).await;
            let looked = match call.name.as_str() {
                "look" | "zoom" => extra.is_some(),
                "find" => run.screen.is_some() && call.args["text"].as_str().is_some_and(|t| !t.trim().is_empty()),
                _ => false,
            };
            if let Some(w) = run.report.sends_if.as_mut().filter(|_| looked) {
                w.looked = true;
            }
            run.tell_seen(on);
            match flow {
                // Spoken only after End says Done.
                Flow::Finished { say, said, .. } if answer.calls.len() == 1 => {
                    match still_to_do(&run.effects, &run.order, &run.was, &run.report.did, run.screen.as_ref())
                        .filter(|_| !run.told_journal)
                    {
                        Some(a) => {
                            run.told_journal = true;
                            results.push((call.id.clone(), format!("{said}{a}")));
                        }
                        None => {
                            run.closing = Some(say);
                            finished = true;
                        }
                    }
                }
                Flow::Finished { said, opened, turned, .. } => {
                    let now = self.reread(&mut run.screen, opened, turned).await;
                    results.push((call.id.clone(), said + &now));
                }
                Flow::Go(s) => results.push((call.id.clone(), s)),
                Flow::Halt(s) => {
                    results.push((call.id.clone(), s.clone()));
                    halt = Some(s);
                }
            }
            if let Some(steps) = run.report.which.take() {
                on(Update::Guide { steps, window: run.screen.as_ref().map(|s| s.window) });
            }
        }
        Called { results, extra, halt, finished }
    }
}

/// What the calls of one reply came to.
pub(super) struct Called {
    /// Each call's result for the AI, by call id.
    pub(super) results: Vec<(String, String)>,
    /// A picture for the AI, after the results.
    pub(super) extra: Option<Msg>,
    /// Why the task stops.
    pub(super) halt: Option<String>,
    /// Hands' closing sentence was taken: nothing is left to do.
    pub(super) finished: bool,
}

/// The app watches the task's window and says when it changes.
fn watch(run: &Running<'_>, call: &crate::model::Call, on: &mut (dyn FnMut(Update) + Send)) -> Flow {
    match run.screen.as_ref() {
        Some(s) => {
            let until = call.args["until"].as_str().unwrap_or("").trim().to_string();
            on(Update::Watch { window: s.window, title: s.title.clone(), until });
            Flow::Go(format!(
                "Watching \"{}\". Tell the person in one short sentence that you will say when it changes.",
                clean(&s.title)
            ))
        }
        None => Flow::Go("I cannot see a window to watch.".into()),
    }
}

/// r35p: a computer phrase that opens or switches to a program: the pc tool's verb and the name.
fn opens(args: &Value) -> Option<(&'static str, String)> {
    let p = args["phrase"].as_str()?.trim();
    let low = p.to_lowercase();
    let (verb, at) = [("open", "open "), ("open", "launch "), ("open", "start "), ("switch to", "switch to ")]
        .into_iter()
        .find(|(_, w)| low.starts_with(w))?;
    let name = p[at.len()..].trim();
    (!name.is_empty()).then(|| (verb, name.to_string()))
}
