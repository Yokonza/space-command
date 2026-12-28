//! "Hide your text background", "bigger text", "be quiet": fixed phrases change settings in
//! well under 5 ms. Anything not in the table goes to the AI.

use sc_core::text::{after, before};
use serde_json::{Value, json};

const FILLER: &[&str] = &[
    "please", "can", "could", "would", "will", "you", "your", "yourself", "the", "a", "an", "hey", "just", "now", "kindly",
    "thanks", "thank", "make", "it", "bit", "little", "some", "for", "me", "go", "turn", "switch", "to", "set", "use", "i",
    "want", "like", "be", "a", "lot",
];

enum Do {
    Set(&'static str, fn() -> Value),
    Text(f64),
}

/// Phrases after normalising (filler words removed, so "use glass" is just "glass").
const PHRASES: &[(&str, Do)] = &[
    ("hide text background", Do::Set("overlay.background", || json!("none"))),
    ("hide background", Do::Set("overlay.background", || json!("none"))),
    ("no background", Do::Set("overlay.background", || json!("none"))),
    ("no text background", Do::Set("overlay.background", || json!("none"))),
    ("remove background", Do::Set("overlay.background", || json!("none"))),
    ("remove text background", Do::Set("overlay.background", || json!("none"))),
    ("glass", Do::Set("overlay.background", || json!("glass"))),
    ("glass background", Do::Set("overlay.background", || json!("glass"))),
    ("dark background", Do::Set("overlay.background", || json!("dark"))),
    ("bigger text", Do::Text(2.0)),
    ("larger text", Do::Text(2.0)),
    ("text bigger", Do::Text(2.0)),
    ("text larger", Do::Text(2.0)),
    ("smaller text", Do::Text(-2.0)),
    ("text smaller", Do::Text(-2.0)),
    ("only logo", Do::Set("overlay.replies", || json!(false))),
    ("logo only", Do::Set("overlay.replies", || json!(false))),
    ("logo", Do::Set("overlay.replies", || json!(false))),
    ("stay as logo", Do::Set("overlay.replies", || json!(false))),
    ("stay as only logo", Do::Set("overlay.replies", || json!(false))),
    ("hide replies", Do::Set("overlay.replies", || json!(false))),
    ("stop replying", Do::Set("overlay.replies", || json!(false))),
    ("do not send any kind of texts as replies", Do::Set("overlay.replies", || json!(false))),
    ("do not send any texts as replies", Do::Set("overlay.replies", || json!(false))),
    ("do not send texts as replies", Do::Set("overlay.replies", || json!(false))),
    ("don't send any texts as replies", Do::Set("overlay.replies", || json!(false))),
    ("don't send texts as replies", Do::Set("overlay.replies", || json!(false))),
    ("no text replies", Do::Set("overlay.replies", || json!(false))),
    ("start replying again", Do::Set("overlay.replies", || json!(true))),
    ("start replying", Do::Set("overlay.replies", || json!(true))),
    ("show replies", Do::Set("overlay.replies", || json!(true))),
    ("show replies again", Do::Set("overlay.replies", || json!(true))),
    ("dark mode", Do::Set("look.theme", || json!("dark"))),
    ("dark theme", Do::Set("look.theme", || json!("dark"))),
    ("light mode", Do::Set("look.theme", || json!("light"))),
    ("light theme", Do::Set("look.theme", || json!("light"))),
    ("purple theme", Do::Set("look.theme", || json!("purple"))),
    ("purple mode", Do::Set("look.theme", || json!("purple"))),
    ("system theme", Do::Set("look.theme", || json!("system"))),
    ("quiet", Do::Set("voice.speak_replies", || json!(false))),
    ("stop talking", Do::Set("voice.speak_replies", || json!(false))),
    ("silence", Do::Set("voice.speak_replies", || json!(false))),
    ("talk again", Do::Set("voice.speak_replies", || json!(true))),
    ("speak replies", Do::Set("voice.speak_replies", || json!(true))),
    ("speak again", Do::Set("voice.speak_replies", || json!(true))),
    ("unmute", Do::Set("voice.speak_replies", || json!(true))),
    ("glow on", Do::Set("overlay.glow", || json!(true))),
    ("glow off", Do::Set("overlay.glow", || json!(false))),
    ("no glow", Do::Set("overlay.glow", || json!(false))),
    ("still", Do::Set("overlay.expressive", || json!("still"))),
    ("stop moving", Do::Set("overlay.expressive", || json!("still"))),
    ("less motion", Do::Set("motion", || json!("gentle"))),
    ("reduce motion", Do::Set("motion", || json!("gentle"))),
];

fn normalise(text: &str) -> String {
    let lower = text.to_lowercase();
    let clean: String = lower.chars().map(|c| if c.is_alphanumeric() || c == '\'' { c } else { ' ' }).collect();
    clean.split_whitespace().filter(|w| !FILLER.contains(w)).collect::<Vec<_>>().join(" ")
}

/// An entry names this app: same text, or the same program without ".exe".
fn same(entry: &str, name: &str) -> bool {
    let stem = |s: &str| before(s, ".exe").unwrap_or(s).to_lowercase();
    stem(entry) == stem(name)
}

/// "never touch Steam", "take Bank off my Never touch list": the Never touch list changed by the person's own
/// words with no AI (Hands' refusal tells them to say this). Folders go to the AI: they are a Privacy setting.
/// "never touch X" and "stay out of X" change the list only when X reads as an app or a site; "stay out of trouble"
/// and "never touch the red button" are instructions for the task. Naming the list always works.
fn never_touch(text: &str, settings: &Value) -> Option<Vec<(&'static str, Value)>> {
    const ADD: [(&str, &str); 6] = [
        ("never touch ", ""),
        ("stay out of ", ""),
        ("add ", " to my never touch list"),
        ("add ", " to the never touch list"),
        ("add ", " to never touch"),
        ("put ", " on my never touch list"),
    ];
    const REMOVE: [(&str, &str); 6] = [
        ("take ", " off my never touch list"),
        ("take ", " off the never touch list"),
        ("remove ", " from my never touch list"),
        ("remove ", " from the never touch list"),
        ("remove ", " from never touch"),
        ("you can use ", " again"),
    ];
    let t = text.trim().trim_end_matches(['.', '!']).trim();
    let t = after(t, "please ").unwrap_or(t);
    let t = before(t, " please").unwrap_or(t).trim_end_matches(',').trim();
    let cut = |(p, x): &(&str, &str)| after(t, p).and_then(|r| before(r, x));
    // Words that are not an app or a site: a thing on a screen or in a file, or not a name at all.
    const NOT_APP: [&str; 21] = [
        "this",
        "that",
        "it",
        "anything",
        "everything",
        "trouble",
        "sight",
        "way",
        "button",
        "link",
        "tab",
        "page",
        "field",
        "box",
        "file",
        "message",
        "email",
        "line",
        "word",
        "text",
        "setting",
    ];
    const NOT_APP_TOO: [&str; 3] = ["menu", "picture", "folder"];
    let (name, add, by_list) = match ADD.iter().find(|a| cut(a).is_some()) {
        Some(a) => (cut(a)?, true, !a.1.is_empty()),
        None => (REMOVE.iter().find_map(cut)?, false, true),
    };
    let name = ["my ", "the "].iter().find_map(|p| after(name, p)).unwrap_or(name);
    let name = before(name, " app").unwrap_or(name).trim();
    let words: Vec<String> =
        name.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(str::to_lowercase).collect();
    let plain_name = !name.is_empty() && name.len() <= 40 && words.len() <= 4;
    if !plain_name || name.contains(['/', '\\']) || words.iter().any(|w| w.starts_with("folder")) {
        return None;
    }
    // "my bank account page" is the Bank entry, which covers bank sites and PayPal.
    let bank = words.iter().any(|w| w.starts_with("bank"));
    let thing = |w: &String| {
        let one = w.strip_suffix('s').unwrap_or(w);
        [w.as_str(), one].iter().any(|w| NOT_APP.contains(w) || NOT_APP_TOO.contains(w))
    };
    if add && !by_list && !bank && (words.len() > 3 || words.iter().any(thing)) {
        return None;
    }
    let name = if bank && add && !by_list { "Bank" } else { name };
    let mut list: Vec<String> =
        settings.pointer("/control/blocked").and_then(|v| serde_json::from_value(v.clone()).ok()).unwrap_or_default();
    let had = list.iter().any(|e| same(e, name));
    match add {
        true if !had => list.push(name.to_string()),
        true => {}
        // "you can use Steam again" is about the list only when Steam is on it.
        false if !had && after(t, "you can use ").is_some() => return None,
        false => list.retain(|e| !same(e, name)),
    }
    Some(vec![("control.blocked", json!(list))])
}

/// Settings changes for a fixed phrase, or None (then the AI handles it). `settings` is the current Settings JSON (CONTRACT.md shape) used for relative changes like "bigger text".
pub fn instant(text: &str, settings: &Value) -> Option<Vec<(&'static str, Value)>> {
    if let Some(change) = never_touch(text, settings) {
        return Some(change);
    }
    let key = normalise(text);
    let (_, what) = PHRASES.iter().find(|(p, _)| *p == key)?;
    Some(vec![match what {
        Do::Set(path, value) => (*path, value()),
        Do::Text(step) => {
            let now = settings.pointer("/overlay/text_size").and_then(Value::as_f64).unwrap_or(16.0);
            ("overlay.text_size", json!((now + step).clamp(8.0, 72.0)))
        }
    }])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Instant;

    fn one(text: &str) -> Option<(&'static str, Value)> {
        instant(text, &json!({"overlay": {"text_size": 20}})).map(|mut v| v.remove(0))
    }

    #[test]
    fn spoken_phrases_match() {
        let cases = [
            ("Hide your text background", ("overlay.background", json!("none"))),
            ("please hide the background", ("overlay.background", json!("none"))),
            ("Use glass.", ("overlay.background", json!("glass"))),
            ("dark background please", ("overlay.background", json!("dark"))),
            ("Bigger text", ("overlay.text_size", json!(22.0))),
            ("make the text a bit bigger", ("overlay.text_size", json!(22.0))),
            ("smaller text", ("overlay.text_size", json!(18.0))),
            ("Only the logo", ("overlay.replies", json!(false))),
            ("just the logo", ("overlay.replies", json!(false))),
            ("stay as only a logo", ("overlay.replies", json!(false))),
            ("Do not send any kind of texts as replies", ("overlay.replies", json!(false))),
            ("don't send any texts as replies.", ("overlay.replies", json!(false))),
            ("No text replies", ("overlay.replies", json!(false))),
            ("Start replying again!", ("overlay.replies", json!(true))),
            ("dark mode", ("look.theme", json!("dark"))),
            ("switch to light mode", ("look.theme", json!("light"))),
            ("Be quiet", ("voice.speak_replies", json!(false))),
            ("can you stop talking", ("voice.speak_replies", json!(false))),
            ("unmute", ("voice.speak_replies", json!(true))),
            ("turn the glow off", ("overlay.glow", json!(false))),
            ("be still", ("overlay.expressive", json!("still"))),
            ("reduce motion", ("motion", json!("gentle"))),
        ];
        for (text, want) in cases {
            assert_eq!(one(text), Some(want), "{text}");
        }
    }

    #[test]
    fn other_sentences_go_to_the_ai() {
        for t in [
            "hide the background of my document",
            "open dark mode settings in chrome",
            "make the text in word bigger",
            "mute the video",
            // The PC's sound, as Hands' quick order (review 2); "quiet" or "stop talking" stop the spoken replies.
            "mute",
            "glass of water",
            "",
        ] {
            assert_eq!(one(t), None, "{t}");
        }
    }

    #[test]
    fn text_size_is_clamped_and_has_a_default() {
        let big = instant("bigger text", &json!({"overlay": {"text_size": 71}})).unwrap();
        assert_eq!(big[0].1, json!(72.0));
        let small = instant("smaller text", &json!({})).unwrap();
        assert_eq!(small[0].1, json!(14.0));
        assert_eq!(instant("smaller text", &json!({"overlay": {"text_size": 8}})).unwrap()[0].1, json!(8.0));
    }

    #[test]
    fn every_phrase_is_an_allowed_setting() {
        for (p, _) in PHRASES {
            for (path, value) in instant(p, &json!({})).unwrap_or_else(|| panic!("{p} does not match itself")) {
                crate::settings::check(path, &value).unwrap();
            }
        }
    }

    #[test]
    fn the_never_touch_list_changes_by_the_persons_words() {
        let s = json!({"control": {"blocked": ["Bank", "chrome.exe"]}});
        let list = |t: &str| instant(t, &s).map(|mut v| v.remove(0)).map(|(p, v)| (assert_eq!(p, "control.blocked"), v).1);
        assert_eq!(list("never touch Steam"), Some(json!(["Bank", "chrome.exe", "Steam"])));
        assert_eq!(list("Add Steam to my Never touch list."), Some(json!(["Bank", "chrome.exe", "Steam"])));
        assert_eq!(list("please stay out of the Steam app"), Some(json!(["Bank", "chrome.exe", "Steam"])));
        assert_eq!(list("never touch bank"), Some(json!(["Bank", "chrome.exe"])), "already there");
        assert_eq!(list("take Bank off my Never touch list"), Some(json!(["chrome.exe"])));
        assert_eq!(list("TAKE BANK OFF MY NEVER TOUCH LIST"), Some(json!(["chrome.exe"])));
        assert_eq!(list("remove bank from the never touch list"), Some(json!(["chrome.exe"])));
        assert_eq!(list("you can use Chrome again"), Some(json!(["Bank"])));
        assert_eq!(list("you can use Steam again"), None, "not on the list: the AI decides");
        assert_eq!(list("stay out of my Taxes folder"), None, "a folder is a Privacy setting");
        assert_eq!(list("never touch my files when you clean up the downloads"), None);
        assert_eq!(list("İstanbul never touch Steam"), None);
        assert_eq!(list("never touch İstanbul Maps"), Some(json!(["Bank", "chrome.exe", "İstanbul Maps"])));
        // r31d3: "never touch X" changes the list at once only when X reads as an app or a site.
        for task in [
            "stay out of trouble",
            "never touch the red button",
            "never touch this again",
            "never touch it",
            "stay out of sight",
            "never touch anything else",
            "never touch the first line",
            "stay out of the way",
            "never touch my settings menu",
            "never touch the Save and Close buttons",
        ] {
            assert_eq!(list(task), None, "{task}");
        }
        let empty = json!({"control": {"blocked": []}});
        let list = |t: &str| instant(t, &empty).map(|mut v| v.remove(0).1);
        assert_eq!(list("never touch my bank account page"), Some(json!(["Bank"])));
        assert_eq!(list("stay out of online banking"), Some(json!(["Bank"])));
        assert_eq!(list("never touch Visual Studio Code"), Some(json!(["Visual Studio Code"])));
        assert_eq!(list("stay out of youtube.com"), Some(json!(["youtube.com"])));
        // Naming the list always works.
        assert_eq!(list("add the red button to my never touch list"), Some(json!(["red button"])));
        assert_eq!(list("put this page on my never touch list"), Some(json!(["this page"])));
        assert_eq!(list("add Bank of America to my never touch list"), Some(json!(["Bank of America"])));
        let one = json!({"control": {"blocked": ["Bank of America"]}});
        assert_eq!(instant("take Bank of America off my never touch list", &one).map(|mut v| v.remove(0).1), Some(json!([])));
    }

    #[test]
    fn fast() {
        let s = json!({"overlay": {"text_size": 16}});
        let start = Instant::now();
        for _ in 0..1000 {
            std::hint::black_box(instant("please hide your text background", &s));
        }
        assert!(start.elapsed().as_micros() / 1000 < 5000);
    }
}
