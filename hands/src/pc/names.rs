//! Loose names: "after effects" is "Adobe After Effects 2026", "my discord" is "Discord"; the newest version wins.

const FILLER: [&str; 10] = ["the", "a", "an", "my", "app", "application", "program", "browser", "x64", "x86"];

/// Lower-case words, without filler and without versions ("2026", "v3", "1.2.3"). "+" and "#" stay: Notepad++ is not
/// Notepad (r33rg).
pub fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric() && !".+#".contains(c))
        .map(|w| w.trim_matches('.'))
        .filter(|w| !w.is_empty() && !FILLER.contains(w) && !is_version(w))
        .map(String::from)
        .collect()
}

fn is_version(w: &str) -> bool {
    let w = w.strip_prefix('v').unwrap_or(w);
    !w.is_empty() && w.chars().all(|c| c.is_ascii_digit() || c == '.')
}

/// The numbers in a name, for "newest wins": "After Effects 2026" > "After Effects 2025".
fn version(name: &str) -> Vec<u32> {
    name.split(|c: char| !c.is_ascii_digit()).filter_map(|n| n.parse().ok()).collect()
}

/// How well `name` fits what was said: 3 the same words, 2 the same letters ("aftereffects"),
/// 1 every word said starts a word of the name, or the words said run together inside it. None: no fit.
pub fn fit(said: &[String], name: &str) -> Option<u8> {
    let have = words(name);
    if said.is_empty() || have.is_empty() {
        return None;
    }
    if have == said {
        return Some(3);
    }
    if have.concat() == said.concat() {
        return Some(2);
    }
    let joined = said.concat();
    let starts = said.iter().all(|w| have.iter().any(|h| h.starts_with(w.as_str())));
    (starts || (joined.len() > 4 && have.concat().contains(&joined))).then_some(1)
}

/// The one item that fits best; versions of one name count once and the newest wins. Err: the close names
/// (several fits, or near misses when nothing fits).
pub fn best<'a, T>(said: &str, items: &'a [T], name: impl Fn(&T) -> &str) -> Result<&'a T, Vec<String>> {
    let want = words(said);
    let scored: Vec<(u8, &T)> = items.iter().filter_map(|i| fit(&want, name(i)).map(|s| (s, i))).collect();
    let Some(top) = scored.iter().map(|(s, _)| *s).max() else { return Err(near(&want, items, &name)) };
    let mut tops: Vec<&T> = scored.into_iter().filter(|(s, _)| *s == top).map(|(_, i)| i).collect();
    tops.sort_by_key(|i| std::cmp::Reverse(version(name(i))));
    let first = words(name(tops[0]));
    let mut others: Vec<String> = tops.iter().filter(|i| words(name(i)) != first).map(|i| name(i).to_string()).collect();
    if others.is_empty() {
        return Ok(tops[0]);
    }
    others.insert(0, name(tops[0]).to_string());
    others.dedup();
    Err(others.into_iter().take(5).collect())
}

/// Names sharing a word or most letters with what was said, for "did you mean".
fn near<T>(want: &[String], items: &[T], name: &impl Fn(&T) -> &str) -> Vec<String> {
    let said = want.concat();
    let mut out: Vec<String> = items
        .iter()
        .map(name)
        .filter(|n| {
            let have = words(n);
            have.iter().any(|h| want.contains(h)) || (said.len() > 3 && have.concat().contains(&said[..said.len() - 1]))
        })
        .map(String::from)
        .collect();
    out.sort();
    out.dedup();
    out.truncate(5);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn pick<'a>(said: &str, all: &'a [&'a str]) -> Result<&'a str, Vec<String>> {
        best(said, all, |s| s).copied()
    }

    #[test]
    fn loose_names_and_the_newest_version() {
        let all = ["Adobe After Effects 2025", "Adobe After Effects 2026", "Discord", "Google Chrome", "Codex", "Claude"];
        assert_eq!(pick("after effects", &all), Ok("Adobe After Effects 2026"));
        assert_eq!(pick("aftereffects", &all), Ok("Adobe After Effects 2026"));
        assert_eq!(pick("my Discord", &all), Ok("Discord"));
        assert_eq!(pick("chrome", &all), Ok("Google Chrome"));
        assert_eq!(pick("CLAUDE", &all), Ok("Claude"));
        assert!(pick("photoshop", &all).is_err_and(|n| n.is_empty()));
    }

    #[test]
    fn several_fits_give_the_close_names() {
        let all = ["Visual Studio Code", "Visual Studio 2022", "Discord"];
        let e = pick("visual", &all).unwrap_err();
        assert_eq!(e.len(), 2, "{e:?}");
        assert_eq!(pick("visual studio code", &all), Ok("Visual Studio Code"));
        assert_eq!(pick("discrd", &["Discord"]), Err(vec![]), "a typo is not a fit");
    }

    /// r33rg: two programs whose names differ only by "++" are two programs, never one name with versions.
    #[test]
    fn notepad_is_not_notepad_plus_plus() {
        let all = ["Notepad++", "Notepad"];
        assert_eq!(pick("notepad", &all), Ok("Notepad"));
        assert_eq!(pick("Notepad++", &all), Ok("Notepad++"));
    }
}
