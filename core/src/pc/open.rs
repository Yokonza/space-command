//! Open a program or site, in a browser and profile if named.

use super::names::{Names, Two};
use super::near::squash;
use super::{Pc, Place, What};

// "e" is Banglish "in": "chrome work e github".
const WHERE: &[&str] = &["in", "on", "with", "using", "inside", "as", "e"];
const PROFILE: &[&str] =
    &["profile", "account", "that's", "thats", "whose", "which", "name", "named", "called", "is", "user", "my", "the", "of"];

/// "youtube in my chrome profile light8bb", "netflix on edge personal", "chrome as work", "my other chrome profile",
/// "the work profile in chrome". `strict`: names only as said, for words with no verb.
pub(super) fn open(obj: &[&str], n: &Names, last: Option<&What>, strict: bool) -> Option<Result<Pc, Two>> {
    let find = |w: &[&str]| if strict { n.exact(w).map(Ok) } else { n.find(w) };
    let go = |what, place| Pc::Open { what, place };
    if matches!(obj, ["it" | "that" | "them"]) {
        return Some(Ok(go(last?.clone(), Place::default())));
    }
    if let Some((rest, private, window)) = how(obj) {
        return own_window(&rest, n, strict, private, window).map(Ok);
    }
    if let Some(p) = here(obj, &find) {
        return Some(Ok(p));
    }
    for i in 1..obj.len() {
        if WHERE.contains(&obj[i])
            && let Some(place) = place(&obj[i + 1..], n)
            // Only a site opens in a browser or profile: "visual studio code in the work profile" is not an order.
            // r35a: a program that is a site too opens as the site there: "discord in the browser".
            && let Some(found) = find(&obj[..i]).and_then(|f| match f {
                Ok((What::App(_), _)) => n.site(&obj[..i]).map(Ok),
                f => Some(f.map(|(what, _)| what)),
            })
        {
            return Some(found.map(|what| go(what, place)));
        }
        // Banglish puts the place first: "chrome work e github".
        if obj[i] == "e"
            && let Some(place) = place(&obj[..i], n)
            && let Some(Ok((what @ What::Site(_), _))) = find(&obj[i + 1..])
        {
            return Some(Ok(go(what, place)));
        }
    }
    if let Some(p) = profile(obj, n) {
        return Some(Ok(p));
    }
    // r35a: "the discord website".
    if let [name @ .., "website" | "site" | "web"] = obj
        && let Some(what) = n.site(name)
    {
        return Some(Ok(go(what, Place::default())));
    }
    match find(obj) {
        Some(found) => Some(found.map(|(what, _)| go(what, Place::default()))),
        // r35a: a browser profile's name alone: "open light8bb".
        None => {
            let (b, p) = n.profile(None, obj).filter(|(_, p)| squash(p) == squash(&obj.concat()))?;
            Some(Ok(go(n.browser_app(&b), Place { browser: Some(b), profile: Some(p), ..Default::default() })))
        }
    }
}

/// r35a: "in incognito", "a private window", "inprivate", "in a new window", "in a new chrome window": the words
/// without them, and whether private and a window of its own. None: no such words.
fn how<'a>(obj: &[&'a str]) -> Option<(Vec<&'a str>, bool, bool)> {
    const NOUN: &[&str] = &["window", "mode", "tab", "browsing", "browser"];
    let (mut w, mut private, mut window) = (obj.to_vec(), false, false);
    let mut i = 0;
    while i < w.len() {
        let next = w.get(i + 1).copied();
        let browser_window = || Names::browser(&w[i + 1..]).is_some_and(|(_, k)| w.get(i + 1 + k) == Some(&"window"));
        match w[i] {
            "incognito" | "inprivate" | "privately" => private = true,
            // r35p: "a private youtube window": the noun after the site goes too.
            "private" if next.is_none_or(|x| NOUN.contains(&x)) || w.get(i + 2).is_some_and(|x| NOUN.contains(x)) => {
                private = true;
                if next.is_some_and(|x| !NOUN.contains(&x)) {
                    w.remove(i + 2);
                }
            }
            "new" | "separate" if next == Some("window") || browser_window() => window = true,
            _ => {
                i += 1;
                continue;
            }
        }
        w.remove(i);
        match w.get(i) {
            // "a private window with youtube": the site after "with".
            Some(x) if NOUN.contains(x) => {
                w.remove(i);
                if w.get(i).is_some_and(|x| matches!(*x, "with" | "for" | "showing")) {
                    w.remove(i);
                }
            }
            _ => {
                if let Some((_, k)) = Names::browser(&w[i..])
                    && w.get(i + k) == Some(&"window")
                {
                    w.remove(i + k);
                }
            }
        }
        // "in incognito": the "in" goes too, unless a browser follows ("in a new chrome window").
        if i > 0 && WHERE.contains(&w[i - 1]) && Names::browser(&w[i..]).is_none() {
            w.remove(i - 1);
            i -= 1;
        }
    }
    (private || window).then_some((w, private, window))
}

/// A site, or a browser, in a private window or a new one; in the browser and profile named.
fn own_window(rest: &[&str], n: &Names, strict: bool, private: bool, window: bool) -> Option<Pc> {
    let rest = rest.strip_prefix(&["in"]).or_else(|| rest.strip_prefix(&["on"])).unwrap_or(rest);
    // "new window", "private window" alone: Hands' own keys in the browser in front (`hands/src/instant.rs`).
    let mut found = match rest {
        [] => return None,
        r if Names::browser(r).is_some_and(|(_, k)| k == r.len()) => {
            let b = Names::browser(r)?.0;
            Pc::Open { what: n.browser_app(b), place: Place { browser: Some(b.into()), ..Default::default() } }
        }
        r => open(r, n, None, strict)?.ok()?,
    };
    let Pc::Open { what, place } = &mut found else { return None };
    // Only a site or a browser opens in a window of its own: "notepad in incognito" is not an order.
    let browser = place.browser.is_some() || matches!(what, What::Browsers);
    if !(matches!(what, What::Site(_)) || browser) {
        return None;
    }
    place.private = private;
    place.window = window;
    Some(found)
}

/// r33o: "youtube in the chrome i have open", "in my open chrome", "in this browser", "here", "in the same window": a
/// site in the browser window in front (or last in front), its own profile, a new tab (`profile: "here"`).
fn here<F>(obj: &[&str], find: &F) -> Option<Pc>
where
    F: Fn(&[&str]) -> Option<Result<(What, String), Two>>,
{
    const WORDS: &[&str] = &[
        "this",
        "that",
        "that's",
        "thats",
        "one",
        "is",
        "i",
        "im",
        "i'm",
        "have",
        "has",
        "got",
        "open",
        "opened",
        "already",
        "running",
        "same",
        "current",
        "existing",
        "window",
        "browser",
        "tab",
        "here",
        "which",
        "using",
        "use",
        "now",
        "currently",
    ];
    const MARK: &[&str] = &["open", "opened", "running", "this", "same", "current", "existing", "here", "using", "use"];
    let (site, rest) = match obj.iter().position(|w| WHERE.contains(w) && *w != "as" && *w != "e") {
        Some(i) => (&obj[..i], &obj[i + 1..]),
        None if obj.last() == Some(&"here") => (&obj[..obj.len() - 1], &obj[obj.len() - 1..]),
        None => return None,
    };
    let browser = (0..rest.len()).find_map(|i| Names::browser(&rest[i..]).map(|(b, k)| (b, i, k)));
    let other = rest.iter().enumerate().filter(|(i, _)| browser.is_none_or(|(_, at, k)| *i < at || *i >= at + k));
    if !rest.iter().any(|w| MARK.contains(w)) || !other.clone().all(|(_, w)| WORDS.contains(w)) {
        return None;
    }
    let Some(Ok((what @ What::Site(_), _))) = find(site) else { return None };
    Some(Pc::Open {
        what,
        place: Place { browser: browser.map(|b| b.0.to_string()), profile: Some("here".into()), ..Default::default() },
    })
}

/// A browser opened in a profile: the browser and the profile's name anywhere in the words.
fn profile(obj: &[&str], n: &Names) -> Option<Pc> {
    let b = (0..obj.len()).find_map(|i| Names::browser(&obj[i..]).map(|(b, k)| (b, i, k)));
    let rest: Vec<&str> = obj
        .iter()
        .enumerate()
        .filter(|(i, w)| b.is_none_or(|(_, at, k)| *i < at || *i >= at + k) && !WHERE.contains(w) && !PROFILE.contains(w))
        .map(|(_, w)| *w)
        .collect();
    let said = obj.contains(&"profile") || obj.contains(&"as");
    if rest.is_empty() || !(said || b.is_some()) {
        return None;
    }
    let browser = b.map(|(b, ..)| b.to_string());
    let place = match rest.as_slice() {
        ["other" | "another" | "second"] if said => {
            Place { browser: browser.clone(), profile: Some("other".into()), ..Default::default() }
        }
        _ => {
            // A profile Hands does not list yet is one or two words that say nothing else ("as be so kind" is none).
            let raw = said && rest.len() <= 2 && !rest.iter().any(|w| super::lex::common(w));
            let (pb, p) = n
                .profile(browser.as_deref(), &rest)
                .or_else(|| raw.then(|| (browser.clone(), rest.join(" "))).and_then(|(b, p)| Some((b?, p))))?;
            Place { browser: Some(pb), profile: Some(p), ..Default::default() }
        }
    };
    Some(Pc::Open { what: n.browser_app(place.browser.as_deref()?), place })
}

/// "my chrome profile that's name is light8bb", "edge", "edge personal", "light8bb": a browser, a profile, or both.
fn place(words: &[&str], n: &Names) -> Option<Place> {
    let words: Vec<&str> = words.iter().copied().filter(|w| !matches!(*w, "my" | "the" | "a")).collect();
    // r35a: "in the browser", "on the web": the browser used last.
    if matches!(words.as_slice(), ["browser"] | ["web"] | ["web", "browser"] | ["internet"]) {
        return Some(Place::default());
    }
    let (browser, k) = match Names::browser(&words) {
        Some((b, k)) => (Some(b), k),
        None => (None, 0),
    };
    let rest: Vec<&str> = words[k..].iter().copied().filter(|w| !PROFILE.contains(w)).collect();
    if rest.is_empty() {
        return browser.map(|b| Place { browser: Some(b.into()), ..Default::default() });
    }
    match n.profile(browser, &rest) {
        Some((b, p)) => Some(Place { browser: Some(b), profile: Some(p), ..Default::default() }),
        // A profile nobody has, with no browser named: Hands says there is none, and no other one opens (r39f).
        None => (words.contains(&"profile")
            && (browser.is_some() || rest.len() <= 2 && !rest.iter().any(|w| super::lex::common(w))))
        .then(|| Place { browser: browser.map(Into::into), profile: Some(rest.join(" ")), ..Default::default() }),
    }
}
