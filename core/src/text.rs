//! Words found in a person's text in any letter case, with positions in that text itself. A lower-cased copy can have
//! another length ("İ" grows, the Kelvin sign and "ẞ" do not keep theirs), so its positions cut the original in the
//! wrong place or inside a letter (FUNC-006).

use std::ops::Range;

/// `t` after `word` at its start, any case.
pub fn after<'a>(t: &'a str, word: &str) -> Option<&'a str> {
    end_of(t, 0, &word.to_lowercase()).map(|e| &t[e..])
}

/// `t` before `word` at its end, any case.
pub fn before<'a>(t: &'a str, word: &str) -> Option<&'a str> {
    let word = word.to_lowercase();
    starts(t).find(|&i| end_of(t, i, &word) == Some(t.len())).map(|i| &t[..i])
}

/// Where `word` first is in `t`, any case, as a byte range of `t`.
pub fn find(t: &str, word: &str) -> Option<Range<usize>> {
    let word = word.to_lowercase();
    starts(t).find_map(|i| end_of(t, i, &word).map(|e| i..e))
}

fn starts(t: &str) -> impl Iterator<Item = usize> + '_ {
    t.char_indices().map(|(i, _)| i).chain([t.len()])
}

/// The end of `word` (lower case) when `t` holds it at `at`, lowering `t` one letter at a time.
fn end_of(t: &str, at: usize, word: &str) -> Option<usize> {
    let mut low = String::new();
    for (j, c) in t[at..].char_indices() {
        if low == word {
            return Some(at + j);
        }
        if !word.starts_with(&low) {
            return None;
        }
        low.extend(c.to_lowercase());
    }
    (low == word).then_some(t.len())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn positions_are_in_the_original_text() {
        assert_eq!(after("New note saying İstanbul İİ", "new note saying "), Some("İstanbul İİ"));
        assert_eq!(after("REMEMBER ẞtraße", "remember "), Some("ẞtraße"));
        assert_eq!(after("remember for this tas\u{212A} x", "remember for this task"), Some(" x"), "the Kelvin sign is a k");
        assert_eq!(before("İzmir İİ IN A NEW NOTE", " in a new note"), Some("İzmir İİ"));
        assert_eq!(find("কাল 🎉 İİ Run Trip WITH tea", " with "), Some(28..34));
        assert_eq!(&"কাল 🎉 İİ Run Trip WITH tea"[28..34], " WITH ");
        assert_eq!(find("ẞ and İ", " and "), Some(3..8));
        assert_eq!(find("all .png files", "jpg"), None);
        assert_eq!(after("rem", "remember"), None);
        assert_eq!(before("x", " in a note"), None);
    }
}
