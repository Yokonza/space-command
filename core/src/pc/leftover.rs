//! r33o: one check at the end of the parser. An order that closes, ends or deletes runs only when every word was
//! used: a word of the order's own names, a word the parser knows (verbs, polite and filler words, "this", "all",
//! "tab"...), or the reason after it ("its frozen"). "close every tab except youtube", "close discord after I save",
//! "close the one from yesterday" go to the AI with the whole sentence.

use super::lex::{Tok, lex, reason};
use super::names::Names;
use super::near::{Near, nearest, squash};
use super::{Pc, TabTo, What};
use std::collections::HashSet;
use std::sync::OnceLock;

/// Small words an order may hold besides those of `words.txt`.
const MORE: &[&str] = &[
    // r35k: Banglish endings of an order ("bondho korte chai", "close kore de"), read by `lex::after`.
    "korte",
    "chai",
    "hobe",
    "dao",
    "de",
    "dio",
    ",",
    "and",
    "then",
    "also",
    "the",
    "a",
    "an",
    "my",
    "all",
    "every",
    "everything",
    "tab",
    "tabs",
    "called",
    "named",
    "window",
    "windows",
    "app",
    "apps",
    "application",
    "applications",
    "program",
    "programs",
    "browser",
    "browsers",
    "in",
    "on",
    "of",
    "with",
    "using",
    "from",
    "other",
    "open",
    "opened",
    "running",
    "both",
    "that",
    "this",
    "it",
    "them",
    "those",
    "these",
    "now",
    "right",
    "off",
    "down",
    "out",
    "up",
    "its",
    "it's",
    "one",
    "ones",
    "i",
    "have",
    "got",
    "currently",
    "already",
    "just",
    "there",
    "here",
    "me",
    "for",
    "to",
    "number",
    "is",
    "are",
    "task",
    "tasks",
    "process",
    "please",
    "again",
    "too",
    "as",
    "well",
    "website",
    "site",
    "page",
    "web",
];

const BUT: &[&str] = &["except", "but", "besides", "apart", "than", "keep", "leave", "save", "excluding", "without", "not"];

fn known_words() -> &'static HashSet<String> {
    static W: OnceLock<HashSet<String>> = OnceLock::new();
    W.get_or_init(|| {
        let l = lex();
        let phrases = l.verbs.iter().chain(&l.split).chain(&l.after).map(|(p, _)| p);
        let lists = phrases.chain(&l.fill).chain(&l.lead).chain(&l.force).flatten();
        lists.chain(&l.front).chain(&l.plain).cloned().chain(MORE.iter().map(|w| w.to_string())).collect()
    })
}

pub(super) fn closes(p: &Pc) -> bool {
    match p {
        Pc::Close { .. } => true,
        Pc::Tab { to, .. } => {
            matches!(to, TabTo::Close | TabTo::CloseNamed(_) | TabTo::CloseAll | TabTo::CloseOthers | TabTo::CloseAllBut(_))
        }
        _ => false,
    }
}

/// The names the orders are about, squashed.
fn targets(out: &[Pc], n: &Names) -> Vec<String> {
    let what = |w: &What| -> Vec<String> {
        match w {
            What::App(a) => vec![a.clone()],
            What::Site(_) => n.display(w).into_iter().collect(),
            What::Everything { but } => but.clone(),
            _ => vec![],
        }
    };
    out.iter()
        .flat_map(|p| match p {
            Pc::Open { what: w, place } => [what(w), place.browser.iter().chain(&place.profile).cloned().collect()].concat(),
            Pc::Close { what: w, .. } | Pc::Window { what: w, .. } => what(w),
            Pc::Tab { to: TabTo::CloseNamed(s) | TabTo::Named(s) | TabTo::CloseAllBut(s), browser } => {
                [vec![s.clone()], browser.iter().cloned().collect()].concat()
            }
            Pc::Tab { browser, .. } => browser.iter().cloned().collect(),
            Pc::Power(_) | Pc::Field(_) => vec![],
        })
        .map(|s| squash(&s))
        .collect()
}

/// True: `out` closes something and a word of `t` was used by nothing.
pub(super) fn left(t: &[Tok], out: &[Pc], n: &Names) -> bool {
    if !out.iter().any(closes) {
        return false;
    }
    let all: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    // The reason after the order says why, not what: "kill steam its frozen". Only one that starts with "its",
    // "because" or how the thing is: "that is downloading the update" says which.
    const STATE: &[&str] = &[
        "froze", "frozen", "crashed", "stuck", "hanging", "hang", "lagging", "broke", "broken", "died", "loud", "slow",
        "freezing", "busy", "done", "finished", "annoying", "useless",
    ];
    const BE: &[&str] = &["is", "are", "was", "keeps", "has", "just"];
    const WHY: &[&str] = &["its", "it's", "im", "i'm", "because", "cause", "cuz", "coz", "since", "so"];
    // A short reason only: "its frozen", "its been lagging all day"; more words may say which or when.
    let why = |k: usize| {
        let t = &all[k..];
        let state = STATE.contains(&t[0]) || (t.len() > 2 && BE.contains(&t[1]) && STATE.contains(&t[2]));
        reason(&all, k) && !matches!(all[k - 1], "that" | "which" | "who") && (WHY.contains(&t[0]) || state)
    };
    let end = (1..all.len()).find(|&k| why(k)).filter(|k| all.len() - k <= 3).unwrap_or(all.len());
    // "except", "but", "keep" are used only by an order that keeps something.
    let keeps = out.iter().any(|p| match p {
        // r35k: "close all tabs except this one" keeps the tab in front.
        Pc::Tab { to: TabTo::CloseAllBut(_) | TabTo::CloseOthers | TabTo::Shut { keep: true, .. }, .. } => true,
        Pc::Close { what: What::Everything { but }, .. } => !but.is_empty(),
        _ => false,
    });
    let w = &all[..end];
    let names = targets(out, n);
    let near: Vec<(String, ())> = names.iter().flat_map(|t| n.aliases_of(t)).chain(names.clone()).map(|t| (t, ())).collect();
    // A verb typed one letter off ("clos") or two letters swapped ("cloes") was used as that verb.
    let typo = |x: &str| super::lex::typo(x).is_some();
    // r36a: the words of an order for the PC itself were used by it: "close discord and put the pc to sleep".
    let power = out.iter().any(|p| matches!(p, Pc::Power(_)));
    const POWER: &[&str] = &[
        "pc", "computer", "laptop", "system", "machine", "windows", "device", "shut", "shutdown", "down", "turn", "off",
        "restart", "reboot", "sleep", "log", "sign", "out", "put", "to", "mode", "power",
    ];
    let typo = |x: &str| typo(x) || power && POWER.contains(&x);
    let mut used: Vec<bool> = w
        .iter()
        .map(|x| known_words().contains(*x) || x.chars().all(|c| c.is_ascii_digit()) || typo(x) || (keeps && BUT.contains(x)))
        .collect();
    for i in 0..w.len() {
        for k in 1..=3.min(w.len() - i) {
            // The name as said, by another of its names ("chrome"), or heard near it ("disk cord").
            let said = squash(&w[i..i + k].join(" "));
            let hit = names.contains(&said)
                || n.exact(&w[i..i + k]).is_some_and(|(_, d)| names.contains(&squash(&d)))
                || n.cut_short(&w[i..i + k]).is_some_and(|(_, d)| names.contains(&squash(&d)))
                || matches!(nearest(&said, &near), Some(Near::One(_) | Near::Two(..)));
            if hit {
                used[i..i + k].iter_mut().for_each(|u| *u = true);
            }
        }
    }
    used.iter().any(|u| !u)
}
