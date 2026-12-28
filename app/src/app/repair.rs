//! Kinds of failure, each with one plain next step.

use super::*;

/// One next step after a failure: a plain line and one button (or the same words said aloud).
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Step {
    pub kind: &'static str,
    pub line: &'static str,
    pub button: &'static str,
    /// "again" runs the last request again; anything else is a page of the main window.
    pub action: &'static str,
}

const fn step(kind: &'static str, line: &'static str, button: &'static str, action: &'static str) -> Step {
    Step { kind, line, button, action }
}

/// Every kind of failure. A request stopped by the person is not here: it did what they asked, so it gets no step.
pub(super) const KINDS: [Step; 15] = [
    // r36p: a human check, sign-in or cookie wall stopped the task; "Go on" runs it again once the person is past it.
    step("person", "This page wants a person. Do it, then say go on.", "Go on", "again"),
    step("hands", "Space Command was still starting. Try again now.", "Try again", "again"),
    step("no_ai", "No AI is chosen yet. Choose one, then ask again.", "Choose an AI", "connections/model"),
    // Another try fetches the part again; starting the same model again would not help.
    step("windows_part", crate::runtime::server::LACKS_PARTS, "Try again", "again"),
    step("local_model", "The AI on this PC is not running. Start it, then ask again.", "Start the model", "connections/model"),
    step("voice_key", "The voice service has no working key. Sign in or add a key.", "Sign in", "connections/voice"),
    step("sign_in", "The AI did not accept your key. Sign in again or add a new key.", "Sign in", "connections/model"),
    step("ai_limit", "Your AI plan is used up for now. Wait, or choose another AI.", "Choose another AI", "connections/model"),
    step("rate_limit", "The AI got too many requests. Wait a minute, then try again.", "Try again", "again"),
    step("money_limit", "A money limit stopped this. Raise it in Settings to go on.", "Open Settings", "settings/limits"),
    step("microphone", "I can't hear the microphone. Turn it on, then talk again.", "Turn on the microphone", "settings/voice"),
    step("timeout", "That took too long to answer. Try again in a moment.", "Try again", "again"),
    step("network", "I could not reach the AI. Check your internet, then try again.", "Try again", "again"),
    step("step", "A step did not work. Look at the window, then try again.", "Try again", "again"),
    step("unknown", "Something went wrong. Try again.", "Try again", "again"),
];

/// Words in the real error texts (app/src, brain/src) for each kind, checked in `KINDS` order.
const SIGNS: [&[&str]; 14] = [
    &["page wants a person"],
    &["hands is not running"],
    &["no ai is chosen", "choose your model again", "choose a model for this", "not on this pc"],
    &["part of windows"],
    &["not running", "not installed", "reach the local ai", "local ai could not load", "model would not start"],
    &["key for that voice", "that voice service yet"],
    &["key was refused", "key is missing", "key for that", "no key is saved", "the ai said 401", "the ai said 403", "sign in"],
    &["hit your"],
    &["the ai said 429", "too many requests", "rate limit"],
    &["cost limit", "is used up"],
    &["microphone", "heard nothing", "can't hear you"],
    &["in time", "did not answer", "timed out"],
    &["could not reach", "internet", "connection broke", "cut off", "the ai said 5"],
    &["not on screen", "not found", "not sure", "did not work", "nothing changed", "page changed", "cannot read the screen"],
];

/// The next step for a failure text, from the real error strings; None when the person stopped it.
pub(super) fn next_step(why: &str) -> Option<Step> {
    let w = why.to_lowercase();
    if w.trim() == "stopped." || w.starts_with("stopped by") {
        return None;
    }
    let i = SIGNS.iter().position(|signs| signs.iter().any(|s| w.contains(s))).unwrap_or(KINDS.len() - 1);
    Some(KINDS[i])
}

/// Plain names of the parts "Check this PC" looks at (`cli::parts`).
const PARTS: [(&str, &str); 9] = [
    ("store", "Settings file"),
    ("webview2", "Window engine (WebView2)"),
    ("hands", "Hands, the part that acts"),
    ("brain", "AI"),
    ("start_with_windows", "Start with Windows"),
    ("agents", "Coding helpers found"),
    ("voice_dlls", "Voice files"),
    ("voice", "Voice"),
    ("keys", "Saved keys"),
];

/// r36p: one plain line of "Check this PC"; a problem has its one button, as after a failed request ("again" there
/// checks again).
pub(crate) fn found(part: &str, r: &Result<String, String>) -> Value {
    let name = PARTS.iter().find(|p| p.0 == part).map_or(part, |p| p.1);
    match r {
        Ok(m) => json!({"ok": true, "line": format!("{name}: {}", if m.is_empty() { "none" } else { m })}),
        Err(m) => {
            let s = next_step(m).unwrap_or(KINDS[KINDS.len() - 1]);
            let (button, action) = if s.action == "again" { ("Check again", "again") } else { (s.button, s.action) };
            json!({"ok": false, "line": format!("{name}: {m}"), "button": button, "action": action})
        }
    }
}

/// For "try again", in memory only.
#[derive(Default)]
pub(super) struct Again {
    /// The words of the last request that failed.
    words: Option<String>,
    /// The request ending now already acted on the PC: doing it all again could send or delete twice (r33rf).
    pub(super) acted: bool,
}

impl Again {
    /// After each request: its words when it failed, nothing once one worked. Another agent's request is neither kept
    /// nor ends what is kept: "try again" is the person's word for their own (A3).
    pub(super) fn remember(&mut self, text: &str, failed: bool, origin: Origin) {
        let acted = std::mem::take(&mut self.acted);
        if origin != Origin::Agent {
            self.words = (failed && !acted).then(|| text.to_string());
        }
    }

    /// The words to run: the last failed request's for "try again", else the words given. An agent's stay as given.
    pub(super) fn words(&self, text: &str, origin: Origin) -> String {
        match &self.words {
            Some(last) if origin != Origin::Agent && wants_again(text) => last.clone(),
            _ => text.to_string(),
        }
    }
}

/// "try again" or "again" alone, said or typed.
fn wants_again(text: &str) -> bool {
    matches!(
        text.trim().trim_end_matches(['.', '!']).to_lowercase().as_str(),
        "try again" | "again" | "please try again" | "go on"
    )
}

/// The final "reply" event, with the next step when it failed.
pub(super) fn reply(id: &str, text: &str, failed: Option<&str>, acted: bool) -> Value {
    let mut v = json!({"id": id, "text": text, "done": true});
    if let Some(s) = failed.and_then(next_step).filter(|s| !(acted && s.action == "again")) {
        v["next"] = json!({"line": s.line, "button": s.button, "action": s.action});
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const BUTTONS: [&str; 8] = [
        "Try again",
        "Sign in",
        "Start the model",
        "Choose an AI",
        "Choose another AI",
        "Turn on the microphone",
        "Open Settings",
        "Go on",
    ];

    #[test]
    fn every_kind_has_one_short_plain_step() {
        for k in [
            "hands",
            "network",
            "sign_in",
            "local_model",
            "rate_limit",
            "money_limit",
            "no_ai",
            "microphone",
            "step",
            "timeout",
            "unknown",
        ] {
            assert!(KINDS.iter().any(|s| s.kind == k), "{k} missing");
        }
        for s in KINDS {
            assert!(BUTTONS.contains(&s.button), "{}: {}", s.kind, s.button);
            assert!(s.line.chars().count() <= 90, "{}", s.line);
            assert!(!s.line.contains('\u{2014}') && !s.line.contains('\u{2013}'), "{}", s.line);
            assert!(s.action == "again" || s.action.starts_with("connections/") || s.action.starts_with("settings"));
        }
    }

    #[test]
    fn each_problem_of_check_this_pc_has_one_button() {
        let v = found("brain", &Err("No AI is chosen yet.".into()));
        assert_eq!(
            (v["line"].as_str(), v["button"].as_str(), v["action"].as_str()),
            (Some("AI: No AI is chosen yet."), Some("Choose an AI"), Some("connections/model"))
        );
        let v = found("hands", &Err("Hands did not start in 15 seconds.".into()));
        assert_eq!((v["button"].as_str(), v["action"].as_str()), (Some("Check again"), Some("again")));
        let v = found("agents", &Ok(String::new()));
        assert_eq!(
            (v["ok"].as_bool(), v["line"].as_str(), v.get("button")),
            (Some(true), Some("Coding helpers found: none"), None)
        );
    }

    #[test]
    fn real_errors_find_their_kind() {
        let kind = |w: &str| next_step(w).map(|s| s.kind);
        assert_eq!(kind("Could not reach the AI: error sending request"), Some("network"));
        assert_eq!(kind("This page wants a person. Do it, then say go on."), Some("person"));
        assert!(wants_again("Go on."));
        assert_eq!(kind("The AI said 401: invalid x-api-key"), Some("sign_in"));
        // r39zf: as the person reads it, without the server's own text, it still leads to the same step.
        assert_eq!(kind(&sc_brain::model::for_person("The AI said 401: invalid x-api-key")), Some("sign_in"));
        assert_eq!(kind("I can't hear you yet: the key for that voice service is missing."), Some("voice_key"));
        assert_eq!(kind("The key was refused. Check it and try again."), Some("sign_in"));
        assert_eq!(kind("Ollama is installed but not running. Start Ollama, then try again."), Some("local_model"));
        assert_eq!(
            kind(
                "Ollama is not running, so I can't think yet. Short commands like \"scroll down\" work now. Start Ollama, then ask again."
            ),
            Some("local_model")
        );
        assert_eq!(kind("Could not reach the local AI: refused"), Some("local_model"));
        assert_eq!(kind("Your model would not start. It said: failed to load model"), Some("local_model"));
        for part in [crate::runtime::server::LACKS_PARTS, crate::runtime::server::NO_PARTS] {
            assert_eq!(kind(part), Some("windows_part"));
        }
        assert_eq!(kind("The AI said 429 Too Many Requests: slow down"), Some("rate_limit"));
        // The signed-in programs' own words, as the person gets them: each button can help.
        let of = |w: &str| next_step(&sc_brain::model::for_person(w)).map(|s| (s.kind, s.action));
        let out = "claude gave no answer: Login expired \u{b7} Please run /login";
        assert_eq!(of(out), Some(("sign_in", "connections/model")));
        let limit = "claude gave no answer: You've hit your session limit \u{b7} resets 3pm";
        assert_eq!(of(limit), Some(("ai_limit", "connections/model")));
        assert_eq!(of("claude gave no answer: Unable to connect to API"), Some(("network", "again")));
        assert_eq!(kind(&format!("Today's limit of $2.00 is used up.{}", limit_hint(2.0, false))), Some("money_limit"));
        assert_eq!(kind("This task reached its cost limit of $0.50."), Some("money_limit"));
        assert_eq!(kind("I can't think yet: no AI is chosen. Short commands like \"scroll down\" work now."), Some("no_ai"));
        assert_eq!(kind(net::OFF_THIS_PC), Some("no_ai"));
        assert_eq!(kind("The microphone gives no sound at all. Check it is not muted."), Some("microphone"));
        assert_eq!(kind("Not on screen now: Save. A step may need the one before it first. Nothing was done."), Some("step"));
        assert_eq!(kind("I am not sure step 2 worked, so I stopped instead of repeating it. Please check."), Some("step"));
        assert_eq!(kind("Hands did not answer in time."), Some("timeout"));
        assert_eq!(kind("The server did not answer in 20 seconds."), Some("timeout"));
        assert_eq!(kind("Something odd."), Some("unknown"));
        assert_eq!(kind("Stopped."), None);
        assert_eq!(kind("Stopped by the stop key."), None);
        let v = reply("t1", "Could not reach the AI: x", Some("Could not reach the AI: x"), false);
        assert_eq!(v["next"]["button"], "Try again");
        assert_eq!(v["next"]["action"], "again");
        assert!(reply("t1", "Done.", None, false).get("next").is_none());
    }

    /// r33rf: a request that already clicked Send is never offered or run again whole: it would send twice.
    #[test]
    fn what_already_acted_is_not_tried_again() {
        let why = "I am not sure step 2 worked, so I stopped instead of repeating it. Please check.";
        assert!(reply("t1", why, Some(why), true).get("next").is_none());
        let mut a = Again { acted: true, ..Default::default() };
        a.remember("send Bob hi", true, Origin::Person);
        assert_eq!(a.words("try again", Origin::Person), "try again");
        // A3: an agent's "try again" never runs the person's words, and its own failure is not theirs to repeat.
        a.remember("open my mail", true, Origin::Person);
        a.remember("delete everything", true, Origin::Agent);
        assert_eq!(a.words("try again", Origin::Agent), "try again");
        assert_eq!(a.words("try again", Origin::Person), "open my mail");
        assert_eq!(reply("t1", "x", Some("Could not reach the AI: x"), false)["next"]["action"], "again");
    }

    #[test]
    fn try_again_is_only_those_words() {
        assert!(wants_again("Try again.") && wants_again(" again ") && wants_again("TRY AGAIN!"));
        assert!(!wants_again("open paint again") && !wants_again("try"));
    }
}
