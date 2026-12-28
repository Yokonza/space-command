//! The `mark` tool (r33w): the AI points at things for the person. It draws only, never presses, so it asks nothing.

use super::*;
use sc_core::protocol::Item;

pub(crate) const SHAPES: &[&str] = &["box", "circle", "underline", "arrow", "note"];

/// Words of the person that ask where something is or to show it: only then may the AI draw outside Guide mode, so
/// text inside a page or file can never make a mark appear by itself.
pub(crate) const POINT_WORDS: &[&str] = &[
    "where",
    "which",
    "show me",
    "point",
    "circle",
    "mark",
    "highlight",
    "underline",
    "find the",
    "this one",
    "that one",
    "what is this",
    "what's this",
    "how do i",
    "how can i",
    "help me",
];

/// What the planner saw: the window's controls (numbers as the AI was shown them), and the last picture's screen
/// rectangle and size.
pub struct Seen<'a> {
    pub window: Option<u64>,
    pub controls: &'a [Item],
    pub pic: Option<([i32; 4], u32, u32)>,
}

impl Kit {
    /// Up to 5 marks, each a listed control (`n`) or a box in the last picture, sent to the app to draw.
    pub fn mark(&self, a: &Value, seen: &Seen) -> String {
        let list = a["marks"].as_array().cloned().unwrap_or_default();
        let (mut out, mut wrong) = (vec![], vec![]);
        for m in list.iter().take(5) {
            match one(m, seen) {
                Ok(v) => out.push(v),
                Err(e) => wrong.push(e),
            }
        }
        if list.len() > 5 {
            wrong.push(format!("Only the first 5 of {} marks are drawn.", list.len()));
        }
        if !out.is_empty() {
            match &self.on_marks {
                Some(f) => f(seen.window, out.clone()),
                None => return "Marks cannot be shown here.".into(),
            }
        }
        let drawn = format!("Drew {} mark(s). Nothing was pressed.", out.len());
        [drawn].into_iter().chain(wrong).collect::<Vec<_>>().join(" ")
    }
}

fn one(m: &Value, seen: &Seen) -> Result<Value, String> {
    let shape = m["shape"].as_str().filter(|s| SHAPES.contains(s)).unwrap_or("box");
    let label: String = m["label"].as_str().unwrap_or("").split_whitespace().take(4).collect::<Vec<_>>().join(" ");
    let label: String = label.chars().take(40).collect();
    if let Some(n) = m["n"].as_u64() {
        let c = seen
            .controls
            .iter()
            .find(|c| u64::from(c.n) == n && c.area[2] > c.area[0])
            .ok_or(format!("There is no control {n} on screen now."))?;
        return Ok(json!({"kind": shape, "area": c.area, "text": label, "name": c.name}));
    }
    let b: Vec<i64> = m["box"].as_array().map(|b| b.iter().filter_map(Value::as_i64).collect()).unwrap_or_default();
    let ([x1, y1, x2, y2], Some((source, w, h))) = (b[..].try_into().unwrap_or([0; 4]), seen.pic) else {
        return Err("A mark needs n from the window list, or box from a picture taken with look.".into());
    };
    let inside = |v: i64, max: u32| u32::try_from(v).ok().filter(|&v| v < max);
    let (Some(l), Some(t), Some(r), Some(b)) = (inside(x1, w), inside(y1, h), inside(x2, w), inside(y2, h)) else {
        return Err(format!("That box is outside the picture ({w}x{h})."));
    };
    if r <= l || b <= t {
        return Err("A box is x1, y1, x2, y2 with x2 > x1 and y2 > y1.".into());
    }
    let [sl, st] = crate::planner::picture_to_screen(source, w, h, l, t);
    let [sr, sb] = crate::planner::picture_to_screen(source, w, h, r, b);
    Ok(json!({"kind": shape, "area": [sl, st, sr, sb], "text": label}))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::planner::Mode;
    use sc_core::step::Kind;
    use std::collections::HashMap;

    fn item(n: u32, name: &str, area: [i32; 4]) -> Item {
        Item { n, kind: Kind::Button, name: name.into(), value: None, area, enabled: true, on: None, password: false }
    }

    type Drawn = Arc<Mutex<Vec<(Option<u64>, Vec<Value>)>>>;

    fn kit() -> (Kit, Drawn) {
        let drawn = Arc::new(Mutex::new(vec![]));
        let d = drawn.clone();
        let mut k = Kit::new(Arc::new(HashMap::new()), Arc::new(NoOneThere), Arc::new(|_: &str, _: &Value| Ok(())));
        k.on_marks = Some(Arc::new(move |w, l| d.lock().unwrap().push((w, l))));
        (k, drawn)
    }

    #[test]
    fn marks_are_offered_in_every_mode_only_when_the_person_asks_where() {
        let (k, _) = kit();
        for mode in [Mode::Ask, Mode::Guide, Mode::Act] {
            k.start_task("where is the save button?", mode, Origin::Person);
            assert!(k.has("mark"), "{mode:?}");
        }
        k.start_task("summarise this page", Mode::Ask, Origin::Person);
        assert!(!k.has("mark"), "page text alone never makes a mark");
        k.start_task("rename the file", Mode::Guide, Origin::Person);
        assert!(k.has("mark"), "Guide mode always points");
    }

    #[test]
    fn a_mark_is_a_listed_control_or_a_box_in_the_picture() {
        let (k, drawn) = kit();
        let controls = [item(3, "Save", [100, 50, 160, 80])];
        let seen = Seen { window: Some(7), controls: &controls, pic: Some(([1000, 0, 1200, 100], 100, 50)) };
        let a = json!({"marks": [
            {"n": 3, "shape": "circle", "label": "press this one to save now"},
            {"box": [10, 10, 20, 20], "shape": "spiral", "label": "Here"},
            {"n": 9}
        ]});
        let said = k.mark(&a, &seen);
        assert!(said.contains("Drew 2") && said.contains("no control 9"), "{said}");
        let d = drawn.lock().unwrap();
        assert_eq!(d[0].0, Some(7));
        assert_eq!(d[0].1[0], json!({"kind": "circle", "area": [100, 50, 160, 80], "text": "press this one to", "name": "Save"}));
        assert_eq!(d[0].1[1], json!({"kind": "box", "area": [1021, 21, 1041, 41], "text": "Here"}));
    }

    #[test]
    fn at_most_five_and_no_box_without_a_picture() {
        let (k, drawn) = kit();
        let controls: Vec<Item> = (1..=7).map(|n| item(n, "B", [0, 0, 10, 10])).collect();
        let seen = Seen { window: None, controls: &controls, pic: None };
        let all: Vec<Value> = (1..=7).map(|n| json!({"n": n})).collect();
        assert!(k.mark(&json!({"marks": all}), &seen).contains("first 5 of 7"));
        assert_eq!(drawn.lock().unwrap()[0].1.len(), 5);
        assert!(k.mark(&json!({"marks": [{"box": [1, 1, 5, 5]}]}), &seen).contains("look"));
    }
}
