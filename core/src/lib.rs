//! Space Command rules. No Windows code and no internet code lives here,
//! so every safety decision can be tested on its own.

pub mod approval;
pub mod dictate;
pub mod instant;
pub mod journal;
pub mod near;
pub mod pc;
pub mod protocol;
pub mod result;
pub mod rules;
pub mod session;
pub mod step;
pub mod text;

/// A number for a new id (a task, a card, a saved file): the time in microseconds, and always above the last one given,
/// so two asked for in the same moment differ, also after the app was started again beside a running Hands.
pub fn new_id() -> u64 {
    use std::sync::atomic::{AtomicU64, Ordering::Relaxed};
    static LAST: AtomicU64 = AtomicU64::new(0);
    let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_micros() as u64);
    let last = LAST.try_update(Relaxed, Relaxed, |last| Some(now.max(last + 1))).unwrap_or_default();
    now.max(last + 1)
}
