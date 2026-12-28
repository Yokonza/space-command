//! Saved routines on disk: their folder, names, and saving without replacing one silently.

use super::*;

impl Hands {
    /// A task, open or ended not long ago, saved as a routine.
    pub(super) fn save_task_routine(&mut self, task: String, name: String, keep_texts: bool) -> Result<Reply, String> {
        let t = self.tasks.get(&task).or_else(|| self.ended.iter().find(|(id, _)| *id == task).map(|(_, t)| t));
        let t = t.ok_or("there is no task with this id, or it ended too long ago")?;
        store(&Routine::save(&name, t, keep_texts)?)?;
        Ok(Reply::Done)
    }

    /// Replays a saved routine in its window; the same replay asked again goes on where it halted.
    pub(super) fn replay_routine(
        &mut self,
        task: String,
        routine: String,
        window: u64,
        texts: Vec<String>,
        from: Option<u32>,
    ) -> Result<Reply, String> {
        self.may_act()?;
        self.reopened(&task, &routine, &texts, window);
        self.scoped(&task, Some(window))?;
        self.see()?;
        // The same replay asked again goes on where it halted, never from the start (review 2).
        let halted = self.halted_replay(&task, &routine, &texts);
        let t = self.tasks.get_mut(&task).ok_or("there is no open task with this id")?;
        let mut replay = match halted {
            Some(replay) => {
                t.renew(self.came);
                replay
            }
            None => {
                let bytes = std::fs::read(routine_path(&routine)?).map_err(|_| "there is no routine with this name")?;
                let r = Routine::from_file(&bytes)?;
                let texts: Vec<_> = texts.iter().map(String::as_str).collect();
                r.replay(&texts)?.beginning_at(from.unwrap_or(1))?
            }
        };
        let mut ask = asker(self.tell.clone());
        hooks::set_active(true);
        let run = replay.run(t, window, &mut ask).map_err(disk)?;
        let last = t.last_number();
        self.worked_in(&task, window);
        Ok(match run {
            Run::Finished => Reply::Replayed { last },
            Run::Halted { step, why } => {
                self.replays.insert(task, (routine, texts, replay));
                // A halted routine waits for the person: their mouse and keys are theirs again.
                hooks::set_active(self.acting());
                Reply::Halted { step: step as u32 + 1, why }
            }
        })
    }

    /// "Show me once" starts: the person's clicks and typing are recorded.
    pub(super) fn record_start(&mut self) -> Result<Reply, String> {
        self.see()?;
        self.shown = (Some(crate::teach::Recorder::start(self.settings.blocked_programs.clone(), &self.stop, self.came)?), None);
        Ok(Reply::Done)
    }

    /// The recording is dropped.
    pub(super) fn record_cancel(&mut self) -> Reply {
        if let Some(r) = self.shown.0.take() {
            r.cancel();
        }
        self.shown.1 = None;
        Reply::Done
    }

    /// The recording ends and is kept to be saved; the person sees its steps and fields.
    pub(super) fn record_keep(&mut self) -> Result<Reply, String> {
        let r = self.shown.0.take().ok_or("I am not recording")?.stop();
        let fields = r.routine("", |_| true).values.into_iter().flatten().collect();
        let reply =
            Reply::Recorded { steps: r.lines(), fields, left_out: r.left_out.clone(), window: crate::teach::window_of(&r) };
        self.shown.1 = Some(r);
        Ok(reply)
    }

    /// The kept recording saved as a routine, with the person's names for its fields.
    pub(super) fn save_recording(&mut self, name: String, fields: Vec<String>, keep: Vec<bool>) -> Result<Reply, String> {
        let r = self.shown.1.as_ref().ok_or("there is no recording to save")?;
        let texts = r.routine("", |_| true).values;
        if r.steps.is_empty() || fields.len() != texts.len() || keep.len() != fields.len() {
            return Err("this recording has no steps, or the fields do not match it".into());
        }
        // The rules of an edit: own names, and no text kept where private text is typed (review 10, #7).
        let given: Vec<_> = (fields.into_iter().zip(keep).zip(texts))
            .map(|((name, k), v)| Some(crate::routine::Field { name, value: v.filter(|_| k) }))
            .collect();
        store(&r.routine(&name, |_| false).edit(&(0..r.steps.len()).collect::<Vec<_>>(), &given, "")?)?;
        // Kept until App drops it once the save is final: a name in use may still be replaced (review 10, #4).
        Ok(Reply::Done)
    }
}

pub(super) fn routine_path(name: &str) -> Result<PathBuf, String> {
    let ok = !name.is_empty() && name.len() <= 64 && name.chars().all(|c| c.is_alphanumeric() || matches!(c, ' ' | '-' | '_'));
    if !ok || name.trim() != name {
        return Err("a routine name may use letters, digits, spaces, - and _".into());
    }
    Ok(data_dir().join("routines").join(format!("{name}.json")))
}

/// The one way a routine reaches disk, from a task or a recording: never empty, never over another (review 8b).
pub(super) fn store(r: &Routine) -> Result<(), String> {
    if r.is_empty() {
        return Err("this routine has no steps, so there is nothing to save".into());
    }
    let path = routine_path(&r.name)?;
    std::fs::create_dir_all(path.parent().unwrap_or(Path::new("."))).map_err(|e| e.to_string())?;
    write_new(&path, &r.to_file()?)
}

/// A saved routine is never replaced without the person's yes (Kimi review 8, #8): the name must be new.
/// Replacing is App's job: it saves under a spare name, then renames it over the old file.
/// Windows names ignore case, so "bench note" is "Bench Note".
fn write_new(path: &Path, bytes: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path).map_err(|e| match e.kind() {
        std::io::ErrorKind::AlreadyExists => "there is already a routine with this name".to_string(),
        _ => e.to_string(),
    })?;
    f.write_all(bytes).map_err(|e| {
        let _ = std::fs::remove_file(path);
        e.to_string()
    })
}

pub(super) fn routines() -> Vec<String> {
    let Ok(dir) = std::fs::read_dir(data_dir().join("routines")) else { return vec![] };
    let mut names: Vec<_> =
        dir.flatten().filter_map(|e| e.path().file_name()?.to_str()?.strip_suffix(".json").map(String::from)).collect();
    names.sort();
    names
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::server::tests::temp_data;

    /// Review 8b: an empty routine never reaches disk, from a task or a recording.
    #[test]
    fn an_empty_routine_is_never_saved() {
        temp_data();
        let r = Routine::from_steps("Empty one", std::iter::empty(), |_| true);
        assert!(store(&r).unwrap_err().contains("no steps"));
        assert!(!routine_path("Empty one").unwrap().exists());
    }

    #[test]
    fn routine_names_cannot_leave_the_folder() {
        for bad in ["", "..\\x", "a/b", "a:b", " lead", "x".repeat(65).as_str()] {
            assert!(routine_path(bad).is_err(), "{bad}");
        }
        assert!(routine_path("Weekly report 2").is_ok());
    }

    /// Kimi review 8, #8: saving under a name in use (any case) is refused, and the first routine stays.
    #[test]
    fn a_routine_is_never_replaced_silently() {
        let dir = std::env::temp_dir().join(format!("sc-hands-dup-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        write_new(&dir.join("Bench Note.json"), b"first").unwrap();
        assert!(write_new(&dir.join("bench note.json"), b"second").unwrap_err().contains("already"));
        assert_eq!(std::fs::read(dir.join("Bench Note.json")).unwrap(), b"first");
        let _ = std::fs::remove_dir_all(dir);
    }
}
