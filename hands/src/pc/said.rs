//! The one short sentence each order answers with.

use sc_core::pc::PcDone;

pub fn done(said: String) -> PcDone {
    PcDone { done: true, said, near: vec![] }
}

pub fn not(said: String) -> PcDone {
    PcDone { done: false, said, near: vec![] }
}

pub fn not_found(what: &str, near: Vec<String>) -> PcDone {
    let said = match near.as_slice() {
        [] => format!("I found no {what} on this PC."),
        [one] => format!("I found no {what}. Did you mean {one}?"),
        _ => format!("Which one: {}?", near.join(", ")),
    };
    PcDone { done: false, said, near }
}
