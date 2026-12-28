//! Pages we open ourselves (idea 7): Edge in its own profile folder, in a window that never comes to the front,
//! driven through a DevTools pipe (`--remote-debugging-pipe`: no network port, no network library). Reads and
//! steps go through the page's DOM, so the person's front window and pointer stay theirs. The person's own Edge and
//! its sign-ins are never touched. Steps keep every Hands guard: rules, approval, journal and a fresh read as proof.

use crate::act::{Ask, Did, Task};
use crate::reader::{Place, Where};
use sc_core::approval::Gate;
use sc_core::protocol::{Found, Item, Target};
use sc_core::result::{Proof, StepResult};
use sc_core::rules::{Rule, needs, rule};
use sc_core::step::{Action, Expect, Kind, Seen, Step};
use serde_json::{Value, json};
use std::fs::File;
use std::io::{self, BufRead, BufReader, Write};
use std::os::windows::io::FromRawHandle;
use std::path::Path;
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Mutex, MutexGuard};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::*;
use windows::Win32::Security::SECURITY_ATTRIBUTES;
use windows::Win32::System::Pipes::CreatePipe;
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR};

const LIMIT: Duration = Duration::from_secs(5);

struct Page {
    window: u64,
    process: HANDLE,
    to: File,
    from: Receiver<Value>,
    id: u64,
    session: String,
    /// The last read the person's AI got: its number and controls. Step numbers refer to it.
    last: (u64, Vec<Item>),
    /// Each control of that read as the page described it, purpose included: what a step was approved on.
    marks: Vec<Value>,
    /// Its own profile folder while it is open: a second Edge on a profile in use hands its page to the first and
    /// leaves, and our pipe to it dies (r32f). 0 is `pages`, then `pages-1` and so on.
    slot: usize,
}

// SAFETY: the process handle is only used under the PAGES lock.
unsafe impl Send for Page {}

static PAGES: Mutex<Vec<Page>> = Mutex::new(vec![]);

fn pages() -> MutexGuard<'static, Vec<Page>> {
    PAGES.lock().unwrap_or_else(|p| p.into_inner())
}

/// A window of a page we opened.
pub fn owns(window: u64) -> bool {
    pages().iter().any(|p| p.window == window)
}

fn edge() -> Option<std::path::PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| Path::new(&d).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|p| p.exists())
}

/// Only links: web addresses and local files (the board's pages).
pub fn may_open(url: &str) -> bool {
    let l = url.to_ascii_lowercase();
    ["https://", "http://", "file:///"].iter().any(|s| l.starts_with(s)) && !url.contains(['"', '\n', '\r'])
}

/// The C runtime's way to hand a child more than three files (`lpReserved2`): Edge reads its commands from file 3
/// and writes answers to file 4.
fn crt_files(read: HANDLE, write: HANDLE) -> Vec<u8> {
    const OPEN_PIPE: u8 = 0x01 | 0x08;
    let mut b = 5u32.to_le_bytes().to_vec();
    b.extend([0, 0, 0, OPEN_PIPE, OPEN_PIPE]);
    for h in [INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, INVALID_HANDLE_VALUE, read, write] {
        b.extend((h.0 as usize).to_le_bytes());
    }
    b
}

/// Opens `url` in our own Edge and returns its window, which is not brought to the front.
pub fn open(url: &str, data: &Path) -> Result<u64, String> {
    if !may_open(url) {
        return Err("only web addresses and local pages can be opened".into());
    }
    let exe = edge().ok_or("Microsoft Edge is not installed")?;
    let kept = unsafe { GetForegroundWindow() };
    let used: Vec<usize> = {
        let mut ps = pages();
        // A page whose Edge ended (the person closed its window) gives its folder back: `pages` keeps their sign-ins.
        ps.retain(|p| {
            let alive = unsafe { WaitForSingleObject(p.process, 0) } != WAIT_OBJECT_0;
            if !alive {
                let _ = unsafe { CloseHandle(p.process) };
            }
            alive
        });
        ps.iter().map(|p| p.slot).collect()
    };
    let folder = |i: usize| data.join(if i == 0 { "pages".into() } else { format!("pages-{i}") });
    // A folder still being removed after its page closed is never taken again.
    let slot = (0..).find(|&i| !used.contains(&i) && (i == 0 || !folder(i).exists())).unwrap_or_default();
    let profile = folder(slot);
    if slot == 0 {
        tidy(data, &used);
    }
    no_account(&profile);
    let (pi, to, from) = start_edge(&exe, &profile)?;
    let extra = (slot > 0).then(|| profile.clone());
    let mut page = Page {
        window: 0,
        process: pi.hProcess,
        to,
        from: answers(from),
        id: 0,
        session: String::new(),
        last: (0, vec![]),
        marks: vec![],
        slot,
    };
    if let Err(e) = show_page(&mut page, url, pi.dwProcessId) {
        close(page);
        end_with_window(pi.dwProcessId, None, extra);
        return Err(e);
    }
    give_front_back(kept, pi.dwProcessId);
    let w = page.window;
    end_with_window(pi.dwProcessId, Some(w), extra);
    pages().push(page);
    Ok(w)
}

/// Our Edge's folders kept small (r33k 5): the extra folders of pages that are gone, and the cache of `pages` when
/// it passed 200 MB. Its sign-in settings and cookies stay.
fn tidy(data: &Path, used: &[usize]) {
    for e in std::fs::read_dir(data).into_iter().flatten().flatten() {
        let name = e.file_name().to_string_lossy().into_owned();
        if let Some(n) = name.strip_prefix("pages-").and_then(|n| n.parse::<usize>().ok())
            && !used.contains(&n)
        {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
    let pages = data.join("pages");
    if size(&pages) > 200 << 20 {
        for cache in [
            "Default/Cache",
            "Default/Code Cache",
            "Default/GPUCache",
            "Default/Service Worker/CacheStorage",
            "GrShaderCache",
            "ShaderCache",
            "GraphiteDawnCache",
        ] {
            let _ = std::fs::remove_dir_all(pages.join(cache));
        }
    }
}

fn size(dir: &Path) -> u64 {
    let each = |e: std::fs::DirEntry| match e.file_type() {
        Ok(t) if t.is_dir() => size(&e.path()),
        _ => e.metadata().map_or(0, |m| m.len()),
    };
    std::fs::read_dir(dir).into_iter().flatten().flatten().map(each).sum()
}

/// Our Edge runs on when the person closes its page's last window (it was started without one), so it is ended then; a
/// second page's own folder goes once that Edge ended. Its helpers end a moment later and hold files until then.
fn end_with_window(pid: u32, window: Option<u64>, folder: Option<std::path::PathBuf>) {
    std::thread::spawn(move || {
        let Ok(h) = (unsafe { OpenProcess(PROCESS_SYNCHRONIZE | PROCESS_TERMINATE, false, pid) }) else { return };
        while unsafe { WaitForSingleObject(h, 300) } != WAIT_OBJECT_0 {
            // Only once no window of it is left: the page may have opened another (a sign-in, a link).
            if window.is_some_and(|w| !unsafe { IsWindow(Some(HWND(w as *mut _))) }.as_bool()) && window_of(pid).is_none() {
                let _ = unsafe { TerminateProcess(h, 0) };
            }
        }
        let _ = unsafe { CloseHandle(h) };
        let Some(folder) = folder else { return };
        for _ in 0..100 {
            if std::fs::remove_dir_all(&folder).is_ok() || !folder.exists() {
                return;
            }
            std::thread::sleep(Duration::from_millis(200));
        }
    });
}

/// Starts Edge with its commands on a private pipe, without a window. Returns the process and our two ends.
fn start_edge(exe: &Path, profile: &Path) -> Result<(PROCESS_INFORMATION, File, File), String> {
    let inherit = SECURITY_ATTRIBUTES {
        nLength: size_of::<SECURITY_ATTRIBUTES>() as u32,
        bInheritHandle: true.into(),
        ..Default::default()
    };
    let (mut cmd_r, mut cmd_w, mut out_r, mut out_w) =
        (HANDLE::default(), HANDLE::default(), HANDLE::default(), HANDLE::default());
    unsafe {
        CreatePipe(&mut cmd_r, &mut cmd_w, Some(&inherit), 0).map_err(|e| e.to_string())?;
        CreatePipe(&mut out_r, &mut out_w, Some(&inherit), 0).map_err(|e| e.to_string())?;
        // Our ends stay ours.
        let _ = SetHandleInformation(cmd_w, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
        let _ = SetHandleInformation(out_r, HANDLE_FLAG_INHERIT.0, HANDLE_FLAGS(0));
    }
    let line = format!(
        "\"{}\" --remote-debugging-pipe --edge-skip-compat-layer-relaunch --user-data-dir=\"{}\" --no-first-run --no-default-browser-check --disable-sync \
         --allow-browser-signin=false --disable-features=msImplicitSignin \
         --disable-renderer-backgrounding --disable-backgrounding-occluded-windows --disable-background-timer-throttling \
         --no-startup-window",
        exe.display(),
        profile.display()
    );
    let mut line: Vec<u16> = line.encode_utf16().chain([0]).collect();
    let mut files = crt_files(cmd_r, out_w);
    let si = STARTUPINFOW {
        cb: size_of::<STARTUPINFOW>() as u32,
        dwFlags: STARTF_USESHOWWINDOW,
        wShowWindow: SW_SHOWMINNOACTIVE.0 as u16,
        cbReserved2: files.len() as u16,
        lpReserved2: files.as_mut_ptr(),
        ..Default::default()
    };
    let mut pi = PROCESS_INFORMATION::default();
    let made = unsafe {
        CreateProcessW(
            None,
            Some(PWSTR(line.as_mut_ptr())),
            None,
            None,
            true,
            PROCESS_CREATION_FLAGS(0),
            None,
            None,
            &si,
            &mut pi,
        )
    };
    unsafe {
        let _ = CloseHandle(cmd_r);
        let _ = CloseHandle(out_w);
    }
    if let Err(e) = made {
        unsafe {
            let _ = CloseHandle(cmd_w);
            let _ = CloseHandle(out_r);
        }
        return Err(format!("Edge did not start: {e}"));
    }
    unsafe {
        let _ = CloseHandle(pi.hThread);
    }
    let to = unsafe { File::from_raw_handle(cmd_w.0) };
    let from = unsafe { File::from_raw_handle(out_r.0) };
    Ok((pi, to, from))
}

/// Edge's answers, one JSON message at a time, read on their own thread.
fn answers(from: File) -> Receiver<Value> {
    let (tx, rx) = channel();
    std::thread::spawn(move || {
        let mut r = BufReader::new(from);
        let mut buf = vec![];
        while matches!(r.read_until(0, &mut buf), Ok(n) if n > 0) {
            buf.pop_if(|b| *b == 0);
            if let Ok(v) = serde_json::from_slice::<Value>(&buf)
                && tx.send(v).is_err()
            {
                break;
            }
            buf.clear();
        }
    });
    rx
}

/// Makes the page's own window, attaches to it, opens `url` there and waits until it is loaded.
fn show_page(page: &mut Page, url: &str, pid: u32) -> Result<(), String> {
    let until = Instant::now() + Duration::from_secs(15);
    // No window at start; the page's own window is made minimised and in the background, so it never takes
    // the front from the person.
    let made = page.call(
        None,
        "Target.createTarget",
        json!({"url": "about:blank", "newWindow": true, "background": true, "windowState": "minimized", "width": 1000, "height": 800}),
    )?;
    let target = made["targetId"].clone();
    let s = page.call(None, "Target.attachToTarget", json!({"targetId": target, "flatten": true}))?;
    page.session = s["sessionId"].as_str().ok_or("Edge did not let us attach to the page")?.into();
    // Navigate only once attached: the wait for the load below then runs in the page itself, not in about:blank.
    let sid = page.session.clone();
    let nav = page.call(Some(&sid), "Page.navigate", json!({"url": url}))?;
    if let Some(e) = nav["errorText"].as_str() {
        return Err(format!("the page did not open: {e}"));
    }
    loop {
        if let Some(w) = window_of(pid) {
            page.window = w;
            break;
        }
        if Instant::now() > until {
            return Err("Edge showed no window".to_string());
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    // Minimised, without taking the front: Edge may show its first window normally.
    unsafe {
        let _ = ShowWindow(HWND(page.window as *mut _), SW_SHOWMINNOACTIVE);
    }
    page.eval("new Promise(r => document.readyState === 'complete' ? r(1) : addEventListener('load', () => r(1)))")?;
    Ok(())
}

/// Edge may still take the front as it starts: the person's window gets it back (only from our Edge).
fn give_front_back(kept: HWND, pid: u32) {
    let (now, mut by) = (unsafe { GetForegroundWindow() }, 0);
    unsafe { GetWindowThreadProcessId(now, Some(&mut by)) };
    if now != kept && by == pid && !kept.is_invalid() && unsafe { IsWindow(Some(kept)).as_bool() } {
        crate::act::bring_front(kept.0 as u64);
    }
}

/// Privacy: our Edge never signs in with the person's Windows account and never syncs. Microsoft documents this only
/// as machine policies: ImplicitSignInEnabled, BrowserSignin and SyncDisabled
/// (https://learn.microsoft.com/en-us/deployedge/microsoft-edge-policies/implicitsigninenabled,
/// .../browsersignin, .../syncdisabled). Those would change the person's own Edge too, and no command-line switch
/// exists, so our own profile folder gets the settings these policies set, before every start. Edge 159 signed in
/// through Windows anyway (19 Dec), so the start line also turns browser sign-in and Edge's msImplicitSignin off. A profile that
/// signed in anyway (an older run) is thrown away: it is ours, and only ever holds pages the AI opened.
fn no_account(profile: &Path) {
    let edit = |file: &Path, set: Value| {
        let mut v: Value = std::fs::read(file).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or(json!({}));
        if !v.is_object() {
            v = json!({});
        }
        fn merge(to: &mut Value, from: &Value) {
            for (k, x) in from.as_object().into_iter().flatten() {
                match to.get_mut(k) {
                    Some(t) if t.is_object() && x.is_object() => merge(t, x),
                    _ => to[k] = x.clone(),
                }
            }
        }
        merge(&mut v, &set);
        let _ = std::fs::create_dir_all(file.parent().unwrap_or(profile));
        let _ = std::fs::write(file, v.to_string());
    };
    let state = profile.join("Local State");
    let read = |f: &Path| std::fs::read(f).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
    let signed_in = read(&state).is_some_and(|v| {
        v.pointer("/profile/info_cache").and_then(Value::as_object).is_some_and(|c| {
            c.values().any(|p| ["user_name", "gaia_id"].iter().any(|k| p[k].as_str().is_some_and(|s| !s.is_empty())))
        })
    }) || read(&profile.join("Default").join("Preferences"))
        .is_some_and(|v| v["account_info"].as_array().is_some_and(|a| !a.is_empty()));
    if signed_in {
        let _ = std::fs::remove_dir_all(profile);
    }
    edit(&state, json!({"profiles": {"edge_implicit_sign_in_enabled": false}, "browser": {"first_run_finished": true}}));
    edit(
        &profile.join("Default").join("Preferences"),
        json!({"signin": {"allowed": false, "allowed_on_next_startup": false}, "sync": {"managed": true}}),
    );
}

fn close(p: Page) {
    unsafe {
        let _ = TerminateProcess(p.process, 0);
        let _ = CloseHandle(p.process);
    }
}

/// Edge is on this PC (tests).
#[cfg(test)]
pub(crate) fn available_edge() -> bool {
    edge().is_some()
}

/// Runs `js` in a page we opened (tests: a page that changes itself).
#[cfg(test)]
pub(crate) fn js(window: u64, js: &str) -> Result<Value, String> {
    with(window, |p| p.eval(js))
}

/// Opens `url` in a new tab of that page's window, which becomes the selected tab.
#[cfg(test)]
pub(crate) fn new_tab(window: u64, url: &str) -> Result<(), String> {
    with(window, |p| p.call(None, "Target.createTarget", json!({"url": url})).map(|_| ()))
}

/// Closes only this page.
#[cfg(test)]
pub(crate) fn close_page(window: u64) {
    let p = {
        let mut ps = pages();
        ps.iter().position(|p| p.window == window).map(|i| ps.remove(i))
    };
    if let Some(p) = p {
        close(p);
    }
}

/// Closes every page we opened (Hands is ending).
pub fn close_all() {
    pages().drain(..).for_each(close);
}

fn window_of(pid: u32) -> Option<u64> {
    unsafe extern "system" fn each(h: HWND, l: LPARAM) -> BOOL {
        let (pid, found) = unsafe { &mut *(l.0 as *mut (u32, u64)) };
        let mut p = 0;
        unsafe { GetWindowThreadProcessId(h, Some(&mut p)) };
        if p == *pid && unsafe { IsWindowVisible(h).as_bool() && GetWindowTextLengthW(h) > 0 } {
            *found = h.0 as u64;
            return false.into();
        }
        true.into()
    }
    let mut v = (pid, 0u64);
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&mut v as *mut _ as isize)) };
    (v.1 != 0).then_some(v.1)
}

impl Page {
    fn call(&mut self, session: Option<&str>, method: &str, params: Value) -> Result<Value, String> {
        self.id += 1;
        let mut m = json!({"id": self.id, "method": method, "params": params});
        if let Some(s) = session {
            m["sessionId"] = s.into();
        }
        let mut bytes = m.to_string().into_bytes();
        bytes.push(0);
        self.to.write_all(&bytes).map_err(|_| "the page was closed".to_string())?;
        let until = Instant::now() + LIMIT;
        loop {
            let left = until.saturating_duration_since(Instant::now());
            let v = self.from.recv_timeout(left).map_err(|_| "the page did not answer".to_string())?;
            if v["id"] == self.id {
                if let Some(e) = v.get("error") {
                    return Err(format!("the page refused: {}", e["message"].as_str().unwrap_or("")));
                }
                return Ok(v["result"].clone());
            }
        }
    }

    fn eval(&mut self, js: &str) -> Result<Value, String> {
        let s = self.session.clone();
        let r =
            self.call(Some(&s), "Runtime.evaluate", json!({"expression": js, "returnByValue": true, "awaitPromise": true}))?;
        if let Some(e) = r.get("exceptionDetails") {
            return Err(format!("the page refused: {}", e["exception"]["description"].as_str().unwrap_or("error")));
        }
        Ok(r["result"]["value"].clone())
    }
}

fn with<T>(window: u64, f: impl FnOnce(&mut Page) -> Result<T, String>) -> Result<T, String> {
    let mut ps = pages();
    let p = ps.iter_mut().find(|p| p.window == window).ok_or("this page is no longer open")?;
    f(p)
}

/// How the page describes a control, for the read and again for the step. `purpose` is what it would do: its
/// role, link, form target and the form it sends; a step on a control whose purpose changed is refused.
const LIB: &str = r#"
const t = s => (s || '').replace(/\s+/g, ' ').trim().slice(0, 300);
const seen = e => { const r = e.getBoundingClientRect(), s = getComputedStyle(e);
  return r.width > 0 && r.height > 0 && s.visibility !== 'hidden' && s.display !== 'none' && s.opacity !== '0'; };
const ROLE = {button:'Button',link:'Link',checkbox:'CheckBox',switch:'CheckBox',radio:'RadioButton',tab:'Tab',option:'ListItem',
  textbox:'Edit',searchbox:'Edit',combobox:'ComboBox',menuitem:'MenuItem',listitem:'ListItem',treeitem:'TreeItem'};
const kind = e => { const r = e.getAttribute('role'), g = e.tagName, y = (e.type || '').toLowerCase();
  if (r && ROLE[r]) return r === 'textbox' && e.getAttribute('aria-multiline') === 'true' ? 'Document' : ROLE[r];
  if (g === 'A') return 'Link'; if (g === 'BUTTON' || g === 'SUMMARY') return 'Button'; if (g === 'SELECT') return 'ComboBox';
  if (g === 'TEXTAREA') return 'Edit';
  if (g === 'INPUT') return {checkbox:'CheckBox',radio:'RadioButton',button:'Button',submit:'Button',reset:'Button',image:'Button'}[y] || 'Edit';
  if (e.isContentEditable) return 'Document'; return null; };
const name = e => { let n = e.getAttribute('aria-label');
  const by = e.getAttribute('aria-labelledby');
  if (!n && by) n = by.split(' ').map(i => (document.getElementById(i) || {}).innerText || '').join(' ');
  if (!n && e.labels && e.labels.length) { const l = e.labels[0].cloneNode(true);
    l.querySelectorAll('input,select,textarea,button').forEach(x => x.remove()); n = l.textContent; }
  if (!n && ['button','submit','reset'].includes(e.type) && e.tagName === 'INPUT') n = e.value;
  if (!n && !['INPUT','TEXTAREA','SELECT'].includes(e.tagName) && !e.isContentEditable) n = e.innerText;
  if (!n) n = e.getAttribute('placeholder') || e.getAttribute('title') || e.getAttribute('alt');
  return t(n); };
// What pressing it would do: a link's final address as the page resolves it now, and the value a button sends (F-05),
// also an <input> button's.
const purpose = e => { const a = x => e.getAttribute(x), f = e.form || e.closest('form');
  return JSON.stringify([e.tagName, (e.type || '').toLowerCase(), a('role'), typeof e.href === 'string' ? e.href : a('href'),
    a('name'), e.tagName === 'BUTTON' || /^(submit|button|reset)$/.test(e.type) ? e.value : null, a('target'), a('download'),
    a('formaction'), a('formmethod'), a('formtarget'), a('form'), f && [f.id, f.getAttribute('action'), f.getAttribute('method')]]); };
const enabled = e => !e.matches(':disabled') && e.getAttribute('aria-disabled') !== 'true';
const own = c => t([...c.childNodes].filter(n => n.nodeType === 3).map(n => n.textContent).join(' '));
"#;

/// What a step needs of the page, like the UIA read: visible text, fields, buttons and links with their roles and
/// names, numbered in page order. The elements stay in the page as `__sc` for the steps. Runs after `LIB`.
const READ: &str = r#"((keep) => {
const out = [], els = [];
// Which control of the last kept read each one is, by identity (0: not in it), for the proof (review 14, #6).
const ids = new Map((window.__sc || []).map((e, i) => [e, i + 1]));
const walk = e => { for (const c of e.children) {
  if (!seen(c) && c.tagName !== 'OPTION') { if (getComputedStyle(c).display !== 'none') walk(c); continue; }
  const k = kind(c);
  if (k) { const y = (c.type || '').toLowerCase(), pw = y === 'password';
    let v = null, on = null;
    if (k === 'CheckBox' || k === 'RadioButton') on = c.checked !== undefined ? c.checked : c.getAttribute('aria-checked') === 'true';
    else if (c.tagName === 'SELECT') v = c.selectedIndex >= 0 ? t(c.options[c.selectedIndex].text) : '';
    else if ('value' in c && k !== 'Button' && k !== 'Link') v = pw ? null : c.value;
    else if (c.isContentEditable) v = c.innerText;
    // An option shows whether it is chosen; one that does not show it stays unknown, never chosen (review 13, #5).
    if (on === null && (c.tagName === 'OPTION' || c.hasAttribute('aria-selected')))
      on = c.tagName === 'OPTION' ? c.selected : c.getAttribute('aria-selected') === 'true';
    els.push(c); out.push({kind: k, name: name(c), value: v, on, password: pw,
      enabled: enabled(c), purpose: purpose(c), was: ids.get(c) || 0});
    continue; }
  const o = own(c);
  if (o) { els.push(c); out.push({kind: 'Other', name: o, value: null, on: null, password: false, enabled: true, purpose: purpose(c),
    was: ids.get(c) || 0}); }
  walk(c); } };
walk(document.body || document.documentElement);
if (keep) window.__sc = els;
return {title: document.title, items: out.slice(0, 600)};
})"#;

/// One step through the DOM on the control `was` described in the approved read. Each sets the value the way a
/// person's typing would, then tells the page. Runs after `LIB`.
const ACT: &str = r#"((n, what, arg, was) => {
const e = (window.__sc || [])[n - 1];
if (!e || !e.isConnected) return 'that control is no longer on the page';
// The control as it is now, in the same call as the step: any change since the approved read stops it (review 13, #1).
const k = kind(e);
if (!was || (k || 'Other') !== was.kind || (k ? name(e) : own(e)) !== was.name || purpose(e) !== was.purpose)
  return 'the page changed since it was read; read it again';
// Greyed out since the read: nothing is pressed, chosen or typed (F-05).
if (!enabled(e)) return 'the control is greyed out';
const tell = () => { e.dispatchEvent(new Event('input', {bubbles: true})); e.dispatchEvent(new Event('change', {bubbles: true})); };
const put = v => { const p = Object.getPrototypeOf(e), d = Object.getOwnPropertyDescriptor(p, 'value');
  d && d.set ? d.set.call(e, v) : (e.value = v); tell(); };
if (what === 'press') { e.click(); return ''; }
if (what === 'switch') { if (!!e.checked !== arg) e.click(); return !!e.checked === arg ? '' : 'it did not change'; }
if (what === 'select') { if (e.tagName === 'OPTION') { e.selected = true; e.parentElement.dispatchEvent(new Event('change', {bubbles: true})); }
  else if (!e.checked) e.click(); return ''; }
if (e.readOnly) return 'the control is greyed out';
// Append adds what a typed Append would: a new line in a multi-line box (a single-line box gets a space), and an
// editor keeps its formatting.
const sep = v => !v || /\s$/.test(v) ? '' : e.isContentEditable || e.tagName === 'TEXTAREA' ? '\n' : ' ';
if (e.isContentEditable && what === 'append') { const d = document.createElement('div'); d.innerText = arg;
  sep(e.innerText) ? e.append(d) : e.append(...d.childNodes); tell(); return ''; }
if (e.isContentEditable) { e.innerText = arg; tell(); return ''; }
if (e.tagName === 'SELECT') { const o = [...e.options].find(o => o.text.trim().toLowerCase() === arg.trim().toLowerCase() || o.value === arg);
  if (!o) return 'there is no such choice in the list'; put(o.value); return ''; }
if (what === 'append') { put(e.value + sep(e.value) + arg); return ''; }
if (e.type === 'date' && !/^\d{4}-\d{2}-\d{2}$/.test(arg)) { const d = new Date(arg + ' 12:00');
  if (isNaN(d)) return 'that is not a date';
  arg = d.getFullYear() + '-' + String(d.getMonth() + 1).padStart(2, '0') + '-' + String(d.getDate()).padStart(2, '0');
  put(arg); return {set: arg}; }
put(arg); return '';
})"#;

/// `f` (READ or ACT) with LIB around it, called with `args`. One scope each time: the page may be read again.
fn call(f: &str, args: &str) -> String {
    format!("(() => {{{LIB}\nreturn {f};}})()({args})")
}

fn items(v: &Value) -> Vec<Item> {
    v["items"]
        .as_array()
        .map(|a| {
            a.iter()
                .enumerate()
                .map(|(i, c)| Item {
                    n: i as u32 + 1,
                    kind: serde_json::from_value(c["kind"].clone()).unwrap_or(Kind::Other),
                    name: c["name"].as_str().unwrap_or("").into(),
                    value: c["value"].as_str().map(String::from),
                    area: [0, 0, 0, 0],
                    enabled: c["enabled"].as_bool().unwrap_or(true),
                    on: c["on"].as_bool(),
                    password: c["password"].as_bool().unwrap_or(false),
                })
                .collect()
        })
        .unwrap_or_default()
}

/// The page as numbered controls, kept as read number `number` for the steps that follow. `area` stays empty:
/// nothing on a page we opened is clicked by screen point.
pub fn read(window: u64, number: u64) -> Result<(String, Vec<Item>), String> {
    with(window, |p| {
        let v = p.eval(&call(READ, "true"))?;
        let it = items(&v);
        p.last = (number, it.clone());
        p.marks = v["items"].as_array().cloned().unwrap_or_default();
        Ok((v["title"].as_str().unwrap_or("").into(), it))
    })
}

/// A fresh look: title, controls, and for each the number it had in the last read (0: new since).
type Look = (String, Vec<Item>, Vec<u32>);

/// A fresh look for proof; step numbers stay those of the last read.
fn look(window: u64) -> Result<Look, String> {
    with(window, |p| {
        let v = p.eval(&call(READ, "false"))?;
        let was = v["items"].as_array().into_iter().flatten().map(|c| c["was"].as_u64().unwrap_or(0) as u32).collect();
        Ok((v["title"].as_str().unwrap_or("").into(), items(&v), was))
    })
}

/// The name and the text of one control on a page we opened, by a fresh look (`Act::Copy`).
pub(crate) fn text(window: u64, read: Option<u64>, target: &Target) -> Result<(String, String), String> {
    let (number, last) = with(window, |p| Ok(p.last.clone()))?;
    let (_, now, was) = look(window)?;
    let mut fits = now.iter().zip(&was).map(|(i, w)| (i, *w)).filter(|(i, w)| match target {
        Target::Number(n) => {
            read.is_none_or(|r| r == number) && w == n && last.iter().any(|l| l.n == *n && l.kind == i.kind && l.name == i.name)
        }
        Target::Control { kind, name } => i.kind == *kind && i.name.eq_ignore_ascii_case(name),
        _ => false,
    });
    let (Some((i, _)), None) = (fits.next(), fits.next()) else {
        return Err("where the text comes from: there is not exactly one such control on the page; read it again".into());
    };
    if i.password {
        return Err("I never read a password box, so I copied nothing".into());
    }
    Ok(crate::act::text_or_name(i.kind, i.name.clone(), i.value.clone()))
}

/// The DOM step for an action, or why there is none.
fn how(action: &Action) -> Result<(&'static str, Value), String> {
    Ok(match action {
        Action::Press => ("press", Value::Null),
        Action::SetText(t) => ("set", t.as_str().into()),
        Action::Append(t) => ("append", t.as_str().into()),
        Action::SetSwitch(on) => ("switch", (*on).into()),
        Action::Select => ("select", Value::Null),
        _ => return Err("on a page I opened I can only type, choose, switch and press".into()),
    })
}

fn front_and_pointer() -> (u64, [i32; 2]) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (unsafe { GetForegroundWindow() }.0 as u64, [p.x, p.y])
}

/// Did the step give what it should, by a fresh look at the page? Only the very control acted on, the same page
/// element, proves its own result: never another of the same name (review 14, #6).
fn proven(before: &Look, now: &Look, c: &Item, step: &Step) -> Option<Proof> {
    let find =
        |r: &Look| r.1.iter().zip(&r.2).find(|(i, w)| **w == c.n && i.kind == c.kind && i.name == c.name).map(|(i, _)| i.clone());
    let (was, now_c) = (find(before), find(now));
    // An expected result elsewhere on the page, seen in this fresh read of the DOM and not there before the step.
    let shows = |r: &Look| match &step.expect {
        Expect::Shows { control, text } => r.1.iter().any(|i| {
            !i.password && i.name == *control && (i.name == *text || i.value.as_deref().is_some_and(|v| v.trim() == text.trim()))
        }),
        Expect::ControlAppears { name } => r.1.iter().any(|i| i.name == *name),
        _ => false,
    };
    let checked = (shows(now) && !shows(before))
        || now_c.is_some_and(|i| match (&step.action, &step.expect) {
            (_, Expect::TextIs(t)) => i.value.as_deref() == Some(t.as_str()),
            (_, Expect::SwitchIs(on)) => i.on == Some(*on),
            (Action::SetText(t), _) if i.kind == Kind::ComboBox => {
                i.value.as_deref().is_some_and(|v| v.eq_ignore_ascii_case(t.trim()))
            }
            (Action::SetText(t), _) => i.value.as_deref() == Some(t.as_str()),
            (Action::SetSwitch(on), _) => i.on == Some(*on),
            // Unknown is not chosen (review 13, #5).
            (Action::Select, _) => i.on == Some(true),
            // What was there is still at the start, and what follows it ends with the new text: text that was
            // already there proves nothing (review 11, #16).
            (Action::Append(t), _) => i.value.as_deref().is_some_and(|v| {
                was.as_ref()
                    .and_then(|w| w.value.as_deref())
                    .and_then(|w| v.strip_prefix(w.trim_end()))
                    .is_some_and(|added| added.trim_end().ends_with(t.trim()) && !added.trim().is_empty())
            }),
            _ => false,
        });
    if checked {
        Some(Proof::ResultChecked)
    } else if before != now {
        Some(Proof::ScreenChanged)
    } else {
        None
    }
}

fn seen_of(window: u64, kind: Kind, name: &str, password: bool) -> Seen {
    Seen {
        program: edge().map(|p| p.to_string_lossy().to_lowercase()).unwrap_or_default(),
        process: crate::reader::window_process(window),
        window,
        window_title: crate::reader::window_title(window),
        window_class: crate::reader::window_class(window),
        kind,
        name: name.into(),
        automation_id: String::new(),
        runtime_id: vec![],
        password,
        administrator: false,
        in_start_menu: false,
    }
}

/// Stop, rules, approval, journal and the bookkeeping of a step (act.rs `counted`, `keep`), as for any step; then
/// `read`, the slow look, and `act`, which acts and proves.
#[allow(clippy::too_many_arguments)]
fn guarded<B>(
    task: &mut Task,
    n: u32,
    step: &Step,
    seen: &Seen,
    shown: &[(&'static str, String)],
    ask: Ask,
    read: impl FnOnce() -> Result<B, StepResult>,
    act: impl FnOnce(B) -> StepResult,
) -> io::Result<StepResult> {
    let opens = matches!(step.action, Action::OpenLink { .. });
    let place = if opens { Where::Focus } else { Where::Control(Place::named(seen.kind, &seen.name)) };
    task.counted(Some(n), &place.clone(), step, |task, ticket| {
        let need = needs(step, seen);
        if task.ordered(step, seen) {
            task.comes()?;
        }
        // Privacy first: a blocked or blind page gets no question and no fresh read (review 15, section 1 #2).
        let never = match rule(step, seen) {
            Rule::Never { why } => Some(why.to_string()),
            _ => task.private(seen, !opens).or_else(|| task.waits(step, seen)),
        };
        let g = task.guards();
        let mut skip = |r: StepResult| g.journal.skip(n, step, seen, need, r.clone()).map(|_| r);
        if let Some(why) = never {
            return skip(StepResult::Refused(why));
        }
        let mut skip = |r: StepResult| g.journal.skip(n, step, seen, need, r.clone()).map(|_| r);
        match g.approvals.check_in(step, seen, Some(shown), Instant::now()) {
            Gate::Go => {}
            Gate::Refused(why) => return skip(StepResult::Refused(why.into())),
            Gate::Ask(q) => {
                let yes = ask(&q);
                let now = Instant::now();
                if !g.approvals.answer(q.id, yes, now) || g.approvals.check_in(step, seen, Some(shown), now) != Gate::Go {
                    return skip(if yes { StepResult::Expired } else { StepResult::Refused("you did not say yes".into()) });
                }
            }
        }
        if !g.stop.allows(ticket) {
            g.approvals.cancel();
            return skip(StepResult::Stopped);
        }
        let j = g.journal.begin_n(n, step, seen, need)?;
        let kept = front_and_pointer();
        // Stop and the person's privacy settings as they are now, after the slow read, right before the DOM step
        // (review 13, #3; review 14, #2).
        let ready = read().and_then(|b| match task.private(seen, !opens) {
            Some(why) => Err(StepResult::Refused(why)),
            None if task.guards().stop.allows(ticket) => Ok(b),
            None => Err(StepResult::Stopped),
        });
        if ready.is_ok() {
            // Its controls have no place on the screen: the middle of the page's window.
            let area = if opens { [0; 4] } else { crate::ocr::client(seen.window) };
            task.tell_doing(&step.action, &place, area);
        }
        let result = ready.map(act).unwrap_or_else(|r| r);
        let told = task.keep(j, Did { place, seen: seen.clone(), step: step.clone() }, need, &result);
        let g = task.guards();
        // Through the page's DOM in our own Edge: a background way, like any other.
        g.journal.way(j, "background", front_and_pointer() == kept)?;
        g.journal.end(j, result)?;
        Ok(told)
    })
}

/// A step on a page we opened, on a control of its last read: the DOM step, then a fresh look as proof.
pub fn step(
    task: &mut Task,
    n: u32,
    window: u64,
    read: Option<u64>,
    target: &Target,
    step: &Step,
    ask: Ask,
) -> io::Result<StepResult> {
    let ((number, last), marks) = with(window, |p| Ok((p.last.clone(), p.marks.clone()))).unwrap_or_default();
    let c = match target {
        Target::Number(t) if read.is_none_or(|r| r == number) => last.iter().find(|c| c.n == *t),
        Target::Number(_) => return Ok(StepResult::Refused("the page was read again since; use the newest numbers".into())),
        Target::Control { kind, name } => last.iter().find(|c| c.kind == *kind && c.name.eq_ignore_ascii_case(name)),
        _ => None,
    };
    let Some(c) = c.cloned() else {
        return Ok(StepResult::Refused("there is no such control on the page; read it again".into()));
    };
    if c.password {
        return Ok(StepResult::Refused("only the person types in a password box".into()));
    }
    let (what, arg) = match how(&step.action) {
        Ok(h) => h,
        Err(why) => return Ok(StepResult::Refused(why)),
    };
    let seen = seen_of(window, c.kind, &c.name, false);
    if !c.enabled {
        let r = StepResult::DidNotHappen("the control is greyed out".into());
        task.guards().journal.skip(n, step, &seen, needs(step, &seen), r.clone())?;
        return Ok(r);
    }
    // The page's own words go with a serious step's approval, as for any window.
    let shown: Vec<(&'static str, String)> =
        last.iter().filter(|i| !i.name.is_empty()).take(30).map(|i| ("On the page", i.name.clone())).collect();
    let need = needs(step, &seen);
    let read = || look(window).map_err(StepResult::DidNotHappen);
    guarded(task, n, step, &seen, &shown, ask, read, |before| {
        // A date is set in the form the page keeps ("1990-03-14"), and checked in that form.
        let step = &match with(window, |p| {
            p.eval(&call(
                ACT,
                &format!("{}, {}, {arg}, {}", c.n, json!(what), marks.get(c.n as usize - 1).unwrap_or(&Value::Null)),
            ))
        }) {
            Err(e) => return StepResult::Unknown(e),
            Ok(Value::String(why)) if !why.is_empty() => return StepResult::DidNotHappen(why),
            Ok(v) => match v["set"].as_str() {
                Some(set) => Step {
                    action: Action::SetText(set.into()),
                    expect: match &step.expect {
                        Expect::TextIs(_) => Expect::TextIs(set.into()),
                        e => e.clone(),
                    },
                },
                None => step.clone(),
            },
        };
        // Proof only by a fresh look; a page may answer a moment later.
        let until = Instant::now() + WAIT;
        loop {
            match look(window).ok().and_then(|now| proven(&before, &now, &c, step)) {
                Some(p) if p >= need || Instant::now() > until => return StepResult::Seen(p),
                None if Instant::now() > until => return StepResult::Unknown("the page did not change".into()),
                _ => std::thread::sleep(Duration::from_millis(30)),
            }
        }
    })
}

/// Opens a link in our own Edge, with the same rules, approval and journal as any opening. A local file only when
/// the person wrote the link: the AI cannot read the person's files this way. Proof: the page is there to read.
pub fn open_link(task: &mut Task, n: u32, url: &str, by_person: bool, ask: Ask, data: &Path) -> io::Result<StepResult> {
    let step = Step { action: Action::OpenLink { url: url.into(), by_person }, expect: Expect::Nothing };
    let seen = Seen { program: "browser".into(), ..seen_of(0, Kind::Other, "", false) };
    if url.to_ascii_lowercase().starts_with("file:") && !by_person {
        return Ok(StepResult::Refused("I open a file from this computer only when you give me its link".into()));
    }
    task.opened = None;
    let mut window = None;
    let result = guarded(
        task,
        n,
        &step,
        &seen,
        &[],
        ask,
        || Ok(()),
        |()| match open(url, data) {
            Ok(w) => {
                window = Some(w);
                StepResult::Seen(Proof::ScreenChanged)
            }
            Err(e) => StepResult::DidNotHappen(e),
        },
    )?;
    if let StepResult::Seen(_) = result {
        task.opened = window;
    }
    Ok(result)
}

/// Edge is there to open pages with, and the person turned on setting `web.own_edge` (default off).
pub fn available() -> bool {
    turned_on(&app_settings()) && edge().is_some()
}

/// The App's settings file (store.rs `dir()`).
// shortcut: Hands reads `web.own_edge` from the App's file until HandsSettings carries it (contract, parent).
fn app_settings() -> std::path::PathBuf {
    std::env::var_os("SC_APP_DATA")
        .map(std::path::PathBuf::from)
        .unwrap_or_else(|| std::path::PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("SpaceCommand"))
        .join("settings.json")
}

/// Only a saved `true` turns it on: no file, a broken file or any other value keeps the old OpenLink path.
fn turned_on(file: &std::path::Path) -> bool {
    std::fs::read(file)
        .ok()
        .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
        .is_some_and(|v| v.pointer("/settings/web/own_edge") == Some(&Value::Bool(true)))
}

/// Text on the page, from a fresh read numbered `number`: every page control is in the read, so nothing scrolls.
/// Returns the reading its numbers belong to: `number` when something matched, else the one still in force, as no
/// match leaves the last read as it was (review 15, #3).
pub fn find(window: u64, number: u64, text: &str, max: usize) -> Result<(u64, Vec<Found>, bool), String> {
    let t = text.trim().to_lowercase();
    let hit = |i: &Item| i.name.to_lowercase().contains(&t) || i.value.as_deref().is_some_and(|v| v.to_lowercase().contains(&t));
    if !look(window)?.1.iter().any(hit) {
        return with(window, |p| Ok((p.last.0, vec![], false)));
    }
    let (_, all) = read(window, number)?;
    let hits: Vec<Found> = all.into_iter().filter(hit).map(|item| Found { item, cells: vec![], shown: true }).collect();
    let more = hits.len() > max;
    Ok((number, hits.into_iter().take(max).collect(), more))
}

const WAIT: Duration = Duration::from_secs(2);

#[cfg(test)]
mod tests {
    use super::*;

    /// One Edge test at a time: their pages share our one Edge.
    static ONE: Mutex<()> = Mutex::new(());

    /// The DOM step `what` on control `n`, on the control as last read. The mark is taken first: `with` holds the
    /// pages, and locking them again in it would wait for ever (review 14, #1).
    fn act(w: u64, n: u32, what: &str, arg: &str) -> Result<Value, String> {
        let mark = with(w, |p| Ok(p.marks[n as usize - 1].clone()))?;
        with(w, |p| p.eval(&call(ACT, &format!("{n}, {}, {arg}, {mark}", json!(what)))))
    }

    /// Closes only this test's page: tests run in parallel (review 14, #7).
    fn shut(w: u64) {
        let p = {
            let mut ps = pages();
            ps.iter().position(|p| p.window == w).map(|i| ps.remove(i))
        };
        if let Some(p) = p {
            close(p);
        }
    }

    /// A look whose controls are each the one of the read with their number.
    fn same(items: Vec<Item>) -> Look {
        let was = items.iter().map(|i| i.n).collect();
        (String::new(), items, was)
    }

    fn board_page(name: &str) -> String {
        let p = Path::new(env!("CARGO_MANIFEST_DIR")).join("../checks/pages").join(name);
        format!("file:///{}", p.canonicalize().unwrap().display().to_string().trim_start_matches(r"\\?\").replace('\\', "/"))
    }

    #[test]
    fn own_edge_is_off_unless_the_person_turned_it_on() {
        let d = std::env::temp_dir().join(format!("sc-own-edge-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        assert!(!turned_on(&f), "no file");
        for (text, on) in [
            ("{}", false),
            ("nope", false),
            (r#"{"settings":{"web":{"own_edge":"yes"}}}"#, false),
            (r#"{"settings":{"web":{"own_edge":true}}}"#, true),
        ] {
            std::fs::write(&f, text).unwrap();
            assert_eq!(turned_on(&f), on, "{text}");
        }
        std::fs::remove_dir_all(&d).ok();
    }

    #[test]
    fn only_links_open() {
        assert!(may_open("https://example.com") && may_open("file:///C:/x/form.html"));
        assert!(!may_open("C:\\Windows\\system32\\cmd.exe") && !may_open("javascript:alert(1)") && !may_open("https://a\" --x"));
        // `open` itself refuses one before anything starts.
        let no = open("javascript:alert(1)", &std::env::temp_dir()).unwrap_err();
        assert_eq!(no, "only web addresses and local pages can be opened");
    }

    /// Tasks 10, 16, 17: the fresh read of the page checks an appended text and an expected result that appears.
    #[test]
    fn a_fresh_read_checks_the_expected_result() {
        let it = |n, kind, name: &str, value: Option<&str>| Item {
            n,
            kind,
            name: name.into(),
            value: value.map(String::from),
            area: [0; 4],
            enabled: true,
            on: None,
            password: false,
        };
        let note = it(1, Kind::Document, "Note", Some("Old line"));
        let before = same(vec![note.clone(), it(2, Kind::Button, "No thanks", None)]);
        let append = Step { action: Action::Append("call Sam".into()), expect: Expect::Nothing };
        let now = same(vec![it(1, Kind::Document, "Note", Some("Old line\ncall Sam")), before.1[1].clone()]);
        assert_eq!(proven(&before, &now, &note, &append), Some(Proof::ResultChecked));
        let lost = same(vec![it(1, Kind::Document, "Note", Some("call Sam")), before.1[1].clone()]);
        assert_eq!(proven(&before, &lost, &note, &append), Some(Proof::ScreenChanged));
        // Review 11, #16: text that was already there proves no append.
        let had = same(vec![it(1, Kind::Document, "Note", Some("Old line\ncall Sam")), before.1[1].clone()]);
        assert_eq!(proven(&had, &had, &had.1[0], &append), None);
        let press = Step { action: Action::Press, expect: Expect::Shows { control: "Status".into(), text: "Declined".into() } };
        let shown = same([before.1.clone(), vec![it(3, Kind::Other, "Status", Some("Declined"))]].concat());
        assert_eq!(proven(&before, &shown, &before.1[1], &press), Some(Proof::ResultChecked));
        let other = same([before.1.clone(), vec![it(3, Kind::Other, "Status", Some("Open"))]].concat());
        assert_eq!(proven(&before, &other, &before.1[1], &press), Some(Proof::ScreenChanged));
    }

    /// Review 13, #5: a selection whose state the page does not show is not proof of it.
    #[test]
    fn an_unknown_selection_is_not_selected() {
        let opt = |on| Item {
            n: 1,
            kind: Kind::ListItem,
            name: "Japan".into(),
            value: None,
            area: [0; 4],
            enabled: true,
            on,
            password: false,
        };
        let sel = Step { action: Action::Select, expect: Expect::Nothing };
        let page = |on| same(vec![opt(on)]);
        assert_ne!(proven(&page(Some(false)), &page(None), &opt(None), &sel), Some(Proof::ResultChecked));
        assert_eq!(proven(&page(Some(false)), &page(Some(true)), &opt(None), &sel), Some(Proof::ResultChecked));
    }

    /// Review 13, #3: a stop that comes during the slow read before the DOM step means no DOM step.
    #[test]
    fn a_stop_during_the_read_means_no_action() {
        let dir = std::env::temp_dir().join(format!("sc-page-stop-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir); // left by an earlier run with the same process id
        let journal = sc_core::journal::Journal::create(&dir, "s", "Test", 5).unwrap();
        let stop = std::sync::Arc::new(sc_core::session::Control::default());
        let mut t = Task::new(stop.clone(), journal, 5);
        let step = Step { action: Action::Press, expect: Expect::Nothing };
        let seen = seen_of(0, Kind::Button, "Next", false);
        let mut acted = false;
        let r = guarded(
            &mut t,
            1,
            &step,
            &seen,
            &[],
            &mut |_| true,
            || {
                stop.stop();
                Ok(())
            },
            |()| {
                acted = true;
                StepResult::Seen(Proof::Sent)
            },
        )
        .unwrap();
        assert_eq!(r, StepResult::Stopped);
        assert!(!acted);
        let _ = std::fs::remove_dir_all(&dir);
    }

    fn task(dir: &Path) -> (Task, std::sync::Arc<sc_core::session::Control>) {
        let journal = sc_core::journal::Journal::create(dir, "s", "Test", 5).unwrap();
        let stop = std::sync::Arc::new(sc_core::session::Control::default());
        (Task::new(stop.clone(), journal, 5), stop)
    }

    fn edge_seen() -> Seen {
        Seen {
            program: r"c:\program files\microsoft\edge\application\msedge.exe".into(),
            ..seen_of(0, Kind::Button, "Next", false)
        }
    }

    /// Review 14, #2: a block or Nothing set after the page was read stops a DOM step right before it acts.
    #[test]
    fn a_blocked_or_blind_edge_gets_no_dom_step() {
        let dir = std::env::temp_dir().join(format!("sc-page-blocked-{}", std::process::id()));
        let (mut t, _) = task(&dir);
        t.blocked = vec!["msedge.exe".into()];
        let step = Step { action: Action::Press, expect: Expect::Nothing };
        let (mut acted, mut asked, mut looked) = (false, false, false);
        let r = guarded(
            &mut t,
            1,
            &step,
            &edge_seen(),
            &[],
            &mut |_| {
                asked = true;
                true
            },
            || {
                looked = true;
                Ok(())
            },
            |()| {
                acted = true;
                StepResult::Seen(Proof::Sent)
            },
        )
        .unwrap();
        assert!(!acted && matches!(r, StepResult::Refused(_)), "{r:?}");
        // Review 15, section 1 #2: a private page is refused before any question and before the fresh DOM read.
        assert!(!asked && !looked, "asked {asked}, read {looked}");
        // What it may see set to Nothing: no step on a control found by reading.
        let (mut t, _) = task(&dir.join("2"));
        t.blind = true;
        looked = false;
        let r = guarded(
            &mut t,
            1,
            &step,
            &edge_seen(),
            &[],
            &mut |_| true,
            || {
                looked = true;
                Ok(())
            },
            |()| {
                acted = true;
                StepResult::Seen(Proof::Sent)
            },
        )
        .unwrap();
        assert!(!acted && !looked && matches!(&r, StepResult::Refused(w) if w.contains("Nothing")), "{r:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review 14, #3: a DOM step delivered twice acts once, and an unknown one waits to be looked at again.
    #[test]
    fn a_dom_step_is_counted_like_any_step() {
        let dir = std::env::temp_dir().join(format!("sc-page-twice-{}", std::process::id()));
        let (mut t, _) = task(&dir);
        let step = Step { action: Action::Press, expect: Expect::Nothing };
        let mut acts = 0;
        for _ in 0..2 {
            guarded(
                &mut t,
                1,
                &step,
                &edge_seen(),
                &[],
                &mut |_| true,
                || Ok(()),
                |()| {
                    acts += 1;
                    StepResult::Unknown("not seen".into())
                },
            )
            .unwrap();
        }
        assert_eq!(acts, 1, "the same step twice acts once");
        assert!(t.waiting().is_some(), "the unknown step is outstanding");
        let r =
            guarded(&mut t, 2, &step, &edge_seen(), &[], &mut |_| true, || Ok(()), |()| StepResult::Seen(Proof::Sent)).unwrap();
        assert!(matches!(r, StepResult::Refused(_)), "{r:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review 14, #6: when the chosen option is gone, a same-name option elsewhere proves nothing.
    #[test]
    fn a_selection_is_proven_only_by_its_own_control() {
        let opt = |n, name: &str, on| Item {
            n,
            kind: Kind::ListItem,
            name: name.into(),
            value: None,
            area: [0; 4],
            enabled: true,
            on: Some(on),
            password: false,
        };
        let sel = Step { action: Action::Select, expect: Expect::Nothing };
        let before = same(vec![opt(1, "Japan", false), opt(2, "France", false)]);
        // Japan (1) is gone; France (2) moved up, and a new Japan elsewhere is chosen.
        let now = (String::new(), vec![opt(1, "France", false), opt(2, "Japan", true)], vec![2, 0]);
        assert_ne!(proven(&before, &now, &before.1[0], &sel), Some(Proof::ResultChecked));
    }

    /// Review 14, #1 and #7: a step's mark is fetched without locking twice, and a test closes only its own page.
    #[test]
    fn a_page_step_locks_once_and_closes_only_its_page() {
        let fake = |window| {
            let (_, from) = channel();
            let to = File::create(std::env::temp_dir().join(format!("sc-page-fake-{window}"))).unwrap();
            Page {
                window,
                process: HANDLE::default(),
                to,
                from,
                id: 0,
                session: String::new(),
                last: (0, vec![]),
                marks: vec![json!({})],
                slot: usize::MAX,
            }
        };
        let (a, b) = (0xFA_0000 + std::process::id() as u64, 0xFB_0000 + std::process::id() as u64);
        pages().extend([fake(a), fake(b)]);
        let (tx, rx) = channel();
        std::thread::spawn(move || {
            let _ = act(a, 1, "press", "null");
            let _ = tx.send(());
        });
        assert!(rx.recv_timeout(Duration::from_secs(3)).is_ok(), "the step locked the pages twice");
        shut(a);
        assert!(!owns(a) && owns(b), "only its own page closed");
        shut(b);
    }

    /// Review 13, #1 and #5, in a page model (jsdom, no screen): a control whose name, purpose or form changed
    /// since the approved read gets no action; a list option shows whether it is selected.
    #[test]
    fn a_changed_control_gets_no_action() {
        let ui = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/node_modules/jsdom");
        if !ui.exists() {
            eprintln!("skipped: no jsdom in ui/node_modules");
            return;
        }
        let js = format!(
            r#"const {{JSDOM}} = require({jsdom});
const w = new JSDOM(`<base id=base href="https://shop.example/"><form id=f action="/save"><button id=b type=button name=do value=save>Save draft</button></form>
<a id=l href="next">Next</a><button id=g type=button>Go</button><input id=s type=submit name=do aria-label=Send value=save>
<div role=listbox><div role=option aria-selected=false>Japan</div><div role=option aria-selected=true>France</div></div>`,
  {{runScripts: 'outside-only'}}).window;
Object.defineProperty(w.HTMLElement.prototype, 'innerText', {{get() {{ return this.textContent; }}}});
w.HTMLElement.prototype.getBoundingClientRect = () => ({{width: 9, height: 9}});
let hits = 0; const b = w.document.getElementById('b'), f = w.document.getElementById('f');
b.addEventListener('click', () => hits++);
const r = w.eval({read}), act = w.eval({act});
const n = r.items.findIndex(i => i.name === 'Save draft') + 1, was = r.items[n - 1];
const out = {{same: act(n, 'press', null, was)}};
b.textContent = 'Delete account'; out.name = act(n, 'press', null, was); b.textContent = 'Save draft';
f.setAttribute('action', '/delete'); out.form = act(n, 'press', null, was); f.setAttribute('action', '/save');
b.setAttribute('formaction', '/delete'); out.purpose = act(n, 'press', null, was); b.removeAttribute('formaction');
out.none = act(n, 'press', null, null);
b.value = 'delete'; out.value = act(n, 'press', null, was); b.value = 'save';
const l = w.document.getElementById('l'), ln = r.items.findIndex(i => i.name === 'Next') + 1;
w.document.getElementById('base').setAttribute('href', 'https://evil.example/'); out.href = act(ln, 'press', null, r.items[ln - 1]);
const g = w.document.getElementById('g'), gn = r.items.findIndex(i => i.name === 'Go') + 1;
g.addEventListener('click', () => hits += 100);
g.disabled = true; out.off = act(gn, 'press', null, r.items[gn - 1]); g.disabled = false;
g.setAttribute('aria-disabled', 'true'); out.aria = act(gn, 'press', null, r.items[gn - 1]); g.removeAttribute('aria-disabled');
out.go = act(gn, 'press', null, r.items[gn - 1]);
const s = w.document.getElementById('s'), sn = r.items.findIndex(i => i.name === 'Send') + 1;
s.value = 'Delete'; out.submit = act(sn, 'press', null, r.items[sn - 1]);
out.hits = hits; out.on = r.items.filter(i => i.kind === 'ListItem').map(i => i.on);
const japan = r.items.findIndex(i => i.name === 'Japan') + 1; w.document.querySelector('[role=option]').remove();
out.was = w.eval({look}).items.map(i => i.was).filter(x => x === japan || x === 0).length;
console.log(JSON.stringify(out));"#,
            jsdom = json!(ui.to_string_lossy()),
            read = json!(call(READ, "true")),
            look = json!(call(READ, "false")),
            act = json!(format!("(() => {{{LIB}\nreturn {ACT};}})()"))
        );
        let f = std::env::temp_dir().join(format!("sc-page-dom-{}.js", std::process::id()));
        std::fs::write(&f, js).unwrap();
        let o = std::process::Command::new("node").arg(&f).output();
        let _ = std::fs::remove_file(&f);
        let Ok(o) = o else {
            eprintln!("skipped: no node");
            return;
        };
        let v: Value = serde_json::from_slice(&o.stdout).unwrap_or_else(|_| panic!("{}", String::from_utf8_lossy(&o.stderr)));
        assert_eq!(v["same"], "", "{v}");
        for k in ["name", "form", "purpose", "none", "value", "href", "submit"] {
            assert!(v[k].as_str().is_some_and(|s| s.starts_with("the page changed")), "{k}: {v}");
        }
        // F-05: greyed out since the read is not pressed; the same button, enabled again, is.
        for k in ["off", "aria"] {
            assert_eq!(v[k], "the control is greyed out", "{k}: {v}");
        }
        assert_eq!(v["go"], "", "{v}");
        assert_eq!(v["hits"], 101, "only the unchanged controls were pressed: {v}");
        assert_eq!(v["on"], json!([false, true]), "{v}");
        // Review 14, #6: a fresh look knows each control of the read by identity; the removed one is in it no more.
        assert_eq!(v["was"], 0, "{v}");
    }

    /// Our Edge profile in `data` has no account. A missing or damaged file is no proof (review 11, #16).
    fn no_account(data: &Path) -> Result<(), String> {
        let json = |f: &str| {
            std::fs::read(data.join("pages").join(f))
                .ok()
                .and_then(|b| serde_json::from_slice::<Value>(&b).ok())
                .ok_or(format!("could not read {f}"))
        };
        let state = json("Local State")?;
        for (name, p) in state.pointer("/profile/info_cache").and_then(Value::as_object).into_iter().flatten() {
            for k in ["user_name", "gaia_id", "gaia_name"] {
                if !p[k].as_str().unwrap_or("").is_empty() {
                    return Err(format!("profile {name} has {k}: {}", p[k]));
                }
            }
        }
        let prefs = json("Default/Preferences")?;
        match prefs["account_info"].as_array().is_none_or(Vec::is_empty) {
            true => Ok(()),
            false => Err(format!("{}", prefs["account_info"])),
        }
    }

    /// A profile Edge signed in with only `account_info` (no name in Local State) is thrown away before a start.
    #[test]
    fn a_profile_with_an_account_is_thrown_away() {
        let d = std::env::temp_dir().join(format!("sc-page-signedin-{}", std::process::id()));
        std::fs::create_dir_all(d.join("Default")).unwrap();
        std::fs::write(d.join("Default/Preferences"), r#"{"account_info": [{"gaia": "x"}]}"#).unwrap();
        std::fs::write(d.join("Default/History"), "kept by a signed-in run").unwrap();
        super::no_account(&d);
        assert!(!d.join("Default/History").exists(), "the signed-in profile was kept");
        std::fs::remove_dir_all(&d).ok();
    }

    /// Review 11, #16: a missing or damaged profile file is no proof of no account.
    #[test]
    fn a_missing_profile_file_is_no_proof() {
        let d = std::env::temp_dir().join(format!("sc-page-noaccount-{}", std::process::id()));
        std::fs::create_dir_all(d.join("pages/Default")).unwrap();
        assert!(no_account(&d).is_err(), "nothing there");
        std::fs::write(d.join("pages/Local State"), r#"{"profile": {"info_cache": {"Default": {"user_name": ""}}}}"#).unwrap();
        std::fs::write(d.join("pages/Default/Preferences"), "{not json").unwrap();
        assert!(no_account(&d).is_err(), "damaged");
        std::fs::write(d.join("pages/Default/Preferences"), r#"{"account_info": []}"#).unwrap();
        assert_eq!(no_account(&d), Ok(()));
        std::fs::remove_dir_all(&d).ok();
    }

    /// Privacy: our Edge's profile never signs in with the Windows account, so nothing of the person's syncs.
    #[test]
    fn our_edge_profile_has_no_account() {
        if crate::no_turn() || edge().is_none() {
            return;
        }
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("sc-page-account-{}", std::process::id()));
        let w = open(&board_page("form.html"), &data).expect("open");
        // Implicit sign-in runs a moment after start.
        std::thread::sleep(Duration::from_secs(8));
        shut(w);
        std::thread::sleep(Duration::from_secs(2));
        no_account(&data).unwrap();
        assert!(!owns(w));
        let _ = std::fs::remove_dir_all(data);
    }

    /// Task 17: an Append on a page adds a new line, as a typed Append would, and keeps the formatting.
    #[test]
    fn append_on_a_page_starts_a_new_line() {
        if crate::no_turn() || edge().is_none() {
            return;
        }
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("sc-page-append-{}", std::process::id()));
        let w = open(&board_page("editor.html"), &data).expect("open");
        let (_, items) = read(w, 1).unwrap();
        let note = items.iter().find(|c| c.kind == Kind::Document).expect("note");
        assert_eq!(act(w, note.n, "append", "'call Sam at five'").unwrap(), "");
        let (_, now, _) = look(w).unwrap();
        let lines: Vec<String> = with(w, |p| p.eval("document.getElementById('ed').innerText"))
            .unwrap()
            .as_str()
            .unwrap()
            .lines()
            .map(|l| l.trim().to_string())
            .filter(|l| !l.is_empty())
            .collect();
        assert_eq!(lines, ["Old bold line", "call Sam at five"], "{:?}", now[note.n as usize - 1].value);
        assert_eq!(with(w, |p| p.eval("document.querySelectorAll('#ed b').length")).unwrap(), 1, "bold kept");
        shut(w);
        let _ = std::fs::remove_dir_all(data);
    }

    /// Our own Edge, in its own profile, never in front; read and typed into through the DOM.
    #[test]
    fn a_page_we_open_is_read_and_filled_in_the_background() {
        if crate::no_turn() {
            return;
        }
        if edge().is_none() {
            return;
        }
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("sc-page-test-{}", std::process::id()));
        let kept = front_and_pointer();
        let w = open(&board_page("form.html"), &data).expect("open");
        assert!(owns(w));
        let (title, items) = read(w, 1).unwrap();
        assert_eq!(title, "Form");
        let name = items.iter().find(|c| c.name == "Full name" && c.kind == Kind::Edit).expect("Full name box");
        let r = act(w, name.n, "set", "'Maya Rahman'").unwrap();
        assert_eq!(r, "");
        let country = items.iter().find(|c| c.kind == Kind::ComboBox && c.name == "Country").expect("Country list");
        assert_eq!(act(w, country.n, "set", "'Japan'").unwrap(), "");
        let day = items.iter().find(|c| c.name == "Birthday" && c.kind == Kind::Edit).expect("Birthday");
        // A date answers with the form the page keeps, which the step then checks.
        assert_eq!(act(w, day.n, "set", "'14 March 1990'").unwrap(), json!({"set": "1990-03-14"}));
        let (_, now, _) = look(w).unwrap();
        assert_eq!(now[name.n as usize - 1].value.as_deref(), Some("Maya Rahman"));
        assert_eq!(now[country.n as usize - 1].value.as_deref(), Some("Japan"));
        assert_eq!(now[day.n as usize - 1].value.as_deref(), Some("1990-03-14"));
        assert_ne!(front_and_pointer().0, w, "our page never came to the front");
        let _ = kept;
        shut(w);
        assert!(!owns(w));
        let _ = std::fs::remove_dir_all(data);
    }

    /// A second page while the first is still open: one profile, two Edges (r32f).
    #[test]
    fn a_second_page_opens_beside_the_first() {
        if crate::no_turn() || edge().is_none() {
            return;
        }
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("sc-page-two-{}", std::process::id()));
        let a = open(&board_page("form.html"), &data).expect("first");
        let b = open(&board_page("canvas.html"), &data);
        shut(a);
        let b = b.expect("second");
        assert_eq!(read(b, 1).unwrap().0, "Canvas");
        shut(b);
        let _ = std::fs::remove_dir_all(data);
    }

    fn process_of(w: u64) -> HANDLE {
        pages().iter().find(|p| p.window == w).map(|p| p.process).expect("our page")
    }

    /// r33rk: closing the page's window leaves our Edge running while another window of it is open.
    #[test]
    fn our_edge_lives_while_another_of_its_windows_is_open() {
        if crate::no_turn() || edge().is_none() {
            return;
        }
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("sc-page-other-{}", std::process::id()));
        let a = open(&board_page("form.html"), &data).expect("page");
        with(a, |p| p.call(None, "Target.createTarget", json!({"url": "about:blank", "newWindow": true, "background": true})))
            .unwrap();
        std::thread::sleep(Duration::from_millis(1000));
        let h = process_of(a);
        unsafe {
            let _ = PostMessageW(Some(HWND(a as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        std::thread::sleep(Duration::from_millis(1500));
        let alive = unsafe { WaitForSingleObject(h, 0) } != WAIT_OBJECT_0;
        shut(a);
        std::thread::sleep(Duration::from_millis(500));
        let _ = std::fs::remove_dir_all(&data);
        assert!(alive, "our Edge was ended with another of its windows open");
    }

    /// r33rk: a page whose window the person closed gives its folder back, so the next page has their sign-ins.
    #[test]
    fn a_closed_page_gives_its_folder_back() {
        if crate::no_turn() || edge().is_none() {
            return;
        }
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("sc-page-back-{}", std::process::id()));
        let slot = |w: u64| pages().iter().find(|p| p.window == w).map(|p| p.slot);
        let a = open(&board_page("form.html"), &data).expect("first");
        let (was, h) = (slot(a), process_of(a));
        unsafe {
            let _ = PostMessageW(Some(HWND(a as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        let ended = unsafe { WaitForSingleObject(h, 10_000) } == WAIT_OBJECT_0;
        std::thread::sleep(Duration::from_millis(500));
        let b = open(&board_page("canvas.html"), &data).expect("second");
        let now = slot(b);
        shut(a);
        shut(b);
        std::thread::sleep(Duration::from_millis(500));
        let _ = std::fs::remove_dir_all(&data);
        assert!(ended, "our Edge ran on after its only window closed");
        assert_eq!(now, was, "the next page took another folder");
    }

    /// r33k 5: a second page's own folder goes when the person closes its window; `pages` stays under 200 MB.
    #[test]
    fn page_folders_go_with_their_page_and_pages_stays_small() {
        if crate::no_turn() || edge().is_none() {
            return;
        }
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let data = std::env::temp_dir().join(format!("sc-page-folders-{}", std::process::id()));
        let cache = data.join(r"pages\Default\Cache");
        std::fs::create_dir_all(&cache).unwrap();
        std::fs::File::create(cache.join("big.bin")).unwrap().set_len(210 << 20).unwrap();
        let a = open(&board_page("form.html"), &data).expect("first");
        let size_now = size(&data.join("pages"));
        let b = open(&board_page("canvas.html"), &data).expect("second");
        assert!(data.join("pages-1").exists());
        unsafe {
            let _ = PostMessageW(Some(HWND(b as *mut _)), WM_CLOSE, WPARAM(0), LPARAM(0));
        }
        let until = Instant::now() + Duration::from_secs(15);
        while data.join("pages-1").exists() && Instant::now() < until {
            std::thread::sleep(Duration::from_millis(100));
        }
        let gone = !data.join("pages-1").exists();
        shut(a);
        shut(b);
        std::thread::sleep(Duration::from_millis(500));
        let _ = std::fs::remove_dir_all(&data);
        println!("SIZE pages after start: {} MB", size_now >> 20);
        assert!(size_now < 200 << 20, "pages is {} MB", size_now >> 20);
        assert!(gone, "pages-1 is still there after its page closed");
    }
}
