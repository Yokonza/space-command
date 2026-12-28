//! Names heard wrong: "you to" is YouTube, "disk cord" Discord. Letters and a rough sound key decide, and only a
//! clear winner counts; two as near are asked about.

/// Lowercase letters and digits only: "You Tube" and "youtube" are one name.
/// Bangla letters count by sound: "স্পটিফাই" is spotify.
pub(super) fn squash(s: &str) -> String {
    let keep = |s: &str| s.chars().filter(|c| c.is_alphanumeric()).flat_map(char::to_lowercase).collect();
    match s.chars().any(|c| ('\u{0980}'..='\u{09FF}').contains(&c)) {
        true => keep(&super::bangla::latin(s)),
        false => keep(s),
    }
}

/// Letters to add, drop or change to turn one word into the other.
pub(super) fn dist(a: &str, b: &str) -> usize {
    let b: Vec<char> = b.chars().collect();
    let mut row: Vec<usize> = (0..=b.len()).collect();
    for (i, x) in a.chars().enumerate() {
        let mut prev = row[0];
        row[0] = i + 1;
        for (j, y) in b.iter().enumerate() {
            let next = (prev + usize::from(x != *y)).min(row[j] + 1).min(row[j + 1] + 1);
            prev = row[j + 1];
            row[j + 1] = next;
        }
    }
    row[b.len()]
}

/// A rough sound key: letters that sound alike as one, vowels after the first letter dropped ("claude" and "cloud"
/// are both "kld").
fn key(s: &str) -> String {
    // r36r: "tion" and "sion" sound "shun": "no shun" is Notion.
    let s = squash(s)
        .replace("tion", "sn")
        .replace("sion", "sn")
        .replace('x', "ks")
        .replace("ph", "f")
        .replace("ck", "k")
        .replace("sh", "s")
        .replace("th", "t");
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        let c = match c {
            'c' | 'q' | 'g' => 'k',
            'z' => 's',
            'v' => 'f',
            _ => c,
        };
        if (i > 0 && "aeiouyhw".contains(c)) || out.ends_with(c) {
            continue;
        }
        out.push(c);
    }
    out
}

/// How far the heard words are from a name; None when too far to be it. A short name must be heard exactly; a
/// longer one may be two letters off, or sound alike ("cloud" and "claude", "you to" and "youtube").
fn score(heard: &str, name: &str) -> Option<usize> {
    let (h, l) = (heard.chars().count(), name.chars().count());
    let limit = if l < 5 { 0 } else { (l / 3).clamp(1, 2) };
    // Too many letters off for any rule below: no need to compare, or to make the sound keys (the slow part).
    if h.abs_diff(l) > limit + 1 {
        return None;
    }
    let d = dist(heard, name);
    if d == 0 || d > limit + 1 || h < 4 {
        return (d <= limit).then_some(d);
    }
    // Sounding alike counts for one letter more, and only for a name with three or more sounds.
    let (a, b) = (key(heard), key(name));
    // A name more letters off than allowed must sound the same, or as its start ("you to" is YouTube, "stress" is
    // not Stripe).
    let k = dist(&a, &b);
    let sound = b.len() >= 3 && ((k == 0 || b.starts_with(&a)) && d <= limit + 1 || k <= 1 && d <= limit);
    let d = if sound { d.min(k + 1) } else { d };
    (d <= limit).then_some(d)
}

/// r36r: words that each name a letter, said one by one ("oh bee ess", "vee ell see", "o b s"): the letters, two or
/// more. Only a name that is really there may take them, so "see you later" stays words.
pub(super) fn letters(words: &[&str]) -> Option<String> {
    const NAMES: &[(&str, char)] = &[
        ("ay", 'a'),
        ("bee", 'b'),
        ("be", 'b'),
        ("see", 'c'),
        ("sea", 'c'),
        ("cee", 'c'),
        ("dee", 'd'),
        ("ee", 'e'),
        ("ef", 'f'),
        ("eff", 'f'),
        ("gee", 'g'),
        ("jee", 'g'),
        ("aitch", 'h'),
        ("eye", 'i'),
        ("jay", 'j'),
        ("kay", 'k'),
        ("el", 'l'),
        ("ell", 'l'),
        ("em", 'm'),
        ("en", 'n'),
        ("oh", 'o'),
        ("pee", 'p'),
        ("pea", 'p'),
        ("cue", 'q'),
        ("queue", 'q'),
        ("are", 'r'),
        ("ar", 'r'),
        ("es", 's'),
        ("ess", 's'),
        ("tee", 't'),
        ("tea", 't'),
        ("you", 'u'),
        ("vee", 'v'),
        ("ex", 'x'),
        ("why", 'y'),
        ("zee", 'z'),
        ("zed", 'z'),
    ];
    let one = |w: &str| match w.len() {
        1 => w.chars().next().filter(char::is_ascii_lowercase),
        _ => NAMES.iter().find(|(n, _)| *n == w).map(|(_, c)| *c),
    };
    (words.len() > 1).then(|| words.iter().map(|w| one(w)).collect::<Option<String>>()).flatten()
}

/// r36q: the person's words hold this name, maybe misheard: one to three words in a row near it ("you to",
/// "telly gram"), a word near one of its own ("the map site": Google Maps), or its letters ("vs code"). An AI's target
/// that none of the words is near was not said ("open the project": Google Chrome).
pub fn spoken(text: &str, name: &str) -> bool {
    heard_in(text, name, true)
}

/// r36q: the whole name is in the words, maybe misheard ("pin interest", "get hub"), never only a start of it.
pub fn whole(text: &str, name: &str) -> bool {
    heard_in(text, name, false)
}

fn heard_in(text: &str, name: &str, parts_too: bool) -> bool {
    const PLAIN: &[&str] = &["google", "microsoft", "desktop", "studio", "adobe", "app", "the", "web"];
    // Bangla letters spelled in Latin differ too much to judge: never stopped for that.
    if text.chars().any(|c| ('\u{0980}'..='\u{09FF}').contains(&c)) {
        return true;
    }
    let w: Vec<String> = super::lex::tokens(text).into_iter().map(|t| squash(&t.0)).filter(|x| !x.is_empty()).collect();
    // The words as said, and with each letter's name as the letter ("bee cash" is "b cash": bKash).
    let raw: Vec<String> = text.split_whitespace().map(squash).filter(|x| !x.is_empty()).collect();
    let lettered: Vec<String> =
        raw.iter().map(|x| letters(&[x.as_str(), "a"]).map_or(x.clone(), |l| l[..1].to_string())).collect();
    let near = |w: &[String], n: &str| (1..=3).any(|k| w.windows(k).any(|r| score(&r.concat(), n).is_some()));
    let runs = |n: &str| near(&w, n) || near(&lettered, n);
    let spelled = (2..=4).any(|k| {
        raw.windows(k).any(|r| {
            letters(&r.iter().map(String::as_str).collect::<Vec<_>>())
                .is_some_and(|l| name.split_whitespace().any(|p| squash(p) == l))
        })
    });
    let parts: Vec<String> = name.split_whitespace().map(squash).filter(|x| !x.is_empty()).collect();
    let word = |p: &String| {
        w.contains(p)
            || (p.len() > 2
                && !PLAIN.contains(&p.as_str())
                && (runs(p) || w.iter().any(|x| x.starts_with(p.as_str()) || (x.len() > 2 && p.starts_with(x.as_str())))))
    };
    // Its letters: "vs code", "vscode", "ae".
    let letters = |all: bool| -> String {
        parts
            .iter()
            .filter(|p| all || !PLAIN.contains(&p.as_str()))
            .filter_map(|p| p.chars().next())
            .filter(|c| c.is_alphabetic())
            .collect()
    };
    let short = |x: &String| {
        [letters(true), letters(false)]
            .iter()
            .any(|l| l.len() > 1 && x.len() > 1 && (l.starts_with(x.as_str()) || x.starts_with(l.as_str())))
    };
    spelled
        || squash(text).contains(&squash(name))
        || runs(&squash(name))
        || (parts_too && (parts.iter().any(word) || w.iter().any(short)))
}

pub(super) enum Near<T> {
    One(T),
    Two(T, T),
}

/// The one target whose name is nearest the heard words; two as near: both. `names` are (squashed name, target).
pub(super) fn nearest<T: Clone + PartialEq>(heard: &str, names: &[(String, T)]) -> Option<Near<T>> {
    let mut best: Vec<(usize, &T)> = names.iter().filter_map(|(n, t)| Some((score(heard, n)?, t))).collect();
    best.sort_by_key(|b| b.0);
    let (d, first) = *best.first()?;
    match best.iter().find(|(_, t)| *t != first) {
        Some((e, other)) if *e <= d => Some(Near::Two(first.clone(), (*other).clone())),
        _ => Some(Near::One(first.clone())),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    /// r36q: letters said one by one name a program; the AI's own pick from other words does not.
    fn letters_said_one_by_one() {
        assert!(super::spoken("exit oh bee ess", "OBS Studio"));
        assert!(!super::spoken("exit oh bee ess", "ESPN"));
        assert!(!super::spoken("open the project", "Google Chrome"));
        // The whole name, maybe misheard: "pin interest" is Pinterest; "good" is not Goodreads.
        assert!(super::whole("show me the pin interest page", "Pinterest"));
        assert!(!super::whole("send ammu good night", "Goodreads"));
        assert!(!super::whole("paste what i copied", "WhatsApp"));
        let k = super::super::Known { programs: vec!["OBS Studio".into()], profiles: vec![], windows: vec![] };
        assert!(matches!(super::super::heard("exit oh bee ess", &k, None), Some(super::super::Heard::Do(_))));
    }

    #[test]
    fn misheard_names_are_near() {
        assert_eq!(key("claude"), key("cloud"));
        assert_eq!(key("discord"), key("diskcord"));
        assert!(score("youto", "youtube").is_some());
        assert!(score("time", "temu").is_none());
        assert!(score("call", "calc").is_none());
        assert!(score("aftereffect", "aftereffects").is_some());
        assert!(score("door", "discord").is_none());
        assert!(score("x", "y").is_none());
    }
}
