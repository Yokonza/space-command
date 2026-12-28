//! Teach by showing (idea 8): the person's own clicks and typing, recorded as UI Automation targets, never
//! pixels or keystrokes. Typed text is read from the box afterwards and becomes a field of the routine.
//! Password boxes and blocked programs are never recorded. The input hooks (`crate::hooks`) feed it.

use crate::reader::{Control, Place, Reader, Where, program_of, root_at, window_process, window_title};
use crate::routine::Routine;
use sc_core::step::{Action, Expect, Kind, Seen, Step};
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;

const LIMIT: Duration = Duration::from_secs(2);

/// What the hooks saw: the left button pressed or let go at a screen point, or a key without Ctrl, Alt or Win.
pub enum Raw {
    Down([i32; 2]),
    Click([i32; 2]),
    Key(u32),
}

/// The recording's input, each with the count of button releases so far, and its own cancel flag: once set,
/// the recording ends and nothing it saw is kept.
type Tap = (Sender<(Raw, u64)>, Arc<AtomicBool>);
static TAP: Mutex<Option<Tap>> = Mutex::new(None);
/// How many times the person let go of the left button: tells whether a read began before a click landed.
static UPS: AtomicU64 = AtomicU64::new(0);

/// Ends any recording at once and keeps none of it: Stop, pause, Nothing, a newly blocked program, the page
/// going away (review 9, rank 1). No input reaches the recorder after this returns, and input already
/// queued is never read (review 9c, #2).
pub fn cancel() {
    if let Ok(mut tap) = TAP.lock() {
        if let Some((_, canceled)) = tap.as_ref() {
            canceled.store(true, SeqCst);
        }
        *tap = None;
    }
}

/// Held by the tests that record or send new settings: there is one tap per process, and settings may end it.
#[cfg(test)]
pub static ONE_TAP: Mutex<()> = Mutex::new(());

/// Whether a recording is on now (a Stop ends it at once).
pub fn recording() -> bool {
    TAP.lock().is_ok_and(|t| t.is_some())
}

/// Called by the input hooks for the person's own input. Does nothing unless recording.
pub fn raw(r: Raw) {
    let ups = match r {
        Raw::Click(_) => UPS.fetch_add(1, SeqCst) + 1,
        _ => UPS.load(SeqCst),
    };
    if let Some((tap, _)) = TAP.lock().ok().as_ref().and_then(|t| t.as_ref()) {
        let _ = tap.send((r, ups));
    }
}

/// One shown step.
#[derive(Debug, Clone)]
pub struct Shown {
    pub place: Where,
    pub seen: Seen,
    pub step: Step,
}

/// What was shown, in one window. `left_out` says, in plain words, what was not recorded and why.
#[derive(Debug, Default)]
pub struct Recording {
    pub steps: Vec<Shown>,
    pub left_out: Vec<String>,
}

impl Recording {
    /// The routine, with every typed text a value. `keep(i)`: value `i` is saved, else asked for each run.
    pub fn routine(&self, name: &str, keep: impl Fn(usize) -> bool) -> Routine {
        Routine::from_steps(name, self.steps.iter().map(|s| (&s.place, &s.seen, &s.step)), keep)
    }
    /// One plain line per step, for the person to review.
    pub fn lines(&self) -> Vec<String> {
        self.steps
            .iter()
            .map(|s| match &s.step.action {
                Action::SetSwitch(on) => format!("Turn {} {}", if *on { "on" } else { "off" }, s.seen.name),
                Action::SetText(t) => format!("Write \"{t}\" in {}", s.seen.name),
                Action::Keys(k) => format!("Press {k}"),
                Action::Select => format!("Choose {}", s.seen.name),
                _ => format!("Press {}", s.seen.name),
            })
            .collect()
    }
}

/// The recording thread, its cancel flag and its Stop flag.
pub struct Recorder(std::thread::JoinHandle<Recording>, Arc<AtomicBool>, Arc<AtomicBool>);

impl Recorder {
    /// Starts recording. `blocked`: program file names, lower case, never recorded. The pause is checked while the
    /// tap is held, and Stop pauses before it ends the tap, so a Stop at any moment ends it (review 10, #1).
    /// `asked`: the stop number when Record was asked.
    pub fn start(blocked: Vec<String>, stop: &sc_core::session::Control, asked: u64) -> Result<Self, String> {
        let mut tap = TAP.lock().map_err(|_| "recording broke")?;
        // A Record asked before a Stop never starts, even after Resume (review 11, #1).
        if stop.ticket().is_none() || stop.generation() != asked {
            return Err("Space Command is paused, so it does not record. Resume it first.".into());
        }
        if tap.is_some() {
            return Err("I am already recording".into());
        }
        let (send, got) = channel();
        let canceled = Arc::new(AtomicBool::new(false));
        *tap = Some((send, canceled.clone()));
        let (flag, ended) = (canceled.clone(), Arc::new(AtomicBool::new(false)));
        let end = ended.clone();
        Ok(Self(std::thread::spawn(move || record(got, &blocked, &flag, &end)), canceled, ended))
    }

    /// Ends it and keeps nothing, without reading the box being typed in again (navigation, review 9c, #2).
    pub fn cancel(self) {
        self.1.store(true, SeqCst);
        self.stop();
    }

    /// Stops and keeps only the steps of the window most of them were in.
    pub fn stop(self) -> Recording {
        self.2.store(true, SeqCst);
        if let Ok(mut tap) = TAP.lock() {
            *tap = None;
        }
        let mut r = self.0.join().unwrap_or_default();
        if self.1.load(SeqCst) {
            return Recording { steps: vec![], left_out: vec!["Recording ended by Stop, so nothing was kept.".into()] };
        }
        let mut count = std::collections::HashMap::new();
        for s in &r.steps {
            *count.entry(s.seen.window).or_insert(0) += 1;
        }
        if let Some((&main, _)) = count.iter().max_by_key(|(_, n)| **n) {
            let other = r.steps.iter().filter(|s| s.seen.window != main).count();
            r.steps.retain(|s| s.seen.window == main);
            if other > 0 {
                r.left_out.push(format!("{other} steps in other windows: a routine works in one window"));
            }
        }
        r
    }
}

/// `ended`: Stop was pressed. What the input being read then added is taken back, and nothing after it is read, so
/// a read in progress at Stop or input still queued is never kept (review 9c, #2).
fn record(got: Receiver<(Raw, u64)>, blocked: &[String], canceled: &AtomicBool, ended: &AtomicBool) -> Recording {
    let mut reader = Reader::new();
    let mut out = Recording::default();
    // The box being typed in.
    let mut typing: Option<Control> = None;
    // The control under the button when it went down, and the releases counted before it was read.
    let mut pressed: Option<(u64, Option<Control>)> = None;
    // The control with the focus, when it is known before the next key: that key may move the focus before it is read.
    let mut focus: Option<Control> = None;
    while let Ok((r, ups)) = got.recv() {
        if canceled.load(SeqCst) {
            break;
        }
        let kept = (out.steps.len(), out.left_out.len(), typing.clone());
        'input: {
            match r {
                Raw::Down(p) => {
                    pressed = Some(read_pressed(|| {
                        let window = root_at(p);
                        match allowed(window, blocked, &mut out) {
                            true => reader.run(LIMIT, move |ui| ui.locate(window, &Where::Point(p)).map(|(c, _)| c)).ok(),
                            false => None,
                        }
                    }));
                }
                Raw::Click(p) => {
                    let c = under_button(pressed.take(), p, ups, &mut out);
                    flush(&mut reader, &mut typing, &mut out);
                    focus = c.clone().filter(|c| matches!(c.seen.kind, Kind::Edit | Kind::Document | Kind::ComboBox));
                    let again = |c: &Control| match c.seen.kind {
                        Kind::CheckBox => reader.find(c.seen.window, &place_of(c)?, LIMIT).ok(),
                        _ => None,
                    };
                    let wait = || std::thread::sleep(Duration::from_millis(120));
                    if let Some(c) = at_click(|| c, wait, again) {
                        clicked(c, blocked, &mut out);
                    }
                }
                Raw::Key(vk) => {
                    let key = match vk {
                        0x0D => "enter",
                        0x09 => "tab",
                        0x1B => "escape",
                        _ if typing.is_some() => break 'input,
                        _ => "",
                    };
                    let multiline = typing.as_ref().is_some_and(|c| c.seen.kind == Kind::Document);
                    if key == "enter" && multiline {
                        break 'input;
                    }
                    let known = typing.clone().or(focus.take()).filter(|_| !key.is_empty());
                    flush(&mut reader, &mut typing, &mut out);
                    let mut focused = || {
                        let window = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as u64;
                        match allowed(window, blocked, &mut out) {
                            true => reader.run(LIMIT, move |ui| ui.locate(window, &Where::Focus).map(|(c, _)| c)).ok(),
                            false => None,
                        }
                    };
                    let c = known.or_else(&mut focused);
                    if key == "tab" {
                        // shortcut: two Tabs within this moment are read as one move; ask Windows for focus events if people do that.
                        std::thread::sleep(Duration::from_millis(40));
                        focus = focused();
                    }
                    let Some(c) = c else { break 'input };
                    if !usable(&c, blocked, &mut out) {
                        break 'input;
                    }
                    match key {
                        "" if matches!(c.seen.kind, Kind::Edit | Kind::Document | Kind::ComboBox) => typing = Some(c),
                        "" => {}
                        k => {
                            let step = Step { action: Action::Keys(k.into()), expect: Expect::Nothing };
                            // A replay writes and presses without moving the focus, so the key names its control.
                            let named = !c.seen.name.is_empty() || !c.seen.automation_id.is_empty();
                            let place = if named { place(&c) } else { Where::Focus };
                            out.steps.push(Shown { place, seen: c.seen, step });
                        }
                    }
                }
            }
        }
        if ended.load(SeqCst) {
            out.steps.truncate(kept.0);
            out.left_out.truncate(kept.1);
            typing = kept.2;
            break;
        }
    }
    // Canceled: the box is not read again (Nothing may be set now).
    if !canceled.load(SeqCst) {
        flush(&mut reader, &mut typing, &mut out);
    }
    out
}

/// The control under a click, found at once, before the screen can change (review 9, #14). A switch shows
/// its new state a moment after the button comes up, so after `wait` the same control is read again.
fn at_click(
    locate: impl FnOnce() -> Option<Control>,
    wait: impl FnOnce(),
    again: impl FnOnce(&Control) -> Option<Control>,
) -> Option<Control> {
    let c = locate()?;
    if c.seen.kind != Kind::CheckBox {
        return Some(c);
    }
    wait();
    let on = again(&c).map(|now| now.on);
    Some(Control { on: on.unwrap_or(c.on), ..c })
}

/// The control under the pressed button, with the count of releases once it was read: a release during the read
/// counts, so a screen the click may have changed is never its proof (review 9, #14).
fn read_pressed(read: impl FnOnce() -> Option<Control>) -> (u64, Option<Control>) {
    let c = read();
    (UPS.load(SeqCst), c)
}

/// The control under a click is the one read when the button went down, and only if that read began before the
/// button came up, so the click cannot have changed the screen yet, and the button came up on it. Else the click
/// is left out (review 9c, #14). `read` counts the releases once the read was done.
fn under_button(pressed: Option<(u64, Option<Control>)>, p: [i32; 2], up: u64, out: &mut Recording) -> Option<Control> {
    let (read, c) = pressed?;
    if read >= up {
        note(out, "a click made faster than I could read it: click a little slower");
        return None;
    }
    c.filter(|c| (c.area.left..=c.area.right).contains(&p[0]) && (c.area.top..=c.area.bottom).contains(&p[1]))
}

/// A window is read only when it is not ours and its program is not blocked, before any control is read.
fn allowed(window: u64, blocked: &[String], out: &mut Recording) -> bool {
    let process = window_process(window);
    if process == std::process::id() {
        return false;
    }
    if sc_core::rules::never_touch(blocked, &program_of(process).0, &window_title(window)).is_some() {
        note(out, "a program you blocked");
        return false;
    }
    true
}

fn note(out: &mut Recording, why: &str) {
    if !out.left_out.iter().any(|w| w.ends_with(why)) {
        out.left_out.push(format!("Not recorded: {why}"));
    }
}

/// Never a password box, a blocked program or a control that cannot be found again by name.
fn usable(c: &Control, blocked: &[String], out: &mut Recording) -> bool {
    let why = if c.seen.password {
        "a password box: passwords are never recorded"
    } else if sc_core::rules::never_touch(blocked, &c.seen.program, &c.seen.window_title).is_some() {
        "a program you blocked"
    } else if c.seen.name.is_empty() && c.seen.automation_id.is_empty() && c.seen.kind != Kind::Other {
        "something with no name, so it cannot be found again"
    } else {
        return true;
    };
    note(out, why);
    false
}

fn place(c: &Control) -> Where {
    Where::Control(Place { kind: c.seen.kind, name: c.seen.name.clone(), automation_id: c.seen.automation_id.clone(), row: None })
}

fn place_of(c: &Control) -> Option<Place> {
    match place(c) {
        Where::Control(p) => Some(p),
        _ => None,
    }
}

fn clicked(c: Control, blocked: &[String], out: &mut Recording) {
    if !usable(&c, blocked, out) {
        return;
    }
    let action = match (c.seen.kind, c.on) {
        // A click into a box: what is typed there is the step. A click on plain window space does nothing.
        (Kind::Edit | Kind::Document | Kind::ComboBox | Kind::Other, _) => return,
        (Kind::CheckBox, Some(on)) => Action::SetSwitch(on),
        (Kind::RadioButton | Kind::ListItem | Kind::Tab | Kind::TreeItem, _) => Action::Select,
        _ => Action::Press,
    };
    let expect = match action {
        Action::SetSwitch(on) => Expect::SwitchIs(on),
        _ => Expect::Nothing,
    };
    out.steps.push(Shown { place: place(&c), seen: c.seen, step: Step { action, expect } });
}

/// The text now in the box being typed in becomes one step.
fn flush(reader: &mut Reader, typing: &mut Option<Control>, out: &mut Recording) {
    let Some(c) = typing.take() else { return };
    let (window, at) = (c.seen.window, place(&c));
    let Where::Control(p) = at.clone() else { return };
    let Ok(now) = reader.find(window, &p, LIMIT) else { return };
    // Read again: a box can become a password box, and its value is never read then.
    if now.seen.password {
        return;
    }
    let Some(text) = now.value else { return };
    let step = Step { action: Action::SetText(text.clone()), expect: Expect::TextIs(text) };
    out.steps.push(Shown { place: at, seen: now.seen, step });
}

/// The program and exact title of the window the steps were shown in, for running the routine there later.
pub fn window_of(r: &Recording) -> Option<(String, String)> {
    r.steps.first().map(|s| (s.seen.program.clone(), window_title(s.seen.window)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    fn control(name: &str, on: Option<bool>) -> Control {
        let mut c = crate::ocr::controls(0, vec![crate::ocr::Text { text: name.into(), area: [0, 0, 9, 9] }], &[]).remove(0);
        c.seen.kind = Kind::CheckBox;
        c.on = on;
        c
    }

    /// Review 9, #14: the control is found under the click at once, before the wait; the wait only reads the same
    /// switch again. A dialog that closes during the wait cannot put another control in its place.
    #[test]
    fn the_clicked_control_is_found_before_the_screen_changes() {
        let screen = Cell::new("Keep");
        let c = at_click(
            || Some(control(screen.get(), Some(false))),
            || screen.set("Delete"),
            |c| Some(control(&c.seen.name, Some(true))),
        )
        .unwrap();
        assert_eq!((c.seen.name.as_str(), c.on), ("Keep", Some(true)));
    }

    /// Review 9c, #2: input queued before a cancel is never read. The foreground program is blocked, so reading
    /// the key would leave a note.
    #[test]
    fn queued_input_is_dropped_on_cancel() {
        let fg = unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() }.0 as u64;
        let program = program_of(window_process(fg)).0.rsplit('\\').next().unwrap_or_default().to_string();
        let (send, got) = channel();
        send.send((Raw::Key(0x0D), 0)).unwrap();
        drop(send);
        let out = record(got, std::slice::from_ref(&program), &AtomicBool::new(true), &AtomicBool::new(false));
        assert!(out.steps.is_empty() && out.left_out.is_empty(), "{:?}", out.left_out);
        // Review 9c, #2: after Stop, what the input being read adds is taken back, and nothing more is read.
        let (send, got) = channel();
        send.send((Raw::Key(0x0D), 0)).unwrap();
        send.send((Raw::Key(0x09), 0)).unwrap();
        drop(send);
        let out = record(got, &[program], &AtomicBool::new(false), &AtomicBool::new(true));
        assert!(out.steps.is_empty() && out.left_out.is_empty(), "{:?}", out.left_out);
    }

    /// Review 9c, #14: a click counts only when the control was read before the button came up, and the button
    /// came up on it.
    #[test]
    fn a_click_read_after_it_landed_is_left_out() {
        let c = || Some((4, Some(control("Keep", None))));
        let mut out = Recording::default();
        assert!(under_button(c(), [5, 5], 5, &mut out).is_some());
        assert!(out.left_out.is_empty());
        assert!(under_button(c(), [50, 5], 5, &mut out).is_none(), "let go elsewhere");
        assert!(under_button(c(), [5, 5], 4, &mut out).is_none(), "read after the button came up");
        assert!(out.left_out.join(" ").contains("slower"), "{:?}", out.left_out);
        assert!(under_button(None, [5, 5], 5, &mut out).is_none(), "the press came before recording");
        // Review 9, #14: the button came up while the control was being read, so the read may show the click's result.
        let pressed = read_pressed(|| {
            UPS.fetch_add(1, SeqCst);
            Some(control("Keep", None))
        });
        assert!(under_button(Some(pressed), [5, 5], UPS.load(SeqCst), &mut out).is_none(), "let go during the read");
    }
}
