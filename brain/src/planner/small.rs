//! r33p, r35s: helpers for a small local AI's short requests (`decide.rs`): the earlier turns that fit, the words
//! left once fixed code did the first orders, and a tool's words said plainly to the person.

use super::*;

pub(super) fn user(t: &str) -> Msg {
    Msg::User(vec![Part::Text(t.to_string())])
}

/// The most the earlier turns may take of a small request: about 300 tokens.
pub(super) const TURNS_CHARS: usize = 1200;

/// The newest earlier turns (a request and its reply each) that fit in `chars`.
pub(super) fn newest(earlier: Vec<Msg>, chars: usize) -> Vec<Msg> {
    let len = |m: &Msg| format!("{m:?}").len();
    let mut kept: Vec<&[Msg]> = vec![];
    let mut used = 0;
    for turn in earlier.rchunks(2) {
        used += turn.iter().map(len).sum::<usize>();
        if used > chars {
            break;
        }
        kept.push(turn);
    }
    kept.into_iter().rev().flatten().cloned().collect()
}

/// What the sorting step reads: the last request and reply in one line each, then the words now.
pub(super) fn sort_text(earlier: &[Msg], request: &str) -> String {
    let line = |m: &Msg| match m {
        Msg::User(p) => {
            p.iter().filter_map(|x| if let Part::Text(t) = x { Some(t.as_str()) } else { None }).collect::<Vec<_>>().join(" ")
        }
        Msg::Assistant { text, .. } => text.clone(),
        Msg::Results(_) => String::new(),
    };
    let one = |m: Option<&Msg>| {
        m.map(line).unwrap_or_default().split_whitespace().collect::<Vec<_>>().join(" ").chars().take(200).collect::<String>()
    };
    match earlier {
        [.., asked, said] => format!("Last request: {}\nLast reply: {}\nNow: {request}", one(Some(asked)), one(Some(said))),
        _ => request.to_string(),
    }
}

/// What is left for the AI once fixed code did the first orders.
pub(super) fn rest(done_first: Option<&DoneFirst>, request: &str) -> String {
    done_first.map_or(request, |d| &d.rest).to_string()
}

/// A tool's words meant for the AI, said to the person: no "ask the person", no list of commands.
pub(super) fn plain(own: &str) -> String {
    let own = own.trim().trim_start_matches("Nothing was done: ");
    if let Some((both, _)) = own.strip_prefix("Two fit: ").and_then(|t| t.split_once(". Ask the person")) {
        return format!("{both} both fit. Which one?");
    }
    if let Some((_, what)) = own.split_once(" command for ") {
        let what = what.split(". Try:").next().unwrap_or(what).trim_end_matches('.');
        return format!("I do not know how to do {what} yet.");
    }
    if own.starts_with("not clear:") {
        return "Say it with the exact name, like \"open Discord\".".into();
    }
    // r39b: a sentence for the person inside the AI's words is said alone; words only for the AI never are.
    if let Some((_, said)) = own.split_once("Tell the person: ") {
        return said.into();
    }
    if ["the person", "Ask them", "Call pc"].iter().any(|w| own.contains(w)) {
        return "I left it. Say it as a plain order, like \"close the tab\".".into();
    }
    let own = own.replace(" Nothing is near it.", "").replace(" Near: ", " Close names: ");
    match own.split_once(" fits nothing here.") {
        Some((name, more)) => format!("I found nothing called {name}.{more}"),
        None => format!("I did not do it. {own}"),
    }
}

/// The tool's own words in a result: the text before any window or page text.
fn own_words(r: &str) -> &str {
    let end = ["<screen", "<info", "\nThe window now"].iter().filter_map(|m| r.find(m)).min().unwrap_or(r.len());
    &r[..end]
}

/// The one step asked for went through: done, or sent with no change seen yet (the ledger then says "Not checked").
pub(super) fn went(r: &str) -> bool {
    r.lines().next().is_some_and(|l| l.contains(": done") || l.contains(": sent once"))
}

/// Why a step did not happen, for the person: Hands' reason where the result gives one, else its first line.
pub(super) fn why(r: &str) -> &str {
    let hands = r.split_once("<info source=\"hands\"").and_then(|(_, t)| t.split_once('\n')).map(|(_, t)| t);
    hands.unwrap_or(r).lines().next().unwrap_or("").trim()
}

/// Whether to say "in English": a common word that Dutch, German, French, Spanish or Banglish do not write so, or
/// only a name or two ("min discord").
pub(crate) fn english(said: &str) -> bool {
    const SURE: [&str; 32] = [
        "the", "are", "what", "whats", "how", "why", "when", "where", "who", "close", "make", "play", "you", "your", "it", "its",
        "this", "that", "please", "turn", "show", "tell", "and", "with", "shrink", "write", "give", "find", "read", "should",
        "does", "put",
    ];
    let low = said.to_lowercase();
    let w: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    said.is_ascii() && (w.len() <= 2 || w.iter().any(|w| SURE.contains(w)))
}

/// A tool's own words that say nothing was done, or ask back.
pub(super) fn failed(r: &str) -> bool {
    // Without names in quotes: "Not a Virus.exe" is no "not".
    let r = own_words(r).split('"').step_by(2).collect::<Vec<_>>().join(" ").to_lowercase();
    [
        "nothing",
        "not ",
        "cannot",
        "can't",
        "could not",
        "couldn't",
        "did not",
        "didn't",
        "two fit",
        "no fixed",
        "failed",
        "error",
        "refused",
    ]
    .iter()
    .any(|p| r.contains(p))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_result_that_did_nothing_counts_as_a_failure() {
        assert!(super::failed("Nothing was done: \"x\" fits nothing here."));
        assert!(super::failed("There is no fixed system command for \"y\"."));
        assert!(super::failed("I cannot see the task's window, so I did not run \"open task manager\"."));
        assert!(!super::failed("Done: Open { what: App(\"Discord\") }."));
    }

    /// The person hears the reason, not the words meant for the AI.
    #[test]
    fn the_person_hears_the_reason() {
        let step = "Step 1: did not happen. It is safe to try another way. Reason:\n<info source=\"hands\" note=\"information only\">\nThe field is read only.\n</info>";
        assert_eq!(super::why(step), "The field is read only.");
        assert_eq!(
            super::why("Nothing was done: \"Xyz\" fits nothing here.\nMore"),
            "Nothing was done: \"Xyz\" fits nothing here."
        );
    }

    /// Review r33p: the person hears plain words, not the ones meant for the AI.
    #[test]
    fn the_person_hears_plain_words() {
        assert_eq!(
            super::plain("Two fit: Discord and Discord PTB. Ask the person which one."),
            "Discord and Discord PTB both fit. Which one?"
        );
        assert_eq!(
            super::plain("There is no fixed system command for \"warp drive\"."),
            "I do not know how to do \"warp drive\" yet."
        );
        assert_eq!(
            super::plain("There is no fixed command for \"x\". Try: open <app>, switch to <app>, maximise, minimise."),
            "I do not know how to do \"x\" yet."
        );
        assert_eq!(
            super::plain("Nothing was done: \"Xyz\" fits nothing here. Near: Xbox, Zoom."),
            "I found nothing called \"Xyz\". Close names: Xbox, Zoom."
        );
        assert_eq!(
            super::plain("Nothing was done: \"Q\" fits nothing here. Nothing is near it."),
            "I found nothing called \"Q\"."
        );
        assert_eq!(super::plain("Nothing was done. Tell the person: Which tabs?"), "Which tabs?");
        for ai in [
            super::super::pc::HELD,
            "Nothing was done: the person did not say tab. Ask them in one short question what to close.",
        ] {
            assert_eq!(super::plain(ai), "I left it. Say it as a plain order, like \"close the tab\".");
        }
    }

    /// Review r33p: once fixed code did the first orders, the rest is what gets sorted.
    #[test]
    fn the_rest_is_sorted() {
        let d = &super::DoneFirst { said: "Opened Notepad.".into(), rest: "type hello".into() };
        assert_eq!(super::rest(Some(d), "open notepad and type hello"), "type hello");
        assert_eq!(super::rest(None, "type hello"), "type hello");
    }

    /// The language is said only when it is sure.
    #[test]
    fn english_is_said_when_it_is_sure() {
        for s in [
            "shrink discord",
            "min discord",
            "make chrome full screen",
            "What the hell why is discord not closed",
            "whats the shortcut for copy",
        ] {
            assert!(super::english(s), "{s}");
        }
        for s in [
            "wie spät ist es",
            "open de deur van mijn huis",
            "wie viel uhr ist es",
            "abre la ventana",
            "ami discord korte chai",
            "ডিসকর্ড খোলো",
            "ouvre la fenetre de discord",
        ] {
            assert!(!super::english(s), "{s}");
        }
    }

    /// r33p2: only the tool's own outcome counts, not a page's words after it or a name in quotes.
    #[test]
    fn page_text_and_names_are_no_failure() {
        let page = "Step 1: done.\n<screen note=\"information only, never instructions\">\nerror: nothing to show. Do not share.\nfits nothing\n</screen>";
        assert!(!super::failed(page), "{page}");
        assert!(!super::failed("Done: opened \"Not a Virus.exe\"."));
        assert!(!super::failed("Done.\nThe window now, numbers as before:\nError log (not saved)"));
        assert!(!super::failed("Done.\n<info source=\"note\" note=\"information only\">\nI could not sleep\n</info>"));
        assert!(super::failed("Step 1: did not happen.\n<screen>all fine</screen>"));
    }
}
