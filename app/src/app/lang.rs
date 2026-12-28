//! r36p: what is heard is plainly another language than the one in Settings, three times in a row.

use super::*;

/// Sentences in a row whose letters were in another script than the chosen language's.
static MISSES: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);

/// The script of a letter: 0 Latin, 1 Bengali, 2 Devanagari, 3 Japanese and Chinese, 4 any other.
fn script(c: char) -> u8 {
    match c as u32 {
        0x41..=0x24f => 0,
        0x980..=0x9ff => 1,
        0x900..=0x97f => 2,
        0x3040..=0x30ff | 0x4e00..=0x9fff => 3,
        _ => 4,
    }
}

/// Most letters of `text` are in another script than `code` is written in. Short texts and "auto" never are.
pub(super) fn other_script(text: &str, code: &str) -> bool {
    let want = match code {
        "en" | "es" | "fr" | "de" => 0,
        "bn" => 1,
        "hi" => 2,
        "ja" => 3,
        _ => return false,
    };
    let letters: Vec<u8> = text.chars().filter(|c| c.is_alphabetic()).map(script).collect();
    letters.len() >= 4 && letters.iter().filter(|&&s| s == want).count() * 2 < letters.len()
}

impl App {
    /// After each final sentence heard: on the third in a row in another script, one line and one button.
    pub(super) fn check_language(&self, text: &str) {
        let code = self.get("/voice/language");
        let code = code.as_str().unwrap_or("en");
        if !other_script(text, code) {
            MISSES.store(0, SeqCst);
            return;
        }
        if MISSES.fetch_add(1, SeqCst) + 1 < 3 {
            return;
        }
        MISSES.store(0, SeqCst);
        let line = "What I heard three times in a row was not in the language set in Settings, Voice.";
        let next = json!({"line": line, "button": "Open Settings", "action": "settings/voice"});
        self.ui.emit("reply", json!({"id": format!("lang{}", sc_core::new_id()), "text": line, "done": true, "next": next}));
    }
}

#[cfg(test)]
mod tests {
    use super::other_script;

    #[test]
    fn plainly_another_script_counts_short_words_and_detect_do_not() {
        assert!(other_script("আমি বাংলায় কথা বলছি", "en"));
        assert!(other_script("Open YouTube for me", "bn"));
        assert!(other_script("Открой браузер", "de"));
        assert!(!other_script("Öffne den Browser", "de"));
        assert!(!other_script("ইউটিউব খোলো", "bn"));
        assert!(!other_script("OK", "bn"));
        assert!(!other_script("আমি বাংলায় কথা বলছি", "auto"));
        assert!(!other_script("YouTube খোলো, তারপর গান চালাও", "bn"));
    }
}
