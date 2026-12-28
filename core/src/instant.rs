//! The orders a person can say, grouped, for "What can I say?": one list for the page and the answer (r33x).
//! Hands (`hands/src/instant.rs`) has a test that every example is understood by the rules, or marked for the AI.

/// One kind of order on the "What can I say?" page.
#[derive(Debug, serde::Deserialize)]
pub struct Group {
    pub kind: String,
    pub orders: Vec<Order>,
}

/// An example, said exactly like this. `edit`: the page puts it in the box first (it names a program you may want
/// to change, or closes something). `ai`: only the AI does it; every other one the rules do at once.
#[derive(Debug, serde::Deserialize)]
pub struct Order {
    pub say: String,
    #[serde(default)]
    pub edit: bool,
    #[serde(default)]
    pub ai: bool,
}

/// r33x: the one list, `say.json`, which the page (`ui/src/shared/say.ts`) reads too.
pub fn groups() -> &'static [Group] {
    static ALL: std::sync::OnceLock<Vec<Group>> = std::sync::OnceLock::new();
    ALL.get_or_init(|| serde_json::from_str(include_str!("say.json")).expect("say.json is checked by its test"))
}

/// The spoken or typed answer to "What can I say?": one short sentence, as the app opens the list beside it.
pub fn help() -> String {
    "Here is the list of what you can say.".into()
}

/// The words that name `keys` as the person's own, for a quick order that is exactly these keys ("print" is Ctrl+P):
/// the person's own order never asks first (r33 rule). Only Hands' fixed table makes these, never the AI.
pub fn asked_for_keys(keys: &str) -> String {
    format!("press {}", keys.replace('+', " "))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::rules::tests::{seen, step};
    use crate::rules::{Asked, Rule, Trust, rule_asked};
    use crate::step::{Action, Kind};

    #[test]
    fn a_quick_order_s_keys_do_not_ask() {
        for keys in ["ctrl+p", "ctrl+w", "ctrl+shift+t", "f5", "f11", "alt+tab", "ctrl+v", "ctrl+s", "win+d"] {
            let (s, w) = (step(Action::Keys(keys.into())), seen(Kind::Document, ""));
            assert_ne!(
                rule_asked(&s, &w, Trust::EachApp, &Asked("print".into())),
                Rule::Free,
                "{keys}: only named keys are free"
            );
            assert_eq!(rule_asked(&s, &w, Trust::EachApp, &Asked(asked_for_keys(keys))), Rule::Free, "{keys}");
        }
    }
}
