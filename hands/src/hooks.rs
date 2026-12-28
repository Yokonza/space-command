//! Stop key, takeover and our own shortcuts (part 6; A2, A3, C7).
//!
//! Low-level hooks on their own high-priority thread that does nothing else. The stop key works
//! always, even when every other part is busy or frozen. Keys are never logged or stored:
//! each one is compared with our shortcuts and forgotten.

use crate::input::{mark, parse_keys};
use sc_core::protocol::{Event, StopBy};
use sc_core::session::Control;
use std::cell::{Cell, RefCell};
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering::SeqCst};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, OnceLock};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::Threading::{GetCurrentThread, GetCurrentThreadId, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Who the hooks stop and tell. r35t: a second `start` (many tests in one process) hands them over;
/// a `OnceLock` here kept the first task, so a later task was never stopped.
static OWNER: Mutex<Option<(Arc<Control>, Sender<Event>)>> = Mutex::new(None);
static THREADS: OnceLock<()> = OnceLock::new();
/// Stop, talk and bar, as `combo` numbers. 0 is off.
static KEYS: [AtomicU32; 3] = [AtomicU32::new(0), AtomicU32::new(0), AtomicU32::new(0)];
static TAKEOVER: AtomicBool = AtomicBool::new(true);
/// A task is open, so a person's input means "let me".
static ACTIVE: AtomicBool = AtomicBool::new(false);
/// The approval window is open: the person's clicks there must not stop the task.
static ASKING: AtomicBool = AtomicBool::new(false);
/// Counts the person's mouse and key input: every hook event except our own. Injected input from other
/// programs counts, since the touch keyboard, voice typing and eye control inject. The phantom that resets
/// the system's last-input clock sends no hook event, so it never counts.
static PERSON: AtomicU64 = AtomicU64::new(0);

/// Changes whenever the person uses mouse or keys, while the hooks run.
pub fn person_input() -> u64 {
    PERSON.load(SeqCst)
}

/// The person's keys and mouse buttons, without plain mouse moves: what can move the cursor in a text box (r36o).
static PRESSED: AtomicU64 = AtomicU64::new(0);
pub fn person_pressed() -> u64 {
    PRESSED.load(SeqCst)
}

#[cfg(test)]
pub fn press_for_tests() {
    PRESSED.fetch_add(1, SeqCst);
}

/// Input we sent ourselves: injected and carrying our mark.
fn ours(injected: bool, extra: usize) -> bool {
    injected && extra == mark()
}

/// r36p, setting "Keep working when another program moves the mouse" (off by default): input
/// another program sends (remote control, macro tools) does not pause a task. The Stop key always works.
static OTHERS: AtomicBool = AtomicBool::new(false);

pub fn set_others(on: bool) {
    OTHERS.store(on, SeqCst);
}

/// Input another program sent while the person chose that it does not pause a task. Ours is never this.
fn other_ok(injected: bool, extra: usize, on: bool) -> bool {
    on && injected && !ours(injected, extra)
}

/// Counts one hook event as the person's unless it is ours (or another program's, when allowed). Returns whether it
/// is not ours.
fn note(injected: bool, extra: usize) -> bool {
    let person = !ours(injected, extra);
    if person && !other_ok(injected, extra, OTHERS.load(SeqCst)) {
        PERSON.fetch_add(1, SeqCst);
    }
    person
}

/// A reserved key code that no keyboard has. A program sent it (injected, no mark) when our main window came to the front
/// during an order, and the order ended with "you typed" (seen in the test room, 27 Dec; most likely the web engine).
const NO_KEY: u32 = 0xB9;

/// `note` for a key. `NO_KEY` from a program is nobody's: not the person's, and not another program's work either.
fn note_key(vk: u32, injected: bool, extra: usize) -> bool {
    !(injected && vk == NO_KEY) && note(injected, extra)
}

const CTRL: u32 = 1 << 16;
const SHIFT: u32 = 2 << 16;
const ALT: u32 = 4 << 16;
const WIN: u32 = 8 << 16;
/// A tap key: one modifier key alone, pressed and released with nothing between.
const TAP: u32 = 16 << 16;
/// A tap is shorter than this.
pub const TAP_MS: u64 = 400;
/// One movement of the mouse up to this far (pixels) is a resting hand or a knock at the desk, not a grab (H8).
const NUDGE: i64 = 15;
/// A rest this long ends one movement.
const REST_MS: u64 = 300;

/// Held this long, a shortcut made of modifiers only starts.
pub const HOLD_MS: u64 = 150;

/// "ctrl+alt+space" as one number: the main key plus modifier bits. Modifiers only, such as
/// "ctrl+win", have main key 0.
pub fn combo(s: &str) -> Option<u32> {
    let keys = parse_keys(s).ok()?;
    // One side's modifier alone (Right Ctrl) is a tap key: it counts only when tapped by itself (r33c).
    if let [k] = keys[..]
        && matches!(k, VK_RCONTROL | VK_LCONTROL | VK_RMENU | VK_LMENU | VK_RSHIFT | VK_LSHIFT)
    {
        return Some(k.0 as u32 | TAP);
    }
    let (main, mods) = match keys.split_last()? {
        (m, rest) if modifier(m.0 as u32) == 0 => (m.0 as u32, rest),
        _ => (0, &keys[..]),
    };
    let mut c = main;
    for m in mods {
        let bit = modifier(m.0 as u32);
        if bit == 0 {
            return None;
        }
        c |= bit;
    }
    Some(c)
}

/// A talk key that only taps (Right Ctrl alone): it has no hold, so its press and release come together.
pub fn tap_only(s: &str) -> bool {
    combo(s).is_some_and(|c| c & TAP != 0)
}

fn modifier(vk: u32) -> u32 {
    match VIRTUAL_KEY(vk as u16) {
        VK_CONTROL | VK_LCONTROL | VK_RCONTROL => CTRL,
        VK_SHIFT | VK_LSHIFT | VK_RSHIFT => SHIFT,
        VK_MENU | VK_LMENU | VK_RMENU => ALT,
        VK_LWIN | VK_RWIN => WIN,
        _ => 0,
    }
}

/// Stop before any shortcuts are set, so Hands never runs without one (FUNC-005).
pub const DEFAULT_STOP: &str = "ctrl+alt+backspace";

/// Our shortcuts as (name, keys), checked together: each one readable, Stop never empty, no two the same.
pub fn check_keys(keys: &[(&str, &str)]) -> Result<(), String> {
    let label = |name: &str| {
        match name {
            "stop" => "Stop",
            "talk" => "Talk",
            "bar" => "Command bar",
            "pause" => "Pause",
            "show" => "Open window",
            "dictate" => "Dictation",
            other => other,
        }
        .to_string()
    };
    let mut seen: Vec<(u32, &str)> = vec![];
    for &(name, k) in keys {
        if k.trim().is_empty() {
            if name == "stop" {
                return Err("The Stop shortcut cannot be empty. Stop must always work.".into());
            }
            continue;
        }
        let c = combo(k).ok_or(format!("I cannot read \"{k}\" as a shortcut. Try one like ctrl+alt+backspace."))?;
        if let Some((_, other)) = seen.iter().find(|s| s.0 == c) {
            return Err(format!("\"{k}\" is already the {} shortcut. Pick another one.", label(other)));
        }
        seen.push((c, name));
    }
    Ok(())
}

/// Sets Stop, talk and bar. A set that fails `check_keys` is refused and the keys in use stay.
/// Returns the ones another program already uses.
pub fn set_keys(stop: &str, talk: &str, bar: &str) -> Result<Vec<String>, String> {
    check_keys(&[("stop", stop), ("talk", talk), ("bar", bar)])?;
    let mut taken = vec![];
    for (i, k) in [stop, talk, bar].into_iter().enumerate() {
        let c = combo(k).unwrap_or(0);
        KEYS[i].store(c, SeqCst);
        if c != 0 && taken_by_other(c) {
            taken.push(k.to_string());
        }
    }
    Ok(taken)
}

fn taken_by_other(c: u32) -> bool {
    // RegisterHotKey cannot test modifiers alone. Wispr Flow uses them for its talk key.
    if c & 0xFFFF == 0 || c & TAP != 0 {
        return wispr_running();
    }
    let bits = c >> 16;
    let mods = [(1, MOD_CONTROL), (2, MOD_SHIFT), (4, MOD_ALT), (8, MOD_WIN)]
        .iter()
        .filter(|(b, _)| bits & b != 0)
        .fold(HOT_KEY_MODIFIERS(0), |a, (_, m)| a | *m);
    unsafe {
        if RegisterHotKey(None, 0x5C01, mods | MOD_NOREPEAT, c & 0xFFFF).is_err() {
            return true;
        }
        let _ = UnregisterHotKey(None, 0x5C01);
    }
    false
}

fn wispr_running() -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Diagnostics::ToolHelp::*;
    unsafe {
        let Ok(snap) = CreateToolhelp32Snapshot(TH32CS_SNAPPROCESS, 0) else { return false };
        let mut e = PROCESSENTRY32W { dwSize: size_of::<PROCESSENTRY32W>() as u32, ..Default::default() };
        let mut found = false;
        let mut more = Process32FirstW(snap, &mut e).is_ok();
        while more && !found {
            let n = e.szExeFile.iter().position(|c| *c == 0).unwrap_or(e.szExeFile.len());
            found = String::from_utf16_lossy(&e.szExeFile[..n]).to_lowercase().contains("wispr");
            more = Process32NextW(snap, &mut e).is_ok();
        }
        let _ = CloseHandle(snap);
        found
    }
}

/// Our shortcut used Alt or Win, so releasing them would open the Start menu, a menu bar or
/// switch the keyboard language unless Windows sees another key first.
pub fn needs_mask(c: u32) -> bool {
    c & (ALT | WIN) != 0
}

pub fn set_takeover(on: bool) {
    TAKEOVER.store(on, SeqCst);
}
pub fn set_active(on: bool) {
    ACTIVE.store(on, SeqCst);
    // r35e: the screen and the PC stay on while a task acts, never after a Stop.
    crate::awake::hold(on && stop_of().is_none_or(|s| s.ticket().is_some()));
}
pub fn set_asking(on: bool) {
    ASKING.store(on, SeqCst);
}

/// Only the stop key is told again while stopped: the app takes back a shutdown that waits for its time.
fn told(was_running: bool, by: StopBy) -> bool {
    was_running || by == StopBy::Key
}

/// Stops once.
pub fn halt(by: StopBy) {
    let Some(stop) = stop_of() else { return crate::teach::cancel() };
    let was_running = stop.ticket().is_some();
    stop.stop();
    crate::awake::hold(false);
    // r33q: a shutdown, sleep or sign-out that waits never happens after a stop. r35h: locking the PC is no such stop.
    if by != StopBy::System {
        crate::pc::power::cancel();
    }
    // Every stop ends a recording too, even when nothing was acting (review 9, rank 1). After the pause, so a
    // recording that is starting now either sees the pause or is ended here (review 10, #1).
    crate::teach::cancel();
    if told(was_running, by) {
        tell(Event::Stopped { by });
    }
}
fn owner() -> std::sync::MutexGuard<'static, Option<(Arc<Control>, Sender<Event>)>> {
    OWNER.lock().unwrap_or_else(|e| e.into_inner())
}
fn stop_of() -> Option<Arc<Control>> {
    owner().as_ref().map(|o| o.0.clone())
}
fn hand_over(stop: Arc<Control>, events: Sender<Event>) {
    *owner() = Some((stop, events));
}
fn tell(e: Event) {
    if let Some(o) = owner().as_ref() {
        let _ = o.1.send(e);
    }
}

#[derive(Debug, PartialEq)]
pub enum Hit {
    Stop,
    TalkDown,
    TalkUp,
    Bar,
    /// The person typed while it was acting.
    Person,
    /// The tap key was tapped: one press of the talk key.
    Tap,
    /// Escape twice within a second, nothing between. The key still goes to the program.
    EscTwice,
}

/// What one key means. Pure, so it can be tested without pressing anything.
/// A swallowed modifier release means: send the mask key, then that release.
#[derive(Default)]
pub struct Keyboard {
    swallowed: u32,
    talk_held: bool,
    /// A modifier-only shortcut waiting for `HOLD_MS`: which one, its bits, since when.
    pending: Option<(usize, u32, u64)>,
    /// The modifier-only shortcut that started, as bits.
    held: u32,
    /// Hide the next modifier release from Windows.
    mask: bool,
    /// The tap key is down: since when, while nothing else was pressed (None once spoiled).
    tap: Option<u64>,
    tap_down: bool,
    /// Escape: when it was pressed once, and whether it is still down (it repeats).
    esc: Option<u64>,
    esc_down: bool,
}
impl Keyboard {
    /// Returns whether to swallow the key, and what it meant. `now` is in milliseconds.
    pub fn key(&mut self, vk: u32, down: bool, mods: u32, keys: [u32; 3], watching: bool, now: u64) -> (bool, Option<Hit>) {
        if keys[1] & TAP != 0
            && let Some(r) = self.tap_key(vk, down, mods, keys[1] & 0xFFFF, now)
        {
            return r;
        }
        if vk != VK_ESCAPE.0 as u32 {
            self.esc = self.esc.filter(|_| !down);
        } else if !std::mem::replace(&mut self.esc_down, down) && down && mods == 0 {
            if self.esc.take().is_some_and(|t| now - t < 1000) {
                return (false, Some(Hit::EscTwice));
            }
            self.esc = Some(now);
        }
        let bit = modifier(vk);
        if !down {
            if vk == self.swallowed && vk != 0 {
                self.swallowed = 0;
                let up = std::mem::take(&mut self.talk_held).then_some(Hit::TalkUp);
                return (true, up);
            }
            if bit == 0 {
                return (false, None);
            }
            if self.pending.is_some_and(|p| p.1 & bit != 0) {
                self.pending = None;
            }
            let up = if self.held & bit != 0 { self.end() } else { None };
            return (std::mem::take(&mut self.mask), up);
        }
        // A key held down repeats. The repeats belong to the shortcut too.
        if vk == self.swallowed {
            return (true, None);
        }
        if bit != 0 {
            let c = mods | bit;
            let Some(i) = keys.iter().position(|k| *k != 0 && *k == c) else {
                self.pending = None;
                return (false, self.end());
            };
            match self.pending {
                _ if self.held == c => {}
                Some((_, p, _)) if p == c => return (false, self.tick(now)),
                _ => self.pending = Some((i, c, now)),
            }
            return (false, None);
        }
        // Any other key cancels a modifier-only shortcut, or ends it and goes through.
        self.pending = None;
        if let Some(up) = self.end() {
            return (false, Some(up));
        }
        let c = vk | mods;
        let Some(i) = keys.iter().position(|k| *k != 0 && *k == c) else {
            return (false, (watching && bit == 0).then_some(Hit::Person));
        };
        self.swallowed = vk;
        (true, Some(self.fire(i, c)))
    }

    /// The tap key alone: Some when the key was the tap key. Any other key spoils a tap under way.
    fn tap_key(&mut self, vk: u32, down: bool, mods: u32, tap: u32, now: u64) -> Option<(bool, Option<Hit>)> {
        if vk != tap {
            if down {
                self.tap = None;
            }
            return None;
        }
        if down {
            if !std::mem::replace(&mut self.tap_down, true) {
                self.tap = (mods == 0).then_some(now);
            }
            return Some((false, None));
        }
        self.tap_down = false;
        let hit = self.tap.take().filter(|t| now.saturating_sub(*t) < TAP_MS).map(|_| Hit::Tap);
        // Alt or Win alone would open a menu: its release goes after the mask key.
        Some((hit.is_some() && modifier(vk) & (ALT | WIN) != 0, hit))
    }

    /// A click (Ctrl+click) spoils a tap under way.
    pub fn spoil(&mut self) {
        self.tap = None;
    }

    /// Starts a waiting modifier-only shortcut once it was held long enough.
    pub fn tick(&mut self, now: u64) -> Option<Hit> {
        let (i, c, since) = self.pending?;
        if now < since + HOLD_MS {
            return None;
        }
        self.pending = None;
        self.held = c;
        Some(self.fire(i, c))
    }

    fn fire(&mut self, i: usize, c: u32) -> Hit {
        self.mask |= needs_mask(c);
        match i {
            0 => Hit::Stop,
            1 => {
                self.talk_held = true;
                Hit::TalkDown
            }
            _ => Hit::Bar,
        }
    }

    fn end(&mut self) -> Option<Hit> {
        self.held = 0;
        std::mem::take(&mut self.talk_held).then_some(Hit::TalkUp)
    }
}

/// The person's own movement of the mouse that goes on now.
#[derive(Default)]
struct Hand {
    by: [i64; 2],
    last: u64,
}

impl Hand {
    /// H8: whether this is a grab. Each movement counts alone, so small ones never add up over a long job.
    fn grabs(&mut self, by: [i32; 2], now: u64) -> bool {
        if now.saturating_sub(self.last) > REST_MS {
            self.by = [0, 0];
        }
        self.last = now;
        self.by = [0, 1].map(|i| self.by[i] + by[i] as i64);
        self.by[0].pow(2) + self.by[1].pow(2) > NUDGE.pow(2)
    }
}

thread_local!(static HAND: RefCell<Hand> = RefCell::default());

fn watching() -> bool {
    TAKEOVER.load(SeqCst) && ACTIVE.load(SeqCst) && !ASKING.load(SeqCst)
}

thread_local!(static KEYBOARD: Cell<Option<Keyboard>> = const { Cell::new(None) });

fn mods_down(except: u32) -> u32 {
    let down = |vk: VIRTUAL_KEY| unsafe { GetAsyncKeyState(vk.0 as i32) } as u16 & 0x8000 != 0;
    let mut m = 0;
    for (vk, bit) in [(VK_CONTROL, CTRL), (VK_SHIFT, SHIFT), (VK_MENU, ALT), (VK_LWIN, WIN), (VK_RWIN, WIN)] {
        if down(vk) && modifier(except) != bit {
            m |= bit;
        }
    }
    m
}

unsafe extern "system" fn on_key(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let k = unsafe { &*(l.0 as *const KBDLLHOOKSTRUCT) };
        let injected = k.flags.0 & LLKHF_INJECTED.0 != 0;
        let ours = !note_key(k.vkCode, injected, k.dwExtraInfo);
        if !ours {
            let down = matches!(w.0 as u32, WM_KEYDOWN | WM_SYSKEYDOWN);
            let keys = [0, 1, 2].map(|i| KEYS[i].load(SeqCst));
            let mods = if down { mods_down(k.vkCode) } else { 0 };
            if down && modifier(k.vkCode) == 0 {
                PRESSED.fetch_add(1, SeqCst);
            }
            if down && mods & (CTRL | ALT | WIN) == 0 && modifier(k.vkCode) == 0 {
                crate::teach::raw(crate::teach::Raw::Key(k.vkCode));
            }
            let (swallow, hit, wait) = KEYBOARD.with(|cell| {
                let mut kb = cell.take().unwrap_or_default();
                let was = kb.pending.is_some();
                let watch = watching() && !other_ok(injected, k.dwExtraInfo, OTHERS.load(SeqCst));
                let r = kb.key(k.vkCode, down, mods, keys, watch, ms());
                let wait = !was && kb.pending.is_some();
                cell.set(Some(kb));
                (r.0, r.1, wait)
            });
            act(hit);
            if wait {
                // A thread timer: WM_TIMER comes to the loop in `start`. A little extra so it is never early.
                unsafe { SetTimer(None, 0, HOLD_MS as u32 + 10, None) };
            }
            if swallow {
                if !down && modifier(k.vkCode) != 0 {
                    let extended = (k.flags.0 & LLKHF_EXTENDED.0 != 0) as isize;
                    let _ =
                        unsafe { PostThreadMessageW(GetCurrentThreadId(), WM_APP, WPARAM(k.vkCode as usize), LPARAM(extended)) };
                }
                return LRESULT(1);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// Milliseconds since the hooks started.
fn ms() -> u64 {
    static START: OnceLock<std::time::Instant> = OnceLock::new();
    START.get_or_init(std::time::Instant::now).elapsed().as_millis() as u64
}

fn act(hit: Option<Hit>) {
    match hit {
        Some(Hit::Stop) => halt(StopBy::Key),
        Some(Hit::Person) => halt(StopBy::Keyboard),
        Some(Hit::TalkDown) => tell(Event::TalkDown),
        Some(Hit::TalkUp) => tell(Event::TalkUp),
        Some(Hit::Bar) => tell(Event::Bar),
        // One press of the talk key: the app decides what it means (listen, stop listening, quit).
        Some(Hit::Tap) => {
            tell(Event::TalkDown);
            tell(Event::TalkUp);
        }
        Some(Hit::EscTwice) => tell(Event::EscTwice),
        None => {}
    }
}

/// Presses and releases the unassigned key 0xE8, then the held-back modifier release, all
/// marked as ours so the hook lets them pass.
fn send_mask(vk: u16, extended: bool) {
    let input = |vk: u16, up: bool, ext: bool| {
        let mut flags = if up { KEYEVENTF_KEYUP } else { KEYBD_EVENT_FLAGS(0) };
        if ext {
            flags |= KEYEVENTF_EXTENDEDKEY;
        }
        let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
        INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 {
                ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: mark() },
            },
        }
    };
    let packet = [input(0xE8, false, false), input(0xE8, true, false), input(vk, true, extended)];
    unsafe { SendInput(&packet, size_of::<INPUT>() as i32) };
}

unsafe extern "system" fn on_mouse(code: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if code == HC_ACTION as i32 {
        let m = unsafe { &*(l.0 as *const MSLLHOOKSTRUCT) };
        let at = [m.pt.x, m.pt.y];
        let injected = m.flags & LLMHF_INJECTED != 0;
        let ours = !note(injected, m.dwExtraInfo);
        if !ours && w.0 as u32 != WM_MOUSEMOVE {
            PRESSED.fetch_add(1, SeqCst);
        }
        if !ours && matches!(w.0 as u32, WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN | WM_XBUTTONDOWN | WM_MOUSEWHEEL) {
            KEYBOARD.with(|cell| {
                let mut kb = cell.take().unwrap_or_default();
                kb.spoil();
                cell.set(Some(kb));
            });
        }
        if !ours && w.0 as u32 == WM_LBUTTONDOWN {
            crate::teach::raw(crate::teach::Raw::Down(at));
        }
        if !ours && w.0 as u32 == WM_LBUTTONUP {
            crate::teach::raw(crate::teach::Raw::Click(at));
        }
        if !watching() {
            HAND.take();
        } else if !ours && !other_ok(injected, m.dwExtraInfo, OTHERS.load(SeqCst)) {
            // The hook runs before the pointer moves, so the difference is what the hand does now.
            let from = crate::input::cursor();
            let by = [at[0] - from[0], at[1] - from[1]];
            if w.0 as u32 != WM_MOUSEMOVE || HAND.with_borrow_mut(|h| h.grabs(by, ms())) {
                halt(StopBy::Mouse);
            }
        }
    }
    unsafe { CallNextHookEx(None, code, w, l) }
}

/// An administrator window in front pauses everything (plan, section 8).
extern "system" fn on_front(_: HWINEVENTHOOK, _: u32, hwnd: HWND, _: i32, _: i32, _: u32, _: u32) {
    if ACTIVE.load(SeqCst) && crate::reader::program_of(crate::reader::window_process(hwnd.0 as u64)).1 {
        halt(StopBy::Administrator);
    }
}

/// A lock, sleep or screen change counts as Stop (review 2). The stop number changes, so old
/// reads, pictures and tasks are no longer valid.
pub fn system_stop(message: u32, w: usize) -> bool {
    const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
    const WTS_SESSION_LOCK: usize = 7;
    const PBT_APMSUSPEND: usize = 4;
    match message {
        WM_WTSSESSION_CHANGE => w == WTS_SESSION_LOCK,
        WM_POWERBROADCAST => w == PBT_APMSUSPEND,
        WM_DISPLAYCHANGE => true,
        _ => false,
    }
}

/// Windows' lock (true) and unlock (false) messages (SEC-008).
pub fn lock_change(message: u32, w: usize) -> Option<bool> {
    const WM_WTSSESSION_CHANGE: u32 = 0x02B1;
    const WTS_SESSION_LOCK: usize = 7;
    const WTS_SESSION_UNLOCK: usize = 8;
    match (message, w) {
        (WM_WTSSESSION_CHANGE, WTS_SESSION_LOCK) => Some(true),
        (WM_WTSSESSION_CHANGE, WTS_SESSION_UNLOCK) => Some(false),
        _ => None,
    }
}

/// Whether this session is locked now, for a start behind the lock screen. Unknown counts as unlocked.
fn session_locked() -> bool {
    use windows::Win32::System::RemoteDesktop::*;
    unsafe {
        let mut info = windows::core::PWSTR::null();
        let mut len = 0;
        if WTSQuerySessionInformationW(
            Some(WTS_CURRENT_SERVER_HANDLE),
            WTS_CURRENT_SESSION,
            WTSSessionInfoEx,
            &mut info,
            &mut len,
        )
        .is_err()
            || info.is_null()
        {
            return false;
        }
        let ex = &*(info.0 as *const WTSINFOEXW);
        let locked = ex.Level == 1 && ex.Data.WTSInfoExLevel1.SessionFlags == WTS_SESSIONSTATE_LOCK as i32;
        WTSFreeMemory(info.0 as _);
        locked
    }
}

/// What Hands tells about the lock when it starts: locked or not, so an unlock it missed while it was down
/// never leaves the app thinking the PC is locked.
fn lock_at_start(locked: bool) -> Event {
    Event::Locked { on: locked }
}

extern "system" fn on_system(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
    if let Some(on) = lock_change(m, w.0) {
        tell(Event::Locked { on });
    }
    // r35m: a display change is a Stop only when the monitors really moved (never our own wake, never the same layout).
    if system_stop(m, w.0) && !(m == WM_DISPLAYCHANGE && !crate::awake::display_moved()) {
        halt(StopBy::System);
        // An open question closes as a no.
        crate::approve::close_all();
    }
    unsafe { DefWindowProcW(h, m, w, l) }
}

/// A hidden top-level window: Windows tells only such windows about sleep and screen changes.
unsafe fn watch_system() {
    use windows::Win32::System::RemoteDesktop::{NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification};
    let class = WNDCLASSW {
        lpfnWndProc: Some(on_system),
        lpszClassName: windows::core::w!("SpaceCommandHandsSystem"),
        ..Default::default()
    };
    unsafe {
        RegisterClassW(&class);
        let window = CreateWindowExW(WS_EX_TOOLWINDOW, class.lpszClassName, None, WS_POPUP, 0, 0, 0, 0, None, None, None, None);
        if let Ok(h) = window {
            let _ = WTSRegisterSessionNotification(h, NOTIFY_FOR_THIS_SESSION);
        }
    }
}

/// Starts the hook thread. Returns once the hooks are in place.
pub fn start(stop: Arc<Control>, events: Sender<Event>) -> Result<(), String> {
    hand_over(stop, events);
    let _ = KEYS[0].compare_exchange(0, combo(DEFAULT_STOP).unwrap_or(0), SeqCst, SeqCst);
    tell(lock_at_start(session_locked()));
    if THREADS.set(()).is_err() {
        return Ok(());
    }
    let (ready, started) = channel();
    std::thread::spawn(move || unsafe {
        let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
        let k = SetWindowsHookExW(WH_KEYBOARD_LL, Some(on_key), None, 0);
        let m = SetWindowsHookExW(WH_MOUSE_LL, Some(on_mouse), None, 0);
        let _ = ready.send(k.is_ok() && m.is_ok());
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            match msg.message {
                WM_TIMER => {
                    let _ = KillTimer(None, msg.wParam.0);
                    let now = ms();
                    act(KEYBOARD.with(|cell| {
                        let mut kb = cell.take().unwrap_or_default();
                        let hit = kb.tick(now);
                        cell.set(Some(kb));
                        hit
                    }));
                }
                WM_APP => send_mask(msg.wParam.0 as u16, msg.lParam.0 != 0),
                _ => {}
            }
        }
    });
    // The administrator check reads other processes, so it gets its own thread.
    std::thread::spawn(|| unsafe {
        watch_system();
        let _hook =
            SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(on_front), 0, 0, WINEVENT_OUTOFCONTEXT);
        let mut msg = MSG::default();
        while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
            DispatchMessageW(&msg);
        }
    });
    match started.recv() {
        Ok(true) => Ok(()),
        _ => Err("Windows did not let me watch the stop key".into()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// r35t: the second task to start the hooks is the one a person's stop reaches.
    #[test]
    fn a_later_start_hands_the_stop_to_the_new_task() {
        let (first, second) = (Arc::new(Control::default()), Arc::new(Control::default()));
        let (tell, heard) = channel();
        hand_over(first.clone(), tell.clone());
        hand_over(second.clone(), tell);
        halt(StopBy::System);
        assert!(second.ticket().is_none(), "the new task was not stopped");
        assert!(first.ticket().is_some());
        assert!(matches!(heard.try_recv(), Ok(Event::Stopped { .. })));
        // Stopped already: only the stop key is still told.
        halt(StopBy::System);
        assert!(heard.try_recv().is_err());
        assert!(!told(false, StopBy::Mouse));
        // Paused, and a shutdown waits: the stop key leaves nothing waiting, and the app hears of it.
        let _alone = crate::pc::power::ALONE.lock().unwrap_or_else(|e| e.into_inner());
        crate::pc::power::order_with(sc_core::pc::Power::Shutdown, |_| true, std::time::Duration::from_secs(60));
        halt(StopBy::Key);
        assert!(!crate::pc::power::cancel(), "the shutdown still waits");
        assert!(matches!(heard.try_recv(), Ok(Event::Stopped { by: StopBy::Key })));
        assert!(second.ticket().is_none(), "still paused");
        *owner() = None;
    }

    #[test]
    fn only_our_own_input_is_not_the_person() {
        let start = person_input();
        // The phantom clock sends no hook event at all, so nothing counts.
        assert_eq!(person_input(), start);
        assert!(note(false, 0), "real hardware");
        assert!(note(true, 0), "touch keyboard, voice typing, eye control");
        assert!(note(true, mark() ^ 1), "another program's mark");
        assert!(!note(true, mark()), "ours");
        assert!(note(false, mark()), "not injected is the person, whatever the extra info");
        assert!(person_input() >= start + 4);
    }

    #[test]
    fn the_key_no_keyboard_has_stops_nothing_when_a_program_sends_it() {
        assert!(!note_key(NO_KEY, true, 0), "sent by a program");
        assert!(note_key(NO_KEY, false, 0), "not marked as sent: the person's");
        for vk in [b'A' as u32, NO_KEY - 1, NO_KEY + 1, 0xE8] {
            assert!(note_key(vk, true, 0), "another key a program sends counts as before: {vk}");
        }
        assert!(!note_key(b'A' as u32, true, mark()), "ours");
    }

    #[test]
    fn shortcuts_are_exact_and_swallow_their_repeats_and_release() {
        let keys = [combo("ctrl+alt+backspace").unwrap(), combo("ctrl+alt+space").unwrap(), combo("alt+shift+space").unwrap()];
        let (space, back) = (VK_SPACE.0 as u32, VK_BACK.0 as u32);
        let mut k = Keyboard::default();
        assert_eq!(k.key(space, true, CTRL | ALT, keys, false, 0), (true, Some(Hit::TalkDown)));
        assert_eq!(k.key(space, true, CTRL | ALT, keys, false, 0), (true, None), "repeat");
        assert_eq!(k.key(space, false, 0, keys, false, 0), (true, Some(Hit::TalkUp)));
        assert_eq!(k.key(space, false, 0, keys, false, 0), (false, None), "a stray release is not ours");
        // Extra modifiers make it a different shortcut, which passes through.
        assert_eq!(k.key(space, true, CTRL | ALT | SHIFT, keys, false, 0), (false, None));
        assert_eq!(k.key(space, true, 0, keys, false, 0), (false, None));
        assert_eq!(k.key(back, true, CTRL | ALT, keys, false, 0), (true, Some(Hit::Stop)));
        assert_eq!(k.key(back, false, 0, keys, false, 0), (true, None));
        assert_eq!(k.key(space, true, ALT | SHIFT, keys, true, 0), (true, Some(Hit::Bar)), "our shortcut is not a takeover");
    }

    #[test]
    fn a_person_typing_takes_over_but_modifiers_alone_do_not() {
        let mut k = Keyboard::default();
        let keys = [combo("ctrl+alt+backspace").unwrap(), 0, 0];
        assert_eq!(k.key(VK_CONTROL.0 as u32, true, 0, keys, true, 0), (false, None));
        assert_eq!(k.key(b'A' as u32, true, 0, keys, true, 0), (false, Some(Hit::Person)));
        assert_eq!(k.key(b'A' as u32, true, 0, keys, false, 0), (false, None), "not acting");
        // The stop key works whether acting or not.
        assert_eq!(k.key(VK_BACK.0 as u32, true, CTRL | ALT, keys, false, 0).1, Some(Hit::Stop));
    }

    #[test]
    fn modifier_only_starts_after_hold() {
        let keys = [0, combo("ctrl+win").unwrap(), 0];
        let (ctrl, win, a) = (VK_LCONTROL.0 as u32, VK_LWIN.0 as u32, b'A' as u32);
        let mut k = Keyboard::default();
        assert_eq!(k.key(ctrl, true, 0, keys, false, 0), (false, None));
        assert_eq!(k.key(win, true, CTRL, keys, false, 10), (false, None));
        assert_eq!(k.tick(100), None, "not yet");
        assert_eq!(k.key(ctrl, true, WIN, keys, false, 120), (false, None), "repeat");
        assert_eq!(k.tick(160), Some(Hit::TalkDown));
        assert_eq!(k.key(win, true, CTRL, keys, false, 600), (false, None), "repeat while talking");
        // Release ends it, held back once so the mask key goes first.
        assert_eq!(k.key(win, false, 0, keys, false, 700), (true, Some(Hit::TalkUp)));
        assert_eq!(k.key(ctrl, false, 0, keys, false, 710), (false, None));
        // Another key before the hold cancels it; after, it ends talking and goes through.
        k.key(ctrl, true, 0, keys, false, 1000);
        k.key(win, true, CTRL, keys, false, 1000);
        assert_eq!(k.key(a, true, CTRL | WIN, keys, false, 1050), (false, None));
        assert_eq!(k.tick(1200), None, "cancelled");
        k.key(win, false, 0, keys, false, 1300);
        k.key(win, true, CTRL, keys, false, 2000);
        assert_eq!(k.tick(2150), Some(Hit::TalkDown));
        assert_eq!(k.key(a, true, CTRL | WIN, keys, false, 2200), (false, Some(Hit::TalkUp)));
        // An extra modifier is a different shortcut.
        let mut k = Keyboard::default();
        k.key(ctrl, true, 0, keys, false, 0);
        k.key(win, true, CTRL, keys, false, 0);
        assert_eq!(k.key(VK_LSHIFT.0 as u32, true, CTRL | WIN, keys, false, 50), (false, None));
        assert_eq!(k.tick(500), None);
    }

    /// r33c: only the person's own Escapes come here, so a task that closes two menus never stops itself.
    #[test]
    fn escape_twice_within_a_second() {
        let (esc, a, no) = (VK_ESCAPE.0 as u32, b'A' as u32, (false, None));
        let mut k = Keyboard::default();
        let mut press = |vk, mods, at| {
            let r = k.key(vk, true, mods, [0; 3], false, at);
            assert_eq!(k.key(vk, true, mods, [0; 3], false, at + 30), no, "held is one press");
            k.key(vk, false, mods, [0; 3], false, at + 60);
            r
        };
        assert_eq!(press(esc, 0, 0), no);
        assert_eq!(press(esc, 0, 400), (false, Some(Hit::EscTwice)));
        assert_eq!(press(esc, 0, 500), no, "a third press starts again");
        assert_eq!(press(esc, 0, 1600), no, "too slow");
        assert_eq!(press(a, 0, 1700), no);
        assert_eq!(press(esc, 0, 1800), no, "a key between");
        assert_eq!(press(esc, CTRL | SHIFT, 1900), no, "Task Manager");
    }

    /// r33c: Right Ctrl alone is the talk key. A tap (down and up, nothing between, under 400 ms) is one press.
    #[test]
    fn a_clean_tap_of_right_ctrl_talks_and_ctrl_c_does_not() {
        let keys = [combo("ctrl+alt+backspace").unwrap(), combo("rightctrl").unwrap(), 0];
        let (rc, c) = (VK_RCONTROL.0 as u32, b'C' as u32);
        let mut k = Keyboard::default();
        assert_eq!(k.key(rc, true, 0, keys, false, 0), (false, None), "Ctrl goes on to Windows");
        assert_eq!(k.key(rc, false, 0, keys, false, 120), (false, Some(Hit::Tap)));
        // Ctrl+C: another key between.
        k.key(rc, true, 0, keys, false, 1000);
        assert_eq!(k.key(c, true, CTRL, keys, false, 1050), (false, None));
        assert_eq!(k.key(rc, false, 0, keys, false, 1100), (false, None));
        // Ctrl+click: a click between.
        k.key(rc, true, 0, keys, false, 2000);
        k.spoil();
        assert_eq!(k.key(rc, false, 0, keys, false, 2100), (false, None));
        // Held too long, with repeats.
        k.key(rc, true, 0, keys, false, 3000);
        k.key(rc, true, 0, keys, false, 3500);
        assert_eq!(k.key(rc, false, 0, keys, false, 3600), (false, None));
        // Left Ctrl is not it.
        k.key(VK_LCONTROL.0 as u32, true, 0, keys, false, 4000);
        assert_eq!(k.key(VK_LCONTROL.0 as u32, false, 0, keys, false, 4050), (false, None));
        // Right Alt alone: its release is masked, or the window's menu bar would open.
        let keys = [keys[0], combo("rightalt").unwrap(), 0];
        k.key(VK_RMENU.0 as u32, true, 0, keys, false, 5000);
        assert_eq!(k.key(VK_RMENU.0 as u32, false, 0, keys, false, 5100), (true, Some(Hit::Tap)));
        assert!(check_keys(&[("stop", "ctrl+alt+backspace"), ("talk", "rightctrl")]).is_ok());
        assert!(tap_only("rightctrl") && !tap_only("ctrl+alt+space") && !tap_only("ctrl+win") && !tap_only(""));
        assert!(check_keys(&[("stop", "ctrl+alt+backspace"), ("talk", "capslock")]).is_ok());
        assert!(check_keys(&[("stop", "ctrl+alt+backspace"), ("talk", "pause")]).is_ok());
    }

    #[test]
    fn masks_only_after_alt_or_win() {
        assert!(needs_mask(combo("alt+shift+space").unwrap()));
        assert!(needs_mask(combo("ctrl+alt+backspace").unwrap()));
        assert!(needs_mask(combo("ctrl+win").unwrap()));
        assert!(!needs_mask(combo("ctrl+shift+space").unwrap()));
        let keys = [0, 0, combo("alt+shift+space").unwrap()];
        let mut k = Keyboard::default();
        assert_eq!(k.key(VK_SPACE.0 as u32, true, ALT | SHIFT, keys, false, 0), (true, Some(Hit::Bar)));
        assert_eq!(k.key(VK_SPACE.0 as u32, false, 0, keys, false, 0), (true, None));
        assert_eq!(k.key(VK_LSHIFT.0 as u32, false, 0, keys, false, 0), (true, None), "first modifier release is masked");
        assert_eq!(k.key(VK_LMENU.0 as u32, false, 0, keys, false, 0), (false, None));
    }

    #[test]
    fn other_programs_input_pauses_unless_the_person_allowed_it() {
        assert!(!other_ok(true, 7, false), "off by default: it counts as the person");
        assert!(other_ok(true, 7, true), "remote control or a macro tool, allowed");
        assert!(!other_ok(false, 0, true), "the person's own hand always counts");
        assert!(!other_ok(true, mark(), true), "ours is never another program's");
    }

    /// H8: a resting hand never stops a job, however long it takes; a grab does, quick or slow.
    #[test]
    fn small_drift_is_ignored() {
        let mut h = Hand::default();
        for i in 1..=500 {
            assert!(!h.grabs([4, 3], i * 1000), "small moves added up, at {i}");
        }
        let mut h = Hand::default();
        assert!((1..=500).all(|i| !h.grabs([if i % 2 == 0 { 3 } else { -3 }, 0], i * 10)), "a trembling hand");
        assert!(Hand::default().grabs([-12, -12], 5), "one quick pull");
        let mut h = Hand::default();
        assert_eq!((1..=20).find(|i| h.grabs([1, 0], i * 100)), Some(16), "a slow pull that does not rest");
    }

    #[test]
    fn lock_sleep_and_screen_changes_stop() {
        assert!(system_stop(0x02B1, 7), "lock");
        assert!(!system_stop(0x02B1, 8), "unlock is not a stop");
        assert!(system_stop(WM_POWERBROADCAST, 4), "sleep");
        assert!(!system_stop(WM_POWERBROADCAST, 18), "waking is not a stop");
        assert!(system_stop(WM_DISPLAYCHANGE, 0));
        assert!(!system_stop(WM_PAINT, 0));
    }

    #[test]
    fn a_bad_shortcut_is_refused_and_the_old_one_stays() {
        let _ = set_keys("ctrl+alt+backspace", "ctrl+alt+space", "");
        let stop = KEYS[0].load(SeqCst);
        assert_ne!(stop, 0);
        for (keys, why) in [
            (("banana", "", ""), "cannot read"),
            (("", "ctrl+alt+space", ""), "cannot be empty"),
            (("  ", "", ""), "cannot be empty"),
            (("ctrl+alt+space", "alt+ctrl+space", ""), "already the Stop"),
        ] {
            let e = set_keys(keys.0, keys.1, keys.2).unwrap_err();
            assert!(e.contains(why), "{keys:?}: {e}");
            assert_eq!(KEYS[0].load(SeqCst), stop, "{keys:?}: the old Stop key still works");
        }
        assert!(check_keys(&[("stop", "ctrl+alt+backspace"), ("pause", "ctrl+alt+backspace")]).unwrap_err().contains("Stop"));
        // Plain changes still pass: a new Stop, talk off, and different keys.
        assert!(
            check_keys(&[("stop", "ctrl+shift+f12"), ("talk", ""), ("bar", "alt+shift+space"), ("pause", "ctrl+alt+p")]).is_ok()
        );
        assert!(set_keys("ctrl+shift+f12", "", "alt+shift+space").is_ok());
        assert_eq!(KEYS[0].load(SeqCst), combo("ctrl+shift+f12").unwrap());
    }

    #[test]
    fn lock_and_unlock_are_told() {
        assert_eq!(lock_change(0x02B1, 7), Some(true));
        assert_eq!(lock_change(0x02B1, 8), Some(false));
        assert_eq!(lock_change(0x02B1, 5), None, "a log on is neither");
        assert_eq!(lock_change(WM_DISPLAYCHANGE, 7), None);
        assert!(!session_locked(), "tests run on an unlocked PC");
        // A Hands started after an unlock it missed (it was down) still tells it, so the app never stays locked.
        assert_eq!(lock_at_start(false), Event::Locked { on: false });
        assert_eq!(lock_at_start(true), Event::Locked { on: true });
    }

    #[test]
    fn combos() {
        assert_eq!(combo("ctrl+win"), Some(CTRL | WIN));
        assert_ne!(combo("ctrl+win"), combo("ctrl+win+shift"));
        assert!(combo("space+a").is_none());
        assert_eq!(combo("Ctrl+Alt+Space"), combo("alt+ctrl+space"));
    }
}
