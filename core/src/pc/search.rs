//! Search a site and play on YouTube, without an AI: the site's own search address (`sites.txt`, third column) with
//! the person's own words in it. No other text ever goes in.

use super::lex::Act;
use super::names::{Names, sites};
use super::{Pc, Place, What};

/// Words that alone say no search words: "google it", "play the first video".
const VAGUE: &[&str] = &[
    "it",
    "that",
    "this",
    "them",
    "those",
    "these",
    "one",
    "first",
    "video",
    "result",
    "results",
    "something",
    "stuff",
    "the",
    "thing",
];

/// "search youtube for lofi", "lofi on youtube", "google cats", "maps to dhanmondi", "play lofi".
pub(super) fn order(a: Act, obj: &[&str], n: &Names, last: Option<&What>) -> Option<Pc> {
    let (site, q): (&str, Vec<&str>) = match a {
        Act::Google => ("Google", obj.iter().copied().skip_while(|w| *w == "for").collect()),
        Act::Maps => match n.exact(obj) {
            Some((what, _)) => return Some(Pc::Open { what, place: Place::default() }),
            None => ("Google Maps", obj.to_vec()),
        },
        Act::Play => play(obj, n, last)?,
        _ => named(obj, n).or_else(|| Some((after_open(last)?, obj.iter().copied().skip_while(|w| *w == "for").collect())))?,
    };
    let template = sites().iter().find(|s| s.name == site)?.search.as_ref()?;
    // Banglish "google e search koro ...": the words before the query.
    let q: Vec<&str> =
        q.into_iter().filter(|w| *w != ",").skip_while(|w| matches!(*w, "e" | "search" | "koro" | "khujo" | "for")).collect();
    // "find my latest repo", "search my emails": the person's own things need the AI, not a public search.
    if q.iter().any(|w| matches!(*w, "my" | "mine" | "our" | "amar")) {
        return None;
    }
    // "google it", "search google for that": what "it" is needs the AI.
    if q.iter().all(|w| VAGUE.contains(w)) {
        return None;
    }
    let words = encode(&q.join(" "));
    // r35d: Spotify installed: its own search by its own address, in the app.
    let address = match site == "Spotify" && matches!(n.exact(&["spotify"]), Some((What::App(_), _))) {
        true => format!("spotify:search:{}", words.replace('+', "%20")),
        false => template.replace("%s", &words),
    };
    (!q.is_empty() && q.len() <= 10).then(|| Pc::Open { what: What::Site(address), place: Place::default() })
}

/// The site the words name and the words to search for: "<site> for <q>", "<site> <q>", "<q> on <site>",
/// "<site> e <q>" (Bangla).
fn named<'a>(obj: &[&'a str], n: &Names) -> Option<(&'static str, Vec<&'a str>)> {
    let found = |w: &[&str], near: bool| if near { n.find(w)?.ok() } else { n.exact(w) };
    let site = |w: &[&str], near: bool| match found(w, near)? {
        (What::Site(a), _) => sites().iter().find(|s| s.address == a && s.search.is_some()).map(|s| s.name.as_str()),
        // r36a: "search spotify sleep sounds" with Spotify installed: its search, as "play ... on spotify".
        (What::App(a), _) if a == "Spotify" => Some("Spotify"),
        _ => None,
    };
    // A name heard near only where the words say it is the site: "search you to for cats", "cats on you to".
    let obj = obj.strip_prefix(&["in"]).or_else(|| obj.strip_prefix(&["on"])).unwrap_or(obj);
    // r39zb: "search my gmail for the invoice": their own site, named exactly ("my emails" stays the AI's). With "my"
    // before it a short name is not near enough below.
    if let ["my", own @ ..] = obj
        && let Some(k) = own.iter().position(|w| *w == "for")
        && let Some(s) = site(&own[..k], false)
    {
        return Some((s, own[k + 1..].to_vec()));
    }
    for k in (1..=obj.len().min(3)).rev() {
        if let Some(s) = site(&obj[..k], obj.get(k) == Some(&"for")) {
            let q = &obj[k..];
            let q = q.strip_prefix(&["for"]).or_else(|| q.strip_prefix(&["e"])).unwrap_or(q);
            return Some((s, q.to_vec()));
        }
    }
    let i = obj.iter().rposition(|w| matches!(*w, "on" | "in" | "at" | "from"))?;
    let q = obj[..i].strip_prefix(&["for"]).unwrap_or(&obj[..i]);
    Some((site(&obj[i + 1..], true)?, q.to_vec()))
}

/// "open youtube and search for lofi": the site just opened, when it has a search.
fn after_open(last: Option<&What>) -> Option<&'static str> {
    let Some(What::Site(a)) = last else { return None };
    sites().iter().find(|s| s.address == *a && s.search.is_some()).map(|s| s.name.as_str())
}

/// What to play on YouTube: the words, without "on youtube". Not a game, a program, or plans ("play minecraft with
/// my friends tonight"), and not after another app was opened ("open spotify and play my liked songs").
fn play<'a>(obj: &[&'a str], n: &Names, last: Option<&What>) -> Option<(&'static str, Vec<&'a str>)> {
    const NOT: &[&str] = &[
        "with",
        "tonight",
        "today",
        "tomorrow",
        "later",
        "friends",
        "game",
        "games",
        "again",
        "it",
        "this",
        "that",
        "music",
        "something",
        "anything",
        "next",
        "previous",
        "liked",
        "playlist",
        "video",
        "videos",
        "song",
        // r33x: "play pause", "play or pause" is the media key.
        "pause",
        "or",
        // r36a: what played before: "play the song that was playing earlier" needs the AI.
        "was",
        "were",
        "earlier",
        "yesterday",
        "before",
    ];
    // Where it plays: YouTube, unless the words or the program just opened name Spotify, YouTube Music, Netflix,
    // SoundCloud or Prime Video.
    let site = |w: &What| match w {
        What::Site(a) if a.contains("music.youtube") => Some("YouTube Music"),
        What::Site(a) if a.contains("youtube") => Some("YouTube"),
        What::Site(a) if a.contains("netflix") => Some("Netflix"),
        What::Site(a) if a.contains("spotify") => Some("Spotify"),
        // The app, or a window titled as the place ("Netflix" open in a tab): the same place.
        What::App(a) => ["YouTube Music", "YouTube", "Netflix", "Spotify", "SoundCloud", "Prime Video"]
            .into_iter()
            .find(|p| a.trim().eq_ignore_ascii_case(p)),
        What::Site(a) if a.contains("soundcloud") => Some("SoundCloud"),
        What::Site(a) if a.contains("primevideo") => Some("Prime Video"),
        _ => None,
    };
    let mut at = match last {
        Some(w) => Some(site(w)?),
        None => None,
    };
    let mut q: Vec<&str> = obj.iter().copied().skip_while(|w| matches!(*w, "some" | "me" | "the")).collect();
    let mut said = false;
    if let Some(i) = q.iter().rposition(|w| matches!(*w, "on" | "in" | "from")) {
        at = Some(site(&n.find(&q[i + 1..])?.ok()?.0)?);
        q.truncate(i);
        said = true;
    } else if let Some(k) = (1..=2.min(q.len().saturating_sub(1)))
        .rev()
        .find(|&k| n.exact(&q[q.len() - k..]).is_some_and(|(w, _)| site(&w).is_some()))
    {
        // "play ed sheeran youtube music": the place named at the end with no "on".
        at = n.exact(&q[q.len() - k..]).and_then(|(w, _)| site(&w));
        q.truncate(q.len() - k);
    }
    if q.iter().all(|w| VAGUE.contains(w)) {
        return None;
    }
    // r35a: with the place said, a program's name is a title: "play the office on netflix".
    let named = !said && n.exact(&q).is_some();
    // "play music", "play this song" are no search; "play relaxing piano music", "play kill this love" and "play end
    // game by taylor swift" are: a word that only points or says the kind counts only with no other word.
    const KIND: &[&str] = &["it", "this", "that", "music", "song", "video", "videos"];
    // "play it cool", "play that again": the first word points at something, no title.
    let points = matches!(q.first(), Some(&("it" | "this" | "that")));
    let only_kind = points || q.iter().all(|w| KIND.contains(w) || VAGUE.contains(w) || matches!(*w, "a" | "an"));
    let game = |w: &&str| matches!(*w, "game" | "games") && !q.contains(&"by");
    // "play yesterday by the beatles" is a title; "play the song that was playing earlier" is not.
    let titled = |w: &&str| matches!(*w, "was" | "were" | "earlier" | "yesterday" | "before") && q.contains(&"by");
    let generic = |w: &&str| NOT.contains(w) && !KIND.contains(w) && !matches!(*w, "game" | "games") && !titled(w) || game(w);
    (!q.is_empty() && q.len() <= 6 && !named && !only_kind && !q.iter().any(generic)).then(|| (at.unwrap_or("YouTube"), q))
}

/// The words for an address: letters and digits kept, a space as "+", the rest as %XX.
fn encode(q: &str) -> String {
    q.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => (b as char).to_string(),
            b' ' => "+".into(),
            b => format!("%{b:02X}"),
        })
        .collect()
}
