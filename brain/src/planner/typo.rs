//! r35d: "fix the typo in this sentence" with a small AI, by fixed steps: the one text box is read, the AI only
//! corrects that text, the corrected text is written back and checked. A small AI given the whole task typed the
//! request itself into the box.

use super::*;

/// "fix the typo", "correct the spelling", "fix the mistakes in this", "spell check this".
pub(super) fn asked(request: &str) -> bool {
    let w: Vec<String> = request.to_lowercase().split(|c: char| !c.is_alphanumeric()).map(String::from).collect();
    let has = |x: &str| w.iter().any(|y| y == x);
    // A further order ("and send it", "then save") or a "don't" leaves the whole request to the AI; more to fix
    // ("and grammar", "and mistakes") stays this way.
    const FILL: &[&str] = &["", "and", "then", "also", "the", "my", "any", "all", "other", "its"];
    const MORE: &[&str] =
        &["grammar", "typo", "typos", "spelling", "mistake", "mistakes", "punctuation", "error", "errors", "capitals"];
    let further = w
        .iter()
        .enumerate()
        .filter(|(_, x)| ["and", "then"].contains(&x.as_str()))
        .any(|(i, _)| w[i + 1..].iter().find(|x| !FILL.contains(&x.as_str())).is_some_and(|x| !MORE.contains(&x.as_str())));
    if further || has("don") || has("dont") {
        return false;
    }
    ((has("fix") || has("correct")) && ["typo", "typos", "spelling", "mistake", "mistakes"].iter().any(|x| has(x)))
        || has("spellcheck")
        || (has("spell") && has("check"))
}

/// The AI's correction, when it is one: the same text with a few words changed. Else None, and nothing is written.
pub(super) fn close(old: &str, new: &str) -> Option<String> {
    // One pair of quotes the AI put around the reply, never the text's own.
    let quoted = |s: &str| s.len() >= 2 && s.starts_with('"') && s.ends_with('"');
    let new = new.trim();
    let new = if quoted(new) && !quoted(old.trim()) { new[1..new.len() - 1].trim() } else { new };
    let (a, b): (Vec<&str>, Vec<&str>) = (old.split_whitespace().collect(), new.split_whitespace().collect());
    // A word more or less only inside the text, or one word split or joined ("icecream" is "ice cream"): a lost last
    // word is not a typo fix.
    let split = a.concat() == b.concat();
    if new.is_empty() || a.len().abs_diff(b.len()) > 1 || (a.len() != b.len() && a.last() != b.last() && !split) {
        return None;
    }
    let changed = a.iter().zip(&b).filter(|(x, y)| x != y).count();
    if changed * 3 > a.len().max(1) + 2 { None } else { laid_out(old, new) }
}

/// The new words in the old text's lines: its own line ends, tabs and outer spaces. None: the AI joined or split lines.
pub(super) fn laid_out(old: &str, new: &str) -> Option<String> {
    let body = old.trim();
    // "\r\n" ends one line, though both of its marks split.
    let mut olds: Vec<(&str, String)> = Vec::new();
    for l in body.split_inclusive(['\r', '\n']) {
        let words = l.trim_end_matches(['\r', '\n']);
        match olds.last_mut() {
            Some((_, e)) if l == "\n" && e == "\r" => e.push('\n'),
            _ => olds.push((words, l[words.len()..].to_string())),
        }
    }
    let new = new.replace("\r\n", "\n").replace('\r', "\n");
    let news: Vec<&str> = new.split('\n').collect();
    let tabs = |s: &str| s.matches('\t').count();
    if news.len() != olds.len()
        || news.iter().zip(&olds).any(|(n, (o, _))| tabs(n) != tabs(o) || n.trim().is_empty() != o.trim().is_empty())
    {
        return None;
    }
    let text: String = news.iter().zip(&olds).flat_map(|(n, (_, end))| [*n, end.as_str()]).collect();
    let from = old.len() - old.trim_start().len();
    Some(format!("{}{text}{}", &old[..from], &old[from + body.len()..]))
}

/// The words that changed, said plainly: "\"teh\" is now \"the\"".
fn changes(old: &str, new: &str) -> String {
    let c: Vec<String> = old
        .split_whitespace()
        .zip(new.split_whitespace())
        .filter(|(x, y)| x != y)
        .take(3)
        .map(|(x, y)| format!("\"{x}\" is now \"{y}\""))
        .collect();
    if c.is_empty() { "I fixed the text.".into() } else { format!("Fixed: {}.", c.join(", ")) }
}

impl Planner {
    /// True: the typo was fixed by these steps, or said why not, and the task needs no more AI.
    pub(super) async fn fix_typo(&self, run: &mut Running<'_>, on: &mut (dyn FnMut(Update) + Send)) -> bool {
        if !self.model.small() || self.mode != Mode::Act || !asked(run.request) {
            return false;
        }
        let Some(s) = run.screen.as_ref() else { return false };
        let boxes: Vec<&Item> = s
            .controls
            .iter()
            .filter(|c| c.enabled && !c.password && matches!(c.kind, Kind::Edit | Kind::Document))
            .filter(|c| c.value.as_deref().is_some_and(|v| !v.trim().is_empty()))
            .collect();
        // A long text beside it is the AI's: never the short box instead.
        let [c] = boxes.as_slice() else { return false };
        if c.value.as_deref().is_some_and(|v| v.len() > 2000) {
            return false;
        }
        let (n, old) = (c.n, c.value.clone().unwrap_or_default());
        let system =
            "Correct the spelling and typing mistakes in the text. Change nothing else. Reply with the corrected text only.";
        let req = Request {
            system: system.into(),
            tools: vec![],
            msgs: vec![super::small::user(&old)],
            max_tokens: 1000,
            format: None,
        };
        run.report.calls += 1;
        let fixed = match self.model.ask(&req, &mut |_| {}, &self.cancel).await {
            Ok(a) => {
                run.report.cost += a.cost.unwrap_or(0.0);
                close(&old, &a.text)
            }
            Err(_) => return false,
        };
        let said = match fixed {
            None => "I did not change it: the AI's fix was not close to your text.".to_string(),
            Some(f) if f == old => "I found no typo in it.".to_string(),
            Some(f) => {
                let step = json!({"steps": [{"target": Target::Number(n), "action": Act::Do(Action::SetText(f.clone()))}]});
                let flow = self
                    .act(&step, Run::default(), &mut run.screen, &mut run.task, &mut run.limits, &mut run.report, run.request)
                    .await;
                match flow {
                    Flow::Halt(why) => why,
                    _ => changes(&old, &f),
                }
            }
        };
        run.report.reply = said;
        on(Update::Say(run.report.reply.clone()));
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_typo_fix_is_the_same_text_with_a_few_words_changed() {
        for t in ["fix the typo in this sentence", "Correct the spelling.", "spell check this", "fix the typos"] {
            assert!(asked(t), "{t}");
        }
        for t in ["fix the spelling and grammar", "fix typos and mistakes", "fix the typos and then the punctuation"] {
            assert!(asked(t), "{t}");
        }
        // r35j: a further order or a "don't" is the AI's.
        for t in ["fix the typos and send it", "correct the spelling then save", "don't fix the spelling, just send it"] {
            assert!(!asked(t), "{t}");
        }
        for t in ["what is a typo", "fix my wifi", "correct the date to monday"] {
            assert!(!asked(t), "{t}");
        }
        assert_eq!(close("Teh cat sat.", "The cat sat.").as_deref(), Some("The cat sat."));
        assert_eq!(close("Teh cat sat.", "\"The cat sat.\"").as_deref(), Some("The cat sat."));
        assert_eq!(close("Teh cat sat.", "fix the typo in this sentence"), None);
        // r35j: the text's own quotes stay; a lost last word is no fix.
        assert_eq!(close("He said \"teh end\"", "He said \"the end\"").as_deref(), Some("He said \"the end\""));
        assert_eq!(close("Thanks for teh help, Bob", "Thanks for the help,"), None);
        assert_eq!(close("I love icecream", "I love ice cream").as_deref(), Some("I love ice cream"));
        // r36e: the text keeps its own lines, whatever line ends the AI writes; joined lines are no typo fix.
        assert_eq!(close("Teh cat sat.\n\nNext line.", "The cat sat. Next line."), None);
        assert_eq!(close("Teh\tcat sat.", "The cat sat."), None);
        for (end, two) in [("\r\n", "\r\n\r\n"), ("\n", "\n\n"), ("\r", "\r\r")] {
            assert_eq!(close(&format!("Teh cat sat.{end}Next."), "The cat sat.\nNext."), Some(format!("The cat sat.{end}Next.")));
            assert_eq!(
                close(&format!(" Teh cat sat.{two}Next.{end}"), "The cat sat.\n\nNext."),
                Some(format!(" The cat sat.{two}Next.{end}"))
            );
        }
        assert_eq!(changes("Teh cat sat.", "The cat sat."), "Fixed: \"Teh\" is now \"The\".");
    }
}
