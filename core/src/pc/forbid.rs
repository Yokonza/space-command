//! r39b, r39g: an order an AI chose that the person's words forbid or only ask about. Only the thing they forbid is
//! refused: "don't open chrome, open edge" is never "open chrome", and always "open edge".

use super::hear::{asks, soft};
use super::lex::{Act, lex, said, strip, verb};
use super::names::{BROWSERS, MAKERS, sites};
use super::near::dist;

/// Words that name nothing.
const EMPTY: &[&str] = &[
    "a",
    "an",
    "the",
    "my",
    "your",
    "our",
    "this",
    "that",
    "it",
    "its",
    "it's",
    "them",
    "these",
    "those",
    "all",
    "any",
    "everything",
    "anything",
    "app",
    "apps",
    "program",
    "window",
    "windows",
    "to",
    "in",
    "on",
    "with",
    "and",
    "or",
    "of",
    "e",
    "ta",
    "i",
    "i'm",
    "im",
    "yet",
    "first",
    "again",
    "because",
    "cause",
    "so",
    "for",
    "until",
    "till",
    "when",
    "while",
    "but",
    "instead",
    "rather",
    "then",
    "profile",
    "still",
    "ever",
    "at",
];
/// "Edge instead", "discord first": an order without its verb.
const RATHER: &[&str] = &["instead", "rather", "but", "only", "first"];
/// After "kholo na, ...": the "na" was a real no.
const REAL_NO: &[&str] = &["no", "not", "never", "don't", "dont", "na", "nope", "nah", "stop", "cancel", "nei", "nai"];
/// Between the "no" and its verb: "don't you ever open", "don't want to open".
const HOPS: &[&str] = &["you", "u", "ever", "even", "please", "want", "to", "need", "me", "dare", "try", "go", "and"];

fn kind(c: &[&str]) -> Option<Act> {
    verb(c).map(|(a, _)| match a {
        Act::Kill => Act::Close,
        Act::Go | Act::Front => Act::Open,
        a => a,
    })
}

/// How well these words name the thing chosen: its words in them, then whether the name goes on ("chrome beta").
fn names(said: &[&str], thing: &[String]) -> (usize, bool) {
    let like = |a: &str, b: &str| {
        a == b
            || a.len().min(b.len()) >= 4 && (a.contains(b) || b.contains(a))
            || a.len().min(b.len()) >= 5 && dist(a, b) == 1
            || a == "browser" && BROWSERS.iter().any(|x| x.eq_ignore_ascii_case(b))
    };
    let hit = |s: &str| !EMPTY.contains(&s) && thing.iter().any(|t| like(s, t));
    let n = thing.iter().filter(|t| said.iter().any(|s| !EMPTY.contains(s) && like(s, t))).count();
    let ends = said.iter().rposition(|s| hit(s)).and_then(|i| said.get(i + 1)).is_none_or(|x| EMPTY.contains(x));
    (n, ends)
}

/// The words in parts: at commas, at a "no", after a Bangla one at the end of its order, and at a verb after a whole
/// order ("don't open chrome open edge").
fn parts<'a>(w: &[&'a str], no: impl Fn(usize) -> bool) -> Vec<(usize, Vec<&'a str>)> {
    let mut out: Vec<(usize, Vec<&str>)> = vec![(0, vec![])];
    for (i, x) in w.iter().enumerate() {
        let now = &out[out.len() - 1].1;
        let done = verb(now).is_some_and(|(_, o)| o.iter().any(|x| !EMPTY.contains(x)))
            || now.first().is_some_and(|x| lex().no.iter().any(|n| n == x)) && now.iter().any(|x| starts(x));
        let whole = done && !["search", "play"].contains(x) && starts(x);
        if *x == "," || !now.is_empty() && (no(i) && !bangla(x) || *x == "but" || whole) {
            out.push((i, vec![]));
        }
        if *x != "," {
            let last = out.len() - 1;
            if out[last].1.is_empty() {
                out[last].0 = i;
            }
            out[last].1.push(x);
        }
        if bangla(x) && out[out.len() - 1].1.len() > 1 {
            out.push((i + 1, vec![]));
        }
    }
    out.retain(|p| !p.1.is_empty());
    out
}

/// "Notepad kholo na, boring lagche", "calculator open koro na": please open it. Not with a no, another open or close,
/// "instead" or another name after it ("chrome kholo na, edge kholo").
fn please(verb: &str, rest: &[&str]) -> bool {
    let rest: Vec<&str> = rest.iter().copied().filter(|x| *x != ",").collect();
    let name = rest.join(" ");
    let names = || {
        BROWSERS.iter().copied().chain(lex().programs.iter().map(String::as_str)).chain(sites().iter().map(|s| s.name.as_str()))
    };
    ["kholo", "khulo", "koro"].contains(&verb)
        && !rest.iter().any(|x| REAL_NO.contains(x) || RATHER.contains(x))
        // "It" before them: "bondho koro" alone has nothing to act on.
        && !matches!(kind(&[&["it"], &rest[..]].concat()), Some(Act::Open | Act::Close))
        && !(0..rest.len()).any(|j| matches!(kind(&rest[j..]), Some(Act::Open | Act::Close)))
        && !names().any(|n| n.eq_ignore_ascii_case(&name))
}

fn starts(x: &str) -> bool {
    lex().verbs.iter().any(|(p, _)| p.len() == 1 && p[0] == x)
}

/// The Bangla "no" stands after its verb.
fn bangla(x: &str) -> bool {
    x == "na"
}

/// `phrase`, the order an AI chose from `text`, is one these words forbid or only ask about: "don't open chrome" and
/// "how do I close chrome" are never "open chrome" or "close chrome". "In the browser not the app" and "open discord,
/// don't close chrome" stay orders.
pub fn not_ordered(text: &str, phrase: &str) -> bool {
    let (t, p) = (strip(said(text)), strip(said(phrase)));
    let w: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    let p: Vec<&str> = p.iter().map(|x| x.0.as_str()).collect();
    let (Some(chosen), Some((_, thing))) = (kind(&p), verb(&p)) else { return false };
    let mut thing: Vec<String> = thing.iter().filter(|x| !EMPTY.contains(x)).map(|x| x.to_string()).collect();
    if thing.len() > 1 {
        thing.retain(|x| !MAKERS.contains(&x.as_str()));
    }
    let no = |i: usize| w[i] != "no" && lex().no.iter().any(|n| n == w[i]);
    // Where the order of the chosen kind starts in a part, and what it is about.
    let from = |c: &[&'_ str], at: usize| (at..c.len()).find(|&j| kind(&c[j..]) == Some(chosen));
    let (mut against, mut wanted) = (vec![], vec![]);
    for (n, (at, c)) in parts(&w, no).into_iter().enumerate() {
        let last = at + c.len() - 1;
        let said = |j: usize| verb(&c[j..]).map_or(vec![], |(_, o)| o);
        if bangla(c[c.len() - 1]) && c.len() > 1 {
            let c = &c[..c.len() - 1];
            if let Some(j) = from(c, 0) {
                let kindly = chosen == Act::Open && please(w[last - 1], &w[last + 1..]);
                let list = if kindly || soft(&t, last) { &mut wanted } else { &mut against };
                list.push((names(&verb(&c[j..]).map_or(vec![], |(_, o)| o), &thing), at));
            }
        } else if no(at) && !bangla(c[0]) {
            let hops = c[1..].iter().take_while(|x| HOPS.contains(x)).count() + 1;
            // "Why don't you open chrome" asks for it.
            let kindly = at > 0 && w[at - 1] == "why" && c.get(1) == Some(&"you");
            // "Go" may be a hop or the verb itself.
            match (1..=hops).find(|&j| c.get(j..).is_some_and(|r| !r.is_empty() && kind(r) == Some(chosen))) {
                Some(j) if kindly => wanted.push((names(&said(j), &thing), at)),
                Some(j) => against.push((names(&said(j), &thing), at)),
                // "Not chrome": the thing alone.
                None if c[0] == "not" && verb(&c[1..]).is_none() => {
                    let how = names(&c[1..], &thing);
                    if how.0 > 0 {
                        against.push((how, at));
                    }
                }
                None => {}
            }
        } else if n == 0 && asks(&c) && !matches!(chosen, Act::Play | Act::Search) && from(&c, 1).is_some_and(|j| j < 5) {
            against.push((names(&said(from(&c, 1).unwrap_or(0)), &thing), at));
        } else if let Some(j) = from(&c, 0).filter(|&j| c.len() > j + 1 || j > 0) {
            // "I can't open chrome, open it": the thing just named.
            let o = said(j);
            wanted.push((if matches!(o[..], ["it"]) { (usize::MAX, true) } else { names(&o, &thing) }, at));
        } else if c.iter().any(|x| RATHER.contains(x)) {
            wanted.push((names(&c, &thing), at));
        }
    }
    // The part that names the chosen thing best decides; of two as good, the later one.
    let Some(worst) = against.into_iter().max() else { return false };
    match wanted.into_iter().max() {
        None => true,
        Some(best) => worst.0.0 > 0 && worst > best,
    }
}
