//! Marks that explain: "show me where Save", "circle Save and Cancel", "underline the title", "clear the marks".
//! They only read the window in front; nothing is clicked or scrolled. The overlay takes them away after 10 s or at
//! the next order.

use super::*;
use sc_core::protocol::{Cmd, Item, Reply};

#[derive(Debug, PartialEq)]
pub(super) enum Order {
    Clear,
    /// A kind (box, circle, underline, arrow, note) and the names to mark.
    Show(&'static str, Vec<String>),
    /// "circle it", "what is this" (true: say what it is): the control under the pointer, else the one marked.
    Pointer(&'static str, bool),
}

const POINTING: &[&str] = &["it", "this", "that", "this one", "that one", "this one here", "that one there", "here"];

const KINDS: &[(&str, &str)] = &[
    ("show me where ", "box"),
    ("where is ", "box"),
    ("where are ", "box"),
    ("box ", "box"),
    ("circle ", "circle"),
    ("underline ", "underline"),
    ("point to ", "arrow"),
    ("point at ", "arrow"),
    ("label ", "note"),
];

pub(super) fn heard(text: &str) -> Option<Order> {
    let t = text.trim().trim_end_matches(['.', '?', '!']).to_lowercase();
    if ["clear the marks", "clear marks", "remove the marks", "hide the marks"].contains(&t.as_str()) {
        return Some(Order::Clear);
    }
    let what = ["what is ", "what's ", "whats "].iter().find_map(|w| t.strip_prefix(w)).unwrap_or(&t);
    if POINTING.contains(&what) && what != "it" {
        return Some(Order::Pointer("box", true));
    }
    let (p, kind) = KINDS.iter().find(|(p, _)| t.starts_with(p))?;
    if POINTING.contains(&t[p.len()..].trim()) {
        return Some(Order::Pointer(kind, false));
    }
    let rest = t[p.len()..].trim_end_matches(" is").trim_end_matches(" are");
    let names: Vec<String> = rest
        .split(" and ")
        .map(|n| n.trim().trim_start_matches("the ").trim_end_matches(" button").trim().to_string())
        .filter(|n| !n.is_empty())
        .collect();
    // Longer sentences ("where is the file I saved yesterday") and "circle it" are for the AI.
    let pointing = |n: &String| ["it", "that", "this", "you", "he", "she", "they", "them"].contains(&n.as_str());
    (!names.is_empty()
        && !names.iter().any(pointing)
        && names.len() <= 4
        && names.iter().all(|n| n.split_whitespace().count() <= 4))
    .then_some(Order::Show(kind, names))
}

/// The control a name means: the same name first, else the shortest that holds it.
pub(super) fn pick<'a>(items: &'a [Item], name: &str) -> Option<&'a Item> {
    let shown = |i: &&Item| i.n > 0 && i.area[2] > i.area[0] && !i.name.is_empty();
    let low = |i: &Item| i.name.to_lowercase();
    items
        .iter()
        .filter(shown)
        .find(|i| low(i) == name)
        .or_else(|| items.iter().filter(shown).filter(|i| has_words(&low(i), name)).min_by_key(|i| i.name.len()))
}

/// `part` stands in `all` as whole words: "save" is in "Save as", "ali" is not in "Italic".
fn has_words(all: &str, part: &str) -> bool {
    let words = |s: &str| s.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect::<Vec<_>>();
    let (all, part) = (words(all), words(part));
    !part.is_empty() && all.windows(part.len()).any(|w| w == part)
}

impl App {
    /// `None`: not a mark order, or nothing by that name in the window: the AI answers. Never asks: it only reads.
    pub(super) async fn marks(&self, text: &str) -> Option<Result<(String, &'static str), String>> {
        let order = heard(text)?;
        let (kind, names) = match order {
            Order::Clear => {
                self.show_marks(None, vec![]);
                return Some(Ok(("Cleared".into(), "Applied")));
            }
            Order::Show(k, ref n) => (k, n.clone()),
            Order::Pointer(..) => ("box", vec![]),
        };
        let (window, items) = match self.hands.call(Cmd::Read { window: None }).await {
            Ok(Reply::Controls { window, controls, .. }) => (window, controls),
            Ok(_) => return Some(Err("Hands gave an odd answer.".into())),
            // Nothing may be seen, a private window is in front, or Hands is down: "where is Dhaka" goes to the AI.
            Err(_) => return None,
        };
        if let Order::Pointer(kind, say) = order {
            return Some(Ok(self.pointed(kind, say, window, &items)));
        }
        let (mut found, mut missing) = (vec![], vec![]);
        for n in &names {
            match pick(&items, n) {
                Some(i) => found.push(json!({"kind": kind, "area": i.area, "text": label(&i.name), "name": i.name})),
                None => missing.push(n.as_str()),
            }
        }
        if found.is_empty() {
            return None; // "where is Dhaka" is a question, and a picture may show what the controls do not name
        }
        self.show_marks(Some(window), found);
        let line = match missing.as_slice() {
            [] => "Here it is.".to_string(),
            m => format!("I marked what I found. I could not find \"{}\".", m.join("\" or \"")),
        };
        Some(Ok((line, "Explained")))
    }
}

/// A label of at most 4 words and 40 letters.
fn label(name: &str) -> String {
    name.split_whitespace().take(4).collect::<Vec<_>>().join(" ").chars().take(40).collect()
}

/// The smallest named control under the point.
fn under(items: &[Item], (x, y): (i32, i32)) -> Option<&Item> {
    let inside = |i: &&Item| i.area[0] <= x && x < i.area[2] && i.area[1] <= y && y < i.area[3];
    items.iter().filter(inside).filter(|i| !i.name.is_empty()).min_by_key(|i| (i.area[2] - i.area[0]) * (i.area[3] - i.area[1]))
}

/// The marks that still stand. `moved`: the window moved or closed, so none does. A mark on a control stays while a
/// control of that name has the same place; a box from a picture stays while no control of the first reading moved
/// (the window did not scroll). `now: None`: not read this time, so only `moved` counts.
fn still_there(list: &[Value], first: &[Item], now: Option<&[Item]>, moved: bool) -> Vec<Value> {
    if moved {
        return vec![];
    }
    let Some(now) = now else { return list.to_vec() };
    let same = |name: &str, area: &Value| now.iter().any(|c| c.name == name && json!(c.area) == *area);
    let scrolled = first.iter().any(|c| !same(&c.name, &json!(c.area)));
    list.iter()
        .filter(|m| match m["name"].as_str() {
            Some(n) => same(n, &m["area"]),
            None => !scrolled,
        })
        .cloned()
        .collect()
}

impl App {
    /// Shows marks (the person's or the AI's) and takes each away within half a second of its control moving,
    /// scrolling away or closing, for the 10 s they last. An empty list clears them.
    pub(super) fn show_marks(&self, window: Option<u64>, list: Vec<Value>) {
        let stop = Arc::new(Cancel::default());
        std::mem::replace(&mut *lock(&self.marking), stop.clone()).cancel();
        *lock(&self.marked) = list.clone();
        self.ui.emit("marks", if list.is_empty() { Value::Null } else { json!(list) });
        let (Some(w), false) = (window, list.is_empty()) else { return };
        let me = self.me();
        tokio::spawn(async move {
            let place = || async {
                match me.hands.call(Cmd::Windows).await {
                    Ok(Reply::Windows(ws)) => ws.into_iter().find(|x| x.window == w).map(|x| x.area),
                    _ => None,
                }
            };
            let (at, end, mut list) = (place().await, Instant::now() + Duration::from_secs(10), list);
            let mut first: Option<Vec<Item>> = None;
            while Instant::now() < end && !list.is_empty() {
                tokio::select! {
                    _ = tokio::time::sleep(Duration::from_millis(300)) => {}
                    _ = stop.wait() => return,
                }
                let moved = place().await != at || at.is_none();
                // While a request runs only the window is checked: a read would make the request's own read old.
                let busy = lock(&me.cancel).is_some();
                let now = match busy {
                    true => None,
                    false => match me.hands.call(Cmd::Read { window: Some(w) }).await {
                        Ok(Reply::Controls { controls, .. }) => Some(controls),
                        _ => Some(vec![]),
                    },
                };
                let base = first.get_or_insert_with(|| now.clone().unwrap_or_default());
                let kept = still_there(&list, base, now.as_deref(), moved);
                if kept.len() != list.len() && !stop.is_on() {
                    list = kept;
                    *lock(&me.marked) = list.clone();
                    me.ui.emit("marks", if list.is_empty() { Value::Null } else { json!(list) });
                }
            }
        });
    }

    /// "circle it", "what is this": the control under the pointer, else the one marked; else one short question.
    fn pointed(&self, kind: &'static str, say: bool, window: u64, items: &[Item]) -> (String, &'static str) {
        let marked = lock(&self.marked).first().cloned();
        let (name, area) = match (under(items, crate::win::cursor()), marked) {
            (Some(i), _) => (i.name.clone(), json!(i.area)),
            (None, Some(m)) => (m["name"].as_str().or(m["text"].as_str()).unwrap_or("").to_string(), m["area"].clone()),
            (None, None) => return ("Which one? Point at it or say its name.".into(), "Asked"),
        };
        self.show_marks(Some(window), vec![json!({"kind": kind, "area": area, "text": label(&name), "name": name})]);
        match (say, name.is_empty()) {
            (true, false) => (format!("That is \"{}\".", label(&name)), "Explained"),
            _ => ("Here it is.".into(), "Explained"),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_core::step::Kind;

    #[test]
    fn mark_orders_are_heard() {
        assert_eq!(heard("Show me where the Save button is?"), Some(Order::Show("box", vec!["save".into()])));
        assert_eq!(heard("circle Save and Cancel"), Some(Order::Show("circle", vec!["save".into(), "cancel".into()])));
        assert_eq!(heard("underline the title"), Some(Order::Show("underline", vec!["title".into()])));
        assert_eq!(heard("point to Wrap lines"), Some(Order::Show("arrow", vec!["wrap lines".into()])));
        assert_eq!(heard("Clear the marks."), Some(Order::Clear));
        assert_eq!(heard("where is the file I saved on my desktop yesterday"), None);
        assert_eq!(heard("open paint"), None);
        assert_eq!(heard("circle it"), Some(Order::Pointer("circle", false)));
        assert_eq!(heard("What is this?"), Some(Order::Pointer("box", true)));
        assert_eq!(heard("this one here"), Some(Order::Pointer("box", true)));
        assert_eq!(heard("underline that one"), Some(Order::Pointer("underline", false)));
    }

    fn button(n: u32, name: &str, area: [i32; 4]) -> Item {
        Item { n, kind: Kind::Button, name: name.into(), value: None, area, enabled: true, on: None, password: false }
    }

    /// r33w: a mark on something that moved, scrolled away or closed goes; the others stay.
    #[test]
    fn a_mark_goes_when_its_control_moves_or_closes() {
        let first = [button(1, "Save", [0, 0, 10, 10]), button(2, "Send", [20, 0, 30, 10])];
        let list = vec![
            json!({"kind": "box", "area": [0, 0, 10, 10], "name": "Save"}),
            json!({"kind": "circle", "area": [20, 0, 30, 10], "name": "Send"}),
            json!({"kind": "box", "area": [5, 5, 9, 9]}),
        ];
        assert_eq!(still_there(&list, &first, Some(&first), false), list, "nothing moved");
        let send_moved = [button(1, "Save", [0, 0, 10, 10]), button(2, "Send", [20, 40, 30, 50])];
        assert_eq!(
            still_there(&list, &first, Some(&send_moved), false),
            list[..1],
            "Send moved: its mark and the picture box go"
        );
        assert_eq!(
            still_there(&list, &first, Some(&first[1..]), false),
            list[1..2],
            "Save closed: the page changed, so the box goes too"
        );
        assert!(still_there(&list, &first, None, true).is_empty(), "the window moved or closed");
        assert_eq!(still_there(&list, &first, None, false), list, "not read while a request runs");
    }

    #[test]
    fn the_control_under_the_pointer_is_the_smallest_named_one() {
        let items = [button(1, "Toolbar", [0, 0, 100, 20]), button(2, "Bold", [10, 2, 20, 18]), button(3, "", [12, 4, 14, 6])];
        assert_eq!(under(&items, (13, 5)).unwrap().name, "Bold");
        assert_eq!(under(&items, (50, 5)).unwrap().name, "Toolbar");
        assert!(under(&items, (500, 5)).is_none());
    }

    /// r33rf: when the window cannot be read (Hands down, Nothing may be seen), "where is Dhaka" is the AI's.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_where_question_that_cannot_be_read_goes_to_the_ai() {
        use super::super::tests::{Ear, Slow, app_with};
        let (a, dir) = app_with("marksdown", &std::sync::Arc::new(Ear::default()), Slow(vec![]));
        assert!(a.marks("where is Dhaka").await.is_none());
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn the_same_name_wins_over_a_longer_one() {
        let item = |n, name: &str| Item {
            n,
            kind: Kind::Button,
            name: name.into(),
            value: None,
            area: [0, 0, 10, 10],
            enabled: true,
            on: None,
            password: false,
        };
        let items = [item(1, "Save as"), item(2, "Save"), item(0, "save")];
        assert_eq!(pick(&items, "save").unwrap().n, 2);
        assert_eq!(pick(&items, "as").unwrap().n, 1);
        assert!(pick(&items, "close").is_none());
        assert!(pick(&[item(1, "Italic")], "ali").is_none(), "part of a word is not the name");
    }
}
