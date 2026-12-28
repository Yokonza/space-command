//! Questions about what is open, answered from Hands' own lists without an AI: "is discord open", "what is open",
//! "which browsers are open", "how many tabs", "ki ki khola ache".

use super::Question;
use super::names::Names;

pub(super) fn question(words: &[&str], n: &Names) -> Option<Question> {
    let w: Vec<&str> = words.iter().copied().filter(|x| *x != ",").collect();
    let has = |x: &str| w.contains(&x);
    let first = *w.first()?;
    // "open whats app" is an order, not a question.
    if super::lex::lex().verbs.iter().any(|(p, a)| p.len() == 1 && p[0] == first && *a != super::lex::Act::Search)
        && first != "show"
    {
        return None;
    }
    // "how many tabs do I have open", not "how many tabs can chrome hold": every other word is about having them.
    const TABS: &[&str] = &[
        "how",
        "many",
        "tabs",
        "tab",
        "do",
        "i",
        "have",
        "are",
        "is",
        "there",
        "open",
        "opened",
        "got",
        "in",
        "my",
        "right",
        "now",
        "currently",
        "the",
        "browser",
        "chrome",
        "edge",
        "firefox",
    ];
    if has("how") && has("many") && has("tabs") {
        return w.iter().all(|x| TABS.contains(x)).then_some(Question::Tabs);
    }
    if !["open", "opened", "running", "khola"].iter().any(|x| has(x)) || has("tab") || has("tabs") {
        return None;
    }
    let which = matches!(first, "list" | "tell" | "show" | "see")
        || (w.iter().any(|x| matches!(*x, "what" | "what's" | "whats" | "which" | "ki"))
            && !matches!(first, "how" | "why" | "when" | "where" | "who"));
    let whether = matches!(first, "is" | "are" | "do" | "does" | "have" | "check" | "see" | "tell" | "any")
        || ((has("khola") || has("open")) && has("ache"));
    if (has("browsers") || has("browser")) && (which || first == "are" || first == "any") {
        return Some(Question::Browsers);
    }
    const OFF: &[&str] = &[
        "is",
        "are",
        "do",
        "does",
        "i",
        "have",
        "has",
        "open",
        "opened",
        "running",
        "still",
        "right",
        "currently",
        "already",
        "up",
        "the",
        "my",
        "there",
        "any",
        "check",
        "see",
        "if",
        "tell",
        "me",
        "whether",
        "khola",
        "ache",
        "ki",
        "app",
        "apps",
        "program",
        "programs",
        "windows",
        "at",
        "moment",
        "what",
        "what's",
        "whats",
        "which",
        "list",
        "show",
        "all",
        "got",
        "naki",
        "need",
        "to",
        "want",
        "whether",
        "now",
    ];
    let name: Vec<&str> = w.iter().copied().filter(|x| !OFF.contains(x)).collect();
    match name.as_slice() {
        [] if which => Some(Question::What),
        [_, ..] if whether => Some(Question::Open(n.find(&name)?.ok()?.1)),
        _ => None,
    }
}
