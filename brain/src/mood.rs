//! A small face for what it hears and what happened. Fixed rules, no AI.
//! Rare on purpose: ordinary commands get nothing, and at most one reaction every 4 s.

use std::time::{Duration, Instant};

pub enum Moment<'a> {
    Heard(&'a str),
    Done { steps: usize },
    Failed,
    Error,
    Stopped,
}

#[derive(Debug, PartialEq, Eq)]
pub struct Reaction {
    pub mood: &'static str,
    pub ms: u32,
}

#[derive(Default)]
pub struct Reactor {
    last: Option<Instant>,
}

const GAP: Duration = Duration::from_secs(4);

/// Checked in order; the first rule with a matching phrase wins. Sad and worried come first,
/// so bad news is never met with a happy face.
const RULES: &[(&str, u32, &[&str])] = &[
    (
        "sad",
        3000,
        &[
            "died",
            "passed away",
            "dead",
            "lost my",
            "funeral",
            "cancer",
            "sick",
            "fired",
            "laid off",
            "broke up",
            "divorce",
            "depressed",
            "lonely",
            "miss her",
            "miss him",
            "bad news",
            "heartbroken",
            "terrible day",
            "awful day",
            "feel sad",
            "i'm sad",
            "im sad",
            "crying",
        ],
    ),
    (
        "worried",
        2500,
        &[
            "urgent",
            "emergency",
            "asap",
            "hurry",
            "help me",
            "it crashed",
            "crashed",
            "lost everything",
            "deleted everything",
            "panic",
            "scared",
            "worried",
            "not working",
            "broken",
            "virus",
            "hacked",
        ],
    ),
    (
        "confused",
        2000,
        &[
            "huh",
            "i don't understand",
            "i dont understand",
            "makes no sense",
            "what do you mean",
            "that's not what i",
            "thats not what i",
            "wait what",
        ],
    ),
    (
        "laughing",
        2500,
        &["haha", "hahaha", "lol", "lmao", "that's funny", "thats funny", "so funny", "tell me a joke", "hilarious"],
    ),
    (
        "sleepy",
        3000,
        &["good night", "goodnight", "i'm tired", "im tired", "so tired", "sleepy", "bedtime", "going to bed", "going to sleep"],
    ),
    ("surprised", 1500, &["wow", "no way", "omg", "oh my god", "whoa", "seriously", "really?", "can't believe", "cant believe"]),
    (
        "happy",
        2000,
        &[
            "thank you",
            "thanks",
            "great job",
            "well done",
            "good job",
            "awesome",
            "love it",
            "love you",
            "perfect",
            "amazing",
            "you're the best",
            "youre the best",
            "nice work",
            "good morning",
            "i got the job",
            "we won",
        ],
    ),
    ("curious", 2000, &["what do you think", "i wonder", "guess what", "did you know", "tell me about yourself", "who are you"]),
];

fn heard(text: &str) -> Option<Reaction> {
    let lower = text.to_lowercase();
    // Keep '?' and apostrophes; every other mark becomes a space, then words are padded so
    // "dead" does not match "deadline".
    let clean: String = lower.chars().map(|c| if c.is_alphanumeric() || c == '\'' || c == '?' { c } else { ' ' }).collect();
    let padded = format!(" {} ", clean.split_whitespace().collect::<Vec<_>>().join(" "));
    let has = |p: &str| padded.contains(&format!(" {p} ")) || (p.ends_with('?') && padded.contains(&format!(" {p}")));
    RULES.iter().find(|(_, _, phrases)| phrases.iter().any(|p| has(p))).map(|(mood, ms, _)| Reaction { mood, ms: *ms })
}

impl Reactor {
    pub fn react(&mut self, m: Moment, now: Instant) -> Option<Reaction> {
        if self.last.is_some_and(|t| now.duration_since(t) < GAP) {
            return None;
        }
        let r = match m {
            Moment::Heard(text) => heard(text),
            Moment::Done { steps } if steps >= 3 => Some(Reaction { mood: "proud", ms: 2500 }),
            Moment::Done { .. } | Moment::Stopped => None,
            Moment::Failed => Some(Reaction { mood: "worried", ms: 2500 }),
            Moment::Error => Some(Reaction { mood: "sad", ms: 2000 }),
        }?;
        self.last = Some(now);
        Some(r)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mood(text: &str) -> Option<&'static str> {
        Reactor::default().react(Moment::Heard(text), Instant::now()).map(|r| r.mood)
    }

    #[test]
    fn sixty_sentences() {
        let cases: [(&str, Option<&str>); 60] = [
            ("open paint", None),
            ("scroll down", None),
            ("type hello", None),
            ("click 12", None),
            ("next tab", None),
            ("save the file as report.docx", None),
            ("send this to Anna", None),
            ("what's the weather tomorrow", None),
            ("close this window", None),
            ("search for cheap flights to Rome", None),
            ("put the deadline in my calendar", None),
            ("make the text bigger", None),
            ("read my last email", None),
            ("open notepad and write a shopping list", None),
            ("go back", None),
            ("Thank you!", Some("happy")),
            ("thanks, that's perfect", Some("happy")),
            ("great job", Some("happy")),
            ("Well done, Space Command", Some("happy")),
            ("I love it", Some("happy")),
            ("you're the best", Some("happy")),
            ("good morning", Some("happy")),
            ("I got the job!", Some("happy")),
            ("Haha", Some("laughing")),
            ("lol that's funny", Some("laughing")),
            ("tell me a joke", Some("laughing")),
            ("that is hilarious", Some("laughing")),
            ("Wow", Some("surprised")),
            ("no way!", Some("surprised")),
            ("omg look at this", Some("surprised")),
            ("really?", Some("surprised")),
            ("I can't believe it worked", Some("surprised")),
            ("good night", Some("sleepy")),
            ("I'm tired", Some("sleepy")),
            ("going to bed now", Some("sleepy")),
            ("huh", Some("confused")),
            ("I don't understand", Some("confused")),
            ("that makes no sense", Some("confused")),
            ("wait what", Some("confused")),
            ("what do you think about this design", Some("curious")),
            ("guess what", Some("curious")),
            ("did you know cats sleep a lot", Some("curious")),
            ("who are you", Some("curious")),
            ("my dog died", Some("sad")),
            ("thanks, but my grandmother passed away", Some("sad")),
            ("I got fired today", Some("sad")),
            ("I'm so lonely", Some("sad")),
            ("bad news, the trip is off", Some("sad")),
            ("haha I lost my keys", Some("sad")),
            ("I feel sad", Some("sad")),
            ("this is urgent", Some("worried")),
            ("help me, it crashed", Some("worried")),
            ("I think I got hacked", Some("worried")),
            ("the printer is not working", Some("worried")),
            ("wow I deleted everything", Some("worried")),
            ("awesome, the laptop is broken", Some("worried")),
            ("hurry, the meeting starts now", Some("worried")),
            ("I'm scared of this message", Some("worried")),
            ("perfect, now I am sick", Some("sad")),
            ("thanks for nothing, it crashed again", Some("worried")),
        ];
        for (text, want) in cases {
            assert_eq!(mood(text), want, "{text}");
        }
    }

    #[test]
    fn never_happy_on_bad_news() {
        for t in ["thanks but my dog died", "great job, now everything crashed", "lol I got fired", "wow, my mother is sick"] {
            let m = mood(t);
            assert!(matches!(m, Some("sad" | "worried")), "{t} gave {m:?}");
        }
    }

    #[test]
    fn at_most_one_reaction_every_four_seconds() {
        let mut r = Reactor::default();
        let t = Instant::now();
        assert!(r.react(Moment::Heard("thanks"), t).is_some());
        assert!(r.react(Moment::Heard("wow"), t + Duration::from_secs(2)).is_none());
        // A suppressed reaction does not move the clock.
        assert!(r.react(Moment::Heard("wow"), t + Duration::from_secs(4)).is_some());
        // Ordinary commands do not use up the turn.
        let mut r = Reactor::default();
        assert!(r.react(Moment::Heard("open paint"), t).is_none());
        assert!(r.react(Moment::Heard("haha"), t).is_some());
    }

    #[test]
    fn task_endings() {
        let now = Instant::now();
        let end = |m| Reactor::default().react(m, now).map(|r| r.mood);
        assert_eq!(end(Moment::Done { steps: 4 }), Some("proud"));
        assert_eq!(end(Moment::Done { steps: 1 }), None);
        assert_eq!(end(Moment::Stopped), None);
        assert_eq!(end(Moment::Failed), Some("worried"));
        assert_eq!(end(Moment::Error), Some("sad"));
    }
}
