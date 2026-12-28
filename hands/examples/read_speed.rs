//! Reads every open window five times. Prints program names, counts and times only, never content.
use sc_hands::reader::{Reader, window_title};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{HWND, LPARAM};
use windows::Win32::UI::WindowsAndMessaging::{EnumWindows, IsIconic, IsWindowVisible};
use windows::core::BOOL;

extern "system" fn each(h: HWND, list: LPARAM) -> BOOL {
    if unsafe { IsWindowVisible(h).as_bool() && !IsIconic(h).as_bool() } && !window_title(h.0 as u64).is_empty() {
        unsafe { &mut *(list.0 as *mut Vec<u64>) }.push(h.0 as u64);
    }
    true.into()
}

fn main() {
    sc_hands::init();
    let mut list: Vec<u64> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut list as isize)) };
    let mut r = Reader::new();
    println!("{:<28}{:>9}{:>8}{:>12}{:>12}", "program", "controls", "usable", "middle ms", "worst ms");
    for w in list {
        let mut times = vec![];
        let mut last = None;
        for _ in 0..5 {
            let t = Instant::now();
            last = r.read(w, Duration::from_secs(3)).ok();
            times.push(t.elapsed().as_secs_f64() * 1000.0);
        }
        times.sort_by(f64::total_cmp);
        let Some(all) = last.filter(|c| !c.is_empty()) else { continue };
        let program = all[0].seen.program.rsplit('\\').next().unwrap().to_string();
        let usable =
            all.iter().filter(|c| c.enabled && !c.seen.name.is_empty() && (c.can_press || c.can_write || c.on.is_some())).count();
        println!("{program:<28}{:>9}{usable:>8}{:>12.1}{:>12.1}", all.len(), times[2], times[4]);
    }
}
