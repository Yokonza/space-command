//! r33q: the PC itself, on the person's own plain order. Shutdown and restart wait 10 s, sleep and sign out 5 s, all
//! of them here: with a `/t` over 0 `shutdown.exe` adds `/f` by itself, and unsaved work is gone without a question.
//! "stop", "cancel", "wait", Escape twice and the stop key all call `cancel`.

use sc_core::pc::{PcDone, Power};
use std::sync::Mutex;
use std::time::Duration;

/// A command of `shutdown.exe`, or `["sleep"]`; true when it ran. Tests give their own.
pub type Run = fn(&[&str]) -> bool;

/// What waits now, and its number (a newer order or a cancel makes an older timer do nothing).
static WAITING: Mutex<(Option<Power>, u64)> = Mutex::new((None, 0));

fn real(args: &[&str]) -> bool {
    match args {
        ["sleep"] => (unsafe { windows::Win32::System::Power::SetSuspendState(0, 0, 0) }) != 0,
        a => std::process::Command::new(crate::win_exe("System32\\shutdown.exe")).args(a).status().is_ok_and(|s| s.success()),
    }
}

pub fn order(p: Power) -> PcDone {
    let wait = if matches!(p, Power::Shutdown | Power::Restart) { 10 } else { 5 };
    order_with(p, real, Duration::from_secs(wait))
}

pub fn order_with(p: Power, run: Run, later: Duration) -> PcDone {
    let done = |said: &str| PcDone { done: true, said: said.into(), near: vec![] };
    let not = |said: &str| PcDone { done: false, said: said.into(), near: vec![] };
    if p == Power::Cancel {
        return if cancel() { done("Stopped. The PC stays on.") } else { not("Nothing was waiting to turn off.") };
    }
    cancel();
    let n = {
        let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        w.1 += 1;
        *w = (Some(p), w.1);
        w.1
    };
    let (args, said): (&[&str], &str) = match p {
        Power::Shutdown => (&["/s", "/t", "0"], "Shutting down in 10 seconds. Say stop to cancel."),
        Power::Restart => (&["/r", "/t", "0"], "Restarting in 10 seconds. Say stop to cancel."),
        Power::Sleep => (&["sleep"], "Going to sleep in 5 seconds. Say stop to cancel."),
        Power::Logout => (&["/l"], "Signing out in 5 seconds. Say stop to cancel."),
        Power::Cancel => unreachable!(),
    };
    let args: Vec<String> = args.iter().map(|a| a.to_string()).collect();
    std::thread::spawn(move || {
        std::thread::sleep(later);
        let mut w = WAITING.lock().unwrap_or_else(|e| e.into_inner());
        if w.0 == Some(p) && w.1 == n {
            w.0 = None;
            drop(w);
            run(&args.iter().map(String::as_str).collect::<Vec<_>>());
        }
    });
    done(said)
}

/// Stops what waits; true when something did.
pub fn cancel() -> bool {
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).0.take().is_some()
}

/// Held by each test that makes or cancels the waiting order: there is one for the whole program.
#[cfg(test)]
pub(crate) static ALONE: Mutex<()> = Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    static SEEN: Mutex<Vec<String>> = Mutex::new(vec![]);
    fn seam(a: &[&str]) -> bool {
        SEEN.lock().unwrap().push(a.join(" "));
        true
    }
    fn seen() -> Vec<String> {
        std::mem::take(&mut *SEEN.lock().unwrap())
    }

    #[test]
    fn power_waits_says_so_and_stops_on_cancel() {
        let _alone = ALONE.lock().unwrap_or_else(|e| e.into_inner());
        let short = Duration::from_millis(200);
        let d = order_with(Power::Shutdown, seam, short);
        assert_eq!(d.said, "Shutting down in 10 seconds. Say stop to cancel.");
        assert!(order_with(Power::Cancel, seam, short).done);
        assert!(!order_with(Power::Cancel, seam, short).done, "nothing waits now");
        std::thread::sleep(short * 2);
        assert!(seen().is_empty(), "cancelled in time, nothing runs");
        // With any time over 0 Windows adds /f by itself (`shutdown /?`), and unsaved work is gone without a question.
        for (p, args) in [(Power::Shutdown, "/s /t 0"), (Power::Restart, "/r /t 0")] {
            order_with(p, seam, short);
            assert!(seen().is_empty(), "it waits here, not in Windows");
            std::thread::sleep(short * 3);
            assert_eq!(seen(), [args]);
        }
        // Sleep waits here: cancelled in time, nothing runs; not cancelled, it runs once.
        order_with(Power::Sleep, seam, short);
        assert!(cancel());
        std::thread::sleep(short * 2);
        assert!(seen().is_empty());
        let d = order_with(Power::Logout, seam, short);
        assert!(d.said.starts_with("Signing out in 5 seconds"));
        std::thread::sleep(short * 3);
        assert_eq!(seen(), ["/l"]);
    }
}
