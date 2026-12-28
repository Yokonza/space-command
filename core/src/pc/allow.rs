//! r33h: whether a PC order an AI chose is one the person asked for. The person's own words decide: a target they
//! named (or "it" for the last one, or a near name of one), an open when they asked to open something, and force
//! or "everything" only when they said so. Anything else is the AI going beyond the request.

use super::hear::heard;
use super::lex::{Act, at, lex, said, strip, tokens};
use super::names::Names;
use super::near::squash;
use super::{Heard, Known, Pc, TabTo, What};

/// None: the person asked for this order. Some: what in it they did not ask for, in plain words.
pub fn beyond(text: &str, known: &Known, last: Option<&What>, order: &Pc) -> Option<String> {
    let (mine, todo) = mine(text, known, last);
    if mine.contains(order) {
        return None;
    }
    let n = Names::new(known);
    let t = super::hear::strip_named(said(text), &n);
    let w: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    let whole = |a: &str| {
        let a = a.split_once("://").map_or(a, |x| x.1);
        a.strip_prefix("www.").unwrap_or(a).trim_end_matches('/').to_string()
    };
    let said = |list: &[&str]| w.iter().any(|x| list.contains(x));
    // r33rd: an act of this kind in the words the AI still has to do: "summarize all the comments on this page" holds
    // "all" and "this" but orders no close.
    let todo = strip(tokens(&todo));
    let todo: Vec<&str> = todo.iter().map(|x| x.0.as_str()).collect();
    let ordered = kind(order).is_some_and(|(_, fits)| acts(&todo).iter().any(fits));
    let acts = acts(&w);
    if matches!(order, Pc::Close { force: true, .. }) && !acts.contains(&Act::Kill) && !said(&["force", "forcefully"]) {
        return Some("to force it closed".into());
    }
    let wide = |o: &Pc| {
        matches!(
            o,
            Pc::Close { what: What::Everything { .. } | What::Browsers, .. }
                | Pc::Window { what: What::Everything { .. }, .. }
                | Pc::Tab { to: TabTo::CloseAll | TabTo::CloseOthers, .. }
        )
    };
    let all = said(&["all", "every", "everything", "browsers", "others", "rest"]);
    if wide(order) && !mine.iter().any(wide) && !(ordered && all) {
        return Some("to close everything".into());
    }
    // r33rd: an open is no different: "show me the summary" does not let a page open its link.
    let target = match order {
        Pc::Open { what, .. } | Pc::Close { what, .. } | Pc::Window { what, .. } => what.clone(),
        Pc::Tab { to: TabTo::CloseNamed(s) | TabTo::Named(s), .. } => {
            return (!named(&w, &n, last, s)).then(|| format!("\"{s}\""));
        }
        // The PC itself only on the person's own order.
        Pc::Power(_) => return Some("to turn off or restart the PC".into()),
        Pc::Field(_) => return Some("to write in the box in front".into()),
        // r35a: the person spoke of other tabs: the one in front is never closed instead.
        // r35h: also "this tab stays, close the others"; never "close this tab but keep the rest", which asks for it.
        Pc::Tab { to: TabTo::Close, .. }
            if !this_tab(&w)
                && (said(&["tabs", "some", "few", "except", "but", "keep", "with", "about"])
                    || said(OTHER_TABS)
                    || w.windows(2).any(|p| matches!(p, ["that" | "which", "is"]))) =>
        {
            return Some(
                "to close the tab in front, as they spoke of other tabs. Call pc with do \"close tab\" and name set to the tab's own words, or ask them which tabs"
                    .into(),
            );
        }
        Pc::Tab { to: TabTo::Close, .. } => What::This,
        Pc::Tab { .. } => return None,
    };
    let shown = match &target {
        What::This => "the window in front".to_string(),
        What::App(a) => a.clone(),
        What::Site(s) => n.display(&target).unwrap_or(s.clone()),
        What::Browsers | What::Everything { .. } => return None,
    };
    let ok = match &target {
        // r33rd: "this" is in most requests ("summarize this"): the window in front only with an act of this kind.
        What::This => {
            ordered && (said(&["this", "that", "current", "front", "top", "active", "it", "here"]) || last == Some(&What::This))
        }
        _ if last == Some(&target) && said(&["it", "them", "that", "this"]) => true,
        // What stands behind the host is another page or carries words along: all of it must be theirs.
        What::Site(s) if n.display(&target).is_none() && whole(s).contains(['/', '?', '#']) => {
            w.iter().any(|x| whole(x) == whole(s))
        }
        _ => named(&w, &n, last, &shown),
    };
    (!ok).then(|| format!("\"{shown}\""))
}

/// r35h: words that speak of tabs other than the one in front, or of one that stays.
const OTHER_TABS: &[&str] = &["other", "others", "rest", "leave", "stay", "stays", "not", "dont", "don't", "never"];

/// r35h: "close this tab", "close the current tab" before any word of other tabs: the tab in front, as asked.
fn this_tab(w: &[&str]) -> bool {
    let w: Vec<&str> = w.iter().copied().filter(|x| *x != "the").collect();
    let other = |x: &&str| OTHER_TABS.contains(x) || matches!(*x, "tabs" | "except" | "but" | "keep" | "all" | "every");
    let close = |x: &str| matches!(x, "close" | "shut" | "kill");
    if let Some(i) = w.windows(3).position(|p| close(p[0]) && matches!(p[1], "this" | "current" | "active") && p[2] == "tab") {
        return !w[..i].iter().any(other);
    }
    // r35m: "i'm done with this tab, close it", "i don't need this tab anymore, close it": that tab, as asked.
    let Some(t) = w.windows(2).position(|p| p == ["this", "tab"]) else { return false };
    let it = w.windows(2).skip(t + 2).position(|p| close(p[0]) && p[1] == "it");
    let negated = w.windows(2).any(|p| matches!(p[0], "not" | "dont" | "don't" | "never") && close(p[1]));
    it.is_some() && !negated && !w.iter().any(|x| other(x) && !matches!(*x, "not" | "dont" | "don't" | "never"))
}

/// r33o: how many orders of this order's kind the person's own words give (0: none), and the kind (0 open, 1 close,
/// 2 window, 3 tab). "close the game" gives one close; the AI's pick of which program runs as that one.
/// r33rd: only the words the AI still has to do count: "close notepad and follow the steps on this page" gives no
/// close to the AI, as the rules closed Notepad.
pub fn asked(text: &str, known: &Known, last: Option<&What>, order: &Pc) -> (usize, usize) {
    let text = mine(text, known, last).1;
    let t = strip(tokens(&text));
    let w: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    let tab = w.iter().any(|x| matches!(*x, "tab" | "tabs"));
    let (kind, fits) = match kind(order) {
        Some((3, _)) if !tab => return (0, 4),
        Some(k) => k,
        None => return (0, 4),
    };
    // r33u: one per act verb ordered, never per "and": "close the game and summarize this page" gives one close.
    // "make discord go away" orders a close in plain words.
    let away = w.windows(2).filter(|p| matches!(p, ["go" | "goes", "away"] | ["get", "rid"])).count()
        + w.iter().filter(|x| matches!(**x, "disappear" | "vanish")).count();
    (acts(&w).iter().filter(|a| fits(a)).count() + if kind == 1 { away } else { 0 }, kind)
}

/// r33u: the person named what this order is about but ordered no act of its kind for the AI ("summarize the discord
/// rules here", "make discord go away"). Runs at once only while the AI has seen nothing but their words.
pub fn unordered(text: &str, known: &Known, last: Option<&What>, order: &Pc) -> bool {
    !mine(text, known, last).0.contains(order) && asked(text, known, last, order).0 == 0
}

/// The orders the rules found in the person's words, and the words left for the AI: none, the rest, or all.
fn mine(text: &str, known: &Known, last: Option<&What>) -> (Vec<Pc>, String) {
    match heard(text, known, last) {
        Some(Heard::Do(o)) => (o, String::new()),
        Some(Heard::Then(o, rest)) => (o, rest),
        _ => (vec![], text.to_string()),
    }
}

/// The kind of an order (0 open, 1 close, 2 window, 3 tab) and the acts that order it.
type Kind = (usize, fn(&Act) -> bool);

fn kind(order: &Pc) -> Option<Kind> {
    let k: Kind = match order {
        Pc::Open { .. } => (0, |a| matches!(a, Act::Open | Act::Go | Act::Reopen | Act::Restart | Act::Front)),
        Pc::Close { .. } => (1, |a| matches!(a, Act::Close | Act::Kill | Act::Stop | Act::Off | Act::Restart)),
        Pc::Window { .. } => (2, |a| matches!(a, Act::Win(_) | Act::Move | Act::Front)),
        Pc::Tab { .. } => (3, |a| matches!(a, Act::Close | Act::Kill | Act::Open | Act::Go | Act::Reopen | Act::Front)),
        Pc::Power(_) | Pc::Field(_) => return None,
    };
    Some(k)
}

/// The acts the person's words hold anywhere: "can you make discord go away" holds none, "end task" holds Kill.
fn acts(w: &[&str]) -> Vec<Act> {
    let l = lex();
    (0..w.len())
        .flat_map(|i| {
            l.verbs.iter().chain(&l.split).chain(&l.after).filter(move |(p, _)| at(&w[i..], p).is_some()).map(|(_, a)| *a)
        })
        .collect()
}

/// The person's words name `name`: one to three words of theirs are it, or near it ("discrod" is Discord).
fn named(w: &[&str], n: &Names, last: Option<&What>, name: &str) -> bool {
    let want = squash(name);
    let last_name = last.and_then(|l| n.display(l)).map(|d| squash(&d));
    let pronoun = w.iter().any(|x| matches!(*x, "it" | "them" | "that"));
    (pronoun && last_name.as_deref() == Some(want.as_str()))
        || (0..w.len()).any(|i| {
            (1..=3.min(w.len() - i)).any(|k| match n.find(&w[i..i + k]) {
                Some(Ok((_, d))) => squash(&d) == want,
                Some(Err((a, b))) => squash(&a) == want || squash(&b) == want,
                None => false,
            })
        })
}
