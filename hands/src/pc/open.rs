//! Opening a program: in front at once when it runs (also from the tray), else started as Start does. The answer
//! comes at once; whether its window came is checked after.

use super::index::Index;
use super::{names, said, who, wins};
use crate::apps::App;
use sc_core::pc::PcDone;
use std::time::{Duration, Instant};

/// The program the person means: the index, rebuilt once on a miss when it is old, then the task list's names.
pub fn find(ix: &Index, what: &str) -> Result<App, Vec<String>> {
    let all = ix.get();
    match names::best(what, &all, |a| &a.name) {
        Ok(a) => Ok(a.clone()),
        Err(near) if near.is_empty() && !ix.fresh(Duration::from_secs(30)) => {
            names::best(what, &ix.rebuild(), |a| &a.name).cloned().or_else(|_| running_named(what))
        }
        Err(near) if near.is_empty() => running_named(what),
        Err(near) => Err(near),
    }
}

/// A running program by its task list name ("discord.exe"), when nothing installed fits.
fn running_named(what: &str) -> Result<App, Vec<String>> {
    let procs = super::sys::processes();
    let names_: Vec<&str> = procs.iter().map(|(_, _, n)| n.as_str()).collect();
    let found = names::best(what, &names_, |n| n.strip_suffix(".exe").unwrap_or(n)).map_err(|_| vec![])?;
    let pid = procs.iter().find(|(_, _, n)| n == found).map(|(p, ..)| *p).unwrap_or(0);
    let program = super::sys::exe_of(pid);
    let name = found.strip_suffix(".exe").unwrap_or(found).to_string();
    let launch = crate::apps::Launch::Shortcut(program.clone().unwrap_or_default());
    Ok(App { name, launch, program })
}

/// What an open did, for the check after and for "undo that" (r33x).
pub enum Opened {
    Not,
    /// Started; its window is to be checked after.
    Started(App),
    /// It ran: this window came to the front; `was` is how it showed before.
    Front {
        app: String,
        window: u64,
        was: (u32, [i32; 4]),
    },
}

/// Front when it runs, else started.
pub fn open(ix: &Index, what: &str) -> (PcDone, Opened) {
    let app = match find(ix, what) {
        Ok(a) => a,
        Err(near) => return (said::not_found(what, near), Opened::Not),
    };
    let ws = who::of(&app).windows();
    if let Some(&w) = ws.iter().find(|&&w| wins::visible(w)) {
        return front(&app, w, wins::was(w));
    }
    if let Some(&hidden) = ws.first() {
        // Only hidden windows (the tray): started again as Start does, it shows itself; shown from outside only when
        // nothing came, because a window shown that way can stay blank.
        let _ = crate::apps::start(&app);
        let shown = || who::of(&app).windows().into_iter().find(|&w| wins::visible(w));
        let until = Instant::now() + Duration::from_secs(2);
        while shown().is_none() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(20));
        }
        let w = shown().unwrap_or(hidden);
        // It was in the tray: "undo that" hides it there again.
        return front(&app, w, (windows::Win32::UI::WindowsAndMessaging::SW_HIDE.0 as u32, wins::was(w).1));
    }
    match crate::apps::start(&app) {
        Ok(()) => (said::done(format!("Opening {}.", app.name)), Opened::Started(app)),
        Err(e) => (said::not(format!("{e}.")), Opened::Not),
    }
}

fn front(app: &App, w: u64, was: (u32, [i32; 4])) -> (PcDone, Opened) {
    match wins::to_front(w) {
        true => (said::done(format!("{} is in front.", app.name)), Opened::Front { app: app.name.clone(), window: w, was }),
        false => (said::not(format!("{} runs, but Windows kept it behind.", app.name)), Opened::Not),
    }
}

/// A started program that Windows kept out of the front comes there, unless the person or a task moved on meanwhile.
pub fn in_sight(app: &App, still: impl Fn() -> bool) {
    // Most take the front themselves a moment after their window shows.
    let until = Instant::now() + Duration::from_millis(500);
    while still() && Instant::now() < until {
        std::thread::sleep(Duration::from_millis(20));
    }
    if still()
        && let Some(&w) = who::of(app).windows().iter().find(|&&w| wins::visible(w))
    {
        wins::to_front(w);
    }
}

/// Waits for the started program's window; true when it came within `limit`.
pub fn came(app: &App, limit: Duration) -> bool {
    let until = Instant::now() + limit;
    while Instant::now() < until {
        if who::of(app).windows().iter().any(|&w| wins::visible(w)) {
            return true;
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    false
}
