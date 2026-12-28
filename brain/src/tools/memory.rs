//! The memory tools: a note for this task or for good, and a search of the notes.

use super::*;

impl Kit {
    /// A note for this task only, or saved in the notes (tagged when it is about the project).
    pub(super) fn remember(&self, a: &Value) -> Result<String, String> {
        if a["scope"] == "task" {
            let text = field(a, "text")?.split_whitespace().collect::<Vec<_>>().join(" ");
            self.task_notes.lock().expect("notes").push(text.clone());
            return Ok(format!(
                "Kept for this task only, not in the notes. Tell the person: I'll remember for this task: {text}"
            ));
        }
        let m = self.memory.as_ref().ok_or("Memory is not set up.")?;
        // Tagged as the app's own "remember ... for this project" is; untagged is about the person.
        let tag = if a["scope"] == "project" { "[project] " } else { "" };
        let f = m.remember(&format!("{tag}{}", field(a, "text")?)).map_err(|e| e.to_string())?;
        *self.last_saved.lock().expect("saved") = Some(f.text.clone());
        Ok(format!("Saved to {}. Tell the person: I'll remember: {}", f.path, f.text.strip_prefix(tag).unwrap_or(&f.text)))
    }

    /// This task's notes and the saved notes that share a word with the query.
    pub(super) fn search_memory(&self, a: &Value) -> Result<String, String> {
        let q = field(a, "query")?.to_lowercase();
        let words: Vec<&str> = q.split(|c: char| !c.is_alphanumeric()).filter(|w| w.len() > 2).collect();
        let mut out: Vec<String> = self
            .task_notes()
            .iter()
            .filter(|n| words.iter().any(|w| n.to_lowercase().contains(w)))
            .map(|n| info("this task only", n))
            .collect();
        if let Some(m) = self.memory.as_ref() {
            out.extend(m.search(&q, 5).iter().map(|f| info(&format!("{} > {}", f.path, f.heading), &f.text)));
        } else if out.is_empty() {
            return Err("Memory is not set up.".into());
        }
        if out.is_empty() {
            return Ok("Nothing found in your notes.".into());
        }
        Ok(out.join("\n"))
    }
}
