//! One verb and the words it acts on, as orders: programs, windows, the browsers, everything.

use super::lex::{Act, at, lex};
use super::names::{Names, Two};
use super::{Pc, Place, TabTo, What, WindowTo};

type Got = Option<Result<Vec<Pc>, Two>>;

/// The orders of one verb; `prev` is the order just before, in the same words.
pub(super) fn order(a: Act, obj: &[&str], n: &Names, last: Option<&What>, prev: Option<&Pc>) -> Got {
    // A search keeps "my": the person's own things are not searched in public.
    let search = matches!(a, Act::Search | Act::Google | Act::Play | Act::Maps);
    let mut obj: Vec<&str> =
        obj.iter().copied().filter(|w| !matches!(*w, "the" | "a" | "an") && (search || *w != "my")).collect();
    // "discord or telegram, whichever": a choice is the AI's.
    if obj.contains(&"or") || obj.contains(&"whichever") {
        return None;
    }
    if search {
        let prev = prev.and_then(|p| if let Pc::Open { what, .. } = p { Some(what) } else { None });
        return super::search::order(a, &obj, n, prev.or(last)).map(|p| Ok(vec![p]));
    }
    // "in a new tab" at the end of an open is the browser's own way.
    if obj.ends_with(&["in", "new", "tab"]) && obj.len() > 3 {
        obj.truncate(obj.len() - 3);
    } else if obj.iter().any(|w| matches!(*w, "tab" | "tabs")) {
        return super::tab::order(a, &obj, n).map(Ok);
    }
    if obj == ["desktop"] && matches!(a, Act::Open | Act::Go | Act::Front | Act::Win(WindowTo::Smallest)) {
        return Some(Ok(vec![desktop()]));
    }
    let force = match lex().force.iter().find(|f| obj.len() > f.len() && at(&obj[obj.len() - f.len()..], f).is_some()) {
        Some(f) => {
            obj.truncate(obj.len() - f.len());
            true
        }
        None => false,
    };
    let one = |r: Result<Pc, Two>| Some(r.map(|p| vec![p]));
    match a {
        Act::Move => {
            let (to, rest) = direction(&obj)?;
            one(what(a, rest, n, last)?.map(|w| Pc::Window { what: w, to }))
        }
        // r33q: "switch to youtube": a site opens (in a tab); a program comes to the front, started when it does not run.
        Act::Front => one(what(a, &obj, n, last)?.map(|w| match w {
            What::Site(_) => Pc::Open { what: w, place: Place::default() },
            w => Pc::Window { what: w, to: WindowTo::Front },
        })),
        // "minimize" alone: the window in front.
        Act::Win(to) if obj.is_empty() => Some(Ok(vec![Pc::Window { what: What::This, to }])),
        Act::Win(to) => one(group(&obj, n).map(Ok).or_else(|| what(a, &obj, n, last))?.map(|w| Pc::Window { what: w, to })),
        Act::Close | Act::Kill | Act::Stop | Act::Off => close(a, &obj, n, last, force),
        Act::Restart => match what(a, &obj, n, last)? {
            Ok(w @ What::App(_)) => Some(Ok(vec![Pc::Close { what: w.clone(), force: false }, open_it(w)])),
            _ => None,
        },
        Act::Keep => None,
        // r35t: "go back to chrome", "go to discord": a program comes to the front (started when it does not run),
        // never a second copy. A site still opens.
        Act::Go => one(super::open::open(&obj, n, last, false)?.map(|p| match p {
            Pc::Open { what: w @ What::App(_), place } if place == Place::default() => {
                Pc::Window { what: w, to: WindowTo::Front }
            }
            p => p,
        })),
        _ => one(super::open::open(&obj, n, last, false)?),
    }
}

fn open_it(what: What) -> Pc {
    Pc::Open { what, place: Default::default() }
}

/// "show the desktop": every window made smallest.
fn desktop() -> Pc {
    Pc::Window { what: What::Everything { but: vec![] }, to: WindowTo::Smallest }
}

/// Close, end task, stop, turn off. "stop" and "turn off" only for a program or the browsers: "turn off the wifi"
/// is never one, and "stop it" is the Stop of our own work.
fn close(a: Act, obj: &[&str], n: &Names, last: Option<&What>, force: bool) -> Got {
    let force = force || a == Act::Kill;
    // r33u: "turn off the camera" is the call's video, not the Camera app.
    if matches!(a, Act::Stop | Act::Off) && obj.iter().any(|w| matches!(*w, "camera" | "cam" | "webcam" | "mic" | "microphone")) {
        return None;
    }
    // r35a: "close all", "quit all": every program, each as its own X closes it.
    let all = (obj == ["all"] && matches!(a, Act::Close)).then(|| What::Everything { but: vec![] });
    if let Some(w) = all.or_else(|| group(obj, n)) {
        return (!matches!((a, &w), (Act::Stop | Act::Off, What::Everything { .. })))
            .then(|| Ok(vec![Pc::Close { what: w, force }]));
    }
    // A site is closed where it is shown: its tab.
    if let Some(Ok((What::Site(_), s))) = n.find(obj)
        && matches!(a, Act::Close | Act::Kill)
    {
        return Some(Ok(vec![Pc::Tab { to: TabTo::CloseNamed(s), browser: None }]));
    }
    let w = match what(a, obj, n, last)? {
        Ok(w) => w,
        Err(two) => return Some(Err(two)),
    };
    let fits = match a {
        Act::Stop | Act::Off => matches!(w, What::App(_) | What::Browsers),
        _ => !matches!(w, What::Site(_)),
    };
    fits.then(|| Ok(vec![Pc::Close { what: w, force }]))
}

/// "this app", "the window that is open", "it", or a name.
pub(super) fn what(a: Act, obj: &[&str], n: &Names, last: Option<&What>) -> Option<Result<What, Two>> {
    if matches!(obj, ["it" | "that" | "them"]) {
        return match (a, last) {
            (Act::Stop | Act::Open | Act::Go | Act::Reopen, _) => None,
            // "close it" with nothing named before: the AI looks first.
            (_, w) => w.cloned().map(Ok),
        };
    }
    // r36a: "i quit", "i close": the person, not a window; a word must point ("this", "one", "window").
    let glue = |w: &&str| matches!(*w, "i" | "am" | "i'm" | "was" | "is" | "in" | "on" | "now" | "which" | "the" | "just");
    if !obj.is_empty() && obj.iter().all(|w| lex().front.iter().any(|f| f == w)) && !obj.iter().all(glue) {
        return (!matches!(a, Act::Open | Act::Go | Act::Reopen | Act::Restart)).then_some(Ok(What::This));
    }
    Some(n.find(obj)?.map(|(w, _)| w))
}

/// The name to keep in "close everything except Discord".
pub(super) fn name(n: &Names, words: &[&str]) -> Option<String> {
    let words: Vec<&str> = words.iter().copied().filter(|w| !matches!(*w, "the" | "my")).collect();
    n.find(&words)?.ok().map(|(_, s)| s)
}

/// "all the browsers", "everything except Discord".
fn group(obj: &[&str], n: &Names) -> Option<What> {
    // "every browser i have open", "all the apps that are running".
    const OPEN: &[&str] = &["of", "open", "running", "opened", "i", "have", "that", "are", "currently", "got"];
    let w: Vec<&str> = obj.iter().copied().filter(|w| !OPEN.contains(w)).collect();
    if matches!(w.as_slice(), ["all" | "every" | "both", "browsers" | "browser"] | ["browsers"]) {
        return Some(What::Browsers);
    }
    let rest = match w.as_slice() {
        ["everything", rest @ ..] => rest,
        [
            "all" | "every",
            "apps" | "app" | "windows" | "window" | "programs" | "program" | "applications" | "tasks" | "task" | "processes",
            rest @ ..,
        ] => rest,
        ["all", rest @ ..] if !rest.is_empty() => rest,
        _ => return None,
    };
    let names = match rest {
        [] if w[0] != "all" || w.len() > 1 => return Some(What::Everything { but: vec![] }),
        ["except" | "but" | "besides" | "save", "for", rest @ ..] | ["except" | "but" | "besides" | "save", rest @ ..] => rest,
        ["apart" | "other", "from" | "than", rest @ ..] => rest,
        _ => return None,
    };
    Some(What::Everything { but: vec![name(n, names)?] })
}

/// "to the front", "to the left", "on the right side": where a window goes, and the words before.
pub(super) fn direction<'a, 'b>(obj: &'b [&'a str]) -> Option<(WindowTo, &'b [&'a str])> {
    let mut end = obj.len();
    // r33y: "to the next screen", "on my other monitor".
    if end > 1 && matches!(obj[end - 1], "screen" | "monitor" | "display") && matches!(obj[end - 2], "next" | "other" | "second")
    {
        end -= 2;
        while end > 0 && matches!(obj[end - 1], "to" | "on" | "the" | "onto") {
            end -= 1;
        }
        return Some((WindowTo::NextScreen, &obj[..end]));
    }
    while end > 0 && matches!(obj[end - 1], "side" | "half" | "of" | "screen") {
        end -= 1;
    }
    let to = match *obj[..end].last()? {
        "front" | "forward" => WindowTo::Front,
        "left" => WindowTo::Left,
        "right" => WindowTo::Right,
        _ => return None,
    };
    end -= 1;
    while end > 0 && matches!(obj[end - 1], "to" | "on" | "the" | "up") {
        end -= 1;
    }
    Some((to, &obj[..end]))
}

/// Words with no verb that are still an order: a known name alone ("discord"), "desktop", "new tab", "tab five",
/// "discord to the front", "netflix on edge personal".
pub(super) fn bare(c: &[&str], n: &Names) -> Option<Vec<Pc>> {
    let c: Vec<&str> = c.iter().copied().filter(|w| !matches!(*w, "the" | "my" | "a" | "an")).collect();
    if c == ["desktop"] {
        return Some(vec![desktop()]);
    }
    // "new tab in edge": the browser named at the end does not count.
    let browser = c.iter().rposition(|w| matches!(*w, "in" | "on")).filter(|&i| Names::browser(&c[i + 1..]).is_some());
    // "add a tab" is a new one; "add a tab group" is not.
    if c[..browser.unwrap_or(c.len())] == ["add", "tab"] {
        return super::tab::order(Act::Go, &[&["new"], &c[1..]].concat(), n);
    }
    if c.contains(&"tab") && browser.unwrap_or(c.len()) <= 3 {
        return super::tab::order(Act::Go, &c, n);
    }
    if let Some((to, rest)) = direction(&c)
        && !rest.is_empty()
    {
        return Some(vec![Pc::Window { what: n.exact(rest)?.0, to }]);
    }
    super::open::open(&c, n, None, true)?.ok().map(|p| vec![p])
}
