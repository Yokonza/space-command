//! r33o: the PC itself, on the person's own plain order: "shut down my pc", "restart the computer", "sleep",
//! "log out of windows". "shut down" alone asks which: this PC or Space Command. "shut this thing down" is not the PC.

use super::{Heard, Pc, Power};

const DEVICE: &[&str] = &["pc", "computer", "laptop", "system", "machine", "windows", "device"];
const SOFT: &[&str] = &[
    "my", "the", "this", "now", "please", "right", "whole", "entire", "pls", "plz", "ekhon", "ekhoni", "akhon", "abhi", "ab",
    "jaldi", "taratari", "ektu", "zara", "jara", "bhai", "ta", "ko",
];
/// "Do it" after the act, in Bangla and Hindi.
const DO_IT: &[&str] = &[
    "koro", "korun", "kor", "kore", "koren", "karo", "kar", "karna", "kardo", "karde", "kijiye", "do", "de", "dena", "dijiye",
    "dao", "daw", "den", "din", "dio", "diyo", "parao", "pariye", "dalo", "daalo", "dal", "daal",
];

/// "Computer band kar do", "computer restart koro": a power order with its verb at the end.
pub(super) fn ends_in_do_it(words: &[&str]) -> bool {
    let last = words.iter().rfind(|x| **x != ",");
    last.is_some_and(|x| DO_IT.contains(x)) && matches!(power(words, None), Some(Heard::Do(_)))
}

/// `pick`: the answer to "This PC, or Space Command?": the PC shuts down; Space Command is not a PC order.
pub(super) fn power(words: &[&str], pick: Option<&str>) -> Option<Heard> {
    let w: Vec<&str> = words.iter().copied().filter(|x| !SOFT.contains(x) && *x != ",").collect();
    let device = |x: &[&str]| x.len() == 1 && DEVICE.contains(&x[0]);
    // Any other word after the act may say no, ask or tell: "pc band mat karna", "pc restart kyun ho raha hai".
    let do_it = |x: &[&str]| x.iter().all(|x| DO_IT.contains(x));
    let order = |p| Some(Heard::Do(vec![Pc::Power(p)]));
    match w.as_slice() {
        ["shut", "down"] | ["shutdown"] => match pick {
            Some("This PC") => order(Power::Shutdown),
            Some(_) => None,
            None => Some(Heard::Which("This PC".into(), "Space Command".into())),
        },
        // r35a: "restart" alone, as "shut down" alone: which one.
        ["restart"] | ["reboot"] => match pick {
            Some("This PC") => order(Power::Restart),
            Some(_) => None,
            None => Some(Heard::Which("This PC".into(), "Space Command".into())),
        },
        // r36a: "pc bondho koro", "pc restart dao": the PC is named, so it is the PC.
        [d, "bondho" | "bondo" | "band", rest @ ..] if device(&[d]) && do_it(rest) => order(Power::Shutdown),
        [d, "restart" | "reboot", rest @ ..] if device(&[d]) && do_it(rest) => order(Power::Restart),
        // "Pc sleep mode e dao", "pc ke ghum parao", "pc ko sula do".
        [d, "sleep" | "ghum" | "sula" | "sulao", rest @ ..] | [d, "ke", "ghum", rest @ ..]
            if device(&[d]) && rest.iter().all(|x| DO_IT.contains(x) || ["mode", "e", "in"].contains(x)) =>
        {
            order(Power::Sleep)
        }
        // "Pc theke log out koro", "windows se logout karo".
        [d, "theke" | "se", "log" | "sign", "out" | "off", rest @ ..]
        | [d, "theke" | "se", "logout" | "logoff" | "signout", rest @ ..]
        | [d, "log" | "sign", "out" | "off", rest @ ..]
        | [d, "logout" | "logoff" | "signout", rest @ ..]
            if device(&[d]) && do_it(rest) =>
        {
            order(Power::Logout)
        }
        // r35k: "close the pc": the PC or Space Command, as "shut down" alone.
        ["close", d] if device(&[d]) => match pick {
            Some("This PC") => order(Power::Shutdown),
            Some(_) => None,
            None => Some(Heard::Which("This PC".into(), "Space Command".into())),
        },
        ["sleep"] | ["go", "to", "sleep"] | ["sleep", "mode"] => order(Power::Sleep),
        ["put" | "set", d, "in" | "into" | "to", "sleep", "mode"] if device(&[d]) => order(Power::Sleep),
        // r35a: "log me out" may be of a website too: one question, never a dead end.
        ["log" | "sign", "me", "out" | "off"] => match pick {
            Some("This PC") => order(Power::Logout),
            Some(_) => None,
            None => Some(Heard::Which("This PC".into(), "a website".into())),
        },
        // r33u: "log out" alone may be of a website: the AI's. With "windows" or "pc" it is the PC.
        ["log" | "sign", "out" | "off", rest @ ..] | ["logout" | "logoff" | "signout", rest @ ..] if device(rest) => {
            order(Power::Logout)
        }
        ["shut" | "turn" | "switch" | "power", "down" | "off", rest @ ..] | ["shutdown", rest @ ..] if device(rest) => {
            order(Power::Shutdown)
        }
        ["shut" | "turn" | "switch" | "power", d, "down" | "off"] if device(&[d]) => order(Power::Shutdown),
        ["restart" | "reboot", rest @ ..] if device(rest) => order(Power::Restart),
        ["sleep", rest @ ..] if device(rest) => order(Power::Sleep),
        ["put", d, "to", "sleep"] if device(&[d]) => order(Power::Sleep),
        ["log" | "sign", "out" | "off", "of", rest @ ..] if device(rest) => order(Power::Logout),
        _ => None,
    }
}
/// r36q: the person's own words speak of the PC, Windows, themselves or their account with a word of this kind
/// ("standby the pc", "log off my windows user", "pc ghum dao"): an AI's reading of them as this power order is
/// what they said. Never from text the AI was shown: the caller checks that. Never with a no, a question or a report in
/// them: a small AI misreads "pc band mat karna" (do not).
pub fn power_said(text: &str, p: Power) -> bool {
    let mut t = text.to_lowercase();
    let toks = super::lex::tokens(text);
    if let Some(n) = super::lex::spoken_to(&toks) {
        t = t.split_whitespace().skip(toks[n - 1].1 + 1).collect::<Vec<_>>().join(" ");
    }
    // Words in Bangla or Hindi letters become the ones below, as for the rules.
    let own = |x: &str| match x.is_ascii() {
        true => vec![x.to_string()],
        false => super::lex::tokens(x).into_iter().map(|t| t.0).collect(),
    };
    let w: Vec<String> = t.split(|c: char| !c.is_alphanumeric() && !super::lex::indic(c)).flat_map(own).collect();
    let w: Vec<&str> = w.iter().map(String::as_str).filter(|x| !x.is_empty()).collect();
    let has = |l: &[&str]| w.iter().any(|x| l.contains(x));
    const NO: &[&str] = &["mat", "nahi", "nahin", "nai", "nei", "nah", "without", "cancel", "abort", "করোনা", "কোরোনা"];
    // "Download hole pc bondho koro": when it is done, so not now.
    const IF: &[&str] = &["jodi", "hole", "jokhon", "agar", "jab", "যদি", "হলে", "যখন", "अगर", "जब"];
    const ASKS: &[&str] =
        &["why", "kyun", "keno", "kab", "kokhon", "what", "how", "did", "happens", "remind", "কেন", "কখন", "কবে", "क्यों", "कब"];
    const TOLD: &[&str] = &[
        "raha",
        "rahi",
        "gaya",
        "gayi",
        "gelo",
        "gese",
        "geche",
        "keeps",
        "went",
        "restarted",
        "rebooted",
        "গেল",
        "গেলো",
        "গেছে",
        "হচ্ছে",
        "रहा",
        "रही",
        "गया",
        "गई",
        "गयी",
    ];
    // "The pc shut down again", "my pc is restarting"; "pc restart" and "my pc is slow, restart it" are orders.
    const DID: &[&str] = &[
        "shut",
        "shuts",
        "shutting",
        "turned",
        "turning",
        "switched",
        "switching",
        "logged",
        "logging",
        "restarts",
        "restarting",
        "rebooting",
        "sleeping",
    ];
    let told = matches!(w.as_slice(), ["the" | "my" | "this", d, rest @ ..] if DEVICE.contains(d)
        && rest.iter().find(|x| !["is", "was", "has", "just"].contains(*x)).is_some_and(|x| DID.contains(x)));
    // "Pc sleep mode e ache", "pc sleep mode mein hai": how it is.
    let told = told || w.windows(2).any(|x| ["e", "in", "mein", "mode"].contains(&x[0]) && ["ache", "hai"].contains(&x[1]));
    if super::hear::held_back(text) || has(NO) || has(IF) || has(ASKS) || has(TOLD) || told {
        return false;
    }
    let pair = |a: &[&str], b: &[&str]| w.windows(2).any(|x| a.contains(&x[0]) && b.contains(&x[1]));
    let me_out = w.windows(3).any(|x| ["log", "sign"].contains(&x[0]) && x[1] == "me" && ["off", "out"].contains(&x[2]));
    let logout = pair(&["log", "sign"], &["off", "out"]) || me_out || has(&["logout", "logoff", "signout"]);
    // Off, restart or sleep only of the machine ("turn off my screen" is not the PC); signing out also of "me".
    let about = has(DEVICE) || (matches!(p, Power::Logout) && has(&["me", "my", "account", "user"]));
    let kind = match p {
        Power::Shutdown => {
            has(&["shutdown", "poweroff", "bondho", "bondo", "band"])
                || pair(&["shut", "turn", "switch", "power"], &["down", "off"])
                || w.windows(3).any(|x| x[0] == "shut" && x[1] == "it" && ["down", "off"].contains(&x[2]))
                || (has(&["off"]) && !logout)
        }
        Power::Restart => has(&["restart", "reboot", "restarting", "rebooting"]),
        Power::Sleep => has(&["sleep", "standby", "hibernate", "suspend", "ghum", "ghumao", "ghumaw", "sula", "sulao"]),
        Power::Logout => logout,
        Power::Cancel => false,
    };
    about && kind
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Only a whole order turns the PC off: read by the rules, or by an AI (`power_said`).
    #[test]
    fn a_no_a_question_or_a_report_about_the_pc_does_nothing() {
        use Power::{Logout, Restart, Shutdown, Sleep};
        let known = crate::pc::Known::default();
        let read = |t: &str| crate::pc::heard(t, &known, None);
        for (t, p) in [
            ("pc band karo", Shutdown),
            ("pc band karo abhi", Shutdown),
            ("pc ko band karo", Shutdown),
            ("computer band kar do", Shutdown),
            ("computer ko band karo.", Shutdown),
            ("computer ta bondho koro", Shutdown),
            ("pc bondho koro bhai", Shutdown),
            ("ektu pc ta bondho koro", Shutdown),
            ("pc ta bondho kore dao", Shutdown),
            ("pc ta ekhoni bondho koro plz", Shutdown),
            ("shut down the pc", Shutdown),
            ("pc restart dao", Restart),
            ("laptop restart kar dena", Restart),
            ("restart my computer now", Restart),
            ("sleep the pc", Sleep),
            ("log out of windows", Logout),
            ("pc sleep koro", Sleep),
            ("pc ta sleep mode e dao", Sleep),
            ("pc ke ghum parao", Sleep),
            ("computer ghum pariye dao", Sleep),
            ("pc ko sula do", Sleep),
            ("laptop ko sleep mode mein dalo", Sleep),
            ("পিসি স্লিপ করো", Sleep),
            ("পিসিটা স্লিপ মোডে দাও", Sleep),
            ("পিসি ঘুম পাড়িয়ে দাও", Sleep),
            ("কম্পিউটার ঘুম পাড়িয়ে দাও", Sleep),
            ("पीसी को सुला दो", Sleep),
            ("पीसी को स्लीप मोड में डालो", Sleep),
            ("pc theke log out koro", Logout),
            ("windows theke logout kore dao", Logout),
            ("pc se log out karo", Logout),
            ("computer se sign out kar do", Logout),
            ("পিসি থেকে লগ আউট করো", Logout),
            ("উইন্ডোজ থেকে লগআউট করো", Logout),
            ("पीसी से लॉग आउट करो", Logout),
            ("विंडोज से लॉगआउट कर दो", Logout),
            ("পিসি বন্ধ করো", Shutdown),
            ("পিসিটা এখনই বন্ধ করে দাও।", Shutdown),
            ("কম্পিউটার রিস্টার্ট করো", Restart),
            ("पीसी बंद करो", Shutdown),
            ("पीसी को बंद कर दो।", Shutdown),
            ("कंप्यूटर रीस्टार्ट करो", Restart),
        ] {
            assert_eq!(read(t), Some(Heard::Do(vec![Pc::Power(p)])), "{t}");
            assert!(power_said(t, p), "an AI's reading of: {t}");
        }
        // Only the AI reads these: what stands before the order is a reason, no report.
        for (t, p) in [("my pc is slow, restart it", Restart), ("this laptop is hot, shut it down", Shutdown)] {
            assert!(power_said(t, p), "an AI's reading of: {t}");
        }
        for t in [
            "pc sleep koro na",
            "pc ke ghum pariyo na",
            "pc ko mat sulao",
            "pc sleep mat karna",
            "pc keno sleep hoy",
            "pc sleep ho gaya",
            "pc sleep mode e ache",
            "pc sleep mode mein hai",
            "pc theke log out koro na",
            "pc se log out mat karo",
            "windows theke keno log out hoye gelo",
            "computer, sleep koro na",
            "পিসি স্লিপ কোরো না",
            "পিসি কেন স্লিপ হয়",
            "পিসি স্লিপ মোডে আছে",
            "পিসি থেকে লগ আউট কোরো না",
            "पीसी को मत सुलाओ",
            "पीसी स्लीप क्यों हो गया",
            "पीसी स्लीप मोड में है",
            "पीसी से लॉग आउट मत करो",
            "পিসি বন্ধ কোরো না",
            "পিসি বন্ধ করোনা",
            "পিসি কেন বন্ধ হলো",
            "পিসি বন্ধ হয়ে গেছে",
            "ডাউনলোড হলে পিসি বন্ধ করো",
            "पीसी बंद मत करो",
            "पीसी बंद नहीं करना",
            "पीसी क्यों बंद हो गया",
            "अगर डाउनलोड हो गया तो पीसी बंद करो",
            "download hole pc bondho koro",
            "my pc is restarting",
            "my computer was shutting down",
            "the pc has just shut down",
            "this laptop is just turning off",
            "computer, band karo",
            "কম্পিউটার, বন্ধ করো",
            "hey computer band karo",
            "pc band mat karna",
            "computer band nahi karna",
            "pc mat band karo",
            "pc ta bondho koro na",
            "pc bondho korio na",
            "pc bondho hoye gelo",
            "pc band ho gaya",
            "pc restart kyun ho raha hai",
            "pc keno bondho hoy",
            "don't shut down the pc",
            "never restart my computer",
            "do not put the pc to sleep",
            "don't log out of windows",
            "why did the pc shut down",
            "what happens if I shut down the pc",
            "the pc shut down again",
            "my computer restarted",
            "remind me to shut down the pc",
            "shut down the pc when it is done",
            "cancel the pc shutdown",
        ] {
            let done = matches!(read(t), Some(Heard::Do(o) | Heard::Then(o, _)) if o.iter().any(|o| matches!(o, Pc::Power(_))));
            assert!(!done, "{t}");
            for p in [Shutdown, Restart, Sleep, Logout] {
                assert!(!power_said(t, p), "an AI's reading of: {t}");
            }
        }
    }

    /// r36q: odd words of the person's own for the PC itself count; another thing, or another kind, does not.
    #[test]
    fn the_persons_odd_words_for_the_pc_itself() {
        for (t, p) in [
            ("standby the pc", Power::Sleep),
            ("log off my windows user", Power::Logout),
            ("sign me out of my account", Power::Logout),
            ("pc ta ghum pare dao", Power::Sleep),
            ("kill the power on this computer, turn it off", Power::Shutdown),
            ("reboot the machine real quick", Power::Restart),
        ] {
            assert!(power_said(t, p), "{t}");
        }
        for (t, p) in [
            ("turn off my screen", Power::Shutdown),
            ("standby the pc", Power::Shutdown),
            ("log off my windows user", Power::Shutdown),
            ("close discord", Power::Shutdown),
            ("summarize this page about restarting", Power::Restart),
            ("sleep music please", Power::Sleep),
        ] {
            assert!(!power_said(t, p), "{t}");
        }
    }
}
