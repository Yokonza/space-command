//! The clipboard, used for a moment and given back exactly as it was: every format on it, byte for byte (r36o).

use super::{Allowed, Cut, keys};
use std::sync::atomic::{AtomicU64, Ordering::SeqCst};
use std::thread::sleep;
use std::time::{Duration, Instant};
use windows::ApplicationModel::DataTransfer::{Clipboard, ClipboardHistoryItem};
use windows::Win32::Foundation::{GlobalFree, HANDLE, HGLOBAL};
use windows::Win32::Graphics::Gdi::{CopyEnhMetaFileW, DeleteEnhMetaFile, HENHMETAFILE};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalSize, GlobalUnlock};
use windows::core::{HSTRING, w};

const TEXT: u32 = 13;
const METAFILE: u32 = 14;
/// More than this is not copied: the clipboard is then left alone.
const MOST: usize = 512 << 20;

struct Open;
impl Open {
    fn new() -> Option<Self> {
        // Another program may hold it for a moment.
        for _ in 0..10 {
            if unsafe { OpenClipboard(None) }.is_ok() {
                return Some(Open);
            }
            sleep(Duration::from_millis(5));
        }
        None
    }
}
impl Drop for Open {
    fn drop(&mut self) {
        let _ = unsafe { CloseClipboard() };
    }
}

/// One format's data, a copy of our own.
enum Data {
    Bytes(Vec<u8>),
    Drawing(HENHMETAFILE),
}
struct Kept {
    format: u32,
    data: Data,
}
// A drawing's handle belongs to the process, not to a thread.
unsafe impl Send for Kept {}
impl Drop for Kept {
    fn drop(&mut self) {
        if let Data::Drawing(d) = self.data {
            let _ = unsafe { DeleteEnhMetaFile(Some(d)) };
        }
    }
}

/// Memory the clipboard can take.
fn memory(bytes: &[u8]) -> Option<HGLOBAL> {
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, bytes.len().max(1)).ok()?;
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() {
            let _ = GlobalFree(Some(mem));
            return None;
        }
        std::ptr::copy_nonoverlapping(bytes.as_ptr(), p, bytes.len());
        let _ = GlobalUnlock(mem);
        Some(mem)
    }
}

/// The bytes of a format on the open clipboard.
fn bytes(format: u32) -> Option<Vec<u8>> {
    unsafe {
        let mem = HGLOBAL(GetClipboardData(format).ok()?.0);
        let n = GlobalSize(mem);
        let p = GlobalLock(mem) as *const u8;
        if p.is_null() || n > MOST {
            return None;
        }
        let v = std::slice::from_raw_parts(p, n).to_vec();
        let _ = GlobalUnlock(mem);
        Some(v)
    }
}

/// The clipboard must be open. Windows owns `mem` only when this succeeds.
fn place(format: u32, mem: HGLOBAL) -> bool {
    let ok = unsafe { SetClipboardData(format, Some(HANDLE(mem.0))) }.is_ok();
    if !ok {
        let _ = unsafe { GlobalFree(Some(mem)) };
    }
    ok
}

/// Everything on the open clipboard, in its order. None: something on it cannot be copied, so it must stay untouched.
fn all() -> Option<Vec<Kept>> {
    // A live object of another program ("DataObject" is its window): its data is all here, the object itself ends when
    // the clipboard changes, so it goes back as Windows leaves it when that program closes: with no window.
    let live = unsafe { RegisterClipboardFormatW(w!("DataObject")) };
    let quiet = markers();
    let mut formats = vec![];
    let mut f = 0;
    loop {
        f = unsafe { EnumClipboardFormats(f) };
        if f == 0 {
            break;
        }
        formats.push(f);
    }
    let has = |f: u32| formats.contains(&f);
    let (mut out, mut total) = (vec![], 0);
    for &format in &formats {
        let data = match format {
            // Windows makes these again from the picture, the text or the drawing beside them.
            2 | 9 if has(8) || has(17) => continue,
            3 if has(METAFILE) => continue,
            METAFILE => {
                let copy = unsafe { CopyEnhMetaFileW(HENHMETAFILE(GetClipboardData(format).ok()?.0), None) };
                (!copy.is_invalid()).then_some(Data::Drawing(copy))?
            }
            // Handles only their owner understands.
            2 | 3 | 9 | 0x80..=0x8E | 0x200..=0x3FF => return None,
            f if quiet.contains(&f) => continue,
            _ if format == live => Data::Bytes(vec![0; bytes(format)?.len()]),
            _ => Data::Bytes(bytes(format)?),
        };
        total += if let Data::Bytes(b) = &data { b.len() } else { 0 };
        out.push(Kept { format, data });
        if total > MOST {
            return None;
        }
    }
    Some(out)
}

/// Says "not for the clipboard's history, not for other devices": Windows' three markers.
fn markers() -> [u32; 3] {
    let name = |s| unsafe { RegisterClipboardFormatW(s) };
    [
        name(w!("ExcludeClipboardContentFromMonitorProcessing")),
        name(w!("CanIncludeInClipboardHistory")),
        name(w!("CanUploadToCloudClipboard")),
    ]
}

/// The clipboard must be open and ours. The person's own content was in the history already when they copied it.
fn quiet() {
    for m in markers() {
        memory(&[0; 4]).map(|z| place(m, z));
    }
}

/// The clipboard must be open and empty.
fn put_all(kept: &mut [Kept]) {
    quiet();
    for k in kept {
        match &mut k.data {
            Data::Bytes(b) => _ = memory(b).map(|m| place(k.format, m)),
            Data::Drawing(d) => {
                if unsafe { SetClipboardData(k.format, Some(HANDLE(d.0))) }.is_ok() {
                    // Windows owns it now.
                    k.data = Data::Bytes(vec![]);
                }
            }
        }
    }
}

fn read_text() -> Option<String> {
    let b = bytes(TEXT)?;
    let units: Vec<u16> = b.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes(*c)).take_while(|&u| u != 0).collect();
    Some(String::from_utf16_lossy(&units))
}

/// For checks: the text on the clipboard now.
pub fn clipboard_text() -> Option<String> {
    let _open = Open::new()?;
    read_text()
}

/// The clipboard as it was. Put back only if nobody copied anything new meanwhile (B7).
pub struct Restore {
    old: Vec<Kept>,
    ours: u32,
    since: Instant,
}

impl Restore {
    /// What is on it now, saved; nothing changes yet.
    pub fn save() -> Option<Self> {
        let _open = Open::new()?;
        Some(Self { old: all()?, ours: unsafe { GetClipboardSequenceNumber() }, since: Instant::now() })
    }

    /// The new text is ready before the clipboard is emptied; if placing it fails, the old goes back at once (review 2).
    pub(super) fn put(text: &str) -> Option<Self> {
        let units: Vec<u8> = text.replace('\n', "\r\n").encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect();
        USE.fetch_add(1, SeqCst);
        let mut saved = Self::save()?;
        // 0 until ours is on it: dropped before that, nothing is put back.
        let before = std::mem::take(&mut saved.ours);
        let mem = memory(&units)?;
        let open =
            Open::new().filter(|_| unsafe { GetClipboardSequenceNumber() } == before && unsafe { EmptyClipboard() }.is_ok());
        let Some(open) = open else {
            let _ = unsafe { GlobalFree(Some(mem)) };
            return None;
        };
        if !place(TEXT, mem) {
            put_all(&mut saved.old);
            return None;
        }
        quiet();
        drop(open);
        saved.ours = unsafe { GetClipboardSequenceNumber() };
        saved.since = Instant::now();
        Some(saved)
    }
}

impl Drop for Restore {
    fn drop(&mut self) {
        if self.ours == 0 {
            return;
        }
        // Gives a slow app time to read the clipboard first.
        if let Some(rest) = Duration::from_millis(300).checked_sub(self.since.elapsed()) {
            sleep(rest);
        }
        // A clipboard manager may be reading our text: up to a second, or the person's own content is lost (r39k).
        let Some(_open) = (0..20).find_map(|_| Open::new()) else { return };
        if unsafe { GetClipboardSequenceNumber() } == self.ours && unsafe { EmptyClipboard() }.is_ok() {
            put_all(&mut self.old);
        }
    }
}

/// How long a slow program's copy is still looked for after the person got their answer.
const LATE: Duration = Duration::from_secs(8);
/// The use of the clipboard that counts now: an older one still waiting for its copy gives up.
static USE: AtomicU64 = AtomicU64::new(0);

fn number() -> u32 {
    unsafe { GetClipboardSequenceNumber() }
}

/// The copy key was pressed in a program: what was on the clipboard goes back once its copy came.
struct Copying {
    saved: Restore,
    before: u32,
    process: u32,
    pressed: u64,
    turn: u64,
}

impl Copying {
    fn new(window: u64) -> Option<Self> {
        let mut saved = Restore::save()?;
        // 0 until the copy is there: dropped before that, nothing is put back.
        let before = std::mem::take(&mut saved.ours);
        let (process, pressed) = (crate::reader::window_process(window), crate::hooks::person_pressed());
        Some(Self { saved, before, process, pressed, turn: USE.fetch_add(1, SeqCst) + 1 })
    }

    /// The copy is this program's and the person pressed nothing since: never something they copied meanwhile. Windows
    /// may not know whose it is: that is enough only right after our own key.
    fn ours(&self, late: bool) -> bool {
        let owner = unsafe { GetClipboardOwner() }.map_or(0, |w| crate::reader::window_process(w.0 as u64));
        (owner == self.process || (owner == 0 && !late))
            && self.pressed == crate::hooks::person_pressed()
            && self.turn == USE.load(SeqCst)
    }

    /// What came of the copy key; the clipboard is as it was when it was our copy. Err: no copy yet. `late`: the person
    /// has their answer already.
    fn text(mut self, limit: Duration, late: bool) -> Result<Copy, Self> {
        let until = Instant::now() + limit;
        while number() == self.before {
            if Instant::now() > until || self.turn != USE.load(SeqCst) {
                return Err(self);
            }
            sleep(Duration::from_millis(10));
        }
        // A program puts its formats on it one after another.
        sleep(Duration::from_millis(30));
        let now = number();
        if !self.ours(late) {
            return Ok(Copy::NotOurs);
        }
        let copy = match kept_private() {
            // Emptied on purpose, by the program or a password manager: nothing goes back over that.
            None => return Ok(Copy::NotOurs),
            Some(true) => Copy::Private,
            Some(false) => clipboard_text().map_or(Copy::NotOurs, Copy::Text),
        };
        (self.saved.ours, self.saved.since) = (now, Instant::now() - Duration::from_secs(1));
        Ok(copy)
    }
}

/// Does the clipboard say its content is not for the history or for watchers, as password managers do? None: it is
/// empty.
fn kept_private() -> Option<bool> {
    let _open = Open::new()?;
    if unsafe { CountClipboardFormats() } == 0 {
        return None;
    }
    let [watchers, history, _] = markers();
    let has = |f| unsafe { IsClipboardFormatAvailable(f) }.is_ok();
    Some(has(watchers) || (has(history) && bytes(history).is_none_or(|b| b.starts_with(&[0; 4]))))
}

/// What the copy key brought.
#[derive(Debug, PartialEq, Clone)]
enum Copy {
    Text(String),
    /// Marked by its program as not for others: a password manager's.
    Private,
    /// The clipboard changed, but not by our key, or it was emptied: it stays as it is.
    NotOurs,
}

/// The marked text of a program that gives it no other way: copied, read, and the clipboard is as it was again.
/// Ctrl+Insert, never Ctrl+C: in a terminal that ends what runs there. Ok(None): nothing was marked.
pub fn copied(window: u64, allowed: Allowed) -> Result<Option<String>, Cut> {
    let old = history();
    let Some(wait) = Copying::new(window) else {
        return Err(Cut::Failed("what is on your clipboard cannot be put back exactly, so I did not use it".into()));
    };
    keys("ctrl+insert", allowed)?;
    let got = wait.text(Duration::from_millis(500), false);
    let answer = match &got {
        Ok(Copy::Text(t)) => Ok(Some(t.clone())),
        Ok(Copy::Private) => Err(Cut::Failed("That program keeps its text private, so I did not read it".into())),
        _ => Ok(None),
    };
    std::thread::spawn(move || {
        // Nothing yet: a slow program may copy later, over what the person has there.
        let came = got.or_else(|wait| wait.text(LATE, true));
        if let (Some(old), Ok(Copy::Text(t))) = (old, came) {
            forget(&old, &t);
        }
    });
    answer
}

/// The ids in Windows' clipboard history, never the contents. None: the person has it off, or Windows does not say.
fn history() -> Option<Vec<HSTRING>> {
    let _ = crate::com();
    Clipboard::IsHistoryEnabled().ok().filter(|on| *on)?;
    let all = Clipboard::GetHistoryItemsAsync().ok()?.join().ok()?.Items().ok()?;
    Some(all.into_iter().filter_map(|i| i.Id().ok()).collect())
}

/// Takes the one entry our copy made out of the history: new since `old`, and with exactly this text.
fn forget(old: &[HSTRING], text: &str) {
    let _ = crate::com();
    let one = |t: &str| t.replace("\r\n", "\n");
    let is_it = |i: &ClipboardHistoryItem| -> windows::core::Result<bool> {
        Ok(!old.contains(&i.Id()?) && one(&i.Content()?.GetTextAsync()?.join()?.to_string_lossy()) == one(text))
    };
    for _ in 0..10 {
        sleep(Duration::from_millis(200));
        let all = Clipboard::GetHistoryItemsAsync().and_then(|a| a.join()).and_then(|r| r.Items());
        let Some(i) = all.ok().and_then(|a| a.into_iter().find(|i| is_it(i).unwrap_or(false))) else { continue };
        let _ = Clipboard::DeleteItemFromHistory(&i);
        return;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows::Win32::Foundation::HWND;
    use windows::Win32::System::StationsAndDesktops::*;
    use windows::Win32::UI::WindowsAndMessaging::*;

    /// A clipboard belongs to a window station, so a test runs once more in a process with a station of its own: the
    /// person's clipboard is never touched. True there; false in the first process, which only looks at how it ended.
    fn own_clipboard(test: &str) -> bool {
        const HERE: &str = "SC_OWN_CLIPBOARD";
        if std::env::var_os(HERE).is_none() {
            // Windows names the station by the sign-in, so two tests at once would share one clipboard: they take turns.
            let turn = std::fs::File::create(std::env::temp_dir().join("sc-own-clipboard.lock")).unwrap();
            turn.lock().unwrap();
            let mut c = std::process::Command::new(std::env::current_exe().unwrap());
            c.args(["--exact", "--nocapture", &format!("input::clipboard::tests::{test}")]).env(HERE, "1");
            let o = c.output().unwrap();
            assert!(o.status.success(), "{}{}", String::from_utf8_lossy(&o.stdout), String::from_utf8_lossy(&o.stderr));
            return false;
        }
        unsafe {
            let station = CreateWindowStationW(None, 0, 0x37F, None).unwrap();
            SetProcessWindowStation(station).unwrap();
            // GENERIC_ALL: the windows of this test live on it.
            let desk = CreateDesktopW(w!("test"), None, None, Default::default(), 0x1000_0000, None).unwrap();
            SetThreadDesktop(desk).unwrap();
        }
        true
    }

    /// Puts `set` on the clipboard as a program with a window does, or (0) one Windows does not know the owner of.
    fn set_all(owner: HWND, set: &[(u32, Vec<u8>)]) {
        unsafe { OpenClipboard((!owner.is_invalid()).then_some(owner)) }.unwrap();
        unsafe { EmptyClipboard() }.unwrap();
        set.iter().for_each(|(f, b)| assert!(place(*f, memory(b).unwrap())));
        unsafe { CloseClipboard() }.unwrap();
    }
    fn words(t: &str) -> Vec<(u32, Vec<u8>)> {
        vec![(TEXT, t.encode_utf16().chain([0]).flat_map(u16::to_le_bytes).collect())]
    }
    fn window() -> HWND {
        unsafe {
            CreateWindowExW(
                Default::default(),
                w!("STATIC"),
                None,
                Default::default(),
                0,
                0,
                0,
                0,
                Some(HWND_MESSAGE),
                None,
                None,
                None,
            )
        }
        .unwrap()
    }
    fn name(s: windows::core::PCWSTR) -> u32 {
        unsafe { RegisterClipboardFormatW(s) }
    }

    /// Every format and its bytes, without our three markers, in one order: Windows lists what it makes itself last.
    fn theirs() -> Vec<(u32, Vec<u8>)> {
        let _open = Open::new().unwrap();
        let (mut out, mut f) = (vec![], 0);
        loop {
            f = unsafe { EnumClipboardFormats(f) };
            match f {
                0 => break,
                2 | 3 | 9 | METAFILE => out.push((f, vec![])),
                f if markers().contains(&f) => {}
                _ => out.push((f, bytes(f).unwrap_or_default())),
            }
        }
        out.sort();
        out
    }
    fn marked_quiet() -> bool {
        let _open = Open::new().unwrap();
        markers().iter().all(|m| bytes(*m).is_some_and(|b| b.starts_with(&[0; 4])))
    }

    /// A picture, files and bold text on the clipboard are there again after a paste, every format byte for byte, and
    /// marked not to enter the clipboard's history again.
    #[test]
    fn a_picture_and_files_come_back_exactly() {
        if !own_clipboard("a_picture_and_files_come_back_exactly") {
            return;
        }
        let mut dib = vec![40u8, 0, 0, 0, 2, 0, 0, 0, 2, 0, 0, 0, 1, 0, 32, 0];
        dib.resize(40, 0);
        dib.extend((0..16).map(|i| i * 9));
        // DROPFILES: where the list begins, wide characters, then the paths, each ended by a zero, and one more.
        let mut files = vec![20u8, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 0, 1, 0, 0, 0];
        files.extend("C:\\Windows\\win.ini\0C:\\Windows\\notepad.exe\0\0".encode_utf16().flat_map(u16::to_le_bytes));
        let html = b"Version:0.9\r\n<b>bold</b>".to_vec();
        let sets = [
            vec![(8, dib), (name(w!("PNG")), vec![137, 80, 78, 71])],
            vec![(15, files), (name(w!("Preferred DropEffect")), vec![5, 0, 0, 0])],
            [vec![(name(w!("HTML Format")), html)], words("bold")].concat(),
            vec![],
        ];
        for set in sets {
            set_all(window(), &set);
            let before = theirs();
            let r = Restore::put("pasted\ntext");
            assert_eq!(clipboard_text().as_deref(), Some("pasted\r\ntext"));
            assert!(marked_quiet(), "what we paste is not for the history either");
            drop(r);
            assert_eq!(theirs(), before, "{:?}", set.iter().map(|s| s.0).collect::<Vec<_>>());
            assert!(marked_quiet());
        }
    }

    /// r39k: a clipboard manager reads our text just as the person's content is to go back.
    #[test]
    fn it_comes_back_though_another_program_holds_the_clipboard() {
        if !own_clipboard("it_comes_back_though_another_program_holds_the_clipboard") {
            return;
        }
        set_all(window(), &words("the person's"));
        let r = Restore::put("ours");
        let manager = window().0 as usize;
        let (tell, told) = std::sync::mpsc::channel();
        let held = std::thread::spawn(move || {
            unsafe { OpenClipboard(Some(HWND(manager as *mut _))) }.unwrap();
            tell.send(()).unwrap();
            sleep(Duration::from_millis(700));
            unsafe { CloseClipboard() }.unwrap();
        });
        told.recv().unwrap();
        drop(r);
        held.join().unwrap();
        assert_eq!(clipboard_text().as_deref(), Some("the person's"));
    }

    /// Whose copy it was (security review): the program we pressed the copy key in, seen as that; an unknown owner only
    /// right after the key; what the person copied, an emptied clipboard and private text stay as they are.
    #[test]
    fn only_that_programs_copy_is_read_and_taken_away() {
        if !own_clipboard("only_that_programs_copy_is_read_and_taken_away") {
            return;
        }
        let (me, none) = (window(), HWND::default());
        let private = [words("secret"), vec![(markers()[0], vec![0; 4])]].concat();
        let no_history = [words("secret"), vec![(markers()[1], vec![0; 4])]].concat();
        let history = [words("open"), vec![(markers()[1], vec![1, 0, 0, 0])]].concat();
        let mine = std::process::id();
        struct Row<'a>(&'a str, bool, HWND, u32, bool, Vec<(u32, Vec<u8>)>, Copy, Option<&'a str>);
        let text = |t: &str| Copy::Text(t.into());
        let rows = [
            // late, owner, the program asked, the person pressed something: what came of it, what is there then.
            Row("the copy", false, me, mine, false, words("new"), text("new"), Some("the person's")),
            Row(
                "an unknown owner right after the key",
                false,
                none,
                mine,
                false,
                words("new"),
                text("new"),
                Some("the person's"),
            ),
            Row("a late copy", true, me, mine, false, words("new"), text("new"), Some("the person's")),
            Row("a late unknown owner", true, none, mine, false, words("new"), Copy::NotOurs, Some("new")),
            Row("another program", false, me, mine + 1, false, words("new"), Copy::NotOurs, Some("new")),
            Row("the person copied", true, me, mine, true, words("new"), Copy::NotOurs, Some("new")),
            Row("emptied on purpose", false, me, mine, false, vec![], Copy::NotOurs, None),
            Row("emptied late", true, me, mine, false, vec![], Copy::NotOurs, None),
            Row("private text", false, me, mine, false, private, Copy::Private, Some("the person's")),
            Row("not for the history", false, me, mine, false, no_history, Copy::Private, Some("the person's")),
            Row("said to be for the history", false, me, mine, false, history, text("open"), Some("the person's")),
        ];
        let mut bad = vec![];
        for Row(what, late, owner, process, pressed, set, want, left) in rows {
            set_all(none, &words("the person's"));
            let mut wait = Copying::new(0).unwrap();
            wait.process = process;
            if late {
                wait = match wait.text(Duration::from_millis(20), false) {
                    Err(w) => w,
                    Ok(c) => panic!("nothing was copied yet: {c:?}"),
                };
            }
            if pressed {
                crate::hooks::press_for_tests();
            }
            set_all(owner, &set);
            let got = wait.text(Duration::from_secs(2), late).ok();
            let now = clipboard_text();
            if got.as_ref() != Some(&want) || now.as_deref() != left {
                bad.push(format!("{what}: {got:?}, then {now:?}"));
            }
        }
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }
}
