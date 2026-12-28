//! r33q: the seam of a test build (feature `own-only`, never in a release). Every window list, close and end of
//! the PC orders reaches only processes the test started (the pids in the file `SC_OWN_PIDS` names), what they
//! started, and what Hands itself started. Nothing set: nothing reached.

#[cfg(not(feature = "own-only"))]
pub fn allowed(_: u32) -> bool {
    true
}

#[cfg(feature = "own-only")]
pub fn allowed(pid: u32) -> bool {
    use std::sync::Mutex;
    use std::time::{Duration, Instant};
    static SET: Mutex<Option<(Instant, Vec<u32>)>> = Mutex::new(None);
    let mut s = SET.lock().unwrap_or_else(|e| e.into_inner());
    if !s.as_ref().is_some_and(|(t, _)| t.elapsed() < Duration::from_millis(300)) {
        *s = Some((Instant::now(), ours()));
    }
    s.as_ref().is_some_and(|(_, set)| set.contains(&pid))
}

/// The listed pids, Hands, and every process born after its parent below them.
#[cfg(feature = "own-only")]
fn ours() -> Vec<u32> {
    use super::sys::{created, processes};
    let file = std::env::var_os("SC_OWN_PIDS").and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mut set: Vec<u32> = file.lines().filter_map(|l| l.trim().parse().ok()).collect();
    set.push(std::process::id());
    super::sys::tree(&set, &processes(), created)
}

#[cfg(all(test, feature = "own-only"))]
mod tests {
    /// Run with `cargo test -p sc-hands --features own-only own`: our child is reached, our parent never.
    #[test]
    fn only_what_we_started() {
        let mut child = std::process::Command::new("cmd").args(["/c", "ping -n 3 127.0.0.1 >nul"]).spawn().unwrap();
        let parent = super::super::sys::processes().iter().find(|p| p.0 == std::process::id()).map(|p| p.1).unwrap();
        assert!(super::allowed(child.id()));
        assert!(!super::allowed(parent));
        let _ = child.kill();
    }
}
