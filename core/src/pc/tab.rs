//! Tab orders: "close the tab on top", "close the YouTube tab", "new tab", "go to tab 3". A tab is named only by a
//! real name: a known site or program, or a word of four letters or more that is no common word, said right before
//! "tab". Words like "this", "top", "open", "last", "the one I was on" are the tab in front.

use super::lex::{Act, lex};
use super::names::Names;
use super::{Pc, TabPick, TabTo, What, WindowTo};

pub(super) fn order(a: Act, obj: &[&str], n: &Names) -> Option<Vec<Pc>> {
    let (obj, browser) = match obj.iter().rposition(|w| matches!(*w, "in" | "on")) {
        Some(i) if Names::browser(&obj[i + 1..]).is_some_and(|(_, k)| i + 1 + k == obj.len()) => {
            (&obj[..i], Names::browser(&obj[i + 1..]).map(|(b, _)| b.to_string()))
        }
        _ => (obj, None),
    };
    let l = lex();
    let has = |w: &str| obj.contains(&w);
    let rest: Vec<&str> =
        obj.iter().copied().filter(|w| !matches!(*w, "tabs" | "called" | "named") && !l.front.iter().any(|f| f == w)).collect();
    // r33o: "close every tab except youtube", "all tabs but the youtube one".
    let but = obj.iter().position(|w| matches!(*w, "except" | "but" | "besides" | "save" | "apart" | "than"));
    // r33u: "close the last tab" is the one at the end of the strip. r35h: closed by its own element, never as "the one
    // in front" after ctrl+9, which may not have moved yet.
    if matches!(a, Act::Close | Act::Kill) && obj.iter().filter(|w| !matches!(**w, "tab" | "the")).eq(["last"].iter()) {
        return Some(vec![Pc::Tab { to: TabTo::Shut { keep: false, tabs: vec![TabPick::Last] }, browser }]);
    }
    let close = matches!(a, Act::Close | Act::Kill);
    if close
        && but.is_none()
        && let Some(to) = ends(obj, &rest)
    {
        return Some(vec![Pc::Tab { to, browser }]);
    }
    // r35h: "the last two tabs", "the top three": a count, never tab 2 or 3 (the front word is dropped from `rest`).
    if close && obj.windows(2).any(|p| matches!(p[0], "last" | "top") && p[1] != "one" && number(&p[1..]).is_some()) {
        return None;
    }
    // r35a: "mute the tab", "pin this tab": what is done to a tab, never its name.
    if obj.iter().any(|w| DONE_TO.contains(w)) {
        return None;
    }
    if close
        && but.is_none()
        && let Some(to) = shut(obj, &rest, n)
    {
        return Some(vec![Pc::Tab { to, browser }]);
    }
    let to = match a {
        // r35k: "keep only the netflix tab", "just keep this tab open": every other tab closes.
        Act::Keep => match picks(obj.strip_suffix(&["open"]).unwrap_or(obj), n)?.as_slice() {
            [TabPick::Named(s)] => TabTo::CloseAllBut(s.clone()),
            [TabPick::This] => TabTo::CloseOthers,
            p => TabTo::Shut { keep: true, tabs: p.to_vec() },
        },
        Act::Close | Act::Kill if but.is_some() && (has("all") || has("every") || has("tabs")) => {
            let k = but.unwrap_or_default();
            match picks(&obj[k + 1..], n)?.as_slice() {
                [TabPick::Named(s)] => TabTo::CloseAllBut(s.clone()),
                [TabPick::This] => TabTo::CloseOthers,
                p => TabTo::Shut { keep: true, tabs: p.to_vec() },
            }
        }
        // r33rd: "close the other tab" is one tab: with ten open, nine would go. "other tabs", "all the others": all.
        Act::Close | Act::Kill if has("other") && !has("tabs") && !has("all") && !has("every") => return None,
        Act::Close | Act::Kill if has("other") || has("others") => TabTo::CloseOthers,
        Act::Close | Act::Kill if has("all") || has("every") || (rest.is_empty() && has("tabs")) => TabTo::CloseAll,
        Act::Close | Act::Kill if rest.is_empty() => TabTo::Close,
        Act::Close | Act::Kill => TabTo::CloseNamed(name(obj, &rest, n)?),
        Act::Reopen | Act::Win(WindowTo::Normal) => TabTo::Reopen,
        // r35a: "open the tab I had before": one that is gone.
        Act::Open | Act::Go | Act::Front if has("closed") || has("had") => TabTo::Reopen,
        Act::Open | Act::Go | Act::Front if has("new") || has("fresh") || has("another") || has("blank") || has("empty") => {
            TabTo::New
        }
        Act::Open | Act::Go | Act::Front if has("next") => TabTo::Next,
        Act::Open | Act::Go | Act::Front if has("previous") || has("prev") || obj.first() == Some(&"back") => TabTo::Previous,
        // r35a: "go back a tab", "go forward one tab".
        Act::Open | Act::Go | Act::Front if rest.iter().all(|w| matches!(*w, "go" | "back" | "forward")) && has("back") => {
            TabTo::Previous
        }
        Act::Open | Act::Go | Act::Front if rest.iter().all(|w| matches!(*w, "go" | "back" | "forward")) && has("forward") => {
            TabTo::Next
        }
        Act::Open | Act::Go | Act::Front => match number(&rest) {
            Some(k) => TabTo::At(k),
            None => TabTo::Named(name(obj, &rest, n)?),
        },
        _ => return None,
    };
    Some(vec![Pc::Tab { to, browser }])
}

/// r35a: a close of tabs that names none ("close a few tabs", "some of the tabs", "the tabs I have not used"), or
/// "close chrome but keep my tabs": nothing is done, one short sentence instead.
pub(super) fn say(words: &[&str]) -> Option<String> {
    let (a, obj) = super::lex::verb(words)?;
    if !matches!(a, Act::Close | Act::Kill | Act::Stop | Act::Off) {
        return None;
    }
    let obj: Vec<&str> = obj.into_iter().filter(|w| !matches!(*w, "the" | "my" | "a" | "of")).collect();
    let t = obj.iter().position(|w| matches!(*w, "tab" | "tabs"))?;
    const VAGUE: &[&str] = &["few", "some", "several", "couple", "bunch", "unused", "old", "useless", "extra", "many"];
    const NOT: &[&str] = &["havent", "haven't", "dont", "don't", "not", "never", "didnt", "didn't"];
    // r35h: "the tabs I have not used" is vague; "close this tab but not the window" names its tab.
    if obj[..t].iter().any(|w| VAGUE.contains(w)) || (obj[t] == "tabs" && obj[t + 1..].iter().any(|w| NOT.contains(w))) {
        return Some("Which tabs? Say their names or places, like \"close tabs 2 and 3\" or \"close the YouTube tabs\".".into());
    }
    let b = Names::browser(&obj).filter(|(_, k)| obj.get(*k).is_some_and(|w| matches!(*w, "but" | "and" | "without")))?;
    obj[t.saturating_sub(1)..=t].iter().any(|w| matches!(*w, "keep" | "save" | "lose" | "losing" | "keeping" | "saving")).then(|| {
        format!(
            "I left {0} open. It brings your tabs back next time only when \"Continue where you left off\" is on in its settings; then say \"close {0}\".",
            b.0
        )
    })
}

/// r35a: what is done to a tab, which the rules leave to the AI: none of these is a tab's name.
const DONE_TO: &[&str] = &["mute", "unmute", "pin", "unpin", "duplicate", "bookmark", "refresh", "reload", "share", "group"];

/// r35m: "the last two tabs", "the two on the end", "the top three", "the first 3": the last or the first n tabs, with
/// nothing else said.
fn ends(obj: &[&str], rest: &[&str]) -> Option<TabTo> {
    let k = match rest.iter().copied().filter(|w| !matches!(*w, "end" | "first" | "final" | "at")).collect::<Vec<_>>()[..] {
        [w] => number(&[w])?,
        _ => return None,
    };
    let last = obj.iter().any(|w| matches!(*w, "last" | "final" | "end"));
    let first = obj.iter().any(|w| matches!(*w, "top" | "first"));
    let tabs = match (last, first) {
        (true, false) => vec![TabPick::End(k)],
        (false, true) => (1..=k).map(TabPick::At).collect(),
        _ => return None,
    };
    Some(TabTo::Shut { keep: false, tabs })
}

/// r35a: tabs by place or by what they are about, closed: "close tab 3", "the third tab", "tabs 2 and 3", "the tabs
/// to the right", "the tabs about cats", "all the youtube tabs". `rest`: the words without the tab and front words.
fn shut(obj: &[&str], rest: &[&str], n: &Names) -> Option<TabTo> {
    let many = obj.iter().any(|w| matches!(*w, "tabs" | "all" | "every"));
    let shut = |p: Vec<TabPick>| Some(TabTo::Shut { keep: false, tabs: p });
    // "close tab one": "one" is no front word here.
    if obj.ends_with(&["tab", "one"]) || obj.ends_with(&["number", "one"]) {
        return shut(vec![TabPick::At(1)]);
    }
    let side: Vec<&str> = rest.iter().copied().filter(|w| !matches!(*w, "to" | "of" | "side" | "all" | "every")).collect();
    match side.as_slice() {
        ["right"] if many => return shut(vec![TabPick::Right]),
        ["left"] if many => return shut(vec![TabPick::Left]),
        _ => {}
    }
    if let Some(i) = obj.iter().position(|w| matches!(*w, "about" | "containing" | "mentioning")) {
        let about: Vec<&str> = obj[i + 1..].iter().copied().filter(|w| !matches!(*w, "the" | "my")).collect();
        let s = n.exact(&about).map_or(about.join(" "), |(_, d)| d);
        if about.is_empty() || !many || about.iter().any(|w| lex().plain.iter().any(|p| p == w)) {
            return None;
        }
        return shut(vec![TabPick::Named(s)]);
    }
    // "close all the youtube tabs": every tab of that site, not every tab.
    if many
        && side.len() < rest.len()
        && let Some((What::Site(_), d)) = n.exact(&side)
    {
        return shut(vec![TabPick::Named(d)]);
    }
    // r35o: "last" is a front word, but in "tab 2 and the last one" it is a place: kept for the picks.
    let l = lex();
    let words: Vec<&str> = obj
        .iter()
        .copied()
        .filter(|w| !matches!(*w, "tabs" | "called" | "named") && (*w == "last" || !l.front.iter().any(|f| f == w)))
        .collect();
    let p = picks(&words, n)?;
    p.iter().all(|p| matches!(p, TabPick::At(_) | TabPick::Last)).then_some(TabTo::Shut { keep: false, tabs: p })
}

/// r35a: the tabs said, by "and": "the second one", "the first two", "this", "the mail", "3".
fn picks(words: &[&str], n: &Names) -> Option<Vec<TabPick>> {
    const NUM: &[&str] = &["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    let l = lex();
    let mut out = vec![];
    for g in words.split(|w| matches!(*w, "and" | ",")) {
        let g: Vec<&str> = g
            .iter()
            .copied()
            .filter(|w| !matches!(*w, "the" | "tab" | "tabs" | "for" | "from" | "my" | "ones" | "number"))
            .collect();
        let g = if g.len() > 1 { g.strip_suffix(&["one"]).unwrap_or(&g) } else { &g };
        match g {
            [] => {}
            ["first", k] => out.extend((1..=NUM.iter().position(|x| x == k)? as u8 + 1).map(TabPick::At)),
            ["last"] | ["last", "one"] => out.push(TabPick::Last),
            g if number(g).is_some() => out.push(TabPick::At(number(g)?)),
            g if g.iter().all(|w| l.front.iter().any(|f| f == w)) => out.push(TabPick::This),
            [w] if n.exact(&[w]).is_none()
                && w.chars().count() >= 3
                && w.chars().all(char::is_alphanumeric)
                && !l.plain.iter().any(|p| p == w)
                && !super::lex::common(w) =>
            {
                out.push(TabPick::Named(w.to_string()))
            }
            g => out.push(TabPick::Named(name(g, g, n)?)),
        }
    }
    (!out.is_empty()).then_some(out)
}

/// A tab's real name: its site's or program's ("you to" is YouTube), or one uncommon word right before "tab".
/// r33y: a word said as it is ("mail") stays that word, never the nearest site ("Gmail"); Hands tries near names.
fn name(obj: &[&str], rest: &[&str], n: &Names) -> Option<String> {
    if let Some((What::Site(_) | What::App(_), s)) = n.exact(rest) {
        return Some(s);
    }
    let l = lex();
    let word = match rest {
        [w] if w.chars().count() >= 4
            && w.chars().all(char::is_alphanumeric)
            && !l.plain.iter().any(|p| p == w)
            && obj.windows(2).any(|p| p == [*w, "tab"] || p == ["called", *w] || p == ["named", *w]) =>
        {
            Some(w.to_string())
        }
        _ => None,
    };
    match n.find(rest) {
        _ if word.is_some() => word,
        // r35h: a near name only of words that could be one: "the tab with this page" is not Twitch.
        Some(Ok((What::Site(_) | What::App(_), s))) if !rest.iter().any(|w| matches!(*w, "with" | "for" | "from" | "of")) => {
            Some(s)
        }
        _ => None,
    }
}

fn number(words: &[&str]) -> Option<u8> {
    const NTH: &[&str] = &["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth"];
    const NUM: &[&str] = &["one", "two", "three", "four", "five", "six", "seven", "eight", "nine"];
    match words {
        [w] | ["number", w] => w
            .trim_end_matches(|c: char| c.is_ascii_alphabetic())
            .parse()
            .ok()
            .filter(|k| (1..=99).contains(k))
            .or_else(|| NTH.iter().chain(NUM).position(|x| x == w).map(|i| (i % 9) as u8 + 1)),
        _ => None,
    }
}
