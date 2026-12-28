//! Memory: the notes the AI keeps, in words and on the Memory page.

use super::*;

impl App {
    pub(super) fn memory(&self) -> Result<Arc<Memory>, String> {
        let mut notes = lock(&self.notes);
        if let Some(m) = notes.as_ref() {
            return Ok(m.clone());
        }
        let s = self.settings();
        let vault = s["memory"]["vault"].as_str().map(PathBuf::from);
        let folders: Vec<String> = serde_json::from_value(s["memory"]["folders"].clone()).unwrap_or_default();
        let m = Arc::new(Memory::open(vault.as_deref(), &folders).map_err(|e| format!("Could not open your notes: {e}"))?);
        Ok(notes.insert(m).clone())
    }

    const INBOX: &str = "Space Command Inbox.md";

    pub fn memory_list(&self, query: &str) -> Result<Vec<Value>, String> {
        let m = self.memory()?;
        // The page shows notes changed outside too: the shared index is read again here.
        m.reindex().map_err(|e| e.to_string())?;
        let date =
            |rel: &str| std::fs::metadata(m.root().join(rel)).and_then(|x| x.modified()).map(store::iso).unwrap_or_default();
        let inbox = m.read(Self::INBOX).map(|t| t.0).unwrap_or_default();
        let mut out: Vec<Value> = inbox
            .lines()
            .filter_map(|l| l.strip_prefix("- "))
            .filter(|l| l.to_lowercase().contains(&query.to_lowercase()))
            .map(|l| {
                let (scope, text) = crate::quick::scope(l);
                json!({"id": format!("inbox:{l}"), "text": text, "scope": scope, "source": "Added by you", "date": date(Self::INBOX)})
            })
            .collect();
        if !query.trim().is_empty() {
            out.extend(m.search(query, 30).into_iter().filter(|f| f.path != Self::INBOX).map(|f| {
                json!({"id": format!("note:{}", f.path), "text": f.text, "source": f.path, "date": date(&f.path), "heading": f.heading})
            }));
        }
        Ok(out)
    }

    /// "remember ...", "what do you remember?", "forget that". None: "forget that" with nothing
    /// saved here, left to the brain (it may have saved the fact, or the person means "start over").
    pub(super) fn memory_words(&self, m: crate::quick::Mem) -> Option<Result<(String, &'static str), String>> {
        use crate::quick::{Mem, scope};
        let last = lock(&self.kept).take();
        if m == Mem::ForgetLast && last.is_none() {
            return None;
        }
        let r = self.memory().and_then(|mem| match m {
            Mem::Save(line) => {
                let f = mem.remember(&line).map_err(|e| e.to_string())?;
                *lock(&self.kept) = Some(f.text.clone());
                Ok(match scope(&f.text) {
                    ("you", t) => format!("Remembering: {t}."),
                    (s, t) => format!("Remembering for {s}: {t}."),
                })
            }
            Mem::List => {
                // Grouped by scope, with no brackets: the voice skips words in brackets.
                let facts = mem.inbox();
                let part = |name: &str, label: &str| {
                    let f: Vec<&str> = facts.iter().map(|l| scope(l)).filter(|(s, _)| *s == name).map(|(_, t)| t).collect();
                    (!f.is_empty()).then(|| format!("{label}: {}.", f.join("; ")))
                };
                let all: Vec<String> =
                    [part("you", "About you"), part("this project", "For this project"), part("this task", "For this task")]
                        .into_iter()
                        .flatten()
                        .collect();
                *lock(&self.kept) = last;
                Ok(if all.is_empty() { "I have not saved anything yet.".into() } else { all.join(" ") })
            }
            Mem::ForgetLast => {
                let line = last.unwrap_or_default();
                Ok(match mem.forget(&line).map_err(|e| e.to_string())? {
                    true => format!("Forgotten: {}.", scope(&line).1),
                    false => "That was already gone from your notes.".into(),
                })
            }
        });
        Some(r.map(|t| (t, "Applied")))
    }

    pub fn memory_save(&self, note: &str) -> Result<(), String> {
        if note.trim().is_empty() {
            return Err("The note is empty.".into());
        }
        self.memory()?.remember(note).map(|_| ()).map_err(|e| e.to_string())
    }

    /// Removes a line from the inbox. Notes in the vault are changed in the vault itself.
    pub fn memory_delete(&self, id: &str) -> Result<(), String> {
        let Some(line) = id.strip_prefix("inbox:") else {
            return Err("This comes from one of your notes. Change it in that note.".into());
        };
        let m = self.memory()?;
        let (text, rev) = m.read(Self::INBOX).map_err(|e| e.to_string())?;
        let want = format!("- {line}");
        let kept: Vec<&str> = text.lines().filter(|l| *l != want).collect();
        if kept.len() == text.lines().count() {
            return Err("That note is already gone.".into());
        }
        m.save(Self::INBOX, &(kept.join("\n") + "\n"), Some(&rev)).map(|_| ()).map_err(|e| e.to_string())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::app::tests::*;

    fn texts_in(dir: &std::path::Path) -> String {
        std::fs::read_dir(dir)
            .into_iter()
            .flatten()
            .flatten()
            .map(|e| if e.path().is_dir() { texts_in(&e.path()) } else { std::fs::read_to_string(e.path()).unwrap_or_default() })
            .collect()
    }

    /// Review 9, #4: a fact for this task never reaches another brain.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_task_only_fact_stays_with_its_brain() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("tasknote2", &ear, Slow(vec![(0, "Four.")]));
        a.ask("what is one plus one").await.unwrap();
        a.ask("remember for this task: the code word is violet").await.unwrap();
        a.edit(|s| s.state.roles.insert("brain".into(), Some("other".into())));
        *lock(&a.model) = Some(("other".into(), Arc::new(Slow(vec![(0, "Four.")]))));
        a.ask("what is two plus two").await.unwrap();
        assert!(a.kit().await.task_notes().is_empty(), "{:?}", a.kit().await.task_notes());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 9c, #3: from a fresh app with no turns yet, a fact kept for this task never reaches the brain chosen
    /// after it.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_first_task_fact_stays_with_its_brain() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("tasknote3", &ear, Slow(vec![(0, "Four.")]));
        a.ask("remember for this task: the code word is violet").await.unwrap();
        a.edit(|s| s.state.roles.insert("brain".into(), Some("other".into())));
        *lock(&a.model) = Some(("other".into(), Arc::new(Slow(vec![(0, "Four.")]))));
        a.ask("what is two plus two").await.unwrap();
        assert!(a.kit().await.task_notes().is_empty(), "{:?}", a.kit().await.task_notes());
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 8, B7: "remember ... for this task" said on its own never reaches the notes; it serves the next
    /// request only.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_task_only_fact_never_reaches_the_notes() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("tasknote", &ear, Slow(vec![(0, "Four.")]));
        a.ask("remember for this task: the code word is violet").await.unwrap();
        a.ask("what is two plus two").await.unwrap();
        assert!(a.kit().await.task_notes().iter().any(|n| n.contains("violet")), "the next request has it");
        a.ask("what is three plus one").await.unwrap();
        assert!(a.kit().await.task_notes().is_empty(), "gone after that task");
        assert!(!texts_in(&dir.join("vault")).contains("violet"), "never in the notes");
        // Review 8b, ranked #11: nor in History, which lasts.
        assert!(!texts_in(&dir).contains("violet"), "never in History");
        assert!(a.history("").iter().any(|d| d["text"] == "remember for this task: your text"));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 8b, ranked #11: one index of the notes. A note added or removed on the Memory page is what the AI
    /// finds next, never a stale copy.
    #[tokio::test(flavor = "multi_thread")]
    async fn one_memory_index_serves_the_page_and_the_ai() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("oneindex", &ear, Slow(vec![]));
        let kit = a.kit().await;
        let found = |k: &Kit| k.memory.as_ref().unwrap().search("locker", 5).len();
        assert_eq!(found(&kit), 0);
        a.memory_save("my locker is 88").unwrap();
        assert_eq!(found(&kit), 1, "added on the page");
        a.memory_delete("inbox:my locker is 88").unwrap();
        assert_eq!(found(&kit), 0, "removed on the page");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Human rule 7: remember, list and forget work in words with no AI, and each fact shows its scope.
    #[tokio::test(flavor = "multi_thread")]
    async fn memory_in_words_shows_scopes_and_forgets() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("memory", &ear, Slow(vec![]));
        let say = |t: &'static str| {
            let a = a.clone();
            async move { a.run(t, Origin::Person, Arc::new(Cancel::default())).await.unwrap().0 }
        };
        assert_eq!(say("Remember that I like short replies.").await, "Remembering: I like short replies.");
        assert_eq!(say("remember for this project: the repo is on D").await, "Remembering for this project: the repo is on D.");
        assert_eq!(say("what do you remember?").await, "About you: I like short replies. For this project: the repo is on D.");
        let listed = a.memory_list("").unwrap();
        assert_eq!(listed[1]["scope"], "this project");
        assert_eq!(listed[1]["text"], "the repo is on D");
        assert_eq!(say("forget that").await, "Forgotten: the repo is on D.");
        assert_eq!(a.memory_list("").unwrap().len(), 1);
        let _ = std::fs::remove_dir_all(dir);
    }
}
