//! r36o: the person's own words in the box that has the cursor: dictated pieces and what takes them back, the marked
//! text and what goes in its place. The words are never kept on disk, only their length and mark.

use super::*;
use crate::field::{Arrived, Field, Lay, MOST, laid, plain, readable};
use crate::input::Cut;
use crate::journal_undo::{Entry, Rest, Undo, Written};
use sc_core::journal::Mark;
use sc_core::pc::{FieldOrder, PcDone};
use sc_core::result::Proof;
use sc_core::step::Seen;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering::SeqCst};
use std::time::Instant;

/// Typing or changing one piece may take this long; a program that answers slower gets no more keys.
const WRITE_LIMIT: Duration = Duration::from_secs(10);

/// One dictation: the window its words go to, and nothing else.
#[derive(Default)]
pub(super) struct Dictation {
    /// None until a text box is in front.
    window: Option<(u64, Owner)>,
    /// Its window closed: the next one counts only once the person pressed or clicked something after this.
    after: Option<u64>,
    /// The piece written last, for a program that does not show its text, and the person's keys and clicks then.
    last: String,
    pressed: u64,
    /// The text sent last, its window, when, and the person's keys and clicks then: a web page shows it later.
    sent: Option<(u64, String, Instant, u64)>,
    journal: Option<Journal>,
    /// The windows where the person heard `UNSEEN` in this dictation: once each.
    told: Vec<u64>,
}

/// The text `Marked` gave, to be sure it is still that text when the new one comes.
pub(super) struct Marked {
    window: u64,
    who: Option<Owner>,
    id: Vec<i32>,
    text: String,
    all: bool,
    pressed: u64,
}

/// What typing came to: how many characters went in, what was marked before, the box, and why it stopped.
struct Wrote {
    typed: String,
    sent: usize,
    old: Option<String>,
    seen: Seen,
    cut: Option<Cut>,
}

fn not(said: impl Into<String>) -> PcDone {
    PcDone { done: false, said: said.into(), near: vec![] }
}
/// Nothing is left to write, but nobody saw it arrive.
const UNSEEN: &str = "I typed it. I could not check that all of it arrived.";

fn yes(said: impl Into<String>) -> PcDone {
    PcDone { done: true, said: said.into(), near: vec![] }
}
fn exe(window: u64) -> String {
    let program = program_of(window_process(window)).0;
    Path::new(&program).file_stem().map_or("that window".into(), |s| s.to_string_lossy().into_owned())
}

impl Hands {
    pub(super) fn field_order(&mut self, order: &FieldOrder) -> PcDone {
        crate::instant::forget();
        let r = match order {
            FieldOrder::Start => self.dictation_starts(),
            FieldOrder::Write { text } => self.write_piece(text),
            FieldOrder::Back => self.piece_back(),
            FieldOrder::Marked => self.marked_text(),
            FieldOrder::Replace { text } => self.replace_marked(text),
        };
        r.unwrap_or_else(not)
    }

    /// The order was typed in our own bar: it is on its way out, and the person's window comes back in front.
    fn bar_gone(&self) {
        let until = Instant::now() + Duration::from_millis(800);
        let bar = || matches!(unsafe { GetForegroundWindow() }.0 as u64, w if w == 0 || window_process(w) == app());
        while bar() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(10));
        }
    }

    /// The window in front, when nothing forbids writing or reading there.
    fn field_window(&self) -> Result<u64, String> {
        let w = unsafe { GetForegroundWindow() }.0 as u64;
        if w == 0 || !crate::pc::own::allowed(window_process(w)) {
            return Err("No window is in front".into());
        }
        let (program, title) = (program_of(window_process(w)).0, window_title(w));
        match sc_core::rules::never_touch(&self.settings.blocked_programs, &program, &title) {
            Some(entry) => Err(sc_core::rules::never_touch_refusal(entry)),
            None => Ok(w),
        }
    }

    fn sees_text(&self) -> bool {
        self.settings.send_screen != SendScreen::Never
    }

    /// `work` with the box that has the cursor in `w`. `allowed` is false after a Stop and once the time is up, so a
    /// program that wakes later gets no late keys.
    fn at_field<T: Send + 'static>(
        &mut self,
        w: u64,
        work: impl FnOnce(&Field, &dyn Fn() -> bool) -> Result<T, String> + Send + 'static,
    ) -> Result<T, String> {
        let ticket = self.stop.ticket().ok_or("Stopped")?;
        if !crate::field::answers(w) {
            return Err("That program does not answer just now".into());
        }
        let (stop, see, live) = (self.stop.clone(), self.sees_text(), Arc::new(AtomicBool::new(true)));
        let on = live.clone();
        // What was sent just before is waited for, or the box reads as it was: no space between two pieces, half a
        // text marked (r39p).
        let fresh = |s: &(u64, String, Instant, u64)| {
            s.0 == w && s.3 == hooks::person_pressed() && s.2.elapsed() < Duration::from_secs(60)
        };
        if let Some((_, text, ..)) = self.dictation.sent.take().filter(fresh) {
            self.all_in(w, &text);
        }
        let r = self.reader.run(WRITE_LIMIT, move |ui| {
            let allowed = || on.load(SeqCst) && stop.allows(ticket);
            Ok(Field::at_cursor(ui, w, see).and_then(|f| work(&f, &allowed)))
        });
        live.store(false, SeqCst);
        r.map_err(|e| say(&e))?
    }

    /// Waits until the box shows all of `typed`, as long as more of it comes (a minute at most), or until a Stop.
    /// Silence is never "all": then it is `Unseen`, and the person is told.
    fn all_in(&mut self, w: u64, typed: &str) -> Arrived {
        let Some(ticket) = self.stop.ticket() else { return Arrived::Unseen };
        let (see, until) = (self.sees_text(), Instant::now() + Duration::from_secs(60));
        loop {
            let (stop, text) = (self.stop.clone(), typed.to_string());
            let r = self
                .reader
                .run(WRITE_LIMIT, move |ui| Ok(Field::at_cursor(ui, w, see).map(|f| f.all_in(&text, &|| stop.allows(ticket)))));
            match r {
                Ok(Ok(Arrived::Growing)) if Instant::now() < until => {}
                Ok(Ok(Arrived::Growing | Arrived::Stuck)) => return Arrived::Stuck,
                Ok(Ok(Arrived::All)) => {
                    self.dictation.sent = None;
                    return Arrived::All;
                }
                _ => return Arrived::Unseen,
            }
        }
    }

    fn dictation_starts(&mut self) -> Result<PcDone, String> {
        self.dictation = Dictation::default();
        self.bar_gone();
        let w = self.field_window()?;
        // The person's own place, never our bar or window: that one only once they click into it.
        if windows().iter().all(|x| x.window != w) {
            return Err("Click into a text box first".into());
        }
        self.at_field(w, |f, _| f.takes())?;
        self.dictation.window = identity(w).map(|who| (w, who));
        Ok(yes(""))
    }

    /// The window this dictation writes in, in front now. A window that came in front never gets the words.
    fn dictation_window(&mut self) -> Result<u64, String> {
        let w = self.field_window()?;
        let who = identity(w).ok_or("That window is gone")?;
        let d = &mut self.dictation;
        match d.window {
            Some((x, id)) if x == w && id == who => return Ok(w),
            Some((x, id)) if identity(x) == Some(id) => {
                return Err(format!("Waiting: {} is in front. It goes on in {}", exe(w), exe(x)));
            }
            Some(_) => (d.window, d.after) = (None, Some(hooks::person_pressed())),
            None => {}
        }
        if d.after.is_some_and(|n| n == hooks::person_pressed()) {
            return Err("The window I wrote in closed. Click into another text box to go on".into());
        }
        Ok(w)
    }

    fn write_piece(&mut self, text: &str) -> Result<PcDone, String> {
        let waits = |said: String, rest: &str| PcDone { done: false, said, near: vec![rest.to_string()] };
        let w = match self.dictation_window() {
            Ok(w) => w,
            Err(why) => return Ok(waits(why, text)),
        };
        // The rest of a piece that was all sent: only waited for.
        if text.chars().eq([sc_core::dictate::AS_IS]) {
            let sent = self.dictation.sent.take().filter(|s| s.0 == w && s.3 == hooks::person_pressed());
            // The person typed or clicked since: it is theirs now.
            let Some(sent) = sent else { return Ok(self.unseen(w)) };
            let typed = sent.1.clone();
            self.dictation.sent = Some(sent);
            return Ok(match self.all_in(w, &typed) {
                Arrived::All => yes(""),
                Arrived::Unseen => self.unseen(w),
                _ => waits("Not all of it is there yet".into(), text),
            });
        }
        let (piece, last) = (text.to_string(), self.dictation.last.clone());
        let untouched = self.dictation.pressed == hooks::person_pressed();
        // Kept outside: a program too slow for the time limit has a part of it all the same.
        let (begun, sent) = (Arc::new(Mutex::new(None)), Arc::new(AtomicUsize::new(0)));
        let (begins, sends) = (begun.clone(), sent.clone());
        let r = self.at_field(w, move |f, allowed| {
            f.takes()?;
            let seen = f.before(60);
            let ours = ours(seen.as_deref(), &last, untouched);
            let before = seen.or_else(|| (!last.is_empty()).then(|| last.clone()));
            let (back, typed) = sc_core::dictate::joined(before.as_deref(), &f.ready(&piece), ours);
            // Typing goes over what is marked, but never in a terminal: there it stays, and must not come "back".
            let marked = f.marked().filter(|m| !m.is_empty() && !f.terminal());
            let old = marked.or_else(|| last.chars().last().filter(|_| back > 0).map(String::from));
            *begins.lock().unwrap_or_else(|e| e.into_inner()) = Some((typed.clone(), old.clone(), f.c.seen.clone()));
            Ok(write(f, typed, back, old, &sends, allowed))
        });
        let begun = begun.lock().unwrap_or_else(|e| e.into_inner()).take();
        let wrote = match r.or_else(|why| cut_short(begun, sent.load(SeqCst), why)) {
            Ok(w) => w,
            Err(why) => return Ok(waits(why, text)),
        };
        self.dictation.window = identity(w).map(|who| (w, who));
        let typed: String = wrote.typed.chars().take(wrote.sent).collect();
        let rest: String = wrote.typed.chars().skip(wrote.sent).collect();
        if !typed.is_empty() {
            self.dictation.sent = Some((w, typed.clone(), Instant::now(), hooks::person_pressed()));
            self.keep_piece(w, &typed, wrote.old, &wrote.seen, text.starts_with(sc_core::dictate::AS_IS));
        }
        // Nothing went in: the piece as it was. Else what is left goes on right where it stopped.
        let rest = if typed.is_empty() { text.to_string() } else { format!("{}{rest}", sc_core::dictate::AS_IS) };
        match wrote.cut {
            // Done is what the box shows: the next order would mark or change a text that still grows.
            None if typed.is_empty() => Ok(yes("")),
            None => Ok(match self.all_in(w, &typed) {
                Arrived::All => yes(""),
                Arrived::Unseen => self.unseen(w),
                _ => waits("Not all of it is there yet".into(), &rest),
            }),
            Some(Cut::Failed(why)) => Ok(waits(why, &rest)),
            // The focus or the front left in the middle.
            Some(_) => {
                let why = self.dictation_window().err().unwrap_or("Click into a text box first".into());
                Ok(waits(why, &rest))
            }
        }
    }

    /// A piece nobody saw arrive: said once for each window. The journal calls every piece only sent.
    fn unseen(&mut self, w: u64) -> PcDone {
        if self.dictation.told.contains(&w) {
            return yes("");
        }
        self.dictation.told.push(w);
        yes(UNSEEN)
    }

    /// One piece in the journal and on the stack of "undo that": its length and mark, never its words.
    fn keep_piece(&mut self, w: u64, typed: &str, old: Option<String>, seen: &Seen, goes_on: bool) {
        let before = if goes_on { crate::journal_undo::pop() } else { None };
        let (whole, old, other) = one_piece(before, w, &self.dictation.last, typed, old);
        if let Some(e) = other {
            crate::journal_undo::put_back(e);
        }
        crate::journal_undo::push("typed what you said", undo_typed(w, &whole, old));
        self.dictation.last = whole;
        self.dictation.pressed = hooks::person_pressed();
        if self.dictation.journal.is_none() {
            let id = format!("dictation-{}", n_ms());
            self.dictation.journal = Journal::create(&data_dir().join("journal"), &id, "Dictation", 1).ok();
        }
        if let Some(j) = &mut self.dictation.journal {
            journaled(j, typed, seen);
        }
    }

    /// "scratch that": the newest thing done, only when it is a piece of typing.
    fn piece_back(&mut self) -> Result<PcDone, String> {
        let e = crate::journal_undo::newest().filter(|e| matches!(e.undo, Undo::Typed { .. }));
        let e = e.ok_or("There is nothing of mine to take back")?;
        crate::journal_undo::settle(&e, self.typing_back(&e)).map(yes)
    }

    /// Takes typing of ours back out of its box, and what it replaced comes back.
    pub(super) fn typing_back(&mut self, e: &Entry) -> Result<String, (String, Rest)> {
        let Undo::Typed { window, who, text } = &e.undo else { return Err((String::new(), Rest::Never)) };
        if who.is_none() || identity(*window) != *who {
            return Err((format!("I {}, but that window is gone, so I cannot undo it", e.what), Rest::Never));
        }
        if self.field_window().map_err(|e| (e, Rest::Wait))? != *window {
            let why = format!("I {}, but that window is not in front now. Bring it to the front and say it again", e.what);
            return Err((why, Rest::Wait));
        }
        let Some(Written { mark, old, pressed }) = text.clone() else {
            return Err(("I do not know that text any more. Try Ctrl+Z in that program".into(), Rest::Never));
        };
        let untouched = pressed == hooks::person_pressed();
        let before = old.clone().unwrap_or_default();
        let done = self.at_field(*window, move |f, allowed| {
            let is_it = |t: &str| Mark::of(t) == mark;
            f.take_back((mark.characters, &is_it), old.as_deref(), untouched, allowed).map_err(cut)
        });
        match done {
            Ok(true) => {
                self.dictation.last.clear();
                let said = format!("Took it back: I had {}", e.what);
                if before.is_empty() {
                    return Ok(said);
                }
                // The words it replaced go in as any piece does.
                self.dictation.sent = Some((*window, before.clone(), Instant::now(), hooks::person_pressed()));
                Ok(match self.all_in(*window, &before) {
                    Arrived::All => said,
                    _ => format!("{said}. I could not check that all of the old text is there again"),
                })
            }
            Ok(false) => Err(("The text there changed since, so I took nothing back".into(), Rest::Never)),
            Err(why) => Err((why, Rest::Wait)),
        }
    }

    fn marked_text(&mut self) -> Result<PcDone, String> {
        self.marked = None;
        self.see()?;
        self.bar_gone();
        let w = self.field_window()?;
        if self.private().iter().any(|x| x.window == w) {
            return Err("This window is private: you blocked its program, or a password is being typed".into());
        }
        let (text, all, id) = self.at_field(w, move |f, allowed| {
            readable(&f.c.seen)?;
            let id = f.c.seen.runtime_id.clone();
            let marked = match f.marked() {
                Some(t) => t,
                None => crate::input::copied(w, &|| allowed() && f.here()).map_err(cut)?.map(|t| plain(&t)).unwrap_or_default(),
            };
            match marked.trim().is_empty() {
                false => Ok((marked, false, id)),
                true => Ok((f.all().filter(|t| !t.trim().is_empty()).ok_or("Nothing is marked. Mark the text first")?, true, id)),
            }
        })?;
        if text.chars().count() > MOST {
            return Err(match all {
                true => "That is too much text for one go. Mark the part to change".into(),
                false => format!("That is too much text for one go. Mark at most about {} words", MOST / 6),
            });
        }
        let pressed = hooks::person_pressed();
        self.marked = Some(Marked { window: w, who: identity(w), id, text: text.clone(), all, pressed });
        Ok(PcDone { near: if all { vec!["all".into()] } else { vec![] }, ..yes(text) })
    }

    fn replace_marked(&mut self, text: &str) -> Result<PcDone, String> {
        let m = self.marked.take().ok_or("Nothing was marked")?;
        let same = unsafe { GetForegroundWindow() }.0 as u64 == m.window && m.who.is_some() && identity(m.window) == m.who;
        if !same {
            return Err("The window with that text is not in front any more".into());
        }
        let (w, new) = (self.field_window()?, plain(text));
        let untouched = m.pressed == hooks::person_pressed();
        let (wrote, formatted) = self.at_field(w, move |f, allowed| {
            let lay = f.lay()?;
            f.takes().map_err(|_| "That text cannot be changed there")?;
            let now = match m.all {
                true => f.all(),
                false => f.marked(),
            };
            // Where the program does not show it, only a person who touched nothing left it marked.
            if f.c.seen.runtime_id != m.id || now.map_or(!untouched, |t| t != m.text) {
                return Err("That text changed or is not marked any more".into());
            }
            if m.all && !f.mark_all(&m.text, allowed).map_err(cut)? {
                return Err("I could not mark all of the text there".into());
            }
            let formatted = f.formatted();
            if f.picture_marked() {
                return Err("The picture in that text would be gone".into());
            }
            let new = f.ready(&laid(lay, &m.text, &new));
            let known = lay == Lay::Known;
            if !f.whole(&new) && (!known || new.contains('\n') || new.chars().count() >= crate::input::PASTE_FROM) {
                let restore = f.paste(&new, allowed).map_err(cut)?;
                if restore.is_some() && f.arrived(&new, Duration::from_millis(1500)) != Some(false) {
                    let sent = new.chars().count();
                    let wrote = Wrote { typed: new, sent, old: Some(m.text), seen: f.c.seen.clone(), cut: None };
                    return Ok((wrote, formatted));
                }
                if restore.is_some() {
                    return Err("I pasted it, but did not see it arrive. Please check".into());
                }
                if !known {
                    return Err("I could not use the clipboard to write there".into());
                }
            }
            Ok((write(f, new, 0, Some(m.text), &AtomicUsize::new(0), allowed), formatted))
        })?;
        let typed: String = wrote.typed.chars().take(wrote.sent).collect();
        if !typed.is_empty() {
            self.dictation.sent = Some((w, typed.clone(), Instant::now(), hooks::person_pressed()));
            crate::journal_undo::push("changed the marked text", undo_typed(w, &typed, wrote.old));
            if let Ok(mut j) = Journal::create(&data_dir().join("journal"), &format!("marked-{}", n_ms()), "Marked text", 1) {
                journaled(&mut j, &typed, &wrote.seen);
            }
        }
        match wrote.cut {
            None => {
                let arrived = if typed.is_empty() { Arrived::All } else { self.all_in(w, &typed) };
                if arrived == Arrived::Stuck {
                    return Err("The page is slow: not all of the new text is there yet".into());
                }
                const PLAIN: &str = "The formatting of that text is gone; undo brings back the words only";
                let told = [(formatted, PLAIN), (arrived == Arrived::Unseen, UNSEEN)];
                Ok(yes(told.iter().filter(|t| t.0).map(|t| t.1).collect::<Vec<_>>().join(". ")))
            }
            Some(Cut::Failed(why)) => Err(why),
            Some(_) if typed.is_empty() => Err("The box lost the cursor before I wrote".into()),
            Some(_) => {
                Err("The box lost the cursor while I wrote, so only part of it is there. Say \"undo that\" to go back".into())
            }
        }
    }
}

/// r39k: the time was up in the middle of a piece: what went in is there, and only the rest is written later.
fn cut_short(begun: Option<(String, Option<String>, Seen)>, sent: usize, why: String) -> Result<Wrote, String> {
    match begun {
        Some((typed, old, seen)) if sent > 0 => Ok(Wrote { typed, sent, old, seen, cut: Some(Cut::Failed(why)) }),
        _ => Err(why),
    }
}

/// r39k: the rest of a piece cut off in the middle, and the part before it, as one thing to take back. `before`: the
/// newest thing done, given back when it is not that part.
fn one_piece(
    before: Option<Entry>,
    w: u64,
    last: &str,
    typed: &str,
    old: Option<String>,
) -> (String, Option<String>, Option<Entry>) {
    match before {
        Some(Entry { undo: Undo::Typed { window, text: Some(t), .. }, .. }) if window == w && t.mark == Mark::of(last) => {
            (format!("{last}{typed}"), t.old, None)
        }
        other => (typed.into(), old, other),
    }
}

/// Is the text before the cursor, `seen` (its end), the piece typed last? None: the program does not show it.
fn ours(seen: Option<&str>, last: &str, untouched: bool) -> bool {
    let last = plain(last).replace('\u{a0}', " ");
    let seen = seen.map(|b| b.replace('\u{a0}', " "));
    // Only the end of a long piece is read.
    !last.is_empty() && seen.map_or(untouched, |b| b.ends_with(&last) || b.chars().count() >= 30 && last.ends_with(&b))
}

fn cut(c: Cut) -> String {
    match c {
        Cut::Stopped | Cut::Partly => "The box lost the cursor, so I stopped".into(),
        Cut::Failed(why) => why,
    }
}

/// Types it and sees what of it is really there when the focus left meanwhile.
fn write(f: &Field, typed: String, back: usize, old: Option<String>, sent: &AtomicUsize, allowed: &dyn Fn() -> bool) -> Wrote {
    let r = f.write(&typed, back, sent, allowed);
    let mut n = sent.load(SeqCst);
    let part: String = typed.chars().take(n).collect();
    if n > 0 && !f.here() {
        n = f.kept(&part).unwrap_or(n);
    }
    let cut = r.err().or((n < typed.chars().count()).then_some(Cut::Partly));
    Wrote { typed, sent: n, old, seen: f.c.seen.clone(), cut }
}

fn undo_typed(window: u64, typed: &str, old: Option<String>) -> Undo {
    let text = Some(Written { mark: Mark::of(typed), old, pressed: hooks::person_pressed() });
    Undo::Typed { window, who: identity(window), text }
}

/// A step of typing, in the journal as every other: the number of characters and their mark.
fn journaled(j: &mut Journal, typed: &str, seen: &Seen) {
    let step = Step { action: Action::Type(typed.into()), expect: Expect::Nothing };
    if let Ok(n) = j.begin(&step, seen, Proof::Sent) {
        let _ = j.end(n, StepResult::Seen(Proof::Sent));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// r39k: a piece longer than what is read before the cursor is still ours, so "question mark" takes its full stop.
    #[test]
    fn a_long_piece_is_known_as_ours() {
        let last = format!(" {}you.", "how are ".repeat(12));
        let seen = &last[last.len() - 60..];
        assert!(ours(Some(seen), &last, false));
        assert!(ours(Some("Hi. how are you."), " how are you.", false));
        assert!(!ours(Some("how are they."), " how are you.", true) && !ours(Some(""), "you.", true));
        assert!(ours(None, "you.", true) && !ours(None, "you.", false) && !ours(None, "", true));
    }

    #[test]
    fn a_window_that_shows_no_text_is_told_once() {
        let mut h = Hands::new(Arc::new(Stop::default()), std::sync::mpsc::channel().0);
        let said: Vec<_> = [7, 7, 7, 8, 7].map(|w| h.unseen(w).said).into();
        assert_eq!(said, [UNSEEN, "", "", UNSEEN, ""]);
        h.dictation = Dictation::default();
        assert_eq!(h.unseen(7).said, UNSEEN, "a new dictation says it again");
    }

    #[test]
    fn a_piece_the_time_ran_out_on_is_not_written_from_its_start_again() {
        let seen = || Seen {
            program: String::new(),
            process: 0,
            window: 7,
            window_title: String::new(),
            window_class: String::new(),
            kind: sc_core::step::Kind::Edit,
            name: String::new(),
            automation_id: String::new(),
            runtime_id: vec![],
            password: false,
            administrator: false,
            in_start_menu: false,
        };
        let w = cut_short(Some(("we met at noon".into(), None, seen())), 7, "Slow".into()).ok().unwrap();
        assert!(w.typed == "we met at noon" && w.sent == 7 && matches!(w.cut, Some(Cut::Failed(_))));
        assert!(cut_short(Some(("we met".into(), None, seen())), 0, "Slow".into()).is_err());
        assert!(cut_short(None, 0, "Slow".into()).is_err());
    }

    #[test]
    fn two_halves_of_a_piece_are_taken_back_as_one() {
        let e = |typed: &str, old: Option<&str>| Entry {
            what: String::new(),
            undo: undo_typed(7, typed, old.map(String::from)),
            at: 0,
            tried: false,
        };
        let one = |before, last, typed| one_piece(before, 7, last, typed, None);
        assert_eq!(one(Some(e("we met", Some("x"))), "we met", " at noon"), ("we met at noon".into(), Some("x".into()), None));
        // Something else was done in between: that stays the newest.
        let other = e("else", None);
        assert_eq!(one(Some(other.clone()), "we met", " at noon"), (" at noon".into(), None, Some(other)));
        assert_eq!(one(None, "we met", " at noon"), (" at noon".into(), None, None));
    }
}
