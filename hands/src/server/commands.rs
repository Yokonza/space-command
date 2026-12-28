//! Instant commands: the person's own short orders ("scroll down", "click 4", "open Paint") done at once.

use super::*;
use crate::journal_undo::Rest;

/// What an instant command said, and the window it proved.
type Said = Result<(Option<String>, Option<u64>), String>;

impl Hands {
    /// The one app a person means, or why not: the one index of what can be opened (r33b).
    pub(super) fn find_app(&mut self, said: &str) -> Result<App, String> {
        crate::pc::find(&self.pc, said).map_err(|near| match near.as_slice() {
            [] => format!("\"{said}\" is not on this PC"),
            many => format!("several apps match: {}", many.join(", ")),
        })
    }

    /// `None`: not an instant command, or nothing clear to act on, so the AI takes it (review 12).
    /// Also the window an Open or Switch proved, when it was seen.
    /// `scope`: the task it is sent in, whose windows alone it may use (review 19).
    pub(super) fn instant(
        &mut self,
        text: &str,
        given: Option<u64>,
        scope: Option<&str>,
    ) -> Result<(Option<String>, Option<u64>), String> {
        let Some(cmd) = parse(text) else {
            if given.is_none() && scope.is_none() {
                let (programs, profiles) = crate::pc::known(&self.pc);
                let titles = windows().into_iter().filter(|w| !w.ours).map(|w| w.title).collect();
                let known = sc_core::pc::Known { programs, profiles, windows: titles };
                match crate::plain::read(text, &known, &|_| false) {
                    Some(crate::plain::Plain::Do(parts)) => return self.instant_each(parts, &known),
                    // The scheduler had nothing that waits: the last seconds of one are counted here.
                    Some(crate::plain::Plain::Cancel(_)) => {
                        return Ok((Some(crate::pc::power::order(sc_core::pc::Power::Cancel).said), None));
                    }
                    _ => {}
                }
            }
            // r33x: a request for the AI is newer than the last scroll: "again" no longer means that.
            crate::instant::forget();
            return Ok((None, None));
        };
        // "again", "a bit more": the last scroll, volume or zoom within 15 s; nothing then, so the AI takes it.
        let cmd = match cmd {
            Cmd1::Again(amount) => match crate::instant::again(amount) {
                Some(c) => c,
                None => return Ok((None, None)),
            },
            c => {
                crate::instant::remember(&c);
                c
            }
        };
        // Shown numbers last until the next order: only "click N" and "more numbers" still use them.
        if !matches!(cmd, Cmd1::ClickNumber(_) | Cmd1::ShowNumbers(true)) {
            self.numbers = None;
        }
        // The person's own command (not sent in a task) acts in every mode (refusal audit, row 6); its words are
        // theirs. One sent in a task is the AI's: no words, today's rules.
        if scope.is_some() {
            self.may_act()?;
        }
        if let Some(r) = self.instant_own(&cmd, given, scope) {
            return r;
        }
        // Settings act on the PC, not in a window (r25d). Full skips the question only for the person's own.
        if let Cmd1::System(s) = &cmd {
            let full = self.settings.trust == sc_core::rules::Trust::Full;
            let mut ask = asker_text(self.tell.clone());
            return crate::system_settings::run(s, full, scope.is_none(), &mut ask).map(|r| (Some(r), None));
        }
        // The sound is the PC's, as the volume is: a mute key needs a window in front that takes keys (r35u).
        if let Cmd1::Mute(want) = cmd {
            return crate::system_settings::mute(want).map(|r| (Some(r), None));
        }
        let asked = if scope.is_none() { text } else { "" };
        let target = self.instant_target(&cmd, given, scope);
        // Windows gives a media key to what plays, not to the window in front: none there, or one on the Never touch
        // list, is no reason to leave the person's own "pause" undone (28 Dec).
        if let Cmd1::Keys(k @ ("playpause" | "nexttrack" | "prevtrack")) = cmd
            && given.is_none()
            && scope.is_none()
            && !matches!(target, Ok(Some(_)))
        {
            return match crate::input::keys(k, &|| true) {
                Ok(()) => Ok((Some(if k == "playpause" { PLAY_PAUSE } else { "Done" }.into()), None)),
                Err(_) => Err("Windows did not take the key".into()),
            };
        }
        let Some(window) = target? else { return Ok((None, None)) };
        // Kept for "undo that" once it was done (point 3).
        let window_order = matches!(cmd, Cmd1::Close | Cmd1::Minimise | Cmd1::Maximise);
        let mut keep = None;
        let (at, action, done) = match cmd {
            Cmd1::Keys("playpause") => (Where::Focus, Action::Keys("playpause".into()), PLAY_PAUSE),
            Cmd1::Keys(k) => (Where::Focus, Action::Keys(k.into()), "Done"),
            // Tab, history and reload keys only where they mean that (point 1).
            Cmd1::Nav(nav) => {
                let exe = windows().into_iter().find(|w| w.window == window).map(|w| w.program).unwrap_or_default();
                match crate::instant::keys_for(nav, &exe) {
                    Ok(k) => {
                        if nav == crate::instant::Nav::CloseTab && k == "ctrl+w" && is_browser(&exe) {
                            keep = Some(undo_keys(window, "closed a tab", "ctrl+shift+t"));
                        }
                        (Where::Focus, Action::Keys(k.into()), "Done")
                    }
                    Err(why) => return Ok((Some(why), None)),
                }
            }
            Cmd1::Press(k) => (Where::Focus, Action::Keys(k), "Pressed"),
            Cmd1::Type(t) => {
                // Never the words: this is kept on disk, and they may be a password.
                keep = Some(undo_keys(window, "typed what you said", "ctrl+z"));
                (Where::Focus, Action::Type(t), "Typed")
            }
            Cmd1::Scroll(clicks) => {
                let a = area(window);
                let at = [(a[0] + a[2]) / 2, (a[1] + a[3]) / 2];
                (Where::Point(at), Action::Wheel { at, clicks }, "Scrolled")
            }
            Cmd1::ClickNumber(n) => {
                if let Some(told) = self.numbers_check(window, n)? {
                    return Ok((Some(told), None));
                }
                let Some(c) = self.instant_numbered(window, n)? else { return Ok((None, None)) };
                self.numbers = None;
                click_control(&c, self.reads.get(&window).map_or(&[], |r| &r.1))
            }
            Cmd1::ShowNumbers(more) => return self.show_numbers(window, more).map(|r| (Some(r), None)),
            Cmd1::HideNumbers => {
                let _ = self.tell.send(Event::Numbers { marks: vec![] });
                return Ok((Some("Done".into()), None));
            }
            Cmd1::ClickName(name) => {
                self.see()?;
                let all = self.reader.read(window, READ_LIMIT).map_err(|e| say(&e))?;
                let Some(c) = one_named(&all, &name) else { return Ok((None, None)) };
                click_control(c, &all)
            }
            Cmd1::Open(app) => return self.instant_open(&app, asked, &mut asker(self.tell.clone())),
            Cmd1::Switch(name) => return self.instant_switch(&name, asked, scope),
            Cmd1::App(skill) => return self.instant_app(&skill, given, scope),
            Cmd1::System(_)
            | Cmd1::Mute(_)
            | Cmd1::Again(_)
            | Cmd1::Undo
            | Cmd1::Record { .. }
            | Cmd1::StopRecording
            | Cmd1::Help
            | Cmd1::Dictate(_) => {
                return Ok((None, None)); // done above
            }
            Cmd1::Minimise => {
                keep = Some(undo_window(window, "minimised a window"));
                (Where::Window, Action::Window(WindowAction::Minimise), "Done")
            }
            Cmd1::Maximise => {
                keep = Some(undo_window(window, "maximised a window"));
                (Where::Window, Action::Window(WindowAction::Maximise), "Done")
            }
            Cmd1::Close => {
                if let Some(w) = windows().into_iter().find(|w| w.window == window).filter(|w| !w.program.is_empty()) {
                    let name = Path::new(&w.program).file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
                    keep = Some((format!("closed {name}"), crate::journal_undo::Undo::Reopen { program: w.program.into() }));
                }
                (Where::Window, Action::Window(WindowAction::Close), "Closed")
            }
            Cmd1::Screenshot | Cmd1::Capture(_) => return self.instant_capture(cmd, window, scope),
        };
        // A quick order that is exactly these keys names them, so it never asks (sc_core::instant::asked_for_keys).
        let named = match &action {
            Action::Keys(k) if !asked.is_empty() => format!("{asked}; {}", sc_core::instant::asked_for_keys(k)),
            _ => asked.to_string(),
        };
        let r = self.instant_act(window, at, action, done, &named);
        // A close that left the window (it asks to save) is not "undone" by a second copy (r33rg). Typing is kept as sent:
        // in a box that had text already nothing is seen for sure.
        if let (Ok((Some(told), _)), Some((what, mut how))) = (&r, keep)
            && (told == done || !window_order)
        {
            if let crate::journal_undo::Undo::Keys { keys, text, .. } = &mut how
                && keys == "ctrl+z"
            {
                *text = self.settled_text(window).map(|t| hash(&t));
            }
            crate::journal_undo::push(what, how);
        }
        r
    }

    /// Several orders of one breath ("mute and lock"), one after another. One that fails does not hold up the rest, and the
    /// whole is then no success.
    fn instant_each(&mut self, parts: Vec<crate::plain::Part>, known: &sc_core::pc::Known) -> Said {
        let (mut said, mut failed) = (vec![], false);
        for p in parts {
            let r = match sc_core::pc::heard(&p.order, known, None) {
                Some(sc_core::pc::Heard::Do(orders)) => {
                    for o in &orders {
                        if let Reply::Pc(d) = self.pc_order(o) {
                            failed |= !d.done;
                            said.push(d.said);
                        }
                    }
                    continue;
                }
                _ => self.instant(&p.order, None, None),
            };
            match r {
                Ok((Some(s), _)) => said.push(s),
                Ok((None, _)) => {
                    failed = true;
                    said.push(format!("I could not do \"{}\"", p.order));
                }
                Err(e) => {
                    failed = true;
                    said.push(e);
                }
            }
        }
        let all: String = said.iter().map(|s| format!("{}. ", s.trim_end_matches('.'))).collect();
        if failed { Err(format!("not all of it. {}", all.trim_end())) } else { Ok((Some(all.trim_end().into()), None)) }
    }

    /// Orders that are not about one window's keys: the list, "undo that", recording. Recording and undo are only ever
    /// the person's own order, never a page's words or the AI's idea (point 4).
    fn instant_own(&mut self, cmd: &Cmd1, given: Option<u64>, scope: Option<&str>) -> Option<Said> {
        let own = |r: Result<String, String>| Some(r.map(|s| (Some(s), None)));
        match cmd {
            Cmd1::Help => own(Ok(sc_core::instant::help())),
            Cmd1::Dictate(_) => own(Err("dictation starts from Space Command itself, by voice or in its bar".into())),
            Cmd1::Undo | Cmd1::Record { .. } | Cmd1::StopRecording if scope.is_some() || given.is_some() => {
                own(Err("only the person can ask for that, so I did nothing".into()))
            }
            Cmd1::Record { window: true, mic } => match self.instant_target(cmd, None, None) {
                Ok(Some(w)) => own(crate::record::start(Some(w), *mic, Box::new(Vec::new))),
                Ok(None) => own(Err("there is no window in front to record".into())),
                Err(e) => own(Err(e)),
            },
            // The never-touch list counts in a video as in a screenshot (r33rg).
            Cmd1::Record { window: false, mic } => {
                let list = self.settings.blocked_programs.clone();
                let blocked = move || {
                    let never = |w: &Win| sc_core::rules::never_touch(&list, &w.program, &w.title).is_some();
                    windows().into_iter().filter(never).map(|w| w.area).collect()
                };
                own(crate::record::start(None, *mic, Box::new(blocked)))
            }
            Cmd1::StopRecording => own(crate::record::stop()),
            Cmd1::Undo => own(self.instant_undo()),
            _ => None,
        }
    }

    /// "Undo that": the last thing done, brought back, and said what (point 3). Never asks: it is the person's order.
    fn instant_undo(&mut self) -> Result<String, String> {
        let r = match crate::journal_undo::newest() {
            // It leaves the list only after it was brought back (r42).
            Some(e) => crate::journal_undo::settle(&e, self.undo_all(&e)),
            None => Ok("I did nothing in the last hour that I can undo".into()),
        };
        let also = crate::journal_undo::damaged();
        r.map(|s| s + also).map_err(|s| s + also)
    }

    fn undo_all(&mut self, e: &crate::journal_undo::Entry) -> Result<String, (String, Rest)> {
        use crate::journal_undo::{Entry, Undo};
        if let Some(r) = crate::journal_undo::bring_back(e) {
            return r;
        }
        match &e.undo {
            // r33x: one order that did many ("close everything", three tabs): all of it, newest first.
            Undo::Many(all) => {
                let mut bad = vec![];
                for (i, u) in all.iter().rev().enumerate() {
                    let one = Entry { undo: u.clone(), ..e.clone() };
                    match crate::journal_undo::bring_back(&one).unwrap_or_else(|| self.undo_one(&one)) {
                        Err((why, Rest::Wait)) if i == 0 => return Err((why, Rest::Wait)),
                        Err((why, Rest::Wait)) => bad.push((why, Rest::Again(Box::new(u.clone())))),
                        Err(b) => bad.push(b),
                        Ok(_) => {}
                    }
                }
                let opened = all.iter().any(|u| matches!(u, Undo::Reopen { .. } | Undo::Order(sc_core::pc::Pc::Open { .. })));
                let lost = if opened { " What was not saved in them is not back." } else { "" };
                crate::journal_undo::together(&e.what, all.len(), bad).map(|said| format!("{said}.{lost}"))
            }
            _ => self.undo_one(e),
        }
    }

    /// One step of an undo done by a window.
    fn undo_one(&mut self, e: &crate::journal_undo::Entry) -> Result<String, (String, Rest)> {
        use crate::journal_undo::Undo;
        let no = |why: String| (why, Rest::Never);
        // What did not work now may on another try.
        let failed = |why: String| (why, Rest::Again(Box::new(e.undo.clone())));
        let same = |w: u64, who: &Option<(u32, u32, u64)>| who.is_some() && identity(w) == *who;
        // r33x: a PC order takes it back as the person's PC orders are done, and is not put on the stack itself.
        if let Undo::Order(o) = &e.undo {
            if let sc_core::pc::Pc::Close { what: sc_core::pc::What::App(a), .. } = o {
                let age = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
                if let Some(why) = crate::pc::back::in_use(a, age.saturating_sub(e.at), crate::pc::window_count(&self.pc, a)) {
                    return Err(no(why));
                }
            }
            let Reply::Pc(d) = self.pc_run(o, false) else { unreachable!() };
            return match (d.done, o) {
                (true, sc_core::pc::Pc::Open { .. }) => {
                    Ok(format!("{} again. What was not saved in it is not back", d.said.trim_end_matches('.')))
                }
                (true, _) => Ok(format!("Took it back: {}", d.said.trim_end_matches('.'))),
                (false, _) => Err(failed(d.said)),
            };
        }
        if let Undo::Typed { .. } = &e.undo {
            return self.typing_back(e);
        }
        // The person's "undo that" names exactly what it brings back, so it never asks first.
        let asked = match &e.undo {
            Undo::Keys { keys, .. } => format!("undo that; {}", sc_core::instant::asked_for_keys(keys)),
            Undo::Restore { window, .. } | Undo::Placed { window, .. } => {
                format!("undo that; switch to {}", window_title(*window))
            }
            Undo::Reopen { program } => format!("undo that; open {}", program.display()),
            Undo::Control { place, .. } => format!("undo that; put back {}", place.name),
            _ => "undo that".into(),
        };
        let mut t = self.instant_task(&asked).map_err(failed)?;
        let (window, at, action) = match &e.undo {
            Undo::Keys { window, who, keys, title, text } if same(*window, who) => {
                if front() != *window {
                    return Err((
                        format!("I {}, but that window is not in front now. Bring it to the front and say it again", e.what),
                        Rest::Wait,
                    ));
                }
                // r35c: Ctrl+W closes the tab in front: only the one this order opened, never one the person went to since.
                if !crate::pc::back::same_tab(title, &crate::reader::window_title(*window)) {
                    return Err((
                        format!("I {}, but another tab is in front now. Go back to that tab and say it again", e.what),
                        Rest::Wait,
                    ));
                }
                // Ctrl+Z takes back the newest typing, which may be the person's own since: they decide. Only read once
                // the window is in front: a box out of front reads as nothing and is not "changed".
                if text.is_some() && self.focus_text(*window).map(|t| hash(&t)) != *text {
                    return Err(no(CHANGED.into()));
                }
                (*window, Where::Focus, Action::Keys(keys.clone()))
            }
            Undo::Restore { window, who } if same(*window, who) => (*window, Where::Window, Action::Window(WindowAction::Front)),
            // r37a: a control a task changed, put back in its own window, only while that window is in front.
            Undo::Control { window, who, place, back } if same(*window, who) => {
                if front() != *window {
                    return Err((
                        format!("I {}, but that window is not in front now. Bring it to the front and say it again", e.what),
                        Rest::Wait,
                    ));
                }
                let at = Where::Control(place.clone());
                let action = match back {
                    // r39b: words the person typed there since are never overwritten.
                    crate::journal_undo::Back::Text(Some((was, set))) => {
                        let now = self.text_at(*window, at.clone());
                        if now.is_none_or(|t| !crate::act::still_ours(&t, set, &place.name)) {
                            return Err(no(format!("I {}, but its text changed since, so I left it as it is", e.what)));
                        }
                        Action::SetText(was.clone())
                    }
                    crate::journal_undo::Back::Text(None) => {
                        return Err(no(format!("I {}, but I did not keep the text it had, so I cannot put it back", e.what)));
                    }
                    crate::journal_undo::Back::Switch(on) => Action::SetSwitch(*on),
                };
                (*window, at, action)
            }
            // r33x: put back where and as it was without taking the front; then what was in front comes back.
            Undo::Placed { window, who, show, rect, before } if same(*window, who) => {
                crate::pc::put_back(*window, *show, *rect);
                let b = Some(*before).filter(|&b| b != 0 && windows().iter().any(|x| x.window == b));
                match b {
                    Some(b) => (b, Where::Window, Action::Window(WindowAction::Front)),
                    None => return Ok(format!("Undid it: I had {}", e.what)),
                }
            }
            Undo::Reopen { program } => {
                let app = path_app(&program.to_string_lossy()).ok_or(no("that program is not on this PC any more".into()))?;
                let r = t.open_app(Some(1), &app, true, true, &mut asker(self.tell.clone())).map_err(|e| failed(disk(e)))?;
                let done = format!("Opened {} again. What was not saved in it is not back", app.name);
                return said(r, &done).map(|s| s.unwrap_or_default()).map_err(failed);
            }
            _ => return Err(no(format!("I {}, but that window is gone, so I cannot undo it", e.what))),
        };
        // The window it brings back is the one the person asked for: no question before it takes the front.
        t.allowed.push(window);
        let expect = match (&e.undo, &action) {
            (Undo::Control { .. }, Action::SetText(t)) => Expect::TextIs(t.clone()),
            (Undo::Control { .. }, Action::SetSwitch(on)) => Expect::SwitchIs(*on),
            _ => Expect::Nothing,
        };
        let step = Step { action, expect };
        let before = matches!(e.undo, Undo::Keys { .. }).then(|| (self.focus_text(window), window_title(window)));
        let r = t.act_n(1, window, &at, &step, &mut asker(self.tell.clone())).map_err(|e| failed(disk(e)))?;
        let r = t.only_sent(r);
        // Keys promise nothing: it is undone when the text or the tab is seen to change.
        if let (Some(before), Undo::Keys { keys, .. }, StepResult::Seen(_)) = (before, &e.undo, &r) {
            let until = std::time::Instant::now() + Duration::from_millis(600);
            while (self.focus_text(window), window_title(window)) == before {
                if std::time::Instant::now() > until {
                    let why = if before.0.is_some() { "but saw no change" } else { "but I cannot see here whether it worked" };
                    return Ok(format!("I pressed {keys} to take it back, {why}"));
                }
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        // Front brings back a minimised window; a maximised one is put back to its normal size too.
        if matches!(e.undo, Undo::Restore { .. }) && matches!(r, StepResult::Seen(_)) {
            restore_size(window);
        }
        said(r, &format!("Undid it: I had {}", e.what)).map(|s| s.unwrap_or_default()).map_err(failed)
    }

    /// The window an instant command acts in: a task's own, or the person's in front. None: nothing clear to act on.
    fn instant_target(&mut self, cmd: &Cmd1, given: Option<u64>, scope: Option<&str>) -> Result<Option<u64>, String> {
        if let Some(t) = scope {
            self.scoped(t, given)?;
        }
        let known = &self.given;
        let same = |w| windows().iter().any(|x| x.window == w) && known.get(&w).is_some_and(|&id| identity(w) == Some(id));
        let window = instant_window(given, front(), same)?;
        if given.is_some() && outside(cmd) {
            return Err("a task's command acts only in its own window, so I did not take a screenshot of the whole screen".into());
        }
        // The person's own order that is about no window in front works with none open, and with any there (28 Dec: "take
        // a screenshot" typed in our window on an empty desktop went to the AI).
        if given.is_none() && scope.is_none() && windowless(cmd) {
            return Ok(Some(window));
        }
        if window == 0 {
            return match cmd {
                Cmd1::Capture(_) if scope.is_none() => Err("there is no window open to take a picture of".into()),
                _ => Ok(None),
            };
        }
        // The person's own setting wins over their order, and says so.
        if let Some(entry) = windows().iter().find(|w| w.window == window).and_then(|w| self.never(w)) {
            return Err(sc_core::rules::never_touch_refusal(entry));
        }
        Ok(Some(window))
    }

    /// "open Paint": the app the person means, opened and seen.
    fn instant_open(&mut self, app: &str, asked: &str, ask: crate::act::Ask) -> Result<(Option<String>, Option<u64>), String> {
        if !asked.is_empty() {
            return self.person_open(app);
        }
        let Ok(app) = self.find_app(app) else { return Ok((None, None)) };
        let mut t = self.instant_task(asked)?;
        // Only the person's own words name the program; one sent in a task is the AI's (no words).
        let r = t.open_app(Some(1), &app, !asked.is_empty(), true, ask).map_err(disk)?;
        let opened = t.opened.filter(|_| matches!(r, StepResult::Seen(_)));
        Ok((said(r, "Opened")?, opened))
    }

    /// The person's own "open X" (r33b): the one place for PC orders, never asked about. A program comes to the
    /// front when it runs, else starts; a site opens in the browser and profile they used last. Neither: the AI's.
    fn person_open(&mut self, what: &str) -> Result<(Option<String>, Option<u64>), String> {
        use sc_core::pc::{Pc, Place, What};
        let found = crate::pc::find(&self.pc, what);
        let thing = match &found {
            Err(near) if near.is_empty() && crate::pc::is_site(what) => What::Site(what.into()),
            Err(near) if near.is_empty() => return Ok((None, None)),
            _ => What::App(what.into()),
        };
        let Reply::Pc(d) = self.pc_order(&Pc::Open { what: thing, place: Place::default() }) else { unreachable!() };
        let window = found.ok().and_then(|a| crate::pc::running_window(&a));
        if d.done { Ok((Some(d.said), window)) } else { Err(d.said) }
    }

    /// Titles are served under Nothing too, so Switch reads titles only, never controls (parent's rule, r10a3).
    fn instant_switch(&mut self, name: &str, asked: &str, scope: Option<&str>) -> Result<(Option<String>, Option<u64>), String> {
        let found: Vec<Win> = windows().into_iter().filter(|w| sc_core::rules::title_names(&w.title, name)).collect();
        let [w] = found.as_slice() else { return Ok((None, None)) };
        // A task brings forward only a window of its own (review 19, #1).
        if let Some(t) = scope {
            self.scoped(t, Some(w.window))?;
        }
        let mut t = self.instant_task(asked)?;
        let step = Step { action: Action::Window(WindowAction::Front), expect: Expect::Nothing };
        let r = t.act_n(1, w.window, &Where::Window, &step, &mut asker(self.tell.clone())).map_err(disk)?;
        let opened = matches!(r, StepResult::Seen(_)).then_some(w.window);
        Ok((said(r, "Switched")?, opened))
    }

    /// A system app the person asked for ("set an alarm for 7"), done on its own task.
    fn instant_app(
        &mut self,
        skill: &crate::system_apps::Skill,
        given: Option<u64>,
        scope: Option<&str>,
    ) -> Result<(Option<String>, Option<u64>), String> {
        // A task acts only in its own windows; an app the person already has open is theirs (review r25c #4).
        if let Some(task) = scope
            && let Some(w) = crate::system_apps::open_for(skill)
        {
            self.scoped(task, Some(w))?;
        }
        let person = given.is_none() && scope.is_none();
        let mut t = self.app_task(person)?;
        let r = crate::system_apps::run(skill, &mut t, person, &mut asker(self.tell.clone()));
        // Clock's 12-hour alarm box was not as expected: nothing is left open, the AI takes it.
        if matches!(&r, Err(e) if e == crate::system_apps::FOR_THE_AI) {
            return Ok((None, None));
        }
        Ok((Some(r?), t.opened))
    }

    /// The task a system app runs on.
    pub(super) fn app_task(&self, person: bool) -> Result<Task, String> {
        let mut t = self.task(&format!("app-{}", n_ms()), "System app", 200)?;
        if person {
            person_here(&mut t, self.settings.trust);
        }
        Ok(t)
    }

    /// r25b: saved as a PNG and put on the clipboard. "This window" and a control are in the window acted on.
    fn instant_capture(&mut self, cmd: Cmd1, window: u64, scope: Option<&str>) -> Result<(Option<String>, Option<u64>), String> {
        let area = match cmd {
            Cmd1::Capture(Capture::Window { window: None, title: Some(t) }) if t == crate::instant::BROWSER => {
                let w = windows().into_iter().find(|w| is_browser(&w.program)).ok_or("no browser window is open")?;
                Capture::Window { window: Some(w.window), title: None }
            }
            Cmd1::Capture(Capture::Window { window: None, title: None }) => Capture::Window { window: Some(window), title: None },
            Cmd1::Capture(Capture::Control { window: None, name }) => Capture::Control { window: Some(window), name },
            Cmd1::Capture(a) => a,
            _ => Capture::Screen,
        };
        let snip = matches!(area, Capture::Control { .. });
        match self.capture(&area, None, None, scope.is_none()) {
            Ok(Reply::Captured { path, .. }) => {
                Ok((Some(format!("Saved a screenshot at {path}. It is on the clipboard too")), None))
            }
            // "snip <name>" with no such control there is for the AI to find.
            Err(e) if snip && e.starts_with("I found no single control") => Ok((None, None)),
            Err(e) => Err(e),
            Ok(_) => Ok((None, None)),
        }
    }

    /// Does a plain instant command in `window` as a one-step task, and checks what it can: typed text, the mute.
    fn instant_act(
        &mut self,
        window: u64,
        at: Where,
        action: Action,
        done: &str,
        asked: &str,
    ) -> Result<(Option<String>, Option<u64>), String> {
        // Typing into an empty box can be checked: the box then holds exactly that text.
        let empty = matches!(action, Action::Type(_)) && self.focus_text(window).is_some_and(|t| t.is_empty());
        let expect = match &action {
            Action::Type(t) if empty => Expect::TextIs(t.clone()),
            _ => Expect::Nothing,
        };
        let mut t = self.instant_task(asked)?;
        let result = t.act_n(1, window, &at, &Step { action, expect }, &mut asker(self.tell.clone())).map_err(disk)?;
        let told = said(t.only_sent(result), done)?;
        Ok((told, None))
    }

    /// The text of the box that has the keys. None: it has none, or the person set what it may see to Nothing.
    fn focus_text(&mut self, window: u64) -> Option<String> {
        self.text_at(window, Where::Focus)
    }

    /// The same for the box at `at`.
    fn text_at(&mut self, window: u64, at: Where) -> Option<String> {
        if self.settings.send_screen == SendScreen::Never {
            return None;
        }
        let text = move |ui: &crate::reader::Ui| ui.locate(window, &at).and_then(|(c, e)| crate::act::text_of(&e, c.seen.kind));
        self.reader.run(READ_LIMIT, text).ok().flatten()
    }

    /// The focused box's text once it stops changing (typed keys may still be arriving), at most half a second.
    fn settled_text(&mut self, window: u64) -> Option<String> {
        let mut seen = self.focus_text(window);
        for _ in 0..10 {
            std::thread::sleep(Duration::from_millis(50));
            match self.focus_text(window) {
                now if now == seen => break,
                now => seen = now,
            }
        }
        seen
    }

    /// A number from the last reading of `window` since the last stop; picture text is looked at again first.
    fn instant_numbered(&mut self, window: u64, n: u32) -> Result<Option<Control>, String> {
        self.see()?;
        let fresh = self.reads.get(&window).filter(|r| r.2 == self.came);
        let Some(c) = fresh.and_then(|(_, l, _)| l.get((n as usize).wrapping_sub(1))).cloned() else { return Ok(None) };
        if c.picture {
            self.still_shows(window, &c)?;
        }
        Ok(Some(c))
    }

    pub(super) fn instant_task(&mut self, text: &str) -> Result<Task, String> {
        self.instant_count += 1;
        let mut t = self.task(&format!("instant-{}-{}", n_ms(), self.instant_count), "Instant command", 3)?;
        // The command is the person's own words: what it names exactly does not ask (r26a).
        t.approvals.asked = sc_core::rules::Asked(text.into());
        if !text.is_empty() {
            person_here(&mut t, self.settings.trust);
        }
        t.move_time = Duration::from_millis(20);
        t.keeps_undo = false;
        Ok(t)
    }
}

/// A named control is pressed directly when it can be; otherwise it is clicked.
fn click_control(c: &Control, all: &[Control]) -> (Where, Action, &'static str) {
    if c.can_press {
        return (Where::Control(Place::read(c, all)), Action::Press, "Pressed");
    }
    let at = centre(c);
    (Where::Point(at), Action::Click { at, button: Button::Left, times: 1 }, "Clicked")
}

/// The window the person is working in: the one in front, unless it is ours.
/// The window an Instant acts on (review 16, #1): a task's own window only while it is still the same window, never
/// the one in front; the person's own command (no window) acts in front.
fn instant_window(given: Option<u64>, front: u64, same: impl Fn(u64) -> bool) -> Result<u64, String> {
    match given {
        Some(w) if same(w) => Ok(w),
        Some(_) => Err("the task's window is closed or is not the same window now, so I did nothing".into()),
        None => Ok(front),
    }
}

/// Commands that never act in one window: with a task's window given they are refused (review 18, #2).
/// A program given by its full path (audit row 16): run as it is, not looked up in Start. The rules decide on the
/// path (installed or not, a terminal) and on whether the person named it.
pub(super) fn path_app(said: &str) -> Option<App> {
    let p = PathBuf::from(said.trim().trim_matches('"'));
    (p.is_absolute() && p.is_file()).then(|| App {
        name: p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default(),
        launch: crate::apps::Launch::Shortcut(p.clone()),
        program: Some(p),
    })
}

fn is_browser(exe: &str) -> bool {
    crate::instant::keys_for(crate::instant::Nav::ReopenTab, exe).is_ok()
}

/// "undo that" after typing when the text changed since: the way through, never a dead end.
const CHANGED: &str = "I typed that, but the text changed since, and Ctrl+Z could take back your own words. Say \"press control z\" to do it anyway";

/// For "undo that": keys that take it back in this same window.
fn undo_keys(window: u64, what: &str, keys: &str) -> (String, crate::journal_undo::Undo) {
    (what.into(), crate::journal_undo::Undo::Keys { window, who: identity(window), keys: keys.into(), title: None, text: None })
}

fn hash(t: &str) -> u64 {
    use std::hash::{Hash, Hasher};
    let mut h = std::collections::hash_map::DefaultHasher::new();
    t.hash(&mut h);
    h.finish()
}

fn undo_window(window: u64, what: &str) -> (String, crate::journal_undo::Undo) {
    (what.into(), crate::journal_undo::Undo::Restore { window, who: identity(window) })
}

/// A maximised window back to its normal size, right after Hands' own Front step on it for the person's "undo that".
/// shortcut: a plain ShowWindow, not a journaled step; core's WindowAction has no Restore (parent's contract).
fn restore_size(window: u64) {
    use windows::Win32::UI::WindowsAndMessaging::{IsZoomed, SW_RESTORE, ShowWindow};
    let h = HWND(window as *mut _);
    if unsafe { IsZoomed(h) }.as_bool() {
        let _ = unsafe { ShowWindow(h, SW_RESTORE) };
    }
}

const PLAY_PAUSE: &str = "Pressed play or pause. It switches between the two";

fn outside(cmd: &Cmd1) -> bool {
    matches!(cmd, Cmd1::Screenshot | Cmd1::Capture(Capture::Screen | Capture::Monitor(_) | Capture::Part(_)))
}

/// Orders that are not about the window in front, so they need none and none can forbid them. A picture of the screen
/// greys what is on the Never touch list.
fn windowless(cmd: &Cmd1) -> bool {
    let named = matches!(cmd, Cmd1::Capture(Capture::Window { title: Some(_), .. }));
    outside(cmd) || named || matches!(cmd, Cmd1::Open(_) | Cmd1::Switch(_) | Cmd1::App(_) | Cmd1::HideNumbers)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 28 Dec, one of the 10 people: "take a screenshot" typed in our own window, nothing else open, no AI chosen.
    #[test]
    fn a_picture_of_the_screen_needs_no_window() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        let mut target = |said: &str, front: u64, given: Option<u64>| {
            scope::FRONT.set(Some(front));
            let r = h.instant_target(&parse(said).unwrap_or_else(|| panic!("not known: {said}")), given, None);
            scope::FRONT.set(None);
            r
        };
        for said in [
            "take a screenshot",
            "screenshot",
            "take a screenshot of the whole screen",
            "screenshot the top half",
            "take a screenshot of monitor 2",
            "screenshot of the browser",
            "open spotify",
            "open paint",
            "switch to notes",
        ] {
            for front in [0, 77] {
                assert_eq!(target(said, front, None), Ok(Some(front)), "{said}, {front} in front");
            }
        }
        // "This window" is the one behind ours; with none the person hears so, and no AI is asked.
        assert_eq!(target("take a screenshot of this window", 77, None), Ok(Some(77)));
        assert_eq!(
            target("take a screenshot of this window", 0, None),
            Err("there is no window open to take a picture of".into())
        );
        assert_eq!(target("scroll down", 0, None), Ok(None));
        // The AI's own step still gets no picture of the screen this way.
        assert!(target("take a screenshot", 0, Some(u64::MAX - 1)).is_err());
    }

    /// 28 Dec, the 10 people: the time and the date need no AI and no window.
    #[test]
    fn the_clock_is_read_at_once() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        scope::FRONT.set(Some(0));
        let mut said = |t: &str| h.instant(t, None, None).unwrap().0.unwrap_or_default();
        let (time, date) = (said("what time is it"), said("what day is it"));
        scope::FRONT.set(None);
        println!("{time}. {date}.");
        assert!(time.starts_with("It is ") && time.chars().any(char::is_numeric) && time.len() > 9, "{time}");
        assert!(date.starts_with("It is ") && date.contains("20") && date.len() > 15, "{date}");
    }

    /// 28 Dec: "pause" with only our own window open went to the AI, as every order that presses a key.
    #[test]
    fn media_keys_need_no_window() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        let mut order = |said: &str, scope: Option<&str>| {
            scope::FRONT.set(Some(0));
            let (r, sent) = crate::input::tests::fake(0, |_| h.instant(said, None, scope));
            scope::FRONT.set(None);
            (r, sent.len())
        };
        for said in ["play", "pause", "pause the music"] {
            assert_eq!(order(said, None), (Ok((Some(PLAY_PAUSE.into()), None)), 2), "{said}: down and up");
        }
        for said in ["next song", "previous song", "skip song"] {
            assert_eq!(order(said, None), (Ok((Some("Done".into()), None)), 2), "{said}");
        }
        // A key for a window is never sent with none there, and an AI's step not at all.
        assert_eq!(order("save this document", None), (Ok((None, None)), 0));
        assert_eq!(order("press ctrl+s", None), (Ok((None, None)), 0));
        assert_eq!(order("pause", Some("no such task")).1, 0);
    }

    /// Review 9 (8b #9): "click 3" on text read from an old picture looks again; gone from there, nothing is clicked.
    #[test]
    fn an_instant_number_on_picture_text_is_checked_again() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.send_screen = SendScreen::Window;
        let t = crate::ocr::Text { text: "Save".into(), area: [100, 10, 140, 30] };
        let c = crate::ocr::controls(0, vec![t], &[]);
        let w = 0x7fff_0001;
        h.reads.insert(w, (1, c, h.stop.generation()));
        let e = h.instant_numbered(w, 1).unwrap_err();
        assert!(e.contains("no longer where it was read"), "{e}");
        assert!(h.instant_numbered(w, 2).unwrap().is_none());
    }

    /// Audit row 16 (r26b): a full path to a program opens that program itself, not one found in Start.
    #[test]
    fn a_full_path_opens_the_program_itself() {
        let exe = std::env::current_exe().unwrap();
        let app = path_app(&exe.to_string_lossy()).expect("a program on disk");
        assert_eq!(app.program.as_deref(), Some(exe.as_path()));
        assert!(matches!(app.launch, crate::apps::Launch::Shortcut(ref p) if *p == exe));
        assert!(path_app("notepad").is_none(), "a name is looked up in Start");
        assert!(path_app(r"C:\no\such\tool.exe").is_none());
    }

    /// Review 18, #2: with a task's window given, only a command that acts in one window (or moves the task) runs.
    #[test]
    fn a_task_instant_acts_only_in_its_window() {
        assert!(outside(&Cmd1::Screenshot));
        for c in [Cmd1::Open("x".into()), Cmd1::Switch("x".into()), Cmd1::Keys("copy"), Cmd1::Close, Cmd1::Mute(true)] {
            assert!(!outside(&c));
        }
    }

    /// "open <a terminal>" sent in a task is the AI's: it asks first, as any step of the AI's would. Only the person's
    /// own words open a terminal at once. Answered no, so nothing starts; the path does not exist either.
    #[test]
    fn an_instant_open_in_a_task_is_not_the_persons() {
        crate::server::tests::temp_data();
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.trust = sc_core::rules::Trust::Serious;
        let exe = PathBuf::from(r"C:\sc-no-such-folder\cmd.exe");
        let launch = crate::apps::Launch::Shortcut(exe.clone());
        h.pc = Arc::new(crate::pc::Index::with(vec![App { name: "Zqx Terminal".into(), launch, program: Some(exe) }]));
        let mut asked = vec![];
        let r = h.instant_open("zqx terminal", "", &mut |q: &Question| {
            asked.push(q.title.clone());
            false
        });
        assert_eq!(asked.len(), 1, "the AI opened a terminal without asking: {r:?}");
    }

    /// Review 16, #1: an Instant with the task's window acts there or refuses, never in the window in front.
    #[test]
    fn an_instant_for_a_task_never_acts_in_front() {
        let (task, owner) = (7, 9);
        assert_eq!(instant_window(Some(task), owner, |_| true), Ok(task));
        assert!(instant_window(Some(task), owner, |_| false).is_err(), "gone or reused: refused");
        assert_eq!(instant_window(None, owner, |_| true), Ok(owner), "the person's own command acts in front");
        // A window Hands never gave out is refused before anything is read or done.
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        h.settings.mode = Mode::Act;
        let e = h.handle(Cmd::Instant { text: "scroll down".into(), window: Some(u64::MAX - 1) }).unwrap_err();
        assert!(e.contains("window"), "{e}");
    }
}
