//! Shared test helpers (a voice that writes down, a slow brain, an app in its own folder) and tests of App itself.

use super::*;

pub(super) struct NoUi;
impl Ui for NoUi {
    fn emit(&self, _: &str, _: Value) {}
    fn show_main(&self, _: &str) {}
    fn show_bar(&self, _: bool) {}
    fn show_overlay(&self, _: bool) {}
    fn refresh(&self, _: &AppState) {}
}
pub(super) struct Mute;
impl Voice for Mute {
    fn start(&self, _: bool) -> Result<(), String> {
        Err("no".into())
    }
    fn level(&self) -> f32 {
        0.0
    }
    fn partial(&self) -> Option<String> {
        None
    }
    fn r#final(&self) -> Result<String, String> {
        Ok(String::new())
    }
    fn say(&self, _: &str) -> Result<(), String> {
        Ok(())
    }
    fn stop(&self) {}
}

#[test]
fn windows_tells_only_of_long_requests_and_of_asking() {
    let long = Duration::from_secs(21);
    let said = |t: &'static str, x: &str| Some((t, x.to_string()));
    assert_eq!(notice(true, false, Some(("done", long)), "Sort my files"), said("Space Command", "Done: Sort my files"));
    assert_eq!(notice(true, false, Some(("stopped", long)), "Sort"), said("Space Command", "Stopped: Sort"));
    assert_eq!(notice(true, false, Some(("failed", long)), "Sort"), said("Space Command", "Could not finish: Sort"));
    assert_eq!(notice(true, false, Some(("done", Duration::from_secs(20))), "Sort"), None, "a short one is seen in the bar");
    assert_eq!(notice(false, false, Some(("done", long)), "Sort"), None, "notifications off");
    assert_eq!(notice(true, false, None, "Delete 3 files?"), said("Space Command needs you", "Delete 3 files?"));
    assert_eq!(notice(false, false, None, "Delete 3 files?"), None);
    // F-11: on a locked PC no name or title shows; unlocked stays as above.
    assert_eq!(notice(true, true, None, "Delete 3 files?"), said("Space Command needs you", ""));
    assert_eq!(notice(true, true, Some(("failed", long)), "Pay rent"), said("Space Command finished", ""));
    assert_eq!(notice(true, true, Some(("done", Duration::from_secs(5))), "Pay rent"), None);
    assert_eq!(notice(false, true, None, "Delete 3 files?"), None);
}

/// A voice that writes down what it was told to say, and "speaks" until hushed.
#[derive(Default)]
pub(super) struct Ear {
    pub(super) said: Mutex<Vec<String>>,
    pub(super) talking: AtomicBool,
    pub(super) stopped: Mutex<Option<Instant>>,
    /// What the last words decode to, and how long that takes.
    pub(super) late: Mutex<Option<(u64, &'static str)>>,
    /// Hands-free results still to hand out.
    pub(super) heard: Mutex<VecDeque<Result<String, String>>>,
    /// The person talked over the voice (hands-free).
    pub(super) over: AtomicBool,
    /// A hands-free sentence that ends as listening stops: queued while the last words decode.
    pub(super) closing: Mutex<Option<&'static str>>,
    /// Decoding the last words fails with this.
    pub(super) broken: Mutex<Option<&'static str>>,
    /// The hearing model still loads.
    pub(super) loading: AtomicBool,
}
impl Voice for Arc<Ear> {
    fn getting_ready(&self) -> bool {
        self.loading.load(SeqCst)
    }
    fn talked_over(&self) -> bool {
        self.over.swap(false, SeqCst)
    }
    fn start(&self, _: bool) -> Result<(), String> {
        Ok(())
    }
    fn level(&self) -> f32 {
        0.0
    }
    fn partial(&self) -> Option<String> {
        None
    }
    fn r#final(&self) -> Result<String, String> {
        if let Some(t) = lock(&self.closing).take() {
            lock(&self.heard).push_back(Ok(t.into()));
        }
        if let Some(e) = *lock(&self.broken) {
            return Err(e.into());
        }
        let late = *lock(&self.late);
        Ok(late.map_or(String::new(), |(ms, t)| {
            std::thread::sleep(Duration::from_millis(ms));
            t.to_string()
        }))
    }
    fn say(&self, t: &str) -> Result<(), String> {
        lock(&self.said).push(t.into());
        self.talking.store(true, SeqCst);
        Ok(())
    }
    fn speak_level(&self) -> Option<f32> {
        self.talking.load(SeqCst).then_some(0.5)
    }
    fn next_heard(&self) -> Option<Result<String, String>> {
        lock(&self.heard).pop_front()
    }
    fn hush(&self) {
        self.talking.store(false, SeqCst);
        *lock(&self.stopped) = Some(Instant::now());
    }
    fn stop(&self) {
        self.hush();
    }
}

/// A brain that writes each piece of its answer after a pause.
pub(super) struct Slow(pub(super) Vec<(u64, &'static str)>);
#[async_trait::async_trait]
impl Model for Slow {
    fn name(&self) -> String {
        "slow".into()
    }
    async fn ask(
        &self,
        _: &sc_brain::model::Request,
        on_text: sc_brain::model::OnText<'_>,
        cancel: &Cancel,
    ) -> Result<sc_brain::model::Answer, String> {
        let mut all = String::new();
        for (ms, t) in &self.0 {
            // u64::MAX: a real brain that answers Stop with an error, as Ollama and agents do.
            if *ms == u64::MAX {
                cancel.wait().await;
                return Err(sc_brain::model::CANCELLED.into());
            }
            tokio::time::sleep(Duration::from_millis(*ms)).await;
            on_text(t);
            all.push_str(t);
        }
        Ok(sc_brain::model::Answer { text: all, ..Default::default() })
    }
}

/// Waits for `ok`, up to 10 s: a busy PC only makes the wait longer, never the answer wrong.
pub(super) async fn soon(ok: impl Fn() -> bool) -> bool {
    for _ in 0..200 {
        if ok() {
            return true;
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    ok()
}

/// An app that speaks replies with `ear` and thinks with `brain`; memory in a folder of its own.
pub(super) fn app_with(name: &str, ear: &Arc<Ear>, brain: Slow) -> (Arc<App>, PathBuf) {
    app_with_ui(name, Box::new(NoUi), ear, brain)
}

pub(super) fn app_with_ui(name: &str, ui: Box<dyn Ui>, ear: &Arc<Ear>, brain: Slow) -> (Arc<App>, PathBuf) {
    let dir = std::env::temp_dir().join(format!("sc-app-{name}-{}", std::process::id()));
    // Windows reuses process ids: a folder left by an earlier run with this id would leak its files in.
    let _ = std::fs::remove_dir_all(&dir);
    let a = App::at(dir.clone(), ui, Box::new(ear.clone()));
    a.edit(|s| {
        s.state.first_run = false;
        s.state.roles.insert("brain".into(), Some("slow".into()));
        store::set_setting(&mut s.state.settings, "voice.speak_replies", json!(true)).unwrap();
        store::set_setting(&mut s.state.settings, "voice.speak_typed", json!(true)).unwrap();
        // Ask mode reads no screen, so no Hands is needed.
        store::set_setting(&mut s.state.settings, "control.mode", json!("ask")).unwrap();
        store::set_setting(&mut s.state.settings, "memory.vault", json!(dir.join("vault").to_string_lossy())).unwrap();
    });
    std::fs::create_dir_all(dir.join("vault")).unwrap();
    *lock(&a.model) = Some(("slow".into(), Arc::new(brain)));
    (a, dir)
}

/// Review 8, B18: the Stop key ends what waits in line and what watches, like the Stop button.
#[tokio::test(flavor = "multi_thread")]
async fn the_stop_key_also_ends_queued_and_background_work() {
    let ear = Arc::new(Ear::default());
    let (a, dir) = app_with("keystop", &ear, Slow(vec![(1500, "The first answer.")]));
    let me = a.clone();
    let first = tokio::spawn(async move { me.ask("what is the first thing").await });
    assert!(soon(|| a.busy()).await, "the first one began");
    a.ask("then tell me the second thing").await.unwrap();
    let watch = lock(&a.watches).clone();
    a.on_note(Note::Stopped("Stopped by your key.")).await;
    first.await.unwrap().unwrap();
    assert!(watch.is_on(), "the watch ended");
    assert!(lock(&a.queue).is_empty());
    assert!(!a.history.all().iter().any(|d| d.text.contains("second")), "the queued request never ran");
    let _ = std::fs::remove_dir_all(dir);
}

/// B1b: only the person's own stop takes back a shutdown that waits; one that ended something else names it first.
#[tokio::test(flavor = "multi_thread")]
async fn a_stop_and_a_shutdown_that_waits() {
    use crate::schedule::power_waits;
    let got = Arc::new(Mutex::new(vec![]));
    let slow = Slow(vec![(3000, "The first answer.")]);
    let (a, dir) = app_with_ui("stoppower", Box::new(Rec(got.clone())), &Arc::new(Ear::default()), slow);
    let said = |t: &str| lock(&got).iter().any(|e| e.starts_with("reply ") && e.contains(t));

    // The timer is not started here, so nothing is ever due.
    a.ask("shut down in 20 minutes").await.unwrap();
    assert!(power_waits(&a));
    a.stop().await; // an agent went away
    a.on_note(Note::Stopped("Stopped: you moved the mouse.")).await;
    assert!(power_waits(&a), "not a stop of the person's");
    a.on_note(Note::Stopped(crate::hands::STOP_KEY)).await;
    assert!(!power_waits(&a) && said("The PC stays on"), "{:?}", lock(&got));

    a.ask("shut down in 20 minutes").await.unwrap();
    let me = a.clone();
    let job = tokio::spawn(async move { me.ask("what is the first thing").await });
    assert!(soon(|| lock(&a.cancel).is_some()).await);
    a.person_stops(false).await;
    assert!(power_waits(&a) && said("A shutdown is still waiting for "), "{:?}", lock(&got));
    a.person_stops(false).await;
    assert!(!power_waits(&a), "the second stop");
    job.await.unwrap().unwrap();

    // Typed, with a watched window (it holds a copy of its stop).
    a.ask("shut down in 20 minutes").await.unwrap();
    let watch = lock(&a.watches).clone();
    a.ask("stop").await.unwrap();
    assert!(watch.is_on() && power_waits(&a));
    a.ask("stop").await.unwrap();
    assert!(!power_waits(&a));

    // Paused: the key, the button and the tray, and the typed word.
    for way in 0..3 {
        a.ask("shut down in 20 minutes").await.unwrap();
        a.pause(true).await;
        lock(&got).clear();
        match way {
            0 => a.on_note(Note::Stopped(crate::hands::STOP_KEY)).await,
            1 => drop(a.person_stops(false).await),
            _ => a.ask("stop").await.unwrap(),
        }
        assert!(!power_waits(&a) && said("The PC stays on"), "{way}: {:?}", lock(&got));
        assert!(a.state().paused, "{way}: still paused");
        a.pause(false).await;
    }

    // The last minute: no time for a second stop.
    a.ask("shut down in 1 minute").await.unwrap();
    let _watch = lock(&a.watches).clone();
    a.person_stops(false).await;
    assert!(!power_waits(&a));
    let _ = std::fs::remove_dir_all(dir);
}

/// r32g: the echo of the app's own Stop can come from Hands after the person's next request has started (it travels
/// behind Resume). It never stops that request: the app stopped everything itself when it sent the Stop.
#[tokio::test(flavor = "multi_thread")]
async fn a_late_echo_of_our_own_stop_does_not_stop_the_next_request() {
    let ear = Arc::new(Ear::default());
    let got = Arc::new(Mutex::new(vec![]));
    let (a, dir) = app_with_ui("lateecho", Box::new(Rec(got.clone())), &ear, Slow(vec![(600, "The next answer.")]));
    a.stop().await;
    let me = a.clone();
    let next = tokio::spawn(async move { me.ask("what is the next thing").await });
    tokio::time::sleep(Duration::from_millis(200)).await;
    a.on_note(Note::Stopped("")).await;
    next.await.unwrap().unwrap();
    let card = lock(&got).iter().rev().find(|e| e.starts_with("task ")).cloned().unwrap_or_default();
    assert!(card.contains("\"status\":\"done\""), "{card}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Human rule 9: a background job that ends mid-task waits for the task to end, then is said once.
#[tokio::test(flavor = "multi_thread")]
async fn news_waits_for_the_end_of_the_task() {
    let ear = Arc::new(Ear::default());
    let (a, dir) = app_with("news", &ear, Slow(vec![(0, "Three lists, then. "), (600, "Here is the order for all three.")]));
    let me = a.clone();
    let run = tokio::spawn(async move { me.ask("sort my three lists").await });
    assert!(soon(|| lock(&ear.said).iter().any(|s| s.contains("Three lists"))).await, "the task began");
    a.card("The report is ready", "It has four pages.", "done");
    assert!(!lock(&ear.said).iter().any(|s| s.contains("report")), "not in the middle: {:?}", lock(&ear.said));
    run.await.unwrap().unwrap();
    let said = lock(&ear.said).clone();
    let at = said.iter().position(|s| s.contains("The report is ready")).expect("said at the end");
    // The fake AI's "sorted" is a claim Ask mode holds back (brain r20), and so is "working on it now" (f28);
    // the task's own words still come first.
    assert!(said[..at].iter().any(|s| s.contains("Three lists")), "{said:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A brain on this PC that starts only when told to.
struct Here(AtomicBool);
#[async_trait::async_trait]
impl Model for Here {
    fn name(&self) -> String {
        "here".into()
    }
    async fn load(&self, _: &Cancel, _: sc_brain::model::OnText<'_>) -> Result<(), String> {
        if self.0.load(SeqCst) { Ok(()) } else { Err("Your model would not start.".into()) }
    }
    async fn ask(
        &self,
        _: &sc_brain::model::Request,
        on_text: sc_brain::model::OnText<'_>,
        _: &Cancel,
    ) -> Result<sc_brain::model::Answer, String> {
        on_text("Paris.");
        Ok(sc_brain::model::Answer { text: "Paris.".into(), ..Default::default() })
    }
}

/// The top of the window said "Ready" over an AI on this PC that would not start.
#[tokio::test(flavor = "multi_thread")]
async fn an_ai_on_this_pc_that_would_not_start_is_not_ready_until_it_runs() {
    let (a, dir) = app_with("nostart", &Arc::new(Ear::default()), Slow(vec![]));
    let here = Arc::new(Here(AtomicBool::new(false)));
    let ready = || {
        a.edit(|s| {
            s.state.roles.insert("brain".into(), Some("this-pc:tiny".into()));
            s.state.connections.insert("this-pc".into(), Conn { status: "ready".into(), ..Default::default() });
        });
        *lock(&a.model) = Some(("this-pc:tiny".into(), here.clone()));
    };
    let is = |what: &str| a.state().connections["this-pc"].status == what;
    // Got ready ahead: at the start, the bar, the talk key.
    ready();
    a.warm();
    assert!(soon(|| is("offline")).await, "{:?}", a.state().connections);
    assert_eq!(a.state().connections["this-pc"].message, "Your model would not start.");
    // An order that needs no AI still works, and says nothing about the AI.
    a.ask("mute my replies").await.unwrap();
    assert!(is("offline"));
    here.0.store(true, SeqCst);
    a.ask("what is the capital of France").await.unwrap();
    assert!(is("ready"), "it answered: {:?}", a.state().connections);
    // It fails at an order from the main window.
    ready();
    here.0.store(false, SeqCst);
    let _ = a.ask("what is the capital of Spain").await;
    assert!(soon(|| is("offline")).await, "{:?}", a.state().connections);
    here.0.store(true, SeqCst);
    a.warm();
    assert!(soon(|| is("ready")).await, "{:?}", a.state().connections);
    let _ = std::fs::remove_dir_all(dir);
}

pub(super) struct Rec(pub(super) Arc<Mutex<Vec<String>>>);
impl Ui for Rec {
    fn notify(&self, title: &str, text: &str) {
        lock(&self.0).push(format!("notify {title}: {text}"));
    }
    fn stopped(&self) {
        lock(&self.0).push("stopped".into());
    }
    fn emit(&self, e: &str, v: Value) {
        lock(&self.0).push(format!("{e} {v}"));
    }
    fn show_main(&self, page: &str) {
        lock(&self.0).push(format!("show_main {page}"));
    }
    fn show_bar(&self, on: bool) {
        lock(&self.0).push(format!("show_bar {on}"));
    }
    fn show_overlay(&self, _: bool) {}
    fn refresh(&self, _: &AppState) {}
    fn quit(&self) {
        lock(&self.0).push("quit".into());
    }
}

/// What Hands does goes on as it came, and "none" comes once, when the work ends: also after Stop, when Hands is gone,
/// and after another agent's step.
#[tokio::test]
async fn activity_passes_through_and_ends_once_with_the_work() {
    use sc_core::protocol::Doing;
    let dir = std::env::temp_dir().join(format!("sc-app-activity-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    let seen = Arc::new(Mutex::new(vec![]));
    let a = App::at(dir.clone(), Box::new(Rec(seen.clone())), Box::new(Mute));
    let got = || -> Vec<String> {
        let all = std::mem::take(&mut *lock(&seen));
        all.iter().filter_map(|e| e.strip_prefix("activity ").map(String::from)).collect()
    };
    const TYPING: &str = r#"{"kind":"typing","at":[5,-6]}"#;
    const NONE: &str = r#"{"kind":"none","at":null}"#;
    let types = || a.on_note(Note::Doing(Doing::Typing, Some([5, -6])));
    types().await;
    a.on_note(Note::Doing(Doing::Opening, None)).await;
    let _ = a.ask("dark mode").await;
    assert_eq!(got(), [TYPING, r#"{"kind":"opening","at":null}"#, NONE]);
    types().await;
    a.stop().await;
    a.stop().await;
    assert_eq!(got(), [TYPING, NONE], "Stop");
    types().await;
    a.on_note(Note::Lost("Hands ended.".into())).await;
    assert_eq!(got(), [TYPING, NONE], "Hands is gone");
    *lock(&a.cancel) = Some(Arc::new(Cancel::default()));
    types().await;
    a.step_over();
    assert_eq!(got(), [TYPING], "between two steps of an order");
    *lock(&a.cancel) = None;
    a.step_over();
    assert_eq!(got(), [NONE], "another agent's step");
    let _ = std::fs::remove_dir_all(dir);
}

/// A Stop overtakes what still waits to be shown; a normal end does not, or a quick order would never be seen.
#[tokio::test]
async fn only_a_stop_drops_what_waits_to_be_shown() {
    let seen = Arc::new(Mutex::new(vec![]));
    let (a, dir) = app_with_ui("stopshow", Box::new(Rec(seen.clone())), &Arc::new(Ear::default()), Slow(vec![]));
    a.ask("dark mode").await.unwrap();
    assert!(!lock(&seen).iter().any(|e| e == "stopped"));
    a.stop().await;
    let at = |what: &str| lock(&seen).iter().rposition(|e| e.starts_with(what)).unwrap_or_else(|| panic!("no {what}"));
    assert!(at("stopped") < at("control"), "first dropped, then told that it is over");
    let _ = std::fs::remove_dir_all(dir);
}

/// The bar takes the keyboard, so only the person's own run opens it.
#[tokio::test]
async fn only_the_persons_run_opens_the_bar_for_texts() {
    let seen = Arc::new(Mutex::new(vec![]));
    let (a, dir) = app_with_ui("askbar", Box::new(Rec(seen.clone())), &Arc::new(Ear::default()), Slow(vec![]));
    for (origin, opens) in [(Origin::Schedule, false), (Origin::Agent, false), (Origin::Person, true)] {
        a.ask_for_texts("Form", origin);
        assert_eq!(lock(&seen).iter().any(|e| e == "show_bar true"), opens, "{origin:?}");
    }
    let _ = std::fs::remove_dir_all(dir);
}

/// A crash inside an order ends that order as any that fails: the aura goes, the person hears why, the order in line runs
/// by itself, and so does a new one.
#[tokio::test(flavor = "multi_thread")]
async fn a_crash_inside_an_order_ends_only_that_order() {
    struct Crashes(tokio::sync::Semaphore);
    #[async_trait::async_trait]
    impl Model for Crashes {
        fn name(&self) -> String {
            "crashes".into()
        }
        async fn ask(
            &self,
            _: &sc_brain::model::Request,
            _: sc_brain::model::OnText<'_>,
            _: &Cancel,
        ) -> Result<sc_brain::model::Answer, String> {
            let _ = self.0.acquire().await;
            panic!("a crash on purpose, for this test")
        }
    }
    let (seen, ear) = (Arc::new(Mutex::new(vec![])), Arc::new(Ear::default()));
    let (a, dir) = app_with_ui("crash", Box::new(Rec(seen.clone())), &ear, Slow(vec![]));
    let brain = Arc::new(Crashes(tokio::sync::Semaphore::new(0)));
    *lock(&a.model) = Some(("slow".into(), brain.clone()));
    let b = a.clone();
    let first = tokio::spawn(async move { b.ask("what is two plus two").await });
    assert!(soon(|| lock(&seen).iter().any(|e| e.contains("thinking"))).await);
    a.ask("dark mode").await.unwrap();
    assert!(!lock(&a.queue).is_empty(), "it waits in line");
    brain.0.add_permits(1);
    let said = tokio::time::timeout(Duration::from_secs(10), first).await.unwrap();
    assert_eq!(said.expect("the crash ended our own loop"), Err(request::CRASHED.into()));
    assert!(lock(&ear.said).iter().any(|s| s == request::CRASHED), "{:?}", lock(&ear.said));
    assert!(lock(&seen).iter().any(|e| e.starts_with("task ") && e.contains("two plus two") && e.contains("\"failed\"")));
    assert_eq!(a.get("/look/theme"), "dark", "the order in line did not run");
    let kept = a.history.all();
    let crashed = kept.iter().find(|d| d.text == "what is two plus two").expect("History has the order that crashed");
    assert_eq!((crashed.outcome.as_str(), crashed.person), ("Unknown", true), "nobody knows how far it came");
    assert!(lock(&a.cancel).is_none());
    // Another agent's step that crashes frees its turn as well.
    assert_eq!(a.agents_turn(async { panic!("a crash on purpose, for this test") }).await, Err::<(), _>(request::CRASHED.into()));
    a.ask("light mode").await.unwrap();
    assert_eq!(a.get("/look/theme"), "light", "a new order did not run");
    let all: Vec<String> = lock(&seen).iter().filter(|e| e.starts_with("activity ")).cloned().collect();
    assert!(all.len() > 1 && all.last().unwrap().contains("\"none\""), "{all:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// A brain that writes down all it is asked.
struct Asked(Arc<Mutex<Vec<String>>>);
#[async_trait::async_trait]
impl Model for Asked {
    fn name(&self) -> String {
        "asked".into()
    }
    async fn ask(
        &self,
        r: &sc_brain::model::Request,
        _: sc_brain::model::OnText<'_>,
        _: &Cancel,
    ) -> Result<sc_brain::model::Answer, String> {
        lock(&self.0).push(format!("{:?}", r.msgs));
        Err("The answer was cut off.".into())
    }
}

/// "Do the same" after a restart reads the history file: the person's own orders in it, as it is now.
#[tokio::test(flavor = "multi_thread")]
async fn do_the_same_works_after_a_restart_and_forgets_what_history_forgot() {
    const FIRST: &str = "open Discord and message N1E6 happy new year";
    const SAME: &str = "open Instagram and message N1E6 happy new year";
    let ear = Arc::new(Ear::default());
    let (a, dir) = app_with("same", &ear, Slow(vec![]));
    let _ = a.ask(FIRST).await;
    let _ = a.ask_as("open Telegram and message Rafi hello", None, Origin::Schedule).await;
    let _ = a.ask_as("open Signal and message Rafi hello", None, Origin::Agent).await;
    let of = |a: &App| a.history.all().iter().filter(|d| d.person).count();
    assert_eq!((a.history.all().len(), of(&a)), (3, 1), "only the person's own order counts");
    drop(a);

    let b = App::at(dir.clone(), Box::new(NoUi), Box::new(ear.clone()));
    let got = Arc::new(Mutex::new(vec![]));
    *lock(&b.model) = Some(("slow".into(), Arc::new(Asked(got.clone()))));
    let _ = b.ask("do the same on Instagram").await;
    assert!(lock(&got).iter().any(|m| m.contains(SAME)), "{got:?}");

    let _ = b.ask("the same to Rafi").await;
    assert!(lock(&got).iter().any(|m| m.contains("message Rafi happy new year")), "{got:?}");
    let (said, _) = b.run("what did I ask you before?", Origin::Person, Arc::new(Cancel::default())).await.unwrap();
    assert!(said.contains("N1E6") || said.contains("Rafi"), "{said}");

    // Deleted in the running app: gone at once.
    let _ = b.forget_history().await; // no Hands here: only its list for Undo is missing
    assert!(b.history.all().is_empty());
    lock(&got).clear();
    let _ = b.ask("do the same on Instagram").await;
    assert!(!lock(&got).iter().any(|m| m.contains("N1E6")), "{got:?}");

    // "Keep history: never" remembers nothing, also with lines still in the file.
    let old = Done { ..App::new_job("t0".into(), FIRST, Instant::now(), Origin::Person).record };
    b.history.add(&old, 30).unwrap();
    b.edit(|s| store::set_setting(&mut s.state.settings, "general.keep_history_days", json!(0)).unwrap());
    lock(&got).clear();
    let _ = b.ask("do the same on Instagram").await;
    assert!(!lock(&got).iter().any(|m| m.contains("N1E6")), "{got:?}");
    let _ = std::fs::remove_dir_all(dir);
}

/// Through the whole app: the theme by the person's words, with one short sentence and no AI asked.
#[tokio::test(flavor = "multi_thread")]
async fn the_app_changes_itself_by_words_with_no_ai() {
    let ear = Arc::new(Ear::default());
    let (a, dir) = app_with("ownwords", &ear, Slow(vec![]));
    let got = Arc::new(Mutex::new(vec![]));
    *lock(&a.model) = Some(("slow".into(), Arc::new(Asked(got.clone()))));
    let go = |t: &'static str| a.run(t, Origin::Person, Arc::new(Cancel::default()));
    a.edit(|s| store::set_setting(&mut s.state.settings, "look.theme", json!("light")).unwrap());
    let said = go("change your theme to dark").await.unwrap().0;
    assert_eq!((a.get("/look/theme"), said.as_str()), (json!("dark"), "Theme is now dark."));
    // The planner reads these.
    for (words, done) in [("hide the spaceship", true), ("bring the spaceship back", false)] {
        let said = go(words).await.unwrap().0;
        assert!(a.state().hidden == done && !said.is_empty() && said.len() < 80, "{words}: {said}");
    }
    let pace = a.get("/voice/speed");
    let said = go("speak slower").await.unwrap().0;
    assert!(a.get("/voice/speed").as_f64() < pace.as_f64(), "{said}");
    let said = go("switch to light theme and hide the spaceship").await.unwrap().0;
    assert!(a.get("/look/theme") == "light" && a.state().hidden, "{said}");
    assert!(lock(&got).is_empty(), "no AI: {got:?}");
    let _ = std::fs::remove_dir_all(dir);
}

struct Stops(Arc<std::sync::atomic::AtomicBool>);
#[async_trait::async_trait]
impl Model for Stops {
    fn name(&self) -> String {
        "stops".into()
    }
    async fn stop(&self) {
        self.0.store(true, SeqCst);
    }
    async fn ask(
        &self,
        _: &sc_brain::model::Request,
        _: sc_brain::model::OnText<'_>,
        _: &Cancel,
    ) -> Result<sc_brain::model::Answer, String> {
        Err("unused".into())
    }
}

/// Review 6, #23: normal Quit asks the brain to end the processes it started, and drops waiting requests.
#[tokio::test]
async fn quit_stops_the_brains_processes_first() {
    let dir = std::env::temp_dir().join(format!("sc-app-quit-{}", std::process::id()));
    let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
    let stopped = Arc::new(std::sync::atomic::AtomicBool::new(false));
    *lock(&a.model) = Some(("stops".into(), Arc::new(Stops(stopped.clone()))));
    lock(&a.queue).push_back(("later".into(), None, Origin::Person));
    a.quit().await;
    assert!(stopped.load(SeqCst) && lock(&a.queue).is_empty());
    let _ = std::fs::remove_dir_all(dir);
}

/// r32k: a settings file that cannot be read says nothing about how long history is kept: none is pruned at start
/// (the person may have chosen 90 days; the default is 30).
#[test]
fn r32k_damaged_settings_prune_no_history() {
    let dir = std::env::temp_dir().join(format!("sc-r32k-keep-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let when = store::iso(std::time::SystemTime::now() - Duration::from_secs(60 * 86400));
    let old = format!(r#"{{"id":"60-days","text":"x","when":"{when}","outcome":"Verified","ms":1,"usd":0.0}}"#);
    std::fs::write(dir.join("history.jsonl"), old + "\n").unwrap();
    std::fs::write(dir.join("settings.json"), r#"{"settings": {"general": {"keep_history_days": 9"#).unwrap();
    let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
    let ids: Vec<String> = a.history.all().iter().map(|d| d.id.clone()).collect();
    let _ = std::fs::remove_dir_all(dir);
    assert_eq!(ids, ["60-days"]);
}

/// r33j: a folder left by an earlier test run with the same process id (Windows reuses them) starts empty; its
/// files once failed `a_routine_and_its_window_are_saved_together_or_not_at_all` 1 run in 32.
#[test]
fn a_test_app_never_sees_files_of_an_earlier_run() {
    let dir = std::env::temp_dir().join(format!("sc-app-stale-{}", std::process::id()));
    std::fs::create_dir_all(dir.join("routines")).unwrap();
    std::fs::write(dir.join("routines/Old.json"), "{}").unwrap();
    let (_a, d) = app_with("stale", &Arc::new(Ear::default()), Slow(vec![]));
    assert_eq!(d, dir);
    assert!(!dir.join("routines/Old.json").exists());
}

/// r39f: Escape twice while it speaks and still listens (free talk): silent at once, never after the last words are
/// decoded, and those words are not an order any more.
#[tokio::test(flavor = "multi_thread")]
async fn escape_twice_does_not_wait_for_the_last_words() {
    let ear = Arc::new(Ear::default());
    let (a, dir) = app_with("esc-late", &ear, Slow(vec![(0, "hello")]));
    *lock(&ear.late) = Some((1500, "what is two plus two"));
    a.talking.store(true, SeqCst);
    ear.talking.store(true, SeqCst);
    let t = Instant::now();
    a.esc_stop().await;
    let quiet = lock(&ear.stopped).map(|at| at - t);
    assert!(quiet.is_some_and(|d| d < Duration::from_millis(300)), "the voice went silent after {quiet:?}");
    assert!(t.elapsed() < Duration::from_millis(1000), "{:?}", t.elapsed());
    tokio::time::sleep(Duration::from_millis(300)).await;
    assert!(!a.busy() && lock(&ear.said).is_empty(), "{:?}", lock(&ear.said));
    let _ = std::fs::remove_dir_all(dir);
}

/// A4: a reminder said while the timer sleeps comes to the second, not at the next 20 s look.
#[tokio::test(flavor = "multi_thread")]
async fn a_reminder_comes_to_the_second() {
    let got = Arc::new(Mutex::new(vec![]));
    let (a, dir) = app_with_ui("ontime", Box::new(Rec(got.clone())), &Arc::new(Ear::default()), Slow(vec![]));
    crate::schedule::start(a.clone());
    tokio::time::sleep(Duration::from_millis(300)).await;
    let t = Instant::now();
    a.ask("remind me in 2 seconds to stretch").await.unwrap();
    let told = || lock(&got).iter().any(|e| e.contains("Reminder: stretch"));
    assert!(soon(told).await, "{:?}", lock(&got));
    let took = t.elapsed().as_millis();
    assert!((900..3500).contains(&took), "{took} ms");
    // Meera (28 Dec): with the main window closed or covered nobody saw it, so Windows says it too.
    let windows = || lock(&got).iter().any(|e| e == "notify Space Command: Reminder: stretch");
    assert!(soon(windows).await, "{:?}", lock(&got));
    let _ = std::fs::remove_dir_all(dir);
}

/// One that came due while the app was off: told at the next start, also when that start is only the tray.
#[tokio::test(flavor = "multi_thread")]
async fn a_missed_reminder_is_told_by_windows_too() {
    let got = Arc::new(Mutex::new(vec![]));
    let (a, dir) = app_with_ui("missed", Box::new(Rec(got.clone())), &Arc::new(Ear::default()), Slow(vec![]));
    a.ask("remind me in 1 second to stretch").await.unwrap();
    tokio::time::sleep(Duration::from_millis(2200)).await;
    crate::schedule::start(a.clone());
    let told = || {
        lock(&got)
            .iter()
            .any(|e| e.starts_with("notify Space Command: Missed while Space Command was off") && e.contains("stretch"))
    };
    assert!(soon(told).await, "{:?}", lock(&got));
    let _ = std::fs::remove_dir_all(dir);
}

/// A Hands of the test's own: `answer` gives each command's reply.
pub(super) async fn fake_hands(a: &App, answer: impl Fn(Cmd) -> Result<Reply, String> + Send + 'static) {
    use sc_core::protocol::{Ask, Tell};
    use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};
    let (ours, theirs) = tokio::io::duplex(1 << 16);
    tokio::spawn(async move {
        let (r, mut w) = tokio::io::split(theirs);
        let mut lines = BufReader::new(r).lines();
        while let Ok(Some(l)) = lines.next_line().await {
            let Ask { id, cmd } = serde_json::from_str(&l).unwrap();
            let t = match answer(cmd) {
                Ok(ok) => Tell::Reply { id, ok },
                Err(why) => Tell::Failed { id, why },
            };
            w.write_all((serde_json::to_string(&t).unwrap() + "\n").as_bytes()).await.unwrap();
        }
    });
    a.hands.stand_in(sc_brain::hands_client::HandsClient::over(ours, "x").await.unwrap().0);
}
