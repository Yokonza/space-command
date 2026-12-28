//! Real mouse and keyboard (part 6). Every packet carries our mark in `dwExtraInfo`,
//! so the hooks can tell our input from a person's. Anything without it counts as a person.

use std::io::Write;
use std::sync::{Mutex, OnceLock};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::POINT;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::{
    GetCursorPos, GetSystemMetrics, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN, SM_YVIRTUALSCREEN,
};

mod clipboard;
pub use clipboard::{Restore, clipboard_text, copied};

/// Different on every start, so no other program can easily pass as us.
pub fn mark() -> usize {
    static MARK: OnceLock<usize> = OnceLock::new();
    // RandomState is seeded by Windows. Never 0: most programs send 0. The low-level hooks
    // receive only the low 32 bits, so the mark fits in them.
    *MARK.get_or_init(|| {
        (std::hash::BuildHasher::hash_one(&std::collections::hash_map::RandomState::new(), 0u8) as u32 | 1) as usize
    })
}

/// Why input could not be sent. `Stopped` means the person or the stop key took over.
#[derive(Debug, PartialEq)]
pub enum Cut {
    /// Stopped before anything was sent.
    Stopped,
    /// Stopped or failed after some input was sent, so part of it may be there (review 2).
    Partly,
    Failed(String),
}
impl From<windows::core::Error> for Cut {
    fn from(e: windows::core::Error) -> Self {
        Self::Failed(e.message())
    }
}
type Allowed<'a> = &'a dyn Fn() -> bool;

#[cfg(test)]
thread_local!(static FAKE: std::cell::RefCell<Option<Vec<INPUT>>> = const { std::cell::RefCell::new(None) });
// Tests: this many sends fail on purpose. Each recorded key gets a global order number in `time`.
#[cfg(test)]
thread_local!(static FAIL: std::cell::Cell<usize> = const { std::cell::Cell::new(0) });
#[cfg(test)]
static ORDER: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

fn send(inputs: &[INPUT]) -> Result<(), Cut> {
    // Unit tests record the input instead of sending it, so no real window ever gets it.
    #[cfg(test)]
    if FAIL.with(|f| f.replace(f.get().saturating_sub(1))) > 0 {
        return Err(Cut::Failed("injected".into()));
    }
    #[cfg(test)]
    if FAKE
        .with(|f| {
            f.borrow_mut().as_mut().map(|v| {
                for i in inputs {
                    let mut i = *i;
                    if i.r#type == INPUT_KEYBOARD {
                        i.Anonymous.ki.time = ORDER.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
                    }
                    v.push(i);
                }
            })
        })
        .is_some()
    {
        return Ok(());
    }
    let n = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if n as usize == inputs.len() { Ok(()) } else { Err(Cut::Failed("Windows blocked the input".into())) }
}
fn check(allowed: Allowed) -> Result<(), Cut> {
    if allowed() { Ok(()) } else { Err(Cut::Stopped) }
}

fn mouse(flags: MOUSE_EVENT_FLAGS, at: Option<[i32; 2]>, data: i32) -> INPUT {
    let (dx, dy) = at.map_or((0, 0), normal);
    let flags = if at.is_some() { flags | MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK } else { flags };
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 { mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: mark() } },
    }
}

/// Windows turns 0..65536 into pixels by `n * size / 65536`, rounding down. Rounding up here
/// makes every pixel land exactly.
pub fn to_normal(x: i32, left: i32, size: i32) -> i32 {
    let size = size.max(1) as i64;
    (((x - left) as i64 * 65536 + size - 1) / size) as i32
}
fn normal(at: [i32; 2]) -> (i32, i32) {
    let m = |i| unsafe { GetSystemMetrics(i) };
    (to_normal(at[0], m(SM_XVIRTUALSCREEN), m(SM_CXVIRTUALSCREEN)), to_normal(at[1], m(SM_YVIRTUALSCREEN), m(SM_CYVIRTUALSCREEN)))
}

pub fn cursor() -> [i32; 2] {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    [p.x, p.y]
}

/// One pixel right and back, with our mark: turns a screen that is off on again (r35e).
pub fn nudge() {
    let step = |dx| INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy: 0, mouseData: 0, dwFlags: MOUSEEVENTF_MOVE, time: 0, dwExtraInfo: mark() },
        },
    };
    let _ = send(&[step(1), step(-1)]);
}

/// Moves the pointer smoothly but quickly. `time` zero jumps straight there.
pub fn move_to(to: [i32; 2], time: Duration, allowed: Allowed) -> Result<(), Cut> {
    let from = cursor();
    let steps = (time.as_millis() / 8).clamp(1, 12) as i32;
    for i in 1..=steps {
        check(allowed)?;
        // Eases out, so the pointer settles on the target.
        let t = i as f64 / steps as f64;
        let t = 1.0 - (1.0 - t).powi(3);
        let p = [0, 1].map(|k| from[k] + ((to[k] - from[k]) as f64 * t).round() as i32);
        send(&[mouse(MOUSE_EVENT_FLAGS(0), Some(p), 0)])?;
        if i < steps {
            sleep(time / steps as u32);
        }
    }
    Ok(())
}

pub fn buttons(button: sc_core::protocol::Button) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    use sc_core::protocol::Button::*;
    match button {
        Left => (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP),
        Right => (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP),
        Middle => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
    }
}

/// All presses go in one packet, so nothing can slip between them.
pub fn click(at: [i32; 2], button: sc_core::protocol::Button, times: u8, allowed: Allowed) -> Result<(), Cut> {
    let (down, up) = buttons(button);
    let packet: Vec<_> = (0..times.clamp(1, 3)).flat_map(|_| [mouse(down, Some(at), 0), mouse(up, Some(at), 0)]).collect();
    check(allowed)?;
    send(&packet)
}

/// Positive `clicks` scroll down.
pub fn wheel(at: [i32; 2], clicks: i32, allowed: Allowed) -> Result<(), Cut> {
    check(allowed)?;
    send(&[mouse(MOUSEEVENTF_WHEEL, Some(at), -clicks.clamp(-50, 50) * 120)])
}

/// Holds the left button from `from` to `to`. Whatever happens, the button is let go. Once the
/// button went down, any stop or failure means part of the drag may be there (review 2).
pub fn drag(from: [i32; 2], to: [i32; 2], time: Duration, allowed: Allowed) -> Result<(), Cut> {
    hold_down(&[VK_LBUTTON.0], Some(from), allowed)?;
    let moved = move_to(to, time.max(Duration::from_millis(60)), allowed);
    let_go()?;
    moved.map_err(|_| Cut::Partly)
}

/// The keys and buttons Hands itself holds down, as virtual keys; buttons are VK_LBUTTON and so on (review 2, critical 4).
static HELD: Mutex<Vec<u16>> = Mutex::new(vec![]);
/// The key guard's standard input: one line per key or button Hands holds ("+vk") or lets go ("-vk").
static GUARD: Mutex<Option<Box<dyn Write + Send>>> = Mutex::new(None);

fn tell_guard(line: &str) -> bool {
    let mut g = GUARD.lock().unwrap_or_else(|e| e.into_inner());
    g.as_mut().is_some_and(|w| writeln!(w, "{line}").and_then(|_| w.flush()).is_ok())
}

/// A key or button going down (`up` false) or up. Buttons go down at `at`.
fn press(vk: u16, at: Option<[i32; 2]>, up: bool) -> INPUT {
    let b = |b| buttons(b);
    let flags = match VIRTUAL_KEY(vk) {
        VK_LBUTTON => b(sc_core::protocol::Button::Left),
        VK_RBUTTON => b(sc_core::protocol::Button::Right),
        VK_MBUTTON => b(sc_core::protocol::Button::Middle),
        k => return key(k, 0, up),
    };
    mouse(if up { flags.1 } else { flags.0 }, if up { None } else { at }, 0)
}

/// The guard learns first, so it can let go even if Hands dies right after the key went down.
/// No guard, nothing that stays down. Registering, the stop check and the down event happen under
/// one lock, so a stop cannot let go in between and leave the key down (review 5, finding 2).
fn hold_down(vks: &[u16], at: Option<[i32; 2]>, allowed: Allowed) -> Result<(), Cut> {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    let n = held.len();
    let mut r = Ok(());
    for &vk in vks {
        if !tell_guard(&format!("+{vk}")) {
            r = Err(Cut::Failed("the key guard is not running, so I do not hold anything down".into()));
            break;
        }
        held.push(vk);
    }
    if let Err(e) = r.and_then(|_| check(allowed)) {
        held.drain(n..).for_each(|vk| _ = tell_guard(&format!("-{vk}")));
        return Err(e);
    }
    let down: Vec<_> = vks.iter().map(|&vk| press(vk, at, false)).collect();
    send(&down).inspect_err(|_| _ = let_go_of(&mut held))
}

/// Lets go of what Hands holds, last pressed first, and only once, whichever thread comes first.
fn let_go() -> Result<(), Cut> {
    let_go_of(&mut HELD.lock().unwrap_or_else(|e| e.into_inner()))
}

/// Each release is tried three times. One that still fails stays with the guard, which lets go
/// when Hands closes, and the step fails (review 5, finding 4).
fn let_go_of(held: &mut Vec<u16>) -> Result<(), Cut> {
    let mut stuck = false;
    for vk in std::mem::take(held).into_iter().rev() {
        if (0..3).any(|i| {
            if i > 0 {
                sleep(Duration::from_millis(10));
            }
            send(&[press(vk, None, true)]).is_ok()
        }) {
            tell_guard(&format!("-{vk}"));
        } else {
            stuck = true;
        }
    }
    if stuck {
        Err(Cut::Failed("Windows would not let go of a key or button I held. It goes up when Hands closes".into()))
    } else {
        Ok(())
    }
}

/// The longest a key or button is held, in seconds (setting `limits.hold_s`, audit row 30).
pub static MOST_HOLD_S: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(60);

pub fn most_hold() -> Duration {
    Duration::from_secs(MOST_HOLD_S.load(std::sync::atomic::Ordering::Relaxed).into())
}

/// Holds keys, or a button at `at`, for `time`, then lets go, also on stop or error. A stop after
/// the press means part of it happened.
pub fn hold(vks: &[u16], at: Option<[i32; 2]>, time: Duration, allowed: Allowed) -> Result<(), Cut> {
    if time > most_hold() {
        let most = most_hold().as_secs();
        return Err(Cut::Failed(format!("I hold keys or buttons for at most {most} seconds at a time (setting limits.hold_s)")));
    }
    hold_down(vks, at, allowed)?;
    let end = Instant::now() + time;
    let r = loop {
        let now = Instant::now();
        if now >= end {
            break Ok(());
        }
        if !allowed() {
            break Err(Cut::Partly);
        }
        sleep((end - now).min(Duration::from_millis(20)));
    };
    let_go()?;
    r
}

/// Starts the key guard (`exe --guard`) and waits until it says it is ready.
pub fn start_guard(exe: &std::path::Path) -> Result<(), String> {
    use std::io::BufRead;
    use std::os::windows::process::CommandExt;
    use std::process::{Command, Stdio};
    const NO_WINDOW: u32 = 0x0800_0000;
    let mut child = Command::new(exe)
        .arg("--guard")
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .creation_flags(NO_WINDOW)
        .spawn()
        .map_err(|e| format!("the key guard did not start: {e}"))?;
    let mut line = String::new();
    let out = child.stdout.take().ok_or("the key guard did not start")?;
    std::io::BufReader::new(out).read_line(&mut line).map_err(|e| e.to_string())?;
    if line.trim() != "ready" {
        return Err("the key guard did not say it was ready".into());
    }
    let stdin = child.stdin.take().ok_or("the key guard did not start")?;
    *GUARD.lock().unwrap_or_else(|e| e.into_inner()) = Some(Box::new(stdin));
    Ok(())
}

/// What Hands still holds after these guard lines.
fn held_after<'a>(lines: impl IntoIterator<Item = &'a str>) -> Vec<u16> {
    let mut held = vec![];
    for l in lines {
        match (l.get(..1), l.get(1..).and_then(|n| n.trim().parse::<u16>().ok())) {
            (Some("+"), Some(vk)) => held.push(vk),
            (Some("-"), Some(vk)) => held.retain(|&h| h != vk),
            _ => {}
        }
    }
    held
}

/// `sc-hands.exe --guard`: reads Hands' lines until Hands is gone (its end of the pipe closes),
/// then lets go of each key or button only if Hands held it and it is still down.
pub fn guard() {
    use std::io::BufRead;
    println!("ready");
    let lines: Vec<String> = std::io::stdin().lock().lines().map_while(Result::ok).collect();
    for vk in held_after(lines.iter().map(String::as_str)).into_iter().rev() {
        if unsafe { GetAsyncKeyState(vk as i32) } as u16 & 0x8000 != 0 {
            let _ = send(&[press(vk, None, true)]);
        }
    }
}

fn key(vk: VIRTUAL_KEY, unicode: u16, up: bool) -> INPUT {
    let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
    let scan = if unicode != 0 {
        flags |= KEYEVENTF_UNICODE;
        unicode
    } else {
        if EXTENDED.contains(&vk) {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        unsafe { MapVirtualKeyW(vk.0 as u32, MAPVK_VK_TO_VSC) as u16 }
    };
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: vk, wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: mark() } },
    }
}
const EXTENDED: [VIRTUAL_KEY; 14] = [
    VK_UP,
    VK_DOWN,
    VK_LEFT,
    VK_RIGHT,
    VK_HOME,
    VK_END,
    VK_PRIOR,
    VK_NEXT,
    VK_INSERT,
    VK_DELETE,
    VK_RCONTROL,
    VK_RMENU,
    VK_LWIN,
    VK_RWIN,
];

/// "ctrl+shift+t" as virtual keys: modifiers first, the main key last.
pub fn parse_keys(combo: &str) -> Result<Vec<VIRTUAL_KEY>, String> {
    let mut keys = vec![];
    for k in combo.split('+').map(str::trim) {
        let found = vk(k).map(|v| vec![v]).or_else(|| on_layout(k));
        keys.extend(found.ok_or_else(|| format!("I do not know the key \"{k}\""))?);
    }
    if keys.is_empty() || keys.len() > 4 {
        return Err("a shortcut has one to four keys".into());
    }
    Ok(keys)
}

pub fn vk(name: &str) -> Option<VIRTUAL_KEY> {
    let n = name.to_ascii_lowercase();
    let b = n.as_bytes();
    Some(match n.as_str() {
        "ctrl" | "control" => VK_CONTROL,
        "shift" => VK_SHIFT,
        "alt" => VK_MENU,
        "win" => VK_LWIN,
        "enter" | "return" => VK_RETURN,
        "esc" | "escape" => VK_ESCAPE,
        "tab" => VK_TAB,
        "space" => VK_SPACE,
        "backspace" => VK_BACK,
        "delete" | "del" => VK_DELETE,
        "insert" => VK_INSERT,
        "home" => VK_HOME,
        "end" => VK_END,
        "pageup" => VK_PRIOR,
        "pagedown" => VK_NEXT,
        "up" => VK_UP,
        "down" => VK_DOWN,
        "left" => VK_LEFT,
        "right" => VK_RIGHT,
        "plus" => VK_OEM_PLUS,
        "minus" => VK_OEM_MINUS,
        "volumeup" => VK_VOLUME_UP,
        "volumedown" => VK_VOLUME_DOWN,
        "volumemute" => VK_VOLUME_MUTE,
        "playpause" => VK_MEDIA_PLAY_PAUSE,
        "nexttrack" => VK_MEDIA_NEXT_TRACK,
        // One key alone as the talk key (r33c).
        "rightctrl" | "rctrl" => VK_RCONTROL,
        "leftctrl" | "lctrl" => VK_LCONTROL,
        "rightalt" | "ralt" | "altgr" => VK_RMENU,
        "rightshift" | "rshift" => VK_RSHIFT,
        "capslock" => VK_CAPITAL,
        "pause" | "break" => VK_PAUSE,
        "scrolllock" => VK_SCROLL,
        "prevtrack" => VK_MEDIA_PREV_TRACK,
        _ if b.len() == 1 && b[0].is_ascii_alphanumeric() => VIRTUAL_KEY(b[0].to_ascii_uppercase() as u16),
        _ if b.len() >= 2 && b[0] == b'f' => match n[1..].parse::<u16>() {
            Ok(i @ 1..=24) => VIRTUAL_KEY(VK_F1.0 + i - 1),
            _ => return None,
        },
        _ => return None,
    })
}

/// A punctuation key as the active keyboard layout of the window in front has it, with the
/// modifiers it needs there, such as Shift for "?" on a US keyboard (review 2).
fn on_layout(k: &str) -> Option<Vec<VIRTUAL_KEY>> {
    let mut chars = k.chars();
    let (Some(c), None) = (chars.next(), chars.next()) else { return None };
    let c = u16::try_from(c as u32).ok().filter(|_| c.is_ascii_graphic())?;
    let layout = unsafe {
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowThreadProcessId};
        GetKeyboardLayout(GetWindowThreadProcessId(GetForegroundWindow(), None))
    };
    let scan = unsafe { VkKeyScanExW(c, layout) };
    if scan == -1 {
        return None;
    }
    let mut keys: Vec<_> = [(1, VK_SHIFT), (2, VK_CONTROL), (4, VK_MENU)]
        .into_iter()
        .filter(|(bit, _)| (scan >> 8) & bit != 0)
        .map(|(_, v)| v)
        .collect();
    keys.push(VIRTUAL_KEY(scan as u16 & 0xFF));
    Some(keys)
}

/// Presses a shortcut: everything down, then everything up, in one packet.
pub fn keys(combo: &str, allowed: Allowed) -> Result<(), Cut> {
    let keys = parse_keys(combo).map_err(Cut::Failed)?;
    let mut packet: Vec<_> = keys.iter().map(|k| key(*k, 0, false)).collect();
    packet.extend(keys.iter().rev().map(|k| key(*k, 0, true)));
    check(allowed)?;
    send(&packet)
}

/// Longer texts go through the clipboard, because typing them takes too long.
pub const PASTE_FROM: usize = 200;

/// Pastes `text`; None: the clipboard could not be saved, so nothing was done.
pub fn paste(text: &str, allowed: Allowed) -> Result<Option<Restore>, Cut> {
    let Some(r) = Restore::put(text) else { return Ok(None) };
    keys("ctrl+v", allowed)?;
    Ok(Some(r))
}

/// Types text as Unicode packets. Stopping is checked between packets.
pub fn type_text(text: &str, allowed: Allowed) -> Result<Option<Restore>, Cut> {
    let text = text.replace("\r\n", "\n");
    if text.chars().count() >= PASTE_FROM
        && let Some(r) = paste(&text, allowed)?
    {
        return Ok(Some(r));
    }
    // Up to 32 units a packet, split only between characters so no surrogate pair is cut.
    let mut chunks: Vec<Vec<u16>> = vec![vec![]];
    for c in text.chars() {
        let mut buf = [0u16; 2];
        let units = c.encode_utf16(&mut buf);
        if chunks.last().is_some_and(|l| l.len() + units.len() > 32) {
            chunks.push(vec![]);
        }
        chunks.last_mut().unwrap_or(&mut vec![]).extend_from_slice(units);
    }
    for (i, chunk) in chunks.iter().enumerate() {
        let packet: Vec<_> = chunk
            .iter()
            .flat_map(|&u| match u {
                0x0A => [key(VK_RETURN, 0, false), key(VK_RETURN, 0, true)],
                u => [key(VIRTUAL_KEY(0), u, false), key(VIRTUAL_KEY(0), u, true)],
            })
            .collect();
        let sent = check(allowed).and_then(|_| send(&packet));
        if i > 0 {
            sent.map_err(|_| Cut::Partly)?;
        } else {
            sent?;
        }
    }
    Ok(None)
}

/// Lets go of what Hands itself holds down, never the person's keys or buttons (review 2). Keys
/// never stay down: each shortcut and text goes down and up in one packet.
pub fn release_ours() {
    let _ = let_go();
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    #[test]
    fn every_pixel_lands_exactly() {
        for (left, size) in [(0, 1920), (-1920, 3840), (0, 1366), (-2560, 6400), (0, 7)] {
            for x in left..left + size {
                let n = to_normal(x, left, size) as i64;
                assert_eq!(left as i64 + n * size as i64 / 65536, x as i64, "size {size}");
            }
        }
    }

    /// The guard and what is held are shared by the whole process.
    static SERIAL: Mutex<()> = Mutex::new(());

    /// Records instead of sending. `n` checks pass, then the person takes over.
    pub(crate) fn fake<T>(n: usize, f: impl FnOnce(&dyn Fn() -> bool) -> T) -> (T, Vec<INPUT>) {
        FAKE.with(|v| *v.borrow_mut() = Some(vec![]));
        let left = std::cell::Cell::new(n);
        let allowed = || {
            let l = left.get();
            left.set(l.saturating_sub(1));
            l > 0
        };
        let out = f(&allowed);
        (out, FAKE.with(|v| v.borrow_mut().take().unwrap()))
    }

    /// Review 2: once a packet was sent, a stop says "part of it may be there", and no
    /// surrogate pair is ever split between packets.
    #[test]
    fn a_stop_after_the_first_packet_is_partly() {
        let text = "a😀".repeat(20);
        assert_eq!(fake(0, |a| type_text(&text, a).err()).0, Some(Cut::Stopped));
        let (r, sent) = fake(1, |a| type_text(&text, a).err());
        assert_eq!(r, Some(Cut::Partly));
        let units: Vec<u16> = sent.iter().map(|i| unsafe { i.Anonymous.ki.wScan }).step_by(2).collect();
        assert!(String::from_utf16(&units).is_ok_and(|t| text.starts_with(&t)), "a pair was split");
        let (r, all) = fake(99, |a| type_text(&text, a).is_ok());
        assert!(r && all.len() == text.encode_utf16().count() * 2);
    }

    /// Review 2, critical 4: only a button Hands itself pressed is let go, never the person's.
    #[test]
    fn only_our_own_button_is_let_go() {
        let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        assert!(fake(0, |_| release_ours()).1.is_empty(), "let go of a button that is not ours");
        *GUARD.lock().unwrap() = None;
        let (r, sent) = fake(9, |a| drag([1, 1], [2, 2], Duration::ZERO, a));
        assert!(matches!(r, Err(Cut::Failed(_))) && sent.is_empty(), "held a button with no guard");
        *GUARD.lock().unwrap() = Some(Box::new(std::io::sink()));
        let (r, sent) = fake(2, |a| drag([1, 1], [300, 300], Duration::from_millis(80), a));
        assert_eq!(r, Err(Cut::Partly), "a drag stopped after the button went down");
        let up = |i: &INPUT| unsafe { i.Anonymous.mi.dwFlags } & MOUSEEVENTF_LEFTUP == MOUSEEVENTF_LEFTUP;
        assert!(sent.last().is_some_and(up) && sent.iter().filter(|i| up(i)).count() == 1);
        assert!(fake(0, |_| release_ours()).1.is_empty(), "let go twice");
        assert_eq!(held_after(["+1", "+16", "-1", "+87"]), [16, 87]);
        assert!(held_after(["+1", "-1", "+", "x"]).is_empty());
    }

    /// Claude 4's hold: held keys are let go on stop, last pressed first, and never held without the guard.
    #[test]
    fn held_keys_are_let_go_on_stop() {
        let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        let vks = [VK_SHIFT.0, b'W' as u16];
        *GUARD.lock().unwrap() = None;
        let (r, sent) = fake(9, |a| hold(&vks, None, Duration::from_millis(50), a));
        assert!(matches!(r, Err(Cut::Failed(_))) && sent.is_empty(), "held keys with no guard");
        *GUARD.lock().unwrap() = Some(Box::new(std::io::sink()));
        let (r, sent) = fake(3, |a| hold(&vks, None, Duration::from_secs(5), a));
        assert_eq!(r, Err(Cut::Partly), "a stop while holding");
        let k = |i: &INPUT| unsafe { (i.Anonymous.ki.wVk.0, i.Anonymous.ki.dwFlags & KEYEVENTF_KEYUP == KEYEVENTF_KEYUP) };
        let got: Vec<_> = sent.iter().map(k).collect();
        assert_eq!(got, [(vks[0], false), (vks[1], false), (vks[1], true), (vks[0], true)]);
        assert!(HELD.lock().unwrap().is_empty() && fake(0, |_| release_ours()).1.is_empty(), "let go twice");
        // Longer than setting `limits.hold_s` allows (audit row 30).
        let (r, _) = fake(9, |a| hold(&vks, None, Duration::from_secs(3601), a));
        assert!(matches!(r, Err(Cut::Failed(_))));
    }

    /// Review 5, finding 2: a stop that comes between registering a hold and its down event waits
    /// for the down, then lets go, so nothing stays down.
    #[test]
    fn a_stop_in_the_gap_leaves_nothing_down() {
        let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        *GUARD.lock().unwrap() = Some(Box::new(std::io::sink()));
        let vks = [VK_SHIFT.0, b'W' as u16];
        let (calls, stop) = (std::cell::Cell::new(0), std::cell::RefCell::new(None));
        let allowed = || {
            calls.set(calls.get() + 1);
            if calls.get() == 1 {
                // The check inside hold_down, after registering: a stop arrives on another thread now.
                *stop.borrow_mut() = Some(std::thread::spawn(|| {
                    FAKE.with(|v| *v.borrow_mut() = Some(vec![]));
                    release_ours();
                    FAKE.with(|v| v.borrow_mut().take().unwrap())
                }));
                sleep(Duration::from_millis(50));
            }
            calls.get() == 1
        };
        let (r, mut sent) = fake(0, |_| hold(&vks, None, Duration::from_secs(5), &allowed));
        sent.extend(stop.take().unwrap().join().unwrap());
        sent.sort_by_key(|i| unsafe { i.Anonymous.ki.time });
        let k = |i: &INPUT| unsafe { (i.Anonymous.ki.wVk.0, i.Anonymous.ki.dwFlags & KEYEVENTF_KEYUP == KEYEVENTF_KEYUP) };
        assert_eq!(r, Err(Cut::Partly));
        assert_eq!(sent.iter().map(k).collect::<Vec<_>>(), [(vks[0], false), (vks[1], false), (vks[1], true), (vks[0], true)]);
    }

    /// Review 5, finding 4: a release is retried; one that keeps failing stays with the guard and the step fails.
    #[test]
    fn a_failed_release_stays_with_the_guard() {
        let _one = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
        #[derive(Clone, Default)]
        struct Lines(std::sync::Arc<Mutex<Vec<u8>>>);
        impl Write for Lines {
            fn write(&mut self, b: &[u8]) -> std::io::Result<usize> {
                self.0.lock().unwrap().write(b)
            }
            fn flush(&mut self) -> std::io::Result<()> {
                Ok(())
            }
        }
        let vks = [VK_SHIFT.0, b'W' as u16];
        for (fails, stuck) in [(2, vec![]), (3, vec![vks[1]])] {
            let lines = Lines::default();
            *GUARD.lock().unwrap() = Some(Box::new(lines.clone()));
            let (r, sent) = fake(1, |a| {
                // The stop comes while holding, and then Windows refuses the first `fails` releases.
                let a = || {
                    a() || {
                        FAIL.with(|f| f.set(fails));
                        false
                    }
                };
                hold(&vks, None, Duration::from_secs(5), &a)
            });
            let text = String::from_utf8(lines.0.lock().unwrap().clone()).unwrap();
            assert_eq!(held_after(text.lines()), stuck, "{text}");
            assert_eq!(sent.len(), 4 - stuck.len());
            if stuck.is_empty() {
                assert_eq!(r, Err(Cut::Partly));
            } else {
                assert!(matches!(r, Err(Cut::Failed(_))), "{r:?}");
            }
        }
        *GUARD.lock().unwrap() = Some(Box::new(std::io::sink()));
    }

    #[test]
    fn keys_parse() {
        assert_eq!(parse_keys("ctrl+shift+T").unwrap(), [VK_CONTROL, VK_SHIFT, VIRTUAL_KEY(b'T' as u16)]);
        assert_eq!(parse_keys("f12").unwrap(), [VK_F12]);
        // Punctuation goes by the active keyboard layout, with the Shift it needs there.
        let slash = parse_keys("ctrl+/").unwrap();
        assert_eq!(slash[0], VK_CONTROL);
        assert!(slash.len() <= 3 && !slash.contains(&VIRTUAL_KEY(b'/' as u16)), "{slash:?}");
        assert!(parse_keys("ctrl+banana").is_err());
        assert!(parse_keys("f25").is_err());
        assert_ne!(mark(), 0);
    }
}
