//! Plain Markdown notes as memory (plan, section 6). Reads only the chosen folders, writes only
//! inside the root, checks the revision before saving, and every fact carries its note and heading.

use rusqlite::{Connection, params};
use sha2::{Digest, Sha256};
use std::fs;
use std::io::Write;
use std::path::{Component, Path, PathBuf};
use std::sync::Mutex;

const INBOX: &str = "Space Command Inbox.md";
const MAX_NOTE: u64 = 2 * 1024 * 1024;

pub struct Fact {
    pub text: String,
    /// Relative to the root, with forward slashes.
    pub path: String,
    pub heading: String,
}

#[derive(Debug)]
pub enum SaveError {
    Outside,
    Conflict { current_rev: String },
    Io(std::io::Error),
}

impl std::fmt::Display for SaveError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            SaveError::Outside => write!(f, "That note is outside your memory folder."),
            SaveError::Conflict { .. } => write!(f, "That note changed since it was read. Nothing was saved."),
            SaveError::Io(e) => write!(f, "Could not use that note: {e}"),
        }
    }
}

impl From<std::io::Error> for SaveError {
    fn from(e: std::io::Error) -> Self {
        SaveError::Io(e)
    }
}

pub struct Memory {
    root: PathBuf,
    folders: Vec<String>,
    db: Mutex<Connection>,
}

/// Notes are written one at a time in this program.
static WRITES: Mutex<()> = Mutex::new(());
static TMP: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

#[cfg(test)]
thread_local! {
    /// Plays another program saving the note right before ours goes in.
    static EDIT_BEFORE_REPLACE: std::cell::RefCell<Option<(u8, String)>> = const { std::cell::RefCell::new(None) };
}

/// Writes a new file only where none is, so it can never replace another program's save.
fn put(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut f = fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    f.write_all(bytes).and_then(|_| f.sync_all()).inspect_err(|_| {
        drop(f);
        let _ = fs::remove_file(path);
    })
}

#[cfg(not(test))]
fn edited(_: &Path, _: u8) {}

#[cfg(test)]
fn edited(path: &Path, at: u8) {
    if let Some((when, text)) = EDIT_BEFORE_REPLACE.take() {
        if when == at {
            fs::write(path, text).unwrap();
        } else {
            EDIT_BEFORE_REPLACE.set(Some((when, text)));
        }
    }
}

fn rev(bytes: &[u8]) -> String {
    Sha256::digest(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

fn sql(e: rusqlite::Error) -> std::io::Error {
    std::io::Error::other(e)
}

/// Markdown split into (heading, body) sections. Headings inside code fences are ignored.
fn sections(text: &str) -> Vec<(String, String)> {
    let mut out = vec![(String::new(), String::new())];
    let mut fence = false;
    for line in text.lines() {
        if line.trim_start().starts_with("```") {
            fence = !fence;
        }
        let hashes = line.chars().take_while(|c| *c == '#').count();
        if !fence && (1..=6).contains(&hashes) && line[hashes..].starts_with(' ') {
            out.push((line[hashes..].trim().to_string(), String::new()));
        } else if let Some((_, body)) = out.last_mut() {
            body.push_str(line);
            body.push('\n');
        }
    }
    out.retain(|(h, b)| !h.is_empty() || !b.trim().is_empty());
    out
}

fn index(db: &Connection, rel: &str, text: &str) -> rusqlite::Result<()> {
    db.execute("DELETE FROM notes WHERE path = ?1", [rel])?;
    for (heading, body) in sections(text) {
        db.execute("INSERT INTO notes (path, heading, body) VALUES (?1, ?2, ?3)", params![rel, heading, body])?;
    }
    Ok(())
}

/// Every readable note under `dir`. Skips dot-folders, links and junctions, and big files.
/// A save cut off by a crash left the old note aside as `.<name>.<pid>-<n>.sc-old` (r31s bug 20): it goes back
/// where nothing took its place. This process's own saves are never cut off this way.
fn restore(dir: &Path) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    let mine = format!(".{}-", std::process::id());
    for e in entries.flatten() {
        let (p, name) = (e.path(), e.file_name().to_string_lossy().into_owned());
        if e.file_type().is_ok_and(|t| t.is_dir() && !t.is_symlink()) {
            restore(&p);
        } else if let Some((orig, _)) =
            name.strip_prefix('.').and_then(|n| n.strip_suffix(".sc-old")).and_then(|n| n.rsplit_once('.'))
            && !name.contains(&mine)
            && !dir.join(orig).exists()
        {
            let _ = fs::rename(&p, dir.join(orig));
        }
    }
}

fn walk(dir: &Path, root: &Path, out: &mut Vec<(String, String)>) {
    let Ok(entries) = fs::read_dir(dir) else { return };
    for e in entries.flatten() {
        let (Ok(ty), name) = (e.file_type(), e.file_name()) else { continue };
        if ty.is_symlink() || name.to_string_lossy().starts_with('.') {
            continue;
        }
        let path = e.path();
        if ty.is_dir() {
            walk(&path, root, out);
        } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("md"))
            && e.metadata().is_ok_and(|m| m.len() <= MAX_NOTE)
            && let (Ok(text), Ok(rel)) = (fs::read_to_string(&path), path.strip_prefix(root))
        {
            let rel = rel.components().map(|c| c.as_os_str().to_string_lossy()).collect::<Vec<_>>().join("/");
            out.push((rel, text));
        }
    }
}

impl Memory {
    /// `vault` None -> %LOCALAPPDATA%\SpaceCommand\memory. `folders` empty means the whole root.
    pub fn open(vault: Option<&Path>, folders: &[String]) -> std::io::Result<Memory> {
        let root = match vault {
            Some(v) => v.to_path_buf(),
            None => {
                let local = std::env::var_os("LOCALAPPDATA").ok_or_else(|| std::io::Error::other("LOCALAPPDATA is not set"))?;
                PathBuf::from(local).join("SpaceCommand").join("memory")
            }
        };
        fs::create_dir_all(&root)?;
        let db = Connection::open_in_memory().map_err(sql)?;
        db.execute_batch("CREATE VIRTUAL TABLE notes USING fts5(path UNINDEXED, heading, body)").map_err(sql)?;
        let folders = folders.iter().map(|f| f.trim_matches(['/', '\\']).replace('\\', "/")).collect();
        let m = Memory { root: root.canonicalize()?, folders, db: Mutex::new(db) };
        restore(&m.root);
        m.reindex()?;
        Ok(m)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    fn readable(&self, rel: &str) -> bool {
        rel == INBOX || self.folders.is_empty() || self.folders.iter().any(|f| rel.starts_with(&format!("{f}/")))
    }

    // shortcut: index rebuilt in memory at start; persist it with mtimes when vaults get large
    pub fn reindex(&self) -> std::io::Result<usize> {
        let mut notes = Vec::new();
        if self.folders.is_empty() {
            walk(&self.root, &self.root, &mut notes);
        } else {
            for f in &self.folders {
                if f.split('/').all(|p| !p.is_empty() && p != ".." && p != "." && !p.contains(':')) {
                    walk(&self.root.join(f), &self.root, &mut notes);
                }
            }
            if let Ok(text) = fs::read_to_string(self.root.join(INBOX)) {
                notes.push((INBOX.to_string(), text));
            }
        }
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        db.execute("DELETE FROM notes", []).map_err(sql)?;
        for (rel, text) in &notes {
            index(&db, rel, text).map_err(sql)?;
        }
        Ok(notes.len())
    }

    pub fn search(&self, query: &str, limit: usize) -> Vec<Fact> {
        // Each word is quoted, so nothing the person or a note says can be FTS syntax.
        let terms: Vec<String> =
            query.split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(|w| format!("\"{w}\"")).collect();
        if terms.is_empty() {
            return Vec::new();
        }
        let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
        let Ok(mut q) = db.prepare(
            "SELECT path, heading, snippet(notes, 2, '', '', '...', 40) FROM notes WHERE notes MATCH ?1 ORDER BY bm25(notes) LIMIT ?2",
        ) else {
            return Vec::new();
        };
        let rows = q.query_map(params![terms.join(" OR "), limit as i64], |r| {
            let text: String = r.get(2)?;
            Ok(Fact { path: r.get(0)?, heading: r.get(1)?, text: text.trim().chars().take(300).collect() })
        });
        rows.map(|r| r.flatten().collect()).unwrap_or_default()
    }

    /// The full path for `rel`, only if it is a note inside the root.
    fn resolve(&self, rel: &str) -> Result<PathBuf, SaveError> {
        let p = Path::new(rel);
        let plain = !rel.is_empty()
            && !rel.contains(':')
            && !rel.starts_with(['/', '\\'])
            && !p.is_absolute()
            && p.components().all(|c| matches!(c, Component::Normal(_)))
            && p.extension().is_some_and(|x| x.eq_ignore_ascii_case("md"));
        if !plain {
            return Err(SaveError::Outside);
        }
        let path = self.root.join(p);
        // The nearest folder that exists must really be inside the root, links followed.
        let mut dir = path.parent().ok_or(SaveError::Outside)?;
        while !dir.exists() {
            dir = dir.parent().ok_or(SaveError::Outside)?;
        }
        if !dir.canonicalize()?.starts_with(&self.root) || fs::symlink_metadata(&path).is_ok_and(|m| m.file_type().is_symlink()) {
            return Err(SaveError::Outside);
        }
        Ok(path)
    }

    pub fn read(&self, rel: &str) -> Result<(String, String), SaveError> {
        let bytes = fs::read(self.resolve(rel)?)?;
        let r = rev(&bytes);
        Ok((String::from_utf8_lossy(&bytes).into_owned(), r))
    }

    /// `rev` None means the note must not exist yet.
    pub fn save(&self, rel: &str, text: &str, rev_seen: Option<&str>) -> Result<String, SaveError> {
        let _one = WRITES.lock().unwrap_or_else(|e| e.into_inner());
        self.save_now(rel, text, rev_seen)
    }

    fn save_now(&self, rel: &str, text: &str, rev_seen: Option<&str>) -> Result<String, SaveError> {
        let path = self.resolve(rel)?;
        let current = || match fs::read(&path) {
            Ok(b) => Ok(Some(rev(&b))),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(None),
            Err(e) => Err(SaveError::from(e)),
        };
        let conflict = |c: Option<String>| SaveError::Conflict { current_rev: c.unwrap_or_default() };
        let now = current()?;
        if now.as_deref() != rev_seen {
            return Err(conflict(now));
        }
        let dir = path.parent().ok_or(SaveError::Outside)?;
        fs::create_dir_all(dir)?;
        if !dir.canonicalize()?.starts_with(&self.root) {
            return Err(SaveError::Outside);
        }
        // Review 8, bug 17: another program may save at any moment, and its edit always wins.
        // The old note is moved aside in one step and checked there; ours goes in only where nothing is.
        let mut old = None;
        if rev_seen.is_some() {
            let name = path.file_name().ok_or(SaveError::Outside)?.to_string_lossy();
            let n = TMP.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
            let aside = dir.join(format!(".{name}.{}-{n}.sc-old", std::process::id()));
            edited(&path, 0);
            match fs::rename(&path, &aside) {
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Err(conflict(None)),
                r => r?,
            }
            let was = fs::read(&aside)?;
            if Some(rev(&was).as_str()) != rev_seen {
                // Theirs goes back. If yet another version is there already, theirs stays beside it.
                if put(&path, &was).is_ok() {
                    let _ = fs::remove_file(&aside);
                }
                return Err(conflict(Some(rev(&was))));
            }
            old = Some((aside, was));
        }
        edited(&path, 1);
        if let Err(e) = put(&path, text.as_bytes()) {
            if let Some((aside, was)) = old {
                // Their newer note is in place, or ours failed and the old one goes back.
                if e.kind() == std::io::ErrorKind::AlreadyExists || put(&path, &was).is_ok() {
                    let _ = fs::remove_file(aside);
                }
            }
            return Err(match e.kind() {
                std::io::ErrorKind::AlreadyExists => conflict(current()?),
                _ => e.into(),
            });
        }
        if let Some((aside, _)) = old {
            let _ = fs::remove_file(aside);
        }
        let rel = rel.replace('\\', "/");
        if self.readable(&rel) {
            let db = self.db.lock().unwrap_or_else(|e| e.into_inner());
            index(&db, &rel, text).map_err(sql)?;
        }
        Ok(rev(text.as_bytes()))
    }

    /// The facts in the inbox note, oldest first.
    pub fn inbox(&self) -> Vec<String> {
        let text = self.read(INBOX).map(|(t, _)| t).unwrap_or_default();
        text.lines().filter_map(|l| l.strip_prefix("- ")).map(str::to_string).collect()
    }

    /// Removes the newest inbox line with exactly this fact. False when it is not there.
    pub fn forget(&self, fact: &str) -> Result<bool, SaveError> {
        let _one = WRITES.lock().unwrap_or_else(|e| e.into_inner());
        let (note, seen) = self.read(INBOX)?;
        let mut lines: Vec<&str> = note.lines().collect();
        let line = format!("- {fact}");
        let Some(i) = lines.iter().rposition(|l| *l == line) else { return Ok(false) };
        lines.remove(i);
        self.save_now(INBOX, &(lines.join("\n") + "\n"), Some(&seen))?;
        Ok(true)
    }

    /// Adds a line to the inbox note. The person decides what becomes real memory.
    pub fn remember(&self, text: &str) -> Result<Fact, SaveError> {
        let line = text.split_whitespace().collect::<Vec<_>>().join(" ");
        // Read and write under one lock, so two notes at once both land.
        let _one = WRITES.lock().unwrap_or_else(|e| e.into_inner());
        let (mut note, seen) = match self.read(INBOX) {
            Ok((t, r)) => (t, Some(r)),
            Err(SaveError::Io(e)) if e.kind() == std::io::ErrorKind::NotFound => ("# Inbox\n\n".to_string(), None),
            Err(e) => return Err(e),
        };
        if !note.is_empty() && !note.ends_with('\n') {
            note.push('\n');
        }
        note.push_str(&format!("- {line}\n"));
        self.save_now(INBOX, &note, seen.as_deref())?;
        Ok(Fact { text: line, path: INBOX.into(), heading: "Inbox".into() })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Dir(PathBuf);
    impl Drop for Dir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }
    fn vault(name: &str) -> Dir {
        let d = std::env::temp_dir().join(format!("sc-mem-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(d.join("Work")).unwrap();
        fs::create_dir_all(d.join("Home")).unwrap();
        fs::create_dir_all(d.join(".obsidian")).unwrap();
        fs::write(d.join("Work/Projects.md"), "# Projects\nintro\n## Space Command\nThe launch date is March fourth.\n").unwrap();
        fs::write(d.join("Home/Cat.md"), "# Cat\nThe cat is called Pixel.\n").unwrap();
        fs::write(d.join(".obsidian/hidden.md"), "secret launch notes\n").unwrap();
        Dir(d)
    }

    #[test]
    fn finds_facts_with_their_source() {
        let d = vault("find");
        let m = Memory::open(Some(&d.0), &[]).unwrap();
        let f = m.search("when is the launch date?", 5);
        assert!(f.iter().all(|x| !x.path.starts_with(".obsidian")), "dot-folders are not read");
        assert_eq!((f[0].path.as_str(), f[0].heading.as_str()), ("Work/Projects.md", "Space Command"));
        assert!(f[0].text.contains("March"));
        for q in ["\"a OR b*", "NEAR(", "", "* - ^"] {
            let _ = m.search(q, 5);
        }
    }

    #[test]
    fn folders_limit_what_is_read() {
        let d = vault("folders");
        let m = Memory::open(Some(&d.0), &["Work".into()]).unwrap();
        assert!(m.search("Pixel", 5).is_empty());
        assert_eq!(m.search("launch", 5).len(), 1);
    }

    #[test]
    fn saves_check_the_revision() {
        let d = vault("save");
        let m = Memory::open(Some(&d.0), &[]).unwrap();
        let (_, r) = m.read("Home/Cat.md").unwrap();
        assert!(matches!(m.save("Home/Cat.md", "x", None), Err(SaveError::Conflict { .. })));
        let r2 = m.save("Home/Cat.md", "# Cat\nThe cat is called Byte.\n", Some(&r)).unwrap();
        assert!(matches!(m.save("Home/Cat.md", "y", Some(&r)), Err(SaveError::Conflict { .. })), "stale rev");
        assert_eq!(m.read("Home/Cat.md").unwrap().1, r2);
        assert_eq!(m.search("Byte", 5)[0].path, "Home/Cat.md");
        assert!(m.save("New/Note.md", "hello", None).is_ok());
    }

    /// Review 8, bug 17: another program saves between our last check and the replace.
    #[test]
    fn an_outside_edit_during_a_save_is_never_lost() {
        let d = vault("race");
        let m = Memory::open(Some(&d.0), &[]).unwrap();
        let (_, r) = m.read("Home/Cat.md").unwrap();
        // Before ours moves the old note aside, and while it is aside.
        for at in [0, 1] {
            EDIT_BEFORE_REPLACE.set(Some((at, format!("theirs {at}"))));
            assert!(matches!(m.save("Home/Cat.md", "ours", Some(&r)), Err(SaveError::Conflict { .. })), "{at}");
            assert_eq!(m.read("Home/Cat.md").unwrap().0, format!("theirs {at}"));
            let left: Vec<_> = fs::read_dir(d.0.join("Home")).unwrap().map(|e| e.unwrap().file_name()).collect();
            assert_eq!(left.len(), 1, "no temporary files left: {left:?}");
            fs::write(d.0.join("Home/Cat.md"), "# Cat\nThe cat is called Pixel.\n").unwrap();
        }
        assert!(m.save("Home/Cat.md", "ours", Some(&r)).is_ok());
        assert_eq!(m.read("Home/Cat.md").unwrap().0, "ours");
    }

    /// r31s bug 20: a save cut off between moving the old note aside and writing the new one (power cut, crash)
    /// leaves only a hidden copy; the note must be back the next time the notes are opened.
    #[test]
    fn r31s_20_a_note_set_aside_by_a_crash_comes_back() {
        let d = vault("crash");
        let cat = fs::read_to_string(d.0.join("Home/Cat.md")).unwrap();
        // The state `save_now` leaves when the program dies right after its rename.
        fs::rename(d.0.join("Home/Cat.md"), d.0.join("Home/.Cat.md.999-0.sc-old")).unwrap();
        let m = Memory::open(Some(&d.0), &[]).unwrap();
        assert_eq!(m.read("Home/Cat.md").ok().map(|t| t.0), Some(cat));
        assert_eq!(m.search("Pixel", 5).len(), 1);
    }

    #[test]
    fn never_writes_outside() {
        let d = vault("outside");
        let m = Memory::open(Some(&d.0), &[]).unwrap();
        for p in ["../x.md", "C:\\x.md", "C:x.md", "a.txt", "/x.md", "\\x.md", "Work/../../x.md", "", "x.md:hidden"] {
            assert!(matches!(m.save(p, "x", None), Err(SaveError::Outside)), "{p}");
        }
    }

    #[test]
    fn remember_goes_to_the_inbox() {
        let d = vault("remember");
        let m = Memory::open(Some(&d.0), &[]).unwrap();
        m.remember("Sam likes\ntea").unwrap();
        m.remember("The office is on floor 9").unwrap();
        let note = m.read(INBOX).unwrap().0;
        assert!(note.contains("- Sam likes tea\n- The office is on floor 9\n"));
        assert_eq!(m.search("tea", 5)[0].path, INBOX);
    }

    #[test]
    fn writers_at_the_same_time_lose_nothing() {
        let d = vault("many");
        let path = d.0.clone();
        let threads: Vec<_> = (0..8)
            .map(|i| {
                let p = path.clone();
                std::thread::spawn(move || Memory::open(Some(&p), &[]).unwrap().remember(&format!("fact {i}")).unwrap())
            })
            .collect();
        threads.into_iter().for_each(|t| {
            t.join().unwrap();
        });
        let note = Memory::open(Some(&path), &[]).unwrap().read(INBOX).unwrap().0;
        assert!((0..8).all(|i| note.contains(&format!("- fact {i}\n"))), "{note}");
        assert!(fs::read_dir(&path).unwrap().all(|e| !e.unwrap().file_name().to_string_lossy().contains("sc-tmp")));
    }
}
