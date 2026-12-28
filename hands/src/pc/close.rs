//! Closing as the window's own X does, checked; nothing the person could lose is ever ended (r33i).
//! A window that stays (it asks to save) stays. A program whose windows are destroyed is closing: never ended, watched
//! after. Only a program that kept its window hidden (the tray) is asked as Windows asks at sign-out, then ended.
//! `force` ends its processes at once. Ending never reaches another program it started.

use super::sys::{created, exe_of, pid_of, processes, shows, top, windows_of};
use super::who::{self, Target};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::System::Threading::{OpenProcess, PROCESS_TERMINATE, TerminateProcess};
use windows::Win32::UI::WindowsAndMessaging::*;

/// How it went for one program.
#[derive(Debug, PartialEq)]
pub enum Closed {
    Done,
    /// Its windows are gone and it is ending by itself: never ended, watched after.
    Ending(Vec<u32>),
    /// It only hid in the tray; asked to end, then ended.
    FromTray,
    /// A window is still open: it asks to save, or refused.
    Stays,
    /// Windows did not let us send it a close (it runs as administrator).
    Denied,
    NotRunning,
}

pub fn close(t: &Target, force: bool) -> Closed {
    // A test build reaches only its own processes (`own.rs`); in a release this keeps all.
    let mine = |p: &u32| super::own::allowed(*p);
    match t {
        Target::Program(pids) => program(&pids.iter().copied().filter(mine).collect::<Vec<_>>(), force),
        Target::Windows(ws) => by_window(&ws.iter().copied().filter(|&w| mine(&pid_of(w))).collect::<Vec<_>>(), force),
    }
}

/// False: Windows did not let it through (the window runs as administrator).
fn post_close(w: u64) -> bool {
    unsafe { PostMessageW(Some(HWND(w as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0)) }.is_ok()
}

fn wait(limit: Duration, mut done: impl FnMut() -> bool) -> bool {
    let until = Instant::now() + limit;
    loop {
        if done() {
            return true;
        }
        if Instant::now() >= until {
            return false;
        }
        std::thread::sleep(Duration::from_millis(15));
    }
}

fn alive(pids: &[u32]) -> bool {
    processes().iter().any(|(p, ..)| pids.contains(p))
}

fn showing(pids: &[u32]) -> bool {
    windows_of(pids).into_iter().any(shows)
}

fn program(pids: &[u32], force: bool) -> Closed {
    if pids.is_empty() || !alive(pids) {
        return Closed::NotRunning;
    }
    if force {
        end_tree(pids);
        return if wait(Duration::from_millis(1500), || !alive(pids)) { Closed::Done } else { Closed::Denied };
    }
    let sent: Vec<u64> = windows_of(pids).into_iter().filter(|&w| shows(w) && top(w)).collect();
    if !sent.is_empty() && sent.iter().filter(|&&w| post_close(w)).count() == 0 {
        return Closed::Denied;
    }
    if !sent.is_empty() {
        wait(Duration::from_millis(1500), || !alive(pids) || !showing(pids));
        if showing(pids) {
            return Closed::Stays;
        }
        // A program that destroyed its windows is ending: a moment to finish, else it is watched, never ended. Windows
        // hides a window first while it destroys it, so "hidden" is only the tray when it lasts.
        let destroyed = || sent.iter().all(|&w| !unsafe { IsWindow(Some(HWND(w as *mut _))) }.as_bool());
        if wait(Duration::from_millis(300), || destroyed() || !alive(pids)) && alive(pids) {
            return match wait(Duration::from_millis(300), || !alive(pids)) {
                true => Closed::Done,
                false => Closed::Ending(pids.to_vec()),
            };
        }
        if !alive(pids) {
            return Closed::Done;
        }
    }
    tray(pids)
}

/// In the tray: asked as Windows asks at sign-out, given 2 s, and ended only when it shows nothing that asks.
/// A program that answers no (work in progress) is told the session goes on, and stays.
fn tray(pids: &[u32]) -> Closed {
    let all = windows_of(pids);
    let (flags, lp) = (SMTO_ABORTIFHUNG | SMTO_NORMAL, LPARAM(ENDSESSION_CLOSEAPP as isize));
    let send = |msg: u32, yes: usize| {
        std::thread::scope(|s| {
            let runs: Vec<_> = all
                .iter()
                .map(|&w| {
                    s.spawn(move || {
                        let mut r = 1;
                        let h = HWND(w as *mut _);
                        let sent = unsafe { SendMessageTimeoutW(h, msg, WPARAM(yes), lp, flags, 1000, Some(&mut r)) };
                        // A window that went in between has nothing to ask.
                        let gone = || !unsafe { IsWindow(Some(h)) }.as_bool();
                        if sent.0 != 0 { Some(r == 0) } else { gone().then_some(false) }
                    })
                })
                .collect();
            let answers: Vec<_> = runs.into_iter().map(|r| r.join().unwrap_or(None)).collect();
            tray_may_end(&answers)
        })
    };
    if !send(WM_QUERYENDSESSION, 0) {
        send(WM_ENDSESSION, 0);
        return if wait(Duration::from_secs(2), || !alive(pids)) { Closed::Done } else { Closed::Stays };
    }
    send(WM_ENDSESSION, 1);
    if wait(Duration::from_secs(2), || !alive(pids)) {
        return Closed::Done;
    }
    if showing(pids) {
        return Closed::Stays;
    }
    end_tree(pids);
    match wait(Duration::from_millis(1500), || !alive(pids)) {
        true => Closed::FromTray,
        false => Closed::Stays,
    }
}

/// `Some(false)` agreed, `Some(true)` refused, and `None` did not answer.
fn tray_may_end(answers: &[Option<bool>]) -> bool {
    answers.iter().all(|a| *a == Some(false))
}

/// An app inside a host: its windows closed one by one; the host is never ended for it. `force` ends the app's own
/// process only where it has one (a Store app's process inside its frame).
fn by_window(ws: &[u64], force: bool) -> Closed {
    if ws.is_empty() {
        return Closed::NotRunning;
    }
    let real: Vec<u32> = ws.iter().filter_map(|&w| store_process(w)).collect();
    let posted = ws.iter().filter(|&&w| post_close(w)).count() > 0;
    let gone = || ws.iter().all(|&w| !shows(w));
    if wait(Duration::from_millis(1500), gone) {
        return Closed::Done;
    }
    if force && !real.is_empty() {
        end_tree(&real);
        if wait(Duration::from_millis(1500), gone) {
            return Closed::Done;
        }
    }
    if posted { Closed::Stays } else { Closed::Denied }
}

/// A Store app's own process: its frame (ApplicationFrameHost) holds a window of it as a child.
fn store_process(frame: u64) -> Option<u32> {
    let host = pid_of(frame);
    if !exe_of(host).is_some_and(|e| e.ends_with("applicationframehost.exe")) {
        return None;
    }
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> windows::core::BOOL {
        let found = unsafe { &mut *(l.0 as *mut (u32, u32)) };
        let mut p = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
        if p != found.0 {
            found.1 = p;
        }
        (found.1 == 0).into()
    }
    let mut found = (host, 0u32);
    let _ = unsafe { EnumChildWindows(Some(HWND(frame as *mut _)), Some(each), LPARAM(&mut found as *mut _ as isize)) };
    (found.1 != 0).then_some(found.1)
}

/// These processes and what belongs to them: processes of the same program, and helpers without a window of their
/// own, started after their parent. Another program it started (a browser, a game) is never ended.
pub fn end_tree(pids: &[u32]) {
    let all = processes();
    let exes: Vec<_> = pids.iter().filter_map(|&p| exe_of(p)).collect();
    let homes: Vec<_> = exes.iter().filter_map(|e| who::home(e)).collect();
    let files: Vec<_> = exes.iter().filter_map(|e| e.file_name().map(|f| f.to_os_string())).collect();
    let with_window: std::collections::HashSet<u32> =
        windows_of(&all.iter().map(|(p, ..)| *p).collect::<Vec<_>>()).into_iter().map(pid_of).collect();
    let mut set: Vec<u32> = pids.to_vec();
    let mut i = 0;
    while i < set.len() {
        let (parent, born) = (set[i], created(set[i]));
        let kids: Vec<u32> = all.iter().filter(|(c, p, _)| *p == parent && !set.contains(c)).map(|(c, ..)| *c).collect();
        for c in kids {
            let after = matches!((born, created(c)), (Some(b), Some(k)) if k >= b);
            let same = exe_of(c).is_some_and(|e| {
                e.file_name().is_some_and(|f| files.iter().any(|x| x == f)) && homes.iter().any(|h| who::same_program(h, &e))
            });
            if after && (same || !with_window.contains(&c)) {
                set.push(c);
            }
        }
        i += 1;
    }
    for p in set.into_iter().filter(|&p| super::own::allowed(p)) {
        if let Ok(h) = unsafe { OpenProcess(PROCESS_TERMINATE, false, p) } {
            let _ = unsafe { TerminateProcess(h, 1) };
            let _ = unsafe { CloseHandle(h) };
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_tray_program_that_does_not_answer_is_never_ended() {
        assert!(super::tray_may_end(&[]));
        assert!(super::tray_may_end(&[Some(false), Some(false)]));
        assert!(!super::tray_may_end(&[Some(false), Some(true)]), "one refused");
        assert!(!super::tray_may_end(&[Some(false), None]), "one timed out");
    }
}
