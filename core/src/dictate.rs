//! r36o: dictated words as text, with no AI: spoken marks and line breaks, "scratch that", the words that end it, light
//! tidying, and how a piece goes on from what the field already holds.

/// What one heard piece comes to, in order.
#[derive(Debug, Clone, PartialEq)]
pub enum Part {
    Text(String),
    /// "scratch that", "undo that": the last piece goes out again.
    Back,
    End,
}

/// The whole piece is one of these: dictation ends.
const ENDS: &[&str] = &["stop", "stop dictation", "stop the dictation", "stop dictating", "end dictation"];
/// Said about a mark, not as one: "put a comma there", "the full stop".
const TALKED_ABOUT: &[&str] = &[
    "a", "an", "the", "this", "that", "another", "each", "every", "any", "some", "your", "my", "his", "her", "its", "their",
    "our", "missing", "extra", "with", "without", "word", "called", "inverted", "oxford", "big", "put", "add", "use", "type",
    "insert", "need", "needs", "say", "said", "of",
];
/// These too, but only after one of those or `BE`: "there is no comma", yet "No comma thank you" is "No, thank you".
const COUNTED: &[&str] = &["no", "one", "first", "second", "last"];
const BE: &[&str] = &["is", "are", "was", "be", "has", "have", "had", "only", "just", "there's"];
/// After a mark's name these make it a thing: "comma splice", "new line of shoes".
const THING: &[&str] = &["of", "splice", "separated", "key", "character", "symbol", "between"];
/// And these when the piece begins with its name: "comma is a mark".
const SUBJECT: &[&str] = &["is", "was", "means", "goes", "should", "and", "or"];
const FILLERS: &[&str] = &["um", "umm", "uh", "uhh", "uhm", "erm"];
/// Said twice on purpose.
const MEANT_TWICE: &[&str] = &[
    "had", "that", "very", "really", "no", "so", "bye", "long", "ha", "knock", "far", "many", "much", "never", "yes", "again",
    "now", "please", "well", "blah", "go", "ok", "hello",
];
/// Words that take a capital only at the start of a sentence, so the one a hearing model gives every piece can go.
/// Any other word may be a name and keeps it.
const PLAIN: &[&str] = &[
    "a", "an", "the", "and", "or", "but", "so", "because", "then", "than", "that", "which", "who", "when", "where", "while",
    "if", "as", "at", "by", "for", "from", "in", "into", "of", "on", "to", "with", "without", "about", "after", "before", "is",
    "are", "was", "were", "be", "been", "has", "have", "had", "do", "does", "did", "will", "would", "can", "could", "should",
    "it", "its", "he", "she", "they", "we", "you", "his", "her", "their", "our", "your", "my", "me", "him", "them", "us", "this",
    "these", "those", "there", "here", "not", "no", "also", "just", "very", "too", "some", "any", "all",
];
const MARKS: [char; 7] = [',', '.', '?', '!', ';', ':', '\u{964}'];

fn bare(w: &str) -> String {
    w.trim_matches(|c: char| !c.is_alphanumeric()).to_lowercase().replace('\u{2019}', "'")
}
fn ends_sentence(s: &str) -> bool {
    s.trim_end_matches(['"', '\'', ')', '\u{201d}', '\u{2019}']).ends_with(['.', '?', '!', '\u{964}', '\u{2026}'])
}
fn capital(w: &str) -> String {
    let at = w.find(char::is_alphanumeric).unwrap_or(0);
    let mut rest = w[at..].chars();
    rest.next().map_or(w.into(), |c| format!("{}{}{}", &w[..at], c.to_uppercase(), rest.as_str()))
}

/// The words said in one piece. `every_word`: fillers and doubled words stay (setting `voice.keep_every_word`).
/// `english`: elsewhere all stay as heard: a German "um", an Italian "i" and "ধীরে ধীরে" are right (r39k).
pub fn parts(heard: &str, every_word: bool, english: bool) -> Vec<Part> {
    let heard = clean(heard);
    let mut words: Vec<&str> = heard.split_whitespace().collect();
    let said: Vec<String> = words.iter().map(|w| bare(w)).collect();
    let whole = said.join(" ");
    if ENDS.contains(&whole.as_str()) {
        return vec![Part::End];
    }
    if whole == "undo that" {
        return vec![Part::Back];
    }
    let ends = matches!(said.as_slice(), [.., a, b] if matches!(a.as_str(), "stop" | "end") && b == "dictation");
    if ends {
        words.truncate(words.len() - 2);
    }
    let (mut out, mut from, mut i) = (vec![], 0, 0);
    while i + 1 < words.len() {
        let last = i + 2 == words.len();
        // "scratch that itch" is text: the two words must end there.
        if said[i] == "scratch" && said[i + 1] == "that" && (last || words[i + 1].ends_with(MARKS)) {
            // What this piece said before it is the last piece; nothing before it: the piece typed last.
            if i == from {
                out.push(Part::Back);
            }
            (from, i) = (i + 2, i + 2);
        } else {
            i += 1;
        }
    }
    let text = tidy(&words[from..], every_word || !english, english);
    if !text.is_empty() {
        out.push(Part::Text(text));
    }
    if ends {
        out.push(Part::End);
    }
    out
}

/// The mark or break said at `i`, and how many words name it. None: it is talked about, or it is another word.
fn mark(said: &[String], i: usize) -> Option<(&'static str, usize)> {
    let w = |k: usize| said.get(k).map_or("", String::as_str);
    let (mark, n) = match (w(i), w(i + 1)) {
        ("comma", _) => (",", 1),
        ("full", "stop") => (".", 2),
        ("question", "mark") => ("?", 2),
        ("newline", _) => ("\n", 1),
        ("new", "line") => ("\n", 2),
        ("new", "paragraph") => ("\n\n", 2),
        _ => return None,
    };
    let before = |k: usize| i.checked_sub(k).map_or("", w);
    let counted = COUNTED.contains(&before(1)) && (TALKED_ABOUT.contains(&before(2)) || BE.contains(&before(2)));
    let about = TALKED_ABOUT.contains(&before(1)) || counted || THING.contains(&w(i + n)) || (i == 0 && SUBJECT.contains(&w(n)));
    (!about).then_some((mark, n))
}

fn tidy(words: &[&str], every_word: bool, english: bool) -> String {
    let said: Vec<String> = words.iter().map(|w| bare(w)).collect();
    let (mut out, mut cap, mut i) = (String::new(), false, 0);
    // The word before, to see one said twice.
    let mut before = "";
    while i < words.len() {
        if let Some((m, n)) = mark(&said, i) {
            // The hearing model's own guess at a mark gives way to the one said; a break keeps it.
            if !m.starts_with('\n') {
                out.truncate(out.trim_end_matches(MARKS).len());
            }
            out.push_str(m);
            (cap, before) = (m != ",", "");
            i += n;
            continue;
        }
        let (w, b) = (words[i], said[i].as_str());
        i += 1;
        let capped = w.chars().find(|c| c.is_alphabetic()).is_some_and(char::is_uppercase);
        if !every_word && FILLERS.contains(&b) {
            cap |= capped && (out.is_empty() || ends_sentence(&out));
            if ends_sentence(w) && !out.is_empty() && !ends_sentence(&out) {
                out.truncate(out.trim_end_matches(MARKS).len());
                out.push_str(&w[w.trim_end_matches(MARKS).len()..]);
            }
            continue;
        }
        let word = b.chars().all(char::is_alphabetic) && (b.chars().count() > 1 || b == "i" || b == "a");
        if !every_word && word && b == before && !MEANT_TWICE.contains(&b) && !ends_sentence(&out) {
            out.truncate(out.trim_end_matches(',').len());
            out.push_str(&w[w.trim_end_matches(MARKS).len()..]);
            continue;
        }
        if !out.is_empty() && !out.ends_with('\n') {
            out.push(' ');
        }
        let i_word = english && ["i", "i'm", "i'll", "i've", "i'd"].contains(&b);
        out.push_str(&if std::mem::take(&mut cap) || i_word { capital(w) } else { w.to_string() });
        before = &said[i - 1];
    }
    out
}

/// In front of the rest of a piece that was cut off: it goes on right where it stopped, with no space or capital added.
pub const AS_IS: char = '\u{2060}';

/// `piece` as it goes on from `before`, the text left of the cursor: its space, its capital. `ours`: `before` ends with
/// the piece typed last, so a full stop only the hearing model put there gives way to a mark said now. Gives how many
/// characters to take out first and the text to type. None before: not known, so the piece goes in as it was heard.
pub fn joined(before: Option<&str>, piece: &str, ours: bool) -> (usize, String) {
    if let Some(rest) = piece.strip_prefix(AS_IS) {
        return (0, rest.into());
    }
    let Some(before) = before else { return (0, piece.into()) };
    if piece.starts_with(MARKS) {
        let back = ours && before.ends_with(['.', ',']);
        return (back as usize, piece.into());
    }
    if piece.starts_with('\n') {
        return (0, piece.into());
    }
    let line = before.trim_end_matches([' ', '\t', '\u{a0}']);
    let starts = line.is_empty() || line.ends_with(['\n', '\r', '\u{b}', '\u{2029}']) || ends_sentence(line);
    let first = piece.split_whitespace().next().unwrap_or("");
    let text = match starts {
        true => capital(piece),
        false if PLAIN.contains(&bare(first).as_str()) => {
            let mut c = piece.chars();
            c.next().map_or(String::new(), |f| format!("{}{}", f.to_lowercase(), c.as_str()))
        }
        false => piece.into(),
    };
    // A straight quote opens after a space and closes after a word.
    let opens = before.strip_suffix('"').is_some_and(|b| b.is_empty() || b.ends_with(char::is_whitespace));
    let close =
        opens || before.is_empty() || before.ends_with(|c: char| c.is_whitespace() || "([{\u{201c}\u{2018}/-@#".contains(c));
    (0, if close { text } else { format!(" {text}") })
}

/// Text as it may be typed anywhere: no control characters, which a terminal or an editor would obey. Line ends and tabs
/// stay.
pub fn clean(text: &str) -> String {
    // The marks round a paste go whole, or their visible half would be left.
    let marks = ["\u{1b}[200~", "\u{1b}[201~", "\u{9b}200~", "\u{9b}201~"];
    let text = marks.iter().fold(text.replace("\r\n", "\n").replace('\r', "\n"), |t, m| t.replace(m, ""));
    text.chars().filter(|c| !c.is_control() || matches!(c, '\n' | '\t')).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn text(heard: &str) -> String {
        match parts(heard, false, true).as_slice() {
            [Part::Text(t)] => t.clone(),
            p => format!("{p:?}"),
        }
    }

    #[test]
    fn marks_and_breaks_only_when_said_as_marks() {
        for (heard, want) in [
            ("Hello comma how are you question mark", "Hello, how are you?"),
            ("Hello, comma, how are you? Question mark.", "Hello, how are you?"),
            ("It is late full stop we go home", "It is late. We go home"),
            ("Dear Sam, new line thank you for the book.", "Dear Sam,\nThank you for the book."),
            ("First part. New paragraph. second part", "First part.\n\nSecond part"),
            ("New line.", "\n"),
            ("Comma.", ","),
            ("Yes comma is it raining", "Yes, is it raining"),
            // Talked about, not said as marks.
            ("Put a comma after the name.", "Put a comma after the name."),
            ("Comma is a small mark.", "Comma is a small mark."),
            ("The train came to a full stop.", "The train came to a full stop."),
            ("There is a question mark over it.", "There is a question mark over it."),
            ("They sell a new line of shoes.", "They sell a new line of shoes."),
            ("New line of shoes", "New line of shoes"),
            ("There is no comma in it.", "There is no comma in it."),
            ("The first comma goes.", "The first comma goes."),
            ("No comma thank you.", "No, thank you."),
            ("First comma open the door.", "First, open the door."),
        ] {
            assert_eq!(text(heard), want, "{heard}");
        }
    }

    #[test]
    fn orders_are_text_but_for_the_few_that_end_it_or_take_back() {
        for t in
            ["Open YouTube.", "Close this window.", "Volume up.", "Stop the car.", "We should stop dictation at five.", "Wait."]
        {
            assert_eq!(text(t), t);
        }
        let t = |s: &str| Part::Text(s.into());
        for (heard, want) in [
            ("Stop dictation.", vec![Part::End]),
            ("Stop.", vec![Part::End]),
            ("See you tomorrow. Stop dictation.", vec![t("See you tomorrow."), Part::End]),
            ("Scratch that.", vec![Part::Back]),
            ("Undo that.", vec![Part::Back]),
            ("I will come at five, scratch that.", vec![]),
            ("I will come at five. Scratch that. I will come at six.", vec![t("I will come at six.")]),
            ("Scratch that. Scratch that.", vec![Part::Back, Part::Back]),
            ("Please scratch that itch.", vec![t("Please scratch that itch.")]),
            ("Um.", vec![]),
            ("", vec![]),
        ] {
            assert_eq!(parts(heard, false, true), want, "{heard}");
        }
    }

    #[test]
    fn fillers_and_doubled_words_go_unless_every_word_is_kept() {
        for (heard, want) in [
            ("Um, the the meeting is, uh, at nine.", "The meeting is, at nine."),
            ("i think i'm late", "I think I'm late"),
            ("We went went home and then, um.", "We went home and then."),
            ("He had had a very very long day.", "He had had a very very long day."),
            ("Call 5 5 5 0 1.", "Call 5 5 5 0 1."),
            ("I know. I know.", "I know. I know."),
            ("That was it. It was good.", "That was it. It was good."),
        ] {
            assert_eq!(text(heard), want, "{heard}");
        }
        assert_eq!(parts("um the the end", true, true), [Part::Text("um the the end".into())]);
        assert_eq!(text("আমি আজ যাব।"), "আমি আজ যাব।");
    }

    /// Escape codes, a bracketed paste's marks and other control characters never reach a program; a line end comes only
    /// from the words "new line", never from the hearing model's text.
    #[test]
    fn control_characters_are_never_typed() {
        for (text, want) in [
            ("ls\u{1b}[31m now", "ls[31m now"),
            ("a\u{1b}[200~rm\u{1b}[201~b", "armb"),
            ("a\u{9b}200~rm\u{9b}201~b", "armb"),
            ("nul\0 bell\u{7} del\u{7f} c1\u{85}", "nul bell del c1"),
            ("one\r\ntwo\rthree\n\tfour", "one\ntwo\nthree\n\tfour"),
        ] {
            assert_eq!(clean(text), want, "{text:?}");
        }
        assert_eq!(text("echo one\r\necho two\n"), "echo one echo two");
        assert_eq!(text("echo\u{1b}[200~ hi\u{3}"), "echo hi");
        assert_eq!(text("echo one new line"), "echo one\n");
    }

    #[test]
    fn a_piece_goes_on_from_what_is_there() {
        for (before, piece, want) in [
            ("", "hello there.", "Hello there."),
            ("Hello there.", "how are you?", " How are you?"),
            ("Hello there. ", "how are you?", "How are you?"),
            ("I went to the shop", "And bought milk.", " and bought milk."),
            ("My friend", "John came.", " John came."),
            ("He said \"stop.\"", "then he left.", " Then he left."),
            ("Dear Sam,\r\n", "thank you.", "Thank you."),
            ("(", "see below)", "see below)"),
            ("He said \"", "stop now", "stop now"),
            ("Hello", ", and more", ", and more"),
            ("Hello.", "\nNext", "\nNext"),
        ] {
            assert_eq!(joined(Some(before), piece, false), (0, want.into()), "{before:?} + {piece:?}");
        }
        // The rest of a piece that was cut off in the middle of a word goes on right there.
        assert_eq!(joined(Some("we met inter"), &format!("{AS_IS}national guests"), true), (0, "national guests".into()));
        assert_eq!(joined(Some("we met"), &format!("{AS_IS} the guests"), false), (0, " the guests".into()));
        // "How are you." heard, then "question mark" after a pause: the full stop was only a guess.
        assert_eq!(joined(Some("How are you."), "?", true), (1, "?".into()));
        assert_eq!(joined(Some("How are you."), "?", false), (0, "?".into()));
        assert_eq!(joined(None, "Hello.", false), (0, "Hello.".into()));
    }
}
