//! r33y: a window by its title: small, back, large, left half, right half, next screen, close. Our own testwin only.
//! python -I checks/agents.py --turn cargo test -p sc-hands --test pc_titles -- --nocapture --test-threads 1
mod common;

use common::own::*;
use sc_core::pc::{Pc, What, WindowTo};
use sc_hands::pc::Index;
use windows::Win32::Foundation::{HWND, RECT};
use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsIconic, IsWindow, IsZoomed};

const FREE: &dyn Fn(u64) -> bool = &|_| false;

fn h(w: u64) -> HWND {
    HWND(w as *mut _)
}

fn left_edge(w: u64) -> i32 {
    let mut r = RECT::default();
    let _ = unsafe { GetWindowRect(h(w), &mut r) };
    r.left
}

#[test]
fn a_window_by_its_title() {
    if common::no_turn() {
        return;
    }
    let mut own = Own::new("titles");
    let exe = own.program("Titler33");
    let (w, _) = own.run(&exe, "SC Titles r33y", &[]);
    let dir = own.dir.clone();
    let reach = move |x: u64| mine(&dir, x);
    let ix = Index::with(vec![]);
    // The person's words as the parser leaves them: the title, any case.
    let to = |t| order(Pc::Window { what: What::App("sc titles r33y".into()), to: t }, &ix, &reach, FREE);
    let d = to(WindowTo::Smallest);
    assert!(d.done && unsafe { IsIconic(h(w)) }.as_bool(), "{d:?}");
    let d = to(WindowTo::Normal);
    assert!(d.done && !unsafe { IsIconic(h(w)) }.as_bool(), "{d:?}");
    let d = to(WindowTo::Largest);
    assert!(d.done && unsafe { IsZoomed(h(w)) }.as_bool(), "{d:?}");
    let d = to(WindowTo::Left);
    let left = left_edge(w);
    assert!(d.done && !unsafe { IsZoomed(h(w)) }.as_bool(), "{d:?}");
    let d = to(WindowTo::Right);
    assert!(d.done && left_edge(w) > left, "{d:?}");
    let d = to(WindowTo::NextScreen);
    println!("next screen: {d:?}");
    assert!(d.done || d.said == "There is only one screen.", "{d:?}");
    let d = order(Pc::Close { what: What::App("SC Titles r33y".into()), force: false }, &ix, &reach, FREE);
    until("closed", std::time::Duration::from_secs(5), || !unsafe { IsWindow(Some(h(w))) }.as_bool());
    assert!(d.done, "{d:?}");
}
