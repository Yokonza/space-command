//! What a new person asks about Space Command itself, answered from code: with no AI there is nobody else to answer, and
//! an AI would make up the price or where the words go. Whole sentences only, in English, German and Banglish.
//! The Banglish lines were not read by a native speaker.

use crate::own::Sends;

/// One question in each language, and its answer in each.
type Said = ([&'static [&'static str]; 3], [&'static str; 3]);

const WHO: Said = (
    [&["who are you", "what are you"], &["wer bist du", "wer sind sie"], &["tumi ke", "apni ke"]],
    [
        "I am Space Command. I work this PC for you: open programs, write, click, search and send messages.",
        "Ich bin Space Command. Ich bediene diesen PC für Sie: Programme öffnen, schreiben, klicken, suchen, Nachrichten senden.",
        "Ami Space Command. Ei PC-te tomar kaj kori.",
    ],
);
const FREE: Said = (
    [
        &["are you free", "do you cost money", "how much do you cost"],
        &["bist du kostenlos", "sind sie kostenlos", "kostest du etwas"],
        &["tumi ki free", "apni ki free"],
    ],
    [
        "Yes, I am free and open source. An online AI may cost money by its own plan.",
        "Ja, ich bin kostenlos und quelloffen. Eine Online-KI kann nach ihrem eigenen Tarif Geld kosten.",
        "Ha, ami free. Online AI-er taka lagte pare.",
    ],
);
const WRONG: Said = (
    [
        &["that was wrong", "that's wrong", "that is wrong", "that was not right"],
        &["das war falsch"],
        &["eta bhul", "bhul hoyeche"],
    ],
    [
        "Sorry. Say \"undo that\" to take it back, or say what you want instead.",
        "Tut mir leid. Sagen Sie \"undo that\", dann nehme ich es zurück, oder sagen Sie, was Sie möchten.",
        "Sorry. \"undo that\" bolo, ami ager moto kore debo.",
    ],
);
const ASKING: [&[&str]; 3] =
    [&["stop asking", "stop asking me", "stop asking questions"], &["hör auf zu fragen", "frag nicht"], &["ar jiggesh koro na"]];
const FULL: [&str; 3] = [
    "Okay. I only ask when I cannot do it without the answer.",
    "Okay. Ich frage nur, wenn es ohne die Antwort nicht geht.",
    "Okay. Khub dorkar holei jiggesh korbo.",
];
const STANDARD: [&str; 3] = [
    "Say \"turn on full access\" and I stop asking.",
    "Sagen Sie \"turn on full access\", dann frage ich nicht mehr.",
    "\"turn on full access\" bolo, tahole ar jiggesh korbo na.",
];
/// The app forgets one note at a time; the history goes as a whole. Said as it is, never "forgotten".
const FORGET: Said = (
    [
        &[
            "forget everything you know about me",
            "forget everything about me",
            "forget all about me",
            "delete everything you know about me",
            "delete everything about me",
        ],
        &["vergiss alles über mich", "vergiss alles was du über mich weißt", "vergessen sie alles über mich"],
        &["amar shob kichu bhule jao"],
    ],
    [
        "I deleted nothing yet. What I saved about you is under Memory: click the bin beside a note to forget it. \
         Your past orders go with Settings, General, Delete my history.",
        "Ich habe noch nichts gelöscht. Was ich über Sie gespeichert habe, steht unter Gedächtnis: Klicken Sie neben einer Notiz \
         auf den Papierkorb. Ihre früheren Anweisungen löschen Sie unter Einstellungen, Allgemein, Meinen Verlauf löschen.",
        "Ami ekhono kichu delete korini. Tomar note Memory-te ache: pasher bin-e click koro. \
         Ager kotha: Settings, General, Delete my history.",
    ],
);
const DATA: [&[&str]; 3] = [
    &[
        "is my data sent anywhere",
        "where does my data go",
        "do you send my data",
        "is my data safe",
        "what do you send",
        "what gets sent",
        "what do you send to the internet",
        "what gets sent to the internet",
        "do you send anything to the internet",
        "what do you send out",
    ],
    &[
        "werden meine daten gesendet",
        "wohin gehen meine daten",
        "sind meine daten sicher",
        "was sendest du",
        "was senden sie",
        "was wird gesendet",
        "was sendest du ins internet",
        "was senden sie ins internet",
        "was wird ins internet gesendet",
        "sendest du etwas ins internet",
        "senden sie etwas ins internet",
    ],
    &["amar data ki kothao jay", "amar data kothay jay"],
];
/// Only when no AI is chosen: an AI answers these itself.
const HELLO: Said = ([&["hello", "hi", "hey"], &["hallo", "guten morgen"], &["salam"]], ["Hi.", "Hallo.", "Salam."]);

/// Only when nothing runs: a stop while something does never comes here.
const IDLE: Said = (
    [&["stop", "stop it", "stop that", "cancel"], &["stopp", "abbrechen"], &["ruko", "thamo", "bondho koro", "থামো", "বন্ধ করো"]],
    ["Nothing is running.", "Es läuft nichts.", "Kichu cholche na."],
);

/// A bare "stop" with nothing to stop.
pub(super) fn idle(request: &str) -> Option<String> {
    let w = flat(request);
    IDLE.0.iter().position(|a| a.contains(&w.as_str())).map(|i| IDLE.1[i].into())
}

/// The words alone, in small letters: "Thank you, that helped." is "thank you that helped".
fn flat(t: &str) -> String {
    let t = t.to_lowercase().replace('\u{2019}', "'");
    // The signs of Bangla and Hindi are part of their words; "।" ends a sentence.
    let sign = |c: char| ('\u{900}'..='\u{9ff}').contains(&c) && !['\u{964}', '\u{965}'].contains(&c);
    t.split(|c: char| !c.is_alphanumeric() && c != '\'' && !sign(c)).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
}

/// The order without the greeting before it, "undo that" for every kind way to ask for it, and a page for "open the
/// internet". Nothing else changes.
pub(super) fn order_in(request: &str) -> String {
    const GREETS: [&str; 16] = [
        "good morning",
        "good afternoon",
        "good evening",
        "good day",
        "hello there",
        "hello",
        "hi there",
        "hi",
        "hey there",
        "hey",
        "oh dear",
        "oh no",
        "dear me",
        "guten morgen",
        "guten tag",
        "hallo",
    ];
    const KINDLY: [&str; 9] = [
        "would you be so kind as to ",
        "could you please ",
        "would you please ",
        "can you please ",
        "could you ",
        "would you ",
        "can you ",
        "please ",
        "kindly ",
    ];
    const WRONG: [&str; 10] = [
        "that was not right ",
        "that wasn't right ",
        "that is not right ",
        "that's not right ",
        "that was wrong ",
        "that is wrong ",
        "that's wrong ",
        "that was not what i wanted ",
        "that is not what i wanted ",
        "that's not what i wanted ",
    ];
    const UNDO: [&str; 16] = [
        "undo that",
        "undo it",
        "take that back",
        "put it back",
        "put that back",
        "change it back",
        "change that back",
        "put it back the way it was",
        "put it back how it was",
        "put it back to how it was",
        "put that back the way it was",
        "change it back the way it was",
        "change it back to how it was",
        "make it the way it was",
        "set it back",
        "set it back the way it was",
    ];
    let mut s = request.trim();
    // A greeting is one only before a stop or a polite word: "hey jude" and "hello kitty" are names.
    let greeted = |s: &str| {
        GREETS.iter().find_map(|g| {
            let rest = s.get(..g.len()).filter(|h| h.eq_ignore_ascii_case(g)).map(|_| &s[g.len()..])?;
            let kind = KINDLY.iter().any(|k| rest.to_lowercase().starts_with(&format!(" {k}")));
            let order = rest.trim_start_matches([',', '.', '!', ' ']);
            ((kind || rest.starts_with([',', '.', '!'])) && !order.is_empty()).then(|| s.len() - order.len())
        })
    };
    while let Some(n) = greeted(s) {
        s = &s[n..];
    }
    let w = flat(s);
    let mut w = w.as_str();
    w = WRONG.iter().find_map(|k| w.strip_prefix(k)).unwrap_or(w);
    while let Some(rest) = KINDLY.iter().find_map(|k| w.strip_prefix(k)) {
        w = rest;
    }
    while let Some(rest) = [" please", " for me"].iter().find_map(|k| w.strip_suffix(k)) {
        w = rest;
    }
    // A page makes the person's own browser open, whichever it is.
    let net = w.strip_prefix("open ").or_else(|| w.strip_prefix("go on ")).map(|n| n.trim_start_matches("up "));
    let net = net.is_some_and(|n| {
        ["the internet", "internet", "the browser", "my browser", "a browser", "the web browser", "my web browser"].contains(&n)
    });
    match () {
        _ if UNDO.contains(&w) => "undo that".into(),
        _ if net => "open google.com".into(),
        _ => super::messages::parted(s).unwrap_or_else(|| s.to_string()),
    }
}

/// The answer to thanks and nothing else ("Thank you, that was very helpful.", "thik ache dhonnobad"), or to a bare "okay"
/// in Banglish and Bangla. A small AI took 8 seconds for one and answered about something else.
fn thanks(w: &str) -> Option<&'static str> {
    const THANK: [&[&str]; 3] = [
        &["thank", "thanks", "gracias", "merci", "obrigado", "obrigada"],
        &["danke", "dankeschön", "dank"],
        &["dhonnobad", "dhanyabad", "ধন্যবাদ", "shukriya"],
    ];
    const OKAY: [&str; 7] = ["thik ache", "thik ase", "thik achhe", "accha", "acha", "ঠিক আছে", "আচ্ছা"];
    const KIND: &str = "you that that's this it was is were very so really much a lot many helpful helped kind nice great good \
                        lovely perfect wonderful of for your help ok okay vielen sehr muchas beaucoup muito onek অনেক bhai";
    let mut rest = format!(" {w} ");
    let mut okay = false;
    for o in OKAY {
        okay |= rest.contains(&format!(" {o} "));
        rest = rest.replace(&format!(" {o} "), " ");
    }
    let ws: Vec<&str> = rest.split_whitespace().collect();
    let lang = THANK.iter().position(|t| ws.iter().any(|w| t.contains(w)));
    if !ws.iter().all(|w| KIND.split(' ').any(|k| k == *w) || THANK.iter().any(|t| t.contains(w))) {
        return None;
    }
    match lang {
        Some(i) => Some(["You're welcome.", "Gern.", "Shagotom."][i]),
        None => (okay && ws.iter().all(|w| ["ok", "okay", "bhai"].contains(w))).then_some("Thik ache."),
    }
}

/// "How do I make you stop if something goes wrong?": about stopping us, not the music.
fn asks_to_stop(w: &str) -> bool {
    const HOW: [&str; 32] = [
        "how",
        "do",
        "can",
        "i",
        "to",
        "make",
        "you",
        "stop",
        "if",
        "something",
        "goes",
        "wrong",
        "when",
        "it",
        "what",
        "which",
        "press",
        "is",
        "the",
        "button",
        "key",
        "space",
        "command",
        "everything",
        "you're",
        "are",
        "doing",
        "should",
        "get",
        "from",
        "working",
        "a",
    ];
    let ws: Vec<&str> = w.split(' ').collect();
    let us = ws.contains(&"you") || ws.contains(&"everything") || w.contains("space command");
    ["how", "what", "which"].contains(&ws[0]) && ws.contains(&"stop") && us && ws.iter().all(|w| HOW.contains(w))
}

/// Where to stop us, with the key as it is set now.
fn stops(key: &str, lang: usize) -> String {
    let big = |k: &str| k.chars().take(1).flat_map(char::to_uppercase).chain(k.chars().skip(1)).collect::<String>();
    let key = key.split('+').map(big).collect::<Vec<_>>().join("+");
    match (key.is_empty(), lang) {
        (false, 1) => format!("Drücken Sie {key}, oder klicken Sie in meinem Fenster auf Stopp. Dann hört alles sofort auf."),
        (true, 1) => "Klicken Sie in meinem Fenster auf Stopp. Dann hört alles sofort auf.".into(),
        (false, 2) => format!("{key} chapo, ba amar window-e Stop chapo. Shob kaj shathe shathe thambe."),
        (true, 2) => "Amar window-e Stop chapo. Shob kaj shathe shathe thambe.".into(),
        (false, _) => format!("Press {key}, or click Stop in my window. Everything I do ends at once."),
        (true, _) => "Click Stop in my window. Everything I do ends at once.".into(),
    }
}

/// The answer, or None: the words are not such a question. `asked`: our last answer was a question, so "thik ache" is a yes.
/// `stop`: the Stop key.
pub(super) fn answer(
    request: &str,
    no_ai: bool,
    asked: bool,
    full: bool,
    stop: &str,
    sends: impl FnOnce() -> Option<Sends>,
) -> Option<String> {
    const STOP: [&[&str]; 3] =
        [&[], &["wie kann ich dich stoppen", "wie stoppe ich dich", "wie kann ich sie stoppen"], &["tomake kivabe thamabo"]];
    let w = flat(request);
    let of = |asked: &[&[&str]; 3]| asked.iter().position(|a| a.contains(&w.as_str()));
    if let Some(i) = of(&STOP).or(asks_to_stop(&w).then_some(0)) {
        return Some(stops(stop, i));
    }
    if let Some(said) = thanks(&w).filter(|_| no_ai || !asked) {
        return Some(said.into());
    }
    let fixed = [&WHO, &FREE, &WRONG, &FORGET].into_iter().chain([&HELLO].into_iter().filter(|_| no_ai));
    if let Some(said) = fixed.into_iter().find_map(|(asked, said)| of(asked).map(|i| said[i])) {
        return Some(said.into());
    }
    if let Some(i) = of(&ASKING) {
        return Some(if full { FULL } else { STANDARD }[i].into());
    }
    let i = of(&DATA)?;
    // The app cannot tell: said so, never "it stays here".
    const MAYBE: [&str; 3] = [
        "Your orders may be sent to the AI you chose.",
        "Ihre Anweisungen gehen vielleicht an die gewählte KI.",
        "Tomar kotha tomar bacha AI-er kache jete pare.",
    ];
    Some(sends().map_or(MAYBE[i].into(), |s| goes(&s, i)))
}

/// Where the person's words go with what is chosen now.
fn goes(s: &Sends, lang: usize) -> String {
    let [order, picture, hears, speaks, all, typed] = [
        [
            "Your order and what it needs from the window go to {}.",
            "Ihre Anweisung und was sie vom Fenster braucht, gehen an {}.",
            "Tomar kotha ar window-er lekha {}-er kache jay.",
        ],
        [
            "Pictures of the window go to {} when it needs to look.",
            "Bilder vom Fenster gehen an {}, wenn ich hinsehen muss.",
            "Dorkar hole window-er chobi {}-er kache jay.",
        ],
        ["What you say goes to {} to be heard.", "Was Sie sprechen, geht an {}.", "Tomar gola {}-er kache jay."],
        ["What I say goes to {} to be spoken.", "Was ich sage, geht an {}.", "Amar uttor {}-er kache jay."],
        ["Your orders stay on this PC.", "Ihre Anweisungen bleiben auf diesem PC.", "Tomar kotha ei PC-tei thake."],
        ["What you type stays on this PC.", "Was Sie tippen, bleibt auf diesem PC.", "Tumi ja lekho ta ei PC-tei thake."],
    ]
    .map(|l| l[lang]);
    let stays = if s.hears.is_some() { typed } else { all };
    let mut said = vec![s.ai.as_ref().map_or(stays.into(), |a| order.replace("{}", a))];
    let more = [(picture, &s.pictures), (hears, &s.hears), (speaks, &s.speaks)];
    said.extend(more.into_iter().filter_map(|(t, to)| to.as_ref().map(|to| t.replace("{}", to))));
    said.push(
        [
            "Web searches and connected apps get what you send them.",
            "Websuchen und verbundene Apps bekommen, was Sie ihnen schicken.",
            "Web search ar connected app-e ja pathao, ta tader kache jay.",
        ][lang]
            .into(),
    );
    said.extend(s.updates.then(|| {
        [
            "Once a day I look on GitHub for a new version and send nothing about you or your orders. \
             To stop that, turn off \"Look for updates\" in Settings, General, or turn on \"Only this PC\".",
            "Einmal am Tag sehe ich auf GitHub nach einer neuen Version und sende dabei nichts über Sie oder Ihre Anweisungen. \
             Abschalten: \"Nach Updates suchen\" unter Einstellungen, Allgemein, oder \"Nur dieser PC\" einschalten.",
            "Dine ekbar ami GitHub-e notun version khuji, tomar ba tomar kothar kichu pathai na. \
             Bondho korte: Settings, General, \"Look for updates\", ba \"Only this PC\" on koro.",
        ][lang]
            .into()
    }));
    said.join(" ")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_greeting_and_a_whole_undo_change() {
        for (said, order) in [
            ("Hello, open Discord", "open Discord"),
            ("oh no! undo it please", "undo that"),
            ("could you open my browser for me", "open google.com"),
            ("type Hello, please put it back", "type Hello, please put it back"),
            ("write \"Good morning!\" in the note", "write \"Good morning!\" in the note"),
            ("open Hello Kitty", "open Hello Kitty"),
            ("hey jude", "hey jude"),
            ("Hello!", "Hello!"),
            ("put it back in the folder", "put it back in the folder"),
            ("open the internet settings", "open the internet settings"),
            ("that was not right", "that was not right"),
        ] {
            assert_eq!(order_in(said), order, "{said}");
        }
    }

    #[test]
    fn where_the_words_go_is_what_is_chosen_now() {
        let to = |t: &str| Some(t.to_string());
        let ask = |s: Sends, q: &str| answer(q, false, false, true, "", || Some(s)).unwrap();
        let also = "Web searches and connected apps get what you send them.";
        let q = "Is my data sent anywhere?";
        assert_eq!(ask(Sends::default(), q), format!("Your orders stay on this PC. {also}"));
        assert_eq!(
            ask(Sends { ai: to("Claude Code"), pictures: to("Claude Code"), ..Default::default() }, q),
            format!(
                "Your order and what it needs from the window go to Claude Code. \
                 Pictures of the window go to Claude Code when it needs to look. {also}"
            )
        );
        // The AI is here and the hearing is not: "your orders stay" would be a lie.
        assert_eq!(
            ask(Sends { hears: to("Deepgram"), speaks: to("ElevenLabs"), ..Default::default() }, q),
            format!(
                "What you type stays on this PC. What you say goes to Deepgram to be heard. \
                 What I say goes to ElevenLabs to be spoken. {also}"
            )
        );
        assert!(
            ask(Sends::default(), "Wohin gehen meine Daten?").starts_with("Ihre Anweisungen bleiben auf diesem PC. Websuchen")
        );
        // The daily look for a new version is named while it is on, and only then.
        let looks = || Sends { updates: true, ..Default::default() };
        let daily = "Once a day I look on GitHub for a new version and send nothing about you or your orders.";
        let said = ask(looks(), "What do you send to the internet?");
        assert!(said.starts_with(&format!("Your orders stay on this PC. {also} {daily}")), "{said}");
        for q in ["Was senden Sie ins Internet?", "amar data ki kothao jay"] {
            assert!(ask(looks(), q).contains("GitHub") && !ask(Sends::default(), q).contains("GitHub"), "{q}");
        }
        assert_eq!(answer(q, true, false, true, "", || None).unwrap(), "Your orders may be sent to the AI you chose.");
    }
}
