//! A program's windows: which run, which is its main one (also when hidden in the tray), bringing it to the front.

use super::sys::windows_of;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::WindowsAndMessaging::*;

/// A window a person would call the program's: titled, of its own (not a tool window, not owned). Caption or not:
/// some programs draw their own frame.
pub fn main_window(w: u64) -> bool {
    super::sys::top(w) && unsafe { GetWindowTextLengthW(HWND(w as *mut _)) } > 0
}

pub fn visible(w: u64) -> bool {
    unsafe { IsWindowVisible(HWND(w as *mut _)).as_bool() }
}

/// The program's windows: the ones that show first, a captioned one before a frameless one.
pub fn windows(pids: &[u32]) -> Vec<u64> {
    let mut ws: Vec<u64> = windows_of(pids).into_iter().filter(|&w| main_window(w)).collect();
    let caption = |w: u64| unsafe { GetWindowLongW(HWND(w as *mut _), GWL_STYLE) } as u32 & WS_CAPTION.0 != 0;
    ws.sort_by_key(|&w| (!super::sys::shows(w), !caption(w)));
    ws
}

/// The window in front now.
pub fn front() -> u64 {
    unsafe { GetForegroundWindow() }.0 as u64
}

/// Shown, restored and in front, also from the tray. False: Windows did not let it.
pub fn to_front(w: u64) -> bool {
    let h = HWND(w as *mut _);
    unsafe {
        if !IsWindowVisible(h).as_bool() {
            let _ = ShowWindow(h, SW_SHOW);
        }
        if IsIconic(h).as_bool() {
            let _ = ShowWindow(h, SW_RESTORE);
        }
    }
    if crate::act::bring_front(w) {
        return true;
    }
    // Windows keeps the front from a program that did not get the last input (a Start or notice flyout is in
    // front, say, as a toast can be). An Alt tap from us (marked as ours) lifts that lock; then once more.
    let _ = crate::input::keys("alt", &|| true);
    unsafe {
        let _ = SetForegroundWindow(h);
        SwitchToThisWindow(h, true);
    }
    let until = std::time::Instant::now() + std::time::Duration::from_millis(300);
    while unsafe { GetForegroundWindow() } != h && std::time::Instant::now() < until {
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    if unsafe { GetForegroundWindow() == h } {
        return true;
    }
    // An open Start menu or Search keeps the front whatever is asked (test room); Escape closes it, as a person would.
    let front = crate::reader::window_process(unsafe { GetForegroundWindow() }.0 as u64);
    let program = crate::reader::program_of(front).0;
    let start = ["\\startmenuexperiencehost.exe", "\\searchhost.exe"].iter().any(|p| program.ends_with(p));
    start && crate::input::keys("esc", &|| true).is_ok() && {
        std::thread::sleep(std::time::Duration::from_millis(200));
        crate::act::bring_front(w)
    }
}

/// Smallest, largest, normal, or the left or right half of its screen.
pub fn place(w: u64, to: sc_core::pc::WindowTo) -> bool {
    use sc_core::pc::WindowTo;
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    let h = HWND(w as *mut _);
    unsafe {
        match to {
            WindowTo::Front => return to_front(w),
            WindowTo::Smallest => {
                let _ = ShowWindow(h, SW_MINIMIZE);
                return IsIconic(h).as_bool();
            }
            WindowTo::Largest => {
                let _ = ShowWindow(h, SW_MAXIMIZE);
                return IsZoomed(h).as_bool();
            }
            WindowTo::Normal => {
                let _ = ShowWindow(h, SW_RESTORE);
                return !IsZoomed(h).as_bool() && !IsIconic(h).as_bool();
            }
            WindowTo::NextScreen => return next_screen(h),
            WindowTo::Left | WindowTo::Right => {}
        }
        let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if !GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m).as_bool() {
            return false;
        }
        let r = m.rcWork;
        let half = (r.right - r.left) / 2;
        let x = if to == WindowTo::Left { r.left } else { r.left + half };
        let _ = ShowWindow(h, SW_RESTORE);
        SetWindowPos(h, None, x, r.top, half, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE).is_ok()
    }
}

/// The screens' work areas, in Windows' order.
fn work_areas() -> Vec<windows::Win32::Foundation::RECT> {
    use windows::Win32::Foundation::{LPARAM, RECT};
    use windows::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> windows::core::BOOL {
        let mut i = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        if unsafe { GetMonitorInfoW(m, &mut i) }.as_bool() {
            unsafe { &mut *(out.0 as *mut Vec<RECT>) }.push(i.rcWork);
        }
        true.into()
    }
    let mut all: Vec<RECT> = vec![];
    unsafe {
        let _ = EnumDisplayMonitors(None, None, Some(each), LPARAM(&mut all as *mut _ as isize));
    }
    all
}

pub fn screens() -> usize {
    work_areas().len()
}

/// r33y: the same place on the next screen, kept inside it; a full-size window stays full size there.
fn next_screen(h: HWND) -> bool {
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    let all = work_areas();
    let mut m = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    if all.len() < 2 || !unsafe { GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut m) }.as_bool() {
        return false;
    }
    let now = m.rcWork;
    let i = all.iter().position(|r| *r == now).unwrap_or(0);
    let to = all[(i + 1) % all.len()];
    unsafe {
        let zoomed = IsZoomed(h).as_bool();
        let _ = ShowWindow(h, SW_RESTORE);
        let mut r = Default::default();
        if GetWindowRect(h, &mut r).is_err() {
            return false;
        }
        let (w, ht) = ((r.right - r.left).min(to.right - to.left), (r.bottom - r.top).min(to.bottom - to.top));
        let x = (to.left + r.left - now.left).clamp(to.left, to.right - w);
        let y = (to.top + r.top - now.top).clamp(to.top, to.bottom - ht);
        let moved = SetWindowPos(h, None, x, y, w, ht, SWP_NOZORDER | SWP_NOACTIVATE).is_ok();
        if zoomed {
            let _ = ShowWindow(h, SW_MAXIMIZE);
        }
        let mut after = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        moved && GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut after).as_bool() && after.rcWork == to
    }
}

/// r33x: how a window shows (Windows' show command, 0 when hidden) and its normal place, to put it back after.
pub fn was(w: u64) -> (u32, [i32; 4]) {
    let mut p = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..Default::default() };
    let _ = unsafe { GetWindowPlacement(HWND(w as *mut _), &mut p) };
    let r = p.rcNormalPosition;
    (if visible(w) { p.showCmd } else { SW_HIDE.0 as u32 }, [r.left, r.top, r.right, r.bottom])
}

/// Puts back what `was` gave, without taking the front: a hidden window hides again, a minimised one goes small.
pub fn put(w: u64, show: u32, rect: [i32; 4]) -> bool {
    use windows::Win32::Foundation::RECT;
    let show = match SHOW_WINDOW_CMD(show as i32) {
        SW_SHOWMINIMIZED | SW_MINIMIZE => SW_SHOWMINNOACTIVE,
        SW_SHOWNORMAL | SW_RESTORE => SW_SHOWNOACTIVATE,
        other => other,
    };
    let [left, top, right, bottom] = rect;
    let p = WINDOWPLACEMENT {
        length: size_of::<WINDOWPLACEMENT>() as u32,
        showCmd: show.0 as u32,
        rcNormalPosition: RECT { left, top, right, bottom },
        ..Default::default()
    };
    unsafe { SetWindowPlacement(HWND(w as *mut _), &p) }.is_ok()
}
