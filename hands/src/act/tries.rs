//! How often a task tries without getting on.

use super::{NOT_KNOWN, NOT_OPEN};
use crate::reader::Where;
use sc_core::result::StepResult;
use sc_core::session::Limits;
use sc_core::step::{Action, Step};
use std::time::{Duration, Instant};

/// A chat that is late is looked for again by the planner, half a second apart, this often (its `OPENS`): one try together.
pub const LOOKS: u32 = 8;
/// A look that comes later than this is a try of its own.
const NEXT: Duration = Duration::from_secs(3);

/// The task's limits, where all looks of one wait for a late chat are one try.
pub struct Tries {
    limits: Limits,
    late: Option<Late>,
}

/// The text that was not written, as its chat was not there yet.
struct Late {
    n: u32,
    place: Where,
    action: Action,
    looks: u32,
    at: Instant,
}

impl Tries {
    pub fn new(max_steps: u32) -> Self {
        Self { limits: Limits::new(max_steps), late: None }
    }

    /// Before each step. Err: the task has no try left.
    pub fn start(&mut self, n: u32, place: &Where, step: &Step) -> Result<(), &'static str> {
        self.late = self.late.take().filter(|l| {
            l.looks < LOOKS && l.at.elapsed() < NEXT && l.n == n && l.action == step.action && same_control(&l.place, place)
        });
        if self.late.is_none() {
            self.limits.start_step()?;
        }
        Ok(())
    }

    /// What came of the step that was started.
    pub fn ended(&mut self, n: u32, place: &Where, step: &Step, result: &StepResult) {
        let made = matches!(result, StepResult::Seen(_));
        let was = self.late.take();
        // Its first look was counted already.
        if made || was.is_none() {
            self.limits.progress(made);
        }
        if matches!(result, StepResult::DidNotHappen(why) if [NOT_OPEN, NOT_KNOWN].contains(&why.as_str())) {
            let looks = was.map_or(0, |l| l.looks + 1);
            self.late = Some(Late { n, place: place.clone(), action: step.action.clone(), looks, at: Instant::now() });
        }
    }
}

/// The same box, though the page around it was read anew.
fn same_control(a: &Where, b: &Where) -> bool {
    match (a, b) {
        (Where::Control(a), Where::Control(b)) => (a.kind, &a.name, &a.automation_id) == (b.kind, &b.name, &b.automation_id),
        _ => a == b,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::reader::Place;
    use sc_core::result::Proof;
    use sc_core::step::{Expect, Kind};

    /// Sends the text until it is written or no try is left; gives how often it was looked for.
    fn sends(t: &mut Tries, most: u32, answer: impl Fn(u32) -> StepResult) -> u32 {
        let at = Where::Control(Place::named(Kind::Edit, "Message"));
        let step = Step { action: Action::SetText("hello".into()), expect: Expect::Nothing };
        for i in 0..most {
            if t.start(2, &at, &step).is_err() {
                return i;
            }
            t.ended(2, &at, &step, &answer(i));
        }
        most
    }
    fn not(why: &str) -> StepResult {
        StepResult::DidNotHappen(why.into())
    }

    #[test]
    fn the_looks_of_one_wait_are_one_try() {
        for why in [NOT_OPEN, NOT_KNOWN] {
            // A wait that ends well at its last look leaves every try.
            let mut t = Tries::new(50);
            let done = |i| if i == LOOKS { StepResult::Seen(Proof::ResultChecked) } else { not(why) };
            assert_eq!(sends(&mut t, LOOKS + 1, done), LOOKS + 1);
            assert_eq!(sends(&mut t, 99, |_| not("greyed out")), 3, "{why}");
            // Asked for again and again it is over after three waits.
            assert_eq!(sends(&mut Tries::new(50), 99, |_| not(why)), 3 * (LOOKS + 1), "{why}");
        }
        // Nothing else is a wait, nor is the same text once something else was tried.
        assert_eq!(sends(&mut Tries::new(50), 99, |_| not("greyed out")), 3);
        let mut t = Tries::new(50);
        let (row, press) =
            (Where::Control(Place::named(Kind::Link, "Mia")), Step { action: Action::Press, expect: Expect::Nothing });
        assert_eq!(sends(&mut t, 1, |_| not(NOT_OPEN)), 1);
        t.start(2, &row, &press).unwrap();
        t.ended(2, &row, &press, &not("greyed out"));
        assert_eq!(sends(&mut t, 1, |_| not(NOT_OPEN)), 1);
        assert!(t.start(2, &row, &press).is_err(), "text, press and text again are three tries");
    }
}
