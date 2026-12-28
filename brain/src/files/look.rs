//! r38a: a question about files answered by fixed code, no AI: how many, the newest, oldest, biggest or smallest, find
//! one by name, read its lines. Only when every word is understood; anything else goes on to the AI.
//! Read only, and a folder the person set to Never is not looked into.

use super::{Found, ago, file, find, home_folders, plain_name};
use sc_core::rules::{Access, access};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant, SystemTime};

/// The longest a look into folders takes before the AI's own finder has it.
pub(crate) const SLOW: Duration = Duration::from_secs(5);

/// What of the files is asked.
#[derive(Debug, Clone, PartialEq)]
pub enum Ask {
    Count,
    /// Their names, newest first.
    List,
    Newest,
    Oldest,
    Biggest,
    Smallest,
    /// Files whose name holds all these words.
    Named(String),
    Read(PathBuf, Lines),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Lines {
    All,
    /// From 1.
    At(usize),
    First(usize),
    Last(usize),
}

/// The kind of file as the person says it, and its endings; no ending is any file.
#[derive(Debug, Clone, PartialEq)]
pub struct Sort {
    one: String,
    ends: Vec<String>,
    folder: bool,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Look {
    pub ask: Ask,
    pub sort: Sort,
    /// None: the usual folders.
    pub dir: Option<PathBuf>,
    /// The folders inside too.
    pub inside: bool,
}

const SORTS: [(&str, &[&str], &[&str]); 9] = [
    ("text file", &["text", "txt"], &["txt"]),
    ("PDF file", &["pdf", "pdfs"], &["pdf"]),
    (
        "picture",
        &["picture", "pictures", "photo", "photos", "image", "images"],
        &["png", "jpg", "jpeg", "gif", "webp", "bmp", "heic", "tif", "tiff"],
    ),
    ("video", &["video", "videos", "movie", "movies"], &["mp4", "mkv", "mov", "avi", "webm", "wmv"]),
    ("music file", &["music", "song", "songs", "audio"], &["mp3", "wav", "flac", "m4a", "ogg", "wma", "aac"]),
    ("Word file", &["word", "docx"], &["doc", "docx"]),
    ("Excel file", &["excel", "spreadsheet", "spreadsheets", "xlsx"], &["xls", "xlsx"]),
    ("PowerPoint file", &["powerpoint", "pptx"], &["ppt", "pptx"]),
    ("zip file", &["zip", "zips"], &["zip"]),
];
const ORDINALS: [&str; 10] = ["first", "second", "third", "fourth", "fifth", "sixth", "seventh", "eighth", "ninth", "tenth"];
const NUMBERS: [&str; 10] = ["one", "two", "three", "four", "five", "six", "seven", "eight", "nine", "ten"];
/// Words that change nothing in a question.
const FILLERS: [&str; 24] = [
    "the", "a", "my", "is", "are", "there", "do", "does", "i", "have", "got", "in", "what", "whats", "what's", "which", "me",
    "tell", "please", "now", "right", "it", "has", "that",
];

/// Files or folders, all kinds or one: "text files", "photos", ".log files". None: not a kind we know.
pub(super) fn sort_of(w: &[&str]) -> Option<Sort> {
    let any = |one: &str, folder| Some(Sort { one: one.into(), ends: vec![], folder });
    let w = match w {
        [k, "file" | "files" | "document" | "documents"] => k,
        ["file" | "files"] => return any("file", false),
        ["folder" | "folders"] => return any("folder", true),
        // "word" and "text" alone are no files.
        [k] if !["word", "text", "excel", "music", "audio"].contains(k) => k,
        _ => return None,
    };
    if let Some(e) = w.strip_prefix('.').filter(|e| (1..=8).contains(&e.len()) && e.chars().all(char::is_alphanumeric)) {
        return Some(Sort { one: format!(".{e} file"), ends: vec![e.into()], folder: false });
    }
    let (one, _, ends) = SORTS.iter().find(|s| s.1.contains(w))?;
    Some(Sort { one: (*one).into(), ends: ends.iter().map(|e| e.to_string()).collect(), folder: false })
}

fn number(w: &str) -> Option<usize> {
    w.parse().ok().or_else(|| NUMBERS.iter().position(|n| *n == w).map(|i| i + 1)).filter(|n| (1..=1000).contains(n))
}

/// The full path that starts in `r` with a drive ("D:\my work"), where it starts and ends: the longest run of words
/// that is there on disk; else up to the first space. Quotes hold a path too.
pub(super) fn path_in(r: &str) -> Option<(usize, usize, PathBuf)> {
    let b = r.as_bytes();
    let at = (0..b.len().saturating_sub(2)).find(|&i| {
        b[i].is_ascii_alphabetic()
            && b[i + 1] == b':'
            && matches!(b[i + 2], b'\\' | b'/')
            && (i == 0 || !b[i - 1].is_ascii_alphanumeric())
    })?;
    if at > 0 && matches!(b[at - 1], b'"' | b'\'') {
        let end = at + r[at..].find(b[at - 1] as char)?;
        return Some((at - 1, end + 1, PathBuf::from(&r[at..end])));
    }
    let bare = |s: &str| s.trim_end_matches([',', '.', '?', '!', ';', ':', ' ']).len();
    let mut ends: Vec<usize> = r[at..].match_indices(' ').map(|(i, _)| at + i).chain([r.len()]).collect();
    let short = at + bare(&r[at..ends[0]]);
    ends.reverse();
    let there = ends.into_iter().map(|e| at + bare(&r[at..e])).find(|&e| Path::new(&r[at..e]).exists());
    let end = there.unwrap_or(short);
    Some((at, end, PathBuf::from(&r[at..end])))
}

/// The folder the question names, and the words without it.
pub(super) fn in_folder(r: &str) -> Option<(String, PathBuf)> {
    let cut = |start: usize, end: usize| {
        let mut lead = r[..start].trim_end();
        for w in [" folder", " the", " my", " in", " inside", " of", " from", " on", " under"] {
            lead = lead.strip_suffix(w).unwrap_or(lead);
        }
        format!("{lead} {}", r[end..].trim_start_matches(['?', '.']))
    };
    if let Some((start, end, p)) = path_in(r) {
        return Some((cut(start, end), p));
    }
    let low = r.to_ascii_lowercase();
    let usual = ["downloads", "desktop", "documents", "pictures", "videos", "music"];
    usual.iter().find_map(|f| {
        ["in", "from", "on", "inside"].iter().find_map(|i| {
            ["", "my ", "the "].iter().find_map(|m| {
                let said = format!(" {i} {m}{f}");
                let at = low.find(&said)?;
                let mut end = at + said.len();
                end += if low[end..].starts_with(" folder") { 7 } else { 0 };
                let whole = !low[end..].starts_with(|c: char| c.is_alphanumeric());
                whole.then(|| Some((format!("{} {}", &r[..at], &r[end..]), super::folder(f)?))).flatten()
            })
        })
    })
}

/// "the second line", "line 2", "the first 3 lines", "the last line", and the words after it.
fn lines_of<'a>(w: &'a [&'a str]) -> Option<(Lines, &'a [&'a str])> {
    let nth = |x: &str| ORDINALS.iter().position(|o| *o == x).map(|i| i + 1);
    Some(match w {
        ["first", "line", rest @ ..] => (Lines::At(1), rest),
        ["last", "line", rest @ ..] => (Lines::Last(1), rest),
        ["line", n, rest @ ..] => (Lines::At(number(n)?), rest),
        ["first", n, "lines", rest @ ..] => (Lines::First(number(n)?), rest),
        ["last", n, "lines", rest @ ..] => (Lines::Last(number(n)?), rest),
        [n, "line", rest @ ..] => {
            let digits = n.trim_end_matches(|c: char| c.is_ascii_alphabetic());
            (Lines::At(nth(n).or_else(|| digits.parse().ok()).filter(|n| *n > 0)?), rest)
        }
        _ => return None,
    })
}

/// The question about files these words are. None: not one, or a word in it is not understood.
pub fn looked(request: &str) -> Option<Look> {
    let r = crate::effects::bare(request);
    let r = r.trim().trim_end_matches(['?', '.', '!']).trim();
    // A file by its whole path stays the file ("line 2 of D:\a.txt").
    let whole = path_in(r).filter(|(.., p)| p.extension().is_some() && !p.is_dir());
    let (rest, dir) = match (&whole, in_folder(r)) {
        (Some((start, end, _)), _) => (format!("{} {}", &r[..*start], &r[*end..]), None),
        (None, Some((rest, d))) => (rest, Some(d)),
        (None, None) => (r.to_string(), None),
    };
    // Whether the folders inside count.
    let mut rest = rest.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut inside = false;
    for (words, deep) in [
        ("only that folder", false),
        ("only this folder", false),
        ("just that folder", false),
        ("not the ones inside", false),
        ("not the folders inside", false),
        ("not in subfolders", false),
        ("without subfolders", false),
        ("including subfolders", true),
        ("with subfolders", true),
        ("and its subfolders", true),
        ("and the folders inside", true),
        ("and the folders inside it", true),
    ] {
        if let Some(at) = sc_core::text::find(&rest, words) {
            rest = format!("{} {}", &rest[..at.start], &rest[at.end..]);
            inside |= deep;
        }
    }
    let rest = rest.trim().trim_end_matches([',', '?', '.', ' ']).trim();
    let low = rest.to_ascii_lowercase();
    let w: Vec<&str> = low.split([' ', ',']).filter(|x| !x.is_empty()).collect();
    let plain: Vec<&str> = w.iter().copied().filter(|x| !FILLERS.contains(x)).collect();
    let look = |ask, sort| Some(Look { ask, sort, dir: dir.clone(), inside });
    let files = || sort_of(&["file"]);

    // Read: "read me the second line of budget.txt", "what does line 3 of notes.txt say".
    let verb = ["read", "show", "say", "give"].iter().any(|v| plain.first() == Some(v));
    let words = if verb { &plain[1..] } else { &plain[..] };
    let words = words.strip_prefix(&["out"]).unwrap_or(words);
    let words = words.strip_suffix(&["say"]).unwrap_or(words);
    let lines = lines_of(words);
    if lines.is_some() || (verb && plain[0] == "read") {
        let (lines, left) = lines.unwrap_or((Lines::All, words));
        let path = match &whole {
            Some((.., p)) if left.is_empty() || *left == ["of"] || *left == ["file"] => p.clone(),
            Some(_) => return None,
            // The name with its own capitals and spaces: what follows "of", else the verb.
            None => {
                let name = match (lines, low.rfind(" of ")) {
                    (Lines::All, _) => sc_core::text::after(rest, "read ")?,
                    (_, Some(at)) => &rest[at + 4..],
                    _ => return None,
                };
                let name = sc_core::text::after(name, "me ").unwrap_or(name);
                let name = name.strip_suffix(" say").unwrap_or(name);
                let named = file(name).filter(|p| !p.to_string_lossy().contains(['\\', '/']))?;
                // A sentence that only ends in a name ("read it and compare with a.txt") is the AI's, two files too.
                let words = named.to_string_lossy().into_owned();
                let mut words = words.split(' ').rev();
                let two = words.clone().skip(1).any(|x| x.contains('.') && file(x).is_some());
                (words.by_ref().count() <= 4 && !two).then_some(named)?
            }
        };
        return look(Ask::Read(path, lines), files()?);
    }
    if whole.is_some() {
        return None;
    }
    // Find by name: "find the file budget", "where is budget.txt", "find files with tax in the name".
    for lead in ["find ", "where is ", "where's ", "wheres ", "locate ", "look for ", "search for "] {
        let Some(name) = sc_core::text::after(rest, lead) else { continue };
        let name = ["me ", "a ", "the ", "my ", "all "].iter().fold(name, |n, w| sc_core::text::after(n, w).unwrap_or(n));
        let nl = name.to_ascii_lowercase();
        let nl = nl.strip_suffix(" in the name").or_else(|| nl.strip_suffix(" in its name")).unwrap_or(&nl);
        let said = [
            "file called ",
            "files called ",
            "file named ",
            "files named ",
            "document called ",
            "document named ",
            "files with ",
            "file with ",
            "file ",
        ]
        .iter()
        .find_map(|l| nl.strip_prefix(l))
        .or_else(|| nl.strip_suffix(" file"))
        // A bare name only with an ending we can take for a file's; "find google.com" is a site.
        .or_else(|| {
            let end = nl.rsplit_once('.').map(|(_, e)| e)?;
            let known = SORTS.iter().any(|s| s.2.contains(&end)) || ["log", "csv", "md", "json", "exe", "rtf"].contains(&end);
            known.then_some(nl)
        })?;
        let said = plain_name(said)?;
        // "the file I got from Rina" is no name.
        // r39g: nor is the File menu, File Explorer or "the file budget then delete it".
        #[rustfmt::skip]
        const NOT: [&str; 25] = [
            "i", "from", "that", "about", "and", "with", "to", "or", "then", "it", "in", "on", "at", "for", "by", "menu", "tab",
            "button", "explorer", "manager", "settings", "sharing", "system", "icon", "cabinet",
        ];
        let vague = said.split(' ').any(|x| NOT.contains(&x));
        return if vague || said.split(' ').count() > 5 { None } else { look(Ask::Named(said), files()?) };
    }
    // The rest needs its folder named.
    dir.as_ref()?;
    // "which file is the biggest": the same words as "the biggest file".
    let turned: Vec<&str> = match plain.as_slice() {
        [kind @ .., sup @ ("newest" | "latest" | "oldest" | "biggest" | "largest" | "smallest")] if !kind.is_empty() => {
            [&[*sup], kind].concat()
        }
        _ => plain,
    };
    let plain = turned;
    let asks = ["what ", "which "].iter().any(|q| low.starts_with(q));
    match plain.as_slice() {
        ["how", "many", kind @ ..] | ["count", kind @ ..] => look(Ask::Count, sort_of(kind)?),
        // r39g: "the newest files" are several: the list has the newest first.
        ["newest" | "latest", .., "files"] | ["most", "recent", .., "files"] => {
            let kind = &plain[if plain[0] == "most" { 2 } else { 1 }..];
            look(Ask::List, sort_of(kind)?)
        }
        ["newest" | "latest", kind @ ..] | ["most", "recent", kind @ ..] => look(Ask::Newest, sort_of(kind)?),
        ["oldest", kind @ ..] => look(Ask::Oldest, sort_of(kind)?),
        ["biggest" | "largest", kind @ ..] => look(Ask::Biggest, sort_of(kind)?).filter(|l| !l.sort.folder),
        ["smallest", kind @ ..] => look(Ask::Smallest, sort_of(kind)?).filter(|l| !l.sort.folder),
        ["any", kind @ ..] => look(Ask::Count, sort_of(kind)?),
        ["list" | "show", "all", kind @ ..] | ["list" | "show", kind @ ..] => look(Ask::List, sort_of(kind)?),
        kind if asks => look(Ask::List, sort_of(kind)?),
        _ => None,
    }
}

/// "12 KB", "3.4 MB".
fn size(b: u64) -> String {
    match b {
        0..1024 => format!("{b} bytes"),
        1024..1_048_576 => format!("{} KB", b.div_ceil(1024)),
        1_048_576..1_073_741_824 => format!("{:.1} MB", b as f64 / 1_048_576.0),
        _ => format!("{:.1} GB", b as f64 / 1_073_741_824.0),
    }
}

pub(super) fn name_of(p: &Path) -> String {
    p.file_name().map_or_else(|| p.display().to_string(), |n| n.to_string_lossy().into_owned())
}

pub(crate) const NEVER: &str = "You set this folder to Never in Settings, Privacy, so I did not look in it.";

/// Closed by the person's folder rules, as it is written and as it really is (a link, "..").
pub(crate) fn closed(p: &Path, folders: &[(String, Access)]) -> bool {
    let never = |p: &Path| matches!(access(p, folders), Some((_, Access::Never)));
    never(p) || std::fs::canonicalize(p).is_ok_and(|r| never(Path::new(r.to_string_lossy().trim_start_matches(r"\\?\"))))
}

/// What is in `dir`, hidden things left out; with `inside`, in its folders too. Links are not followed.
/// `None`: more than this counts, it takes too long (a slow or sleeping drive) or a folder does not open, so a
/// number would be wrong (r39g).
pub(super) fn entries(dir: &Path, folders: &[(String, Access)], inside: bool, most: Duration) -> Option<Vec<(Found, bool)>> {
    // shortcut: at most this many, so a whole drive cannot hang an answer; then the AI's finder has it.
    const MOST: usize = 100_000;
    let until = Instant::now() + most;
    let (mut out, mut dirs) = (vec![], vec![dir.to_path_buf()]);
    while let Some(d) = dirs.pop() {
        if closed(&d, folders) {
            continue;
        }
        for e in std::fs::read_dir(&d).ok()?.flatten() {
            let Ok(md) = e.metadata() else { continue };
            #[cfg(windows)]
            let hidden = std::os::windows::fs::MetadataExt::file_attributes(&md) & 2 != 0;
            #[cfg(not(windows))]
            let hidden = false;
            if hidden || e.file_name().to_string_lossy().starts_with('.') || md.file_type().is_symlink() {
                continue;
            }
            if md.is_dir() && inside {
                dirs.push(e.path());
            }
            out.push((
                Found { path: e.path(), bytes: md.len(), modified: md.modified().unwrap_or(SystemTime::UNIX_EPOCH) },
                md.is_dir(),
            ));
            if out.len() > MOST || Instant::now() > until {
                return None;
            }
        }
    }
    Some(out)
}

/// The answer, or None: too much to look through here. Reading a file's lines is `read_lines`.
pub fn answer(l: &Look, folders: &[(String, Access)], now: SystemTime) -> Option<String> {
    if let Some(d) = &l.dir {
        if closed(d, folders) {
            return Some(NEVER.into());
        }
        if !d.is_dir() {
            return Some(format!("There is no folder {}.", d.display()));
        }
    }
    if let Ask::Named(words) = &l.ask {
        let found: Vec<Found> = match &l.dir {
            // A named folder is searched with the folders in it.
            Some(d) => {
                let words: Vec<String> = words.split_whitespace().map(str::to_lowercase).collect();
                let fits = |f: &Found| words.iter().all(|w| name_of(&f.path).to_lowercase().contains(w));
                entries(d, folders, true, SLOW)?.into_iter().filter(|(f, dir)| !dir && fits(f)).map(|(f, _)| f).collect()
            }
            None => {
                let mut roots = home_folders();
                roots.extend(folders.iter().filter(|(f, _)| f.contains('\\')).map(|(f, _)| PathBuf::from(f)));
                find(&roots, folders, words, "", None, now, 200)
            }
        };
        let place = |f: &Found| format!("{} is in {}", name_of(&f.path), f.path.parent().unwrap_or(&f.path).display());
        let whole: Vec<&Found> = found.iter().filter(|f| name_of(&f.path).eq_ignore_ascii_case(words)).collect();
        let found = if whole.is_empty() { found.iter().collect() } else { whole };
        return Some(match found.as_slice() {
            [] => match &l.dir {
                Some(d) => format!("I found no file with \"{words}\" in its name in {}.", d.display()),
                None => format!(
                    "I found no file with \"{words}\" in its name in Downloads, Desktop, Documents, Pictures, Videos or Music."
                ),
            },
            [one] => format!("{}.", place(one)),
            many => {
                let more = if many.len() > 5 { format!("; and {} more", many.len() - 5) } else { String::new() };
                let shown = many.iter().take(5).map(|f| place(f)).collect::<Vec<_>>().join("; ");
                format!("I found {}{}: {shown}{more}.", many.len(), if many.len() == 200 { " or more" } else { "" })
            }
        });
    }
    let d = l.dir.as_ref()?;
    let ends = |f: &Found| {
        let end = f.path.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
        l.sort.ends.is_empty() || l.sort.ends.contains(&end)
    };
    let fits: Vec<Found> = entries(d, folders, l.inside, SLOW)?
        .into_iter()
        .filter(|(f, dir)| *dir == l.sort.folder && (l.sort.folder || ends(f)))
        .map(|(f, _)| f)
        .collect();
    let (one, at) = (&l.sort.one, name_of(d));
    let at = if l.inside { format!("{at} and the folders inside it") } else { at };
    let how = match &l.ask {
        Ask::Count => {
            return Some(match fits.len() {
                0 => format!("There are no {one}s in {at}."),
                1 => format!("There is 1 {one} in {at}."),
                n => format!("There are {n} {one}s in {at}."),
            });
        }
        Ask::List => {
            let mut fits = fits;
            fits.sort_by_key(|f| std::cmp::Reverse(f.modified));
            let names: Vec<String> = fits.iter().take(10).map(|f| name_of(&f.path)).collect();
            let more = if fits.len() > 10 { format!(" and {} more", fits.len() - 10) } else { String::new() };
            return Some(match fits.len() {
                0 => format!("There are no {one}s in {at}."),
                1 => format!("There is 1 {one} in {at}: {}.", names[0]),
                n => format!("There are {n} {one}s in {at}, newest first: {}{more}.", names.join(", ")),
            });
        }
        Ask::Newest => ("newest", fits.iter().max_by_key(|f| f.modified)),
        Ask::Oldest => ("oldest", fits.iter().min_by_key(|f| f.modified)),
        Ask::Biggest => ("biggest", fits.iter().max_by_key(|f| f.bytes)),
        Ask::Smallest => ("smallest", fits.iter().min_by_key(|f| f.bytes)),
        Ask::Named(_) | Ask::Read(..) => return None,
    };
    Some(match how {
        (_, None) => format!("There are no {one}s in {at}."),
        (w @ ("newest" | "oldest"), Some(f)) => {
            format!("The {w} {one} in {at} is {}, changed {}.", name_of(&f.path), ago(f.modified, now))
        }
        (w, Some(f)) => format!("The {w} {one} in {at} is {}, {}.", name_of(&f.path), size(f.bytes)),
    })
}

/// The file a question means: in its folder, or the only one of that name in the usual folders. Err: what to say.
pub fn the_file(path: &Path, dir: Option<&Path>, folders: &[(String, Access)]) -> Result<PathBuf, String> {
    let full = dir.map_or(path.to_path_buf(), |d| d.join(path));
    if full.is_absolute() {
        return match (closed(&full, folders), full.is_file()) {
            (true, _) => Err(NEVER.into()),
            (_, true) => Ok(full),
            _ => Err(format!("There is no file {}.", full.display())),
        };
    }
    let name = name_of(path);
    let mut all = find(&home_folders(), folders, &name, "", None, SystemTime::now(), 50);
    all.retain(|f| name_of(&f.path).eq_ignore_ascii_case(&name));
    match all.as_slice() {
        [one] => Ok(one.path.clone()),
        [] => Err(format!("I found no file {name} in your usual folders. Which folder is it in?")),
        many => {
            let places: Vec<String> =
                many.iter().take(4).map(|f| f.path.parent().unwrap_or(&f.path).display().to_string()).collect();
            Err(format!("There are {} files called {name}. Which one: in {}?", many.len(), places.join(" or in ")))
        }
    }
}

/// The lines asked for, as an answer. None: the whole of a long file, which the AI reads.
pub fn read_lines(name: &str, text: &str, lines: Lines) -> Option<String> {
    let all: Vec<&str> = text.lines().collect();
    let have = match all.len() {
        0 => return Some(format!("{name} is empty.")),
        1 => format!("{name} has only 1 line"),
        n => format!("{name} has only {n} lines"),
    };
    let several = |which: &str, l: &[&str]| Some(format!("The {which} {} lines of {name}:\n{}", l.len(), l.join("\n")));
    match lines {
        Lines::At(n) => Some(match all.get(n - 1) {
            Some(l) if l.trim().is_empty() => format!("Line {n} of {name} is empty."),
            Some(l) => format!("Line {n} of {name}: {l}"),
            None => format!("{have}, so there is no line {n}."),
        }),
        Lines::Last(1) => Some(format!("The last line of {name}: {}", all[all.len() - 1])),
        Lines::First(n) | Lines::Last(n) if n >= all.len() => Some(format!("All of {name}:\n{}", all.join("\n"))),
        Lines::First(n) => several("first", &all[..n]),
        Lines::Last(n) => several("last", &all[all.len() - n..]),
        Lines::All => (text.chars().count() <= 1500).then(|| format!("{name} says:\n{}", all.join("\n"))),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// A folder with a space in its name: 3 text files, a picture and a folder with one more text file.
    fn stage(name: &str) -> (Dir, PathBuf) {
        let root = std::env::temp_dir().join(format!("sc-look-{name}-{}", std::process::id()));
        let d = root.join("my work");
        std::fs::create_dir_all(d.join("old")).unwrap();
        for (i, (f, text)) in [
            ("a.txt", "one\ntwo\n\nfour\n"),
            ("Budget 2026.txt", "rent 500"),
            ("tiny.TXT", "x"),
            ("hill.png", "xxxxxxxxxxxxxxxxxxxxxxxx"),
            ("old/taxes.txt", "paid"),
        ]
        .into_iter()
        .enumerate()
        {
            std::fs::write(d.join(f), text).unwrap();
            let at = SystemTime::now() - Duration::from_secs(86_400 * (3 + i as u64));
            std::fs::File::options().write(true).open(d.join(f)).unwrap().set_modified(at).unwrap();
        }
        (Dir(root), d)
    }

    fn said(words: &str, folders: &[(String, Access)]) -> Option<String> {
        answer(&looked(words)?, folders, SystemTime::now())
    }

    #[test]
    fn plain_questions_about_a_folder_are_answered() {
        let (_d, d) = stage("plain");
        let d = d.display();
        for (ask, want) in [
            (
                format!("how many text files are in {d}? only that folder, not the ones inside"),
                "There are 3 text files in my work.",
            ),
            (format!("How many files are there in the folder {d}"), "There are 4 files in my work."),
            (format!("how many text files are in {d} and the folders inside"), "There are 4 text files in my work and the"),
            (format!("how many folders do i have in {d}?"), "There is 1 folder in my work."),
            (format!("count the pdfs in \"{d}\""), "There are no PDF files in my work."),
            (format!("whats the newest file in {d}"), "The newest file in my work is a.txt, changed 3 days ago."),
            (format!("what is the oldest text file in {d}?"), "The oldest text file in my work is tiny.TXT"),
            (format!("which is the biggest file in {d}"), "The biggest file in my work is hill.png, 24 bytes."),
            (format!("find files with tax in the name in {d}"), "taxes.txt is in "),
            (format!("where is budget 2026.txt in {d}"), "Budget 2026.txt is in "),
            (format!("which file is the newest in {d}?"), "The newest file in my work is a.txt"),
            (format!("are there any pdfs in {d}"), "There are no PDF files in my work."),
            (
                format!("what files are in {d}"),
                "There are 4 files in my work, newest first: a.txt, Budget 2026.txt, tiny.TXT, hill.png.",
            ),
            (format!("list the folders in {d}"), "There is 1 folder in my work: old."),
            (format!("how many pictures do i have in {d}"), "There is 1 picture in my work."),
            (format!("find the file nothere in {d}"), "I found no file with \"nothere\" in its name"),
        ] {
            let got = said(&ask, &[]);
            assert!(got.as_deref().is_some_and(|g| g.starts_with(want)), "{ask}: {got:?}");
        }
        assert_eq!(said(r"how many files are in C:\no-such-place", &[]).unwrap(), r"There is no folder C:\no-such-place.");
    }

    #[test]
    fn lines_of_a_file_are_read_as_they_are() {
        let (_d, d) = stage("lines");
        let read = |ask: String| {
            let l = looked(&ask)?;
            let Ask::Read(p, n) = &l.ask else { return None };
            let f = match the_file(p, l.dir.as_deref(), &[]) {
                Ok(f) => f,
                Err(e) => return Some(e),
            };
            read_lines(&name_of(&f), &std::fs::read_to_string(&f).unwrap(), *n)
        };
        let d = d.display();
        for (ask, want) in [
            (format!("read me the second line of a.txt in {d}"), "Line 2 of a.txt: two"),
            (format!("what is line 4 of {d}\\a.txt?"), "Line 4 of a.txt: four"),
            (format!("read line 3 of a.txt in {d}"), "Line 3 of a.txt is empty."),
            (format!("read the 9th line of a.txt in {d}"), "a.txt has only 4 lines, so there is no line 9."),
            (format!("show me the first two lines of a.txt in {d}"), "The first 2 lines of a.txt:\none\ntwo"),
            (format!("read the last line of a.txt in {d}"), "The last line of a.txt: four"),
            (format!("read Budget 2026.txt in {d}"), "Budget 2026.txt says:\nrent 500"),
            (format!("what does the second line of a.txt in {d} say?"), "Line 2 of a.txt: two"),
            (format!("read the first line of gone.txt in {d}"), "There is no file "),
        ] {
            let got = read(ask.clone());
            assert!(got.as_deref().is_some_and(|g| g.starts_with(want)), "{ask}: {got:?}");
        }
    }

    #[test]
    fn a_never_folder_stays_closed() {
        let (_d, d) = stage("never");
        let rules = sc_core::rules::folder_rules(&[], &[], &[d.to_string_lossy().into()]);
        let at = d.display();
        assert_eq!(said(&format!("how many files are in {at}"), &rules).unwrap(), NEVER);
        assert_eq!(said(&format!("how many files are in {at}\\old\\.."), &rules).unwrap(), NEVER);
        assert_eq!(the_file(Path::new("a.txt"), Some(&d), &rules).unwrap_err(), NEVER);
        // Seen from the folder above, what is in it does not count either.
        let up = d.parent().unwrap().display();
        assert_eq!(
            said(&format!("how many text files are in {up} and the folders inside"), &rules).unwrap(),
            "There are no text files in ".to_string() + &name_of(d.parent().unwrap()) + " and the folders inside it."
        );
    }

    /// Letters whose small form is longer or shorter never cut a text in the middle of one.
    #[test]
    fn odd_letters_never_panic() {
        for odd in ["\u{130}\u{130}\u{130}", "\u{212a}\u{212a}", "\u{1f600}", "\u{df}\u{1e9e}"] {
            for w in [
                "read line 2 of # of #.txt",
                "find the file #",
                "how many # files are in C:\\#",
                "# read # in downloads #",
                "C:\\#",
            ] {
                _ = looked(&w.replace('#', odd));
            }
        }
    }

    /// r39g: a folder that cannot be read, or not in time, is no empty one.
    #[test]
    fn a_folder_that_does_not_open_has_no_number() {
        let gone = std::env::temp_dir().join("sc-look-not-there");
        assert_eq!(entries(&gone, &[], false, SLOW), None);
        let (_d, d) = stage("slow");
        assert_eq!(entries(&d, &[], true, Duration::ZERO), None, "too slow");
    }

    /// r39g: "the newest files" are several.
    #[test]
    fn the_newest_files_are_a_list() {
        let (_d, d) = stage("several");
        let got = said(&format!("what are the newest files in {}", d.display()), &[]).unwrap();
        assert!(got.contains("newest first: a.txt, Budget 2026.txt"), "{got}");
    }

    #[test]
    fn other_words_go_to_the_ai() {
        for no in [
            "how many items are on the bill",
            "how many files did I delete",
            "whats the newest file",
            "find google.com",
            "find the file I got from Rina",
            "where is the save button",
            "find me a flight in december",
            "read this page",
            "read me the second line of the poem",
            "what is the first line",
            "whats the latest news",
            "read it and compare it with the numbers in a.txt",
            "show me the biggest city in Japan",
            r"delete the newest file in C:\Windows",
            r"how many of the files in C:\Windows are pictures of cats",
            r"open C:\Windows",
            // r39g: menus and settings called "file", another order behind a name, two files.
            "find the file menu",
            "where is the file menu",
            "find file explorer",
            "where is the file tab in word",
            "search for file sharing settings",
            "look for a file cabinet on amazon",
            "find the file budget then delete it",
            "find the file budget in gmail",
            "read the first line of a.txt and b.txt",
            "how many files are in downloads and documents",
            "how many files did i get today in downloads",
            "count the files in downloads and delete them",
            "show the newest file in downloads",
            "find the newest song by adele in downloads",
        ] {
            assert_eq!(looked(no), None, "{no}");
        }
    }
}
