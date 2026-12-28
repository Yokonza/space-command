//! Small Windows calls: capture exclusion, window styles, start with Windows, hardware, microphones.

use serde_json::{Value, json};
use std::collections::BTreeMap;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{HSTRING, PCWSTR, w};

pub fn hwnd(raw: *mut std::ffi::c_void) -> HWND {
    HWND(raw)
}

/// Whether this window is the one the person works in.
pub fn in_front(h: HWND) -> bool {
    // SAFETY: a plain question.
    unsafe { GetForegroundWindow() == h }
}

/// Whether a window of this program is in front.
pub fn we_are_in_front() -> bool {
    let mut pid = 0;
    // SAFETY: a plain question.
    unsafe { GetWindowThreadProcessId(GetForegroundWindow(), Some(&mut pid)) };
    pid == std::process::id()
}

/// Runs `then` each time another window comes in front, of any program, and when the one in front fills the screen or no
/// longer does (F11, a film); Windows tells it, so it costs nothing between. Once, on a thread with a message loop.
pub fn on_new_front(then: fn()) {
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::SeqCst};
    use windows::Win32::UI::Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent};
    static THEN: std::sync::OnceLock<fn()> = std::sync::OnceLock::new();
    static FULL: AtomicBool = AtomicBool::new(false);
    static SIZES: AtomicIsize = AtomicIsize::new(0);
    unsafe extern "system" fn seen(_: HWINEVENTHOOK, event: u32, h: HWND, object: i32, child: i32, _: u32, _: u32) {
        // SAFETY: plain questions, and the hook on the last front's sizes ends on the thread that set it.
        unsafe {
            if event == EVENT_OBJECT_LOCATIONCHANGE {
                if object != OBJID_WINDOW.0 || child != 0 || h != GetForegroundWindow() {
                    return;
                }
                let full = full_screen(h);
                if FULL.swap(full, SeqCst) == full {
                    return;
                }
            } else {
                // Only the thread of the window in front: of all programs these events come by the thousand.
                let (mut pid, front) = (0, GetForegroundWindow());
                let thread = GetWindowThreadProcessId(front, Some(&mut pid));
                FULL.store(full_screen(front), SeqCst);
                let new = match thread {
                    0 => 0,
                    _ => {
                        SetWinEventHook(
                            EVENT_OBJECT_LOCATIONCHANGE,
                            EVENT_OBJECT_LOCATIONCHANGE,
                            None,
                            Some(seen),
                            pid,
                            thread,
                            WINEVENT_OUTOFCONTEXT,
                        )
                        .0 as isize
                    }
                };
                let old = SIZES.swap(new, SeqCst);
                if old != 0 {
                    let _ = UnhookWinEvent(HWINEVENTHOOK(old as _));
                }
            }
        }
        if let Some(f) = THEN.get() {
            f();
        }
    }
    let _ = THEN.set(then);
    // SAFETY: the function lives as long as the program, and so does the hook.
    unsafe { SetWinEventHook(EVENT_SYSTEM_FOREGROUND, EVENT_SYSTEM_FOREGROUND, None, Some(seen), 0, 0, WINEVENT_OUTOFCONTEXT) };
    // SAFETY: the same for the window that is in front already.
    unsafe { seen(Default::default(), EVENT_SYSTEM_FOREGROUND, HWND::default(), 0, 0, 0, 0) };
}

/// The window lies over the whole screen, the taskbar's place too. A maximised one with a title bar does not count: it is as
/// large while the taskbar hides itself.
fn fills(window: [i32; 4], screen: [i32; 4], maximised: bool, titled: bool) -> bool {
    let ([l, t, r, b], [sl, st, sr, sb]) = (window, screen);
    l <= sl && t <= st && r >= sr && b >= sb && !(maximised && titled)
}

/// Another program's game, film or slides. Not ours, and not the desktop, Start or Alt+Tab, which are as large.
fn full_screen(h: HWND) -> bool {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    let pid = |h| {
        let mut pid = 0;
        // SAFETY: a plain question.
        unsafe { GetWindowThreadProcessId(h, Some(&mut pid)) };
        pid
    };
    let (mut r, mut m) = (Default::default(), MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() });
    // SAFETY: reads facts of a window; one that is gone gives an error.
    unsafe {
        let p = pid(h);
        if p == 0 || p == std::process::id() || p == pid(GetShellWindow()) || GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        let mut class = [0u16; 32];
        let n = GetClassNameW(h, &mut class) as usize;
        let titled = GetWindowLongPtrW(h, GWL_STYLE) as u32 & WS_CAPTION.0 == WS_CAPTION.0;
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool()
            && String::from_utf16_lossy(&class[..n]) != "Windows.UI.Core.CoreWindow"
            && fills(
                [r.left, r.top, r.right, r.bottom],
                [m.rcMonitor.left, m.rcMonitor.top, m.rcMonitor.right, m.rcMonitor.bottom],
                IsZoomed(h).as_bool(),
                titled,
            )
    }
}

/// A full-screen program is in front on the screen of our window `h`.
pub fn full_screen_over(h: HWND) -> bool {
    use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromWindow};
    // SAFETY: plain questions.
    unsafe {
        let front = GetForegroundWindow();
        full_screen(front) && MonitorFromWindow(front, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST)
    }
}

/// The window in front, as a number that may cross threads; and that window in front again.
pub fn front() -> isize {
    // SAFETY: a plain question.
    unsafe { GetForegroundWindow().0 as isize }
}
pub fn bring_back(h: isize) {
    // SAFETY: a window that is gone gives an error.
    let _ = unsafe { SetForegroundWindow(HWND(h as *mut _)) };
}

/// Whether Windows says it is short of memory now.
pub fn memory_is_short() -> bool {
    use windows::Win32::System::Memory::{
        CreateMemoryResourceNotification, LowMemoryResourceNotification, QueryMemoryResourceNotification,
    };
    static BELL: std::sync::OnceLock<Option<isize>> = std::sync::OnceLock::new();
    let mut short = windows::core::BOOL(0);
    // SAFETY: a plain question; the one handle stays for the life of the program.
    unsafe {
        let bell =
            BELL.get_or_init(|| CreateMemoryResourceNotification(LowMemoryResourceNotification).ok().map(|h| h.0 as isize));
        bell.is_some_and(|h| QueryMemoryResourceNotification(windows::Win32::Foundation::HANDLE(h as _), &mut short).is_ok())
            && short.as_bool()
    }
}

/// In front and with the keyboard, on the window's own thread. Windows may refuse a program that is not in front; joining
/// the input of the one that is, for this moment, counts as being it. Not one that hangs: we would hang with it.
pub fn take_front(h: HWND) {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    // SAFETY: only our own window comes forward, and the input is parted again at once.
    unsafe {
        if SetForegroundWindow(h).as_bool() {
            return;
        }
        let front = GetForegroundWindow();
        let (me, them) = (GetCurrentThreadId(), GetWindowThreadProcessId(front, None));
        let joined = them != 0 && them != me && !IsHungAppWindow(front).as_bool() && AttachThreadInput(me, them, true).as_bool();
        let _ = SetForegroundWindow(h);
        if joined {
            let _ = AttachThreadInput(me, them, false);
        }
    }
}

/// Windows must not take this window, which covers the screen, for a full-screen program and put the taskbar below it. Set
/// before it is first shown (Microsoft, ITaskbarList2::MarkFullscreenWindow).
pub fn never_full_screen(h: HWND) {
    // SAFETY: a property on our own window.
    let _ = unsafe { SetPropW(h, w!("NonRudeHWND"), Some(windows::Win32::Foundation::HANDLE(1 as _))) };
}

/// Above the taskbar again, which is topmost too and comes above us when it is clicked.
pub fn to_the_top(h: HWND) {
    let flags = SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_ASYNCWINDOWPOS;
    // SAFETY: only the order of our own window changes.
    let _ = unsafe { SetWindowPos(h, Some(HWND_TOPMOST), 0, 0, 0, 0, flags) };
}

/// This window never takes the keyboard by itself and stays out of Alt+Tab. tao shows every window as if the person had opened it, and
/// writes its own styles over ours; without ours Windows hands it the keyboard when another of our windows hides. Only on
/// the window's own thread.
pub fn leaves_the_keyboard(h: HWND) {
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    unsafe extern "system" fn seen(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        // SAFETY: with these messages Windows gives a WINDOWPOS and a STYLESTRUCT that may be written.
        unsafe {
            if m == WM_WINDOWPOSCHANGING {
                let p = &mut *(l.0 as *mut WINDOWPOS);
                if p.flags.contains(SWP_SHOWWINDOW) {
                    p.flags |= SWP_NOACTIVATE;
                }
            } else if m == WM_STYLECHANGING && w.0 as i32 == GWL_EXSTYLE.0 {
                (*(l.0 as *mut STYLESTRUCT)).styleNew |= WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0;
            }
            DefSubclassProc(h, m, w, l)
        }
    }
    // SAFETY: the function lives as long as the program.
    unsafe {
        let _ = SetWindowSubclass(h, Some(seen), 2, 0);
        SetWindowLongPtrW(h, GWL_EXSTYLE, GetWindowLongPtrW(h, GWL_EXSTYLE)); // through `seen`, which adds ours
    }
}

/// While the web engine starts (about 3 s on a PC's first start) nothing of ours could be seen: after 0.45 s without the
/// main window, a dark window with our name stands in its place, on a thread of its own, until `opened`. `place` gives
/// [x, y, width, height] from the work area [left, top, width, height] of the pointer's screen and its scale.
pub fn name_while_starting(place: impl FnOnce([i32; 4], f64) -> [i32; 4] + Send + 'static, opened: fn() -> bool) {
    use std::time::{Duration, Instant};
    use windows::Win32::Foundation::{COLORREF, LPARAM, LRESULT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::*;
    use windows::Win32::UI::HiDpi::*;
    const NIGHT: COLORREF = COLORREF(0x0c0402); // #02040c, the first colour of the page
    unsafe extern "system" fn paint(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // SAFETY: Windows calls this on the window's own thread; everything made here is given back here.
        unsafe {
            if m != WM_PAINT {
                return DefWindowProcW(h, m, w, l);
            }
            let (mut p, mut all) = (PAINTSTRUCT::default(), RECT::default());
            let dc = BeginPaint(h, &mut p);
            let _ = GetClientRect(h, &mut all);
            let night = CreateSolidBrush(NIGHT);
            FillRect(dc, &all, night);
            let mut font = LOGFONTW {
                lfHeight: -(28 * GetDpiForWindow(h) as i32 / 96),
                lfWeight: 300,
                lfQuality: CLEARTYPE_QUALITY,
                ..Default::default()
            };
            for (to, c) in font.lfFaceName.iter_mut().zip("Segoe UI".encode_utf16()) {
                *to = c;
            }
            let font = CreateFontIndirectW(&font);
            let was = SelectObject(dc, font.into());
            SetBkMode(dc, TRANSPARENT);
            SetTextColor(dc, COLORREF(0xfff0e6));
            let mut name: Vec<u16> = "Space Command".encode_utf16().collect();
            DrawTextW(dc, &mut name, &mut all, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
            SelectObject(dc, was);
            let _ = (DeleteObject(font.into()), DeleteObject(night.into()), EndPaint(h, &p));
        }
        LRESULT(0)
    }
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(450));
        if opened() {
            return;
        }
        // SAFETY: a window made, shown and destroyed on this thread.
        unsafe {
            SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let mut at = Default::default();
            let _ = GetCursorPos(&mut at);
            let screen = MonitorFromPoint(at, MONITOR_DEFAULTTOPRIMARY);
            let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let (mut dpi, mut same) = (96, 96);
            let _ = GetDpiForMonitor(screen, MDT_EFFECTIVE_DPI, &mut dpi, &mut same);
            if !GetMonitorInfoW(screen, &mut i).as_bool() {
                return;
            }
            let a = i.rcWork;
            let [x, y, w, h] = place([a.left, a.top, a.right - a.left, a.bottom - a.top], dpi as f64 / 96.0);
            let class = WNDCLASSW { lpfnWndProc: Some(paint), lpszClassName: w!("SpaceCommandStarts"), ..Default::default() };
            RegisterClassW(&class);
            let style = WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
            let Ok(win) = CreateWindowExW(
                style,
                class.lpszClassName,
                w!("Space Command starts"),
                WS_POPUP,
                x,
                y,
                w,
                h,
                None,
                None,
                None,
                None,
            ) else {
                return;
            };
            round_corners(win);
            let _ = ShowWindow(win, SW_SHOWNOACTIVATE);
            // Once open, the main window still slides into its place; what never opens has its own message by then.
            let (began, mut over) = (Instant::now(), None::<Instant>);
            while over.is_none_or(|t| t.elapsed() < Duration::from_millis(250)) && began.elapsed() < Duration::from_secs(60) {
                let mut m = MSG::default();
                while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
                    DispatchMessageW(&m);
                }
                if over.is_none() && opened() {
                    over = Some(Instant::now());
                }
                std::thread::sleep(Duration::from_millis(20));
            }
            let _ = DestroyWindow(win);
        }
    });
}

/// The window's least size holds also when a program sets the size; tao keeps it only while a person drags. Only on the
/// window's own thread.
pub fn keep_least_size(h: HWND) {
    use windows::Win32::Foundation::{LPARAM, LRESULT, WPARAM};
    use windows::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};
    unsafe extern "system" fn seen(h: HWND, m: u32, w: WPARAM, l: LPARAM, _: usize, _: usize) -> LRESULT {
        // The size while Windows minimises, maximises or restores is its own.
        const STATE_CHANGES: SET_WINDOW_POS_FLAGS = SET_WINDOW_POS_FLAGS(0x8000);
        // SAFETY: with this message Windows gives a WINDOWPOS that may be written; the other struct is ours.
        unsafe {
            if m == WM_WINDOWPOSCHANGING {
                let p = &mut *(l.0 as *mut WINDOWPOS);
                if !p.flags.contains(SWP_NOSIZE) && !p.flags.contains(STATE_CHANGES) {
                    let mut least = MINMAXINFO::default();
                    SendMessageW(h, WM_GETMINMAXINFO, None, Some(LPARAM(&raw mut least as isize)));
                    (p.cx, p.cy) = (p.cx.max(least.ptMinTrackSize.x), p.cy.max(least.ptMinTrackSize.y));
                }
            }
            DefSubclassProc(h, m, w, l)
        }
    }
    // SAFETY: the function lives as long as the program.
    let _ = unsafe { SetWindowSubclass(h, Some(seen), 1, 0) };
}

/// Setting `privacy.show_in_capture`. Off: our windows never appear in screenshots, recordings or
/// Hands' pictures. On: they show in recordings, and Hands greys them out of its own pictures.
pub static SHOW_IN_CAPTURE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn exclude_from_capture(h: HWND) {
    // Debug builds only: SC_SHOW_IN_SHOTS=1 lets screenshots see our windows, to check how they look.
    let show = SHOW_IN_CAPTURE.load(std::sync::atomic::Ordering::SeqCst)
        || cfg!(debug_assertions) && std::env::var_os("SC_SHOW_IN_SHOTS").is_some();
    // SAFETY: plain call on our own window.
    let _ = unsafe { SetWindowDisplayAffinity(h, if show { WDA_NONE } else { WDA_EXCLUDEFROMCAPTURE }) };
}

/// Tells Hands which part of a see-through window of ours shows (screen pixels), so only that part is
/// greyed in its pictures. Same packing as hands' `shot::pack`; an empty rectangle means nothing shows.
pub fn mark_shown(h: HWND, r: Option<[i32; 4]>) {
    let p = r.unwrap_or([-1; 4]).iter().fold(0u64, |a, &v| (a << 16) | (v as i16 as u16 as u64));
    // SAFETY: a property on our own window.
    let _ = unsafe { SetPropW(h, w!("SpaceCommand.Shows"), Some(windows::Win32::Foundation::HANDLE(p as isize as *mut _))) };
}

pub fn round_corners(h: HWND) {
    use windows::Win32::Graphics::Dwm::{DWMWA_WINDOW_CORNER_PREFERENCE, DWMWCP_ROUND, DwmSetWindowAttribute};
    let pref = DWMWCP_ROUND;
    // SAFETY: the value lives for the call.
    let _ = unsafe { DwmSetWindowAttribute(h, DWMWA_WINDOW_CORNER_PREFERENCE, &pref as *const _ as _, 4) };
}

/// The window's top left corner and its scale; None while it is hidden.
pub fn place(h: HWND) -> Option<([i32; 2], f64)> {
    let mut r = Default::default();
    // SAFETY: reads facts of our own window; a closed one gives an error.
    unsafe {
        if !IsWindowVisible(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
            return None;
        }
        Some(([r.left, r.top], windows::Win32::UI::HiDpi::GetDpiForWindow(h) as f64 / 96.0))
    }
}

pub fn cursor() -> (i32, i32) {
    let mut p = Default::default();
    // SAFETY: fills our point.
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

const RUN: &str = r"Software\Microsoft\Windows\CurrentVersion\Run";

/// Start with Windows, for this user only.
pub fn autostart(on: bool) -> Result<(), String> {
    use windows::Win32::System::Registry::*;
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mut key = HKEY::default();
    // SAFETY: opens and closes our own key handle.
    unsafe {
        RegCreateKeyW(HKEY_CURRENT_USER, &HSTRING::from(RUN), &mut key).ok().map_err(|e| e.message())?;
        let r = if on {
            let v: Vec<u16> = format!("\"{}\" --tray", exe.display()).encode_utf16().chain([0]).collect();
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            RegSetValueExW(key, w!("Space Command"), None, REG_SZ, Some(bytes))
        } else {
            let r = RegDeleteValueW(key, w!("Space Command"));
            if r.0 == 2 { Default::default() } else { r }
        };
        let _ = RegCloseKey(key);
        r.ok().map_err(|e| format!("Windows did not change the start setting: {}", e.message()))
    }
}

/// The regional format the person chose in Windows, such as "en-GB".
pub fn locale() -> String {
    let mut buf = [0u16; 85];
    // SAFETY: fills our buffer, at most its length.
    let n = unsafe { windows::Win32::Globalization::GetUserDefaultLocaleName(&mut buf) };
    String::from_utf16_lossy(&buf[..(n as usize).saturating_sub(1)])
}

pub fn autostart_on() -> bool {
    use windows::Win32::System::Registry::*;
    let mut size = 0u32;
    // SAFETY: asks only for the size.
    unsafe {
        RegGetValueW(HKEY_CURRENT_USER, &HSTRING::from(RUN), w!("Space Command"), RRF_RT_REG_SZ, None, None, Some(&mut size))
    }
    .is_ok()
}

/// This PC's memory. Alone, for the start: `hardware` asks every graphics card too.
pub fn ram_mb() -> u64 {
    use windows::Win32::System::SystemInformation::{GlobalMemoryStatusEx, MEMORYSTATUSEX};
    let mut m = MEMORYSTATUSEX { dwLength: size_of::<MEMORYSTATUSEX>() as u32, ..Default::default() };
    // SAFETY: fills our struct.
    let _ = unsafe { GlobalMemoryStatusEx(&mut m) };
    // SC_FAKE_RAM_MB: tests only, to walk the first run as a small PC.
    std::env::var("SC_FAKE_RAM_MB").ok().and_then(|v| v.parse().ok()).unwrap_or(m.ullTotalPhys / 1_048_576)
}

pub fn hardware() -> Value {
    use windows::Win32::Graphics::Dxgi::{CreateDXGIFactory1, IDXGIFactory1};
    let (mut gpu, mut vram) = (String::new(), 0u64);
    // SAFETY: COM factory; adapters are released when dropped.
    if let Ok(f) = unsafe { CreateDXGIFactory1::<IDXGIFactory1>() } {
        let mut i = 0;
        while let Ok(a) = unsafe { f.EnumAdapters1(i) } {
            if let Ok(d) = unsafe { a.GetDesc1() } {
                let mem = d.DedicatedVideoMemory as u64;
                if mem > vram {
                    vram = mem;
                    gpu = String::from_utf16_lossy(&d.Description).trim_end_matches('\0').to_string();
                }
            }
            i += 1;
        }
    }
    // SC_FAKE_CORES: the same for the processor's threads (`checks/weak.py`).
    let threads = std::env::var("SC_FAKE_CORES").ok().and_then(|v| v.parse().ok());
    let threads = threads.unwrap_or_else(|| std::thread::available_parallelism().map_or(0, |n| n.get()));
    json!({"ram_mb": ram_mb(), "gpu": gpu, "vram_mb": vram / 1_048_576, "cpu": cpu_name(), "threads": threads})
}

fn cpu_name() -> String {
    machine_text(w!(r"HARDWARE\DESCRIPTION\System\CentralProcessor\0"), w!("ProcessorNameString"))
}

/// The build of Windows, such as "26100".
pub fn windows_build() -> String {
    machine_text(w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"), w!("CurrentBuildNumber"))
}

/// A text of the registry about the whole PC, or nothing.
fn machine_text(key: PCWSTR, name: PCWSTR) -> String {
    use windows::Win32::System::Registry::*;
    let mut buf = [0u16; 128];
    let mut size = (buf.len() * 2) as u32;
    // SAFETY: fills our buffer up to `size` bytes.
    let r =
        unsafe { RegGetValueW(HKEY_LOCAL_MACHINE, key, name, RRF_RT_REG_SZ, None, Some(buf.as_mut_ptr() as _), Some(&mut size)) };
    if r.is_err() {
        return String::new();
    }
    String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]).trim().to_string()
}

/// Opens an https address in the default browser.
pub fn open_https(url: &str) -> Result<(), String> {
    use windows::Win32::UI::Shell::ShellExecuteW;
    if !url.starts_with("https://") || url.chars().any(|c| c.is_whitespace() || c.is_control()) {
        return Err("Only https links can be opened.".into());
    }
    // SAFETY: plain call; the URL was checked above.
    let r = unsafe { ShellExecuteW(None, w!("open"), &HSTRING::from(url), None, None, SW_SHOWNORMAL) };
    if r.0 as isize > 32 { Ok(()) } else { Err("Windows could not open the link.".into()) }
}

/// An area from Hands (physical screen pixels: left, top, right, bottom) as CSS pixels
/// `[x, y, width, height]` inside a window whose top left is at `origin` on a monitor with `scale`.
pub fn to_css(a: [i64; 4], origin: [i32; 2], scale: f64) -> [f64; 4] {
    let k = if scale > 0.0 { scale } else { 1.0 };
    [
        (a[0] - i64::from(origin[0])) as f64 / k,
        (a[1] - i64::from(origin[1])) as f64 / k,
        (a[2] - a[0]) as f64 / k,
        (a[3] - a[1]) as f64 / k,
    ]
}

/// The middle of an area (physical pixels) lies on the monitor at `pos` with `size`.
pub fn on_monitor(a: [i64; 4], pos: [i32; 2], size: [u32; 2]) -> bool {
    let (x, y) = ((a[0] + a[2]) / 2, (a[1] + a[3]) / 2);
    let (l, t) = (i64::from(pos[0]), i64::from(pos[1]));
    (l..l + i64::from(size[0])).contains(&x) && (t..t + i64::from(size[1])).contains(&y)
}

/// A monitor in physical pixels: all of it, and its work area (position, size), which a window of ours covers.
pub struct Screen {
    pub pos: [i32; 2],
    pub size: [u32; 2],
    pub work: ([i32; 2], [u32; 2]),
    pub scale: f64,
}

/// `list` keeps what lies on the screen of its first item, where the overlay goes. The rest comes back by the screen's
/// place in `screens`, already in the CSS pixels of a window there. What lies on no screen cannot be seen and is dropped.
pub fn by_screen(list: &mut Vec<Value>, screens: &[Screen]) -> BTreeMap<usize, Vec<Value>> {
    let area = |i: &Value| serde_json::from_value::<[i64; 4]>(i["area"].clone()).ok();
    let on = |i: &Value| area(i).and_then(|a| screens.iter().position(|s| on_monitor(a, s.pos, s.size)));
    let here = list.iter().find_map(on);
    let mut more = BTreeMap::<usize, Vec<Value>>::new();
    list.retain_mut(|i| {
        let at = on(i);
        if let (Some(n), Some(a)) = (at.filter(|_| at != here), area(i)) {
            i["area"] = json!(to_css(a, screens[n].work.0, screens[n].scale));
            more.entry(n).or_default().push(i.take());
        }
        at.is_some() && at == here
    });
    more
}

/// Ends this process at once. A normal exit can hang forever: Windows' speech engine (MSTTSEngine_OneCore), while
/// unloading, waits for its own thread, which exit has already ended (seen 17 Dec, PID 5316). Hands notices the
/// closed pipe and lets go of everything itself.
pub fn end_now(code: i32) -> ! {
    use std::io::Write;
    use windows::Win32::System::Threading::{GetCurrentProcess, TerminateProcess};
    let _ = (std::io::stdout().flush(), std::io::stderr().flush());
    // SAFETY: ends this process; nothing runs after it.
    let _ = unsafe { TerminateProcess(GetCurrentProcess(), code as u32) };
    std::process::exit(code)
}

/// A named lock for this sign-in session. True when this copy now holds it, until it exits.
/// It is owned, not merely open: when a holder's thread ends, even while Windows is still closing that process
/// (seen with audio drivers), Windows marks the lock abandoned and exactly one waiting copy gets it (review 8, B17).
pub fn hold(name: &str) -> bool {
    use windows::Win32::Foundation::{CloseHandle, WAIT_ABANDONED, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject};
    let lock = HSTRING::from(format!("Local\\SpaceCommand-{name}"));
    let key = name.to_string();
    let (tx, rx) = std::sync::mpsc::channel();
    // Ownership belongs to a thread, so a thread of its own keeps it for the life of the process.
    std::thread::spawn(move || {
        // SAFETY: plain calls; the handle is kept open while owned, or closed at once.
        let owned = unsafe {
            CreateMutexW(None, false, &lock).ok().filter(|&h| {
                let w = WaitForSingleObject(h, 0);
                let owned = w == WAIT_OBJECT_0 || w == WAIT_ABANDONED;
                if !owned {
                    let _ = CloseHandle(h);
                }
                owned
            })
        };
        let Some(h) = owned else {
            let _ = tx.send(false);
            return;
        };
        let (let_go, asked) = std::sync::mpsc::channel::<std::sync::mpsc::Sender<()>>();
        HELD.lock().unwrap_or_else(|e| e.into_inner()).push((key, let_go));
        let _ = tx.send(true);
        // The list keeps the other end for as long as the process lives, so this waits until `let_go`.
        if let Ok(done) = asked.recv() {
            // SAFETY: this thread owns the lock and its handle.
            let _ = unsafe { (ReleaseMutex(h), CloseHandle(h)) };
            let _ = done.send(());
        }
    });
    let owned = rx.recv().unwrap_or(false);
    if owned {
        // Only for tools that look for the app (checks/agents.py); the lock decides alone.
        let _ = std::fs::write(holder_file(name), std::process::id().to_string());
    }
    owned
}

/// The locks `hold` took: name, and how to tell its thread to let go.
type LetGo = std::sync::mpsc::Sender<std::sync::mpsc::Sender<()>>;
static HELD: std::sync::Mutex<Vec<(String, LetGo)>> = std::sync::Mutex::new(vec![]);

/// Frees a lock `hold` took, before this process ends.
pub fn let_go(name: &str) {
    let mut held = HELD.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = held.iter().position(|(n, _)| n == name) {
        let (tx, rx) = std::sync::mpsc::channel();
        if held.remove(i).1.send(tx).is_ok() {
            let _ = rx.recv();
        }
    }
}

fn wish(name: &str) -> HSTRING {
    HSTRING::from(format!("Local\\SpaceCommand-{name}-wanted"))
}

/// For the holder of a lock that gives way: `asked` runs once, when another copy wants the lock (`take_over`).
pub fn when_wanted(name: &str, asked: impl FnOnce() + Send + 'static) {
    use windows::Win32::Foundation::{CloseHandle, WAIT_OBJECT_0};
    use windows::Win32::System::Threading::{CreateEventW, INFINITE, WaitForSingleObject};
    let wish = wish(name);
    std::thread::spawn(move || {
        // SAFETY: plain calls; the handle is this thread's own.
        unsafe {
            let Ok(h) = CreateEventW(None, false, false, &wish) else { return };
            let came = WaitForSingleObject(h, INFINITE) == WAIT_OBJECT_0;
            let _ = CloseHandle(h);
            if came {
                asked();
            }
        }
    });
}

/// `hold`, and a holder that gives way (`when_wanted`) is asked to and waited for, at most `limit`.
pub fn take_over(name: &str, limit: std::time::Duration) -> bool {
    use windows::Win32::Foundation::CloseHandle;
    use windows::Win32::System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent};
    let t = std::time::Instant::now();
    let mut asked = false;
    loop {
        if hold(name) {
            return true;
        }
        // SAFETY: plain calls; the handle is closed at once.
        asked = asked
            || unsafe {
                OpenEventW(EVENT_MODIFY_STATE, false, &wish(name)).is_ok_and(|h| {
                    let set = SetEvent(h).is_ok();
                    let _ = CloseHandle(h);
                    set
                })
            };
        // Nobody there gives way: half a second is for one that has only just taken the lock.
        if t.elapsed() > if asked { limit } else { std::time::Duration::from_millis(500) } {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
}

fn holder_file(name: &str) -> std::path::PathBuf {
    std::env::temp_dir().join(format!("SpaceCommand-{name}.pid"))
}

/// Plain message box, for when there is no window yet.
pub fn tell(text: &str) {
    // SAFETY: plain call with owned strings.
    unsafe { MessageBoxW(None, &HSTRING::from(text), w!("Space Command"), MB_OK | MB_ICONINFORMATION) };
}

/// Puts text on the clipboard (the overlay's Copy button; its window may not take focus).
pub fn set_clipboard(text: &str) -> Result<(), String> {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: plain calls; the memory is handed to the clipboard, which owns it after SetClipboardData succeeds.
    unsafe {
        if !(0..10).any(|_| {
            OpenClipboard(None).is_ok() || {
                std::thread::sleep(std::time::Duration::from_millis(5));
                false
            }
        }) {
            return Err("Another program is using the clipboard. Try again.".into());
        }
        let done = (|| {
            EmptyClipboard().map_err(|e| e.to_string())?;
            let mem = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2).map_err(|e| e.to_string())?;
            let p = GlobalLock(mem) as *mut u16;
            if p.is_null() {
                return Err("Could not copy.".to_string());
            }
            std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
            let _ = GlobalUnlock(mem);
            SetClipboardData(13, Some(HANDLE(mem.0))).map(|_| ()).map_err(|e| e.to_string())
        })();
        let _ = CloseClipboard();
        done
    }
}

/// The text the person copied. Read only when their own request asks about it.
pub fn clipboard_text() -> Option<String> {
    use windows::Win32::Foundation::{HANDLE, HGLOBAL};
    use windows::Win32::System::DataExchange::{CloseClipboard, GetClipboardData, OpenClipboard};
    use windows::Win32::System::Memory::{GlobalLock, GlobalUnlock};
    // Another program may hold it for a moment.
    let open = (0..10).any(|_| {
        // SAFETY: plain calls; closed below.
        let ok = unsafe { OpenClipboard(None) }.is_ok();
        if !ok {
            std::thread::sleep(std::time::Duration::from_millis(5));
        }
        ok
    });
    if !open {
        return None;
    }
    // SAFETY: the handle belongs to the open clipboard; the text ends with a zero.
    let text = unsafe {
        GetClipboardData(13).ok().and_then(|h: HANDLE| {
            let p = GlobalLock(HGLOBAL(h.0)) as *const u16;
            if p.is_null() {
                return None;
            }
            let n = (0..).take_while(|&i| *p.add(i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(HGLOBAL(h.0));
            Some(s)
        })
    };
    // SAFETY: opened above.
    let _ = unsafe { CloseClipboard() };
    text.filter(|t| !t.trim().is_empty())
}

/// Seconds to add to UTC for the local time now.
pub fn local_offset() -> i64 {
    use windows::Win32::System::Time::{GetTimeZoneInformation, TIME_ZONE_INFORMATION};
    let mut z = TIME_ZONE_INFORMATION::default();
    // SAFETY: fills our own struct.
    let id = unsafe { GetTimeZoneInformation(&mut z) };
    let bias = z.Bias + if id == 2 { z.DaylightBias } else { z.StandardBias };
    -i64::from(bias) * 60
}

/// A Windows notification from a short-lived icon on our window `h`. Windows 10 and 11 show it as a toast.
/// The icon goes after 10 s, unless a newer notification took it over.
pub fn notify(h: HWND, title: &str, text: &str) {
    use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
    use windows::Win32::UI::Shell::*;
    const ID: u32 = 0x5C01;
    static LAST: AtomicU64 = AtomicU64::new(0);
    // SAFETY: plain call; the icon is ours and is destroyed below.
    let icon = std::env::current_exe().ok().map(|p| unsafe { ExtractIconW(None, &HSTRING::from(p.as_path()), 0) });
    // 1 means the file has no icons.
    let icon = icon.filter(|i| !i.is_invalid() && i.0 as isize != 1).unwrap_or_default();
    let mut d = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: h,
        uID: ID,
        uFlags: NIF_ICON | NIF_TIP | NIF_INFO,
        hIcon: icon,
        dwInfoFlags: NIIF_INFO,
        ..Default::default()
    };
    fill(&mut d.szTip, "Space Command");
    fill(&mut d.szInfoTitle, title);
    fill(&mut d.szInfo, text);
    let n = LAST.fetch_add(1, SeqCst) + 1;
    // SAFETY: our struct lives for the calls. An icon still there from the last notification is changed instead.
    let shown = unsafe { Shell_NotifyIconW(NIM_ADD, &d).as_bool() || Shell_NotifyIconW(NIM_MODIFY, &d).as_bool() };
    let (h, icon) = (h.0 as isize, icon.0 as isize);
    std::thread::spawn(move || {
        if shown {
            std::thread::sleep(std::time::Duration::from_secs(10));
        }
        // SAFETY: removes only our own icon, and destroys the icon handle made above.
        unsafe {
            if shown && LAST.load(SeqCst) == n {
                let d = NOTIFYICONDATAW {
                    cbSize: size_of::<NOTIFYICONDATAW>() as u32,
                    hWnd: HWND(h as _),
                    uID: ID,
                    ..Default::default()
                };
                let _ = Shell_NotifyIconW(NIM_DELETE, &d);
            }
            if icon != 0 {
                let _ = DestroyIcon(HICON(icon as _));
            }
        }
    });
}

/// Mean relative luminance 0..1 of GDI colours (0x00BBGGRR): sRGB made linear, Rec. 709 weights. None: no colours.
fn luminance(colors: &[u32]) -> Option<f64> {
    let linear = |c: u32, shift: u32| {
        let v = f64::from((c >> shift) & 0xFF) / 255.0;
        if v <= 0.04045 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    let one = |c: &u32| 0.2126 * linear(*c, 0) + 0.7152 * linear(*c, 8) + 0.0722 * linear(*c, 16);
    (!colors.is_empty()).then(|| colors.iter().map(one).sum::<f64>() / colors.len() as f64)
}

/// Brightness 0..1 of the screen inside `r` (physical pixels: left, top, right, bottom) at each point of a 6 x 3 grid,
/// so the caption can tell a plain backdrop from a busy one.
/// Our windows are left out of capture (WDA_EXCLUDEFROMCAPTURE), so the screen shows what is behind the caption,
/// not the caption. With `privacy.show_in_capture` on, a few of the caption's own pixels may be read: a small
/// error, accepted. None when no pixel could be read.
pub fn brightness(r: [i32; 4]) -> Option<Vec<f64>> {
    use windows::Win32::Graphics::Gdi::{CLR_INVALID, GetDC, GetPixel, ReleaseDC};
    let [l, t, right, b] = r.map(i64::from);
    // SAFETY: plain calls; the screen's DC is released before returning.
    unsafe {
        let dc = GetDC(None);
        if dc.is_invalid() {
            return None;
        }
        let colors: Vec<u32> = (0..18)
            .map(|k| {
                let (i, j) = (k % 6, k / 6);
                GetPixel(dc, (l + (right - l) * (2 * i + 1) / 12) as i32, (t + (b - t) * (2 * j + 1) / 6) as i32).0
            })
            .filter(|c| *c != CLR_INVALID)
            .collect();
        ReleaseDC(None, dc);
        (!colors.is_empty()).then(|| colors.iter().filter_map(|c| luminance(&[*c])).collect())
    }
}

/// A soft 70 ms tone as a 16-bit mono WAV, its pitch sliding from `from` to `to` Hz, faded in and out so it does not click.
fn wav(from: f64, to: f64) -> Vec<u8> {
    const RATE: u32 = 22050;
    let n = RATE as usize * 70 / 1000;
    let fade = n as f64 / 7.0;
    let mut phase = 0.0;
    let mut data = Vec::with_capacity(n * 2);
    for i in 0..n {
        phase += std::f64::consts::TAU * (from + (to - from) * i as f64 / n as f64) / f64::from(RATE);
        let edge = (i.min(n - 1 - i) as f64 / fade).min(1.0);
        data.extend((((0.15 * edge * phase.sin()) * 32767.0) as i16).to_le_bytes());
    }
    let mut w = Vec::with_capacity(44 + data.len());
    w.extend(b"RIFF");
    w.extend((36 + data.len() as u32).to_le_bytes());
    w.extend(b"WAVEfmt ");
    w.extend(16u32.to_le_bytes());
    w.extend([1u16, 1].map(u16::to_le_bytes).concat());
    w.extend(RATE.to_le_bytes());
    w.extend((RATE * 2).to_le_bytes());
    w.extend([2u16, 16].map(u16::to_le_bytes).concat());
    w.extend(b"data");
    w.extend((data.len() as u32).to_le_bytes());
    w.extend(data);
    w
}

/// Setting `general.sounds`: rising when listening starts, falling when it stops. Never waits.
pub fn chime(rising: bool) {
    use std::sync::OnceLock;
    use windows::Win32::Media::Audio::{PlaySoundW, SND_ASYNC, SND_MEMORY, SND_NODEFAULT};
    // Windows reads the buffer while it plays, so both live for the whole run.
    static UP: OnceLock<Vec<u8>> = OnceLock::new();
    static DOWN: OnceLock<Vec<u8>> = OnceLock::new();
    let w = if rising { UP.get_or_init(|| wav(660.0, 990.0)) } else { DOWN.get_or_init(|| wav(990.0, 660.0)) };
    // SAFETY: with SND_MEMORY the pointer is a whole WAV in memory, which stays alive (above).
    let _ = unsafe { PlaySoundW(windows::core::PCWSTR(w.as_ptr().cast()), None, SND_MEMORY | SND_ASYNC | SND_NODEFAULT) };
}

/// `s` as a zero-ended wide string in `dst`, cut to fit without splitting a character.
fn fill(dst: &mut [u16], s: &str) {
    dst.fill(0);
    let mut n = 0;
    for c in s.chars() {
        let mut b = [0; 2];
        let c = c.encode_utf16(&mut b);
        if n + c.len() >= dst.len() {
            break;
        }
        dst[n..n + c.len()].copy_from_slice(c);
        n += c.len();
    }
}

/// A program's own product name from its version info ("Google Chrome" for chrome.exe), if it has one.
pub fn product_name(program: &str) -> Option<String> {
    use windows::Win32::Storage::FileSystem::{GetFileVersionInfoSizeW, GetFileVersionInfoW, VerQueryValueW};
    let path = HSTRING::from(program);
    // SAFETY: the buffer is as large as Windows asked for, and every pointer read back points inside it.
    unsafe {
        let size = GetFileVersionInfoSizeW(&path, None);
        if size == 0 {
            return None;
        }
        let mut data = vec![0u8; size as usize];
        GetFileVersionInfoW(&path, None, size, data.as_mut_ptr().cast()).ok()?;
        let (mut p, mut len) = (std::ptr::null_mut(), 0u32);
        // The first language the file lists, else US English in Unicode.
        let lang = match VerQueryValueW(data.as_ptr().cast(), w!("\\VarFileInfo\\Translation"), &mut p, &mut len).as_bool()
            && len >= 4
        {
            true => {
                let t = std::slice::from_raw_parts(p.cast::<u16>(), 2);
                format!("{:04x}{:04x}", t[0], t[1])
            }
            false => "040904b0".into(),
        };
        let key = HSTRING::from(format!("\\StringFileInfo\\{lang}\\FileDescription"));
        if !VerQueryValueW(data.as_ptr().cast(), &key, &mut p, &mut len).as_bool() || len == 0 {
            return None;
        }
        let text = String::from_utf16_lossy(std::slice::from_raw_parts(p.cast::<u16>(), len as usize));
        Some(text.trim_end_matches('\0').trim().to_string()).filter(|t| !t.is_empty())
    }
}

/// Windows' own folder picker, owned by `owner`, starting in `start` when it exists. None when the person
/// cancels. It blocks its thread, so callers run it off the window's thread.
pub fn pick_folder(owner: isize, start: Option<&str>) -> Result<Option<String>, String> {
    use windows::Win32::System::Com::{
        CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoTaskMemFree, CoUninitialize,
    };
    use windows::Win32::UI::Shell::{
        FOS_FORCEFILESYSTEM, FOS_PICKFOLDERS, FileOpenDialog, IFileOpenDialog, IShellItem, SHCreateItemFromParsingName,
        SIGDN_FILESYSPATH,
    };
    // SAFETY: COM is started on this thread for this call only; the returned path is freed with CoTaskMemFree.
    unsafe {
        let started = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        let r = (|| {
            let d: IFileOpenDialog = CoCreateInstance(&FileOpenDialog, None, CLSCTX_INPROC_SERVER).map_err(|e| e.message())?;
            d.SetOptions(d.GetOptions().map_err(|e| e.message())? | FOS_PICKFOLDERS | FOS_FORCEFILESYSTEM)
                .map_err(|e| e.message())?;
            if let Some(item) = start
                .filter(|s| std::path::Path::new(s).is_dir())
                .and_then(|s| SHCreateItemFromParsingName::<_, _, IShellItem>(&HSTRING::from(s), None).ok())
            {
                let _ = d.SetFolder(&item);
            }
            // Cancel is an error from Show: no folder.
            if d.Show(Some(HWND(owner as *mut _))).is_err() {
                return Ok(None);
            }
            let p = d.GetResult().and_then(|i| i.GetDisplayName(SIGDN_FILESYSPATH)).map_err(|e| e.message())?;
            let path = p.to_string().map_err(|e| e.to_string());
            CoTaskMemFree(Some(p.0 as *const _));
            path.map(Some)
        })();
        if started {
            CoUninitialize();
        }
        r.map_err(|e: String| format!("Windows could not open the folder picker: {e}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_over_the_whole_screen_is_full_screen() {
        let screen = [0, 0, 1920, 1080];
        assert!(fills(screen, screen, false, false), "a game");
        assert!(fills(screen, screen, true, false), "F11 in a maximised browser");
        assert!(fills([-1920, 0, 0, 1080], [-1920, 0, 0, 1080], false, false), "on the left screen");
        assert!(!fills([-8, -8, 1928, 1040], screen, true, true), "maximised");
        assert!(!fills([-8, -8, 1928, 1088], screen, true, true), "maximised, and the taskbar hides itself");
        assert!(!fills([0, 0, 1920, 1079], screen, false, false), "as our own overlay");
    }

    #[test]
    fn marks_are_grouped_by_monitor() {
        // Main 1920x1080 at 0,0; a second one left of it at -2880,0.
        // SC-19: a main screen at 100 % and one at 150 % left of it and higher, so with negative positions, whose
        // taskbar is on top. Each number goes to its own, in that screen's pixels; none is lost or doubled.
        let screens = [
            Screen { pos: [0, 0], size: [1920, 1080], work: ([0, 0], [1920, 1040]), scale: 1.0 },
            Screen { pos: [-2880, -300], size: [2880, 1620], work: ([-2880, -240], [2880, 1560]), scale: 1.5 },
        ];
        let split = |areas: &[[i64; 4]]| {
            let mut list: Vec<_> = areas.iter().enumerate().map(|(n, a)| json!({"n": n, "area": a})).collect();
            let more = by_screen(&mut list, &screens);
            (json!(list), json!(more))
        };
        let (main, left, nowhere) = ([10, 10, 50, 50], [-2730, 300, -2430, 360], [0, 5000, 9, 5009]);
        let there = json!({"n": 1, "area": [100.0, 360.0, 200.0, 40.0]});
        let here = json!([{"n": 0, "area": main}, {"n": 2, "area": main}]);
        assert_eq!(split(&[main, left, main, nowhere]), (here, json!({"1": [there]})));
        // The first one says where the overlay goes.
        let (here, more) = split(&[left, main]);
        assert_eq!((here[0]["area"].clone(), more["0"][0]["area"].clone()), (json!(left), json!([10.0, 10.0, 40.0, 40.0])));
        assert_eq!(split(&[]), (json!([]), json!({})));
        assert!(on_monitor([10, 10, 50, 50], [0, 0], [1920, 1080]));
        assert!(!on_monitor([-2730, 300, -2430, 360], [0, 0], [1920, 1080]));
        assert!(on_monitor([-2730, 300, -2430, 360], [-2880, 0], [2880, 1620]));
    }

    #[test]
    fn a_lock_is_held_by_one_copy_only() {
        let name = format!("test-{}", std::process::id());
        assert!(hold(&name));
        assert!(!hold(&name), "already held");
    }

    /// Review 8, B17: a holder that has exited while Windows still closes its handle. Exactly one copy
    /// takes its place, and no copy gets the lock too once the old handle finally goes.
    #[test]
    fn a_lock_left_by_an_exited_holder_goes_to_exactly_one_copy() {
        use windows::Win32::Foundation::{CloseHandle, HANDLE};
        use windows::Win32::System::Threading::CreateMutexW;
        let name = format!("test-handoff-{}", std::process::id());
        let full = format!("Local\\SpaceCommand-{name}");
        // SAFETY: the old holder owns the lock on a thread that ends; its handle stays open until closed below.
        let old = std::thread::spawn(move || unsafe { CreateMutexW(None, true, &HSTRING::from(full)).unwrap().0 as isize })
            .join()
            .unwrap();
        let mut gone = std::process::Command::new("cmd").args(["/c", "exit"]).spawn().unwrap();
        gone.wait().unwrap();
        std::fs::write(holder_file(&name), gone.id().to_string()).unwrap();
        let b = std::thread::spawn({
            let name = name.clone();
            move || hold(&name)
        });
        let c = std::thread::spawn({
            let name = name.clone();
            move || hold(&name)
        });
        let (b, c) = (b.join().unwrap(), c.join().unwrap());
        assert!(b ^ c, "one copy goes on: {b} {c}");
        // SAFETY: the old holder's handle, made above.
        let _ = unsafe { CloseHandle(HANDLE(old as _)) };
        assert!(!hold(&name), "nobody else while that copy holds it");
        let _ = std::fs::remove_file(holder_file(&name));
    }

    #[test]
    fn hands_areas_become_overlay_css_pixels() {
        // A 150% monitor left of the main one, work area starting at (-2880, 0).
        assert_eq!(to_css([-2730, 300, -2430, 360], [-2880, 0], 1.5), [100.0, 200.0, 200.0, 40.0]);
        // The main monitor at 100%, taskbar on top: work area starts at y = 48.
        assert_eq!(to_css([10, 58, 34, 82], [0, 48], 1.0), [10.0, 10.0, 24.0, 24.0]);
        // A point (`activity`) on a 125 % screen left of the first.
        assert_eq!(to_css([-1420, 125, -1420, 125], [-1920, 0], 1.25), [400.0, 100.0, 0.0, 0.0]);
        // 250% on a monitor below, odd pixels stay exact.
        assert_eq!(to_css([5, 2165, 10, 2170], [0, 2160], 2.5), [2.0, 2.0, 2.0, 2.0]);
    }

    #[test]
    fn links_must_be_https() {
        assert!(open_https("http://x.com").is_err());
        assert!(open_https("file:///c:/windows").is_err());
        assert!(open_https("https://x.com/a b").is_err());
    }

    #[test]
    fn notice_text_is_cut_to_fit() {
        let wide = |s: &str| s.encode_utf16().collect::<Vec<_>>();
        let mut b = [7u16; 4];
        fill(&mut b, "abcdef");
        assert_eq!(b[..], [wide("abc"), vec![0]].concat()[..]);
        fill(&mut b, "a");
        assert_eq!(b[..], [wide("a"), vec![0, 0, 0]].concat()[..], "the rest is cleared");
        fill(&mut b, "ab\u{1F600}");
        assert_eq!(b[..], [wide("ab"), vec![0, 0]].concat()[..], "half a character is left out");
    }

    #[test]
    fn luminance_of_known_colours() {
        let near = |c: &[u32], want: f64| luminance(c).is_some_and(|l| (l - want).abs() < 0.002);
        assert!(near(&[0x000000], 0.0) && near(&[0xFFFFFF], 1.0));
        assert!(near(&[0x808080], 0.216), "sRGB grey 128 is about 22% light");
        assert!(near(&[0x0000FF], 0.2126) && near(&[0xFF0000], 0.0722), "red is the low byte");
        assert!(near(&[0x000000, 0xFFFFFF], 0.5), "the mean");
        assert_eq!(luminance(&[]), None);
    }

    #[test]
    fn chimes_are_short_soft_wavs() {
        let w = wav(660.0, 990.0);
        let u32at = |i: usize| u32::from_le_bytes(w[i..i + 4].try_into().unwrap());
        let u16at = |i: usize| u16::from_le_bytes(w[i..i + 2].try_into().unwrap());
        assert_eq!((&w[0..4], &w[8..16], &w[36..40]), (&b"RIFF"[..], &b"WAVEfmt "[..], &b"data"[..]));
        assert_eq!(u32at(4) as usize, w.len() - 8);
        // PCM, mono, 22050 Hz, 2 bytes a sample.
        assert_eq!(
            (u32at(16), u16at(20), u16at(22), u32at(24), u32at(28), u16at(32), u16at(34)),
            (16, 1, 1, 22050, 44100, 2, 16)
        );
        assert_eq!(u32at(40) as usize, w.len() - 44);
        let s: Vec<i32> = w[44..].chunks(2).map(|b| i32::from(i16::from_le_bytes([b[0], b[1]]))).collect();
        assert!((60..=80).contains(&(s.len() * 1000 / 22050)), "about 70 ms: {}", s.len());
        let peak = s.iter().map(|v| v.abs()).max().unwrap();
        assert!(peak > 3000 && peak <= 4916, "soft: {peak}");
        assert!(s[0].abs() < 300 && s[s.len() - 1].abs() < 300, "no click at either end");
    }

    #[test]
    fn hardware_is_read() {
        let h = hardware();
        assert!(h["ram_mb"].as_u64().unwrap() > 512, "{h}");
        assert!(h["threads"].as_u64().unwrap() > 0, "{h}");
    }

    /// A program sets the size (SetWindowPos), not a person's drag.
    #[test]
    fn a_program_cannot_make_the_window_too_small() {
        use windows::Win32::Foundation::{LPARAM, LRESULT, RECT, WPARAM};
        unsafe extern "system" fn like_tao(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
            // SAFETY: as tao answers: the least size, and the position message kept from Windows.
            unsafe {
                match m {
                    WM_GETMINMAXINFO => {
                        (*(l.0 as *mut MINMAXINFO)).ptMinTrackSize = windows::Win32::Foundation::POINT { x: 720, y: 480 }
                    }
                    WM_WINDOWPOSCHANGING => {}
                    _ => return DefWindowProcW(h, m, w, l),
                }
            }
            LRESULT(0)
        }
        // SAFETY: a hidden window of this test, destroyed at the end.
        unsafe {
            let class = WNDCLASSW { lpfnWndProc: Some(like_tao), lpszClassName: w!("sc test least"), ..Default::default() };
            assert_ne!(RegisterClassW(&class), 0);
            let h = CreateWindowExW(
                Default::default(),
                w!("sc test least"),
                None,
                WS_OVERLAPPEDWINDOW,
                0,
                0,
                900,
                600,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let after = |x, y| {
                SetWindowPos(h, None, 0, 0, x, y, SWP_NOZORDER | SWP_NOACTIVATE).unwrap();
                let mut r = RECT::default();
                GetWindowRect(h, &mut r).unwrap();
                (r.right - r.left, r.bottom - r.top)
            };
            assert_eq!(after(284, 191), (284, 191), "the fault itself: nothing holds the size");
            keep_least_size(h);
            assert_eq!(after(284, 191), (720, 480));
            assert_eq!(after(1000, 300), (1000, 480));
            let _ = DestroyWindow(h);
        }
    }

    /// tao writes the whole style anew with each change; "never activate" stays.
    #[test]
    fn the_overlay_keeps_its_style_whatever_tao_writes() {
        // SAFETY: a hidden window of this test, destroyed at the end.
        unsafe {
            let h =
                CreateWindowExW(Default::default(), w!("STATIC"), None, WS_POPUP, 0, 0, 10, 10, None, None, None, None).unwrap();
            let ours = (WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0) as isize;
            leaves_the_keyboard(h);
            assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE) & ours, ours);
            SetWindowLongPtrW(h, GWL_EXSTYLE, (WS_EX_LAYERED.0 | WS_EX_TRANSPARENT.0) as isize);
            assert_eq!(GetWindowLongPtrW(h, GWL_EXSTYLE) & ours, ours, "written over");
            let _ = DestroyWindow(h);
        }
    }

    /// Setting `privacy.show_in_capture`: off, left out of every capture; on, shown, with the part
    /// that shows marked for Hands.
    #[test]
    fn our_windows_show_in_recordings_only_when_allowed() {
        use std::sync::atomic::Ordering::SeqCst;
        // SAFETY: a hidden window of this test, destroyed at the end.
        unsafe {
            let h = CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                w!("sc test capture"),
                WS_POPUP,
                0,
                0,
                10,
                10,
                None,
                None,
                None,
                None,
            )
            .unwrap();
            let affinity = || {
                let mut a = 0;
                GetWindowDisplayAffinity(h, &mut a).unwrap();
                a
            };
            SHOW_IN_CAPTURE.store(false, SeqCst);
            exclude_from_capture(h);
            assert_eq!(affinity(), WDA_EXCLUDEFROMCAPTURE.0);
            SHOW_IN_CAPTURE.store(true, SeqCst);
            exclude_from_capture(h);
            assert_eq!(affinity(), WDA_NONE.0);
            SHOW_IN_CAPTURE.store(false, SeqCst);
            mark_shown(h, Some([-1920, 5, 300, 1440]));
            let p = GetPropW(h, w!("SpaceCommand.Shows")).0 as u64;
            assert_eq!([48, 32, 16, 0].map(|s| (p >> s) as u16 as i16 as i32), [-1920, 5, 300, 1440]);
            mark_shown(h, None);
            assert_eq!(GetPropW(h, w!("SpaceCommand.Shows")).0 as u64, u64::MAX, "nothing shows");
            let _ = DestroyWindow(h);
        }
    }
}
