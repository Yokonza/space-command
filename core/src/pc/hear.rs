//! The person's words about the PC turned into orders, without an AI. Names decide, not grammar: what follows the
//! verb must be a program or browser profile Hands knows, a known site, an address or one of a few fixed phrases,
//! and every word must be used. Anything else is left to the AI; orders first and more behind them: the orders now,
//! the rest to the AI.

use super::lex::{Act, Tok, after, lex, next_verb, reason, said, small, strip, tokens, verb};
use super::names::{Known, Names};
use super::order::{bare, order};
use super::{Pc, Question, TabTo, What};

/// What the words came to.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Heard {
    Do(Vec<Pc>),
    /// Orders, then the rest of the words for the AI, as the person wrote them ("open notepad" + "write hello").
    Then(Vec<Pc>, String),
    /// A question about what is open, answered from Hands' own list.
    Ask(Question),
    /// Two names as near as each other: ask which one.
    Which(String, String),
    /// r35a: nothing done; one short sentence for the person ("Which tabs?").
    Say(String),
}

/// The orders in the person's words, or None when they are not plainly orders about the PC.
pub fn orders(text: &str, known: &Known) -> Option<Vec<Pc>> {
    match heard(text, known, None)? {
        Heard::Do(o) => Some(o),
        _ => None,
    }
}

/// "na" right after an open verb at the end is "please": "chrome kholo na". Anywhere else it says no: "discord
/// bondho koro na" is "do not close discord".
fn says_no(t: &[Tok]) -> bool {
    // Hindi: "chrome band mat karo". "Mat" is a word of names too ("yoga mat"), so only beside a Hindi verb.
    // "Nahi" too ("Nahi Milta").
    const DO: &[&str] =
        &["band", "bandh", "karo", "kar", "karna", "karein", "kholo", "khol", "kholna", "ho", "hona", "restart", "shutdown"];
    let hindi = |i: usize| {
        matches!(t[i].0.as_str(), "mat" | "nahi" | "nahin")
            && [i.checked_sub(1), Some(i + 1)].into_iter().flatten().any(|j| t.get(j).is_some_and(|x| DO.contains(&x.0.as_str())))
    };
    t.iter().enumerate().any(|(i, (w, _))| hindi(i) || lex().no.contains(w) && !soft(t, i))
}

pub(super) fn soft(t: &[Tok], i: usize) -> bool {
    i + 1 == t.len()
        && t[i].0 == "na"
        && i > 0
        && lex().after.iter().any(|(p, a)| *a == Act::Open && p.len() == 1 && p[0] == t[i - 1].0 && p[0].starts_with('k'))
}

/// A question or a statement: "how do I close Discord", "I closed Chrome". "I need my Chrome" is an order.
pub(super) fn asks(w: &[&str]) -> bool {
    w.first().is_some_and(|x| lex().asks.iter().any(|a| a == x)) && after(w).is_none() && verb(w).is_none()
}

/// Words that start like a PC order ("open the thing for calls") though they may not be one the rules understand:
/// for a small AI, the short way with only the `pc` tool.
pub fn sounds_like_order(text: &str) -> bool {
    let t = tokens(text);
    if says_no(&t) {
        return false;
    }
    let t = strip(t);
    let c: Vec<&str> = t.iter().map(|x| x.0.as_str()).take_while(|x| *x != ",").collect();
    !held_back(text) && !asks(&c) && verb(&c).is_some_and(|(a, _)| !matches!(a, Act::Move | Act::Search | Act::Play))
}

/// r34a: the orders in the words when every name in them is said as it is (no near names) and the first is to
/// open, close, show or size a program or site ("open", "close", "switch to", "minimise"); None for "turn off the
/// power point" or "play dis cord". A speech fix checks with this the name it put in.
pub fn orders_as_said(text: &str, known: &Known) -> Option<Vec<Pc>> {
    let text = again(text).unwrap_or(text);
    let t = strip(tokens(text));
    let c: Vec<&str> = t.iter().map(|x| x.0.as_str()).take_while(|x| *x != ",").collect();
    let to_program = matches!(
        verb(&c)?.0,
        Act::Open | Act::Go | Act::Close | Act::Kill | Act::Win(_) | Act::Front | Act::Reopen | Act::Restart
    );
    let mut n = Names::new(known);
    n.as_said = true;
    match heard_by(text, &n, None)? {
        Heard::Do(o) if to_program => Some(o),
        _ => None,
    }
}

/// The rest of a "play" order: the first result that matches the person's words is pressed.
pub const PLAY: &str = "Play the first result.";

/// Words that must never become a PC action, whoever reads them (the rules or an AI with the `pc` tool): they say
/// no, ask, set a condition or leave a choice. "dont open discord", "should i close discord", "if chrome is open
/// close it", "chrome or edge".
pub fn held_back(text: &str) -> bool {
    let t = strip(tokens(text));
    let w: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    const IF: &[&str] = &["if", "when", "whenever", "unless", "once", "until", "or", "whichever", "maybe", "should"];
    says_no(&t) || asks(&w) || w.iter().any(|x| IF.contains(x))
}

/// r35s: words that set a condition ("when the download ends", "if chrome is open"): an order chosen from them
/// waits, whoever chose it. Unlike `held_back`, a "not" or a question word alone is no condition ("in the browser
/// not the app", "how to tie a tie video on youtube").
pub fn conditional(text: &str) -> bool {
    let t = strip(tokens(text));
    t.iter().enumerate().any(|(i, x)| match x.0.as_str() {
        // r39b: "close it at once", "play it once" set no condition.
        "once" => i + 1 < t.len() && t[i + 1].0 != "," && (i == 0 || !["at", "just", "only"].contains(&t[i - 1].0.as_str())),
        w => ["if", "when", "whenever", "unless", "until"].contains(&w),
    })
}

/// The person's words as orders about the PC; `last` is what the last order was about, for "close it".
pub fn heard(text: &str, known: &Known, last: Option<&What>) -> Option<Heard> {
    let text = again(text).unwrap_or(text);
    // r35p: a program that hangs is ended hard, whatever the verb: "close chrome its not responding".
    let low = text.to_lowercase();
    let words: Vec<&str> = low.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).collect();
    // One list of names for every try, so words looked up once are not looked up again.
    let n = Names::new(known);
    match heard_said(text, &n, last).or_else(|| corrected(text, &n, last)) {
        Some(Heard::Do(pcs)) if hangs(&words) => Some(Heard::Do(forced(pcs))),
        h => h,
    }
}

/// r36a: an order taken back and said again: "close chrome, no, close edge", "open discord no wait open telegram",
/// "don't close discord, close spotify". Only the last order, said whole after a comma or a word that takes back;
/// never after a word that says no ("i said open discord not close it"), never with a condition, never one that
/// closes everything or "it".
fn corrected(text: &str, n: &Names, last: Option<&What>) -> Option<Heard> {
    const BACK: &[&str] = &[",", "no", "nope", "wait", "actually", "instead", "mean", "sorry", "oops", "rather", "mind"];
    const IF: &[&str] = &["if", "when", "whenever", "unless", "once", "until", "after", "before", "while", "or"];
    let t = said(text);
    let w: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    let no = |x: &str| lex().no.iter().any(|n| n == x);
    let k = w.iter().rposition(|x| BACK.contains(x) || no(x))?;
    // Something said and taken back: "no, close discord" alone may say no to closing it.
    let took_back =
        w[..k].iter().any(|x| *x != "," && (BACK.contains(x) || no(x))) && w[..k].iter().any(|x| !BACK.contains(x) && !no(x));
    let rest = &w[k + 1..];
    if no(w[k]) || !(took_back || w[k] != ",") || w.iter().any(|x| IF.contains(x)) || verb(rest).is_none() {
        return None;
    }
    if rest.iter().any(|x| matches!(*x, "it" | "that" | "them" | "this" | "everything" | "all")) {
        return None;
    }
    let pcs = match heard_by(&rest.join(" "), n, last)? {
        Heard::Do(p) => p,
        _ => return None,
    };
    let wide = |p: &Pc| matches!(p, Pc::Close { what: What::Everything { .. } | What::Browsers | What::This, .. });
    (!pcs.iter().any(wide)).then_some(Heard::Do(pcs))
}

/// r35p: "find me X on youtube": "me" is no search word; "show me dhaka on the map", "where is paris on google maps":
/// that place on Maps.
fn plainer(text: &str) -> Option<String> {
    let low = small(text);
    let w: Vec<&str> = low.split_whitespace().map(|x| x.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')).collect();
    let w: Vec<&str> = w.into_iter().filter(|x| !x.is_empty()).collect();
    const ON_MAP: &[&[&str]] = &[
        &["on", "the", "map"],
        &["on", "a", "map"],
        &["on", "the", "maps"],
        &["on", "map"],
        &["on", "maps"],
        &["on", "google", "maps"],
        &["in", "google", "maps"],
        &["in", "maps"],
    ];
    const ASK: &[&[&str]] =
        &[&["show", "me"], &["show"], &["find"], &["where", "is"], &["where's"], &["locate"], &["look", "up"], &["search"]];
    if let Some(end) = ON_MAP.iter().find(|e| w.ends_with(e))
        && let Some(ask) = ASK.iter().find(|a| w.starts_with(a))
        && w.len() > ask.len() + end.len()
    {
        return Some(format!("maps to {}", w[ask.len()..w.len() - end.len()].join(" ")));
    }
    if matches!(w.as_slice(), ["open" | "show" | "launch", "my", "files"] | ["show", "me", "my", "files"]) {
        return Some("open file explorer".into());
    }
    let me = matches!(w.first(), Some(&("find" | "search" | "get" | "look"))) && w.get(1) == Some(&"me") && w.len() > 2;
    me.then(|| [&w[..1], &w[2..]].concat().join(" "))
}

fn heard_said(text: &str, n: &Names, last: Option<&What>) -> Option<Heard> {
    let plain = plainer(text);
    let text = &to_us(plain.as_deref().unwrap_or(text));
    // r35k: the order at the end of a complaint, as if said alone.
    if let Some(order) = complaint(text, n)
        && let Some(h @ Heard::Do(_)) = heard_by(&order, n, last)
    {
        return Some(h);
    }
    match heard_by(text, n, last) {
        // r36a: a reason after a comma too: "close codex, it's done", "since i'm done, close notepad".
        h @ (None | Some(Heard::Then(..))) => reworded(text, n, last).or(h),
        h => h,
    }
}

/// "open chrome i need you to find me a flight": in the middle, words to us only join the next order on.
fn to_us(text: &str) -> String {
    let w: Vec<&str> = text.split_whitespace().collect();
    let is = |i: usize, s: &str| w[i].eq_ignore_ascii_case(s);
    let ask = |i: usize| is(i, "i") && (is(i + 1, "need") || is(i + 1, "want")) && is(i + 2, "you") && is(i + 3, "to");
    match (2..w.len().saturating_sub(4)).find(|&i| ask(i)) {
        Some(i) if !["and", "then", "but"].iter().any(|x| is(i - 1, x)) => {
            format!("{} and {}", w[..i].join(" "), w[i + 4..].join(" "))
        }
        _ => text.to_string(),
    }
}

/// r35p: the order in words around it that only say why, said without a comma: "close discord im going to bed",
/// "i need to check my mail open chrome", "open youtube for my grandson". A condition ("when", "if", "after") is never
/// a reason: such words wait for the AI. Also "kill spotify and start it again" (a restart) and loose verbs for this
/// window ("this window is frozen nuke it", "lose this window").
fn reworded(text: &str, n: &Names, last: Option<&What>) -> Option<Heard> {
    let low = small(text);
    let w: Vec<&str> = low.split_whitespace().map(|x| x.trim_matches(|c: char| !c.is_alphanumeric() && c != '\'')).collect();
    let w: Vec<&str> = w.into_iter().filter(|x| !x.is_empty()).collect();
    let is_do = |words: &[&str]| matches!(heard_by(&words.join(" "), n, last), Some(Heard::Do(_)));
    if let Some(order) = again_restart(&w).or_else(|| this_window(&w)).or_else(|| web_not_app(&w)).or_else(|| tabs_of(&w)) {
        return heard_by(&order, n, last).filter(|h| matches!(h, Heard::Do(_)));
    }
    const IF: &[&str] = &["if", "when", "unless", "after", "before", "once", "while", "until", "whenever", "then", "and", "but"];
    // r36a: not inside a name: "close after effects it's eating my ram".
    if w.iter().any(|x| IF.contains(x)) {
        let in_name = |i: usize| {
            (2..=3).any(|k| ((i + 1).saturating_sub(k)..=i).any(|s| w.get(s..s + k).is_some_and(|x| n.exact(x).is_some())))
        };
        if (0..w.len()).any(|i| IF.contains(&w[i]) && !in_name(i)) {
            return None;
        }
    }
    let quiet = |words: &[&str]| heard_by(&words.join(" "), n, last).is_none();
    // The reason after: "im ...", "i need ...", "its ...", "for my ...".
    const I: &[&str] = &[
        "am", "need", "want", "have", "will", "wanna", "gotta", "was", "feel", "just", "really", "got", "dont", "don't", "cant",
        "can't", "m", "think", "hate", "love", "like", "keep",
    ];
    const WHY: &[&str] = &[
        "im", "i'm", "ive", "i've", "ill", "i'll", "its", "it's", "we", "we're", "because", "cause", "cuz", "coz", "since", "so",
    ];
    // "for my grandson": who it is for, the sentence's last words.
    let whose = |k: usize| matches!(w.get(k + 1), Some(&("my" | "our" | "his" | "her"))) && (3..=4).contains(&(w.len() - k));
    let why = |k: usize| {
        !matches!(w[k - 1], "that" | "which" | "who" | "the")
            && (WHY.contains(&w[k]) || w[k] == "i" && w.get(k + 1).is_some_and(|x| I.contains(x)) || w[k] == "for" && whose(k))
            // "open chrome i need you to find me a flight": words to us are more to do, never a reason.
            && !(k + 1..w.len()).any(|j| matches!(w[j], "you" | "u") && w[j - 1] != "thank")
    };
    // Words that say which one or when are no reason: "its frozen except discord", "im done at midnight".
    let which = |r: &[&str]| {
        const WHICH: &[&str] = &[
            "except",
            "apart",
            "other",
            "without",
            "later",
            "tonight",
            "tomorrow",
            "minutes",
            "minute",
            "seconds",
            "hours",
            "midnight",
            "noon",
            "morning",
            "evening",
            "that",
            "which",
            "who",
            "next",
            "yesterday",
            "week",
            "at",
            "one",
        ];
        r.iter().any(|x| WHICH.contains(x))
            || r.windows(2)
                .any(|p| matches!(p[0], "on" | "with" | "from" | "in") && matches!(p[1], "the" | "my" | "this" | "last"))
    };
    if let Some(k) = (1..w.len()).find(|&k| why(k) && !which(&w[k..]) && is_do(&w[..k]) && quiet(&w[k..])) {
        return heard_by(&w[..k].join(" "), n, last);
    }
    // The reason before: "i need to check my mail open chrome", "for my grandson open youtube".
    const LEAD: &[&[&str]] = &[
        &["i", "need", "to"],
        &["i", "want", "to"],
        &["i", "have", "to"],
        &["i", "wanna"],
        &["i", "gotta"],
        &["im", "going", "to"],
        &["i'm", "going", "to"],
        &["i", "am", "going", "to"],
        &["im", "gonna"],
        &["i'm", "gonna"],
        &["im", "about", "to"],
        &["i'm", "about", "to"],
        &["for"],
        &["since"],
        &["because"],
        &["cause"],
        &["as"],
    ];
    // r36a: the reason, a comma, the order: "im tired, close discord", "ami tired, discord bondho koro".
    if let Some((before, order)) = low.split_once(',') {
        let b: Vec<&str> = before.split_whitespace().collect();
        let o: Vec<&str> = order.split_whitespace().map(|x| x.trim_matches(|c: char| !c.is_alphanumeric())).collect();
        let starts = b.first().is_some_and(|x| WHY.contains(x) || *x == "ami")
            || b.first() == Some(&"i") && b.get(1).is_some_and(|x| I.contains(x));
        let points = o.iter().any(|x| matches!(*x, "it" | "that" | "this" | "them"));
        if starts && !points && !which(&b) && quiet(&b) && is_do(&o) {
            return heard_by(&o.join(" "), n, last);
        }
    }
    // r36a: or the reason, then "so": "it's late so shut down the pc".
    let so = w.iter().position(|x| *x == "so").filter(|&k| k > 0 && quiet(&w[..k]) && is_do(&w[k + 1..]));
    if let Some(k) = so {
        return heard_by(&w[k + 1..].join(" "), n, last);
    }
    let lead = LEAD.iter().find(|l| w.starts_with(l))?.len();
    let k = (lead + 1..w.len()).find(|&k| verb(&w[k..]).is_some() && is_do(&w[k..]) && quiet(&w[..k]))?;
    heard_by(&w[k..].join(" "), n, last)
}

/// "open spotify in the browser not the app": the site; the words against the app go.
fn web_not_app(w: &[&str]) -> Option<String> {
    let web = w.iter().any(|x| matches!(*x, "browser" | "web" | "chrome" | "edge" | "firefox" | "website" | "site"));
    const NOT: &[&[&str]] = &[
        &["not", "the", "app"],
        &["not", "the", "desktop", "app"],
        &["not", "in", "the", "app"],
        &["and", "not", "the", "app"],
        &["instead", "of", "the", "app"],
        &["not", "the", "program"],
    ];
    let end = NOT.iter().find(|n| w.ends_with(n))?;
    (web && w.len() > end.len()).then(|| w[..w.len() - end.len()].join(" "))
}

/// "close the shopping tabs", "close all the news tabs": the tabs whose titles hold those words.
fn tabs_of(w: &[&str]) -> Option<String> {
    if !matches!(w.first(), Some(&("close" | "shut"))) || w.last() != Some(&"tabs") {
        return None;
    }
    const NOT_WORDS: &[&str] = &[
        "all",
        "the",
        "my",
        "those",
        "these",
        "some",
        "other",
        "old",
        "extra",
        "unused",
        "open",
        "duplicate",
        "empty",
        "background",
        "every",
        "of",
        "many",
        "few",
        "two",
        "three",
        "both",
    ];
    let mid: Vec<&str> = w[1..w.len() - 1].iter().copied().filter(|x| !NOT_WORDS.contains(x)).collect();
    let all = w[1..w.len() - 1].iter().all(|x| mid.contains(x) || matches!(*x, "all" | "the" | "my"));
    (all && (1..=3).contains(&mid.len())).then(|| format!("close tabs about {}", mid.join(" ")))
}

/// "kill spotify and start it again", "close discord and open it back up": a restart of that program.
fn again_restart(w: &[&str]) -> Option<String> {
    let and = w.iter().position(|x| matches!(*x, "and" | "then"))?;
    let (order, back) = (&w[..and], &w[and + 1..]);
    let ends = matches!(order.first(), Some(&("kill" | "close" | "end" | "quit" | "exit" | "stop" | "terminate")));
    let back = back.strip_prefix(&["then"]).unwrap_or(back);
    let starts = matches!(back.first(), Some(&("start" | "open" | "launch" | "run" | "reopen" | "relaunch" | "restart")))
        && matches!(back.get(1), Some(&("it" | "that" | "him")))
        && back[2..].iter().all(|x| matches!(*x, "again" | "back" | "up" | "please" | "after"));
    (ends && starts && order.len() > 1).then(|| format!("restart {}", order[1..].join(" ")))
}

/// "this window" with a loose verb: closing ("lose this window", "this window go away", "nuke this window") or hiding
/// ("put this window away"); with a word that says it hangs, it is ended hard.
fn this_window(w: &[&str]) -> Option<String> {
    let at = w.windows(2).position(|p| p == ["this", "window"])?;
    let rest: Vec<&str> = [&w[..at], &w[at + 2..]]
        .concat()
        .into_iter()
        .filter(|x| !matches!(*x, "please" | "pls" | "just" | "now" | "it" | "already" | "right" | "ugh" | "bro"))
        .collect();
    let hard = hangs(&rest);
    let verbs: Vec<&str> = rest
        .iter()
        .copied()
        .filter(|x| !hangs(&[x]) && !matches!(*x, "is" | "has" | "not" | "responding" | "again" | "totally" | "completely"))
        .collect();
    const CLOSE: &[&[&str]] = &[
        &["lose"],
        &["go", "away"],
        &["begone"],
        &["nuke"],
        &["ditch"],
        &["bin"],
        &["trash"],
        &["scrap"],
        &["dump"],
        &["x", "out"],
        &["kill"],
        &["end"],
        &["get", "rid", "of"],
        &["close"],
        &["shut"],
        &["away", "with"],
    ];
    const HIDE: &[&[&str]] = &[
        &["put", "away"],
        &["tuck", "away"],
        &["out", "of", "the", "way"],
        &["out", "of", "my", "way"],
        &["hide"],
        &["send", "away"],
    ];
    let fits = |set: &[&[&str]]| {
        set.iter().any(|v| verbs == *v || verbs.len() == v.len() + 1 && verbs[1..] == **v && verbs[0] == "make")
    };
    // Only a verb that closes: "this window is frozen minimise it", "why is this window frozen" or "dont kill this
    // window its frozen" end nothing.
    if fits(CLOSE) {
        return Some(if hard { "kill this window" } else { "close this window" }.into());
    }
    fits(HIDE).then(|| "minimise this window".into())
}

/// r33o: "I told you to close discord", "you didn't close discord", "I said open youtube": the order again.
/// "Why did you ..." and "don't you dare ..." are not this.
fn again(text: &str) -> Option<&str> {
    const SAID: &[&str] = &[
        "i told you to ",
        "i told you ",
        "i said to ",
        "i said ",
        "i asked you to ",
        "i asked you ",
        "you didn't ",
        "you didnt ",
        "you did not ",
        "you still didn't ",
        "you still didnt ",
        "you still did not ",
        "you forgot to ",
        "you were supposed to ",
        "u didnt ",
        "u didn't ",
    ];
    let lower = text.trim_start().to_lowercase();
    let lead = text.len() - text.trim_start().len();
    SAID.iter().find(|p| lower.starts_with(*p)).and_then(|p| text.get(lead + p.len()..))
}

/// The words asked about again with the name the person picked: "Did you mean Claude or iCloud?" "the first one".
pub fn heard_choosing(text: &str, known: &Known, last: Option<&What>, pick: &str) -> Option<Heard> {
    let mut n = Names::new(known);
    n.prefer = Some(pick.to_string());
    heard_by(text, &n, last)
}

fn heard_by(text: &str, n: &Names, last: Option<&What>) -> Option<Heard> {
    // The polite words go first: "if it is not too much trouble" says no to nothing.
    let mut t = strip_named(said(text), n);
    // r35a: before the words that say no: "close the tabs I haven't used" names no tab, and says no to nothing.
    let w: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    if let Some(say) = super::tab::say(&w) {
        return Some(Heard::Say(say));
    }
    // r36a: in a title the words that say no are the title's: "play don't stop me now", "play no surprises".
    let one = !t.iter().any(|x| matches!(x.0.as_str(), "," | "and" | "then" | "also"));
    let title = one && verb(&w).is_some_and(|(a, _)| matches!(a, Act::Play | Act::Search | Act::Google));
    if says_no(&t) && !title {
        // r36a: "ki" asks ("ki ki khola ache", "discord ki khola ache"): a question about what is open is answered.
        let only_ki = t.iter().all(|x| x.0 == "ki" || !lex().no.contains(&x.0));
        return only_ki.then(|| super::ask::question(&w, n).map(Heard::Ask)).flatten();
    }
    if t.len() > 1 && soft(&t, t.len() - 1) {
        t.pop();
    }
    spoken(&mut t);
    let words: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    // "tabs?" and "browsers?" typed alone are questions.
    match (words.as_slice(), text.trim_end().ends_with('?')) {
        (["tabs", ","], true) => return Some(Heard::Ask(Question::Tabs)),
        (["browsers", ","], true) => return Some(Heard::Ask(Question::Browsers)),
        _ => {}
    }
    // "stop opening discord", "keep closing chrome": about doing it, not an order to do it.
    const ING: &[&str] = &[
        "opening",
        "closing",
        "killing",
        "playing",
        "launching",
        "starting",
        "quitting",
        "ending",
        "minimizing",
        "minimising",
        "restarting",
        "shutting",
        "searching",
        "running",
    ];
    if words
        .windows(2)
        .any(|p| matches!(p[0], "stop" | "keep" | "quit" | "avoid" | "start" | "finish" | "from" | "done") && ING.contains(&p[1]))
    {
        return None;
    }
    if let Some(p) = super::power::power(&words, n.prefer.as_deref()) {
        return Some(p);
    }
    if let Some(q) = super::ask::question(&words, n) {
        return Some(Heard::Ask(q));
    }
    if asks(&words) {
        return None;
    }
    let mut s = State { out: vec![], act: None, held: None, last: last.cloned(), play: false, say: None };
    // Clauses, by "and", "then" and sentence marks; a clause that fails may be two orders with no word between.
    let mut todo: Vec<Vec<(&str, usize)>> = vec![];
    for c in t.split(|x| matches!(x.0.as_str(), "," | "and" | "then" | "also")).filter(|c| !c.is_empty()) {
        todo.push(c.iter().map(|(w, i)| (w.as_str(), *i)).collect());
    }
    join_tabs(&mut todo);
    join_titles(&mut todo, n);
    todo.reverse();
    while let Some(c) = todo.pop() {
        let w: Vec<&str> = c.iter().map(|x| x.0).collect();
        match s.clause(&w, n) {
            Some(Ok(())) => {}
            Some(Err((a, b))) => return Some(Heard::Which(a, b)),
            None => match next_verb(&w) {
                Some(k) if s.clause(&w[..k], n).is_some_and(|r| r.is_ok()) => todo.push(c[k..].to_vec()),
                // Orders, then more for the AI: the rest as the person wrote it.
                _ if !s.out.is_empty() && s.held.is_none() => {
                    // r33rd: words after a close that hold it back or take it back ("close discord, when I'm done",
                    // "close chrome, I mean edge", "kill chrome, wait"): nothing runs, the AI gets it all.
                    const IF: &[&str] = &["if", "when", "whenever", "unless", "after", "before", "once", "while", "until"];
                    const BACK: &[&str] = &[
                        "mean",
                        "meant",
                        "wait",
                        "actually",
                        "sorry",
                        "oops",
                        "instead",
                        "rather",
                        "cancel",
                        "nevermind",
                        "hold",
                        "stop",
                    ];
                    if s.out.iter().any(super::leftover::closes)
                        && (IF.contains(&w[0]) || t.iter().any(|x| x.1 >= c[0].1 && BACK.contains(&x.0.as_str())))
                    {
                        return None;
                    }
                    let rest = text.split_whitespace().skip(c[0].1).collect::<Vec<_>>().join(" ");
                    let used: Vec<Tok> = t.iter().filter(|x| x.1 < c[0].1).cloned().collect();
                    if super::leftover::left(&used, &s.out, n) {
                        return None;
                    }
                    in_that_browser(&mut s.out);
                    return Some(Heard::Then(s.out, rest));
                }
                // Words before the order that only say how the person feels: "why is this so slow close task
                // manager", "alright chat let me open obs". Never words that say it for someone else or when.
                Some(k) if s.out.is_empty() && only_talk(&w[..k], n) => todo.push(c[k..].to_vec()),
                _ => return None,
            },
        }
    }
    if let Some(say) = s.say {
        return Some(Heard::Say(say));
    }
    if s.held.is_some() || (s.out.is_empty() && !s.play) {
        return None;
    }
    // r33o: nobody loses unsaved work by a word: "kill everything", "end all tasks" close politely. Only a named
    // program, or the window the person points at, ends hard.
    for p in &mut s.out {
        if let Pc::Close { what: What::Everything { .. } | What::Browsers, force } = p {
            *force = false;
        }
    }
    // r33o: "all tabs but X" keeps one thing: with more orders ("except youtube and gmail") the AI decides.
    if s.out.len() > 1 && s.out.iter().any(|p| matches!(p, Pc::Tab { to: TabTo::CloseAllBut(_), .. })) {
        return None;
    }
    // r33o: an order that closes with words left over that nothing used never runs: the AI gets the whole sentence.
    if super::leftover::left(&t, &s.out, n) {
        return None;
    }
    in_that_browser(&mut s.out);
    Some(match s.play {
        // "play": the first result that matches the words starts by fixed steps (the brain's `play_first`).
        true => Heard::Then(s.out, PLAY.into()),
        false => Heard::Do(s.out),
    })
}

/// "open chrome and go to youtube" is YouTube in Chrome, one order: apart, the site went to the browser that was in
/// front while Chrome still started. The sites named right after it go there too, in its profile and private window.
fn in_that_browser(out: &mut Vec<Pc>) {
    let mut there: Option<super::Place> = None;
    let mut i = 0;
    while i < out.len() {
        let site_next = matches!(out.get(i + 1), Some(Pc::Open { what: What::Site(_), place }) if *place == Default::default());
        match &mut out[i] {
            Pc::Open { what: What::App(a), place } if site_next => {
                let low = a.to_lowercase();
                let words: Vec<&str> = low.split(' ').collect();
                there = Names::browser(&words)
                    .filter(|(_, k)| *k == words.len())
                    .map(|(b, _)| super::Place { browser: Some(b.into()), ..std::mem::take(place) });
                if there.is_some() {
                    out.remove(i);
                    continue;
                }
            }
            Pc::Open { what: What::Site(_), place } if *place == Default::default() => {
                if let Some(p) = &mut there {
                    *place = p.clone();
                    p.window = false; // the sites after it are tabs of the same new window
                }
            }
            _ => there = None,
        }
        i += 1;
    }
}

/// r35a: "close all tabs except this and the mail", "close tabs 2 and 3": one tab order over "and", while the next
/// words have no verb of their own.
fn join_tabs(todo: &mut Vec<Vec<(&str, usize)>>) {
    const BUT: &[&str] = &["except", "but", "besides", "save", "apart", "than"];
    let num = |w: &str| w.parse::<u8>().is_ok() || matches!(w, "first" | "second" | "third" | "fourth" | "fifth" | "last");
    let mut i = 0;
    while i + 1 < todo.len() {
        let c = &todo[i];
        let tab = c.iter().any(|x| matches!(x.0, "tab" | "tabs"));
        let keeps = c.iter().any(|x| BUT.contains(&x.0));
        let next: Vec<&str> = todo[i + 1].iter().map(|x| x.0).collect();
        let more =
            keeps || (c.last().is_some_and(|x| num(x.0)) && next.iter().all(|w| num(w) || matches!(*w, "the" | "tab" | "one")));
        if tab && more && verb(&next).is_none() {
            let next = todo.remove(i + 1);
            todo[i].push(("and", next[0].1));
            todo[i].extend(next);
        } else {
            i += 1;
        }
    }
}

/// r36a: "play shut up and dance", "search youtube cats and dogs": an "and" with no verb or name after it is part of
/// the title, not a second order.
fn join_titles(todo: &mut Vec<Vec<(&str, usize)>>, n: &Names) {
    let mut i = 0;
    while i + 1 < todo.len() {
        let c: Vec<&str> = todo[i].iter().map(|x| x.0).collect();
        let next: Vec<&str> = todo[i + 1].iter().map(|x| x.0).collect();
        let title = verb(&c).is_some_and(|(a, _)| matches!(a, Act::Play | Act::Search | Act::Google));
        let one_word_between = todo[i].last().is_some_and(|x| x.1 + 2 == todo[i + 1][0].1);
        let order = lex().verbs.iter().any(|(p, _)| super::lex::at(&next, p).is_some()) || after(&next).is_some();
        if title && one_word_between && !order && n.exact(&next).is_none() {
            let next = todo.remove(i + 1);
            todo[i].push(("and", next[0].1 - 1));
            todo[i].extend(next);
        } else {
            i += 1;
        }
    }
}

/// `strip`, but a known name at the end stays whole: "close Sonar Chat" is not "close Sonar" + "chat" (who is
/// spoken to, as in "play lofi chat").
pub(super) fn strip_named(mut t: Vec<Tok>, n: &Names) -> Vec<Tok> {
    // The mark at the very end says nothing: "Switch to "So Now Chat"."
    while t.last().is_some_and(|x| x.0 == ",") {
        t.pop();
    }
    for k in [3, 2] {
        if t.len() > k {
            let tail: Vec<&str> = t[t.len() - k..].iter().map(|x| x.0.as_str()).collect();
            // Heard near counts too: "close so now chat" is Sonar Chat.
            if n.exact(&tail).is_some() || matches!(n.find(&tail), Some(Ok((super::What::App(_), _)))) {
                let mut head = t[..t.len() - k].to_vec();
                let keep = t[t.len() - k..].to_vec();
                head = strip(head);
                head.extend(keep);
                return head;
            }
        }
    }
    strip(t)
}

/// r33y: "example dot org" is example.org; "in edge open youtube" is "open youtube in edge" (one order only: the
/// words for the AI keep their place).
fn spoken(t: &mut Vec<Tok>) {
    let mut i = 1;
    while i + 1 < t.len() {
        if t[i].0 == "dot" && super::names::tld(&t[i + 1].0) {
            t[i - 1].0 = format!("{}.{}", t[i - 1].0, t[i + 1].0);
            t.drain(i..i + 2);
        } else {
            i += 1;
        }
    }
    let joined = t.iter().any(|x| matches!(x.0.as_str(), "," | "and" | "then" | "also"));
    let w: Vec<&str> = t.iter().map(|x| x.0.as_str()).collect();
    if let ["in" | "on", rest @ ..] = w.as_slice()
        && let Some((_, k)) = Names::browser(rest)
        && rest.len() > k
        && !joined
    {
        t.rotate_left(k + 1);
    }
}

/// Words before an order that make it someone else's, a condition or a question: never only talk.
const NOT_TALK: &[&str] = &[
    "to", "told", "tell", "said", "says", "say", "asked", "ask", "wants", "want", "how", "if", "when", "whenever", "unless",
    "after", "before", "once", "while", "until", "should", "could", "would", "can", "will", "did", "don't", "dont", "not", "no",
    "never", "him", "her", "them", "he", "she", "they", "friend", "mom", "dad",
];

fn only_talk(lead: &[&str], n: &Names) -> bool {
    !lead.iter().any(|w| NOT_TALK.contains(w) || n.exact(&[w]).is_some())
}

/// r35k: an order at the end of a complaint, as said alone: "ugh discord is still open close it" is "close discord",
/// "why is spotify not closed close it now", "chrome froze again kill it". The words before it hold no order and only
/// say how things are ("not closed" is a state, "do not" and "did you" are not); "it" is the one program they name.
fn complaint(text: &str, n: &Names) -> Option<String> {
    // The words before say how something is: "is still open", "froze again", "keeps crashing".
    const STATE: &[&str] = &[
        "is", "are", "was", "still", "again", "keeps", "froze", "frozen", "crashed", "crashing", "stuck", "slow", "loud",
        "lagging", "broken", "annoying", "not", "won't", "wont", "isn't", "running",
    ];
    let low = small(text);
    if !low.split_whitespace().any(|x| STATE.contains(&x.trim_matches(|c: char| !c.is_alphanumeric() && c != '\''))) {
        return None;
    }
    let t = strip(said(text));
    let w: Vec<&str> = t.iter().map(|x| x.0.as_str()).filter(|x| *x != ",").collect();
    let starts: Vec<Option<usize>> =
        (0..w.len()).map(|k| lex().verbs.iter().find_map(|(p, _)| super::lex::at(&w[k..], p))).collect();
    // A verb inside a longer one is not its own: "force close spotify".
    let inside = |k: usize| (0..k).any(|j| starts[j].is_some_and(|l| j + l > k));
    let (k, verb) = (1..w.len()).rev().find_map(|k| starts[k].filter(|_| !inside(k)).map(|v| (k, v)))?;
    let lead = &w[..k];
    if !lead.iter().any(|x| STATE.contains(x)) {
        return None;
    }
    let state = |i: usize| lead[i] == "not" && lead.get(i + 1).is_some_and(|x| x.ends_with("ed") || x.ends_with("ing"));
    let joined = lead.iter().any(|x| matches!(*x, "and" | "then" | "also"));
    if joined
        || verb_in(lead)
        || (0..lead.len()).any(|i| (NOT_TALK.contains(&lead[i]) || lex().no.iter().any(|x| x == lead[i])) && !state(i))
    {
        return None;
    }
    let mut end = w.len();
    while end > k + verb && matches!(w[end - 1], "now" | "asap" | "immediately" | "right" | "just") {
        end -= 1;
    }
    let order = |obj: &[&str]| Some([&w[k..k + verb], obj].concat().join(" "));
    if !matches!(&w[k + verb..end], ["it" | "that"]) {
        return order(&w[k + verb..end]);
    }
    // The one program the complaint names, by its longest words.
    let mut named: Vec<(What, &[&str])> = vec![];
    for i in 0..lead.len() {
        for len in (1..=3.min(lead.len() - i)).rev() {
            if let Some((what, _)) = n.exact(&lead[i..i + len]).filter(|(w, _)| !matches!(w, What::This)) {
                if !named.iter().any(|(x, _)| *x == what) {
                    named.push((what, &lead[i..i + len]));
                }
                break;
            }
        }
    }
    match named.as_slice() {
        [(_, words)] => order(words),
        _ => None,
    }
}

/// r35p: words that say a program hangs: "frozen", "stuck", "not responding".
fn hangs(w: &[&str]) -> bool {
    // "lagging" is only slow.
    const HANGS: &[&str] = &["frozen", "froze", "freezing", "stuck", "hanging", "hung", "unresponsive", "crashed"];
    // "close paint im stuck", "i am freezing": the person, not the program.
    const ME: &[&str] = &["i", "im", "i'm", "m", "am", "we", "we're", "re", "me"];
    const SKIP: &[&str] = &["so", "really", "totally", "just", "got", "get", "getting", "was", "feel", "feeling", "kinda"];
    let mine = |i: usize| w[..i].iter().rev().copied().find(|x| !SKIP.contains(x)).is_some_and(|x| ME.contains(&x));
    (0..w.len()).any(|i| HANGS.contains(&w[i]) && !mine(i))
        || w.windows(2).any(|p| p == ["not", "responding"] || p == ["isnt", "responding"])
}

/// The same orders, a close of a named program or this window ended hard; never everything or the browsers (r33o).
fn forced(pcs: Vec<Pc>) -> Vec<Pc> {
    // A restart closes and opens: it stays as it is.
    if pcs.iter().any(|p| matches!(p, Pc::Open { .. })) {
        return pcs;
    }
    pcs.into_iter()
        .map(|p| match p {
            Pc::Close { what: what @ (What::App(_) | What::This), .. } => Pc::Close { what, force: true },
            p => p,
        })
        .collect()
}

/// Any verb of an order in these words, at any place.
fn verb_in(w: &[&str]) -> bool {
    (0..w.len()).any(|i| {
        let rest = &w[i..];
        lex().verbs.iter().any(|(p, a)| super::lex::at(rest, p).is_some() && !matches!(a, Act::Open | Act::Stop | Act::Off))
            || verb(rest).is_some() && i == 0
    })
}

/// "open the first result", "play the top video", "click the first one".
fn first_result(c: &[&str]) -> bool {
    const WORDS: &[&str] = &["the", "first", "top", "result", "video", "one", "link", "song", "track", "search", "1st"];
    matches!(c.first(), Some(&("open" | "play" | "click" | "press" | "watch" | "start" | "tap")))
        && c.len() > 2
        && c[1..].iter().all(|w| WORDS.contains(w))
        && c.iter().any(|w| matches!(*w, "first" | "top" | "1st"))
}

/// A search page whose first result plays: YouTube, YouTube Music, Netflix, Spotify.
fn player_search(p: &Pc) -> bool {
    let Pc::Open { what: What::Site(a), .. } = p else { return false };
    ["youtube.com/results", "netflix.com/search", "spotify.com/search", "youtube.com"].iter().any(|s| a.contains(s))
}

struct State {
    out: Vec<Pc>,
    act: Option<Act>,
    /// "the front window, close it": the words before the verb.
    held: Option<Vec<String>>,
    last: Option<What>,
    play: bool,
    /// r35a: one short question instead of any order.
    say: Option<String>,
}

impl State {
    /// One clause: Some(Ok) when it is understood and its orders are in `out`.
    fn clause(&mut self, c: &[&str], n: &Names) -> Option<Result<(), (String, String)>> {
        // r35a: "and open the first result", "play the first video": the first result of the search just opened,
        // or of the page in front.
        if first_result(c) && self.out.last().is_none_or(player_search) {
            self.play = true;
            return Some(Ok(()));
        }
        // r36a: the PC itself after another order: "close obs and shut down", "close discord and put the pc to sleep".
        // Only with the PC named: "and restart" may be the program, "and go to sleep" the person.
        let pc = c.iter().any(|w| matches!(*w, "pc" | "computer" | "laptop" | "system" | "machine" | "windows"));
        if !self.out.is_empty()
            && pc
            && let Some(Heard::Do(p)) = super::power::power(c, None)
        {
            self.out.extend(p);
            return Some(Ok(()));
        }
        let (a, mut obj) = match verb(c) {
            // r33rd: "let's end this", "end it here": talk, not "end task" on the window in front.
            Some((_, o))
                if c[0] == "end"
                    && o.len() + 1 == c.len()
                    && !matches!(o.as_slice(), ["it" | "that" | "them"])
                    && o.iter().all(|w| lex().front.iter().any(|f| f == w)) =>
            {
                return None;
            }
            Some((a, o)) => (a, o.iter().map(|w| w.to_string()).collect::<Vec<_>>()),
            None => {
                if let (Some(Pc::Close { what: What::Everything { but }, .. }), Some(_)) = (self.out.last_mut(), self.act) {
                    but.push(super::order::name(n, c)?);
                    return Some(Ok(()));
                }
                match self.act {
                    // A verb carried over takes only names as said: "open discord and steam".
                    Some(a)
                        if n.exact(&c.iter().copied().filter(|w| !matches!(*w, "the" | "my")).collect::<Vec<_>>()).is_some() =>
                    {
                        (a, c.iter().map(|w| w.to_string()).collect())
                    }
                    Some(_) => return None,
                    None => {
                        if let Some(p) = bare(c, n) {
                            self.out.extend(p);
                            return Some(Ok(()));
                        }
                        self.held = Some(c.iter().map(|w| w.to_string()).collect());
                        return Some(Ok(()));
                    }
                }
            }
        };
        if matches!(obj.iter().map(String::as_str).collect::<Vec<_>>().as_slice(), ["it" | "that" | "them"])
            && let Some(h) = self.held.take()
        {
            obj = h;
        }
        let obj: Vec<&str> = obj.iter().map(String::as_str).collect();
        // r35a: "search youtube" with no words: one question, never a loop.
        if a == Act::Search
            && let Some((What::Site(addr), name)) = n.exact(&obj)
            && super::names::sites().iter().any(|s| s.address == addr && s.search.is_some())
        {
            self.say = Some(format!("What should I search for on {name}?"));
            return Some(Ok(()));
        }
        // Words that only say why are left out: "kill discord its frozen".
        let found = order(a, &obj, n, self.last.as_ref(), self.out.last()).or_else(|| {
            // A name in the reason is what the order is about: "this chrome is frozen, kill it" is not "kill this".
            let k = (1..obj.len()).rev().find(|&k| {
                reason(&obj, k)
                    && !obj[k..].iter().any(|w| n.exact(&[w]).is_some())
                    && order(a, &obj[..k], n, self.last.as_ref(), self.out.last()).is_some()
            })?;
            order(a, &obj[..k], n, self.last.as_ref(), self.out.last())
        })?;
        self.act = Some(a);
        match found {
            Ok(pcs) => {
                for p in pcs {
                    if let Pc::Open { what, .. } | Pc::Close { what, .. } = &p {
                        self.last = Some(what.clone());
                    }
                    // "open youtube and search for lofi": the search takes the open's place.
                    if let (Pc::Open { what: What::Site(q), .. }, Some(Pc::Open { what: What::Site(s), place })) =
                        (&p, self.out.last())
                        && place.browser.is_none()
                        && q.contains(s.split('/').next().unwrap_or("-"))
                        && q != s
                        // A page of the person's own is no site to search in: two videos are two pages.
                        && (n.display(&What::Site(s.clone())).is_some() || !s.contains(['/', '?', '#']))
                    {
                        self.out.pop();
                    }
                    // The same order twice in one breath is done once.
                    if self.out.last() != Some(&p) {
                        self.out.push(p);
                    }
                }
                self.play |= a == Act::Play;
                Some(Ok(()))
            }
            Err(two) => Some(Err(two)),
        }
    }
}
