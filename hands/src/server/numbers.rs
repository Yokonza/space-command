//! "Show numbers", "more numbers", "click 12": number labels on the controls of the window in front. A click uses
//! the same reading the person saw, never a fresh one; a control that moved or changed since gets new numbers.

use super::*;

/// At most this many labels at once; "more numbers" shows the next ones.
pub(super) const PAGE: usize = 48;
/// Labels leave the screen after this long, and their numbers stop working.
pub(super) const SHOWN_FOR: Duration = Duration::from_secs(20);

/// The numbers on screen now: which window, since when, and where the next page starts.
pub(super) struct Shown {
    pub window: u64,
    pub at: std::time::Instant,
    pub next: usize,
}

impl Hands {
    /// Reads the window (first page) or goes on in the same reading (`more`), and puts the labels on screen.
    pub(super) fn show_numbers(&mut self, window: u64, more: bool) -> Result<String, String> {
        let fresh = self.reads.get(&window).is_some_and(|r| r.2 == self.came);
        let from = match &self.numbers {
            Some(s) if more && fresh && s.window == window && s.at.elapsed() <= SHOWN_FOR => s.next,
            _ => {
                self.read(window)?;
                0
            }
        };
        let list = &self.reads.get(&window).ok_or("I could not read this window")?.1;
        let (marks, next) = page(list, from);
        let Some(&(first, _)) = marks.first() else {
            return Ok(
                if from == 0 { "There is nothing to number in this window" } else { "There are no more numbers here" }.into()
            );
        };
        let last = marks.last().map_or(first, |m| m.0);
        let rest = page(list, next).0.is_empty();
        self.numbers = Some(Shown { window, at: std::time::Instant::now(), next });
        let _ = self.tell.send(Event::Numbers { marks });
        Ok(match rest {
            true => "Say \"click\" and a number".into(),
            false => format!("Numbers {first} to {last} are on screen. Say \"click\" and a number, or \"more numbers\""),
        })
    }

    /// Before "click N" on shown numbers: gone after 20 s, or the control moved or changed (then new numbers).
    /// `Some`: what to tell the person instead of clicking.
    pub(super) fn numbers_check(&mut self, window: u64, n: u32) -> Result<Option<String>, String> {
        if self.numbers.as_ref().is_some_and(|s| s.window != window) {
            self.numbers = None;
            return Ok(Some("Those numbers were for another window. Say \"show numbers\" here".into()));
        }
        let shown = self.numbers.as_ref().is_some_and(|s| s.window == window);
        if self.numbers.as_ref().is_some_and(|s| s.window == window && s.at.elapsed() > SHOWN_FOR) {
            self.numbers = None;
            return Ok(Some("The numbers went away after 20 seconds. Say \"show numbers\" again".into()));
        }
        let Some(was) = self.reads.get(&window).and_then(|r| r.1.get((n as usize).wrapping_sub(1))).cloned() else {
            return Ok(shown.then(|| format!("There is no number {n} on screen")));
        };
        if was.picture {
            return Ok(None); // text from the picture is looked at again before the click
        }
        // Also with no numbers shown (gone, or after "scroll down"): an old reading is never clicked unchecked.
        self.see()?;
        let now = self.reader.read(window, READ_LIMIT).map_err(|e| say(&e))?;
        if !moved(&was, &now) {
            return Ok(None);
        }
        if !shown {
            return Ok(Some(format!("Number {n} moved or changed. Say \"show numbers\" to see new ones")));
        }
        self.show_numbers(window, false)?;
        Ok(Some(format!("Number {n} moved or changed, so I put new numbers on the screen. Say the number again")))
    }
}

/// Up to `PAGE` labels from `from` on: controls with no size get none. Also where the next page starts.
pub(super) fn page(list: &[Control], from: usize) -> (Vec<(u32, [i32; 4])>, usize) {
    let mut out = vec![];
    let mut i = from;
    while i < list.len() && out.len() < PAGE {
        let a = list[i].area;
        if a.right > a.left && a.bottom > a.top {
            out.push((i as u32 + 1, [a.left, a.top, a.right, a.bottom]));
        }
        i += 1;
    }
    (out, i)
}

/// The control is no longer there as it was: same kind and name within 4 px, else it moved or changed.
pub(super) fn moved(was: &Control, now: &[Control]) -> bool {
    let near = |a: &crate::reader::Area| {
        let b = &was.area;
        (a.left - b.left).abs() <= 4
            && (a.top - b.top).abs() <= 4
            && (a.right - b.right).abs() <= 4
            && (a.bottom - b.bottom).abs() <= 4
    };
    !now.iter().any(|c| {
        c.seen.runtime_id == was.seen.runtime_id && c.seen.kind == was.seen.kind && c.seen.name == was.seen.name && near(&c.area)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(name: &str, x: i32) -> Control {
        let t = crate::ocr::Text { text: name.into(), area: [x, 10, x + 40, 30] };
        let mut c = crate::ocr::controls(0, vec![t], &[]).remove(0);
        c.picture = false;
        c
    }

    #[test]
    fn numbers_come_48_at_a_time_and_skip_controls_with_no_size() {
        let mut list: Vec<Control> = (0..100).map(|i| at("b", i)).collect();
        list[0].area.right = list[0].area.left;
        let (first, next) = page(&list, 0);
        assert_eq!(first.len(), 48);
        assert_eq!(first[0].0, 2, "number 1 has no size, so no label");
        assert_eq!(next, 49);
        let (second, next) = page(&list, next);
        assert_eq!((second[0].0, second.len()), (50, 48));
        assert_eq!(page(&list, next).0.len(), 3);
        assert!(page(&list, 100).0.is_empty());
    }

    #[test]
    fn a_control_that_moved_or_changed_is_seen() {
        let was = at("Save", 100);
        assert!(!moved(&was, &[at("Open", 10), at("Save", 102)]));
        assert!(moved(&was, &[at("Save", 160)]), "moved");
        assert!(moved(&was, &[at("Saved", 100)]), "changed");
        assert!(moved(&was, &[]), "gone");
        let (mut old, mut replacement) = (at("Save", 100), at("Save", 100));
        old.seen.runtime_id = vec![1];
        replacement.seen.runtime_id = vec![2];
        assert!(moved(&old, &[replacement]), "another control with the same name and place");
    }

    #[test]
    fn numbers_from_another_window_are_never_clicked() {
        let (tx, _rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        let (one, two) = (0x7fff_0010, 0x7fff_0011);
        h.numbers = Some(Shown { window: one, at: std::time::Instant::now(), next: 1 });
        h.reads.insert(two, (1, vec![at("Delete", 100)], h.stop.generation()));
        let said = h.numbers_check(two, 1).unwrap().unwrap();
        assert!(said.contains("another window"), "{said}");
        assert!(h.numbers.is_none());
    }

    #[test]
    fn old_numbers_are_not_clicked() {
        let (tx, rx) = std::sync::mpsc::channel();
        let mut h = Hands::new(Arc::new(Stop::default()), tx);
        let w = 0x7fff_0002;
        h.reads.insert(w, (1, vec![at("Save", 100)], h.stop.generation()));
        h.numbers = Some(Shown { window: w, at: std::time::Instant::now() - SHOWN_FOR - Duration::from_secs(1), next: 1 });
        let said = h.numbers_check(w, 1).unwrap().unwrap();
        assert!(said.contains("20 seconds"), "{said}");
        assert!(h.numbers.is_none());
        assert!(rx.try_recv().is_err(), "nothing new shown");
        // r33rf: no numbers shown now, but the old reading is still checked before a click (this window is gone).
        assert_ne!(h.numbers_check(w, 1), Ok(None), "an old reading was clicked unchecked");
    }
}
