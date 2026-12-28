//! "Make a problem report" (Settings, About): one text file on this PC for the person to read and share, or not. Nothing
//! is sent. What the person said, wrote or opened is not in it, and neither are keys, folders or the name of the user.

use crate::{app::App, store, win};
use serde_json::Value;
use std::fmt::Write;
use std::path::PathBuf;

/// What went wrong while the app quit (`quit_log`).
pub fn quit_file() -> PathBuf {
    std::env::temp_dir().join("SpaceCommand-quit.log")
}

/// Writes the report, shows it in its folder and gives its path.
pub async fn make(a: &std::sync::Arc<App>) -> Result<String, String> {
    let parts = crate::cli::parts(a).await;
    let home = std::env::var("USERPROFILE").unwrap_or_default();
    let quit = std::fs::read_to_string(quit_file()).unwrap_or_default();
    let text = without_user(&text(&parts, &a.state(), &a.history.all(), &quit), &home);
    let file = store::dir().join("problem-report.txt");
    std::fs::write(&file, text).map_err(|e| format!("Could not write the report: {}", store::plain_io(&e)))?;
    use std::os::windows::process::CommandExt;
    // Not opened is no failure: the page says where the file is.
    let _ =
        std::process::Command::new(sc_hands::win_exe("explorer.exe")).raw_arg(format!("/select,\"{}\"", file.display())).spawn();
    Ok(file.display().to_string())
}

type Part = (&'static str, Result<String, String>, bool);

fn text(parts: &[Part], state: &store::AppState, history: &[store::Done], quit: &str) -> String {
    let mut t = String::from(
        "Space Command problem report\n\nThis file is only on your PC. Nothing was sent. Read it, take out what you do not want to share, and add what\nyou did and what went wrong. What you said or wrote, your windows, files and keys are not in it.\n",
    );
    let hw = win::hardware();
    let _ = writeln!(t, "\nVersion {}, Windows build {}, {}", state.version, win::windows_build(), state.locale);
    let _ = writeln!(
        t,
        "{} ({} threads), {} MB memory, {} ({} MB)",
        hw["cpu"], hw["threads"], hw["ram_mb"], hw["gpu"], hw["vram_mb"]
    );

    t.push_str("\nParts\n");
    for (name, r, _) in parts {
        let _ = match r {
            Ok(m) => writeln!(t, "  ok       {name}: {}", plain(m)),
            Err(e) => writeln!(t, "  PROBLEM  {name}: {}", plain(e)),
        };
    }

    t.push_str("\nSettings\n");
    for (role, who) in &state.roles {
        let _ = writeln!(t, "  {role}: {}", who.as_deref().unwrap_or("none"));
    }
    // Named one by one: other settings hold folders, programs and words of the person.
    for p in [
        "control/mode",
        "control/access",
        "control/trust",
        "voice/mode",
        "voice/language",
        "voice/live",
        "voice/wake_word",
        "general/light",
        "general/keep_ready",
        "look/scale",
        "overlay/hide_when_idle",
        "privacy/device_only",
        "privacy/send_screen",
    ] {
        let _ = writeln!(t, "  {p}: {}", state.settings.pointer(&format!("/{p}")).unwrap_or(&Value::Null));
    }

    t.push_str("\nLast requests, newest first (how they ended, not what they were)\n");
    for d in history.iter().take(30) {
        let steps: Vec<_> = d.steps.iter().map(|s| format!("{} {} ms", s.outcome, s.ms)).collect();
        let marks: Vec<_> = d.trace.iter().map(|(m, ms)| format!("{m} {ms}")).collect();
        let _ = writeln!(
            t,
            "  {} {} in {} ms; steps: [{}]; marks: [{}]",
            d.when,
            d.outcome,
            d.ms,
            steps.join(", "),
            marks.join(", ")
        );
    }

    t.push_str("\nProblems while closing\n");
    let lines: Vec<_> = quit.lines().collect();
    for l in &lines[lines.len().saturating_sub(20)..] {
        let _ = writeln!(t, "  {}", plain(l));
    }
    t
}

/// A message of a part or a service can repeat what it was given: quoted texts become their length, and what looks like
/// a key (long, letters and digits mixed) goes.
fn plain(message: &str) -> String {
    let inside = |c: char| c.is_ascii_alphanumeric() || "-_".contains(c);
    let mut out = String::new();
    for piece in sc_brain::planner::redact(message).split_inclusive(|c| !inside(c)) {
        let word = piece.trim_end_matches(|c| !inside(c));
        let has = |f: fn(&char) -> bool| word.chars().any(|c| f(&c));
        let key = word.len() >= 20 && has(char::is_ascii_digit) && has(char::is_ascii_alphabetic);
        out.push_str(if key { "<left out>" } else { word });
        out.push_str(&piece[word.len()..]);
    }
    out
}

/// Paths in it name the person's own folder: `home` becomes %USERPROFILE%, in any case and with either slash.
fn without_user(text: &str, home: &str) -> String {
    if home.len() < 4 {
        return text.into();
    }
    let same = |s: &str| s.to_ascii_lowercase().replace('/', "\\");
    let (low, find) = (same(text), same(home));
    let mut out = String::new();
    let mut at = 0;
    while let Some(i) = low[at..].find(&find) {
        out.push_str(&text[at..at + i]);
        out.push_str("%USERPROFILE%");
        at += i + find.len();
    }
    out + &text[at..]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_report_has_what_failed_and_no_typed_text_window_title_or_key() {
        let mut state = store::Saved::load(std::path::Path::new("no such file")).state;
        state.roles.insert("brain".into(), Some("ollama:qwen".into()));
        state.settings["privacy"]["folders"] = serde_json::json!(["D:\\Divorce"]);
        let d = store::Done {
            id: "1".into(),
            text: "write to Maya about the money".into(),
            when: "2026-12-26T00:00:00Z".into(),
            outcome: "Partial".into(),
            ms: 900,
            usd: 0.0,
            steps: vec![store::StepLine { text: "Write \"I owe you\" in Message".into(), outcome: "Unknown".into(), ms: 40 }],
            stages: vec![],
            trace: vec![("planned".into(), 300)],
            hands_task: None,
            private: true,
            person: false,
            window: Some(("chat.exe".into(), "Maya".into())),
            checks: vec![],
        };
        // A service that answers with the key it was given, and a window's title in quotes.
        let conn = store::Conn { message: "sk-live".into(), account: Some("rosa@example.org".into()), ..Default::default() };
        state.connections.insert("openai".into(), conn);
        let quit = "unix 5: c:/users/rosa/y was busy\nunix 6: Incorrect API key provided: sk-proj-a1B2c3D4e5F6g7H8i9. Window \"Maya - Chat\"";
        let parts = [
            ("store", Ok("settings at C:\\Users\\Rosa\\x".into()), true),
            ("hands", Err("Hands did not start in 15 seconds.".into()), true),
        ];
        let t = without_user(&text(&parts, &state, &[d], quit), "C:\\Users\\Rosa");
        for has in [
            "PROBLEM  hands: Hands did not start",
            "brain: ollama:qwen",
            "Partial in 900 ms; steps: [Unknown 40 ms]; marks: [planned 300]",
            "settings at %USERPROFILE%\\x",
            "unix 5: %USERPROFILE%/y was busy",
            "key provided: <left out>. Window <11>",
            "Nothing was sent",
        ] {
            assert!(t.contains(has), "{has} is missing in:\n{t}");
        }
        for not in ["Maya", "money", "owe", "chat.exe", "Divorce", "osa", "sk-", "g7H8", "example.org"] {
            assert!(!t.contains(not), "{not} stands in:\n{t}");
        }
    }
}
