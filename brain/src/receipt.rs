//! The receipt's list (Codex 10/10, #1): each effect asked for, what was seen, and whether it was checked.
//! Built only from what the effects ledger already knows; it never changes the task's one outcome.

use crate::effects::{Did, Effect, calls, ledger, step_said};
use sc_core::protocol::{Act, Item};
use sc_core::result::Proof;
use sc_core::step::Action;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    Checked,
    NotChecked,
    Failed,
    NotDone,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Check {
    /// What was asked, in plain words: "Press Send".
    pub effect: String,
    /// What was seen: "the result was seen", "no step did this".
    pub seen: String,
    pub status: Status,
}

fn seen(p: Proof) -> &'static str {
    match p {
        Proof::Sent => "sent, the result was not seen",
        Proof::Opened => "opened, where it went was not seen",
        Proof::ScreenChanged => "the window changed",
        Proof::ResultChecked => "the result was seen",
        Proof::ConfirmedByService => "the service confirmed it",
    }
}

/// The last step Hands answered for that was aimed at this effect and that no effect's proof took.
fn step(e: &Effect, did: &[Did], used: &[usize]) -> Option<usize> {
    (0..did.len()).rev().filter(|i| !used.contains(i)).find(|&i| {
        let d = &did[i];
        match e {
            Effect::Write { field: Some(n), .. } | Effect::Choose { field: Some(n), .. } => calls(&d.on, n),
            Effect::Choose { option: n, .. } | Effect::Switch { name: n, .. } | Effect::Press { name: n } => calls(&d.on, n),
            Effect::Result { verb } => calls(&d.on, verb),
            Effect::Rename { .. } => matches!(d.action, Act::Do(Action::Rename { .. })),
            Effect::Append { .. } => matches!(d.action, Act::Do(Action::Append(_))),
            Effect::File(_) => matches!(d.action, Act::Do(Action::File(_))),
            Effect::Write { field: None, .. } => {
                matches!(d.action, Act::Do(Action::SetText(_) | Action::Type(_)) | Act::Type(_))
            }
        }
    })
}

/// One journal step as a receipt cites it: "step 2 (pressed Save): the result was seen". `private`: "step 2: the
/// result was seen", no control's name (review 9b, #5).
fn cite(did: &[Did], i: usize, private: bool) -> String {
    match private {
        true => format!("step {}: {}", i + 1, seen(did[i].proof)),
        false => format!("step {} ({}): {}", i + 1, step_said(&did[i]), seen(did[i].proof)),
    }
}

fn cap(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().chain(c).collect()).unwrap_or_default()
}

/// One line per effect asked for, then one per part of the request no effect stands for (`unparsed`). Each row comes
/// from the proof the ledger took for it and cites those steps and screen items (review 9, #15).
/// `screen` None: the window could not be read at the end, so nothing is checked. `failed`: the task failed.
/// `private`: no row holds the text asked for, nor what a box on the screen is called.
#[allow(clippy::too_many_arguments)]
pub fn checks(
    effects: &[Effect],
    order: &[i32],
    unparsed: &[String],
    before: &[Item],
    did: &[Did],
    screen: Option<&[Item]>,
    failed: bool,
    private: bool,
) -> Vec<Check> {
    let proofs = screen.map(|s| ledger(effects, order, before, did, s));
    let used: Vec<usize> = proofs.iter().flatten().flatten().flat_map(|p| p.0.clone()).collect();
    let mut v: Vec<Check> = effects
        .iter()
        .enumerate()
        .map(|(k, e)| {
            let (status, seen) = match (&proofs, screen) {
                (Some(p), Some(sc)) => match &p[k] {
                    Some((ds, is)) => {
                        let mut v: Vec<String> = ds.iter().map(|&i| cite(did, i, private)).collect();
                        v.extend(
                            is.iter().filter(|_| !private).map(|&j| format!("{} seen on the screen at the end", sc[j].name)),
                        );
                        let v = if v.is_empty() { "seen on the screen at the end".to_string() } else { v.join("; ") };
                        (Status::Checked, v)
                    }
                    None if failed => (Status::Failed, "the task failed before this was seen".to_string()),
                    None => match step(e, did, &used) {
                        Some(i) => (Status::NotChecked, cite(did, i, private)),
                        None => (Status::NotDone, "no step did this".to_string()),
                    },
                },
                _ => (Status::NotChecked, "could not read the window at the end".to_string()),
            };
            Check { effect: cap(&e.todo(private)), seen, status }
        })
        .collect();
    v.extend(unparsed.iter().map(|u| Check {
        effect: if private { "A part of your request".into() } else { cap(u) },
        seen: "nothing could check this part".into(),
        status: Status::NotChecked,
    }));
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_core::step::Kind;

    fn item(name: &str, value: &str) -> Item {
        let (kind, name, value) = (Kind::Edit, name.into(), Some(value.into()));
        Item { n: 1, kind, name, value, area: [0, 0, 10, 10], enabled: true, on: None, password: false }
    }

    #[test]
    fn mixed_ledger() {
        let effects = vec![
            Effect::Write { field: Some("Title".into()), text: "Call Sam".into() },
            Effect::Press { name: "Bold".into() },
            Effect::Press { name: "Send".into() },
            Effect::Switch { name: "Wrap lines".into(), on: true },
        ];
        let did = vec![
            Did { action: Act::Do(Action::SetText("Call Sam".into())), on: "Title".into(), proof: Proof::ResultChecked },
            Did { action: Act::Do(Action::Press), on: "Bold".into(), proof: Proof::Sent },
            Did { action: Act::Do(Action::SetSwitch(true)), on: "Wrap lines".into(), proof: Proof::Sent },
        ];
        let screen = vec![item("Title", "Call Sam")];
        let c = checks(&effects, &[], &["and tidy up".into()], &[], &did, Some(&screen), false, false);
        let s: Vec<Status> = c.iter().map(|c| c.status).collect();
        assert_eq!(s, [Status::Checked, Status::Checked, Status::NotDone, Status::NotChecked, Status::NotChecked]);
        assert_eq!(c[0].effect, "Write \"Call Sam\" in Title");
        assert_eq!(c[0].seen, "Title seen on the screen at the end");
        assert_eq!(c[1].seen, "step 2 (pressed Bold): sent, the result was not seen");
        assert_eq!(c[2].seen, "no step did this");
        assert_eq!(c[3].seen, "step 3 (turned on Wrap lines): sent, the result was not seen");
        assert_eq!(c[4].effect, "And tidy up");
        // A failed task: what has no proof failed. The window unread: nothing is checked.
        assert_eq!(checks(&effects, &[], &[], &[], &did, Some(&screen), true, false)[2].status, Status::Failed);
        assert!(checks(&effects, &[], &[], &[], &did, None, false, false).iter().all(|c| c.status == Status::NotChecked));
    }

    /// Review 9, #15: one press for two asked is one checked row and one not done; each row cites its evidence.
    #[test]
    fn each_row_cites_the_evidence_it_used() {
        let two = vec![Effect::Press { name: "Save".into() }, Effect::Press { name: "Save".into() }];
        let did = vec![Did { action: Act::Do(Action::Press), on: "Save".into(), proof: Proof::ResultChecked }];
        let c = checks(&two, &[], &[], &[], &did, Some(&[]), false, false);
        assert_eq!((c[0].status, c[0].seen.as_str()), (Status::Checked, "step 1 (pressed Save): the result was seen"));
        assert_eq!((c[1].status, c[1].seen.as_str()), (Status::NotDone, "no step did this"));
        let title = vec![Effect::Write { field: Some("Title".into()), text: "Call Sam".into() }];
        let c = checks(&title, &[], &[], &[], &[], Some(&[item("Title", "Call Sam")]), false, false);
        assert_eq!(c[0].seen, "Title seen on the screen at the end");
    }

    /// Review 9, receipt privacy: a private task's rows never hold the text asked for.
    #[test]
    fn a_private_receipt_holds_no_asked_text() {
        let e = vec![
            Effect::Write { field: Some("Password".into()), text: "hunter2".into() },
            Effect::Append { text: "hunter2".into() },
        ];
        for c in checks(&e, &[], &[], &[], &[], Some(&[]), false, true) {
            assert!(!c.effect.contains("hunter2"), "{}", c.effect);
        }
        assert!(checks(&e, &[], &[], &[], &[], Some(&[]), false, false)[0].effect.contains("hunter2"));
    }

    /// Review 9b, #5: a private receipt names no control, option or file; only kinds and step numbers.
    #[test]
    fn a_private_receipt_names_no_control() {
        let e = vec![
            Effect::Press { name: "Reply to Sam".into() },
            Effect::Choose { field: Some("To".into()), option: "Sam Lee".into() },
            Effect::Rename { from: "salary.txt".into(), to: "old.txt".into() },
            Effect::Switch { name: "Sam's flag".into(), on: true },
        ];
        let did = vec![Did { action: Act::Do(Action::Press), on: "Reply to Sam".into(), proof: Proof::Sent }];
        let c = checks(&e, &[], &[], &[], &did, Some(&[]), false, true);
        for c in &c {
            for w in ["Sam", "salary", "old.txt"] {
                assert!(!c.effect.contains(w) && !c.seen.contains(w), "{c:?}");
            }
        }
        assert_eq!(c[0].seen, "step 1: sent, the result was not seen");
    }
}
