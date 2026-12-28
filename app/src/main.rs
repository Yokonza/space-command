//! space-command.exe: windows, tray and Tauri commands around `app::App`.
//! `--check` checks every part without windows and prints JSON. `--run "text"` runs one request
//! without windows and prints every event as a JSON line (for tests). `--tray` starts hidden.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

mod app;
mod cli;
mod commands;
mod early;
mod hands;
mod keys;
mod mcp_server;
mod net;
mod quick;
mod report;
mod runtime;
mod schedule;
mod store;
mod tongue;
mod update;
mod voice;
mod win;

use app::{App, Ui, lock};
use cli::*;
use commands::*;
use serde_json::{Value, json};
use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};
use tauri::menu::{Menu, MenuItem, PredefinedMenuItem};
use tauri::tray::{MouseButton, MouseButtonState, TrayIconBuilder, TrayIconEvent};
use tauri::{AppHandle, Emitter, Manager, State, WebviewUrl, WebviewWindow, WebviewWindowBuilder, WindowEvent};

#[derive(Default)]
struct TrayItems {
    pause: Mutex<Option<MenuItem<tauri::Wry>>>,
    hide: Mutex<Option<MenuItem<tauri::Wry>>>,
}

struct TauriUi {
    app: AppHandle,
    tray: Arc<TrayItems>,
}

/// Where Hands last acted; the overlay covers that monitor. None: the main monitor.
static SPOT: Mutex<Option<(f64, f64)>> = Mutex::new(None);

/// The character is wanted at all (`hide_character`), and what of Hands or a guide shows on the screen now.
static WANTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static SHOWN: Mutex<BTreeSet<&str>> = Mutex::new(BTreeSet::new());
/// What stood on the screen fades until then.
static FADES: Mutex<Option<Instant>> = Mutex::new(None);
const FADE: Duration = Duration::from_millis(2500);

fn at_work() -> bool {
    !lock(&SHOWN).is_empty() || lock(&FADES).is_some_and(|t| Instant::now() < t)
}

/// Something was asked and goes on, and until when the last words of it can be read.
static ASKED: Mutex<(bool, Option<Instant>)> = Mutex::new((false, None));
/// The longest a caption stays (`readingMs`, captions.ts), with its fade.
const READ: Duration = Duration::from_secs(12);

/// Keeps `ASKED`. True: words or an end came, so the overlay looks again after `READ`.
fn keep_asked(asked: &mut (bool, Option<Instant>), event: &str, p: &Value) -> bool {
    let was = asked.0;
    if event == "mood" {
        asked.0 = p["mood"] != "idle" && p["mood"] != "paused" && p["until_ms"].is_null();
    }
    let new = was && !asked.0 || matches!(event, "reply" | "task" | "undo" | "sending" | "dictation") && !only_ends(p);
    if new {
        asked.1 = Some(Instant::now() + READ);
    }
    new
}

fn asked_now() -> bool {
    let a = lock(&ASKED);
    a.0 || a.1.is_some_and(|t| Instant::now() < t)
}

/// The main window has the ship itself, so in front it is the only one; a game, film or slides on the whole screen have it
/// for themselves until something is asked. Work in another program always shows.
fn overlay_shows(wanted: bool, main_in_front: bool, at_work: bool, full_screen: bool, asked: bool) -> bool {
    at_work || wanted && !main_in_front && (!full_screen || asked)
}

/// "Hide when idle" is on, so the page shows nothing while the character is idle.
static HIDES_IDLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
static IDLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);
/// Whether the overlay's page listens, and until it does, the events for it.
static WAITING: Mutex<(bool, Vec<(String, Value)>)> = Mutex::new((false, vec![]));
/// What the overlay's page draws. "state" it reads by itself; "level" and "speak_level" only move what shows already.
const DRAWN: [&str; 11] =
    ["mood", "reply", "task", "undo", "control", "numbers", "marks", "sending", "dictation", "guide", "activity"];

/// Those with places on the screen (`to_overlay`).
const PLACED: [&str; 5] = ["control", "numbers", "guide", "marks", "activity"];

/// The overlay has nothing to show, now and until the next event.
fn overlay_empty(wanted: bool, hides_idle: bool, idle: bool, at_work: bool) -> bool {
    !at_work && (!wanted || hides_idle && idle)
}

fn nothing_shows() -> bool {
    use std::sync::atomic::Ordering::SeqCst;
    overlay_empty(WANTED.load(SeqCst), HIDES_IDLE.load(SeqCst), IDLE.load(SeqCst), at_work())
}

/// The overlay is needed: shown as it is, or made again after its rest.
fn want_overlay(app: &AppHandle) {
    let exists = app.get_webview_window("overlay").is_some();
    let how = lock(&OVERLAY).open(exists, "");
    match how {
        Open::Show => {
            wake_overlay(app);
            settle_overlay(app);
        }
        Open::Wait => {}
        Open::Make => {
            let app = app.clone();
            // Off the main thread: making a window there can hang on Windows.
            tauri::async_runtime::spawn(async move {
                gone(&app, "overlay").await;
                if let Err(e) = make_overlay(&app) {
                    eprintln!("overlay: {e}");
                }
                lock(&OVERLAY).made();
                rest_overlay(&app);
            });
        }
    }
}

/// Once the overlay has shown nothing for `QUIET`, its page sleeps: made again it takes 0.5 to 2.5 s, and the aura came when
/// a short order was over. Only when Windows is short of memory the page ends, and with the last one the whole web engine.
fn rest_overlay(app: &AppHandle) {
    rest_overlay_in(app, rest_time(QUIET));
}

/// A page made with nothing to show yet sleeps as soon as it listens.
pub(crate) fn rest_new_overlay(app: &AppHandle) {
    rest_overlay_in(app, Duration::from_secs(2));
}

fn rest_overlay_in(app: &AppHandle, wait: Duration) {
    if !nothing_shows() || app.get_webview_window("overlay").is_none() {
        return;
    }
    let mut slot = lock(&OVERLAY);
    let (n, app) = (slot.hide(), app.clone());
    slot.timer = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep(wait).await;
        let Some(w) = app.get_webview_window("overlay") else { return };
        {
            // The lock is held until the page is told, so an event that comes now wakes it after this and not before.
            let mut slot = lock(&OVERLAY);
            if !slot.asleep {
                if !slot.sleep(n, !nothing_shows()) {
                    return;
                }
                let _ = w.hide();
                sleeps(&w, true);
            }
        }
        rest_bar(&app);
        while !win::memory_is_short() {
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        // First, so an event from here on waits for the next page, or `nothing_shows` knows of it.
        let heard = std::mem::take(&mut lock(&WAITING).0);
        let closes = lock(&OVERLAY).may_close(n, !nothing_shows());
        if !closes || w.destroy().is_err() {
            if closes {
                lock(&OVERLAY).kept();
                sleeps(&w, false);
            }
            if heard {
                let to = app.clone();
                let _ = app.run_on_main_thread(move || tell_waiting(&to));
            }
            return;
        }
        if let Some(hot) = app.try_state::<Arc<Hot>>() {
            hot.end();
        }
        rest_bar(&app);
    }));
}

/// Something for the overlay to show came: its page goes on from where it slept, before it hears of it.
fn wake_overlay(app: &AppHandle) {
    let Some(w) = app.get_webview_window("overlay") else { return };
    {
        let mut slot = lock(&OVERLAY);
        if !slot.wake() {
            return;
        }
        sleeps(&w, false);
    }
    // Microsoft does not say what becomes of what is sent to a page that sleeps, so it gets the newest state now.
    if let Some(a) = app.try_state::<Arc<App>>() {
        let _ = app.emit_to("overlay", "state", a.state());
    }
    settle_overlay(app);
}

/// What stands now, for a page that was not there to hear of it: only shown again, nothing is sent or started by it.
static STANDS: Mutex<BTreeMap<String, Value>> = Mutex::new(BTreeMap::new());

/// Keeps what an event leaves standing, and drops it with its end.
fn keep_standing(all: &mut BTreeMap<String, Value>, event: &str, p: &Value) {
    let on = match event {
        "task" => matches!(p["status"].as_str(), Some("running" | "waiting")),
        "mood" => p["mood"] != "idle" && p["until_ms"].is_null(),
        "asking" => !p.is_null(),
        _ => match shows(event, p) {
            Some(on) => on,
            None => return,
        },
    };
    if on {
        all.insert(event.into(), p.clone());
    } else if event != "task" || all.get("task").is_some_and(|t| t["id"] == p["id"]) {
        all.remove(event);
    }
}

fn standing() -> Vec<(String, Value)> {
    let all = lock(&STANDS);
    let order = ["mood", "asking", "task", "control", "numbers", "marks", "guide", "activity"];
    order.iter().filter_map(|e| Some((e.to_string(), all.get(*e)?.clone()))).collect()
}

/// The main window's or the bar's page listens. The overlay's says so itself (`overlay_ready`).
pub(crate) fn tell_standing(w: &WebviewWindow) {
    for (event, payload) in standing() {
        let _ = w.app_handle().emit_to(w.label(), &event, payload);
    }
}

/// How long a page whose process ended waits before it loads again: at once, but one that failed again right after it was
/// loaded (`ago`) only every 10 s, so it neither stays empty for ever nor goes round and round.
fn loads_after(ago: Option<Duration>) -> Duration {
    if ago.is_some_and(|t| t < Duration::from_secs(5)) { Duration::from_secs(10) } else { Duration::ZERO }
}

/// A page whose process ended (short of memory, a fault, ended by hand) loads again: without this its window stays empty
/// until the app starts anew. The end of the whole web engine is not this: every window is lost then, not only its page.
fn comes_back(w: &WebviewWindow) {
    let me = w.clone();
    let _ = w.with_webview(move |pw| {
        use webview2_com::{Microsoft::Web::WebView2::Win32::*, ProcessFailedEventHandler};
        let last = std::cell::Cell::new(None::<std::time::Instant>);
        let ended = ProcessFailedEventHandler::create(Box::new(move |_, args| {
            let mut kind = COREWEBVIEW2_PROCESS_FAILED_KIND::default();
            if let Some(args) = args {
                // SAFETY: a COM call on what WebView2 hands this handler, on its own thread.
                unsafe { args.ProcessFailedKind(&mut kind)? };
            }
            if kind == COREWEBVIEW2_PROCESS_FAILED_KIND_RENDER_PROCESS_EXITED {
                let wait = loads_after(last.get().map(|t| t.elapsed()));
                last.set(Some(std::time::Instant::now() + wait));
                eprintln!("{}: its page ended, loads again in {} s", me.label(), wait.as_secs());
                let w = me.clone();
                tauri::async_runtime::spawn(async move {
                    tokio::time::sleep(wait).await;
                    load_again(&w);
                });
            }
            Ok(())
        }));
        let mut token = Default::default();
        // SAFETY: a COM call on the live controller Tauri hands us, on its own thread.
        let _ = unsafe { pw.controller().CoreWebView2().and_then(|v| v.add_ProcessFailed(&ended, &mut token)) };
    });
}

fn load_again(w: &WebviewWindow) {
    let slot = match w.label() {
        "overlay" => {
            // It hears nothing until it listens again: what stands is told first then, and what comes meanwhile after it.
            let mut waiting = lock(&WAITING);
            waiting.0 = false;
            waiting.1 = standing().into_iter().filter(|(e, _)| DRAWN.contains(&e.as_str())).collect();
            Some(&OVERLAY)
        }
        "bar" => Some(&BAR),
        _ => None,
    };
    // One that slept is awake to load; it rests again as after its first start.
    if slot.is_some_and(|s| lock(s).wake()) {
        sleeps(w, false);
    }
    let _ = w.reload();
    if w.label() == "bar" && !w.is_visible().unwrap_or(true) {
        rest_bar(w.app_handle());
    }
}

/// A hidden page stops fully, its memory free for others, or goes on (Microsoft: `TrySuspend`, best effort). It must be
/// invisible for the web engine too, which Tauri's `hide` does not say.
fn sleeps(w: &WebviewWindow, on: bool) {
    let _ = w.with_webview(move |pw| {
        use webview2_com::{Microsoft::Web::WebView2::Win32::ICoreWebView2_3, TrySuspendCompletedHandler};
        use wv_core::Interface;
        let c = pw.controller();
        // SAFETY: COM calls on the live controller Tauri hands us, on its own thread.
        unsafe {
            let _ = c.SetIsVisible(!on);
            if let Ok(v) = c.CoreWebView2().and_then(|v| v.cast::<ICoreWebView2_3>()) {
                let _ = if on { v.TrySuspend(&TrySuspendCompletedHandler::create(Box::new(|_, _| Ok(())))) } else { v.Resume() };
            }
        }
    });
}

/// The bar sleeps at rest too, its draft kept: made again, its page takes about 150 ms to take typing, and the first letters
/// were lost. It ends only when Windows is short of memory.
fn rest_bar(app: &AppHandle) {
    if app.get_webview_window("bar").is_none() {
        return;
    }
    let mut slot = lock(&BAR);
    let (n, app) = (slot.hide(), app.clone());
    slot.timer = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep(rest_time(QUIET)).await;
        let Some(w) = app.get_webview_window("bar") else { return };
        if w.is_visible().unwrap_or(true) {
            return;
        }
        if !lock(&BAR).asleep {
            let _ = w.eval("localStorage.setItem('sc.bar.draft',document.querySelector('input')?.value??'')");
            tokio::time::sleep(Duration::from_millis(300)).await;
            // As the overlay's: opened just now, it is not put to sleep.
            let mut slot = lock(&BAR);
            if !slot.sleep(n, false) {
                return;
            }
            sleeps(&w, true);
        }
        while !win::memory_is_short() {
            tokio::time::sleep(Duration::from_secs(30)).await;
        }
        if lock(&BAR).may_close(n, false) && w.destroy().is_err() {
            lock(&BAR).kept();
            sleeps(&w, false);
        }
    }));
}

/// The end of something, nothing to wake a page for.
fn only_ends(p: &Value) -> bool {
    p.is_null() || p["mood"] == "idle" || p["on"] == false || p["kind"] == "none"
}

/// Keeps an event the overlay's page cannot hear yet. False: it hears it, or it is nothing to wake it for (`wakes`), as
/// the end of something it never showed.
fn wait_for_page((listens, waiting): &mut (bool, Vec<(String, Value)>), event: &str, p: &Value, wakes: bool) -> bool {
    if *listens || (only_ends(p) || !wakes) && waiting.is_empty() {
        return false;
    }
    waiting.push((event.into(), p.clone()));
    true
}

/// The overlay's page listens: it gets what came while it was made. Only on the main thread: `again` asks for windows
/// there, and with the lock held another thread would wait for ever.
pub(crate) fn tell_waiting(app: &AppHandle) {
    // Held to the end, so an event that comes now is not told before the older ones.
    let mut waiting = lock(&WAITING);
    let Some(a) = app.try_state::<Arc<App>>() else { return };
    for (event, payload) in waiting.1.drain(..) {
        a.ui.again(&event, payload);
    }
    waiting.0 = true;
}

/// Waits until a closing window is fully gone.
async fn gone(app: &AppHandle, label: &str) {
    for _ in 0..200 {
        if app.get_webview_window(label).is_none() {
            break;
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
    }
}

/// Shows or hides the overlay by `overlay_shows`.
fn main_in_front(app: &AppHandle) -> bool {
    app.get_webview_window("main").is_some_and(|m| m.hwnd().is_ok_and(|h| win::in_front(win::hwnd(h.0))))
}

fn settle_overlay(app: &AppHandle) {
    let Some(w) = app.get_webview_window("overlay") else { return };
    let shown = w.is_visible().unwrap_or(false);
    // The bar or the tray's menu over the main window is no other program: then it stays as it was.
    let front = app.get_webview_window("main").is_some_and(|m| {
        m.hwnd().is_ok_and(|h| win::in_front(win::hwnd(h.0)))
            || !shown && win::we_are_in_front() && m.is_visible().unwrap_or(false)
    });
    let full = w.hwnd().is_ok_and(|h| win::full_screen_over(win::hwnd(h.0)));
    let wanted = WANTED.load(std::sync::atomic::Ordering::SeqCst);
    let on = !lock(&OVERLAY).asleep && overlay_shows(wanted, front, at_work(), full, asked_now());
    if shown != on {
        let _ = if on { w.show() } else { w.hide() };
        if on {
            let _ = app.emit("front", main_in_front(app)); // it may have come in front while the page did not show
        }
        if let Some(hot) = app.try_state::<Arc<Hot>>() {
            hot.fit();
        }
    }
}

/// The same a moment later: while the front changes Windows names no window, and the last step's mark goes just before
/// the next one's comes.
fn settle_overlay_soon(app: &AppHandle) {
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_millis(200)).await;
        settle_overlay(&app);
        let _ = app.emit("front", main_in_front(&app)); // the caption looks again at what is behind it
    });
}

/// Another window came in front.
static APP: std::sync::OnceLock<AppHandle> = std::sync::OnceLock::new();
fn new_front() {
    if let Some(app) = APP.get() {
        settle_overlay_soon(app);
    }
}

/// The marks go: the window stays for their fade, also with our main window in front.
fn fade(app: &AppHandle) {
    *lock(&FADES) = Some(Instant::now() + FADE);
    let app = app.clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(FADE).await;
        settle_overlay(&app);
        rest_overlay(&app);
    });
}

/// What an event of Hands or a guide leaves on the screen: something, or nothing any more. None: it says neither.
fn shows(event: &str, payload: &Value) -> Option<bool> {
    match event {
        "control" => Some(payload["on"] == true),
        "numbers" | "guide" | "marks" => Some(!payload.is_null()),
        "activity" => match payload["kind"].as_str()? {
            "typing" | "clicking" | "scrolling" | "opening" => Some(true),
            "none" => Some(false),
            _ => None,
        },
        _ => None,
    }
}

impl TauriUi {
    /// Something shows or moves: `watch_overlay` fits the overlay to its screen.
    fn look_again(&self) {
        if let Some(hot) = self.app.try_state::<Arc<Hot>>() {
            hot.fit();
        }
    }

    /// Hands' areas are physical screen pixels; the overlay page gets its own CSS pixels `[x, y, w, h]`.
    /// The overlay first moves to the monitor of the first area, so mixed scaling stays exact.
    /// Numbers and marks on other monitors go to a window of their own there (`more_marks`).
    fn to_overlay(&self, event: &str, p: &mut Value) {
        if matches!(event, "numbers" | "marks") {
            let mut more = BTreeMap::new();
            if let (Value::Array(list), Some(w)) = (&mut *p, self.app.get_webview_window("overlay")) {
                more = win::by_screen(list, &screens(&w));
            }
            more_marks(&self.app, event, more);
        }
        let rect = |a: &Value| -> Option<[i64; 4]> { serde_json::from_value(a.clone()).ok() };
        let mut areas: Vec<&mut Value> = match p {
            Value::Array(list) => list.iter_mut().map(|i| &mut i["area"]).collect(),
            // `activity` has only a point.
            Value::Object(o) if event == "activity" => {
                if let Some(at) = o.get_mut("at").filter(|a| a.is_array()) {
                    let r = json!([at[0], at[1], at[0], at[1]]);
                    let mut spot = json!({"area": r});
                    self.to_overlay("control", &mut spot);
                    *at = json!([spot["area"][0], spot["area"][1]]);
                }
                return;
            }
            Value::Object(o) => {
                o.iter_mut().filter(|(k, _)| matches!(k.as_str(), "area" | "pointer" | "window")).map(|(_, v)| v).collect()
            }
            _ => return,
        };
        let (Some(w), Some([l, t, r, b])) = (self.app.get_webview_window("overlay"), areas.iter().find_map(|a| rect(a))) else {
            return;
        };
        let spot = ((l + r) as f64 / 2.0, (t + b) as f64 / 2.0);
        let Ok(Some(m)) = w.monitor_from_point(spot.0, spot.1) else { return };
        *lock(&SPOT) = Some(spot);
        fit_overlay(&w);
        let (o, k) = (*m.position(), m.scale_factor()); // as `fit_overlay`
        for a in areas.iter_mut() {
            if let Some(r) = rect(a) {
                **a = json!(win::to_css(r, [o.x, o.y], k));
            }
        }
    }
}

/// The aura and our pointer: a sign that the app acts right now.
fn works(event: &str) -> bool {
    matches!(event, "control" | "activity")
}

/// What the app shows, one after the other on a thread of its own: most window and tray calls wait for the main thread,
/// which is busy for seconds while a page is made after its rest, and the order waited with them.
struct Behind {
    ui: Arc<dyn Ui>,
    line: std::sync::mpsc::Sender<Shown>,
    /// Counts the person's stops: work told of before the newest one shows no more.
    stops: Arc<std::sync::atomic::AtomicU64>,
}
type Shown = Box<dyn FnOnce(&dyn Ui) + Send>;
impl Behind {
    fn new(ui: Arc<dyn Ui>) -> Self {
        let (line, next) = std::sync::mpsc::channel::<Shown>();
        let on = ui.clone();
        std::thread::spawn(move || {
            for show in next {
                // One that crashes is lost alone, not everything after it.
                let _ = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| show(&*on)));
            }
        });
        Self { ui, line, stops: Arc::default() }
    }
    fn later(&self, show: impl FnOnce(&dyn Ui) + Send + 'static) {
        let _ = self.line.send(Box::new(show));
    }
}
impl Ui for Behind {
    fn emit(&self, event: &str, payload: Value) {
        use std::sync::atomic::Ordering::SeqCst;
        let event = event.to_string();
        if !(works(&event) && shows(&event, &payload) == Some(true)) {
            return self.later(move |ui| ui.emit(&event, payload));
        }
        let (stops, told) = (self.stops.clone(), self.stops.load(SeqCst));
        self.later(move |ui| {
            if stops.load(SeqCst) == told {
                ui.emit(&event, payload);
            }
        });
    }
    fn stopped(&self) {
        self.stops.fetch_add(1, std::sync::atomic::Ordering::SeqCst);
        self.ui.stopped();
    }
    /// At once: `tell_waiting` holds back what came later until these are told.
    fn again(&self, event: &str, payload: Value) {
        self.ui.again(event, payload);
    }
    fn show_main(&self, page: &str) {
        let page = page.to_string();
        self.later(move |ui| ui.show_main(&page));
    }
    fn show_bar(&self, on: bool) {
        self.later(move |ui| ui.show_bar(on));
    }
    fn show_overlay(&self, on: bool) {
        self.later(move |ui| ui.show_overlay(on));
    }
    fn refresh(&self, s: &store::AppState) {
        let s = s.clone();
        self.later(move |ui| ui.refresh(&s));
    }
    fn notify(&self, title: &str, text: &str) {
        let (title, text) = (title.to_string(), text.to_string());
        self.later(move |ui| ui.notify(&title, &text));
    }
    fn quit(&self) {
        self.ui.quit();
    }
}

impl Ui for TauriUi {
    fn quit(&self) {
        end(&self.app)
    }
    fn stopped(&self) {
        lock(&WAITING).1.retain(|(e, p)| !(works(e) && shows(e, p) == Some(true)));
        lock(&STANDS).retain(|e, _| !works(e));
    }
    fn emit(&self, event: &str, mut payload: Value) {
        if event == "mood" {
            // One with an end goes back to idle by itself.
            IDLE.store(payload["mood"] == "idle" || !payload["until_ms"].is_null(), std::sync::atomic::Ordering::SeqCst);
        }
        keep_standing(&mut lock(&STANDS), event, &payload);
        let asked = asked_now();
        if keep_asked(&mut lock(&ASKED), event, &payload) {
            let app = self.app.clone();
            tauri::async_runtime::spawn(async move {
                tokio::time::sleep(READ).await;
                settle_overlay(&app);
            });
        }
        if !asked && asked_now() {
            settle_overlay(&self.app); // over a full-screen program it was away
        }
        let drawn = DRAWN.contains(&event);
        let stands = shows(event, &payload);
        // With the character hidden its work still shows, and the page is made when the person begins to speak.
        let wakes = WANTED.load(std::sync::atomic::Ordering::SeqCst) || stands == Some(true) || payload["mood"] == "listening";
        // The overlay rests or is being made: it gets this once its page listens.
        if drawn && wait_for_page(&mut lock(&WAITING), event, &payload, wakes) {
            want_overlay(&self.app);
        } else if drawn && wakes && !only_ends(&payload) {
            wake_overlay(&self.app);
        }
        if let Some(name) = PLACED.into_iter().find(|n| *n == event) {
            self.to_overlay(event, &mut payload);
            match stands {
                Some(true) => {
                    let new = lock(&SHOWN).insert(name);
                    settle_overlay(&self.app);
                    if let Some(h) = self.app.get_webview_window("overlay").filter(|_| new).and_then(|w| w.hwnd().ok()) {
                        win::to_the_top(win::hwnd(h.0));
                    }
                }
                Some(false) if lock(&SHOWN).remove(name) => fade(&self.app),
                _ => {}
            }
        }
        // The character and the captions come to the screen the person talks on (`watch_overlay` moves them).
        if event == "mood" && payload["mood"] == "listening" {
            let (x, y) = win::cursor();
            *lock(&SPOT) = Some((x as f64, y as f64));
        }
        if event == "mood" || PLACED.contains(&event) {
            self.look_again();
        }
        let _ = self.app.emit(event, payload);
        if drawn {
            rest_overlay(&self.app);
        }
    }
    fn again(&self, event: &str, mut payload: Value) {
        if PLACED.contains(&event) {
            self.to_overlay(event, &mut payload);
        }
        let _ = self.app.emit_to("overlay", event, payload);
    }
    fn show_main(&self, page: &str) {
        let page = safe_page(page);
        let w = self.app.get_webview_window("main");
        let open = lock(&MAIN).open(w.is_some(), &page);
        match (open, w) {
            (Open::Show, Some(w)) => {
                open_with_motion(&w);
                go(&w, &page);
            }
            (Open::Wait, _) => {}
            // Closed after resting hidden: made again.
            _ => remake_main(self.app.clone(), page),
        }
    }
    fn show_bar(&self, on: bool) {
        let open = |w: &WebviewWindow| {
            if let Some(m) = under_pointer(w) {
                let (a, s) = (m.work_area(), w.outer_size().unwrap_or_default());
                let x = a.position.x + (a.size.width as i32 - s.width as i32) / 2;
                let y = a.position.y + (a.size.height as f64 * 0.28) as i32;
                let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
            }
            memory_low(w, false);
            let _ = w.show();
            take_front(w);
        };
        let w = self.app.get_webview_window("bar");
        if !on {
            return w.iter().for_each(put_away);
        }
        if !has_page(&self.app, "bar.html") {
            return;
        }
        // An order comes soon: a resting overlay is ready for it then.
        if nothing_shows() {
            want_overlay(&self.app);
            rest_overlay(&self.app);
        }
        let how = lock(&BAR).open(w.is_some(), "");
        match (how, w) {
            (Open::Show, Some(w)) => {
                if lock(&BAR).wake() {
                    sleeps(&w, false);
                }
                open(&w)
            }
            (Open::Wait, _) => {} // opened once it is made
            // Made off the main thread: making a window there can hang on Windows.
            _ => {
                let app = self.app.clone();
                tauri::async_runtime::spawn(async move {
                    gone(&app, "bar").await;
                    let made = make_bar(&app);
                    lock(&BAR).made();
                    match made {
                        Ok(w) => open(&w),
                        Err(e) => eprintln!("bar: {e}"),
                    }
                });
            }
        }
    }
    fn show_overlay(&self, on: bool) {
        WANTED.store(on, std::sync::atomic::Ordering::SeqCst);
        if let Some(w) = self.app.get_webview_window("overlay") {
            memory_low(&w, !on);
        }
        if !on {
            settle_overlay(&self.app);
            rest_overlay(&self.app);
        } else if has_page(&self.app, "overlay.html") {
            want_overlay(&self.app);
            // Unhide with our main window behind: while the tray's menu closes, we still seem to be in front.
            settle_overlay_soon(&self.app);
        }
    }
    fn refresh(&self, s: &store::AppState) {
        let show = s.settings["privacy"]["show_in_capture"] == true;
        if win::SHOW_IN_CAPTURE.swap(show, std::sync::atomic::Ordering::SeqCst) != show {
            for w in self.app.webview_windows().values() {
                if let Ok(h) = w.hwnd() {
                    win::exclude_from_capture(win::hwnd(h.0));
                }
            }
        }
        let hides = s.settings["overlay"]["hide_when_idle"] == true;
        if HIDES_IDLE.swap(hides, std::sync::atomic::Ordering::SeqCst) != hides {
            match hides {
                true => rest_overlay(&self.app),
                // It shows again now, also when it rested.
                false if WANTED.load(std::sync::atomic::Ordering::SeqCst) => want_overlay(&self.app),
                false => {}
            }
        }
        if let Some(m) = lock(&self.tray.pause).as_ref() {
            let _ = m.set_text(if s.paused { "Resume" } else { "Pause" });
        }
        if let Some(m) = lock(&self.tray.hide).as_ref() {
            let _ = m.set_text(hide_word(s.hidden));
        }
    }
    /// Not while the main window is in front: it shows the same thing itself. Behind another window nobody sees it there.
    fn notify(&self, title: &str, text: &str) {
        if main_in_front(&self.app) {
            return;
        }
        let h = ["overlay", "main", "bar"].iter().find_map(|l| Some(self.app.get_webview_window(l)?.hwnd().ok()?.0 as isize));
        // With every page at rest, the tray icon's own window stands for them.
        let tray = || self.app.tray_by_id("tray")?.with_inner_tray_icon(|t| t.window_handle() as isize).ok();
        if let Some(h) = h.or_else(tray) {
            win::notify(win::hwnd(h as _), title, text);
        }
    }
}

/// The tray's word for the character: the owner looks for "Unhide".
fn hide_word(hidden: bool) -> &'static str {
    if hidden { "Unhide" } else { "Hide" }
}

/// The page routes by its address (#settings/overlay): only letters, digits and "/-_" are kept.
fn safe_page(page: &str) -> String {
    page.chars().filter(|c| c.is_ascii_alphanumeric() || "/-_".contains(*c)).collect()
}

/// Makes the main window on `page`, off the main thread (making a window there can hang), once the closing one is
/// fully gone, and opens it. The caller holds the MAIN slot's `Open::Make` turn.
fn remake_main(app: AppHandle, page: String) {
    tauri::async_runtime::spawn(async move {
        gone(&app, "main").await;
        // An old window that never went (its close failed) is used rather than none (review 8, B22).
        let made = make_main(&app, &page).map(|w| (w, true));
        let made = made.or_else(|e| app.get_webview_window("main").map(|w| (w, false)).ok_or(e));
        let newer = lock(&MAIN).made();
        match made {
            Ok((w, fresh)) => {
                open_with_motion(&w);
                if let Some(p) = then_go(fresh, &page, newer) {
                    go(&w, &p);
                }
            }
            Err(e) => eprintln!("main window: {e}"),
        }
    });
}

/// The page a remade main window must still be sent to: the newest one asked for while it was made, and always
/// when the old window was kept, since it shows whatever it showed before (review 8b).
fn then_go(fresh: bool, page: &str, newer: Option<String>) -> Option<String> {
    let want = newer.unwrap_or_else(|| page.to_string());
    (!fresh || want != page).then_some(want)
}

/// Shows `page` in the main window.
fn go(w: &WebviewWindow, page: &str) {
    let _ = w.emit("open_page", page);
    let _ = w.eval(format!("history.replaceState(null,'','#{page}');dispatchEvent(new HashChangeEvent('hashchange'))"));
}

fn styled(w: &WebviewWindow) {
    if let Ok(h) = w.hwnd() {
        let h = win::hwnd(h.0);
        win::exclude_from_capture(h);
    }
}

/// Hidden this long, the main window is closed, so its page memory goes (review 6, #11). It is made again when wanted,
/// on the page asked for, with its drafts kept in the page's storage.
const REST: Duration = Duration::from_secs(60);
/// The overlay with nothing to show, and the hidden bar, sleep after this long.
const QUIET: Duration = Duration::from_secs(180);

/// For the test room only: SC_REST_S, 1 to 600 seconds, stands for both, so a room run need not wait them out.
fn rest_time(usual: Duration) -> Duration {
    static ROOM: std::sync::OnceLock<Option<Duration>> = std::sync::OnceLock::new();
    ROOM.get_or_init(|| rest_from(&std::env::var("SC_REST_S").ok()?)).unwrap_or(usual)
}

fn rest_from(s: &str) -> Option<Duration> {
    s.parse().ok().filter(|n| (1..=600).contains(n)).map(Duration::from_secs)
}

/// The main window's life. One lock orders hide, the close timer and reopening, so a close and a reopen never
/// interleave: a closing window is never shown, and only one window is ever being made (review 7, #13).
struct Slot {
    turn: u64,
    closing: bool,
    making: bool,
    /// Its page is suspended (the overlay's and the bar's).
    asleep: bool,
    timer: Option<tauri::async_runtime::JoinHandle<()>>,
    /// The newest page asked for while the window is being made.
    page: Option<String>,
}
enum Open {
    Show,
    Make,
    /// Being made already; it opens when ready.
    Wait,
}
impl Slot {
    const fn new() -> Self {
        Self { turn: 0, closing: false, making: false, asleep: false, timer: None, page: None }
    }
    fn moved(&mut self) -> u64 {
        if let Some(t) = self.timer.take() {
            t.abort();
        }
        self.turn += 1;
        self.turn
    }
    fn hide(&mut self) -> u64 {
        self.moved()
    }
    fn open(&mut self, exists: bool, page: &str) -> Open {
        self.moved();
        if self.making {
            self.page = Some(page.to_string());
            Open::Wait
        } else if exists && !self.closing {
            Open::Show
        } else {
            self.making = true;
            Open::Make
        }
    }
    /// The timer for hide number `n` fired. True: close it now; from here a reopen makes a new window.
    fn may_close(&mut self, n: u64, visible: bool) -> bool {
        let ok = self.turn == n && !visible && !self.making && !self.closing;
        self.closing |= ok;
        self.asleep &= !ok;
        ok
    }
    /// True: make it now, ahead of any wish. One being made already is left alone: `open` would take this for the person's.
    fn ahead(&mut self) -> bool {
        !self.making && matches!(self.open(false, ""), Open::Make)
    }
    /// The timer for hide number `n` fired. True: its page sleeps from now on, until `wake`.
    fn sleep(&mut self, n: u64, visible: bool) -> bool {
        self.asleep = self.may_close(n, visible);
        self.closing &= !self.asleep;
        self.asleep
    }
    /// Whether the page slept. Its timer is over in any case: something shows.
    fn wake(&mut self) -> bool {
        self.moved();
        std::mem::take(&mut self.asleep)
    }
    /// The window is made (or failed to be); the newest page asked for meanwhile, once.
    fn made(&mut self) -> Option<String> {
        (self.making, self.closing) = (false, false);
        self.page.take()
    }
    /// The close failed: the window is still there, hidden, and may be shown again.
    fn kept(&mut self) {
        self.closing = false;
    }
}
static MAIN: Mutex<Slot> = Mutex::new(Slot::new());
static OVERLAY: Mutex<Slot> = Mutex::new(Slot::new());
static BAR: Mutex<Slot> = Mutex::new(Slot::new());

/// Hides a window, asks it to give memory back, and closes the main window once it has stayed hidden for `REST`.
fn put_away(w: &WebviewWindow) {
    if w.label() == "main" {
        keep_size(w);
    }
    let _ = w.hide();
    memory_low(w, true);
    if w.label() != "main" {
        return rest_bar(w.app_handle());
    }
    let mut slot = lock(&MAIN);
    let n = slot.hide();
    let w = w.clone();
    slot.timer = Some(tauri::async_runtime::spawn(async move {
        tokio::time::sleep(rest_time(REST)).await;
        // Window calls wait on the UI thread, so none is made while the lock is held.
        let visible = w.is_visible().unwrap_or(true);
        if lock(&MAIN).may_close(n, visible) {
            if w.destroy().is_err() {
                return lock(&MAIN).kept();
            }
            rest_bar(w.app_handle());
        }
    }));
}

/// The main window's size, for the next time it is made.
fn keep_size(w: &WebviewWindow) {
    if let (Ok(s), Ok(k)) = (w.inner_size(), w.scale_factor()) {
        w.state::<Arc<App>>().remember_size([s.width as f64 / k, s.height as f64 / k]);
    }
}

/// Fades in from slightly lower: a short slide done in code.
/// A hidden window's page asks WebView2 to give memory back (cached code, images); shown, it may use it again.
fn memory_low(w: &WebviewWindow, low: bool) {
    let _ = w.with_webview(move |pw| {
        use webview2_com::Microsoft::Web::WebView2::Win32::*;
        use wv_core::Interface;
        let level = if low { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW } else { COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL };
        // SAFETY: COM calls on the live controller Tauri hands us, on its own thread.
        unsafe {
            if let Ok(v) = pw.controller().CoreWebView2().and_then(|v| v.cast::<ICoreWebView2_19>()) {
                let _ = v.SetMemoryUsageTargetLevel(level);
            }
        }
    });
}

/// This window in front, with the keyboard: only for the person's own click, key, words or second start, never for something
/// that happens by itself, as it takes the keyboard from where they type. Never tao's `set_focus`: when Windows refuses, it presses Alt, which Hands takes
/// for the person's own key, and the running order stopped.
fn take_front(w: &WebviewWindow) {
    let me = w.clone();
    let _ = w.run_on_main_thread(move || {
        if let Ok(h) = me.hwnd() {
            win::take_front(win::hwnd(h.0));
        }
    });
    // The page too, once the inputs are parted: the window alone in front takes no letters.
    let _ = w.with_webview(|pw| {
        use webview2_com::Microsoft::Web::WebView2::Win32::COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC;
        // SAFETY: a COM call on the live controller Tauri hands us, on its own thread.
        let _ = unsafe { pw.controller().MoveFocus(COREWEBVIEW2_MOVE_FOCUS_REASON_PROGRAMMATIC) };
    });
}

/// The main window was open once in this run.
static OPENED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn open_with_motion(w: &WebviewWindow) {
    memory_low(w, false);
    let _ = w.unminimize();
    if w.is_visible().unwrap_or(false) {
        take_front(w);
        return;
    }
    let Ok(end) = w.outer_position() else { return };
    let _ = w.set_position(tauri::PhysicalPosition::new(end.x, end.y + 18));
    let _ = w.show();
    take_front(w);
    OPENED.store(true, std::sync::atomic::Ordering::SeqCst);
    let w = w.clone();
    std::thread::spawn(move || {
        for i in 1..=8 {
            std::thread::sleep(Duration::from_millis(16));
            let t = 1.0 - (1.0 - i as f64 / 8.0).powi(3);
            let _ = w.set_position(tauri::PhysicalPosition::new(end.x, end.y + (18.0 * (1.0 - t)) as i32));
        }
    });
}

/// The screen the person works on: the one under the pointer, else the main one.
fn under_pointer(w: &WebviewWindow) -> Option<tauri::Monitor> {
    let (x, y) = win::cursor();
    w.monitor_from_point(x as f64, y as f64).ok().flatten().or_else(|| w.primary_monitor().ok().flatten())
}

/// The main window's first size: 70% of the work area, and on a small screen room for every choice of setup
/// (1100 x 720), at most 94% of it. `k` is the screen's scale.
fn first_size(work: (u32, u32), k: f64) -> (u32, u32) {
    let part = |all: u32, least: f64| (all as f64 * 0.7).max(least * k).min(all as f64 * 0.94) as u32;
    (part(work.0, 1100.0), part(work.1, 720.0))
}

/// The main window is never smaller than this, in the page's pixels...
const LEAST: (f64, f64) = (720.0, 480.0);

/// ...unless the screen is: 1366 x 768 at 200% has 683 x 340 beside the taskbar.
fn least_size(work: (u32, u32), k: f64) -> (f64, f64) {
    (LEAST.0.min(work.0 as f64 / k), LEAST.1.min(work.1 as f64 / k))
}

/// Where the main window opens in a screen's work area [left, top, width, height]: `first_size`, or the size it had last
/// time, centred.
fn main_place([l, t, w, h]: [i32; 4], k: f64, size: Option<[f64; 2]>) -> [i32; 4] {
    let (width, height) = match size {
        Some([x, y]) => (((x * k) as i32).min(w), ((y * k) as i32).min(h)),
        None => {
            let s = first_size((w as u32, h as u32), k);
            (s.0 as i32, s.1 as i32)
        }
    };
    [l + (w - width) / 2, t + (h - height) / 2, width, height]
}

fn place_main(w: &WebviewWindow, size: Option<[f64; 2]>) {
    if let Some(m) = under_pointer(w) {
        let a = m.work_area();
        let k = m.scale_factor();
        let [x, y, width, height] = main_place([a.position.x, a.position.y, a.size.width as i32, a.size.height as i32], k, size);
        let least = least_size((a.size.width, a.size.height), k);
        let _ = w.set_min_size(Some(tauri::LogicalSize::new(least.0, least.1)));
        let _ = w.set_size(tauri::PhysicalSize::new(width, height));
        let _ = w.set_position(tauri::PhysicalPosition::new(x, y));
    }
}

/// The overlay covers the work area of the monitor where Hands last acted (else the main one),
/// also after monitor or scale changes.
fn fit_overlay(w: &WebviewWindow) {
    let at = *lock(&SPOT);
    let m = at.and_then(|(x, y)| w.monitor_from_point(x, y).ok().flatten()).or_else(|| w.primary_monitor().ok().flatten());
    if let Some(m) = m {
        // The whole screen, so the aura reaches its edges; one pixel short, so it is no full-screen program.
        let (p, s) = (*m.position(), tauri::PhysicalSize::new(m.size().width, m.size().height - 1));
        if w.outer_position().ok() != Some(p) {
            let _ = w.set_position(p);
        }
        if w.outer_size().ok() != Some(s) {
            let _ = w.set_size(s);
        }
    }
}

#[derive(Default)]
struct Look {
    /// The part of the overlay that takes clicks, as its page marked it. None: nothing of it does.
    rect: Option<[f64; 4]>,
    /// The overlay may belong on another screen now, or its screen changed.
    fit: bool,
    rings: u64,
    /// Counts overlays that ended: the watcher of an ended one stops.
    ended: u64,
}

/// What `watch_overlay` looks at, and the bell that wakes it.
#[derive(Default)]
struct Hot(Mutex<Look>, Condvar);

impl Hot {
    fn mark(&self, rect: Option<[f64; 4]>) {
        let mut l = lock(&self.0);
        l.fit |= l.rect.is_none() && rect.is_some();
        l.rect = rect;
        l.rings += 1;
        self.1.notify_all();
    }

    /// The overlay is gone, with what took clicks on it.
    fn end(&self) {
        let mut l = lock(&self.0);
        l.rect = None;
        l.ended += 1;
        l.rings += 1;
        self.1.notify_all();
    }

    fn fit(&self) {
        let mut l = lock(&self.0);
        l.fit = true;
        l.rings += 1;
        self.1.notify_all();
    }
}

/// How long until the next look at the pointer. None: nothing to click shows, so only the bell wakes.
fn next_look(marked: bool, moved: bool) -> Option<Duration> {
    marked.then(|| Duration::from_millis(if moved { 30 } else { 100 }))
}

/// Clicks pass through the overlay except over the part the page marked as hot.
fn watch_overlay(w: WebviewWindow, hot: Arc<Hot>) {
    let mine = lock(&hot.0).ended;
    std::thread::spawn(move || {
        const FIT: Duration = Duration::from_secs(2);
        const PLACE: Duration = Duration::from_millis(240);
        const EYES: Duration = Duration::from_millis(100);
        let mut through = true;
        let mut marked = None;
        let h = w.hwnd().ok().map(|h| win::hwnd(h.0));
        // Each look reads only the cursor (r36h), Windows itself is asked less often where our window is, and the monitor,
        // a trip to the main thread, when the bell says so, else every 2 s while something shows.
        let (mut place, mut placed) = (None, None::<Instant>);
        let mut fitted = None::<Instant>;
        let mut pointer = win::cursor();
        let mut told = (pointer, Instant::now());
        loop {
            let (rect, fit, rings) = {
                let mut l = lock(&hot.0);
                if l.ended != mine {
                    return;
                }
                (l.rect, std::mem::take(&mut l.fit), l.rings)
            };
            let fit = fit || fitted.is_none_or(|t| t.elapsed() >= FIT);
            if fit {
                fit_overlay(&w);
                fitted = Some(Instant::now());
            }
            if fit || placed.is_none_or(|t| t.elapsed() >= PLACE) {
                place = h.and_then(win::place);
                placed = Some(Instant::now());
            }
            let now = win::cursor();
            let moved = std::mem::replace(&mut pointer, now) != now;
            // The character's eyes follow the mouse; the page itself gets no mouse events.
            if let (Some(_), Some((p, s))) = (rect, place)
                && told.0 != now
                && told.1.elapsed() >= EYES
            {
                told = (now, Instant::now());
                let _ = w.emit_to("overlay", "pointer", [(now.0 - p[0]) as f64 / s, (now.1 - p[1]) as f64 / s]);
            }
            let (over, shown) = match (rect, place) {
                (Some([x, y, wd, ht]), Some((p, s))) => {
                    let (cx, cy) = now;
                    let (l, t) = (p[0] as f64 + x * s, p[1] as f64 + y * s);
                    let over = (cx as f64) >= l && (cx as f64) < l + wd * s && (cy as f64) >= t && (cy as f64) < t + ht * s;
                    (over, Some([l, t, l + wd * s, t + ht * s].map(|v| v.round() as i32)))
                }
                _ => (false, None),
            };
            // The part Hands greys out of its pictures when the overlay may show in recordings.
            if let Some(h) = h.filter(|_| marked != Some(shown)) {
                win::mark_shown(h, shown);
                marked = Some(shown);
            }
            if over == through {
                through = !over;
                let _ = w.set_ignore_cursor_events(through);
            }
            let same = |l: &mut Look| l.rings == rings;
            let l = lock(&hot.0);
            match next_look(rect.is_some() && place.is_some(), moved) {
                Some(d) => drop(hot.1.wait_timeout_while(l, d, same)),
                None => drop(hot.1.wait_while(l, same)),
            }
        }
    });
}

/// Which pages (overlay, bar) are made ahead: those not there, unless Windows is short of memory.
fn early(overlay: bool, bar: bool, short: bool) -> (bool, bool) {
    (!overlay && !short, !bar && !short)
}

/// The pages that are not there yet: the bar, for the first letters typed, and with the character hidden the overlay, for the
/// first order's aura. Both sleep until then. The overlay's page calls this too once it listens, so mostly the bar is there
/// about 2 s after the start.
pub(crate) fn make_early(app: &AppHandle) {
    let there = |l| app.get_webview_window(l).is_some();
    let (overlay, bar) = early(there("overlay"), there("bar"), win::memory_is_short());
    if overlay {
        want_overlay(app);
    }
    if bar {
        let app = app.clone();
        // Off the main thread: making a window there can hang on Windows.
        tauri::async_runtime::spawn(async move { early_bar(&app) });
    }
}

fn early_bar(app: &AppHandle) {
    if !has_page(app, "bar.html") || !lock(&BAR).ahead() {
        return;
    }
    let made = make_bar(app);
    let asked = lock(&BAR).made().is_some();
    match made {
        Ok(_) if asked => app.state::<Arc<App>>().ui.show_bar(true), // the person's key, while it was made
        Ok(_) => rest_bar(app),
        Err(e) => eprintln!("bar: {e}"),
    }
}

fn build_windows(app: &tauri::App, a: &App) -> tauri::Result<()> {
    let s = a.state();
    win::SHOW_IN_CAPTURE.store(s.settings["privacy"]["show_in_capture"] == true, std::sync::atomic::Ordering::SeqCst);
    if !has_page(app.handle(), "overlay.html") {
        return Ok(());
    }
    // The overlay and the bar each cost a WebView2 page process: made only when first shown.
    app.manage(Arc::new(Hot::default()));
    HIDES_IDLE.store(s.settings["overlay"]["hide_when_idle"] == true, std::sync::atomic::Ordering::SeqCst);
    if !s.hidden {
        WANTED.store(true, std::sync::atomic::Ordering::SeqCst);
        make_overlay(app.handle())?;
        rest_overlay(app.handle());
    }
    // Hidden, no page of ours may run yet: then only once the start is over.
    let app = app.handle().clone();
    tauri::async_runtime::spawn(async move {
        tokio::time::sleep(Duration::from_secs(10)).await;
        make_early(&app);
    });
    Ok(())
}

/// When this run of the app began, in milliseconds.
static STARTED: std::sync::LazyLock<u128> =
    std::sync::LazyLock::new(|| std::time::UNIX_EPOCH.elapsed().map_or(0, |d| d.as_millis()));

/// What the main window shows until its page has painted: the first colour of ui/index.html. The first window of a run opens
/// with the dawn (ui/public/boot.js), later ones with the sky of the theme.
fn first_colour(first: bool, theme: &str, windows_dark: bool) -> tauri::window::Color {
    let (r, g, b) = match theme {
        _ if first => (2, 4, 12),
        "dark" => (6, 11, 25),
        "purple" => (53, 32, 95),
        "light" => (92, 159, 234),
        _ if windows_dark => (6, 11, 25),
        _ => (92, 159, 234),
    };
    tauri::window::Color(r, g, b, 255)
}

/// The main window, made when first shown (and again after `REST` hidden), opening on `page`.
fn make_main(app: &AppHandle, page: &str) -> tauri::Result<WebviewWindow> {
    let a = app.state::<Arc<App>>();
    static MADE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
    let first = !MADE.swap(true, std::sync::atomic::Ordering::SeqCst);
    let theme = a.state().settings["look"]["theme"].as_str().unwrap_or_default().to_string();
    let sky = first_colour(first, &theme, false);
    let main = WebviewWindowBuilder::new(app, "main", WebviewUrl::App("index.html".into()))
        .additional_browser_args(&browser_args())
        .title("Space Command")
        .decorations(false)
        .shadow(true)
        .visible(false)
        .min_inner_size(LEAST.0, LEAST.1)
        .background_color(sky)
        // `page` holds only letters, digits and "/-_" (see `show_main`).
        // `__start` is this run of the app: the page opens with its dawn once for each, not each time the window is remade.
        .initialization_script(format!("window.__start='{}';if(!location.hash)history.replaceState(null,'','#{page}')", *STARTED))
        .build()?;
    // "System": only a window knows whether Windows is dark. It is not shown yet.
    if matches!(main.theme(), Ok(tauri::Theme::Dark)) {
        let _ = main.set_background_color(Some(first_colour(first, &theme, true)));
    }
    place_main(&main, a.main_size());
    styled(&main);
    comes_back(&main);
    // Not the see-through windows: round corners bring Windows' own edge and shadow, a pale box around the bar.
    if let Ok(h) = main.hwnd() {
        win::round_corners(win::hwnd(h.0));
    }
    let m = main.clone();
    let _ = main.run_on_main_thread(move || {
        if let Ok(h) = m.hwnd() {
            win::keep_least_size(win::hwnd(h.0));
        }
    });
    let m2 = main.clone();
    main.on_window_event(move |e| {
        // Its Stop button goes with the page, so a recording ends with it (review 9, rank 1).
        if matches!(e, WindowEvent::CloseRequested { .. } | WindowEvent::Destroyed) {
            let a = m2.state::<Arc<App>>().inner().clone();
            tauri::async_runtime::spawn(async move { a.record_end().await });
        }
        if let WindowEvent::CloseRequested { api, .. } = e {
            api.prevent_close();
            put_away(&m2);
        }
    });
    Ok(main)
}

fn make_overlay(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let overlay = over_all(app, "overlay", "overlay.html", "Space Command overlay")?;
    if let Ok(h) = overlay.hwnd() {
        win::never_full_screen(win::hwnd(h.0));
    }
    fit_overlay(&overlay);
    styled(&overlay);
    let _ = overlay.set_ignore_cursor_events(true);
    settle_overlay(app);
    watch_overlay(overlay.clone(), app.state::<Arc<Hot>>().inner().clone());
    Ok(overlay)
}

fn screens(w: &WebviewWindow) -> Vec<win::Screen> {
    let all = w.available_monitors().unwrap_or_default();
    all.iter()
        .map(|m| {
            let (p, s, a) = (m.position(), m.size(), m.work_area());
            let work = ([a.position.x, a.position.y], [a.size.width, a.size.height]);
            win::Screen { pos: [p.x, p.y], size: [s.width, s.height], work, scale: m.scale_factor() }
        })
        .collect()
}

/// The numbers and marks on the screens the overlay is not on (SC-19): by screen, then by event. A screen has its
/// window (`marks-N`) only while something is on it.
pub(crate) static MORE: Mutex<BTreeMap<usize, BTreeMap<String, Value>>> = Mutex::new(BTreeMap::new());

pub(crate) fn more_marks(app: &AppHandle, event: &str, lists: BTreeMap<usize, Vec<Value>>) {
    let (now, all) = {
        let mut more = lock(&MORE);
        if more.is_empty() && lists.is_empty() {
            return;
        }
        more.values_mut().for_each(|on| drop(on.remove(event)));
        for (n, list) in lists {
            more.entry(n).or_default().insert(event.into(), json!(list));
        }
        more.retain(|_, on| !on.is_empty());
        (more.keys().copied().collect::<Vec<_>>(), json!(*more))
    };
    let _ = app.emit("more_marks", all);
    for (label, w) in app.webview_windows() {
        if label.strip_prefix("marks-").is_some_and(|n| !now.iter().any(|k| k.to_string() == n)) {
            let _ = w.destroy();
        }
    }
    for n in now {
        if app.get_webview_window(&format!("marks-{n}")).is_none() {
            let app = app.clone();
            // Off the main thread, as for the bar.
            tauri::async_runtime::spawn(async move { drop(make_marks(&app, n)) });
        }
    }
}

fn make_marks(app: &AppHandle, n: usize) -> tauri::Result<()> {
    let w = over_all(app, &format!("marks-{n}"), &format!("overlay.html?screen={n}"), "Space Command marks")?;
    if let Some(s) = screens(&w).get(n) {
        let (pos, size) = s.work;
        let _ = w.set_position(tauri::PhysicalPosition::new(pos[0], pos[1]));
        let _ = w.set_size(tauri::PhysicalSize::new(size[0], size[1]));
    }
    styled(&w);
    let _ = w.set_ignore_cursor_events(true);
    // Cleared while it was being made.
    if lock(&MORE).contains_key(&n) { w.show() } else { w.destroy() }
}

/// A window with nothing of its own to see, over all others.
fn over_all(app: &AppHandle, label: &str, page: &str, title: &str) -> tauri::Result<WebviewWindow> {
    let w = WebviewWindowBuilder::new(app, label, WebviewUrl::App(page.into()))
        .additional_browser_args(&browser_args())
        .title(title)
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .focused(false)
        .resizable(false)
        .visible(false)
        .build()?;
    let made = w.clone();
    comes_back(&w);
    w.run_on_main_thread(move || {
        if let Ok(h) = made.hwnd() {
            win::leaves_the_keyboard(win::hwnd(h.0));
        }
    })?;
    Ok(w)
}

fn make_bar(app: &AppHandle) -> tauri::Result<WebviewWindow> {
    let bar = WebviewWindowBuilder::new(app, "bar", WebviewUrl::App("bar.html".into()))
        .additional_browser_args(&browser_args())
        .title("Space Command bar")
        .decorations(false)
        .transparent(true)
        .shadow(false)
        .always_on_top(true)
        .skip_taskbar(true)
        .resizable(false)
        .focused(false) // made ahead, it must not take the keyboard; `take_front` gives it when it opens
        .inner_size(460.0, 64.0)
        .visible(false)
        .build()?;
    styled(&bar);
    comes_back(&bar);
    let b2 = bar.clone();
    bar.on_window_event(move |e| {
        // While its page starts, a new bar loses the keyboard for a moment and stays in front: only another window hides it.
        if let WindowEvent::Focused(false) = e
            && !b2.hwnd().is_ok_and(|h| win::in_front(win::hwnd(h.0)))
        {
            put_away(&b2);
        }
    });
    Ok(bar)
}

/// Pages that came in round 2: without them no empty window is made. A missing page falls back to
/// index.html, so compare the bytes.
fn has_page(app: &AppHandle, page: &str) -> bool {
    let r = app.asset_resolver();
    !cfg!(feature = "custom-protocol")
        || r.get(page.into()).is_some_and(|a| Some(a.bytes) != r.get("index.html".into()).map(|a| a.bytes))
}

fn build_tray(app: &tauri::App, ui: &TrayItems, a: &App) -> tauri::Result<()> {
    let s = a.state();
    let open = MenuItem::with_id(app, "open", "Open", true, None::<&str>)?;
    let hide = MenuItem::with_id(app, "hide", hide_word(s.hidden), true, None::<&str>)?;
    let pause = MenuItem::with_id(app, "pause", if s.paused { "Resume" } else { "Pause" }, true, None::<&str>)?;
    let stop = MenuItem::with_id(app, "stop", "Stop", true, None::<&str>)?;
    let say = MenuItem::with_id(app, "say", "What can I say?", true, None::<&str>)?;
    let settings = MenuItem::with_id(app, "settings", "Settings", true, None::<&str>)?;
    let updates = MenuItem::with_id(app, "updates", "Check for updates", true, None::<&str>)?;
    let quit = MenuItem::with_id(app, "quit", "Quit", true, None::<&str>)?;
    let sep = PredefinedMenuItem::separator(app)?;
    let menu = Menu::with_items(app, &[&open, &say, &hide, &pause, &stop, &sep, &settings, &updates, &quit])?;
    *lock(&ui.pause) = Some(pause);
    *lock(&ui.hide) = Some(hide);
    let mut t = TrayIconBuilder::with_id("tray").tooltip("Space Command").menu(&menu).show_menu_on_left_click(false);
    if let Some(i) = app.default_window_icon() {
        t = t.icon(i.clone());
    }
    t.on_tray_icon_event(|tray, e| {
        if let TrayIconEvent::Click { button: MouseButton::Left, button_state: MouseButtonState::Up, .. } = e {
            tray.app_handle().state::<Arc<App>>().ui.show_main("home");
        }
    })
    .on_menu_event(|h, e| {
        let a = h.state::<Arc<App>>().inner().clone();
        match e.id().as_ref() {
            "open" => a.ui.show_main("home"),
            page @ ("settings" | "say") => a.ui.show_main(page),
            "hide" => a.hide_character(!a.state().hidden),
            "pause" => {
                tauri::async_runtime::spawn(async move { a.pause(!a.state().paused).await });
            }
            "stop" => {
                tauri::async_runtime::spawn(async move { a.person_stops(false).await });
            }
            "updates" => {
                let h = h.clone();
                tauri::async_runtime::spawn(async move { a.toast(&update::check_now(&h, &a.settings()).await, "info") });
            }
            "quit" => end(h),
            _ => {}
        }
    })
    .build(app)?;
    Ok(())
}

/// Quit, at most `QUIT` in all (review 7, #14): the brain's own processes end first, then every program tied to its
/// job is ended and checked, then Tauri's clean-up (tray icon, windows), then the exit that cannot hang (see
/// `win::end_now`). Hands lets go when its pipe closes. Whatever did not end, or a step that ran out of time, is
/// written to `%TEMP%\SpaceCommand-quit.log`.
fn end(h: &AppHandle) -> ! {
    let t0 = std::time::Instant::now();
    std::thread::spawn(move || {
        std::thread::sleep(QUIT.saturating_sub(t0.elapsed()));
        quit_log("Quit ran out of its 3 s; ended at once.");
        win::end_now(0)
    });
    let a = h.state::<Arc<App>>().inner().clone();
    // r36n: a ready new version goes in at the end, unless something was running.
    let new = update::take_at_quit(&a);
    // Its own thread: this one may already be inside the runtime, where `block_on` would panic.
    let _ = std::thread::spawn(move || {
        tauri::async_runtime::block_on(async move {
            if tokio::time::timeout(Duration::from_millis(1500), a.quit()).await.is_err() {
                quit_log("The brain did not stop in 1.5 s.");
            }
        })
    })
    .join();
    if let Err(e) = sc_brain::cli_agent::end_children(Duration::from_millis(700)) {
        quit_log(&e);
    }
    h.cleanup_before_exit();
    if let Some(r) = new {
        quit_log(&format!(
            "The new version did not go in: {}",
            update::install(r, update::RESTART.load(std::sync::atomic::Ordering::SeqCst))
        ));
    }
    win::end_now(0)
}
const QUIT: Duration = Duration::from_millis(2900);

fn quit_log(line: &str) {
    use std::io::Write;
    let f = report::quit_file();
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(f) {
        let at = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap_or_default().as_secs();
        let _ = writeln!(f, "unix {at}: {line}");
    }
}

/// Light mode for slower PCs: "on", "off", or "auto" (on with 8 GB of memory or less).
fn light_mode(settings: &std::path::Path, ram_mb: u64) -> bool {
    let saved: Value = std::fs::read(settings).ok().and_then(|b| serde_json::from_slice(&b).ok()).unwrap_or_default();
    match saved["settings"]["general"]["light"].as_str() {
        Some("on") => true,
        Some("off") => false,
        _ => ram_mb > 0 && ram_mb <= 8 * 1024,
    }
}

/// A command-line mode (`--check`, `--mcp`, `--forget-keys`, `--run`, `--try-voice`) runs instead of the app. True: one ran and
/// the app does not start.
fn command_line(args: &[String]) -> bool {
    let headless = |f: std::pin::Pin<Box<dyn std::future::Future<Output = i32>>>| -> ! {
        let rt = tokio::runtime::Runtime::new().expect("runtime");
        let code = rt.block_on(f);
        win::end_now(code)
    };
    match args.first().map(String::as_str) {
        Some("--check") => headless(Box::pin(check())),
        Some("--mcp") => headless(Box::pin(mcp_server::serve())),
        Some("--try-voice") => win::end_now(voice::try_own(args)),
        // Uninstall with "delete data" (hooks.nsh): our own saved keys go too (review 17 #3).
        Some("--forget-keys") => match store::forget_keys(&store::our_key_names()) {
            Ok(()) => return true,
            // The uninstaller shows this text when the exit code is not 0 (hooks.nsh).
            Err(e) => {
                println!("{e}");
                win::end_now(1)
            }
        },
        Some("--run") => {
            let text = args.get(1).cloned().unwrap_or_default();
            let more = args.get(2..).unwrap_or_default().to_vec();
            headless(Box::pin(async move { run_one(&text, &more).await }))
        }
        _ => {}
    }
    false
}

#[derive(Debug, PartialEq)]
enum Start {
    App,
    Tell,
    Quiet,
}

/// Without WebView2 there is no window to say so in, so a plain box does; at sign-in at most once a day.
fn how_to_start(webview2: bool, at_sign_in: bool, last_told: Option<Duration>) -> Start {
    match last_told {
        _ if webview2 => Start::App,
        Some(ago) if at_sign_in && ago < Duration::from_secs(24 * 3600) => Start::Quiet,
        _ => Start::Tell,
    }
}

const NO_WEBVIEW2: &str = "Space Command needs WebView2, a free part of Windows from Microsoft, to show its windows. Press OK to open Microsoft's download page, install it, then start Space Command again.";

fn tell_no_webview2(told: &std::path::Path) {
    let _ = std::fs::create_dir_all(store::dir()).and_then(|_| std::fs::write(told, ""));
    win::tell(NO_WEBVIEW2);
    let _ = win::open_https("https://developer.microsoft.com/microsoft-edge/webview2/");
}

/// A start that fails shows why. `setup` takes this away again when it is through.
fn show_failed_start() {
    let (usual, main) = (std::panic::take_hook(), std::thread::current().id());
    std::panic::set_hook(Box::new(move |p| {
        usual(p);
        if std::thread::current().id() == main {
            win::tell(&format!("Space Command could not start: {}", p.payload_as_str().unwrap_or("unknown reason")));
            win::end_now(1);
        }
    }));
}

/// A light PC (`light_mode`): WebView2 draws without the graphics card, about 130 MB less (measured). Set before any window.
static LIGHT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// How every page of ours starts WebView2; all of them share one, so all must say the same. Told to WebView2 itself: the
/// variable WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS did not reach it in the test room.
fn browser_args() -> String {
    // What wry 0.58.2 (src/webview2/mod.rs, `default_args`) says when we say nothing; ours stand in its place.
    let usual = "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --autoplay-policy=no-user-gesture-required";
    let light = LIGHT.load(std::sync::atomic::Ordering::SeqCst);
    format!("{usual}{}", if light { " --disable-gpu" } else { "" })
}

/// The app's start once Tauri is up: the one copy that acts, App, its windows, tray and keys, then the rest in the
/// background.
fn setup(app: &mut tauri::App, tray_only: bool) -> Result<(), Box<dyn std::error::Error>> {
    // Sync commands (the logo's `open_bar`, `choose`, ...) run on this main thread, outside Tokio; App's
    // `tokio::spawn` then panicked inside a WebView2 callback and ended the app. Use Tauri's runtime here.
    std::mem::forget(tauri::async_runtime::handle().inner().enter());
    // Another app copy never gets here (single instance); so the lock is held by `--run`, or by an agent's `--mcp`, which
    // gives way: the person's app comes first.
    if !win::take_over(ACTING, Duration::from_secs(8)) {
        win::tell(BUSY);
        std::process::exit(1);
    }
    let tray = Arc::new(TrayItems::default());
    let a = App::new(Box::new(Behind::new(Arc::new(TauriUi { app: app.handle().clone(), tray: tray.clone() }))), voice::pick());
    app.manage(a.clone());
    let _ = APP.set(app.handle().clone());
    win::on_new_front(new_front);
    build_windows(app, &a)?;
    build_tray(app, &tray, &a)?;
    app::fresh_path(&[]);
    a.find_agents();
    a.keep_ready();
    start_keys(&a);
    let first = a.state().first_run;
    if !cfg!(debug_assertions) && !first {
        let _ = win::autostart(a.state().settings["general"]["start_with_windows"] == true);
    }
    start_background(&a);
    update::start(app.handle().clone(), a.clone());
    mcp_server::open_door(a.clone(), mcp_server::door_file());
    if !tray_only || first {
        a.ui.show_main(if first { "welcome" } else { "home" });
    }
    let _ = std::panic::take_hook(); // `show_failed_start`
    Ok(())
}

/// The pause, show and dictation keys.
fn start_keys(a: &Arc<App>) {
    let (k, h, t) = (a.clone(), a.clone(), a.clone());
    keys::start(
        move || ["pause", "show", "dictate"].map(|n| k.settings()["keys"][n].as_str().unwrap_or_default().to_string()),
        move |i| match i {
            0 => {
                let a = h.clone();
                tauri::async_runtime::spawn(async move { a.pause(!a.state().paused).await });
            }
            1 => h.ui.show_main("home"),
            _ => {
                let a = h.clone();
                tauri::async_runtime::spawn(async move {
                    if let Err(e) = a.dictate(!a.dictating()).await {
                        a.toast(&e, "warn");
                    }
                });
            }
        },
        move |m| t.toast(&m, "warn"),
    );
}

/// After the windows: Hands started, models checked, the brain warmed, then what waits for the windows.
fn start_background(a: &Arc<App>) {
    // Before any page can send an order, so the order knows that Hands is coming.
    a.start_hands();
    let a2 = a.clone();
    tauri::async_runtime::spawn(async move {
        a2.check_models();
        a2.warm();
        // shortcut: a fixed wait for the windows to listen; use a "ui ready" call if toasts get lost.
        tokio::time::sleep(Duration::from_secs(2)).await;
        a2.after_start();
        a2.voice_news();
    });
}

fn main() {
    let args: Vec<String> = std::env::args().skip(1).collect();
    if command_line(&args) {
        return;
    }
    let tray_only = args.iter().any(|a| a == "--tray");
    let told = store::dir().join("webview2-told");
    let last = std::fs::metadata(&told).and_then(|m| m.modified()).ok().and_then(|t| t.elapsed().ok());
    match how_to_start(tauri::webview_version().is_ok(), tray_only, last) {
        Start::App => {}
        Start::Tell => return tell_no_webview2(&told),
        Start::Quiet => return,
    }
    show_failed_start();
    LIGHT.store(light_mode(&store::Saved::file(), win::ram_mb()), std::sync::atomic::Ordering::SeqCst);
    if !tray_only {
        let saved = std::fs::read(store::Saved::file()).ok().and_then(|b| serde_json::from_slice::<Value>(&b).ok());
        let size = saved.and_then(|v| serde_json::from_value(v["main_size"].clone()).ok());
        win::name_while_starting(move |area, k| main_place(area, k, size), || OPENED.load(std::sync::atomic::Ordering::SeqCst));
    }
    let r = tauri::Builder::default()
        .plugin(tauri_plugin_single_instance::init(|h, _, _| h.state::<Arc<App>>().ui.show_main("home")))
        .plugin(tauri_plugin_updater::Builder::new().build())
        .invoke_handler(tauri::generate_handler![
            state,
            set,
            ask,
            stop,
            pause,
            hide_character,
            talk,
            hush,
            connect,
            fields,
            disconnect,
            test,
            models,
            download,
            cancel_download,
            delete_model,
            choose,
            history,
            receipt,
            forget_history,
            undo_offered,
            routines,
            run_routine,
            schedule::schedules_list,
            schedule::schedule_cancel,
            continue_routine,
            try_routine,
            routine_open,
            rows_look,
            rows_start,
            rows_asked,
            rows_again,
            rows_end,
            row_leave,
            row_choose,
            rows_go_on,
            routine_edit,
            save_routine,
            record,
            record_state,
            record_end,
            record_shown,
            record_drop,
            save_recording,
            delete_routine,
            memory_list,
            memory_save,
            memory_delete,
            mics,
            overlay_hot,
            overlay_ready,
            page_ready,
            overlay_menu,
            more_marks_now,
            marks_over,
            backdrop,
            open_main,
            open_bar,
            say,
            usage,
            never_touch,
            first_order,
            find_models,
            local_models,
            import_models,
            scan_models,
            use_found,
            ai_found,
            ai_setup,
            account,
            sign_in,
            install_agent,
            models_folder,
            set_models_folder,
            open_models_folder,
            pick_folder,
            hardware,
            open_docs,
            font_import,
            fonts,
            copy,
            quit,
            check_updates,
            update_ready,
            update_now,
            check_pc,
            problem_report
        ])
        .setup(move |app| setup(app, tray_only))
        .build(tauri::generate_context!())
        .map(|app| {
            // Closing the last window (a rested one, with the character hidden) does not end the app.
            app.run(|_, e| {
                if let tauri::RunEvent::ExitRequested { code: None, api, .. } = e {
                    api.prevent_exit();
                }
            })
        });
    if let Err(e) = r {
        eprintln!("Space Command could not start: {e}");
        win::tell(&format!("Space Command could not start: {e}"));
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    /// Kai's game: the ship stood over it (28 Dec). An order there still shows itself and its answer.
    #[test]
    fn a_full_screen_program_has_the_screen_for_itself_until_something_is_asked() {
        use super::{keep_asked, overlay_shows};
        use serde_json::json;
        assert!(!overlay_shows(true, false, false, true, false), "over a game");
        assert!(overlay_shows(true, false, false, true, true), "an order there");
        assert!(overlay_shows(true, false, true, true, false), "its marks and aura");
        let mut a = (false, None);
        for quiet in [json!({"mood": "idle"}), json!({"mood": "paused"}), json!({"mood": "happy", "until_ms": 900})] {
            assert!(!keep_asked(&mut a, "mood", &quiet) && !a.0 && a.1.is_none(), "{quiet}");
        }
        assert!(!keep_asked(&mut a, "reply", &json!(null)) && a.1.is_none(), "an end of nothing");
        assert!(!keep_asked(&mut a, "mood", &json!({"mood": "listening"})) && a.0, "it listens");
        assert!(keep_asked(&mut a, "mood", &json!({"mood": "idle"})) && !a.0 && a.1.is_some(), "its last words stay readable");
        a.1 = None;
        assert!(keep_asked(&mut a, "reply", &json!({"text": "Volume 30"})) && a.1.is_some(), "an answer");
    }

    /// One ship at a time: the main window's own while it is in front, the character while work or another program shows.
    #[test]
    fn the_character_is_away_only_while_the_main_window_is_in_front() {
        use super::{overlay_shows, shows};
        use serde_json::json;
        assert!(overlay_shows(true, false, false, false, false));
        assert!(!overlay_shows(true, true, false, false, true), "two ships");
        assert!(overlay_shows(true, true, true, false, false), "work in another program");
        assert!(!overlay_shows(false, false, false, false, true), "the person hid it");
        assert!(overlay_shows(false, true, true, false, false), "but not its work");
        let on = |e: &str, p| shows(e, &p);
        assert_eq!((on("control", json!({"on": true})), on("control", json!({"on": false}))), (Some(true), Some(false)));
        assert_eq!((on("marks", json!([1])), on("marks", json!(null))), (Some(true), Some(false)));
        let does = |k: &str| on("activity", json!({"kind": k}));
        assert_eq!(
            (does("clicking"), does("reading"), does("none")),
            (Some(true), None, Some(false)),
            "it stays between two steps"
        );
    }

    /// The overlay ends only while it shows nothing, and what came while it was made again reaches its page in order.
    #[test]
    fn a_page_that_ended_is_told_what_stands_and_loads_again_without_a_loop() {
        use super::{BTreeMap, Duration, Value, keep_standing, loads_after};
        use serde_json::json;
        let mut all = BTreeMap::new();
        let mut tell = |e: &str, p: Value| {
            keep_standing(&mut all, e, &p);
            all.keys().cloned().collect::<Vec<_>>().join(" ")
        };
        assert_eq!(tell("task", json!({"id": "1", "status": "running"})), "task");
        assert_eq!(tell("mood", json!({"mood": "acting"})), "mood task");
        assert_eq!(tell("control", json!({"on": true})), "control mood task");
        assert_eq!(tell("reply", json!({"id": "1", "text": "Hi"})), "control mood task", "an answer is not a state");
        assert_eq!(tell("task", json!({"id": "0", "status": "done"})), "control mood task", "another order's end");
        assert_eq!(tell("control", json!({"on": false})), "mood task");
        assert_eq!(tell("mood", json!({"mood": "happy", "until_ms": 900})), "task", "it goes by itself");
        assert_eq!(tell("asking", json!({"title": "Send?"})), "asking task");
        assert_eq!(tell("asking", Value::Null), "task");
        assert_eq!(tell("task", json!({"id": "1", "status": "done"})), "");

        let s = Duration::from_secs;
        assert_eq!([None, Some(s(0)), Some(s(4)), Some(s(6))].map(loads_after), [s(0), s(10), s(10), s(0)]);
    }

    #[test]
    fn an_empty_overlay_rests_and_misses_nothing_when_it_comes_back() {
        use super::{hide_word, overlay_empty, wait_for_page};
        use serde_json::json;
        assert!(overlay_empty(false, false, false, false), "the character is hidden, at rest");
        assert!(!overlay_empty(false, false, true, true), "its work still shows (the lead's decision, 27 Dec)");
        assert!(!overlay_empty(true, false, true, false), "it stands on the screen");
        assert!(overlay_empty(true, true, true, false), "hide when idle");
        assert!(!overlay_empty(true, true, false, false) && !overlay_empty(true, true, true, true), "listening, or a mark shows");
        let mut page = (false, vec![]);
        assert!(!wait_for_page(&mut page, "mood", &json!({"mood": "idle"}), true), "an end wakes nothing");
        assert!(wait_for_page(&mut page, "mood", &json!({"mood": "listening"}), true));
        assert!(wait_for_page(&mut page, "mood", &json!({"mood": "idle"}), true), "but it ends what waits");
        assert_eq!(page.1.len(), 2);
        page.0 = true;
        assert!(!wait_for_page(&mut page, "reply", &json!({"text": "Hi"}), true), "the page hears it itself");
        let mut hidden = (false, vec![]);
        assert!(
            !wait_for_page(&mut hidden, "reply", &json!({"text": "Hi"}), false),
            "words do not wake a hidden character's page"
        );
        assert!(wait_for_page(&mut hidden, "activity", &json!({"kind": "typing"}), true));
        assert!(wait_for_page(&mut hidden, "activity", &json!({"kind": "none"}), false), "its end follows it");
        assert_eq!((hide_word(true), hide_word(false)), ("Unhide", "Hide"));
    }

    #[test]
    fn the_rooms_rest_time_is_a_number_from_1_to_600() {
        let s = |n| Some(std::time::Duration::from_secs(n));
        let got = ["10", "600", "0", "601", "-5", "ten", ""].map(super::rest_from);
        assert_eq!(got, [s(10), s(600), None, None, None, None, None]);
    }

    /// r41: on a small screen setup's choices are in the window; on Full HD and larger it stays 70%.
    #[test]
    fn a_small_screen_gets_room_for_setup() {
        use super::first_size;
        assert_eq!(first_size((1920, 1032), 1.0), (1344, 722));
        assert_eq!(first_size((1366, 720), 1.0), (1100, 676)); // was 956 x 504
        assert_eq!(first_size((1920, 1008), 1.5), (1650, 947)); // 1100 x 632 at 150%; was 896 x 470
    }

    #[test]
    fn the_main_window_opens_centred_and_inside_the_screen() {
        use super::main_place;
        assert_eq!(main_place([0, 0, 1920, 1032], 1.0, None), [288, 155, 1344, 722]);
        assert_eq!(main_place([-1920, 40, 1920, 1000], 1.0, Some([1000.0, 600.0])), [-1460, 240, 1000, 600]);
        assert_eq!(main_place([0, 0, 1366, 720], 2.0, Some([1000.0, 600.0])), [0, 0, 1366, 720], "no larger than the screen");
    }

    /// 1366 x 768 at 200%: the window is no larger than the screen, so its buttons are in view.
    #[test]
    fn the_window_is_never_forced_larger_than_the_screen() {
        use super::{first_size, least_size};
        assert_eq!(least_size((1920, 1032), 1.0), (720.0, 480.0));
        assert_eq!(least_size((1366, 680), 2.0), (683.0, 340.0));
        let (first, least) = (first_size((1366, 680), 2.0), least_size((1366, 680), 2.0));
        assert!(first.0 as f64 <= least.0 * 2.0 && first.1 as f64 <= least.1 * 2.0, "{first:?}");
    }

    /// Review 17 #3 and #8: uninstall forgets our keys only when data is deleted; an update keeps the start entry.
    #[test]
    fn installer_hooks_keep_start_on_update_and_forget_keys_on_delete() {
        let h = include_str!("../installer/hooks.nsh");
        let post = &h[h.find("!macro NSIS_HOOK_POSTUNINSTALL").expect("post")..];
        assert!(post.find("$UpdateMode <> 1").unwrap() < post.find("DeleteRegValue").unwrap(), "{post}");
        let pre = &h[h.find("!macro NSIS_HOOK_PREUNINSTALL").expect("pre")..];
        assert!(pre.find("$DeleteAppDataCheckboxState = 1").unwrap() < pre.find("--forget-keys").unwrap(), "{pre}");
        assert!(h.contains("Ollama"), "the uninstall words name what stays");
        assert!(pre.find("--forget-keys").unwrap() < pre.find("MessageBox").expect("a failed key removal is shown"), "{pre}");
    }

    /// Review 8b: Home was hidden, Settings asked for, the close failed and the old Home window was kept.
    #[test]
    fn a_kept_main_window_is_sent_to_the_asked_page() {
        use super::then_go;
        assert_eq!(then_go(false, "settings", None).as_deref(), Some("settings"));
        assert_eq!(then_go(false, "settings", Some("history".into())).as_deref(), Some("history"));
        assert_eq!(then_go(true, "settings", None), None, "a new window was made on it");
        assert_eq!(then_go(true, "settings", Some("history".into())).as_deref(), Some("history"));
    }

    #[test]
    fn without_webview2_a_box_says_so_and_at_sign_in_only_once_a_day() {
        use super::{Start, how_to_start};
        let hours = |h: u64| Some(std::time::Duration::from_secs(h * 3600));
        assert_eq!(how_to_start(true, false, None), Start::App);
        assert_eq!(how_to_start(true, true, hours(1)), Start::App, "installed since the box");
        assert_eq!(how_to_start(false, false, None), Start::Tell);
        assert_eq!(how_to_start(false, false, hours(1)), Start::Tell, "the person started it: always an answer");
        assert_eq!(how_to_start(false, true, None), Start::Tell);
        assert_eq!(how_to_start(false, true, hours(1)), Start::Quiet);
        assert_eq!(how_to_start(false, true, hours(25)), Start::Tell);
    }

    #[test]
    fn a_hidden_character_needs_no_timer_and_a_still_mouse_few_looks() {
        use super::{Hot, next_look};
        use std::time::Duration;
        assert_eq!(next_look(false, true), None);
        assert_eq!(next_look(true, false), Some(Duration::from_millis(100)));
        assert_eq!(next_look(true, true), Some(Duration::from_millis(30)));
        let hot = std::sync::Arc::new(Hot::default());
        let (tx, rx) = std::sync::mpsc::channel();
        let h = hot.clone();
        std::thread::spawn(move || {
            let l = h.1.wait_while(h.0.lock().unwrap(), |l| l.rings == 0).unwrap();
            tx.send((l.rect, l.fit)).unwrap();
        });
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err(), "woke with nothing to show");
        hot.mark(Some([1.0; 4]));
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)).unwrap(), (Some([1.0; 4]), true), "the page shows something");
    }

    /// `browser_args` stands in the place of wry's own flags. Another wry: compare them with its src/webview2/mod.rs
    /// (`default_args`), then write its version here.
    #[test]
    fn the_browser_flags_were_copied_from_the_wry_in_use() {
        let lock = include_str!("../../Cargo.lock").replace('\r', "");
        assert!(lock.contains("name = \"wry\"\nversion = \"0.58.2\"\n"), "wry changed: look at its default_args again");
        assert!(!super::browser_args().contains("--disable-gpu"), "only light mode draws without the graphics card");
    }

    /// The window's own colour is the page's first one (ui/index.html), so nothing flashes before the page has painted.
    #[test]
    fn the_window_opens_in_the_first_colour_of_its_page() {
        let at = |first, theme, dark| {
            let c = super::first_colour(first, theme, dark);
            format!("#{:02x}{:02x}{:02x}", c.0, c.1, c.2)
        };
        for theme in ["light", "purple", "dark", "system"] {
            assert_eq!(at(true, theme, false), "#02040c", "the dawn, {theme}");
        }
        assert_eq!(["light", "purple", "dark"].map(|t| at(false, t, true)), ["#5c9fea", "#35205f", "#060b19"]);
        assert_eq!([true, false].map(|dark| at(false, "system", dark)), ["#060b19", "#5c9fea"], "as Windows is");
    }

    #[test]
    fn light_mode_is_on_for_small_pcs_unless_the_person_chose() {
        let dir = std::env::temp_dir().join(format!("sc-light-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("settings.json");
        assert!(super::light_mode(&f, 8 * 1024), "no file, 8 GB: on");
        assert!(!super::light_mode(&f, 32 * 1024), "no file, 32 GB: off");
        std::fs::write(&f, r#"{"settings":{"general":{"light":"off"}}}"#).unwrap();
        assert!(!super::light_mode(&f, 4 * 1024), "chosen off stays off");
        std::fs::write(&f, r#"{"settings":{"general":{"light":"on"}}}"#).unwrap();
        assert!(super::light_mode(&f, 32 * 1024), "chosen on stays on");
        let _ = std::fs::remove_dir_all(&dir);
    }

    /// Review 8, B22: a page asked for while the window is being made is the one it opens on; a close that
    /// failed leaves a window that is shown again, not one waited for forever.
    #[test]
    fn the_newest_page_asked_while_making_wins_and_a_failed_close_recovers() {
        use super::{Open, Slot};
        let mut s = Slot::new();
        let n = s.hide();
        assert!(s.may_close(n, false));
        assert!(matches!(s.open(true, "home"), Open::Make));
        assert!(matches!(s.open(true, "history"), Open::Wait));
        assert!(matches!(s.open(true, "settings"), Open::Wait));
        assert_eq!(s.made().as_deref(), Some("settings"));
        assert_eq!(s.made(), None, "only once");
        let n = s.hide();
        assert!(s.may_close(n, false));
        s.kept();
        assert!(matches!(s.open(true, "home"), Open::Show), "the window that did not close is shown");
    }

    /// An event that comes with the timer is never shown to a page that then goes to sleep, and one that sleeps wakes once.
    #[test]
    fn the_overlay_sleeps_at_rest_and_wakes_for_what_comes() {
        use super::{Open, Slot};
        let mut s = Slot::new();
        let n = s.hide();
        assert!(!s.wake(), "it did not sleep yet");
        assert!(!s.sleep(n, false), "something came first: that timer puts nothing to sleep");
        let n = s.hide();
        assert!(!s.sleep(n, true), "nor while something shows");
        assert!(s.sleep(n, false) && s.asleep);
        assert!(matches!(s.open(true, ""), Open::Show), "it is there: shown, not made again");
        assert!(s.wake() && !s.wake());
        // Windows is short of memory: the page that sleeps ends, and the next one is awake.
        let n = s.hide();
        assert!(s.sleep(n, false) && s.may_close(n, false) && !s.asleep);
        assert!(matches!(s.open(true, ""), Open::Make));
    }

    #[test]
    fn pages_are_made_ahead_only_where_missing_and_with_memory_to_spare() {
        assert_eq!(super::early(true, false, false), (false, true), "as most have it: only the bar");
        assert_eq!(super::early(false, false, false), (true, true), "the character is hidden");
        assert_eq!(super::early(false, false, true), (false, false), "Windows is short of memory");
        // The person's key while the bar is made ahead: it opens when it is there.
        let mut s = super::Slot::new();
        assert!(s.ahead() && matches!(s.open(false, ""), super::Open::Wait));
        assert!(s.made().is_some());
        assert!(s.ahead() && !s.ahead());
        assert!(s.made().is_none(), "made ahead twice is nobody's wish: it stays hidden");
    }

    /// The main thread is busy for seconds while a page is made: the work goes on, and what it showed comes in its order.
    #[test]
    fn the_work_never_waits_for_what_it_shows() {
        use super::{Behind, Ui, Value, store};
        use std::sync::{Arc, Mutex, mpsc};
        struct Busy(Mutex<mpsc::Receiver<()>>, mpsc::Sender<String>);
        impl Ui for Busy {
            fn emit(&self, event: &str, _: Value) {
                let _ = self.0.lock().unwrap().recv();
                self.1.send(event.into()).unwrap();
                assert!(event != "mood", "a crash on purpose, for this test");
            }
            fn show_main(&self, page: &str) {
                self.1.send(page.into()).unwrap();
            }
            fn show_bar(&self, _: bool) {}
            fn show_overlay(&self, _: bool) {}
            fn refresh(&self, _: &store::AppState) {}
        }
        let ((free, busy), (told, seen)) = (mpsc::channel(), mpsc::channel());
        let (done, worked) = mpsc::channel();
        let ui = Behind::new(Arc::new(Busy(Mutex::new(busy), told)));
        std::thread::spawn(move || {
            ui.emit("mood", Value::Null);
            ui.emit("control", Value::Null);
            ui.show_main("home");
            // Stopped before it could show: the work of before is dropped, its end and what comes later are not.
            let on = || serde_json::json!({"on": true});
            ui.emit("control", on());
            ui.stopped();
            ui.emit("control", Value::Null);
            ui.emit("control", on());
            ui.show_main("end");
            done.send(()).unwrap();
        });
        let worked = worked.recv_timeout(std::time::Duration::from_secs(5));
        drop(free);
        assert!(worked.is_ok(), "the work waited for the screen");
        let next = || seen.recv_timeout(std::time::Duration::from_secs(5)).unwrap();
        assert_eq!([next(), next(), next()], ["mood", "control", "home"]);
        assert_eq!([next(), next(), next()], ["control", "control", "end"]);
    }

    #[test]
    fn no_window_of_ours_takes_the_front_with_a_key_press() {
        let call = concat!(".set_", "focus()");
        for (file, code) in [("main.rs", include_str!("main.rs")), ("desktop.rs", include_str!("commands/desktop.rs"))] {
            assert!(!code.contains(call), "{file}: use take_front, or our own Alt key stops the running order");
        }
    }

    #[test]
    fn reopening_at_the_close_boundary_never_shows_a_closed_window_or_makes_two() {
        use super::{Open, Slot};
        let mut s = Slot::new();
        let n = s.hide();
        assert!(s.may_close(n, false), "hidden its whole rest: it closes");
        // The close is under way, but the window still exists for a moment.
        assert!(matches!(s.open(true, ""), Open::Make), "a closing window is never shown");
        assert!(matches!(s.open(true, ""), Open::Wait) && matches!(s.open(false, ""), Open::Wait), "never a second window");
        s.made();
        assert!(matches!(s.open(true, ""), Open::Show));
        // Shown again just before the timer fires: that timer's close is dropped.
        let n = s.hide();
        assert!(matches!(s.open(true, ""), Open::Show));
        assert!(!s.may_close(n, false), "a reopened window is never closed by an old timer");
        let n = s.hide();
        assert!(!s.may_close(n, true), "a visible window is never closed");
        let n = s.hide();
        s.open(false, "");
        assert!(!s.may_close(n, false), "never closed while it is being made");
    }
}
