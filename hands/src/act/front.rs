//! The window in front: taking it for a step only with a yes, giving the person's window back, and window actions.

use super::*;

thread_local!(static WAY: std::cell::RefCell<Option<String>> = const { std::cell::RefCell::new(None) });
/// Real input is about to be used. The journal says why (work beside the person, review 6 idea 3); the first reason wins.
pub(super) fn by_hand(why: &str) {
    WAY.with(|w| w.borrow_mut().get_or_insert_with(|| format!("foreground: {why}")).len());
}
pub(super) fn take_way() -> String {
    WAY.with(|w| w.borrow_mut().take()).unwrap_or_else(|| "background".into())
}
/// The window in front and the pointer: what a background step must leave as it was.
pub(super) fn front_and_pointer() -> (u64, [i32; 2]) {
    (unsafe { GetForegroundWindow() }.0 as u64, input::cursor())
}

thread_local! {
    /// This step may take the front: the person's own window is not there, or they said yes.
    pub(super) static MAY_FRONT: std::cell::Cell<bool> = const { std::cell::Cell::new(true) };
    /// It stopped because it needs the front.
    pub(super) static NEEDS_FRONT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}
pub(super) const NEEDS: &str = "this step needs the window in front, and you did not say yes to that";
/// False, and noted, when the step needs the front but may not take it.
pub(super) fn may_take_front() -> bool {
    MAY_FRONT.get() || {
        NEEDS_FRONT.set(true);
        false
    }
}

/// The person's place before a step: the window in front, its focused control, the pointer.
pub(super) struct Had {
    pub(super) front: u64,
    pub(super) focus: u64,
    pub(super) pointer: [i32; 2],
}
impl Had {
    pub(super) fn of(front: u64) -> Self {
        Self { front, focus: focus_of(HWND(front as *mut _)), pointer: input::cursor() }
    }
    /// Puts back whatever of it moved. A plain text box keeps its own selection while it has no focus.
    pub(super) fn give_back(&self) {
        use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
        use windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
        if !in_front(self.front) && !bring_front(self.front) {
            return;
        }
        let h = HWND(self.front as *mut _);
        if self.focus != 0 && focus_of(h) != self.focus {
            unsafe {
                let (me, them) = (GetCurrentThreadId(), GetWindowThreadProcessId(h, None));
                if AttachThreadInput(me, them, true).as_bool() {
                    let _ = SetFocus(Some(HWND(self.focus as *mut _)));
                    let _ = AttachThreadInput(me, them, false);
                }
            }
        }
        if input::cursor() != self.pointer {
            let _ = unsafe { SetCursorPos(self.pointer[0], self.pointer[1]) };
        }
    }
}
pub(crate) fn focus_of(window: HWND) -> u64 {
    let mut g = GUITHREADINFO { cbSize: size_of::<GUITHREADINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetGUIThreadInfo(GetWindowThreadProcessId(window, None), &mut g) };
    g.hwndFocus.0 as u64
}
/// A window of Space Command itself (its bar), which the person does not lose by a step.
pub(super) fn ours(window: u64) -> bool {
    let mut pid = 0;
    unsafe { GetWindowThreadProcessId(HWND(window as *mut _), Some(&mut pid)) };
    let (path, _) = crate::reader::program_of(pid);
    pid == std::process::id() || path.ends_with("\\space-command.exe")
}

/// Did the window reach the state a window action asked for?
pub(super) fn window_is(w: WindowAction, window: u64) -> bool {
    let h = HWND(window as *mut _);
    unsafe {
        match w {
            WindowAction::Minimise => IsIconic(h).as_bool(),
            WindowAction::Maximise => IsZoomed(h).as_bool(),
            WindowAction::Front => GetForegroundWindow() == h,
            WindowAction::Close => closed(window),
        }
    }
}

pub(super) fn manage(w: WindowAction, window: u64) -> Result<After, Cut> {
    let h = HWND(window as *mut _);
    unsafe {
        match w {
            WindowAction::Minimise => {
                let _ = ShowWindow(h, SW_MINIMIZE);
            }
            WindowAction::Maximise => {
                let _ = ShowWindow(h, SW_MAXIMIZE);
            }
            WindowAction::Front => {
                if IsIconic(h).as_bool() {
                    let _ = ShowWindow(h, SW_RESTORE);
                }
                if !bring_front(window) {
                    return Err(Cut::Failed("Windows did not let me bring it to the front".into()));
                }
            }
            // The program itself asks about anything unsaved.
            WindowAction::Close => PostMessageW(Some(h), WM_CLOSE, WPARAM(0), LPARAM(0))?,
        }
    }
    Ok(After::default())
}

pub(super) fn in_front(window: u64) -> bool {
    unsafe { GetForegroundWindow() }.0 as u64 == window
}

/// Keys sent now reach this window: it is in front, or its own menu or dialog is.
pub(crate) fn keys_reach(window: u64) -> bool {
    in_front(window) || popup_of(window)
}

/// Windows lets only the program in front give the front away. Joining its input for a moment counts as that.
pub(crate) fn bring_front(window: u64) -> bool {
    use windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
    if in_front(window) {
        return true;
    }
    let h = HWND(window as *mut _);
    unsafe {
        let (me, front) = (GetCurrentThreadId(), GetWindowThreadProcessId(GetForegroundWindow(), None));
        let joined = front != 0 && front != me && AttachThreadInput(me, front, true).as_bool();
        let _ = SetForegroundWindow(h);
        let _ = BringWindowToTop(h);
        if joined {
            let _ = AttachThreadInput(me, front, false);
        }
    }
    let until = Instant::now() + Duration::from_millis(500);
    while !in_front(window) && Instant::now() < until {
        sleep(Duration::from_millis(10));
    }
    in_front(window)
}

pub(super) fn closed(window: u64) -> bool {
    let h = HWND(window as *mut _);
    unsafe { !IsWindow(Some(h)).as_bool() || !IsWindowVisible(h).as_bool() }
}

/// Asks before taking the front from the person's window (review 9), unless the step is in a window the person asked
/// for: one on the task's list (audit row 28).
pub(super) fn asks_front(ask: bool, front: u64, person: u64, window: u64, ours: bool, listed: &[u64]) -> bool {
    ask && front != 0 && front == person && front != window && !ours && !listed.contains(&window)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Audit row 28 (r26b): a step in a window the person asked for (the task's list) never asks to take the front;
    /// a window off the list over theirs still does.
    #[test]
    fn a_window_the_person_asked_for_needs_no_front_question() {
        let (theirs, target) = (5, 9);
        assert!(!asks_front(true, theirs, theirs, target, false, &[target]), "the task's own window");
        assert!(asks_front(true, theirs, theirs, target, false, &[]), "not asked for");
        assert!(!asks_front(true, target, theirs, target, false, &[]), "already in front");
        assert!(!asks_front(false, theirs, theirs, target, false, &[]));
    }
}
