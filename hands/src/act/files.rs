//! File actions Hands does on disk itself, not by clicking File Explorer (idea 4): rename, move, copy, new
//! folder and delete to the Recycle Bin. One named file or folder each, never a pattern, never replacing one.
//! Each is a step like any other: rules and approvals first, then the journal, then proof on disk.
//! A child of `act`, so it shares the task's journal and approvals.

use super::*;
use sc_core::rules::{Access, Asked, access, never_under};
use sc_core::step::FileOp;
use std::os::windows::ffi::OsStrExt;
use std::path::{Component, PathBuf};
use windows::Win32::Storage::FileSystem::{
    CopyFileW, GetDriveTypeW, MOVE_FILE_FLAGS, MOVEFILE_COPY_ALLOWED, MoveFileExW, REPLACE_FILE_FLAGS, ReplaceFileW,
};

impl Task {
    /// One file action. Bare names are looked up in the folder the File Explorer window `window` shows.
    pub fn file(&mut self, n: u32, op: FileOp, window: u64, ask: Ask) -> io::Result<StepResult> {
        let folder = match window {
            0 => None,
            w => self.reader.run(READ_LIMIT, move |ui| Ok(ui.folder_of(w))).ok().flatten(),
        };
        // A Never folder is not even looked into (idea 5), also through a link (SEC-006).
        let never = |p: &PathBuf| {
            matches!(
                access(&real_path(&folder.as_deref().map_or(p.clone(), |f| f.join(p))), &self.approvals.folders),
                Some((_, Access::Never))
            )
        };
        if op.paths().iter().any(never) {
            return Ok(StepResult::Refused(NEVER.into()));
        }
        // A pattern is every file that matches (audit row 20); the person is asked once for all of them.
        let asked = &self.approvals.asked;
        let (op, ops) = match expand(&op, folder.as_deref()).and_then(|ops| {
            let ops = ops.into_iter().map(|o| resolve(o, folder.as_deref(), asked)).collect::<Result<Vec<_>, _>>()?;
            Ok(if op.pattern() { (absolute(op, folder.as_deref())?, ops) } else { (ops[0].clone(), ops) })
        }) {
            Ok(r) => r,
            Err(why) => return Ok(StepResult::DidNotHappen(why)),
        };
        // Each file a pattern matches is checked where it really is, not where its link says (SEC-006).
        if ops.iter().any(|o| never_real(o, &self.approvals.folders)) {
            return Ok(StepResult::Refused(NEVER.into()));
        }
        let step = Step { action: Action::File(op.clone()), expect: Expect::Nothing };
        let seen = Seen { program: "hands".into(), ..unseen(0, &Where::Focus) };
        let n = self.logical(Some(n), &Where::Focus, &step);
        if let Some(r) = self.remembered(n, &Where::Focus, &step).or_else(|| self.ended()) {
            return Ok(r);
        }
        if self.unknown.is_some() {
            return Ok(StepResult::Refused("the step before this is still unknown, check it first".into()));
        }
        let Some(ticket) = self.stop.ticket() else { return Ok(StepResult::Stopped) };
        self.current = n;
        let result = self.file_one(&step, &seen, &ops, ask, ticket)?;
        // A proven file step is part of the task, so it is saved in a routine like any other (review 8b).
        if matches!(result, StepResult::Seen(_)) {
            self.did.push(Did { place: Where::Focus, seen: seen.clone(), step: step.clone() });
        }
        self.last = Some((n, Where::Focus, step.clone(), matches!(result, StepResult::Seen(_))));
        self.tries.insert(n, (Where::Focus, step, result.clone()));
        Ok(result)
    }

    fn file_one(&mut self, step: &Step, seen: &Seen, ops: &[FileOp], ask: Ask, ticket: Ticket) -> io::Result<StepResult> {
        match self.approvals.check(step, seen, Instant::now()) {
            Gate::Go => {}
            Gate::Refused(why) => return self.note(step, seen, StepResult::Refused(why.into())),
            Gate::Ask(q) => {
                let yes = ask(&q);
                let now = Instant::now();
                if !self.approvals.answer(q.id, yes, now) {
                    let no = StepResult::Refused("you did not say yes".into());
                    return self.note(step, seen, if yes { StepResult::Expired } else { no });
                }
                // The yes covers this one action only.
                if self.approvals.check(step, seen, now) != Gate::Go {
                    return self.note(step, seen, StepResult::Expired);
                }
            }
        }
        if !self.stop.allows(ticket) {
            return self.note(step, seen, StepResult::Stopped);
        }
        let j = self.journal.begin_n(self.current, step, seen, needs(step, seen))?;
        self.journal.way(j, "files: done by Hands on disk, not by clicking", false)?;
        // shortcut: a failed disk check is told as unknown but does not block later steps; it is checked at once.
        let mut result = StepResult::Seen(Proof::ResultChecked);
        let (mut skipped, mut done) = (vec![], vec![]);
        for (i, op) in ops.iter().enumerate() {
            if i > 0 && !self.stop.allows(ticket) {
                result = StepResult::Unknown(format!("stopped after {i} of {} files", ops.len()));
                break;
            }
            // Checked again right before the act: links and files may have changed while the person was asked.
            let ran = resolve(op.clone(), None, &self.approvals.asked).and_then(|o| {
                if never_real(&o, &self.approvals.folders) {
                    return Err(NEVER.into());
                }
                let before = std::fs::metadata(&o.paths()[0]).map(|m| m.len()).ok();
                run(&o, &mut skipped).map(|()| (o, before))
            });
            result = match ran {
                Err(why) if i == 0 => StepResult::DidNotHappen(why),
                Err(why) => StepResult::Unknown(format!("{i} of {} files were done, then: {why}", ops.len())),
                Ok(_) if !skipped.is_empty() => StepResult::Unknown(format!(
                    "copied, but I skipped these links and never follow them: {}",
                    skipped.iter().map(|p| p.display().to_string()).collect::<Vec<_>>().join(", ")
                )),
                Ok((o, before)) if proven(&o, before) => {
                    done.push(o);
                    continue;
                }
                Ok(_) => StepResult::Unknown("Windows said it was done, but the files on disk do not show it".into()),
            };
            break;
        }
        crate::journal_undo::after_files(&done);
        self.journal.end(j, result.clone())?;
        Ok(result)
    }
}

/// Full, real paths, checked: the source exists, the new place does not. The folders on the way are resolved
/// for the rules, but the last name is kept: a link is acted on as the link itself, never its target (review 13 #2).
fn resolve(op: FileOp, folder: Option<&Path>, asked: &Asked) -> Result<FileOp, String> {
    Ok(match op {
        FileOp::Rename { path, to } => rename_checked(&path, to, folder)?,
        FileOp::Move { path, into, replace } => {
            let (path, into) = (source(&path, folder)?, real_dir(&into, folder)?);
            if into.starts_with(&path) || path.parent() == Some(&into) {
                return Err(format!("{} is already there", path.display()));
            }
            let replace = replace && replace_named(&path, asked);
            let to = new_or(&into.join(path.file_name().unwrap_or_default()), replace, folder)?;
            // Nothing there: a plain one, which "undo that" can take back.
            let replace = replace && to.exists();
            FileOp::Move { path, into, replace }
        }
        // A file or a whole folder (audit row 20); links inside are not followed.
        FileOp::Copy { path, into, replace } => {
            let (path, into) = (source(&path, folder)?, real_dir(&into, folder)?);
            if is_link(&path) {
                return Err("I copy real files and folders, not a link".into());
            }
            if path.is_dir() && into.starts_with(&path) {
                return Err(format!("{} cannot be copied into itself", path.display()));
            }
            let replace = replace && replace_named(&path, asked);
            let to = new_or(&into.join(path.file_name().unwrap_or_default()), replace, folder)?;
            let replace = replace && to.exists();
            if replace && path.starts_with(&to) && path != to {
                return Err(format!("{} holds what you want to copy, and both would go. Move it instead", to.display()));
            }
            FileOp::Copy { path, into, replace }
        }
        FileOp::NewFolder { path } => FileOp::NewFolder { path: new_or(&path, false, folder)? },
        FileOp::Recycle { path, permanent } => FileOp::Recycle { path: source(&path, folder)?, permanent },
        // A new text file, one that is there to add to, or one the person named to write over (the rules ask too).
        FileOp::Write { path, text, append } => {
            let path = new_or(&path, append || replace_named(&path, asked), folder)?;
            if path.is_dir() {
                return Err(format!("{} is a folder, and I write text only into a file", path.display()));
            }
            FileOp::Write { path, text, append }
        }
    })
}

/// A rename checked: a good new name, a real source, the hidden ending kept, no other file replaced.
fn rename_checked(path: &Path, to: String, folder: Option<&Path>) -> Result<FileOp, String> {
    if !name_ok(&to) {
        return Err(format!("\"{to}\" cannot be a file name"));
    }
    let path = source(path, folder)?;
    // Explorer keeps a hidden ending: "rename draft to final" keeps ".txt".
    let to = match (path.extension(), Path::new(&to).extension()) {
        (Some(x), None) if path.is_file() && !to.contains('.') => format!("{to}.{}", x.to_string_lossy()),
        _ => to,
    };
    let same_name = path.file_name().is_some_and(|f| f.to_string_lossy() == to);
    if same_name {
        return Err(format!("{} already has that name", path.display()));
    }
    // Only the case changes: Windows sees the same file, so that is no replacement.
    let target = path.with_file_name(&to);
    if target.exists() && !path.file_name().is_some_and(|f| f.to_string_lossy().eq_ignore_ascii_case(&to)) {
        return Err(format!("there is already a file named {to}, and I never replace one"));
    }
    Ok(FileOp::Rename { path, to })
}

/// `p` as one plain full path: no `..` or `.`, no pattern; a bare name is put in the shown folder.
fn full(p: &Path, folder: Option<&Path>) -> Result<PathBuf, String> {
    let s = p.to_string_lossy();
    let named = p.components().filter_map(|c| match c {
        Component::Normal(n) => Some(n.to_string_lossy()),
        _ => None,
    });
    if s.trim().is_empty() || p.components().any(|c| matches!(c, Component::ParentDir | Component::CurDir)) {
        return Err(format!("\"{s}\" is not one plain path"));
    }
    if let Some(bad) = named.into_iter().find(|n| !name_ok(n)) {
        return Err(format!("\"{bad}\" cannot be a file name, and I never use patterns"));
    }
    match p.is_absolute() {
        true => Ok(p.to_path_buf()),
        false => Ok(folder.ok_or("say the full folder, or open it in File Explorer")?.join(p)),
    }
}

/// Where `p` really is, links followed; it must exist.
fn real(p: &Path) -> Result<PathBuf, String> {
    std::fs::canonicalize(p).map(|r| plain(&r)).map_err(|_| format!("there is no {}", p.display()))
}

/// The link's own place: its folder resolved, its own name as Windows spells it.
fn here(p: &Path) -> Result<PathBuf, String> {
    let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else { return real(p) };
    let low = name.to_string_lossy().to_lowercase();
    let listed = std::fs::read_dir(dir).into_iter().flatten().flatten().map(|e| e.file_name());
    let name = listed.into_iter().find(|f| f.to_string_lossy().to_lowercase() == low).unwrap_or(name.into());
    Ok(real(dir)?.join(name))
}

/// A file or folder that is there, found also by its name without the ending.
fn existing(p: &Path, folder: Option<&Path>) -> Result<PathBuf, String> {
    let p = full(p, folder)?;
    if std::fs::symlink_metadata(&p).is_ok() {
        return here(&p);
    }
    // A person who sees no file endings says "draft" for "draft.txt".
    let (Some(dir), Some(stem)) = (p.parent(), p.file_name()) else { return real(&p) };
    let low = stem.to_string_lossy().to_lowercase();
    let fits: Vec<PathBuf> = std::fs::read_dir(dir)
        .map_err(|_| format!("there is no {}", p.display()))?
        .flatten()
        .map(|e| e.path())
        .filter(|f| !low.contains('.') && f.file_stem().is_some_and(|s| s.to_string_lossy().to_lowercase() == low))
        .collect();
    match &fits[..] {
        [one] => here(one),
        [] => Err(format!("there is no {}", p.display())),
        _ => Err(format!("several files are called {}: say which, with its ending", stem.to_string_lossy())),
    }
}

/// A place that is free, or a file or folder there to replace, which is kept (`swap_in`).
/// `replace`: the person said to replace what is there (audit row 20); a link never, it leads somewhere else.
fn new_or(p: &Path, replace: bool, folder: Option<&Path>) -> Result<PathBuf, String> {
    let p = full(p, folder)?;
    let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else { return Err(format!("{} cannot be made", p.display())) };
    let p = real(dir)?.join(name);
    match std::fs::symlink_metadata(&p) {
        Ok(m) if replace && !m.file_type().is_symlink() => Ok(p),
        Ok(_) if replace => Err(format!("{} is a link to another place, and I never replace one", p.display())),
        Ok(_) => Err(format!(
            "{} already exists, and I never replace anything unless you say so: name the file or say replace",
            p.display()
        )),
        Err(_) => Ok(p),
    }
}

/// Replacing is the person's word, not the AI's: they named the file or said replace (SEC-011).
fn replace_named(p: &Path, asked: &Asked) -> bool {
    asked.names("replace") || asked.names("overwrite") || p.file_name().is_some_and(|n| asked.names(&n.to_string_lossy()))
}

/// An existing folder at its real place: a junction's name never hides where the files go (r26b review, 6).
fn real_dir(p: &Path, folder: Option<&Path>) -> Result<PathBuf, String> {
    existing(p, folder)
        .and_then(|d| real(&d))
        .and_then(|d| if d.is_dir() { Ok(d) } else { Err(format!("{} is not a folder", d.display())) })
}

/// An existing file or folder to act on, never a whole drive.
fn source(p: &Path, folder: Option<&Path>) -> Result<PathBuf, String> {
    existing(p, folder).and_then(|s| if s.parent().is_some() { Ok(s) } else { Err(format!("{} is a whole drive", s.display())) })
}

const NEVER: &str = "you set this folder to Never in Settings, Privacy";

/// Where `p` really is, links followed; a name not there yet is put in its folder's real place.
fn real_path(p: &Path) -> PathBuf {
    if let Ok(r) = std::fs::canonicalize(p) {
        return plain(&r);
    }
    match (p.parent(), p.file_name()) {
        (Some(dir), Some(name)) => real_path(dir).join(name),
        _ => p.to_path_buf(),
    }
}

/// The action reaches a Never folder at its real places: any path in one, or one carried along or made again.
fn never_real(op: &FileOp, rules: &[(String, Access)]) -> bool {
    let paths: Vec<PathBuf> = op.paths().iter().map(|p| real_path(p)).collect();
    paths.iter().any(|p| matches!(access(p, rules), Some((_, Access::Never))))
        || [paths.first(), paths.last()].into_iter().flatten().any(|p| never_under(p, rules).is_some())
}

/// A symbolic link or junction itself, not followed.
fn is_link(p: &Path) -> bool {
    std::fs::symlink_metadata(p).is_ok_and(|m| m.file_type().is_symlink())
}

/// A name Windows accepts for one file: no pattern, no stream, no device.
fn name_ok(n: &str) -> bool {
    let stem = n.split('.').next().unwrap_or_default().trim().to_lowercase();
    let device = ["con", "prn", "aux", "nul"].contains(&stem.as_str())
        || (stem.len() == 4
            && (stem.starts_with("com") || stem.starts_with("lpt"))
            && stem.ends_with(|c: char| c.is_ascii_digit()));
    !(n.trim().is_empty() || n.chars().any(|c| c < ' ' || r#"<>:"/\|?*"#.contains(c)) || n.ends_with(['.', ' ']) || device)
}

/// `\\?\C:\x` as `C:\x`, so the rules read it as the person would. Network paths keep their prefix.
fn plain(p: &Path) -> PathBuf {
    let s = p.to_string_lossy();
    match s.strip_prefix(r"\\?\") {
        Some(rest) if !rest.starts_with("UNC\\") => PathBuf::from(rest),
        _ => p.to_path_buf(),
    }
}

fn wide(p: &Path) -> HSTRING {
    HSTRING::from(p.as_os_str())
}

/// `skipped`: links a folder copy did not follow, for the reply.
fn run(op: &FileOp, skipped: &mut Vec<PathBuf>) -> Result<(), String> {
    let said = |e: windows::core::Error| format!("Windows did not do it: {}", e.message());
    match op {
        // Without MOVEFILE_REPLACE_EXISTING: a file that appeared since the check stays as it is.
        FileOp::Rename { path, to } => {
            unsafe { MoveFileExW(&wide(path), &wide(&path.with_file_name(to)), MOVE_FILE_FLAGS(0)) }.map_err(said)
        }
        FileOp::Move { path, into, replace } => {
            let to = into.join(path.file_name().unwrap_or_default());
            let go = |from: &Path, to: &Path| unsafe { MoveFileExW(&wide(from), &wide(to), MOVEFILE_COPY_ALLOWED) }.map_err(said);
            if !*replace || !to.exists() {
                return go(path, &to);
            }
            let new = free(|n| to.with_file_name(format!("{}.{n}.sc-new", name_of(&to))));
            go(path, &new)?;
            swap_in(&new, &to).inspect_err(|_| _ = go(&new, path))
        }
        FileOp::Copy { path, into, replace } => copy(path, &into.join(path.file_name().unwrap_or_default()), *replace, skipped),
        FileOp::NewFolder { path } => std::fs::create_dir(path).map_err(|e| format!("Windows did not make it: {e}")),
        FileOp::Recycle { path, permanent: false } => recycle(path),
        // "Permanently": gone for good. A link is removed as the link itself.
        FileOp::Recycle { path, permanent: true } => {
            let m = std::fs::symlink_metadata(path).map_err(|e| e.to_string())?;
            let r = match (m.file_type().is_symlink(), m.is_dir()) {
                (true, true) => std::fs::remove_dir(path),
                (_, false) => std::fs::remove_file(path),
                (false, true) => std::fs::remove_dir_all(path),
            };
            r.map_err(|e| format!("Windows did not delete it: {e}"))
        }
        FileOp::Write { path, text, append: false } => write_over(path, text),
        FileOp::Write { path, text, append: true } => {
            use std::io::Write;
            std::fs::OpenOptions::new()
                .append(true)
                .create(true)
                .open(path)
                .and_then(|mut f| f.write_all(text.as_bytes()))
                .map_err(|e| format!("Windows did not write it: {e}"))
        }
    }
}

/// Writes `text` to `path` through a new file next to it, then swaps it in, so a failure keeps the old file whole
/// (SEC-011). An existing file is swapped with ReplaceFileW, which keeps its permissions, attributes and creation time.
fn write_over(path: &Path, text: &str) -> Result<(), String> {
    use std::io::Write;
    let wrote = |e: std::io::Error| format!("Windows did not write it: {e}");
    let name = name_of(path);
    // A free name, made with create_new: a file of the person's with that name is never touched or removed.
    let mut n = 0;
    let (tmp, mut file) = loop {
        let tmp = path.with_file_name(format!("{name}.{n}.sc-new"));
        match std::fs::OpenOptions::new().write(true).create_new(true).open(&tmp) {
            Ok(f) => break (tmp, f),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists && n < 100 => n += 1,
            Err(e) => return Err(wrote(e)),
        }
    };
    let filled = file.write_all(text.as_bytes()).and_then(|()| file.sync_all()).map_err(wrote);
    drop(file);
    filled.and_then(|()| swap_in(&tmp, path)).inspect_err(|_| discard(&tmp))
}

/// Our own unfinished copy.
fn discard(new: &Path) {
    let _ = if new.is_dir() { std::fs::remove_dir_all(new) } else { std::fs::remove_file(new) };
}

/// `new`, a whole file or folder beside `to`, takes its place and name. What was there goes to the Recycle Bin as "notes (old).txt",
/// and on a drive without one it stays beside it: the person may have named the file without meaning to lose it.
fn swap_in(new: &Path, to: &Path) -> Result<(), String> {
    let said = |e: windows::core::Error| format!("Windows did not do it: {}", e.message());
    // Replace only what resolve just allowed: a file that appears this instant stays.
    if !to.exists() {
        return unsafe { MoveFileExW(&wide(new), &wide(to), MOVE_FILE_FLAGS(0)) }.map_err(said);
    }
    let part = |p: Option<&std::ffi::OsStr>| p.unwrap_or_default().to_string_lossy().into_owned();
    let (stem, end) = match to.extension() {
        Some(x) if !to.is_dir() => (part(to.file_stem()), format!(".{}", x.to_string_lossy())),
        _ => (name_of(to), String::new()),
    };
    let old =
        free(|n| to.with_file_name(if n == 0 { format!("{stem} (old){end}") } else { format!("{stem} (old {}){end}", n + 1) }));
    // With a name for the old one, a swap that fails half way loses neither. Only Windows' own swap of two files keeps
    // the permissions.
    let file = |p: &Path| std::fs::symlink_metadata(p).is_ok_and(|m| m.is_file());
    let swapped = match file(new) && file(to) {
        true => unsafe { ReplaceFileW(&wide(to), &wide(new), &wide(&old), REPLACE_FILE_FLAGS(0), None, None) },
        false => unsafe {
            MoveFileExW(&wide(to), &wide(&old), MOVE_FILE_FLAGS(0))
                .and_then(|()| MoveFileExW(&wide(new), &wide(to), MOVE_FILE_FLAGS(0)))
        },
    };
    if let Err(e) = swapped {
        if !to.exists() {
            let _ = std::fs::rename(&old, to);
        }
        return Err(said(e));
    }
    // A stick or a network drive has no bin, and Windows would ask to delete it for good.
    let root = to.ancestors().last().map(wide).unwrap_or_default();
    if unsafe { GetDriveTypeW(&root) } == DRIVE_FIXED {
        let _ = recycle(&old);
    }
    Ok(())
}

const DRIVE_FIXED: u32 = 3;

fn name_of(p: &Path) -> String {
    p.file_name().unwrap_or_default().to_string_lossy().into_owned()
}

/// The first of these paths where nothing is.
fn free(path: impl Fn(u32) -> PathBuf) -> PathBuf {
    (0..).map(path).find(|p| std::fs::symlink_metadata(p).is_err()).unwrap_or_default()
}

/// A file, or a folder and everything in it (links inside are skipped, never followed). `replace`: what is there is
/// replaced, only once all of it is copied: a full disk in the middle leaves the old one whole.
fn copy(from: &Path, to: &Path, replace: bool, skipped: &mut Vec<PathBuf>) -> Result<(), String> {
    if replace && to.exists() {
        let new = free(|n| to.with_file_name(format!("{}.{n}.sc-new", name_of(to))));
        return copy(from, &new, false, skipped).and_then(|()| swap_in(&new, to)).inspect_err(|_| discard(&new));
    }
    if !std::fs::symlink_metadata(from).is_ok_and(|m| m.is_dir()) {
        return unsafe { CopyFileW(&wide(from), &wide(to), true) }
            .map_err(|e| format!("Windows did not copy {}: {}", from.display(), e.message()));
    }
    std::fs::create_dir(to).map_err(|e| format!("Windows did not make {}: {e}", to.display()))?;
    for e in std::fs::read_dir(from).map_err(|e| e.to_string())?.flatten() {
        match e.file_type() {
            Ok(t) if !t.is_symlink() => copy(&e.path(), &to.join(e.file_name()), false, skipped)?,
            _ => skipped.push(e.path()),
        }
    }
    Ok(())
}

/// The files a pattern names, one action each; any other action as it is.
fn expand(op: &FileOp, folder: Option<&Path>) -> Result<Vec<FileOp>, String> {
    if !op.pattern() {
        return Ok(vec![op.clone()]);
    }
    let whole = absolute(op.clone(), folder)?;
    let path = whole.paths()[0].clone();
    let dir = path.parent().unwrap_or(Path::new("")).to_path_buf();
    let pat = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
    if dir.to_string_lossy().contains(['*', '?']) {
        return Err("a pattern goes in the file name only, in one folder".into());
    }
    let mut found: Vec<PathBuf> = std::fs::read_dir(&dir)
        .map_err(|_| format!("there is no folder {}", dir.display()))?
        .flatten()
        // Never hidden or system files such as desktop.ini (r26b review, 7).
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file() && std::os::windows::fs::MetadataExt::file_attributes(&m) & 0x6 == 0))
        .filter(|e| matches(&pat, &e.file_name().to_string_lossy().to_lowercase()))
        .map(|e| e.path())
        .collect();
    found.sort();
    if found.is_empty() {
        return Err(format!("no file in {} matches {pat}", dir.display()));
    }
    Ok(found
        .into_iter()
        .map(|p| match whole.clone() {
            FileOp::Move { into, replace, .. } => FileOp::Move { path: p, into, replace },
            FileOp::Copy { into, replace, .. } => FileOp::Copy { path: p, into, replace },
            FileOp::Recycle { permanent, .. } => FileOp::Recycle { path: p, permanent },
            other => other,
        })
        .collect())
}

/// The action with bare names put in the Explorer window's folder, at their real places, so the question names the
/// folder a link leads to (SEC-006).
fn absolute(op: FileOp, folder: Option<&Path>) -> Result<FileOp, String> {
    let at = |p: PathBuf| -> Result<PathBuf, String> {
        if p.is_absolute() {
            return Ok(real_path(&p));
        }
        Ok(real_path(&folder.ok_or("say the full folder, or open it in File Explorer")?.join(p)))
    };
    Ok(match op {
        FileOp::Move { path, into, replace } => FileOp::Move { path: at(path)?, into: at(into)?, replace },
        FileOp::Copy { path, into, replace } => FileOp::Copy { path: at(path)?, into: at(into)?, replace },
        FileOp::Recycle { path, permanent } => FileOp::Recycle { path: at(path)?, permanent },
        other => other,
    })
}

/// `*` any letters, `?` one: the whole name, both in lower case.
fn matches(pat: &str, name: &str) -> bool {
    fn go(p: &[char], n: &[char]) -> bool {
        match p.split_first() {
            None => n.is_empty(),
            Some(('*', rest)) => (0..=n.len()).any(|i| go(rest, &n[i..])),
            Some(('?', rest)) => !n.is_empty() && go(rest, &n[1..]),
            Some((c, rest)) => n.first() == Some(c) && go(rest, &n[1..]),
        }
    }
    go(&pat.chars().collect::<Vec<_>>(), &name.chars().collect::<Vec<_>>())
}

/// To the Recycle Bin only. A drive without one is refused; a file too big for it makes Windows ask the person.
/// The shell needs COM in a single-threaded apartment on the calling thread; without it two deletes at once crashed
/// inside the shell (r18a). So every delete runs on one shell thread of our own, set up once and never torn down:
/// ending COM unloads shell code another thread may still be running.
pub(crate) fn recycle(path: &Path) -> Result<(), String> {
    use std::sync::{OnceLock, mpsc};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx};
    type Job = (PathBuf, mpsc::Sender<Result<(), String>>);
    static SHELL: OnceLock<mpsc::Sender<Job>> = OnceLock::new();
    let shell = SHELL.get_or_init(|| {
        let (send, jobs) = mpsc::channel::<Job>();
        crate::keep_com();
        std::thread::spawn(move || {
            let com = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE) };
            for (path, back) in jobs {
                let _ =
                    back.send(if com.is_ok() { recycle_here(&path) } else { Err("Windows did not delete it (no COM)".into()) });
            }
        });
        send
    });
    let (back, answer) = mpsc::channel();
    shell.send((path.to_path_buf(), back)).map_err(|_| "Windows did not delete it".to_string())?;
    answer.recv().unwrap_or_else(|_| Err("Windows did not delete it".into()))
}

fn recycle_here(path: &Path) -> Result<(), String> {
    use windows::Win32::UI::Shell::*;
    let root: PathBuf = path.components().take(2).collect();
    let mut info = SHQUERYRBINFO { cbSize: std::mem::size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
    if unsafe { SHQueryRecycleBinW(&wide(&root), &mut info) }.is_err() {
        return Err("this drive has no Recycle Bin, so I did not delete it".into());
    }
    // Two zeros end the list of one path.
    let from: Vec<u16> = path.as_os_str().encode_wide().chain([0, 0]).collect();
    let mut f = SHFILEOPSTRUCTW {
        wFunc: FO_DELETE,
        pFrom: windows::core::PCWSTR(from.as_ptr()),
        fFlags: (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_WANTNUKEWARNING | FOF_SILENT).0 as u16,
        ..Default::default()
    };
    match unsafe { SHFileOperationW(&mut f) } {
        0 if !f.fAnyOperationsAborted.as_bool() => Ok(()),
        0 => Err("it was not deleted".into()),
        e => Err(format!("Windows did not delete it (code {e})")),
    }
}

/// On disk now: the new one is there under its exact name, the old one is gone (kept, for a copy).
/// `size`: the source's size before, for files.
fn proven(op: &FileOp, size: Option<u64>) -> bool {
    let listed = |p: &Path| {
        let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else { return false };
        std::fs::read_dir(dir).is_ok_and(|mut d| d.any(|f| f.is_ok_and(|f| f.file_name() == name)))
    };
    let len = |p: &Path| std::fs::metadata(p).ok().filter(|m| m.is_file()).map(|m| m.len());
    let size_ok = |p: &Path| len(p) == size || (size.is_some() && std::fs::metadata(p).is_ok_and(|m| m.is_dir()));
    match op {
        FileOp::Rename { path, to } => {
            let new = path.with_file_name(to);
            listed(&new) && !listed(path) && (len(&new) == size || new.is_dir())
        }
        FileOp::Move { path, into, .. } => {
            let new = into.join(path.file_name().unwrap_or_default());
            listed(&new) && std::fs::symlink_metadata(path).is_err() && (len(&new) == size || new.is_dir())
        }
        FileOp::Copy { path, into, .. } => {
            let new = into.join(path.file_name().unwrap_or_default());
            listed(&new) && path.exists() && size_ok(&new)
        }
        FileOp::NewFolder { path } => listed(path) && path.is_dir(),
        FileOp::Recycle { path, .. } => std::fs::symlink_metadata(path).is_err(),
        FileOp::Write { path, text, append } => {
            std::fs::read_to_string(path).is_ok_and(|now| if *append { now.ends_with(text.as_str()) } else { now == *text })
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc_core::approval::Question;
    use std::fs;

    /// A task in a fresh folder under the person's Temp, which counts as theirs.
    fn task(name: &str) -> (Task, PathBuf) {
        let dir = plain(&fs::canonicalize(std::env::temp_dir()).unwrap()).join(format!("sc-files-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(dir.join("box")).unwrap();
        fs::write(dir.join("draft.txt"), "first draft").unwrap();
        let stop = Arc::new(Stop::default());
        let journal = Journal::create(&dir.join("journal"), name, name, 50).unwrap();
        (Task::new(stop, journal, 50), dir)
    }
    fn go(t: &mut Task, n: u32, op: FileOp, yes: bool) -> (StepResult, Vec<String>) {
        let mut asked = vec![];
        let mut ask = |q: &Question| {
            asked.push(q.title.clone());
            yes
        };
        (t.file(n, op, 0, &mut ask).unwrap(), asked)
    }
    const DONE: StepResult = StepResult::Seen(Proof::ResultChecked);

    #[test]
    fn rename_move_copy_and_new_folder_are_proven_on_disk() {
        let (mut t, d) = task("ops");
        let (r, asked) = go(&mut t, 1, FileOp::Rename { path: d.join("draft"), to: "final".into() }, false);
        assert_eq!((r, asked.len()), (DONE, 0), "a rename in the person's folder needs no yes");
        assert!(d.join("final.txt").is_file() && !d.join("draft.txt").exists(), "the hidden ending is kept");
        assert_eq!(go(&mut t, 2, FileOp::Copy { path: d.join("final.txt"), into: d.join("box"), replace: false }, false).0, DONE);
        assert_eq!(fs::read_to_string(d.join("box/final.txt")).unwrap(), "first draft");
        let again = go(&mut t, 3, FileOp::Move { path: d.join("final.txt"), into: d.join("box"), replace: false }, false).0;
        assert!(matches!(again, StepResult::DidNotHappen(w) if w.contains("never replace")), "a copy there is never replaced");
        assert_eq!(go(&mut t, 4, FileOp::NewFolder { path: d.join("old") }, false).0, DONE);
        assert_eq!(go(&mut t, 5, FileOp::Move { path: d.join("final.txt"), into: d.join("old"), replace: false }, false).0, DONE);
        assert!(d.join("old/final.txt").is_file() && !d.join("final.txt").exists());
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn delete_always_asks_and_goes_to_the_recycle_bin() {
        let (mut t, d) = task("bin");
        let (r, asked) = go(&mut t, 1, FileOp::Recycle { path: d.join("draft.txt"), permanent: false }, false);
        assert!(matches!(r, StepResult::Refused(_)) && asked.len() == 1 && d.join("draft.txt").exists(), "{r:?}");
        let (r, asked) = go(&mut t, 2, FileOp::Recycle { path: d.join("draft.txt"), permanent: false }, true);
        assert_eq!((r, asked.len()), (DONE, 1), "it asks again for each delete");
        assert!(!d.join("draft.txt").exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// Idea 5: a Never folder is not touched, Ask asks once per task, Always asks only to delete.
    #[test]
    fn folder_settings_are_kept() {
        let (mut t, d) = task("folders");
        let s = |p: &Path| p.to_string_lossy().to_string();
        t.approvals.folders = sc_core::rules::folder_rules(&[s(&d.join("box"))], &[s(&d)], &[s(&d.join("locked"))]);
        fs::create_dir(d.join("locked")).unwrap();
        fs::write(d.join("locked/secret.txt"), "x").unwrap();
        let (r, asked) = go(&mut t, 1, FileOp::Rename { path: d.join("locked/secret"), to: "y".into() }, true);
        assert!(matches!(r, StepResult::Refused(_)) && asked.is_empty(), "{r:?}");
        let (r, _) = go(&mut t, 2, FileOp::Move { path: d.join("draft.txt"), into: d.join("locked"), replace: false }, true);
        assert!(matches!(r, StepResult::Refused(_)) && d.join("draft.txt").exists() && !d.join("locked/draft.txt").exists());
        assert_eq!(go(&mut t, 3, FileOp::NewFolder { path: d.join("a") }, false), (DONE, vec![]), "Always does not ask");
        let (r, asked) = go(&mut t, 4, FileOp::NewFolder { path: d.join("box/one") }, true);
        assert_eq!((r, asked.len()), (DONE, 1), "Ask asks");
        assert_eq!(go(&mut t, 5, FileOp::NewFolder { path: d.join("box/two") }, false), (DONE, vec![]), "once per task");
        let (r, asked) = go(&mut t, 6, FileOp::Recycle { path: d.join("a"), permanent: false }, false);
        assert!(matches!(r, StepResult::Refused(_)) && asked.len() == 1, "deleting asks even in an Always folder");
        assert_eq!(fs::read_to_string(d.join("locked/secret.txt")).unwrap(), "x");
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn outside_the_user_folders_asks_and_a_pattern_asks() {
        let (mut t, d) = task("out");
        // The Windows folder is outside: it asks, and a no changes nothing.
        let windir = PathBuf::from(std::env::var("SystemRoot").unwrap());
        let (r, asked) = go(&mut t, 1, FileOp::Copy { path: d.join("draft.txt"), into: windir.clone(), replace: false }, false);
        assert!(matches!(r, StepResult::Refused(_)) && asked.len() == 1, "{r:?}");
        assert!(!windir.join("draft.txt").exists());
        let (r, asked) = go(&mut t, 2, FileOp::Recycle { path: d.join("*.txt"), permanent: false }, false);
        assert!(matches!(r, StepResult::Refused(_)) && asked.len() == 1 && d.join("draft.txt").exists(), "{r:?}");
        let (r, _) = go(&mut t, 3, FileOp::Rename { path: "draft.txt".into(), to: "x.txt".into() }, true);
        assert!(matches!(r, StepResult::DidNotHappen(w) if w.contains("folder")), "a bare name needs a folder");
        let (r, _) = go(&mut t, 4, FileOp::Move { path: d.join("box/../draft.txt"), into: d.clone(), replace: false }, true);
        assert!(matches!(r, StepResult::DidNotHappen(_)), "no going up with ..");
        let _ = fs::remove_dir_all(&d);
    }

    /// Audit row 20 (r26b): what the person asked for: replace after a yes, a whole folder copied, every file of a
    /// pattern, a delete for good, and a text file written or added to.
    #[test]
    fn replace_folders_patterns_for_good_and_writing() {
        let (mut t, d) = task("more");
        // SEC-011: replacing needs the person's own word.
        t.approvals.asked = sc_core::rules::Asked("replace draft.txt in box".into());
        fs::write(d.join("box/draft.txt"), "older").unwrap();
        let over = |replace| FileOp::Copy { path: d.join("draft.txt"), into: d.join("box"), replace };
        assert!(matches!(go(&mut t, 1, over(false), true).0, StepResult::DidNotHappen(_)), "not replaced unless asked");
        let (r, asked) = go(&mut t, 2, over(true), true);
        assert_eq!((r, asked.len()), (DONE, 1), "replacing asks once");
        assert_eq!(fs::read_to_string(d.join("box/draft.txt")).unwrap(), "first draft");
        assert_eq!(out_of_the_bin(&d.join("box").join("draft (old).txt")), "older");
        fs::create_dir_all(d.join("trip/inner")).unwrap();
        fs::write(d.join("trip/inner/a.png"), "a").unwrap();
        fs::write(d.join("trip/b.png"), "b").unwrap();
        fs::write(d.join("trip/c.txt"), "c").unwrap();
        assert_eq!(go(&mut t, 3, FileOp::Copy { path: d.join("trip"), into: d.join("box"), replace: false }, true).0, DONE);
        assert_eq!(fs::read_to_string(d.join("box/trip/inner/a.png")).unwrap(), "a", "a whole folder");
        let (r, asked) = go(&mut t, 4, FileOp::Move { path: d.join("trip/*.PNG"), into: d.clone(), replace: false }, true);
        assert_eq!((r, asked.len()), (DONE, 1), "a pattern asks once");
        assert!(d.join("b.png").is_file() && !d.join("trip/b.png").exists() && d.join("trip/c.txt").exists());
        let (r, asked) = go(&mut t, 5, FileOp::Recycle { path: d.join("b.png"), permanent: true }, true);
        assert_eq!((r, asked.len()), (DONE, 1));
        assert!(!d.join("b.png").exists());
        let note = d.join("note.txt");
        assert_eq!(go(&mut t, 6, FileOp::Write { path: note.clone(), text: "one".into(), append: false }, true).0, DONE);
        assert_eq!(go(&mut t, 7, FileOp::Write { path: note.clone(), text: "\ntwo".into(), append: true }, true).0, DONE);
        assert_eq!(fs::read_to_string(&note).unwrap(), "one\ntwo");
        let (r, asked) = go(&mut t, 8, FileOp::Write { path: note.clone(), text: "new".into(), append: false }, false);
        assert!(matches!(r, StepResult::Refused(_)) && asked.len() == 1 && fs::read_to_string(&note).unwrap() == "one\ntwo");
        let _ = fs::remove_dir_all(&d);
    }

    /// r26b review 6: a folder reached through a junction is its real place, so a Never folder or "into itself" cannot
    /// hide behind a link's name.
    #[test]
    fn a_junction_destination_is_its_real_folder() {
        let (_t, d) = task("jdest");
        fs::create_dir_all(d.join("box").join("sub")).unwrap();
        link(&d.join("jbox"), &d.join("box"), true);
        link(&d.join("jsub"), &d.join("box").join("sub"), true);
        let op =
            resolve(FileOp::Copy { path: d.join("draft.txt"), into: d.join("jbox"), replace: false }, None, &Asked::default())
                .unwrap();
        assert!(matches!(&op, FileOp::Copy { into, .. } if *into == d.join("box")), "{op:?}");
        let into_itself =
            resolve(FileOp::Copy { path: d.join("box"), into: d.join("jsub"), replace: false }, None, &Asked::default());
        assert!(into_itself.unwrap_err().contains("into itself"));
        let _ = fs::remove_dir_all(&d);
    }

    /// r26b review 7: a pattern never takes hidden or system files ("desktop.ini").
    #[test]
    fn a_pattern_skips_hidden_and_system_files() {
        let (_t, d) = task("hidden");
        for n in ["a.ini", "desktop.ini", "s.ini"] {
            fs::write(d.join(n), n).unwrap();
        }
        for (flag, n) in [("+h", "desktop.ini"), ("+s", "s.ini")] {
            std::process::Command::new("attrib").arg(flag).arg(d.join(n)).output().unwrap();
        }
        let ops = expand(&FileOp::Recycle { path: d.join("*.ini"), permanent: false }, None).unwrap();
        assert_eq!(ops, vec![FileOp::Recycle { path: d.join("a.ini"), permanent: false }]);
        for n in ["desktop.ini", "s.ini"] {
            std::process::Command::new("attrib").args(["-h", "-s"]).arg(d.join(n)).output().unwrap();
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// Review 8b: a file step is part of the routine saved from its task, and the routine does it again on disk.
    #[test]
    fn file_steps_are_saved_in_routines_and_replay() {
        let (mut t, d) = task("routine");
        assert_eq!(go(&mut t, 1, FileOp::Rename { path: d.join("draft"), to: "final".into() }, false).0, DONE);
        t.plan(1).unwrap();
        let r = crate::routine::Routine::save("r", &t, false).expect("a proven file task is saved");
        assert_eq!(r.len(), 1, "the file step was lost");
        fs::rename(d.join("final.txt"), d.join("draft.txt")).unwrap();
        let journal = Journal::create(&d.join("journal"), "again", "again", 50).unwrap();
        let mut again = Task::new(Arc::new(Stop::default()), journal, 50);
        let run = r.replay(&[]).unwrap().run(&mut again, 0, &mut |_| true).unwrap();
        assert_eq!(run, crate::routine::Run::Finished);
        assert!(d.join("final.txt").is_file() && !d.join("draft.txt").exists());
        let _ = fs::remove_dir_all(&d);
    }

    /// SEC-006: a pattern through a link reaches no Never folder: copy out, copy or move in, delete for good. The
    /// question names the real folder.
    #[test]
    fn a_pattern_through_a_link_cannot_reach_a_never_folder() {
        let (mut t, d) = task("neverlink");
        let s = |p: &Path| p.to_string_lossy().to_string();
        fs::create_dir(d.join("locked")).unwrap();
        fs::write(d.join("locked/secret.txt"), "x").unwrap();
        fs::write(d.join("box/b.txt"), "b").unwrap();
        t.approvals.folders = sc_core::rules::folder_rules(&[s(&d.join("box"))], &[s(&d)], &[s(&d.join("locked"))]);
        link(&d.join("way"), &d.join("locked"), true);
        link(&d.join("jbox"), &d.join("box"), true);
        let tries = [
            FileOp::Copy { path: d.join("way/*.txt"), into: d.clone(), replace: false },
            FileOp::Copy { path: d.join("*.txt"), into: d.join("way"), replace: false },
            FileOp::Move { path: d.join("*.txt"), into: d.join("way"), replace: false },
            FileOp::Recycle { path: d.join("way/*.txt"), permanent: true },
        ];
        for (n, op) in tries.into_iter().enumerate() {
            let (r, asked) = go(&mut t, n as u32 + 1, op.clone(), true);
            assert!(matches!(r, StepResult::Refused(_)) && asked.is_empty(), "{op:?}: {r:?} {asked:?}");
        }
        assert_eq!(fs::read_to_string(d.join("locked/secret.txt")).unwrap(), "x");
        assert!(d.join("draft.txt").is_file() && !d.join("secret.txt").exists() && !d.join("locked/draft.txt").exists());
        let (r, asked) = go(&mut t, 5, FileOp::Copy { path: d.join("jbox/*.txt"), into: d.clone(), replace: false }, false);
        assert!(matches!(r, StepResult::Refused(_)) && asked.len() == 1, "{r:?}");
        assert!(asked[0].contains(&s(&d.join("box"))), "the real folder: {asked:?}");
        let _ = fs::remove_dir_all(&d);
    }

    /// Naming a file is not always asking to lose it ("add milk to notes.txt", "copy notes.txt to box"): what was there
    /// goes to the Recycle Bin.
    #[test]
    fn a_replaced_file_is_never_lost() {
        let (mut t, d) = task("kept");
        t.approvals.asked = sc_core::rules::Asked("put notes.txt in box".into());
        let (notes, there, old) = (d.join("notes.txt"), d.join("box").join("notes.txt"), d.join("box").join("notes (old).txt"));
        let copy = FileOp::Copy { path: notes.clone(), into: d.join("box"), replace: true };
        let moved = FileOp::Move { path: notes.clone(), into: d.join("box"), replace: true };
        let write = FileOp::Write { path: there.clone(), text: "new".into(), append: false };
        for (n, op) in [copy, write, moved].into_iter().enumerate() {
            fs::write(&notes, "new").unwrap();
            fs::write(&there, "the person's").unwrap();
            assert_eq!(go(&mut t, n as u32 + 1, op.clone(), true).0, DONE, "{op:?}");
            assert_eq!(fs::read_to_string(&there).unwrap(), "new");
            assert_eq!(fs::read_dir(d.join("box")).unwrap().count(), 1, "nothing of ours is left beside it");
            assert_eq!(out_of_the_bin(&old), "the person's", "{op:?}");
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// What a test put in the person's own bin, taken out again.
    fn out_of_the_bin(p: &Path) -> String {
        crate::journal_undo::from_bin(p).unwrap();
        let text = fs::read_to_string(p).unwrap();
        fs::remove_file(p).unwrap();
        text
    }

    /// A full disk, a stick pulled out: a copy that breaks off in the middle leaves the file it was to replace whole.
    #[test]
    fn a_copy_that_breaks_off_replaces_nothing() {
        use windows::Win32::Foundation::HANDLE;
        let (mut t, d) = task("broken");
        t.approvals.asked = sc_core::rules::Asked("replace notes.txt in box".into());
        let (notes, there) = (d.join("notes.txt"), d.join("box").join("notes.txt"));
        let copy = FileOp::Copy { path: notes.clone(), into: d.join("box"), replace: true };
        fs::write(&notes, vec![b'n'; 8 << 20]).unwrap();
        fs::write(&there, "the person's").unwrap();
        let held = fs::File::open(&notes).unwrap();
        let h = HANDLE(std::os::windows::io::AsRawHandle::as_raw_handle(&held));
        unsafe { windows::Win32::Storage::FileSystem::LockFile(h, 7 << 20, 0, 1 << 20, 0) }.unwrap();
        assert_ne!(go(&mut t, 1, copy, true).0, DONE);
        assert_eq!(fs::read(&there).unwrap().len(), 12, "the old one is whole");
        assert_eq!(fs::read_dir(d.join("box")).unwrap().count(), 1);
        drop(held);
        let _ = fs::remove_dir_all(&d);
    }

    /// Asked to replace where nothing was: nothing is said to be kept, and "undo that" takes the copy or move back.
    #[test]
    fn a_replace_of_nothing_can_be_undone() {
        let (mut t, d) = task("nothing-there");
        t.approvals.asked = sc_core::rules::Asked("replace draft.txt in box".into());
        let (draft, there) = (d.join("draft.txt"), d.join("box").join("draft.txt"));
        let (path, into) = (draft.clone(), d.join("box"));
        let copy = FileOp::Copy { path: path.clone(), into: into.clone(), replace: true };
        for (n, op) in [copy, FileOp::Move { path, into, replace: true }].into_iter().enumerate() {
            assert_eq!(go(&mut t, n as u32 + 1, op.clone(), true).0, DONE, "{op:?}");
            let e = crate::journal_undo::pop().unwrap();
            assert!(!e.what.contains("(old)"), "{}", e.what);
            assert!(matches!(crate::journal_undo::bring_back(&e), Some(Ok(_))), "{e:?}");
            assert!(draft.is_file() && !there.exists(), "{op:?}");
        }
        assert_eq!(go(&mut t, 3, FileOp::Write { path: draft, text: "new".into(), append: false }, true).0, DONE);
        assert!(crate::journal_undo::pop().unwrap().what.contains("\"draft (old).txt\" in the Recycle Bin"));
        assert_eq!(out_of_the_bin(&d.join("draft (old).txt")), "first draft");
        let _ = fs::remove_dir_all(&d);
    }

    /// Everything under `d`, with what the files hold.
    fn all_in(d: &Path) -> Vec<(PathBuf, String)> {
        let each = |p: PathBuf| match p.is_dir() {
            true => [vec![(p.clone(), "folder".into())], all_in(&p)].concat(),
            false => vec![(p.clone(), fs::read_to_string(&p).unwrap_or("in use".into()))],
        };
        fs::read_dir(d).unwrap().flatten().flat_map(|e| each(e.path())).collect()
    }

    /// Folder onto folder, file onto folder and folder onto file, when the person named it: the new one is there, never
    /// mixed with the old one, and the old one is whole in the Recycle Bin.
    #[test]
    fn a_folder_is_replaced_and_kept_like_a_file() {
        let (mut t, d) = task("on-folder");
        t.approvals.asked = sc_core::rules::Asked("replace trip, trip.v2 and plain in box".into());
        let cases = [("trip", "trip (old)"), ("trip.v2", "trip.v2 (old)"), ("plain", "plain (old)")];
        for (n, (name, old)) in cases.into_iter().enumerate() {
            for replaced_by_move in [false, true] {
                let (path, into) = (d.join(name), d.join("box"));
                let _ = fs::remove_dir_all(&into);
                fs::create_dir(&into).unwrap();
                let _ = fs::remove_file(&path);
                // trip: both folders. trip.v2: a file onto a folder. plain: a folder onto a file.
                for (p, folder, text) in [(&path, n != 1, "new"), (&into.join(name), n != 2, "mine")] {
                    match folder {
                        true => (fs::create_dir_all(p.join("in")).unwrap(), fs::write(p.join("in").join(text), text).unwrap()).1,
                        false => fs::write(p, text).unwrap(),
                    }
                }
                let (new, mine) = (what(&path), what(&into.join(name)));
                let op = match replaced_by_move {
                    false => FileOp::Copy { path: path.clone(), into: into.clone(), replace: true },
                    true => FileOp::Move { path: path.clone(), into: into.clone(), replace: true },
                };
                assert_eq!(go(&mut t, (2 * n) as u32 + 1 + u32::from(replaced_by_move), op.clone(), true).0, DONE, "{op:?}");
                assert_eq!((what(&into.join(name)), path.exists()), (new, !replaced_by_move), "{op:?}");
                assert_eq!(fs::read_dir(&into).unwrap().count(), 1, "nothing of ours is left beside it");
                let undo = crate::journal_undo::pop().unwrap();
                assert!(undo.what.contains("(old)"), "{undo:?}");
                assert!(
                    matches!(crate::journal_undo::bring_back(&undo), Some(Err((why, _))) if why.contains("cannot be undone"))
                );
                crate::journal_undo::from_bin(&into.join(old)).unwrap();
                assert_eq!(what(&into.join(old)), mine, "{op:?}");
                let _ = fs::remove_dir_all(into.join(old));
                let _ = fs::remove_file(into.join(old));
            }
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// A file's text, or what a folder holds.
    fn what(p: &Path) -> Vec<(PathBuf, String)> {
        if p.is_file() {
            return vec![(PathBuf::new(), fs::read_to_string(p).unwrap())];
        }
        all_in(p).into_iter().map(|(f, t)| (f.strip_prefix(p).unwrap().to_path_buf(), t)).collect()
    }

    /// Not named by the person, a link, a text written onto a folder, a folder in use, or one that holds what is
    /// copied over it: nothing changes.
    #[test]
    fn what_must_not_be_replaced_stays_whole() {
        let (mut t, d) = task("stays");
        let (path, into) = (d.join("trip"), d.join("box"));
        for f in ["trip", "box/trip", "box/trip/trip", "elsewhere"] {
            fs::create_dir_all(d.join(f)).unwrap();
            fs::write(d.join(f).join("a.txt"), f).unwrap();
        }
        let copy = |path: &Path| FileOp::Copy { path: path.into(), into: into.clone(), replace: true };
        let mut n = 0;
        let mut stays = |t: &mut Task, op: FileOp, says: &str| {
            let before = all_in(&d);
            n += 1;
            let r = go(t, n, op, true).0;
            assert!(matches!(&r, StepResult::DidNotHappen(why) if why.contains(says)), "{says}: {r:?}");
            assert_eq!(all_in(&d), before, "{says}");
        };
        t.approvals.asked = sc_core::rules::Asked("tidy up".into());
        stays(&mut t, copy(&path), "already exists");
        t.approvals.asked = sc_core::rules::Asked("replace the folder trip in box".into());
        stays(&mut t, FileOp::Write { path: path.clone(), text: "x".into(), append: false }, "is a folder");
        stays(&mut t, copy(&into.join("trip").join("trip")), "holds");
        let mut shut = fs::OpenOptions::new();
        std::os::windows::fs::OpenOptionsExt::share_mode(shut.read(true), 0);
        let open = shut.open(into.join("trip").join("a.txt")).unwrap();
        for op in [copy(&path), FileOp::Move { path: path.clone(), into: into.clone(), replace: true }] {
            n += 1;
            let r = go(&mut t, n, op, true).0;
            assert!(matches!(r, StepResult::DidNotHappen(_)), "{r:?}");
        }
        drop(open);
        assert_eq!(fs::read_dir(&into).unwrap().count(), 1, "nothing of ours is left beside it");
        assert!(path.join("a.txt").is_file() && into.join("trip").join("a.txt").is_file());
        // The new one is gone in the middle: the old one has its name again.
        assert!(swap_in(&d.join("no such"), &into.join("trip")).is_err());
        assert!(into.join("trip").join("a.txt").is_file() && fs::read_dir(&into).unwrap().count() == 1);
        // A junction there leads somewhere else.
        fs::remove_dir_all(into.join("trip")).unwrap();
        let mut mk = std::process::Command::new("cmd");
        mk.args(["/c", "mklink", "/J"]).arg(into.join("trip")).arg(d.join("elsewhere"));
        assert!(mk.output().unwrap().status.success());
        n += 1;
        let r = go(&mut t, n, copy(&path), true).0;
        assert!(matches!(&r, StepResult::DidNotHappen(why) if why.contains("is a link")), "{r:?}");
        assert!(d.join("elsewhere").join("a.txt").is_file());
        fs::remove_dir(into.join("trip")).unwrap();
        let _ = fs::remove_dir_all(&d);
    }

    /// Open in another program, or in the cloud and not to be had: both files stay as they were, and nothing of ours.
    #[test]
    fn a_file_in_use_is_not_replaced_and_nothing_is_lost() {
        use std::os::windows::fs::OpenOptionsExt;
        let (mut t, d) = task("in-use");
        t.approvals.asked = sc_core::rules::Asked("replace notes.txt in box".into());
        let (notes, there) = (d.join("notes.txt"), d.join("box").join("notes.txt"));
        fs::write(&notes, "new").unwrap();
        fs::write(&there, "the person's").unwrap();
        let before = all_in(&d);
        let into = d.join("box");
        let ops = [
            FileOp::Copy { path: notes.clone(), into: into.clone(), replace: true },
            FileOp::Move { path: notes.clone(), into, replace: true },
            FileOp::Write { path: there.clone(), text: "new".into(), append: false },
        ];
        // The one to be replaced in use, then the new one; first not shared at all, then to read only, as Word does.
        for (n, (held, share)) in [(&there, 0), (&there, 1), (&notes, 0)].into_iter().enumerate() {
            for (i, op) in ops.iter().enumerate().filter(|(i, _)| *held == there || *i < 2) {
                let open = fs::OpenOptions::new().read(true).share_mode(share).open(held).unwrap();
                let r = go(&mut t, (3 * n + i) as u32 + 1, op.clone(), true).0;
                drop(open);
                assert!(matches!(r, StepResult::DidNotHappen(_)), "{op:?}: {r:?}");
                assert_eq!(all_in(&d), before, "{op:?}");
            }
        }
        let _ = fs::remove_dir_all(&d);
    }

    /// SEC-011: a file that is there is replaced only when the person named it or said replace, and a failed write
    /// keeps the old file whole.
    #[test]
    fn an_existing_file_is_replaced_only_when_named() {
        use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
        let (mut t, d) = task("replace");
        let notes = d.join("notes.txt");
        fs::write(&notes, "old").unwrap();
        fs::write(d.join("box/notes.txt"), "new").unwrap();
        let write = || FileOp::Write { path: notes.clone(), text: "new".into(), append: false };
        t.approvals.asked = sc_core::rules::Asked("tidy up my folder".into());
        let tries = [
            write(),
            FileOp::Copy { path: d.join("box/notes.txt"), into: d.clone(), replace: true },
            FileOp::Move { path: d.join("box/notes.txt"), into: d.clone(), replace: true },
        ];
        for (n, op) in tries.into_iter().enumerate() {
            let (r, _) = go(&mut t, n as u32 + 1, op.clone(), true);
            assert!(matches!(&r, StepResult::DidNotHappen(w) if w.contains("name")), "{op:?}: {r:?}");
            assert_eq!(fs::read_to_string(&notes).unwrap(), "old");
        }
        t.approvals.asked = sc_core::rules::Asked("write new in notes.txt".into());
        // Open without delete sharing: the swap fails, a write in place would not.
        let held = fs::OpenOptions::new().read(true).share_mode(1 | 2).open(&notes).unwrap();
        assert_ne!(go(&mut t, 4, write(), true).0, DONE);
        assert_eq!(fs::read_to_string(&notes).unwrap(), "old", "a failed write keeps the old file");
        // r31b2: the swap keeps the file's creation time and attributes, and a file of the person's next to it stays.
        let hidden = |p: &Path| fs::metadata(p).unwrap().file_attributes() & 2 != 0;
        let mut meta = fs::metadata(&notes).unwrap();
        std::process::Command::new("attrib").arg("+h").arg(&notes).status().unwrap();
        assert!(hidden(&notes));
        let created = meta.created().unwrap();
        fs::write(d.join("notes.txt.sc-new"), "mine").unwrap();
        fs::write(d.join("notes.txt.0.sc-new"), "mine too").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(50));
        drop(held);
        assert_eq!(go(&mut t, 5, write(), true).0, DONE);
        assert_eq!(fs::read_to_string(&notes).unwrap(), "new");
        meta = fs::metadata(&notes).unwrap();
        assert_eq!(meta.created().unwrap(), created, "creation time kept");
        assert!(hidden(&notes), "hidden kept");
        assert_eq!(fs::read_to_string(d.join("notes.txt.sc-new")).unwrap(), "mine");
        assert_eq!(fs::read_to_string(d.join("notes.txt.0.sc-new")).unwrap(), "mine too");
        assert_eq!(out_of_the_bin(&d.join("notes (old).txt")), "old");
        assert!(!d.join("notes.txt.1.sc-new").exists(), "our own new file is gone after the swap");
        let _ = fs::remove_dir_all(&d);
    }

    /// FUNC-004: a folder copy that skips a link inside says which, and is not told as checked.
    #[test]
    fn a_folder_copy_names_the_links_it_skipped() {
        let (mut t, d) = task("skip");
        fs::create_dir(d.join("trip")).unwrap();
        fs::write(d.join("trip/a.txt"), "a").unwrap();
        link(&d.join("trip").join("way"), &d.join("box"), true);
        let (r, _) = go(&mut t, 1, FileOp::Copy { path: d.join("trip"), into: d.join("box"), replace: false }, true);
        let way = d.join("trip").join("way").display().to_string();
        assert!(matches!(&r, StepResult::Unknown(w) if w.contains(&way)), "{r:?}");
        assert!(d.join("box/trip/a.txt").is_file());
        let _ = fs::remove_dir_all(&d);
    }

    /// A link to a folder: a symbolic link, or a junction when making one needs a privilege.
    fn link(at: &Path, to: &Path, junction: bool) {
        if junction || std::os::windows::fs::symlink_dir(to, at).is_err() {
            let ok = std::process::Command::new("cmd").arg("/c").arg("mklink").arg("/J").arg(at).arg(to).output().unwrap();
            assert!(ok.status.success(), "no junction: {}", String::from_utf8_lossy(&ok.stderr));
        }
    }

    /// Review 13 #2: a link is acted on as the link itself, never its target.
    #[test]
    fn links_are_moved_and_deleted_as_links() {
        for junction in [false, true] {
            links_as_links(junction);
        }
    }
    fn links_as_links(junction: bool) {
        let (mut t, d) = task(if junction { "junction" } else { "symlink" });
        fs::create_dir(d.join("real")).unwrap();
        fs::write(d.join("real/keep.txt"), "keep").unwrap();
        link(&d.join("link"), &d.join("real"), junction);
        assert_eq!(go(&mut t, 1, FileOp::Move { path: d.join("link"), into: d.join("box"), replace: false }, false).0, DONE);
        assert!(fs::symlink_metadata(d.join("box/link")).unwrap().file_type().is_symlink(), "the link itself moved");
        assert!(fs::symlink_metadata(d.join("link")).is_err() && d.join("real/keep.txt").is_file(), "the target stayed");
        let (r, asked) = go(&mut t, 2, FileOp::Recycle { path: d.join("box/link"), permanent: false }, true);
        assert_eq!((r, asked.len()), (DONE, 1));
        assert!(fs::symlink_metadata(d.join("box/link")).is_err(), "the link is gone");
        assert_eq!(fs::read_to_string(d.join("real/keep.txt")).unwrap(), "keep", "the target is untouched");
        let (r, _) = go(&mut t, 3, FileOp::Rename { path: d.join("real"), to: "same".into() }, false);
        assert_eq!(r, DONE, "the target is still a plain folder");
        let _ = fs::remove_dir_all(&d);
    }
}
