//! Stop number (C7) and limits (A7).

use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::SeqCst};

/// Shared by every thread in Hands. Stopping only touches two numbers,
/// so it cannot be blocked by a frozen app or a slow AI.
#[derive(Default)]
pub struct Control {
    number: AtomicU64,
    halted: AtomicBool,
}

/// Proof that work began before any later stop.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Ticket(u64);

impl Control {
    /// None while stopped. Only `resume` starts work again.
    pub fn ticket(&self) -> Option<Ticket> {
        let number = self.number.load(SeqCst);
        (!self.halted.load(SeqCst)).then_some(Ticket(number))
    }
    pub fn stop(&self) {
        self.halted.store(true, SeqCst);
        self.number.fetch_add(1, SeqCst);
    }
    /// Called only when the person presses continue. Old tickets stay dead.
    pub fn resume(&self) {
        self.halted.store(false, SeqCst);
    }
    /// Changes with every stop. A task remembers it, so a stop ends every open task.
    pub fn generation(&self) -> u64 {
        self.number.load(SeqCst)
    }
    pub fn allows(&self, t: Ticket) -> bool {
        !self.halted.load(SeqCst) && self.number.load(SeqCst) == t.0
    }
}

pub const TRIES_WITHOUT_PROGRESS: u32 = 3;

pub struct Limits {
    steps_left: u32,
    failures: u32,
}

impl Limits {
    pub fn new(max_steps: u32) -> Self {
        Self { steps_left: max_steps, failures: 0 }
    }
    /// Call before each step.
    pub fn start_step(&mut self) -> Result<(), &'static str> {
        if self.failures >= TRIES_WITHOUT_PROGRESS {
            return Err("three tries without progress");
        }
        if self.steps_left == 0 {
            return Err("step limit reached");
        }
        self.steps_left -= 1;
        Ok(())
    }
    pub fn progress(&mut self, made: bool) {
        self.failures = if made { 0 } else { self.failures + 1 };
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_actions_are_refused_even_after_resume() {
        let c = Control::default();
        let old = c.ticket().unwrap();
        assert!(c.allows(old));
        c.stop();
        assert!(!c.allows(old));
        assert!(c.ticket().is_none(), "stays stopped");
        c.resume();
        assert!(!c.allows(old), "old work must stay dead");
        assert!(c.allows(c.ticket().unwrap()));
    }

    #[test]
    fn three_failures_end_it_but_progress_resets() {
        let mut l = Limits::new(100);
        for made in [false, false, true, false, false, false] {
            assert!(l.start_step().is_ok());
            l.progress(made);
        }
        assert!(l.start_step().is_err());
    }

    #[test]
    fn step_limit() {
        let mut l = Limits::new(1);
        assert!(l.start_step().is_ok());
        assert!(l.start_step().is_err());
    }
}
