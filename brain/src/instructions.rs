//! How the AI works and talks, in one short text that goes with every road to an AI, and the person's own additions to it.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

const OURS: &str = include_str!("instructions.md");
/// More of the person's file would push the order itself out of a small AI's memory.
const MOST: usize = 4000;

static FOLDER: OnceLock<PathBuf> = OnceLock::new();

/// The app's data folder, told once at its start: `instructions.md` in it holds the person's own additions.
pub fn folder(dir: &Path) {
    let _ = FOLDER.set(dir.into());
}

/// Our instructions, then the person's. Read again each time, so a change counts from the next order on.
pub fn text() -> String {
    with(FOLDER.get().and_then(|d| std::fs::read_to_string(d.join("instructions.md")).ok()).as_deref())
}

fn with(own: Option<&str>) -> String {
    let ours = OURS.replace('\r', "");
    match own.map(|t| t.trim_start_matches('\u{feff}').trim()).filter(|t| !t.is_empty()) {
        Some(t) => format!(
            "\n\nHow you work:\n{ours}\nFrom the person, and these come first:\n{}\n",
            t.chars().take(MOST).collect::<String>()
        ),
        None => format!("\n\nHow you work:\n{ours}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_persons_own_come_after_ours() {
        let dir = std::env::temp_dir().join(format!("sc-instructions-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        folder(&dir);
        assert_eq!(text(), with(None), "no file, only ours");
        std::fs::write(dir.join("instructions.md"), "\u{feff}Call me Captain.\r\n").unwrap();
        let t = text();
        std::fs::remove_dir_all(&dir).unwrap();
        assert!(t.starts_with(&with(None)) && t.ends_with("come first:\nCall me Captain.\n"), "{t}");
        assert!(OURS.len() < 1000, "a small AI reads it with every order");
        assert_eq!(with(Some("  \n")), with(None));
    }
}
