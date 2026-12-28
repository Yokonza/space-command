//! What changed between two readings of the same window (idea 3). Hands numbers controls by place, so one control
//! added on top moves every number; here controls are matched by kind and name instead, and keep their numbers.

use crate::planner::{clean, line};
use sc_core::protocol::Item;
use sc_core::step::Expect;
use std::collections::HashMap;

/// For each control of `after`, the one of `before` it is: one of a kind and name is that one again; else one of
/// the same kind in the same place whose name changed (a label whose name is its own text). Same-named twins are
/// the same only when as many are left, each in its own place, beside the same names and values: one gone makes every twin
/// new (review 8b), and so does a row whose other cells changed (review 9: the rows were replaced).
pub fn matches(before: &[Item], after: &[Item]) -> Vec<Option<usize>> {
    let mut by: HashMap<&str, Vec<usize>> = HashMap::new();
    for (i, b) in before.iter().enumerate() {
        by.entry(b.name.as_str()).or_default().push(i);
    }
    let mut now: HashMap<&str, usize> = HashMap::new();
    after.iter().for_each(|a| *now.entry(a.name.as_str()).or_default() += 1);
    let mut m: Vec<Option<usize>> = after
        .iter()
        .map(|a| {
            let list = by.get_mut(a.name.as_str())?;
            let (was, is) = (before.iter().filter(|b| b.name == a.name).count(), now[a.name.as_str()]);
            let twin = was > 1 || is > 1;
            if twin && (was != is || a.area == [0; 4]) {
                return None;
            }
            let same = |j: usize| before[j].area == a.area && row(before, &before[j]) == row(after, a);
            let k = list.iter().position(|&j| before[j].kind == a.kind && (!twin || same(j)))?;
            Some(list.remove(k))
        })
        .collect();
    let mut used = vec![false; before.len()];
    m.iter().flatten().for_each(|&j| used[j] = true);
    for (i, a) in after.iter().enumerate().filter(|(_, a)| a.area != [0; 4]) {
        if m[i].is_none()
            && let Some(j) = (0..before.len())
                .find(|&j| !used[j] && before[j].kind == a.kind && before[j].area == a.area && before[j].name != a.name)
        {
            used[j] = true;
            m[i] = Some(j);
        }
    }
    m
}

/// The names and values beside `c` in its row (centres within its height), in order; unknown places are left out.
fn row<'a>(list: &'a [Item], c: &Item) -> Vec<(&'a str, Option<&'a str>)> {
    let mut r: Vec<_> = list
        .iter()
        .filter(|o| o.area != [0; 4] && o.area != c.area && (c.area[1]..=c.area[3]).contains(&((o.area[1] + o.area[3]) / 2)))
        .map(|o| (o.name.as_str(), o.value.as_deref()))
        .collect();
    r.sort_unstable();
    r
}

/// Gives `after` the numbers `before` showed for the same controls, and new ones above `top` (the highest number
/// shown so far, so a gone control's number is never reused). Returns Hands' own number of each control, in order,
/// and the new top. Number 0 (not a control) stays 0.
pub fn renumber(before: &[Item], top: u32, after: &mut [Item]) -> (Vec<u32>, u32) {
    let m = matches(before, after);
    let mut top = top.max(before.iter().map(|c| c.n).max().unwrap_or(0));
    let real = after.iter().map(|c| c.n).collect();
    for (a, m) in after.iter_mut().zip(m) {
        if a.n != 0 {
            a.n = m.map_or_else(
                || {
                    top += 1;
                    top
                },
                |j| before[j].n,
            );
        }
    }
    (real, top)
}

/// Only what changed, so the next question stays small.
pub fn changes(before: &[Item], after: &[Item]) -> String {
    let same =
        |a: &Item, b: &Item| a.kind == b.kind && a.name == b.name && a.value == b.value && a.enabled == b.enabled && a.on == b.on;
    let m = matches(before, after);
    let mut s = String::new();
    for (a, m) in after.iter().zip(&m) {
        match m {
            Some(j) if same(a, &before[*j]) => {}
            Some(_) => s.push_str(&format!("changed: {}", line(a))),
            None => s.push_str(&format!("new: {}", line(a))),
        }
    }
    for (_, b) in before.iter().enumerate().filter(|(j, _)| !m.contains(&Some(*j))) {
        s.push_str(&format!("gone: {} \"{}\"\n", b.n, clean(&b.name)));
    }
    if s.is_empty() { "Nothing on screen changed.".into() } else { s }
}

/// A result the AI said a step would show, and whether this reading shows it.
pub fn shows(e: &Expect, now: &[Item]) -> Option<bool> {
    let named = |c: &Item, n: &str| c.name.trim().eq_ignore_ascii_case(n.trim());
    Some(match e {
        Expect::Shows { control, text } => {
            let t = text.to_lowercase();
            now.iter().any(|c| {
                named(c, control)
                    && (c.name.to_lowercase().contains(&t) || c.value.as_ref().is_some_and(|v| v.to_lowercase().contains(&t)))
            })
        }
        Expect::ControlAppears { name } => now.iter().any(|c| named(c, name)),
        _ => return None,
    })
}

/// The AI's expected change against the one seen, in one line.
pub fn expected(e: &Expect, now: &[Item]) -> Option<String> {
    let what = match e {
        Expect::Shows { control, text } => format!("\"{}\" in {}", clean(text), clean(control)),
        Expect::ControlAppears { name } => format!("\"{}\" to appear", clean(name)),
        _ => return None,
    };
    Some(format!("\nYou expected {what}: {}.", if shows(e, now)? { "seen" } else { "not seen" }))
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_core::step::Kind;

    fn it(n: u32, kind: Kind, name: &str) -> Item {
        Item { n, kind, name: name.into(), value: None, area: [0; 4], enabled: true, on: None, password: false }
    }

    fn board() -> Vec<Item> {
        vec![it(1, Kind::Edit, "Title"), it(2, Kind::Button, "Save"), it(3, Kind::Button, "Bold")]
    }

    #[test]
    fn a_control_added_on_top_is_the_only_change() {
        let before = board();
        let mut after = vec![it(1, Kind::Other, "Saved just now.")];
        after.extend(before.iter().map(|c| it(c.n + 1, c.kind, &c.name)));
        assert_eq!(changes(&before, &after), "new: 1 Other \"Saved just now.\"\n");
        // Numbers stay what the AI was shown; Hands gets its own.
        let (real, top) = renumber(&before, 3, &mut after);
        assert_eq!(after.iter().map(|c| c.n).collect::<Vec<_>>(), [4, 1, 2, 3]);
        assert_eq!((real, top), (vec![1, 2, 3, 4], 4));
        assert_eq!(changes(&before, &after), "new: 4 Other \"Saved just now.\"\n");
    }

    #[test]
    fn gone_numbers_are_never_given_again_and_twins_keep_their_order() {
        let at = |mut c: Item, y: i32| {
            c.area = [0, y, 9, y + 9];
            c
        };
        let before = vec![at(it(1, Kind::Button, "Delete"), 0), at(it(2, Kind::Button, "Delete"), 10), it(3, Kind::Other, "x")];
        let mut after =
            vec![at(it(1, Kind::Button, "Delete"), 0), at(it(2, Kind::Button, "Delete"), 10), it(3, Kind::Other, "y")];
        renumber(&before, 3, &mut after);
        assert_eq!(after.iter().map(|c| c.n).collect::<Vec<_>>(), [1, 2, 4]);
        assert_eq!(changes(&before, &after), "new: 4 Other \"y\"\ngone: 3 \"x\"\n");
        // A label in the same place whose text changed is the same control.
        let (mut a, mut b) = (it(1, Kind::Other, "Display is 0"), it(1, Kind::Other, "Display is 12"));
        (a.area, b.area) = ([1, 1, 9, 9], [1, 1, 9, 9]);
        assert_eq!(changes(&[a], &[b]), "changed: 1 Other \"Display is 12\"\n");
    }

    /// Review 8b: of two same-named controls, the first goes; the other moves up into its place and never takes
    /// its number. Twins are the same control only where they were.
    #[test]
    fn a_twin_never_takes_the_number_of_a_gone_twin() {
        let at = |n, y: i32| {
            let mut c = it(n, Kind::Button, "Delete");
            c.area = [0, y, 9, y + 9];
            c
        };
        let before = vec![at(1, 0), at(2, 10)];
        let mut after = vec![at(1, 0)];
        assert_eq!(matches(&before, &after), [None]);
        renumber(&before, 2, &mut after);
        assert_eq!(after[0].n, 3);
        // Unknown places are never the same place.
        assert_eq!(
            matches(&[it(1, Kind::Button, "Delete"), it(2, Kind::Button, "Delete")], &[it(1, Kind::Button, "Delete")]),
            [None]
        );
    }

    /// Review 9, rank 2: the rows were replaced (same count, same places, other people): every Delete is new.
    #[test]
    fn a_twin_in_a_replaced_row_is_a_new_control() {
        let at = |mut c: Item, x: i32, y: i32| {
            c.area = [x, y, x + 9, y + 9];
            c
        };
        let rows = |a: &str, b: &str| {
            vec![
                at(it(1, Kind::Other, a), 0, 0),
                at(it(2, Kind::Button, "Delete"), 20, 0),
                at(it(3, Kind::Other, b), 0, 20),
                at(it(4, Kind::Button, "Delete"), 20, 20),
            ]
        };
        assert_eq!(matches(&rows("Alice", "Bob"), &rows("Alice", "Bob")), [Some(0), Some(1), Some(2), Some(3)]);
        let m = matches(&rows("Alice", "Bob"), &rows("Carol", "Bob"));
        assert_eq!((m[1], m[3]), (None, Some(3)), "Alice's Delete is not Carol's");
        // Review 9b: same neighbour names, other values (a cell whose name is its column): the row was replaced.
        let mut after = rows("Alice", "Bob");
        let mut before = after.clone();
        before[0].value = Some("alice@x".into());
        after[0].value = Some("carol@x".into());
        assert_eq!(matches(&before, &after)[1], None, "a twin beside a changed value is new");
    }

    #[test]
    fn the_expected_change_is_compared_with_the_one_seen() {
        let mut now = board();
        now[0].value = Some("Saved at 9".into());
        let e = |c: &str, t: &str| Expect::Shows { control: c.into(), text: t.into() };
        assert_eq!(expected(&e("title", "saved"), &now).unwrap(), "\nYou expected \"saved\" in title: seen.");
        assert_eq!(expected(&e("Title", "gone"), &now).unwrap(), "\nYou expected \"gone\" in Title: not seen.");
        assert!(expected(&Expect::ControlAppears { name: "Undo".into() }, &now).unwrap().ends_with("not seen."));
        assert_eq!(expected(&Expect::TextIs("x".into()), &now), None);
    }
}
