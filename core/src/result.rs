//! Honest results (plan: "How sure it is", C1).

use serde::{Deserialize, Serialize};

/// Ordered from weakest to strongest.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Proof {
    Sent,
    /// Windows accepted it and opened it (a link); where it went was not seen.
    Opened,
    ScreenChanged,
    ResultChecked,
    ConfirmedByService,
}

/// How an `Unknown` begins when the step went through once and only its effect was not seen: other steps may go on.
pub const SENT_ONLY: &str = "sent, not proven";

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum StepResult {
    /// The expected result was seen, at this level.
    Seen(Proof),
    /// It certainly did not happen. Trying again is safe.
    DidNotHappen(String),
    /// It was sent, but nobody knows what happened. Never repeat blindly.
    Unknown(String),
    Refused(String),
    Expired,
    Stopped,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Outcome {
    Done,
    PartlyDone,
    Stopped,
    Failed,
    Expired,
    Unknown,
}

/// One finished try: which logical step it was (a retry keeps its number), what it needed, and what it got.
pub struct Finished {
    pub n: u32,
    pub needs: Proof,
    pub result: StepResult,
}

impl Finished {
    fn good(&self) -> bool {
        matches!(&self.result, StepResult::Seen(p) if *p >= self.needs)
    }
}

/// `steps` holds every try. Done only when every logical step 1..=planned has a good try.
pub fn outcome(steps: &[Finished], planned: usize) -> Outcome {
    let good = steps.iter().filter(|s| s.good()).count();
    let all = (1..=planned as u32).all(|n| steps.iter().any(|s| s.n == n && s.good()));
    // Uncertainty wins over everything: a stopped task with an unknown send is "unknown".
    let unsure = |s: &Finished| match &s.result {
        StepResult::Unknown(_) => true,
        StepResult::Seen(_) => !s.good(),
        _ => false,
    };
    if steps.iter().any(unsure) {
        return Outcome::Unknown;
    }
    match steps.last().map(|s| &s.result) {
        Some(StepResult::Stopped) => Outcome::Stopped,
        Some(StepResult::Expired) => Outcome::Expired,
        _ if planned > 0 && all => Outcome::Done,
        _ if good > 0 => Outcome::PartlyDone,
        _ => Outcome::Failed,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn f(needs: Proof, result: StepResult) -> Finished {
        Finished { n: 1, needs, result }
    }
    fn ok() -> Finished {
        f(Proof::ResultChecked, StepResult::Seen(Proof::ResultChecked))
    }
    fn at(n: u32, x: Finished) -> Finished {
        Finished { n, ..x }
    }

    /// SC03: each ending gives a different result.
    #[test]
    fn every_ending_is_different() {
        let no = || StepResult::DidNotHappen("no".into());
        assert_eq!(outcome(&[ok(), at(2, ok())], 2), Outcome::Done);
        assert_eq!(outcome(&[ok(), at(2, f(Proof::Sent, no()))], 2), Outcome::PartlyDone);
        assert_eq!(outcome(&[ok(), at(2, f(Proof::Sent, StepResult::Stopped))], 2), Outcome::Stopped);
        assert_eq!(outcome(&[f(Proof::Sent, no())], 1), Outcome::Failed);
        assert_eq!(outcome(&[f(Proof::Sent, StepResult::Expired)], 1), Outcome::Expired);
        assert_eq!(outcome(&[ok(), f(Proof::Sent, StepResult::Unknown("?".into()))], 2), Outcome::Unknown);
    }

    #[test]
    fn weak_proof_is_never_done() {
        let weak = f(Proof::ResultChecked, StepResult::Seen(Proof::ScreenChanged));
        assert_eq!(outcome(&[weak], 1), Outcome::Unknown);
    }

    #[test]
    fn a_retry_that_works_is_done() {
        let first = f(Proof::ResultChecked, StepResult::DidNotHappen("busy".into()));
        assert_eq!(outcome(&[first, ok()], 1), Outcome::Done);
    }

    #[test]
    fn missing_steps_are_never_done() {
        assert_eq!(outcome(&[ok()], 2), Outcome::PartlyDone);
        // Two good tries of step 1 do not make up for a missing step 2.
        assert_eq!(outcome(&[ok(), ok()], 2), Outcome::PartlyDone);
        // The plan grew to three steps: three good steps are done.
        assert_eq!(outcome(&[ok(), at(2, ok()), at(3, ok())], 3), Outcome::Done);
        assert_eq!(outcome(&[], 0), Outcome::Failed);
    }

    #[test]
    fn stopping_does_not_hide_an_unknown_send() {
        let steps = [f(Proof::ResultChecked, StepResult::Unknown("?".into())), f(Proof::Sent, StepResult::Stopped)];
        assert_eq!(outcome(&steps, 2), Outcome::Unknown);
    }
}
