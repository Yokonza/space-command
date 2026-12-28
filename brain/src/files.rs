//! The person's own files, found by name, kind and age. Read only: names, sizes and dates, never contents.

use sc_core::rules::{Access, access};
use sc_core::step::FileOp;
use std::path::PathBuf;
use std::time::{Duration, SystemTime};

mod look;
pub mod told;
pub use look::*;

#[derive(Debug, PartialEq)]
pub struct Found {
    pub path: PathBuf,
    pub bytes: u64,
    pub modified: SystemTime,
}

const FOLDERS: &[&str] = &["Downloads", "Desktop", "Documents", "Pictures", "Videos", "Music"];
// shortcut: stops after this many entries, so a huge folder cannot hang a request.
const MAX_SEEN: usize = 30_000;

/// The usual folders of this Windows user, OneDrive copies included.
pub fn home_folders() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from) else {
        return vec![];
    };
    let onedrive = home.join("OneDrive");
    FOLDERS.iter().flat_map(|f| [home.join(f), onedrive.join(f)]).filter(|p| p.is_dir()).collect()
}

/// Newest first, at most `max`. Every word must be in the file name (any case); `ext` may start with a dot.
/// A folder the person set to Never (`folders`, idea 5) is not looked into.
pub fn find(
    roots: &[PathBuf],
    folders: &[(String, Access)],
    words: &str,
    ext: &str,
    days: Option<f64>,
    now: SystemTime,
    max: usize,
) -> Vec<Found> {
    find_in(roots, folders, words, ext, days, now, max, false, &std::sync::atomic::AtomicBool::new(false))
}

/// `find`, and with `deep` (the person named a folder or a drive, audit row 19) 64 folders down and up to two
/// million entries instead of 4 and 30,000.
#[allow(clippy::too_many_arguments)]
pub fn find_in(
    roots: &[PathBuf],
    folders: &[(String, Access)],
    words: &str,
    ext: &str,
    days: Option<f64>,
    now: SystemTime,
    max: usize,
    deep: bool,
    stop: &std::sync::atomic::AtomicBool,
) -> Vec<Found> {
    let (most_seen, most_depth) = if deep { (2_000_000, 64) } else { (MAX_SEEN, 4) };
    let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
    let ext = ext.trim().trim_start_matches('.').to_lowercase();
    let since = days.map(|d| now - Duration::from_secs_f64(d.clamp(0.0, 3650.0) * 86_400.0));
    let mut out = vec![];
    let mut dirs: Vec<(PathBuf, u32)> = roots.iter().map(|r| (r.clone(), 0)).collect();
    let mut seen = 0;
    while let Some((dir, depth)) = dirs.pop() {
        if stop.load(std::sync::atomic::Ordering::SeqCst) {
            break;
        }
        if matches!(access(&dir, folders), Some((_, Access::Never))) {
            continue;
        }
        let Ok(list) = std::fs::read_dir(&dir) else { continue };
        for e in list.flatten() {
            seen += 1;
            if seen > most_seen {
                break;
            }
            // Not followed: links and junctions could lead outside the chosen folders.
            let Ok(md) = e.metadata() else { continue };
            let name = e.file_name().to_string_lossy().to_lowercase();
            if name.starts_with('.') || md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() {
                if depth < most_depth {
                    dirs.push((e.path(), depth + 1));
                }
                continue;
            }
            let Ok(modified) = md.modified() else { continue };
            if (!ext.is_empty() && !name.ends_with(&format!(".{ext}")))
                || !words.iter().all(|w| name.contains(w.as_str()))
                || since.is_some_and(|s| modified < s)
            {
                continue;
            }
            out.push(Found { path: e.path(), bytes: md.len(), modified });
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.modified));
    out.truncate(max);
    out
}

/// "3 hours ago", for the model and the person.
pub fn ago(t: SystemTime, now: SystemTime) -> String {
    let s = now.duration_since(t).unwrap_or_default().as_secs();
    match s {
        0..120 => "just now".into(),
        120..7200 => format!("{} minutes ago", s / 60),
        7200..172_800 => format!("{} hours ago", s / 3600),
        _ => format!("{} days ago", s / 86_400),
    }
}

/// One line per file, for the model.
pub fn lines(found: &[Found], now: SystemTime) -> String {
    if found.is_empty() {
        return "I didn't find a match in the folders I could search (Downloads, Desktop, Documents, Pictures, Videos, Music; very deep or locked folders are skipped).".into();
    }
    found
        .iter()
        .map(|f| format!("{} ({} KB, changed {})", f.path.display(), f.bytes.div_ceil(1024), ago(f.modified, now)))
        .collect::<Vec<_>>()
        .join("\n")
}

/// A file action the request names (idea 4), done by Hands on disk instead of clicking File Explorer:
/// "move draft.txt to Documents", "copy a.txt into the box folder", "delete old.txt", "make a folder called May".
/// The file needs its ending or quotes. A folder is a usual one (Documents), a full path, or a name inside the
/// folder the Explorer window shows. Rename stays with `effects`. Never a pattern, nor a list of files (`several`).
pub fn asked(request: &str) -> Option<FileOp> {
    one(request).filter(|op| listed(&op.paths()[0]).is_none())
}

/// r39zf: "rename a.txt, b.txt and c.txt in D:\work to x, y and z", "delete a.txt and b.txt from D:\work": one action
/// a file. Err: the one that is not there. None: no list, or its new names or folder are not plain (the AI's work).
pub fn several(request: &str) -> Option<Result<Vec<FileOp>, String>> {
    let op = one(request)?;
    let path = op.paths().swap_remove(0);
    let (dir, from) = (path.parent().filter(|_| path.is_absolute())?, listed(&path)?);
    if let Some(gone) = from.iter().find(|f| !dir.join(f).is_file()) {
        // "a.txt and open b.txt" is another order, no name.
        let name = !gone.to_string_lossy().contains(' ');
        return name.then(|| Err(format!("I found no {} in {}. Which file do you mean?", gone.display(), dir.display())));
    }
    let at = |f: &PathBuf| dir.join(f);
    Some(Ok(match op {
        FileOp::Rename { to, .. } => {
            let to =
                [names(&to), to.split_whitespace().map(String::from).collect()].into_iter().find(|t| t.len() == from.len())?;
            let mut all: Vec<FileOp> = vec![];
            for (f, t) in from.iter().zip(to) {
                let to = match (file(&t), f.extension()) {
                    (Some(whole), _) => whole.to_string_lossy().into_owned(),
                    // "to jan, feb and mar": each keeps its ending; "tell me" is no name.
                    (None, Some(e)) if !t.contains(char::is_whitespace) => format!("{t}.{}", e.to_string_lossy()),
                    _ => return None,
                };
                if all.iter().any(|o| matches!(o, FileOp::Rename { to: t, .. } if t.eq_ignore_ascii_case(&to))) {
                    return None;
                }
                all.push(FileOp::Rename { path: at(f), to });
            }
            all
        }
        FileOp::Move { into, replace, .. } if into.is_dir() => {
            from.iter().map(|f| FileOp::Move { path: at(f), into: into.clone(), replace }).collect()
        }
        FileOp::Copy { into, replace, .. } if into.is_dir() => {
            from.iter().map(|f| FileOp::Copy { path: at(f), into: into.clone(), replace }).collect()
        }
        FileOp::Recycle { permanent, .. } => from.iter().map(|f| FileOp::Recycle { path: at(f), permanent }).collect(),
        _ => return None,
    }))
}

/// "a, b and c" apart.
fn names(s: &str) -> Vec<String> {
    let s = s.replace(" and ", ",").replace(" & ", ",").replace(",and ", ",");
    s.split(',').map(|n| n.trim().to_string()).filter(|n| !n.is_empty()).collect()
}

/// The files a name lists, each with its ending ("a.txt, b.txt and c.txt", "x1.csv x2.csv"). None: it is one file,
/// as "salt and pepper.txt" or anything that is there on disk under the whole name.
fn listed(path: &std::path::Path) -> Option<Vec<PathBuf>> {
    let name = path.file_name()?.to_string_lossy().into_owned();
    if path.is_absolute() && path.exists() {
        return None;
    }
    let whole = |all: Vec<String>| all.iter().map(|n| file(n)).collect::<Option<Vec<_>>>().filter(|v| v.len() > 1);
    whole(names(&name)).or_else(|| {
        let v = whole(name.split_whitespace().map(String::from).collect())?;
        v.iter().all(|f| f.extension() == v[0].extension()).then_some(v)
    })
}

/// The one action the words name, a list of files still as one name.
fn one(request: &str) -> Option<FileOp> {
    let r = crate::effects::bare(request);
    let r = r.trim().trim_end_matches(['.', '!']).trim();
    // r33y: "in D:\work", "in the folder D:\work", "from D:\work": where the file is, said anywhere.
    let (r, dir) = match named_folder(r) {
        Some((rest, d)) => (rest, Some(d)),
        None => (r.to_string(), None),
    };
    let r = r.as_str();
    let inside = |p: PathBuf| match &dir {
        Some(d) if p.is_relative() => d.join(p),
        _ => p,
    };
    // "In the Explorer window sc-files, ...": the window is where bare names are.
    let r = match r.split_once(',') {
        Some((lead, rest)) if lead.trim_start().to_lowercase().starts_with("in ") => rest.trim(),
        _ => r,
    };
    // Audit row 20: "permanently" / "for good" deletes for good; "replace" / "overwrite" replaces what is there.
    let (r, permanent) = cut_words(r, &["permanently ", " permanently", " for good", " forever"]);
    let (r, replace) = cut_words(
        &r,
        &[
            " and replace it",
            " and replace them",
            ", replacing the old one",
            ", replace the old one",
            ", overwrite the old one",
            " and overwrite it",
            " and overwrite them",
            ", replacing it",
            " and replace",
            " and overwrite",
        ],
    );
    let r = sc_core::text::after(&r, "change the name of ").map_or(r.clone(), |rest| format!("rename {rest}"));
    let r = ["make a copy of ", "make me a copy of ", "create a copy of "]
        .iter()
        .find_map(|l| sc_core::text::after(&r, l))
        .map_or(r.clone(), |rest| format!("copy {rest}"));
    let (verb, rest) = r.split_once(char::is_whitespace)?;
    let low = rest.to_ascii_lowercase();
    let op = match verb.to_lowercase().as_str() {
        // r33y: a rename on disk only with a full path; a bare name is the Explorer window's (`effects`).
        "rename" => {
            let at = low.rfind(" to ").map(|i| (i, 4)).or_else(|| low.rfind(" as ").map(|i| (i, 4)))?;
            // In a folder named, a name without its ending is looked up there ("rename draft to final.txt").
            let from = &rest[..at.0];
            let path = inside(file(from).or_else(|| dir.as_ref().and(plain_name(from).map(PathBuf::from)))?);
            let to = plain_name(&rest[at.0 + at.1..])?;
            (path.is_absolute() && !to.contains(['\\', '/'])).then_some(FileOp::Rename { path, to })?
        }
        "delete" | "recycle" | "trash" | "remove" => {
            FileOp::Recycle { path: inside(pattern(rest).or_else(|| file(rest))?), permanent }
        }
        "move" | "put" if low.ends_with("recycle bin") || low.ends_with(" trash") => {
            let at = low.rfind(" in ").or_else(|| low.rfind(" to "))?;
            FileOp::Recycle { path: inside(pattern(&rest[..at]).or_else(|| file(&rest[..at]))?), permanent: false }
        }
        v @ ("move" | "copy" | "put") => {
            let at = low.rfind(" into ").map(|i| (i, 6)).or_else(|| low.rfind(" to ").map(|i| (i, 4)));
            // r38a: "put it in the notes folder": "in" is a place on disk only with a folder said ("the search box" is none).
            let is_folder = |i: usize| {
                let to = low[i + 4..].trim();
                to.ends_with(" folder") || folder(to).is_some_and(|p| p.is_absolute())
            };
            let at = match at.filter(|a| v != "put" || is_folder(a.0 + a.1 - 4)) {
                Some(a) => a,
                None => low.rfind(" in ").filter(|&i| v != "move" && is_folder(i)).map(|i| (i, 4))?,
            };
            // r38a: "into the notes folder in D:\work" is the one in D:\work.
            let (what, into) = (&rest[..at.0], inside(folder(&rest[at.0 + at.1..])?));
            // "move a.txt from Downloads to Documents".
            let wl = what.to_ascii_lowercase();
            let path = match (pattern(what), wl.rfind(" from ")) {
                (Some(p), _) => p,
                (None, Some(i)) => folder(&what[i + 6..])?.join(file(&what[..i])?),
                (None, None) => file(what)?,
            };
            let path = inside(path);
            // r39g: "put example.com in the bookmarks folder": a site, no file to move.
            let site = path.extension().is_some_and(|e| ["com", "org", "net", "io"].iter().any(|t| e.eq_ignore_ascii_case(t)));
            if v == "put" && site && path.is_relative() {
                return None;
            }
            if v == "copy" { FileOp::Copy { path, into, replace } } else { FileOp::Move { path, into, replace } }
        }
        "make" | "create" | "new" => {
            let mut l = low.as_str();
            for w in ["me ", "a ", "new "] {
                l = l.strip_prefix(w).unwrap_or(l);
            }
            let l = l.strip_prefix("folder ")?;
            let name = rest[rest.len() - l.len()..].trim();
            let name = ["called ", "named "].iter().fold(name, |n, w| n.strip_prefix(w).unwrap_or(n));
            let nl = name.to_ascii_lowercase();
            // "on my desktop" (r38a); another " on " is part of the name.
            let on = nl.rfind(" on ").filter(|i| folder(&name[i + 4..]).is_some_and(|p| p.is_absolute()));
            let (name, parent) = match nl.rfind(" in ").or(on) {
                Some(i) => (&name[..i], Some(folder(&name[i + 4..])?)),
                None => (name, None),
            };
            let name = plain_name(name)?;
            // "make a folder called May in D:\work": the folder said first was cut off by `named_folder` (r33rh).
            FileOp::NewFolder { path: inside(parent.map_or_else(|| PathBuf::from(&name), |d| d.join(&name))) }
        }
        _ => return None,
    };
    Some(op)
}

/// r33y: a full folder path after "in" or "from" ("in the folder D:\work"), and the words without it.
/// r38a: a path with spaces is the longest run of words that is a folder on disk.
fn named_folder(r: &str) -> Option<(String, PathBuf)> {
    let w: Vec<&str> = r.split_whitespace().collect();
    let abs = |t: &str| {
        let t = t.trim_end_matches([',', '.']);
        let b = t.as_bytes();
        b.len() > 2
            && b[0].is_ascii_alphabetic()
            && b[1] == b':'
            && b[2] == b'\\'
            && !PathBuf::from(t).extension().is_some_and(|e| (1..=5).contains(&e.len()))
    };
    let low = |i: usize| w[i].to_lowercase();
    let lead = |i: usize| {
        let mut j = i;
        while j > 0 && matches!(low(j - 1).as_str(), "the" | "folder") {
            j -= 1;
        }
        (j > 0 && matches!(low(j - 1).as_str(), "in" | "from")).then(|| j - 1)
    };
    let (start, at) = (1..w.len()).find_map(|i| abs(w[i]).then(|| lead(i).map(|s| (s, i))).flatten())?;
    let whole = (at + 1..w.len())
        .rev()
        .map(|e| (e, w[at..=e].join(" ")))
        .find(|(_, p)| PathBuf::from(p.trim_end_matches([',', '.'])).is_dir());
    let (end, dir) = whole.unwrap_or((at, w[at].into()));
    let dir = PathBuf::from(dir.trim_end_matches([',', '.']));
    let rest = [&w[..start], &w[end + 1..]].concat().join(" ");
    Some((rest, dir))
}

/// r33y: the file named, as it is on disk. Err: one short question, when no file or two fit the name.
pub fn settle(op: FileOp) -> Result<FileOp, String> {
    let mut op = op;
    let path = match &mut op {
        FileOp::Rename { path, .. } | FileOp::Move { path, .. } | FileOp::Copy { path, .. } | FileOp::Recycle { path, .. } => {
            path
        }
        FileOp::NewFolder { .. } | FileOp::Write { .. } => return Ok(op),
    };
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let Some(dir) = path.parent().filter(|_| path.is_absolute() && !path.exists() && !name.contains(['*', '?'])) else {
        return Ok(op);
    };
    let fits: Vec<PathBuf> = std::fs::read_dir(dir)
        .map(|r| r.flatten().map(|e| e.path()).collect::<Vec<_>>())
        .unwrap_or_default()
        .into_iter()
        // A file: "draft" is never the folder "draft.old" (r33rh).
        .filter(|p| p.is_file() && p.file_stem().is_some_and(|s| s.to_string_lossy().eq_ignore_ascii_case(&name)))
        .collect();
    let named = |p: &PathBuf| p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match fits.as_slice() {
        [one] => {
            *path = one.clone();
            Ok(op)
        }
        [] => Err(format!("I found no {name} in {}. Which file do you mean?", dir.display())),
        many => Err(format!("Which one: {}?", many.iter().take(4).map(named).collect::<Vec<_>>().join(" or "))),
    }
}

/// `r` without the first of `words` it holds (any case), and whether one was there.
fn cut_words(r: &str, words: &[&str]) -> (String, bool) {
    match words.iter().find_map(|w| sc_core::text::find(r, w)) {
        Some(at) => (format!("{}{}", &r[..at.start], &r[at.end..]).trim().to_string(), true),
        None => (r.to_string(), false),
    }
}

/// "all .png files in Downloads", "every .tmp file", "*.log": every file with that ending, in the folder named or
/// the one File Explorer shows (audit row 20).
fn pattern(s: &str) -> Option<PathBuf> {
    use sc_core::text::after;
    let t = s.trim();
    let body = ["all ", "every ", "the "].iter().fold(t, |l, w| after(l, w).unwrap_or(l));
    let (ext, rest) = body.split_once(' ').unwrap_or((body, ""));
    let ext = ext.strip_prefix('*').unwrap_or(ext).strip_prefix('.')?.to_lowercase();
    if ext.is_empty() || ext.len() > 8 || !ext.chars().all(char::is_alphanumeric) {
        return None;
    }
    let rest = ["files", "file"].iter().fold(rest.trim_start(), |a, w| after(a, w).unwrap_or(a)).trim();
    let name = PathBuf::from(format!("*.{ext}"));
    if rest.is_empty() {
        return Some(name);
    }
    let dir = ["in ", "from "].iter().find_map(|w| after(rest, w))?;
    Some(folder(dir)?.join(name))
}

fn plain_name(s: &str) -> Option<String> {
    let s = s.trim().trim_matches(|c| matches!(c, '"' | '\'' | '\u{201c}' | '\u{201d}' | '\u{2018}' | '\u{2019}')).trim();
    (!s.is_empty() && !s.contains(['*', '?'])).then(|| s.to_string())
}

/// "the file draft.txt", "'my notes.txt'": one name with its ending, or quoted.
fn file(s: &str) -> Option<PathBuf> {
    let t = s.trim();
    let quoted = t.starts_with(['"', '\'', '\u{201c}', '\u{2018}']);
    let mut t = t;
    let mut a_folder = false;
    for w in ["the ", "file ", "folder "] {
        if t.get(..w.len()).is_some_and(|h| h.eq_ignore_ascii_case(w)) {
            t = &t[w.len()..];
            a_folder |= w == "folder ";
        }
    }
    let name = plain_name(t)?;
    // "the folder Trips": a folder has no ending (audit row 20).
    if a_folder {
        return Some(PathBuf::from(name));
    }
    let ext = name
        .rsplit_once('.')
        .is_some_and(|(a, e)| !a.is_empty() && (1..=5).contains(&e.len()) && e.chars().all(char::is_alphanumeric));
    (quoted || ext || name.contains(":\\")).then(|| PathBuf::from(name))
}

/// "Documents", "my Desktop", "the box folder", "C:\work": a usual folder of the person is its full path.
fn folder(s: &str) -> Option<PathBuf> {
    let mut t = s.trim();
    for w in ["the ", "my ", "your "] {
        if t.get(..w.len()).is_some_and(|h| h.eq_ignore_ascii_case(w)) {
            t = &t[w.len()..];
        }
    }
    let t = t.strip_suffix(" folder").or_else(|| t.strip_suffix(" Folder")).unwrap_or(t);
    let name = plain_name(t)?;
    if let Some(f) = FOLDERS.iter().find(|f| f.eq_ignore_ascii_case(&name)) {
        let home = std::env::var_os("USERPROFILE").map(PathBuf::from)?;
        return Some(home_folders().into_iter().find(|p| p.file_name().is_some_and(|n| n == *f)).unwrap_or(home.join(f)));
    }
    Some(PathBuf::from(name))
}

/// What Hands did, for the reply: "moved draft.txt into Documents".
pub fn did(op: &FileOp) -> String {
    let n = |p: &std::path::Path| p.file_name().map_or_else(|| p.display().to_string(), |f| f.to_string_lossy().into_owned());
    match op {
        FileOp::Rename { path, to } => format!("renamed {} to {to}", n(path)),
        FileOp::Move { path, into, .. } => format!("moved {} into {}", n(path), n(into)),
        FileOp::Copy { path, into, .. } => format!("copied {} into {}", n(path), n(into)),
        FileOp::NewFolder { path } => format!("made the folder {}", n(path)),
        FileOp::Recycle { path, permanent: false } => format!("put {} in the Recycle Bin", n(path)),
        FileOp::Recycle { path, permanent: true } => format!("deleted {} for good", n(path)),
        FileOp::Write { path, append: false, .. } => format!("wrote {}", n(path)),
        FileOp::Write { path, append: true, .. } => format!("added to {}", n(path)),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_by_word_kind_and_age_newest_first() {
        let dir = std::env::temp_dir().join(format!("sc-files-{}", std::process::id()));
        let sub = dir.join("deep").join("er");
        std::fs::create_dir_all(&sub).unwrap();
        for f in ["Invoice March.PDF", "invoice.txt", "photo.png"] {
            std::fs::write(dir.join(f), b"x").unwrap();
        }
        std::fs::write(sub.join("old invoice.pdf"), b"xy").unwrap();
        let roots = [dir.clone()];
        let now = SystemTime::now();
        let pdfs = find(&roots, &[], "invoice", ".pdf", None, now, 10);
        assert_eq!(pdfs.len(), 2, "{pdfs:?}");
        let never = sc_core::rules::folder_rules(&[], &[], &[dir.join("deep").to_string_lossy().into()]);
        assert_eq!(find(&roots, &never, "invoice", ".pdf", None, now, 10).len(), 1, "a Never folder is not listed");
        assert!(find(&roots, &[], "march invoice", "pdf", Some(1.0), now, 10).len() == 1);
        // Everything here is new, so a window in the future finds nothing.
        assert!(find(&roots, &[], "", "", Some(1.0), now + Duration::from_secs(3 * 86_400), 10).is_empty());
        assert_eq!(find(&roots, &[], "", "", None, now, 2).len(), 2);
        assert!(lines(&pdfs, now).contains("KB, changed just now"));
        // The search has limits, so an empty result is never a certainty.
        assert!(lines(&[], now).contains("folders I could search"));
        assert_eq!(ago(now - Duration::from_secs(30 * 3600), now), "30 hours ago");
        std::fs::remove_dir_all(&dir).unwrap();
    }

    /// r33y: the file lines of the forty orders' table, and the others never a file action of their own.
    #[test]
    fn the_forty_orders_file_lines() {
        let show = |op: &FileOp| match op {
            FileOp::Rename { path, to } => format!("file rename {} to {to}", path.display()),
            o => format!("file {o:?}"),
        };
        for l in include_str!("../../checks/orders200.txt").lines().filter(|l| !l.starts_with('#') && !l.trim().is_empty()) {
            let [_, words, want] = [0, 1, 2].map(|i| l.split(" | ").nth(i).unwrap_or("").trim());
            let got = asked(words).map(|o| show(&o));
            match want.starts_with("file ") {
                true => assert_eq!(got.as_deref(), Some(want), "{words}"),
                false => assert_eq!(got, None, "{words}"),
            }
        }
    }

    /// r39zf: several files named one after another are that many actions, not one file called "a.txt and b.txt".
    #[test]
    fn a_list_of_names_is_several_files() {
        let d = std::env::temp_dir().join(format!("sc-several-{}", std::process::id()));
        std::fs::create_dir_all(d.join("old")).unwrap();
        for f in ["draft1.txt", "draft2.txt", "draft3.txt", "x1.csv", "x2.csv", "salt and pepper.txt", "v1.0 notes.txt"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        let at = d.display();
        let ren = |a: &str, b: &str| FileOp::Rename { path: d.join(a), to: b.into() };
        let many = |w: &str| several(&w.replace("{d}", &at.to_string()));
        let three = vec![ren("draft1.txt", "jan.txt"), ren("draft2.txt", "feb.txt"), ren("draft3.txt", "mar.txt")];
        for w in [
            "rename draft1.txt, draft2.txt and draft3.txt in {d} to jan.txt, feb.txt and mar.txt",
            "rename draft1.txt, draft2.txt, and draft3.txt in {d} to jan, feb and mar",
            "rename draft1.txt draft2.txt draft3.txt in {d} to jan feb mar",
        ] {
            assert_eq!(many(w), Some(Ok(three.clone())), "{w}");
            assert_eq!(asked(&w.replace("{d}", &at.to_string())), None, "{w}: no single file");
        }
        let mv = |f: &str| FileOp::Move { path: d.join(f), into: d.join("old"), replace: false };
        assert_eq!(many("move x1.csv and x2.csv to old in {d}"), Some(Ok(vec![mv("x1.csv"), mv("x2.csv")])));
        let bin = |f: &str| FileOp::Recycle { path: d.join(f), permanent: false };
        assert_eq!(many("delete x1.csv and x2.csv in {d}"), Some(Ok(vec![bin("x1.csv"), bin("x2.csv")])));
        // One that is not there: it alone is named, and nothing is done.
        assert_eq!(
            many("delete x1.csv and x9.csv in {d}"),
            Some(Err(format!("I found no x9.csv in {at}. Which file do you mean?")))
        );
        // Names that do not pair up are for the AI, never guessed.
        for w in [
            "rename x1.csv and x2.csv in {d} to monday",
            "rename x1.csv x2.csv in {d} to monday tuesday, keep .csv",
            "rename x1.csv and x2.csv in {d} to monday and tell me",
            "rename x1.csv and x2.csv in {d} to same.csv and same.csv",
        ] {
            assert_eq!(many(w), None, "{w}");
            assert_eq!(asked(&w.replace("{d}", &at.to_string())), None, "{w}");
        }
        // One file whose name only looks like a list.
        for f in ["salt and pepper.txt", "v1.0 notes.txt"] {
            let w = format!("delete {f} in {at}");
            assert_eq!((several(&w), asked(&w)), (None, Some(bin(f))), "{w}");
        }
        std::fs::remove_dir_all(&d).unwrap();
    }

    /// r33y: a file named with its folder, as it is on disk; one short question when none or two fit.
    #[test]
    fn a_named_file_is_found_or_asked_about() {
        let d = std::env::temp_dir().join(format!("sc-settle-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        for f in ["draft.txt", "budget.txt", "budget.csv"] {
            std::fs::write(d.join(f), b"x").unwrap();
        }
        std::fs::create_dir_all(d.join("draft.old")).unwrap();
        let at = d.display();
        let ren = |words: &str| settle(asked(words).unwrap());
        assert_eq!(
            ren(&format!("rename draft to final.txt in {at}")),
            Ok(FileOp::Rename { path: d.join("draft.txt"), to: "final.txt".into() })
        );
        assert_eq!(ren(&format!("rename budget to b.txt in {at}")), Err("Which one: budget.csv or budget.txt?".into()));
        assert_eq!(
            ren(&format!("delete nope.txt from {at}")),
            Err(format!("I found no nope.txt in {at}. Which file do you mean?"))
        );
        assert_eq!(
            asked(&format!("move draft.txt in {at} to Documents")).map(|o| o.paths()[0].clone()),
            Some(d.join("draft.txt"))
        );
        assert_eq!(
            asked(&format!("delete draft.txt in {at}")),
            Some(FileOp::Recycle { path: d.join("draft.txt"), permanent: false })
        );
        assert_eq!(asked("rename draft.txt to final.txt"), None, "a bare name stays with the Explorer window");
        // r33rh: the folder named first is where the new folder goes.
        assert_eq!(asked(&format!("make a folder called May in {at}")), Some(FileOp::NewFolder { path: d.join("May") }));
        std::fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn file_requests_become_one_file_action() {
        let docs = folder("Documents").unwrap();
        assert!(docs.is_absolute() && docs.ends_with("Documents"));
        let r = |path: &str, into: &str| (PathBuf::from(path), PathBuf::from(into));
        assert_eq!(
            asked("Move draft.txt to Documents."),
            Some(FileOp::Move { path: "draft.txt".into(), into: docs.clone(), replace: false })
        );
        assert_eq!(
            asked("In the Explorer window sc-files, copy the file budget.txt into the box folder"),
            Some(FileOp::Copy { path: r("budget.txt", "box").0, into: r("budget.txt", "box").1, replace: false })
        );
        assert_eq!(
            asked("move a.txt from Documents to C:\\work"),
            Some(FileOp::Move { path: docs.join("a.txt"), into: "C:\\work".into(), replace: false })
        );
        assert_eq!(asked("delete old.txt"), Some(FileOp::Recycle { path: "old.txt".into(), permanent: false }));
        assert_eq!(asked("put 'notes' in the Recycle Bin"), Some(FileOp::Recycle { path: "notes".into(), permanent: false }));
        assert_eq!(asked("make a new folder called May"), Some(FileOp::NewFolder { path: "May".into() }));
        assert_eq!(
            asked("create a folder named Trips in Pictures").map(|o| o.paths()[0].ends_with("Pictures\\Trips")),
            Some(true)
        );
        // Audit row 20 (r26b): patterns, whole folders, replacing and deleting for good, when the person says so.
        let down = folder("Downloads").unwrap();
        assert_eq!(asked("move all .png files in Downloads to Pictures").map(|o| o.paths()[0].clone()), Some(down.join("*.png")));
        assert_eq!(asked("delete *.tmp"), Some(FileOp::Recycle { path: "*.tmp".into(), permanent: false }));
        assert_eq!(asked("permanently delete old.txt"), Some(FileOp::Recycle { path: "old.txt".into(), permanent: true }));
        assert_eq!(asked("delete old.txt for good"), Some(FileOp::Recycle { path: "old.txt".into(), permanent: true }));
        // FUNC-006: positions come from the text itself, whatever its letters do in lower case.
        assert_eq!(asked("delete İİ.txt permanently"), Some(FileOp::Recycle { path: "İİ.txt".into(), permanent: true }));
        assert_eq!(
            asked("delete all .PNG files in C:\\İzmir"),
            Some(FileOp::Recycle { path: PathBuf::from("C:\\İzmir").join("*.png"), permanent: false })
        );
        assert_eq!(
            asked("copy the folder Trips to D:\\Backup"),
            Some(FileOp::Copy { path: "Trips".into(), into: "D:\\Backup".into(), replace: false })
        );
        assert_eq!(
            asked("copy a.txt to Documents and replace it"),
            Some(FileOp::Copy { path: "a.txt".into(), into: docs.clone(), replace: true })
        );
        assert_eq!(
            asked("move a.txt to Documents, overwrite the old one"),
            Some(FileOp::Move { path: "a.txt".into(), into: docs.clone(), replace: true })
        );
        // r38a: a folder said by name is in the folder the order names; a path with a space; "put" and "a copy of".
        let work = std::env::temp_dir().join(format!("sc r38a {}", std::process::id()));
        std::fs::create_dir_all(&work).unwrap();
        let w = work.display();
        let (path, into) = (work.join("draft.txt"), work.join("notes"));
        let moved = Some(FileOp::Move { path: path.clone(), into: into.clone(), replace: false });
        for m in ["move draft.txt into the notes folder in", "put draft.txt in the notes folder in", "move draft.txt to notes in"]
        {
            assert_eq!(asked(&format!("{m} {w}")), moved, "{m}");
        }
        let copied = Some(FileOp::Copy { path: path.clone(), into: into.clone(), replace: false });
        for c in ["copy draft.txt into the notes folder in", "make a copy of draft.txt in the notes folder in"] {
            assert_eq!(asked(&format!("{c} {w}")), copied, "{c}");
        }
        let made = Some(FileOp::NewFolder { path: work.join("May bills") });
        assert_eq!(asked(&format!("make me a new folder called May bills in {w}")), made);
        assert_eq!(
            asked("make a folder called May on my desktop"),
            Some(FileOp::NewFolder { path: folder("desktop").unwrap().join("May") })
        );
        std::fs::remove_dir_all(&work).unwrap();
        // r39g: a site's name is no file to put in a folder of bookmarks.
        for no in [
            "put example.com in the bookmarks folder",
            "put a.txt in the search box",
            "put 'hello' in the body",
            "make a copy of this page",
        ] {
            assert_eq!(asked(no), None, "{no}");
        }
        // Not file actions: no ending, a row, a rename (effects has it).
        for no in ["delete the last row", "move the slider to 5", "rename a.txt to b.txt", "copy this text"] {
            assert_eq!(asked(no), None, "{no}");
        }
    }
}
