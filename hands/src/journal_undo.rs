//! "Undo that" (point 3): what Space Command did last, and how to bring it back. Newest last; each undo takes one off,
//! so saying it twice undoes the one before. Kept in the data folder, so it outlives a restart of Hands.
//! Settings and files are brought back here; window steps (keys, restore, reopen) by the server, which acts.

use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
#[cfg(not(test))]
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Undo {
    Volume {
        level: f32,
        mute: bool,
    },
    Brightness(u8),
    /// "wifi", "bluetooth" or "all", and the state to put back.
    Radio {
        which: String,
        on: bool,
    },
    NightLight(bool),
    /// Renamed or moved: from `now` back to `back`.
    Move {
        now: PathBuf,
        back: PathBuf,
    },
    /// In the Recycle Bin: put back where it was.
    Recycled {
        path: PathBuf,
    },
    /// A copy we made: to the Recycle Bin.
    Remove {
        path: PathBuf,
    },
    /// A folder we made: gone again while it is empty, never with what was put in it since.
    Folder {
        path: PathBuf,
    },
    /// One order that did many files ("move all the pictures"): taken back together.
    Many(Vec<Undo>),
    /// Keys that take it back (Ctrl+Z, Ctrl+Shift+T), only in this same window and only while it is in front.
    Keys {
        window: u64,
        who: Option<(u32, u32, u64)>,
        keys: String,
        /// r35c: the window's title (its tab) when this was kept: Ctrl+W only closes that same tab.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        title: Option<String>,
        /// Ctrl+Z after typing: a hash of the box's text just after (never the words). Changed since: not pressed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        text: Option<u64>,
    },
    /// Minimised or maximised: back to its normal size.
    Restore {
        window: u64,
        who: Option<(u32, u32, u64)>,
    },
    /// Closed: started again.
    Reopen {
        program: PathBuf,
    },
    /// r33x: a PC order that takes it back, done as the person's PC orders are and never put on the stack itself:
    /// "close X" for an "open X" that started X, "open X" for an app closed in a host's window.
    Order(sc_core::pc::Pc),
    /// r33x: a window put back where and as it was (`show` is Windows' show command, 0 when it was hidden), and
    /// `before`, the window that was in front, in front again (0: none).
    Placed {
        window: u64,
        who: Option<(u32, u32, u64)>,
        show: u32,
        rect: [i32; 4],
        before: u64,
    },
    /// r36o: text written at the cursor. What tells it again never goes to disk: a mark of a short code gives the
    /// code away.
    Typed {
        window: u64,
        who: Option<(u32, u32, u64)>,
        #[serde(skip)]
        text: Option<Written>,
    },
    /// Sent, paid, deleted for good.
    Cannot,
    /// r37a: a control a task's step changed (the AI's own typing, a switch, a check box): put back as it was. The
    /// old text stays in memory only, never on disk: after a restart it cannot come back (`None`).
    Control {
        window: u64,
        who: Option<(u32, u32, u64)>,
        place: crate::reader::Place,
        back: Back,
    },
}

/// r37a: how a control comes back.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Back {
    /// (the text before, the text the step set); None: it was not kept.
    Text(#[serde(skip)] Option<(String, String)>),
    Switch(bool),
}

/// What was written: its length and mark, what it replaced, and the person's keys and clicks counted then.
#[derive(Debug, Clone, PartialEq)]
pub struct Written {
    pub mark: sc_core::journal::Mark,
    pub old: Option<String>,
    pub pressed: u64,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Entry {
    /// What was done, as the person reads it: "renamed draft.txt to final.txt".
    pub what: String,
    pub undo: Undo,
    /// Seconds since 1970.
    #[serde(default)]
    pub at: u64,
    /// r42: it was tried and did not come back. It gets one more try, then the one before it has its turn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub tried: bool,
}

const KEEP: usize = 30;
/// "That" is something just done. Yesterday's rename is not taken back by a word said today.
const RECENT: u64 = 60 * 60;

fn now() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs())
}
/// The list, and what of it may be on disk.
struct List {
    /// None: not read from the file yet.
    all: Option<Vec<Entry>>,
    /// History is Off: nothing of it goes to disk.
    in_memory: bool,
    /// What was done until then stays off the disk: it was done while History was Off.
    since: u64,
}

impl List {
    const NEW: Self = Self { all: None, in_memory: false, since: 0 };

    fn with<T>(&mut self, file: &Path, f: impl FnOnce(&mut Vec<Entry>) -> T) -> T {
        let all = self.all.get_or_insert_with(|| if self.in_memory { vec![] } else { load(file) });
        let was = all.clone();
        let out = f(all);
        if !self.in_memory && *all != was {
            let kept: Vec<Entry> = all.iter().filter(|e| e.at > self.since).cloned().collect();
            if let Err(e) = save(file, &kept) {
                eprintln!("the undo list was not saved: {e}");
            }
        }
        out
    }

    fn keep_in_memory(&mut self, file: &Path, on: bool) -> std::io::Result<()> {
        if self.in_memory && !on {
            self.since = now();
        }
        self.in_memory = on;
        if !on {
            return Ok(());
        }
        self.all.get_or_insert_default();
        delete(file)
    }

    fn forget(&mut self, file: &Path) -> std::io::Result<()> {
        self.all = Some(vec![]);
        delete(file)
    }
}

/// The list, a save that ended in the middle, and the damaged one kept aside. All are tried; the first error is told.
fn delete(file: &Path) -> std::io::Result<()> {
    flag(|d| d.store(false, SeqCst));
    let gone = |f: PathBuf| match std::fs::remove_file(f) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    };
    let all = [file.into(), file.with_extension("tmp"), file.with_extension("damaged.json")].map(gone);
    all.into_iter().collect()
}

#[cfg(not(test))]
static STACK: Mutex<List> = Mutex::new(List::NEW);

#[cfg(not(test))]
fn list<T>(f: impl FnOnce(&mut List, &Path) -> T) -> T {
    f(&mut STACK.lock().unwrap_or_else(|e| e.into_inner()), &file())
}

/// History Off (`HandsSettings.undo_in_memory`): the files go and the list lives in memory only. Back on, only what is
/// done from then on is written.
pub fn keep_in_memory(on: bool) -> std::io::Result<()> {
    list(|l, file| l.keep_in_memory(file, on))
}

/// "Delete my history": nothing done until now can be taken back any more, and its files are gone.
pub fn forget() -> std::io::Result<()> {
    list(|l, file| l.forget(file))
}

#[cfg(not(test))]
fn file() -> PathBuf {
    crate::server::data_dir().join("undo.json")
}

fn with<T>(f: impl FnOnce(&mut Vec<Entry>) -> T) -> T {
    list(|l, file| l.with(file, f))
}

/// The list as it was saved. A damaged file is kept beside it as `undo.damaged.json`, and `damaged` says so once.
fn load(file: &Path) -> Vec<Entry> {
    let Ok(b) = std::fs::read(file) else { return vec![] };
    serde_json::from_slice(&b).unwrap_or_else(|_| {
        let _ = std::fs::rename(file, file.with_extension("damaged.json"));
        flag(|d| d.store(true, SeqCst));
        vec![]
    })
}

/// Written beside it, flushed to disk, then renamed over the old one: a power cut leaves the old list or the new one.
fn save(file: &Path, all: &[Entry]) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(d) = file.parent() {
        std::fs::create_dir_all(d)?;
    }
    let side = file.with_extension("tmp");
    let mut f = std::fs::File::create(&side)?;
    f.write_all(&serde_json::to_vec(all)?)?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&side, file)
}

/// Was a damaged list found? Each test has its own, as with the list.
fn flag<T>(f: impl FnOnce(&AtomicBool) -> T) -> T {
    #[cfg(not(test))]
    static DAMAGED: AtomicBool = AtomicBool::new(false);
    #[cfg(test)]
    thread_local!(static DAMAGED: AtomicBool = const { AtomicBool::new(false) });
    #[cfg(not(test))]
    return f(&DAMAGED);
    #[cfg(test)]
    DAMAGED.with(f)
}

/// Said with the first "undo that" after a damaged list was found, once.
pub fn damaged() -> &'static str {
    match flag(|d| d.swap(false, SeqCst)) {
        true => " My list of what I can undo was damaged, so I started a new one. The old one is kept as undo.damaged.json.",
        false => "",
    }
}

/// Each test has its own, always in memory, and the person's file is never touched.
#[cfg(test)]
fn list<T>(f: impl FnOnce(&mut List, &Path) -> T) -> T {
    thread_local!(static STACK: std::cell::RefCell<List> = const { std::cell::RefCell::new(List::NEW) });
    STACK.with_borrow_mut(|l| {
        l.in_memory = true;
        f(l, Path::new(r"Z:\no such folder\undo.json"))
    })
}

pub fn push(what: impl Into<String>, undo: Undo) {
    with(|all| {
        all.push(Entry { what: what.into(), undo, at: now(), tried: false });
        let over = all.len().saturating_sub(KEEP);
        all.drain(..over);
    });
}

/// The newest thing done in the last hour, taken off the list.
pub fn pop() -> Option<Entry> {
    with(|all| all.pop_if(|e| now().saturating_sub(e.at) <= RECENT))
}

/// The same, left on the list: it leaves with `settle`, once it was brought back (r42).
pub fn newest() -> Option<Entry> {
    with(|all| all.last().filter(|e| now().saturating_sub(e.at) <= RECENT).cloned())
}

/// Whether a window is still the one an entry was made in.
type Same<'a> = &'a dyn Fn(u64, &Option<(u32, u32, u64)>) -> bool;

/// The newest thing done, when "undo that" would bring it back now. `same`: that window is still the one it was.
pub fn can_undo(same: Same) -> Option<Entry> {
    fn back(u: &Undo, same: Same) -> bool {
        match u {
            Undo::Cannot | Undo::Typed { text: None, .. } | Undo::Control { back: Back::Text(None), .. } => false,
            Undo::Keys { window, who, .. }
            | Undo::Restore { window, who }
            | Undo::Placed { window, who, .. }
            | Undo::Typed { window, who, .. }
            | Undo::Control { window, who, .. } => same(*window, who),
            Undo::Move { now: p, .. } | Undo::Remove { path: p } | Undo::Folder { path: p } | Undo::Reopen { program: p } => {
                p.exists()
            }
            Undo::Many(all) => all.iter().any(|u| back(u, same)),
            Undo::Volume { .. }
            | Undo::Brightness(_)
            | Undo::Radio { .. }
            | Undo::NightLight(_)
            | Undo::Recycled { .. }
            | Undo::Order(_) => true,
        }
    }
    newest().filter(|e| back(&e.undo, same))
}

/// `e` was tried, and `r` is how that went. What did not come back stays for one more try, then it goes, so that it
/// never stands before the ones under it for good.
pub fn settle(e: &Entry, r: Result<String, (String, Rest)>) -> Result<String, String> {
    let (said, left) = match r {
        Err((why, Rest::Wait)) => return Err(why),
        Err((why, Rest::Again(undo))) if !e.tried => {
            let again = format!("{}. Say \"undo that\" again to try once more", why.trim_end_matches('.'));
            (Err(again), Some(Entry { undo: *undo, tried: true, ..e.clone() }))
        }
        r => (r.map_err(|(why, _)| why), None),
    };
    with(|all| {
        if let Some(at) = all.iter().rposition(|x| x == e) {
            all.splice(at..=at, left);
        }
    });
    said
}

/// Not what the caller looked for: still the newest one.
pub fn put_back(e: Entry) {
    with(|all| all.push(e));
}

/// What a failed undo leaves on the list.
#[derive(Debug, Clone, PartialEq)]
pub enum Rest {
    /// All of it, untouched: its window is not in front now.
    Wait,
    /// This much did not come back, and may on another try.
    Again(Box<Undo>),
    /// It can never come back: its window is gone, its text changed.
    Never,
}

/// What `of` undos of one order come to. `bad`: those that failed, newest first.
pub fn together(what: &str, of: usize, bad: Vec<(String, Rest)>) -> Result<String, (String, Rest)> {
    let Some((why, _)) = bad.first() else { return Ok(format!("Took it back: I had {what}")) };
    let said = format!("I took back {} of {of}: {why}", of - bad.len());
    let left: Vec<Undo> =
        bad.into_iter().rev().filter_map(|(_, r)| if let Rest::Again(u) = r { Some(*u) } else { None }).collect();
    Err((said, if left.is_empty() { Rest::Never } else { Rest::Again(Box::new(Undo::Many(left))) }))
}

/// Brings back a setting or a file, or says why not and what is left of it. `None`: a window step, which is the server's.
pub fn bring_back(e: &Entry) -> Option<Result<String, (String, Rest)>> {
    if let Undo::Many(all) = &e.undo {
        // r33x: one with a window step in it is the server's, all of it.
        if all.iter().any(|u| {
            matches!(
                u,
                Undo::Keys { .. }
                    | Undo::Restore { .. }
                    | Undo::Reopen { .. }
                    | Undo::Order(_)
                    | Undo::Placed { .. }
                    | Undo::Typed { .. }
                    | Undo::Control { .. }
            )
        }) {
            return None;
        }
        // Newest first, as it was done. One that cannot come back does not keep the others.
        let one = |u: &Undo| bring_back(&Entry { undo: u.clone(), ..e.clone() });
        let bad = all.iter().rev().filter_map(|u| one(u)?.err()).collect();
        return Some(together(&e.what, all.len(), bad));
    }
    use crate::system_settings::os;
    let back = |r: Result<(), String>, said: String| Some(r.map(|()| said));
    let r = match &e.undo {
        Undo::Volume { level, mute } => back(
            os::set_volume_exact(*level, *mute),
            format!("Brought back the volume: {}%{}", (level * 100.0).round(), if *mute { ", muted" } else { "" }),
        ),
        Undo::Brightness(b) => back(os::set_brightness(*b), format!("Brought back the brightness: {b}%")),
        Undo::Radio { which, on } => {
            use crate::system_settings::Radio;
            let r = match which.as_str() {
                "wifi" => Radio::Wifi,
                "bluetooth" => Radio::Bluetooth,
                _ => Radio::All,
            };
            Some(os::radio(r, *on).map(|said| format!("Brought it back: {said}")))
        }
        Undo::NightLight(on) => {
            back(os::set_night_light(*on), format!("Brought back night light: {}", if *on { "on" } else { "off" }))
        }
        Undo::Move { now, back: to } => back(move_back(now, to), format!("Brought back {}", to.display())),
        Undo::Recycled { path } => back(from_bin(path), format!("Brought back {} from the Recycle Bin", path.display())),
        Undo::Remove { path } => {
            back(crate::act::recycle_path(path), format!("Took back {}: it is in the Recycle Bin", path.display()))
        }
        Undo::Folder { path } => back(
            std::fs::remove_dir(path).map_err(|_| format!("{} is not empty now, so I left it", path.display())),
            format!("Took back the folder {}", path.display()),
        ),
        Undo::Cannot => return Some(Err((format!("I {} and that cannot be undone", e.what), Rest::Never))),
        Undo::Keys { .. }
        | Undo::Restore { .. }
        | Undo::Reopen { .. }
        | Undo::Order(_)
        | Undo::Placed { .. }
        | Undo::Typed { .. }
        | Undo::Many(_)
        | Undo::Control { .. } => None,
    };
    r.map(|r| r.map_err(|why| (why, Rest::Again(Box::new(e.undo.clone())))))
}

/// Without replacing anything that is there now.
fn move_back(now: &Path, to: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(to).is_ok() && std::fs::symlink_metadata(now).is_ok() {
        return Err(format!("{} is there again now, so I left both as they are", to.display()));
    }
    // r38a: said plainly, not as Windows' "cannot find the path".
    let gone = |p: &Path| std::fs::symlink_metadata(p).is_err();
    if let Some(d) = to.parent().filter(|d| gone(d)) {
        return Err(format!(
            "the folder {} is gone, so I cannot put {} back",
            d.display(),
            to.file_name().unwrap_or_default().to_string_lossy()
        ));
    }
    // It is back already: an earlier try ended in the middle.
    if gone(now) && !gone(to) {
        return Ok(());
    }
    if gone(now) {
        return Err(format!("{} is not there any more, so there is nothing to put back", now.display()));
    }
    std::fs::rename(now, to).map_err(|e| format!("Windows did not move it back: {e}"))
}

/// The newest copy of `path` in the Recycle Bin, put back. Each deleted item is a pair in `<drive>\$Recycle.Bin\<user>`:
/// `$I<id>` holds where it was, `$R<id>` the item itself.
pub fn from_bin(path: &Path) -> Result<(), String> {
    if std::fs::symlink_metadata(path).is_ok() {
        return Err(format!("{} is there again now, so I left it", path.display()));
    }
    let root: PathBuf = path.components().take(1).collect::<PathBuf>().join("\\$Recycle.Bin");
    let mut best: Option<(u64, PathBuf)> = None;
    for user in std::fs::read_dir(&root).map_err(|_| "I cannot read the Recycle Bin".to_string())?.flatten() {
        for f in std::fs::read_dir(user.path()).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            if !name.starts_with("$I") {
                continue;
            }
            if let Some((when, from)) = std::fs::read(f.path()).ok().and_then(|b| info(&b))
                && from.eq_ignore_ascii_case(&path.to_string_lossy())
                && best.as_ref().is_none_or(|(t, _)| when > *t)
            {
                best = Some((when, f.path()));
            }
        }
    }
    let (_, i) = best.ok_or_else(|| format!("{} is not in the Recycle Bin any more", path.display()))?;
    let r = i.with_file_name(i.file_name().unwrap_or_default().to_string_lossy().replacen("$I", "$R", 1));
    std::fs::rename(&r, path).map_err(|e| format!("Windows did not put it back: {e}"))?;
    let _ = std::fs::remove_file(&i);
    Ok(())
}

/// A `$I` file: version (8 bytes), size (8), when deleted (8), then (version 2) a length (4) and the path in UTF-16.
fn info(b: &[u8]) -> Option<(u64, String)> {
    let num = |at: usize| b.get(at..at + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap_or_default()));
    let when = num(16)?;
    let (start, end) = match num(0)? {
        2 => {
            let n = u32::from_le_bytes(b.get(24..28)?.try_into().ok()?) as usize;
            (28, 28 + n * 2)
        }
        _ => (24, b.len().min(24 + 520)),
    };
    let w: Vec<u16> = b.get(start..end)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).collect();
    Some((when, String::from_utf16_lossy(&w).trim_end_matches('\0').to_string()))
}

/// Keeps a done file step for "undo that", all its files as one.
pub fn after_files(ops: &[sc_core::step::FileOp]) {
    let mut all: Vec<(String, Undo)> = ops.iter().map(undo_of).collect();
    if all.len() < 2 {
        return all.pop().into_iter().for_each(|(what, undo)| push(what, undo));
    }
    let what = format!("{}, and {} more", all[0].0, all.len() - 1);
    let undo = if all.iter().all(|(_, u)| *u == Undo::Cannot) {
        Undo::Cannot
    } else {
        Undo::Many(all.into_iter().map(|(_, u)| u).collect())
    };
    push(what, undo);
}

fn undo_of(op: &sc_core::step::FileOp) -> (String, Undo) {
    use sc_core::step::FileOp::*;
    let name = |p: &Path| p.file_name().map_or(p.display().to_string(), |n| n.to_string_lossy().into_owned());
    match op {
        Rename { path, to } => {
            (format!("renamed {} to {to}", name(path)), Undo::Move { now: path.with_file_name(to), back: path.clone() })
        }
        // Taking this back would not bring back the file it replaced (r33rg): the person finds that one by its new name.
        Move { path, into, replace: true } | Copy { path, into, replace: true } => (
            format!("replaced {} in {}, the one before is kept with \"(old)\" in its name,", name(path), into.display()),
            Undo::Cannot,
        ),
        Move { path, into, .. } => (
            format!("moved {} to {}", name(path), into.display()),
            Undo::Move { now: into.join(path.file_name().unwrap_or_default()), back: path.clone() },
        ),
        Copy { path, into, .. } => (
            format!("copied {} to {}", name(path), into.display()),
            Undo::Remove { path: into.join(path.file_name().unwrap_or_default()) },
        ),
        NewFolder { path } => (format!("made the folder {}", name(path)), Undo::Folder { path: path.clone() }),
        Recycle { path, permanent: false } => (format!("deleted {}", name(path)), Undo::Recycled { path: path.clone() }),
        Recycle { path, permanent: true } => (format!("deleted {} for good", name(path)), Undo::Cannot),
        Write { path, append: true, .. } => (format!("wrote {}", name(path)), Undo::Cannot),
        Write { path, .. } => {
            let old = match path.extension() {
                Some(x) => format!("{} (old).{}", name(&path.with_extension("")), x.to_string_lossy()),
                None => format!("{} (old)", name(path)),
            };
            let said = format!("wrote {} (if it was there before, the old one is \"{old}\" in the Recycle Bin)", name(path));
            (said, Undo::Cannot)
        }
    }
}

/// Words on a button whose result cannot be taken back from here.
const FINAL_WORDS: &[&str] = &[
    "send",
    "reply",
    "post",
    "publish",
    "tweet",
    "pay",
    "buy",
    "purchase",
    "checkout",
    "donate",
    "subscribe",
    "order",
    "submit",
];

/// A done step that cannot be undone, in words: a permanent delete, or a press of Send, Pay and the like.
pub fn cannot(step: &sc_core::step::Step, seen: &sc_core::step::Seen) -> Option<String> {
    use sc_core::step::{Action, FileOp};
    match &step.action {
        Action::File(FileOp::Recycle { path, permanent: true }) => Some(format!("deleted {} for good", path.display())),
        Action::Press | Action::Click { .. } => {
            let name = seen.name.to_lowercase();
            let final_word = name.split(|c: char| !c.is_alphanumeric()).any(|w| FINAL_WORDS.contains(&w));
            final_word.then(|| format!("pressed \"{}\"", seen.name))
        }
        _ => None,
    }
}

/// The receipt, with a last line for what cannot be undone.
pub fn receipt(text: String, did: &[crate::act::Did]) -> String {
    let no: Vec<String> = did.iter().filter_map(|d| cannot(&d.step, &d.seen)).collect();
    if no.is_empty() { text } else { format!("{text}Cannot be undone: {}\n", no.join("; ")) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn twice_undoes_the_one_before() {
        push("renamed a", Undo::Cannot);
        push("renamed b", Undo::Cannot);
        assert_eq!(pop().unwrap().what, "renamed b");
        assert_eq!(pop().unwrap().what, "renamed a");
    }

    #[test]
    fn only_what_was_just_done_is_undone_and_a_failed_undo_is_kept() {
        push("renamed a", Undo::Cannot);
        push("renamed b", Undo::Cannot);
        with(|all| all[0].at -= RECENT + 5);
        let b = pop().unwrap();
        put_back(b.clone());
        assert_eq!(pop(), Some(b), "still the newest");
        assert_eq!(pop(), None, "an hour old");
    }

    /// r42: an undo leaves the list only once it was brought back; what failed gets one more try, alone.
    #[test]
    fn a_failed_undo_stays_for_one_more_try() {
        let dir = std::env::temp_dir().join(format!("sc-undo-failed-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let at = |n: &str| dir.join(n);
        for n in ["1b", "2b", "2"] {
            std::fs::write(at(n), n).unwrap();
        }
        let undo = || {
            let e = newest()?;
            Some(settle(&e, bring_back(&e).unwrap()))
        };
        push("older", Undo::Cannot);
        let mv = |now: &str, back: &str| Undo::Move { now: at(now), back: at(back) };
        push("moved two", Undo::Many(vec![mv("1b", "1"), mv("2b", "2")]));
        let why = undo().unwrap().unwrap_err();
        assert!(why.starts_with("I took back 1 of 2") && why.contains("once more"), "{why}");
        assert_eq!(newest().unwrap().undo, Undo::Many(vec![mv("2b", "2")]), "only what is left");
        std::fs::remove_file(at("2")).unwrap();
        assert!(undo().unwrap().is_ok() && at("2").exists());
        assert_eq!(newest().unwrap().what, "older");
        // It ended after the file went back and before the list said so: the next try finds it back.
        push("moved 1", mv("1b", "1"));
        assert!(undo().unwrap().is_ok() && at("1").exists());
        // What fails twice makes room, and what waits for its window is not touched.
        push("moved 9", mv("9b", "9"));
        let e = newest().unwrap();
        assert_eq!(settle(&e, Err(("later".into(), Rest::Wait))), Err("later".into()));
        assert_eq!(newest(), Some(e));
        assert!(undo().unwrap().is_err() && newest().unwrap().what == "moved 9");
        assert!(undo().unwrap().is_err() && newest().unwrap().what == "older");
        assert!(undo().unwrap().is_err() && newest().is_none(), "what can never come back goes at once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// r42: a cut file is kept aside and said once, and a save that ended in the middle leaves the old list.
    #[test]
    fn a_damaged_list_is_kept_aside_and_a_half_save_harms_nothing() {
        let dir = std::env::temp_dir().join(format!("sc-undo-file-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("undo.json");
        assert!(load(&file).is_empty() && damaged().is_empty(), "no list yet is no damage");
        let all = vec![Entry { what: "renamed a".into(), undo: Undo::Cannot, at: 5, tried: false }];
        save(&file, &all).unwrap();
        std::fs::write(dir.join("undo.tmp"), "[{\"wh").unwrap();
        assert_eq!(load(&file), all);
        save(&file, &all).unwrap();
        assert!(!dir.join("undo.tmp").exists());
        let whole = std::fs::read(&file).unwrap();
        std::fs::write(&file, &whole[..whole.len() / 2]).unwrap();
        assert!(load(&file).is_empty());
        std::thread::spawn(damaged).join().unwrap(); // another test meanwhile
        assert_eq!(std::fs::read(dir.join("undo.damaged.json")).unwrap(), whole[..whole.len() / 2]);
        assert!(damaged().contains("damaged") && damaged().is_empty(), "said once");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// A2: with History Off nothing of the list is on disk; back on, only what is done from then on.
    #[test]
    fn history_off_keeps_the_list_in_memory_and_off_the_disk() {
        let dir = std::env::temp_dir().join(format!("sc-undo-memory-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("undo.json");
        let on_disk = || std::fs::read_dir(&dir).map_or(0, |d| d.count());
        let did = |what: &str, at: u64| Entry { what: what.into(), undo: Undo::Brightness(5), at, tried: false };
        let mut l = List::NEW;
        l.with(&file, |all| all.push(did("before", 5)));
        for n in ["undo.tmp", "undo.damaged.json"] {
            std::fs::write(dir.join(n), "[").unwrap();
        }
        l.keep_in_memory(&file, true).unwrap();
        assert_eq!(on_disk(), 0);
        l.with(&file, |all| all.push(did("while off", now())));
        l.keep_in_memory(&file, true).unwrap(); // sent again with every other setting
        assert_eq!((on_disk(), l.with(&file, |all| all.len())), (0, 2), "both can still be taken back");
        l.keep_in_memory(&file, false).unwrap();
        l.with(&file, |all| all.push(did("after", now() + 1)));
        assert_eq!(load(&file).iter().map(|e| e.what.as_str()).collect::<Vec<_>>(), ["after"]);
        assert_eq!(l.with(&file, |all| all.len()), 3);

        // Started with History Off: an old file is not read, and goes.
        let mut l = List::NEW;
        l.keep_in_memory(&file, true).unwrap();
        assert_eq!((on_disk(), l.with(&file, |all| all.len())), (0, 0));
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// "Delete my history": memory and every file, also when the list is damaged; what is done later is kept again.
    #[test]
    fn a_forgotten_list_is_gone_from_memory_and_disk() {
        let dir = std::env::temp_dir().join(format!("sc-undo-forget-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let file = dir.join("undo.json");
        let did = || Entry { what: "renamed a".into(), undo: Undo::Cannot, at: 5, tried: false };
        let mut l = List::NEW;
        l.with(&file, |all| all.push(did()));
        l.forget(&file).unwrap();
        assert!(!file.exists() && l.with(&file, |all| all.is_empty()));
        for n in ["undo.json", "undo.tmp", "undo.damaged.json"] {
            std::fs::write(dir.join(n), "[{\"wh").unwrap();
        }
        l.forget(&file).unwrap();
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 0);
        l.with(&file, |all| all.push(did()));
        assert_eq!(load(&file).len(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn only_what_would_really_come_back_is_offered() {
        let who = Some((1, 2, 3));
        let there = |w: u64, x: &Option<(u32, u32, u64)>| w == 7 && *x == who;
        let what = || can_undo(&there).map(|e| e.what);
        assert_eq!(what(), None);
        push("set the brightness", Undo::Brightness(40));
        assert_eq!(what().as_deref(), Some("set the brightness"));
        for (name, undo) in [
            ("sent it", Undo::Cannot),
            ("minimised a closed window", Undo::Restore { window: 8, who }),
            ("moved a file that is gone", Undo::Move { now: r"Z:\gone.txt".into(), back: r"Z:\was.txt".into() }),
            ("did two that cannot", Undo::Many(vec![Undo::Cannot, Undo::Restore { window: 8, who }])),
            ("wrote before a restart", Undo::Typed { window: 7, who, text: None }),
        ] {
            push(name, undo);
            assert_eq!(what(), None, "{name}: and the one under it is not what \"undo that\" takes");
        }
        push("minimised it", Undo::Restore { window: 7, who });
        assert_eq!(what().as_deref(), Some("minimised it"));
        with(|all| all.last_mut().unwrap().at -= RECENT + 5);
        assert_eq!(what(), None, "an hour old");
    }

    #[test]
    fn many_files_come_back_together_and_a_folder_only_while_it_is_empty() {
        use sc_core::step::FileOp;
        let dir = std::env::temp_dir().join(format!("sc-undo-many-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let into = dir.join("into");
        std::fs::create_dir_all(&into).unwrap();
        let ops: Vec<FileOp> = ["1.txt", "2.txt", "3.txt"]
            .iter()
            .map(|n| {
                std::fs::write(into.join(n), "x").unwrap();
                FileOp::Move { path: dir.join(n), into: into.clone(), replace: false }
            })
            .collect();
        after_files(&ops);
        std::fs::write(dir.join("2.txt"), "newer").unwrap();
        let e = pop().unwrap();
        assert!(e.what.ends_with("and 2 more"), "{}", e.what);
        let (said, _) = bring_back(&e).unwrap().unwrap_err();
        assert!(said.starts_with("I took back 2 of 3"), "{said}");
        assert!(dir.join("1.txt").exists() && dir.join("3.txt").exists());
        assert_eq!(std::fs::read_to_string(dir.join("2.txt")).unwrap(), "newer", "nothing is replaced");
        assert_eq!(pop(), None, "one order, one undo");

        after_files(&[FileOp::NewFolder { path: into.clone() }]);
        let e = pop().unwrap();
        assert!(bring_back(&e).unwrap().is_err() && into.join("2.txt").exists(), "what was put in it stays");
        std::fs::remove_file(into.join("2.txt")).unwrap();
        assert!(bring_back(&e).unwrap().is_ok() && !into.exists());
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// r33rg: a copy or move that replaced a file is not "taken back": the replaced file cannot come back.
    #[test]
    fn a_replace_is_said_to_be_final() {
        use sc_core::step::FileOp;
        let (path, into) = (PathBuf::from(r"C:\a\report.txt"), PathBuf::from(r"C:\b"));
        for op in [
            FileOp::Copy { path: path.clone(), into: into.clone(), replace: true },
            FileOp::Move { path: path.clone(), into: into.clone(), replace: true },
        ] {
            let (what, undo) = undo_of(&op);
            assert!(what.starts_with("replaced report.txt in C:\\b") && what.contains("(old)") && undo == Undo::Cannot, "{what}");
        }
        assert_eq!(undo_of(&FileOp::Copy { path, into, replace: false }).1, Undo::Remove { path: r"C:\b\report.txt".into() });
    }

    #[test]
    fn a_recycled_file_comes_back_and_a_moved_one_goes_back() {
        let dir = std::env::temp_dir().join(format!("sc-undo-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (a, b) = (dir.join("a.txt"), dir.join("b.txt"));
        std::fs::write(&a, "kept").unwrap();
        std::fs::rename(&a, &b).unwrap();
        move_back(&b, &a).unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "kept");
        crate::act::recycle_path(&a).unwrap();
        assert!(!a.exists());
        from_bin(&a).unwrap();
        assert_eq!(std::fs::read_to_string(&a).unwrap(), "kept", "back from the Recycle Bin");
        assert!(from_bin(&a).is_err(), "it is there already");
        // r38a: what is gone is said plainly, never as Windows' error.
        assert!(move_back(&b, &dir.join("c.txt")).unwrap_err().contains("is not there any more"));
        let _ = std::fs::remove_dir_all(&dir);
        let why = move_back(&b, &a).unwrap_err();
        assert!(why.starts_with("the folder ") && why.contains("is gone") && !why.contains("os error"), "{why}");
    }

    #[test]
    fn send_and_permanent_delete_cannot_be_undone() {
        use sc_core::step::{Action, Expect, FileOp, Seen, Step};
        let step = |action| Step { action, expect: Expect::Nothing };
        let seen = |name: &str| Seen {
            program: String::new(),
            process: 0,
            window: 0,
            window_title: String::new(),
            window_class: String::new(),
            kind: sc_core::step::Kind::Button,
            name: name.into(),
            automation_id: String::new(),
            runtime_id: vec![],
            password: false,
            administrator: false,
            in_start_menu: false,
        };
        assert!(cannot(&step(Action::Press), &seen("Send")).is_some());
        assert!(cannot(&step(Action::Press), &seen("Pay now")).is_some());
        assert!(cannot(&step(Action::Press), &seen("Sender settings")).is_none());
        assert!(cannot(&step(Action::Press), &seen("Save")).is_none());
        let gone = Action::File(FileOp::Recycle { path: "C:\\x.txt".into(), permanent: true });
        assert!(cannot(&step(gone), &seen("")).is_some());
        let bin = Action::File(FileOp::Recycle { path: "C:\\x.txt".into(), permanent: false });
        assert!(cannot(&step(bin), &seen("")).is_none());
    }
}
