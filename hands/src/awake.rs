//! r35e: it works while nobody is there. While a task acts, a Windows power request keeps the screen and the PC on
//! ("Space Command is working"); it is let go at the task's end and at Stop, and Windows lets go of it when Hands
//! dies. Nothing is held while idle. A screen already off is turned on before the first look (22 Dec: a browser
//! draws and describes nothing while the screen is off).

use std::sync::atomic::{AtomicU8, Ordering::SeqCst};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// `GUID_CONSOLE_DISPLAY_STATE`: 0 off, 1 on, 2 dimmed; `UNKNOWN` until Windows says.
const OFF: u8 = 0;
const UNKNOWN: u8 = 255;
static DISPLAY: AtomicU8 = AtomicU8::new(UNKNOWN);
/// The power request while held (its raw handle).
static HELD: Mutex<Option<isize>> = Mutex::new(None);
/// r35h: when we last turned an off screen on: a monitor that powers on may tell a display change, which is no Stop.
static WOKE: Mutex<Option<Instant>> = Mutex::new(None);

/// Holds the screen and the PC on, or lets go. Nothing happens when it already is so.
pub fn hold(on: bool) {
    let mut h = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if on && h.is_none() {
        *LAYOUT.lock().unwrap_or_else(|e| e.into_inner()) = Some(monitors());
    }
    set(&mut h, on, request, free);
}

type Layout = Vec<[i32; 4]>;
/// r35m: the monitors' rectangles when the task began to act.
static LAYOUT: Mutex<Option<Layout>> = Mutex::new(None);

/// r35m: a display change is a Stop only when the monitors really moved since the task began. A game or a monitor
/// that tells the same layout again is none; for 15 s after our own wake the new layout is the start one.
pub fn display_moved() -> bool {
    let mut l = LAYOUT.lock().unwrap_or_else(|e| e.into_inner());
    moved(&mut l, monitors(), just_woke())
}

fn moved(start: &mut Option<Layout>, now: Layout, woke: bool) -> bool {
    if woke {
        *start = Some(now);
        return false;
    }
    start.as_ref().is_none_or(|s| *s != now)
}

fn monitors() -> Layout {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, HDC, HMONITOR};
    unsafe extern "system" fn each(_: HMONITOR, _: HDC, r: *mut RECT, l: LPARAM) -> windows::core::BOOL {
        // SAFETY: Windows gives the monitor's rectangle; `l` is our own Vec for this call.
        let r = unsafe { *r };
        unsafe { (*(l.0 as *mut Layout)).push([r.left, r.top, r.right, r.bottom]) };
        true.into()
    }
    let mut all: Layout = vec![];
    // SAFETY: the callback writes only into `all`, alive for the call.
    let _ = unsafe { EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize)) };
    all.sort();
    all
}

fn set(held: &mut Option<isize>, on: bool, make: impl FnOnce() -> Option<isize>, end: impl FnOnce(isize)) {
    match (on, *held) {
        (true, None) => *held = make(),
        (false, Some(h)) => {
            end(h);
            *held = None;
        }
        _ => {}
    }
}

fn request() -> Option<isize> {
    use windows::Win32::System::Power::{
        PowerCreateRequest, PowerRequestDisplayRequired, PowerRequestSystemRequired, PowerSetRequest,
    };
    use windows::Win32::System::Threading::{POWER_REQUEST_CONTEXT_SIMPLE_STRING, REASON_CONTEXT, REASON_CONTEXT_0};
    let mut why: Vec<u16> = "Space Command is working".encode_utf16().chain([0]).collect();
    let c = REASON_CONTEXT {
        Version: 0,
        Flags: POWER_REQUEST_CONTEXT_SIMPLE_STRING,
        Reason: REASON_CONTEXT_0 { SimpleReasonString: windows::core::PWSTR(why.as_mut_ptr()) },
    };
    // SAFETY: the reason string lives for this call; Windows copies it.
    let h = unsafe { PowerCreateRequest(&c) }.ok()?;
    unsafe {
        let _ = PowerSetRequest(h, PowerRequestDisplayRequired);
        let _ = PowerSetRequest(h, PowerRequestSystemRequired);
    }
    Some(h.0 as isize)
}

fn free(h: isize) {
    // SAFETY: our own request handle, closed once; closing it clears what it held.
    let _ = unsafe { windows::Win32::Foundation::CloseHandle(windows::Win32::Foundation::HANDLE(h as *mut _)) };
}

/// The screen state Windows last told, learned once from `GUID_CONSOLE_DISPLAY_STATE` (it tells the state at once).
fn display() -> u8 {
    static ASKED: OnceLock<()> = OnceLock::new();
    ASKED.get_or_init(|| {
        use windows::Win32::System::Power::{
            DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS, POWERBROADCAST_SETTING, PowerSettingRegisterNotification,
        };
        unsafe extern "system" fn told(_: *const core::ffi::c_void, _: u32, s: *const core::ffi::c_void) -> u32 {
            // SAFETY: Windows gives a POWERBROADCAST_SETTING whose data is one DWORD for this setting.
            if let Some(s) = unsafe { (s as *const POWERBROADCAST_SETTING).as_ref() } {
                DISPLAY.store(s.Data[0], SeqCst);
            }
            0
        }
        // Windows keeps the pointer for as long as the process lives.
        let p: &'static _ =
            Box::leak(Box::new(DEVICE_NOTIFY_SUBSCRIBE_PARAMETERS { Callback: Some(told), Context: std::ptr::null_mut() }));
        let mut reg = std::ptr::null_mut();
        // SAFETY: a static callback and leaked parameters, registered once for the life of the process.
        unsafe {
            let _ = PowerSettingRegisterNotification(
                &windows::Win32::System::SystemServices::GUID_CONSOLE_DISPLAY_STATE,
                windows::Win32::UI::WindowsAndMessaging::DEVICE_NOTIFY_CALLBACK,
                windows::Win32::Foundation::HANDLE(p as *const _ as *mut _),
                &mut reg,
            );
        }
        for _ in 0..20 {
            if DISPLAY.load(SeqCst) != UNKNOWN {
                break;
            }
            std::thread::sleep(Duration::from_millis(10));
        }
    });
    DISPLAY.load(SeqCst)
}

/// True while Windows says the screen is off.
pub fn screen_off() -> bool {
    display() == OFF
}

/// A screen that is off is turned on (a one-pixel move of the mouse and back), then given time to draw. True when
/// it was off. Unit tests never move the mouse.
pub fn wake() -> bool {
    if cfg!(test) {
        return false;
    }
    if screen_off() {
        *WOKE.lock().unwrap_or_else(|e| e.into_inner()) = Some(Instant::now());
    }
    wake_with(&display, &mut crate::input::nudge, &mut std::thread::sleep)
}

/// True for 15 s after we turned the screen on.
pub fn just_woke() -> bool {
    let t = *WOKE.lock().unwrap_or_else(|e| e.into_inner());
    t.is_some_and(|t| t.elapsed() < Duration::from_secs(15))
}

const STEP: Duration = Duration::from_millis(100);
/// Windows that were not drawn while the screen was off draw again in about this time.
const DRAW: Duration = Duration::from_millis(1500);

fn wake_with(state: &dyn Fn() -> u8, nudge: &mut dyn FnMut(), sleep: &mut dyn FnMut(Duration)) -> bool {
    if state() != OFF {
        return false;
    }
    // Up to 5 s for the screen; the move again each second, in case one was missed.
    for i in 0..50 {
        if i % 10 == 0 {
            nudge();
        }
        sleep(STEP);
        if state() != OFF {
            break;
        }
    }
    sleep(DRAW);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    /// r35m: a display change stops a task only when the monitors moved; after our own wake the new layout is the start.
    #[test]
    fn only_a_real_layout_change_stops() {
        let one = vec![[0, 0, 1920, 1080]];
        let two = vec![[0, 0, 1920, 1080], [1920, 0, 3840, 1080]];
        let mut start = Some(one.clone());
        assert!(!moved(&mut start, one.clone(), false), "the same layout told again");
        assert!(moved(&mut start, two.clone(), false), "a second monitor");
        assert!(!moved(&mut start, two.clone(), true), "our own wake");
        assert!(!moved(&mut start, two, false), "the woken layout is the start now");
        assert!(moved(&mut None, one, false), "no task: as before");
    }

    #[test]
    fn held_once_and_let_go_once() {
        let (made, ended) = (Cell::new(0), Cell::new(0));
        let mut h = None;
        let make = || {
            made.set(made.get() + 1);
            Some(7)
        };
        set(&mut h, false, make, |_| ended.set(ended.get() + 1));
        assert_eq!((made.get(), ended.get(), h), (0, 0, None), "idle: nothing held");
        set(&mut h, true, make, |_| ended.set(ended.get() + 1));
        set(&mut h, true, make, |_| ended.set(ended.get() + 1));
        assert_eq!((made.get(), h), (1, Some(7)), "a second task step makes no new request");
        set(&mut h, false, make, |_| ended.set(ended.get() + 1));
        set(&mut h, false, make, |_| ended.set(ended.get() + 1));
        assert_eq!((ended.get(), h), (1, None));
    }

    /// A fake screen and clock: off until `on_at` of fake time has passed after the first move.
    fn run(start: u8, on_at: Option<Duration>) -> (bool, u32, Duration) {
        let (clock, moves, moved_at) = (Cell::new(Duration::ZERO), Cell::new(0u32), Cell::new(None::<Duration>));
        let state = || match (moved_at.get(), on_at) {
            (Some(m), Some(after)) if clock.get() >= m + after => 1,
            _ => start,
        };
        let woke = wake_with(
            &state,
            &mut || {
                moves.set(moves.get() + 1);
                moved_at.set(moved_at.get().or(Some(clock.get())));
            },
            &mut |d| clock.set(clock.get() + d),
        );
        (woke, moves.get(), clock.get())
    }

    #[test]
    fn a_screen_that_is_on_is_left_alone() {
        assert_eq!(run(1, None), (false, 0, Duration::ZERO));
        assert_eq!(run(2, None), (false, 0, Duration::ZERO), "dimmed is on");
        assert_eq!(run(UNKNOWN, None), (false, 0, Duration::ZERO));
    }

    #[test]
    fn a_screen_that_is_off_is_turned_on_and_given_time_to_draw() {
        let (woke, moves, took) = run(OFF, Some(Duration::from_millis(300)));
        assert!(woke);
        assert_eq!(moves, 1);
        assert_eq!(took, Duration::from_millis(300) + DRAW);
        // Never on: it tries for 5 s, moving once a second, then goes on.
        let (woke, moves, took) = run(OFF, None);
        assert_eq!((woke, moves, took), (true, 5, Duration::from_secs(5) + DRAW));
    }
}
