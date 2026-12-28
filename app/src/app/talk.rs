//! Voice: the talk key, hands-free and the wake word, what was heard, and speaking replies.

use super::*;

/// A chosen voice whose model is still being checked (as after every start): nothing loads until it is,
/// or the first voice on disk would load in its place (Kokoro for a chosen Piper, about 400 MB more).
fn voice_waits(st: &AppState) -> bool {
    ["hear", "speak"].iter().any(|r| {
        let id = st.roles.get(*r).cloned().flatten();
        id.and_then(|id| st.downloads.get(&id).map(|d| d.status == "installing")).unwrap_or(false)
    })
}

/// Two taps of the talk key this close together quit Space Command (r33c).
const QUIT_TAPS: Duration = Duration::from_millis(350);
/// Free talk stops listening by itself after this long with nothing heard.
const QUIET_STOP: Duration = Duration::from_secs(120);
/// A sentence that ends on a joining word ("open the") waits this long for the rest.
const REST_WAIT: Duration = Duration::from_millis(1200);
/// Listening this long with not one sound from the microphone is a blocked or muted microphone, not a quiet room.
const NO_SOUND: Duration = Duration::from_secs(4);
const NO_SOUND_SAID: &str = "The microphone gives no sound at all. Check it is not muted, and that Windows lets apps use it: Settings, Privacy, Microphone.";
/// The hearing model still loads after `READY_WAIT`; the microphone is open and its sound waits.
const GETTING_READY: &str = "Hearing is still getting ready. You can talk now: I keep what you say.";
const READY_WAIT: Duration = Duration::from_secs(1);
/// Louder than this at the microphone counts as the person being there.
const HEARD_LEVEL: f32 = 0.03;

/// The talk key's last tap and start, and the requests that were said rather than typed.
#[derive(Default)]
pub(super) struct Keyed {
    last_tap: Option<Instant>,
    quitting: bool,
    since: Option<Instant>,
    /// When the sound was first really listened to: a hearing model still loading hears nothing yet (r39v).
    listened: Option<Instant>,
    /// The loudest sound of this listening: exactly none means Windows gives us silence.
    peak: f32,
    voiced: Vec<String>,
}

/// The next words within this long may belong to the order before ("open Spotify" ... "on the second screen", r33l).
const FOLLOW_UP: Duration = Duration::from_secs(2);

/// The order is not complete yet: it ends on a word that needs more after it.
fn unfinished(text: &str) -> bool {
    const JOINING: [&str; 22] = [
        "and", "then", "to", "the", "a", "an", "with", "open", "close", "in", "on", "of", "for", "my", "please", "um", "uh",
        "so", "but", "or", "from", "into",
    ];
    let last = text.split_whitespace().last().unwrap_or("").trim_end_matches([',', ';', ':']).to_lowercase();
    !text.trim_end().ends_with(['.', '?', '!']) && JOINING.contains(&last.as_str())
}

impl App {
    /// The talk key, from Hands. Hold mode: down listens, up ends. Otherwise each press switches listening, and
    /// two presses within `QUIT_TAPS` quit: the first acts at once, the second changes it, so nothing waits.
    pub(super) async fn talk_key(&self, down: bool) {
        if self.holds() {
            if let Err(e) = self.talk(down).await {
                self.toast(&e, "warn");
            }
            return;
        }
        if !down {
            return;
        }
        let now = Instant::now();
        // A block, so the lock is let go before anything is waited for.
        let quits = {
            let mut k = lock(&self.keyed);
            if k.quitting {
                return;
            }
            let last = k.last_tap.replace(now);
            k.quitting = last.is_some_and(|t| now - t < QUIT_TAPS);
            k.quitting
        };
        if quits {
            return self.bye().await;
        }
        if let Err(e) = self.talk(!self.talking.load(SeqCst)).await {
            self.toast(&e, "warn");
        }
    }

    /// Hold mode with a key that can be held. Right Ctrl alone only taps (its press and release come together, in
    /// either order), so with it Hold works as Press to start, press to stop.
    fn holds(&self) -> bool {
        self.get("/voice/mode") == "hold" && !sc_hands::hooks::tap_only(self.get("/keys/talk").as_str().unwrap_or(""))
    }

    /// Two taps: says Bye, shows it for a second, then ends fully.
    async fn bye(&self) {
        self.halt();
        self.talking.store(false, SeqCst);
        self.voice.stop();
        self.ui.show_overlay(true);
        self.ui.emit("reply", json!({"id": format!("bye{}", sc_core::new_id()), "text": "Bye", "done": true}));
        if self.get("/voice/speak_replies") == true {
            let _ = self.speak("Bye");
        }
        tokio::time::sleep(Duration::from_secs(1)).await;
        self.ui.quit();
    }

    /// Escape twice: stops the request, the voice and listening. The words being said are dropped, never decoded
    /// first: that took as long as the hearing model is slow, while the order and the voice went on (r39f).
    pub async fn esc_stop(&self) {
        if self.talking.load(SeqCst) {
            self.sound(false);
        }
        self.stop().await;
    }

    /// A spoken "stop" in free talk: the request, the queue, Hands and the voice end; listening goes on.
    pub(super) async fn stop_work(&self) {
        self.halts.fetch_add(1, SeqCst);
        self.ui.stopped();
        self.dictation_stops();
        lock(&self.queue).clear();
        self.forget_voiced();
        self.cancel_task();
        self.hush();
        self.hands.stop().await;
        if !lock(&self.saved).state.paused {
            self.resume_hands().await;
        }
        self.control_off();
        self.mood("listening");
    }

    /// `stop_work` for the person's own word.
    async fn person_stops_work(&self, words: &str) {
        let ended = self.work_runs();
        self.stop_work().await;
        if crate::early::takes_back(words) {
            self.about_shutdown(ended, true);
        }
    }

    /// The words before were asked on their own and now come with their rest: that request ends, so it does not
    /// run twice ("what's the weather" ... "in Dhaka").
    fn give_way(&self, text: &str) {
        let mut q = lock(&self.queue);
        if let Some(i) = q.iter().position(|(x, ..)| x.trim() == text.trim()) {
            q.remove(i);
            drop(q);
            self.take_voice(text);
            return;
        }
        drop(q);
        self.cancel_task();
        self.hush();
    }

    /// Something is going on that Escape twice would stop.
    pub fn busy(&self) -> bool {
        self.talking.load(SeqCst) || lock(&self.cancel).is_some() || self.voice.speak_level().is_some() || self.dictation_waits()
    }

    fn take_voice(&self, original: &str) -> bool {
        let mut k = lock(&self.keyed);
        let at = k.voiced.iter().position(|t| t == original);
        at.map(|i| k.voiced.remove(i)).is_some()
    }

    /// Words the person said aloud and that wait for their turn.
    pub(super) fn spoken(&self, text: &str) -> bool {
        lock(&self.keyed).voiced.iter().any(|t| t.trim() == text.trim())
    }

    pub(super) fn forget_voiced(&self) {
        lock(&self.keyed).voiced.clear();
    }

    /// The settings one request runs with: answered aloud when it was said, or typed with "also when I type" on.
    pub(super) fn reply_voice(&self, original: &str, mut settings: Value) -> Value {
        let voiced = self.take_voice(original);
        let v = &mut settings["voice"];
        // The live voice says results itself (r39b).
        let aloud = !self.live_on() && v["speak_replies"] == true && (voiced || v["speak_typed"] == true);
        v["speak_replies"] = json!(aloud);
        settings
    }

    /// An old profile was moved to the easy key and spoken answers (store, rev 5): said once, then saved.
    pub fn voice_news(&self) {
        if !std::mem::take(&mut lock(&self.saved).voice_news) {
            return;
        }
        self.edit(|_| {});
        let tap = if self.get("/keys/talk") == "rightctrl" { "Tap Right Ctrl and just talk. " } else { "" };
        self.toast(&format!("{tap}Answers to what you say are spoken now. Change this in Settings, Voice."), "info");
    }

    /// Wake word (r25f): while on, a spotter on this PC waits for the phrase (no sound leaves the PC); heard = the
    /// talk key down, then silence = key up. Turned on before its model is here, the model downloads first.
    pub(super) fn wake_sync(&self) {
        let (want, status, models, mic) = {
            let s = lock(&self.saved);
            let v = &s.state.settings["voice"];
            let status = s.state.downloads.get(sc_voice::wake::MODEL_ID).map_or(String::new(), |d| d.status.clone());
            // Speaking off (no talk key) means no microphone at all (review #4).
            // A locked PC hears nothing (SEC-008).
            let on = v["wake_word"] == true && !s.state.paused && s.state.settings["keys"]["talk"] != "" && !self.locked();
            let want = on.then(|| format!("{}{}{status}", v["wake_phrases"], v["mic"]));
            (want, status, net::models_dir(s.models_dir.as_deref()), v["mic"].as_str().map(String::from))
        };
        let mut w = lock(&self.wake);
        if w.as_ref().map(|x| &x.0) == want.as_ref() {
            return;
        }
        *w = None;
        let (Some(key), Ok(rt)) = (want, tokio::runtime::Handle::try_current()) else { return };
        // Never download here: this runs inside `edit`, and a download edits again (deadlock, review #1).
        // `after_setting` starts it; the model turning "ready" changes the key and starts the wait.
        let Some(dir) = sc_voice::wake::model_dir(&models).filter(|_| status == "ready") else {
            if status == "failed" {
                self.toast("The wake word model did not download. Turn the wake word off and on to try again.", "warn");
            }
            *w = Some((key, None));
            return;
        };
        let phrases: Vec<String> = serde_json::from_value(self.settings()["voice"]["wake_phrases"].clone()).unwrap_or_default();
        let (me, me2) = (self.me.clone(), self.me.clone());
        let busy = move || me.upgrade().is_none_or(|a| a.talking.load(SeqCst) || a.voice.speak_level().is_some());
        let heard = move |_: String| {
            if let Some(a) = me2.upgrade() {
                rt.spawn(async move { a.wake_turn().await });
            }
        };
        let me3 = self.me.clone();
        let lost = move |e: String| {
            if let Some(a) = me3.upgrade() {
                a.toast(&format!("The wake word stopped listening: {e}"), "warn");
                *lock(&a.wake) = None;
                // r35t: a microphone pulled out and another put in: listen again by itself, not only after a setting.
                let me = a.me.clone();
                std::thread::spawn(move || {
                    let alive = || me.upgrade().is_some_and(|a| lock(&a.wake).is_none());
                    if mic_back(&|| sc_voice::audio::mics().len(), &alive, &mut || std::thread::sleep(Duration::from_secs(2))) {
                        me.upgrade().inspect(|a| a.wake_sync());
                    }
                });
            }
        };
        let r = sc_voice::wake::Spotter::open(&dir, &phrases).and_then(|sp| {
            let m = sc_voice::Mic::open(mic.as_deref())?;
            let c = m.closer();
            Ok(sc_voice::wake::Waiting::start(Box::new(m), Some(c), sp, busy, heard, lost))
        });
        match r {
            Ok(x) => *w = Some((key, Some(x))),
            Err(e) => {
                *w = Some((key, None)); // said once per setting, not on every change
                self.toast(&format!("The wake word could not start: {e}"), "warn");
            }
        }
    }

    /// The wake word was heard: a turn as the talk key starts one, with the start sound, ended by silence.
    pub(super) async fn wake_turn(&self) {
        if let Err(e) = self.talk(true).await {
            return self.toast(&e, "warn");
        }
        self.key_took.store(false, SeqCst);
        if self.get("/general/sounds") != true {
            crate::win::chime(true);
        }
        // r39b: a live call hears by itself; the silence on our own microphone would end it at once.
        if self.live_on() {
            return;
        }
        let (mut end, mut last) = (sc_voice::wake::EndOfTurn::default(), Instant::now());
        // Real time between looks: a 33 ms sleep is often longer on Windows. A model still loading hears no silence.
        while self.talking.load(SeqCst) && !self.key_took.load(SeqCst) && {
            let dt = std::mem::replace(&mut last, Instant::now()).elapsed().as_secs_f32();
            self.voice.getting_ready() || !end.ended(self.voice.level(), dt)
        } {
            tokio::time::sleep(Duration::from_millis(33)).await;
        }
        // The key's own release ends a turn the person took over.
        if !self.key_took.load(SeqCst) {
            let _ = self.talk(false).await;
        }
    }

    pub(super) fn voice_configure(&self) {
        if !voice_waits(&lock(&self.saved).state) {
            self.voice.configure(&self.voice_cfg());
        }
    }

    fn voice_cfg(&self) -> crate::voice::Cfg {
        let saved = lock(&self.saved);
        let (st, v) = (&saved.state, &saved.state.settings["voice"]);
        crate::voice::Cfg {
            models: net::models_dir(saved.models_dir.as_deref()),
            hear: st.roles.get("hear").cloned().flatten().filter(|id| usable(st, id).is_ok()),
            speak: st.roles.get("speak").cloned().flatten().filter(|id| usable(st, id).is_ok()),
            mic: v["mic"].as_str().map(String::from),
            language: v["language"].as_str().unwrap_or("en").into(),
            terms: v["terms"].as_array().into_iter().flatten().filter_map(|t| t.as_str().map(String::from)).collect(),
            speed: v["speed"].as_f64().unwrap_or(1.0) as f32,
            volume: v["volume"].as_f64().unwrap_or(0.8) as f32,
            device_only: st.settings["privacy"]["device_only"] == true,
        }
    }

    /// The talk key and the microphone button. With a live voice chosen in Connections, a press opens the call and
    /// the next ends it; if the call cannot start, its one sentence shows and the voice on this PC listens.
    pub async fn talk(&self, down: bool) -> Result<(), String> {
        if self.live_on() {
            if !down {
                self.live_hang_up();
            }
            return Ok(());
        }
        if down
            && !self.talking.load(SeqCst)
            && let Some(m) = self.live_maker()
            && !lock(&self.saved).state.paused
            // First run's microphone test only shows the words, so never a call (r39b).
            && !lock(&self.saved).state.first_run
            && !self.locked()
            && self.get("/keys/talk") != ""
        {
            match self.live_start(m).await {
                Ok(()) => return Ok(()),
                Err(why) => {
                    self.toast(&why, "warn");
                    self.ui.emit("reply", json!({"id": format!("live{}", sc_core::new_id()), "text": why, "done": true}));
                }
            }
        }
        self.talk_here(down).await
    }

    /// The voice on this PC.
    pub(super) async fn talk_here(&self, down: bool) -> Result<(), String> {
        if lock(&self.saved).state.paused {
            return Err("Space Command is paused. Resume it first.".into());
        }
        if down && self.locked() {
            return Err("The PC is locked. Unlock it to talk.".into());
        }
        // First run's "Let me speak" Off clears the talk key: then the microphone stays off as well (kimi #11).
        if down && self.get("/keys/talk") == "" {
            return Err("Speaking is off. Choose a talk key in Settings to turn it on.".into());
        }
        if down {
            if self.talking.swap(true, SeqCst) {
                self.key_took.store(true, SeqCst);
                return Ok(());
            }
            if self.models_away.load(SeqCst) {
                self.check_models();
            }
            self.warm();
            self.cut_in();
            self.trial.store(lock(&self.saved).state.first_run, SeqCst);
            let hands_free = self.dictating() || self.get("/voice/mode") == "hands_free";
            if let Err(e) = self.voice.start(hands_free) {
                self.talking.store(false, SeqCst);
                if e == crate::voice::need_download() {
                    self.ui.show_main("connections/voice");
                }
                // Said by the caller: a toast from the talk key, the page's own message from the microphone button.
                return Err(e);
            }
            self.sound(true);
            self.mood("listening");
            {
                let mut k = lock(&self.keyed);
                (k.since, k.listened, k.peak) = (Some(Instant::now()), None, 0.0);
            }
            let (me, mut halts) = (self.me(), self.halts.load(SeqCst));
            tokio::spawn(async move {
                let mut last = String::new();
                // Free talk: when the person was last heard, and the start of an order still waiting for its rest.
                let (mut heard_at, mut rest): (Instant, Option<(String, Instant)>) = (Instant::now(), None);
                let mut last_said: Option<(String, Instant)> = None;
                let (began, mut waits_said) = (Instant::now(), false);
                while me.talking.load(SeqCst) {
                    let level = me.voice.level();
                    me.ui.emit("level", json!(level));
                    let loading = me.voice.getting_ready();
                    if loading {
                        heard_at = Instant::now();
                        if !waits_said && began.elapsed() > READY_WAIT {
                            waits_said = true;
                            me.toast(GETTING_READY, "info");
                        }
                    }
                    let silent = {
                        let mut k = lock(&me.keyed);
                        k.peak = k.peak.max(level);
                        if !loading {
                            k.listened.get_or_insert_with(Instant::now);
                        }
                        k.peak == 0.0 && k.listened.is_some_and(|t| t.elapsed() > NO_SOUND)
                    };
                    if hands_free && silent {
                        lock(&me.keyed).peak = f32::MIN_POSITIVE; // said once per listening
                        me.toast(NO_SOUND_SAID, "warn");
                    }
                    if level > HEARD_LEVEL || lock(&me.cancel).is_some() || me.voice.speak_level().is_some() {
                        heard_at = Instant::now();
                    }
                    if let Some(p) = me.voice.partial().filter(|p| *p != last && !me.dictating()) {
                        me.ui.emit("heard", json!({"text": crate::quick::kept(&p, None), "final": false}));
                        last = p;
                    }
                    if me.voice.talked_over() {
                        me.cut_in();
                    }
                    if let Some((t, _)) = rest.take_if(|(_, at)| at.elapsed() > REST_WAIT) {
                        me.ask_heard(t, halts);
                    }
                    if hands_free && heard_at.elapsed() > QUIET_STOP {
                        me.voice.stop();
                        me.talking.store(false, SeqCst);
                        me.dictation_ends();
                        me.mood("idle");
                        me.toast("I stopped listening after two quiet minutes. Tap the talk key to talk again.", "info");
                    }
                    // Dictation: all of it is text, also "stop it" and "yeah mum".
                    if me.dictating() {
                        (rest, last_said) = (None, None);
                    }
                    // Hands-free: each finished sentence is a request; one that ends on "the" or "and" waits for the rest.
                    while let Some(piece) = me.next_piece() {
                        let Some(r) = piece else {
                            heard_at = Instant::now();
                            continue;
                        };
                        match r {
                            // "Stop", "wait", "never mind": ends what runs and the voice, without the brain; listening goes on.
                            Ok(t) if crate::early::is_stop(&t) => {
                                heard_at = Instant::now();
                                rest = None;
                                last_said = None;
                                me.person_stops_work(&t).await;
                                halts = me.halts.load(SeqCst);
                            }
                            // Said to someone in the room ("yeah mum, one second"): nothing shows, nothing starts.
                            Ok(t) if crate::early::to_someone_else(&t) => {}
                            Ok(t) if !t.trim().is_empty() && me.halts.load(SeqCst) == halts => {
                                // "Open Spotify" acted at once; "on the second screen" right after belongs to it.
                                let t = match last_said.take() {
                                    // Not after the start of an order still waiting: `rest` already joins those.
                                    Some((l, at))
                                        if rest.is_none() && at.elapsed() < FOLLOW_UP && crate::early::follows_on(&l, &t) =>
                                    {
                                        // "What's the weather" was asked on its own; only the whole sentence may run.
                                        if !crate::early::is_order(&l) {
                                            me.give_way(&l);
                                        }
                                        crate::early::join(&l, &t)
                                    }
                                    _ => t,
                                };
                                heard_at = Instant::now();
                                let t = rest.take().map_or(t.clone(), |(r, _)| format!("{r} {}", t.trim()));
                                last_said = Some((t.clone(), Instant::now()));
                                me.ui.emit("heard", json!({"text": crate::quick::kept(&t, None), "final": true}));
                                me.check_language(&t);
                                // Here, not beside this loop: the next piece is text already.
                                if !me.trial.load(SeqCst)
                                    && sc_hands::instant::parse(&t) == Some(sc_hands::instant::Instant::Dictate(true))
                                {
                                    if let Err(e) = me.dictate_since(true, halts).await {
                                        me.toast(&e, "warn");
                                    }
                                } else if unfinished(&t) {
                                    rest = Some((t, Instant::now()));
                                } else {
                                    me.ask_heard(t, halts);
                                }
                            }
                            Ok(_) => {}
                            // Hands-free listening ended on an error: say it and stop listening (kimi #16).
                            Err(e) => {
                                me.toast(&e, "warn");
                                me.voice.stop();
                                me.talking.store(false, SeqCst);
                                me.mood("idle");
                            }
                        }
                    }
                    tokio::time::sleep(Duration::from_millis(33)).await;
                }
                if let Some((t, _)) = rest {
                    me.ask_heard(t, halts);
                }
                me.ui.emit("level", json!(0.0));
            });
            return Ok(());
        }
        let halts = self.halts.load(SeqCst);
        // An error was already said in `heard_at_key_up`; the talk key would say it a second time.
        if let Ok(Some(text)) = self.heard_at_key_up().await {
            self.ask_heard(text, halts);
        }
        Ok(())
    }

    /// Spoken words become a request, except during first run: its microphone test only shows them (review 17 #2).
    fn ask_heard(&self, text: String, halts: u64) {
        if self.trial.load(SeqCst) {
            return self.mood("idle");
        }
        lock(&self.keyed).voiced.push(text.clone());
        let me = self.me();
        tokio::spawn(async move {
            if let Err(e) = me.ask_at(&text, None, halts, Origin::Person).await {
                me.toast(&e, "warn");
            }
        });
    }

    /// The person cut in (talk key, or talking over us hands-free): stop talking, drop the rest of this reply,
    /// and keep only what they heard (about 15 letters a second).
    fn cut_in(&self) {
        if self.voice.speak_level().is_some()
            && let Some(at) = lock(&self.speaking).take()
        {
            self.voice.hush();
            let speed = self.settings()["voice"]["speed"].as_f64().unwrap_or(1.0);
            let heard = (at.elapsed().as_secs_f64() * 15.0 * speed) as usize;
            lock(&self.turns).1.heard(heard);
            let mut c = lock(&self.cut);
            *c = (c.0 + 1, heard);
        }
    }

    /// The talk key went up: the words of this turn, or None when there is nothing to do (too short, silence,
    /// or stopped while decoding). `--run --talk` waits on this turn's own request, not on History (review 8, B20).
    pub async fn heard_at_key_up(&self) -> Result<Option<String>, String> {
        if !self.talking.swap(false, SeqCst) {
            return Ok(None);
        }
        self.sound(false);
        let halts = self.halts.load(SeqCst);
        // Waits for the last words to be decoded (about 150 ms) without holding up other tasks.
        let mut text = match tokio::task::block_in_place(|| self.voice.r#final()) {
            Ok(t) => t,
            Err(e) => {
                self.dictate_last("");
                self.mood("idle");
                self.toast(&e, "warn");
                return Err(e);
            }
        };
        // The key ends dictation: its last words are written, never asked.
        if self.dictating() {
            self.dictate_last(&text);
            return Ok(None);
        }
        // Talk freely: a sentence that ended as listening stopped is queued after the listening loop has gone.
        while let Some(Some(Ok(t))) = self.next_piece() {
            if crate::early::is_stop(&t) {
                self.person_stops_work(&t).await;
                text.clear();
            } else if !crate::early::to_someone_else(&t) {
                text = format!("{text} {t}").trim().to_string();
            }
        }
        // Too short, no words, or stopped while decoding: nothing happens, and it is not an error. A release right
        // after the press is said, since in Hold mode a tap hears nothing (r33c).
        if text.trim().is_empty() || self.halts.load(SeqCst) != halts {
            self.mood("idle");
            let (since, listened, peak) = {
                let mut k = lock(&self.keyed);
                (k.since.take(), k.listened.is_some(), k.peak)
            };
            let quick = since.is_some_and(|t| t.elapsed() < Duration::from_millis(600));
            if !quick && listened && peak == 0.0 {
                self.toast(NO_SOUND_SAID, "warn");
            }
            if quick && self.halts.load(SeqCst) == halts && self.holds() {
                self.toast(
                    "I heard nothing: hold the talk key while you speak, or choose Talk freely in Settings, Voice.",
                    "info",
                );
            }
            return Ok(None);
        }
        // Before any routine lookup: what may be a routine's private text never reaches the UI.
        self.ui.emit("heard", json!({"text": crate::quick::kept(&text, None), "final": true}));
        self.check_language(&text);
        Ok(Some(text))
    }

    /// Setting `general.sounds`: a short soft sound when listening starts or stops.
    pub(super) fn sound(&self, start: bool) {
        if self.get("/general/sounds") == true {
            crate::win::chime(start);
        }
    }

    pub async fn say(&self, text: &str) -> Result<(), String> {
        let id = format!("say{}", sc_core::new_id());
        self.ui.emit("reply", json!({"id": id, "text": text, "done": true}));
        self.speak(text)
    }

    /// Speaks and sends `speak_level` 30 times a second while the voice talks.
    pub(super) fn speak(&self, text: &str) -> Result<(), String> {
        self.voice.hush();
        self.speak_more(text, true)?;
        self.voice.say_end();
        Ok(())
    }

    /// Unasked news (a job ended, a watched window changed) is spoken only at a task boundary:
    /// while a request runs or the person talks it waits, then all of it is said once after the reply.
    pub(crate) fn tell(&self, text: &str) {
        if self.get("/voice/speak_replies") != true || lock(&self.saved).state.paused {
            return;
        }
        if lock(&self.cancel).is_some() || self.talking.load(SeqCst) {
            return lock(&self.held).push(text.into());
        }
        let r = if self.voice.speak_level().is_some() {
            self.speak_more(text, false).map(|_| self.voice.say_end())
        } else {
            self.speak(text)
        };
        if let Err(e) = r {
            self.toast(&e, "warn");
        }
    }

    /// Silences our voice now (Esc in the bar), and nothing else.
    pub fn hush(&self) {
        self.voice.hush();
    }

    /// More of the reply being spoken. The first piece starts the `speak_level` stream.
    pub(super) fn speak_more(&self, text: &str, first: bool) -> Result<(), String> {
        // Nothing is said aloud on a locked PC (SEC-008).
        if self.locked() {
            return Ok(());
        }
        self.voice.say(text)?;
        if !first {
            return Ok(());
        }
        *lock(&self.speaking) = Some(Instant::now());
        let me = self.me();
        tokio::spawn(async move {
            while let Some(l) = me.voice.speak_level() {
                me.ui.emit("speak_level", json!(l));
                tokio::time::sleep(Duration::from_millis(33)).await;
            }
            me.ui.emit("speak_level", json!(0.0));
        });
        Ok(())
    }

    // ------------------------------------------------------------ the request
}

/// Waits until a microphone is there again, while nothing else opened the wake word. True when it is.
fn mic_back(mics: &dyn Fn() -> usize, still: &dyn Fn() -> bool, nap: &mut dyn FnMut()) -> bool {
    loop {
        nap();
        if !still() {
            return false;
        }
        if mics() > 0 {
            return true;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// r35t: the microphone pulled out: the wake word waits and opens again once another is put in.
    #[test]
    fn the_wake_word_comes_back_with_a_new_microphone() {
        let n = std::cell::Cell::new(0);
        let mics = || if n.get() >= 3 { 1 } else { 0 };
        assert!(mic_back(&mics, &|| true, &mut || n.set(n.get() + 1)));
        assert_eq!(n.get(), 3, "waited until one was there");
        assert!(!mic_back(&|| 0, &|| false, &mut || {}), "turned off meanwhile: nothing opens");
    }
    use crate::app::tests::*;

    #[test]
    fn voice_waits_for_its_chosen_model_check() {
        let mut st = Saved::load(std::path::Path::new("no such file")).state;
        assert!(!voice_waits(&st));
        st.roles.insert("speak".into(), Some("piper-lessac-medium".into()));
        let d = |s: &str| store::Download { done: 1, total: 1, status: s.into(), message: None };
        st.downloads.insert("piper-lessac-medium".into(), d("installing"));
        st.downloads.insert("kokoro-multi-lang-v1_1".into(), d("ready"));
        assert!(voice_waits(&st));
        st.downloads.insert("piper-lessac-medium".into(), d("ready"));
        st.downloads.insert("kokoro-multi-lang-v1_1".into(), d("installing"));
        assert!(!voice_waits(&st));
    }
    /// Review 8, B19: words still being decoded when Stop is pressed never become a request.
    #[tokio::test(flavor = "multi_thread")]
    async fn words_decoded_after_stop_are_dropped() {
        let ear = Arc::new(Ear::default());
        *lock(&ear.late) = Some((400, "open the door"));
        let (a, dir) = app_with("latevoice", &ear, Slow(vec![(0, "Done.")]));
        a.talk(true).await.unwrap();
        let me = a.clone();
        let up = tokio::spawn(async move { me.talk(false).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        a.stop().await;
        up.await.unwrap().unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(a.history.all().is_empty(), "the stopped turn did not run");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 19 #5: setup finishing while the test words are still decoded never turns them into a request.
    #[tokio::test(flavor = "multi_thread")]
    async fn mic_test_words_stay_a_test_when_setup_ends_mid_decode() {
        let ear = Arc::new(Ear::default());
        *lock(&ear.late) = Some((400, "what time is it"));
        let (a, dir) = app_with("frrace", &ear, Slow(vec![(0, "It is noon.")]));
        a.edit(|s| s.state.first_run = true);
        a.talk(true).await.unwrap();
        let me = a.clone();
        let up = tokio::spawn(async move { me.talk(false).await });
        tokio::time::sleep(Duration::from_millis(100)).await;
        a.edit(|s| s.state.first_run = false);
        up.await.unwrap().unwrap();
        tokio::time::sleep(Duration::from_millis(300)).await;
        assert!(a.history.all().is_empty(), "the test words did not run");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 17 #2: the first-run microphone test shows the words and never sends them to an AI.
    #[tokio::test(flavor = "multi_thread")]
    async fn first_run_mic_test_only_shows_the_words() {
        let ear = Arc::new(Ear::default());
        *lock(&ear.late) = Some((0, "what time is it"));
        let (a, dir) = app_with("frmic", &ear, Slow(vec![(0, "It is noon.")]));
        for first in [true, false] {
            a.edit(|s| s.state.first_run = first);
            a.talk(true).await.unwrap();
            a.talk(false).await.unwrap();
            match first {
                true => tokio::time::sleep(Duration::from_millis(300)).await,
                false => assert!(soon(|| !a.history.all().is_empty()).await, "the words ran after setup"),
            }
            assert_eq!(a.history.all().is_empty(), first, "first run {first}");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Review 8, B20: a silent turn ends at once with nothing to wait for.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_silent_turn_has_nothing_to_wait_for() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("silent", &ear, Slow(vec![]));
        a.talk(true).await.unwrap();
        assert_eq!(a.heard_at_key_up().await, Ok(None));
        *lock(&ear.late) = Some((0, "what time is it"));
        a.talk(true).await.unwrap();
        assert_eq!(a.heard_at_key_up().await, Ok(Some("what time is it".into())));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r39v: the silence of a model that still loads is not a dead microphone; a dead one is still told of.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_loading_model_is_not_a_dead_microphone() {
        let (ear, log) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("loading", Box::new(Rec(log.clone())), &ear, Slow(vec![]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.mode", json!("hands_free")).unwrap());
        let told = |t: &str| lock(&log).iter().filter(|l| l.starts_with("toast") && l.contains(t)).count();
        ear.loading.store(true, SeqCst);
        a.talk(true).await.unwrap();
        tokio::time::sleep(NO_SOUND + Duration::from_millis(700)).await;
        assert_eq!((told(NO_SOUND_SAID), told(GETTING_READY)), (0, 1));
        // The key ends it before the model was there: nothing was listened to, so nothing is known of the microphone.
        a.talk(false).await.unwrap();
        assert_eq!(told(NO_SOUND_SAID), 0);
        a.talk(true).await.unwrap();
        ear.loading.store(false, SeqCst);
        tokio::time::sleep(NO_SOUND + Duration::from_millis(700)).await;
        assert_eq!((told(NO_SOUND_SAID), told(GETTING_READY)), (1, 1));
        a.talk(false).await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Kimi review 8, #11: speaking turned off (no talk key) means the microphone stays off too.
    #[tokio::test(flavor = "multi_thread")]
    async fn no_talk_key_means_no_listening() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("nomic", &ear, Slow(vec![]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "keys.talk", json!("")).unwrap());
        assert!(a.talk(true).await.is_err());
        assert!(!a.talking.load(SeqCst));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// 28 Dec: the wake word is not in this version (its model has no licence). An old settings file that has it on
    /// opens no microphone and downloads nothing.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_old_wake_word_setting_opens_nothing_while_it_is_not_in_the_version() {
        let dir = std::env::temp_dir().join(format!("sc-app-oldwake-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let old = json!({"settings_rev": 3, "first_run": false, "settings": {"voice": {"wake_word": true}, "keys": {"talk": "ctrl+alt+t"}}});
        std::fs::write(dir.join("settings.json"), old.to_string()).unwrap();
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Arc::new(Ear::default())));
        a.wake_sync();
        assert_eq!(lock(&a.wake).is_some(), store::wake_word(), "the microphone waits for the wake word");
        if !store::wake_word() {
            a.after_setting("voice.wake_word").await;
            assert!(a.state().downloads.is_empty() && lock(&a.downloads).is_empty(), "its model is downloaded");
        }
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r25f review #1 and #4: turning the wake word on while its model is not ready never hangs (wake_sync runs
    /// inside `edit`, and a download from there edits again), and with Speaking off it never opens the microphone.
    #[tokio::test(flavor = "multi_thread")]
    async fn turning_the_wake_word_on_never_hangs_and_needs_speaking_on() {
        for (name, talk_key) in [("wakeon", "ctrl+alt+space"), ("wakemute", "")] {
            let ear = Arc::new(Ear::default());
            let (a, dir) = app_with(name, &ear, Slow(vec![]));
            let d = store::Download { done: 0, total: 1, status: "installing".into(), message: None };
            a.edit(|s| {
                s.state.downloads.insert(sc_voice::wake::MODEL_ID.into(), d);
                store::set_setting(&mut s.state.settings, "keys.talk", json!(talk_key)).unwrap();
            });
            let me = a.clone();
            // As `set` does it; written directly, because `set` refuses it in a version without the wake word.
            let t = tokio::spawn(async move {
                me.edit(|s| s.state.settings["voice"]["wake_word"] = json!(true));
                me.after_setting("voice.wake_word").await;
            });
            tokio::time::timeout(Duration::from_secs(5), t).await.expect("deadlock").unwrap();
            a.cancel_download(sc_voice::wake::MODEL_ID);
            assert_eq!(lock(&a.wake).is_some(), !talk_key.is_empty(), "{name}: wake word waits only with Speaking on");
            let _ = std::fs::remove_dir_all(dir);
        }
    }

    /// r25f: the talk key held during a wake turn keeps the turn going past the wake turn's silence timer.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_talk_key_held_in_a_wake_turn_is_not_ended_by_silence() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("wakekey", &ear, Slow(vec![]));
        let me = a.clone();
        let turn = tokio::spawn(async move { me.wake_turn().await });
        tokio::time::sleep(Duration::from_millis(300)).await;
        a.talk(true).await.unwrap(); // the person presses the talk key
        tokio::time::sleep(Duration::from_secs(6)).await; // past the 5 s "no speech" end
        assert!(a.talking.load(SeqCst), "the held key's turn was ended by the wake turn's timer");
        a.talk(false).await.unwrap();
        tokio::time::timeout(Duration::from_secs(2), turn).await.expect("wake turn left running").unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r25f: the wake word starts a turn as the talk key does, and silence ends it: its words become a request.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_wake_word_starts_a_turn_that_silence_ends() {
        let ear = Arc::new(Ear::default());
        *lock(&ear.late) = Some((0, "what time is it"));
        let (a, dir) = app_with("wake", &ear, Slow(vec![(0, "Noon.")]));
        let me = a.clone();
        let turn = tokio::spawn(async move { me.wake_turn().await });
        assert!(soon(|| a.talking.load(SeqCst)).await, "not listening after the wake word");
        tokio::time::timeout(Duration::from_secs(8), turn).await.expect("silence did not end the turn").unwrap();
        assert!(!a.talking.load(SeqCst));
        assert!(soon(|| lock(&ear.said).join("") == "Noon.").await, "{:?}", lock(&ear.said));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Kimi review 8, #16: a hands-free listening error is said and listening ends.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_hands_free_error_ends_listening() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("handsfree", &ear, Slow(vec![]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.mode", json!("hands_free")).unwrap());
        lock(&ear.heard).push_back(Err("The microphone was unplugged.".into()));
        a.talk(true).await.unwrap();
        assert!(soon(|| !a.talking.load(SeqCst)).await, "not left listening");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// SEC-008: a locked PC hears nothing (wake word, hands-free, talk key) and says nothing; unlock brings back
    /// exactly what was on.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_locked_pc_hears_and_says_nothing_until_unlock() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("locked", &ear, Slow(vec![]));
        let d = store::Download { done: 0, total: 1, status: "installing".into(), message: None };
        a.edit(|s| {
            s.state.downloads.insert(sc_voice::wake::MODEL_ID.into(), d);
            for (p, v) in [("voice.mode", json!("hands_free")), ("voice.speak_replies", json!(true))] {
                store::set_setting(&mut s.state.settings, p, v).unwrap();
            }
            s.state.settings["voice"]["wake_word"] = json!(true); // `set_setting` refuses it in a version without it
        });
        a.talk(true).await.unwrap();
        assert!(a.talking.load(SeqCst) && lock(&a.wake).is_some(), "on before the lock");

        a.on_note(Note::Locked(true)).await;
        assert!(!a.talking.load(SeqCst), "hands-free stopped listening");
        assert!(lock(&a.wake).is_none(), "the wake word's microphone is closed");
        assert!(a.talk(true).await.is_err(), "the talk key hears nothing");
        a.on_note(Note::Locked(true)).await; // a second lock message changes nothing
        a.tell("Your job finished.");
        assert!(lock(&ear.said).is_empty(), "nothing is spoken");

        a.on_note(Note::Locked(false)).await;
        assert!(a.talking.load(SeqCst), "hands-free listens again");
        assert!(lock(&a.wake).is_some(), "the wake word waits again");
        a.talk(false).await.unwrap();
        a.tell("Your job finished.");
        assert_eq!(*lock(&ear.said), ["Your job finished."], "speaks again");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// Human rule 4: the person starts talking, so the reply stops at once, says nothing more,
    /// and history keeps only what was heard.
    #[tokio::test(flavor = "multi_thread")]
    async fn cutting_in_stops_the_reply_and_keeps_what_was_heard() {
        let ear = Arc::new(Ear::default());
        let long = "The first part of a long answer is spoken now. ";
        let (a, dir) = app_with("barge", &ear, Slow(vec![(0, long), (3000, "The second part should never be spoken.")]));
        let me = a.clone();
        let run = tokio::spawn(async move { me.ask("tell me a long story about boats").await });
        assert!(soon(|| lock(&ear.said).iter().any(|s| s.contains("first part"))).await, "{:?}", lock(&ear.said));
        let t = Instant::now();
        a.talk(true).await.unwrap();
        // At once: the voice is hushed before the key press returns.
        let stopped = lock(&ear.stopped).expect("speech stopped");
        assert!(stopped >= t && stopped <= Instant::now());
        a.talk(false).await.unwrap();
        run.await.unwrap().unwrap();
        let said = lock(&ear.said).clone();
        assert!(!said.iter().any(|s| s.contains("second part")), "nothing after the cut: {said:?}");
        let turns = lock(&a.turns).1.msgs(Instant::now());
        let last = format!("{:?}", turns.last().unwrap());
        assert!(last.contains("cut in") && !last.contains("second part"), "{last}");
        let _ = std::fs::remove_dir_all(dir);
    }

    fn replies(got: &Mutex<Vec<String>>) -> Vec<String> {
        lock(got).iter().filter(|e| e.starts_with("reply ")).cloned().collect()
    }

    /// r33c: one tap listens at once, the next tap stops, two quick taps say Bye and quit.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_tap_listens_a_tap_stops_and_two_quick_taps_quit() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("taps", Box::new(Rec(got.clone())), &ear, Slow(vec![]));
        let tap = || async {
            a.on_note(Note::TalkDown).await;
            a.on_note(Note::TalkUp).await;
        };
        tap().await;
        assert!(a.talking.load(SeqCst), "listening after one tap");
        tokio::time::sleep(Duration::from_millis(500)).await;
        tap().await;
        assert!(!a.talking.load(SeqCst), "stopped by the next tap");
        tokio::time::sleep(Duration::from_millis(500)).await;
        tap().await;
        tokio::time::sleep(Duration::from_millis(100)).await;
        tap().await;
        tap().await; // a third rapid tap is part of quitting, not another quit
        tokio::time::sleep(Duration::from_millis(1200)).await;
        assert_eq!(replies(&got).iter().filter(|r| r.contains("\"Bye\"")).count(), 1, "{:?}", replies(&got));
        assert_eq!(lock(&got).iter().filter(|e| *e == "quit").count(), 1, "quit once after Bye");
        assert!(!a.talking.load(SeqCst));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn a_spoken_request_that_cannot_start_says_why() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("spokenfail", &ear, Slow(vec![]));
        a.edit(|s| s.state.settings["limits"]["daily_usd"] = json!(0.0));
        a.ask_heard("what is two plus two".into(), a.halts.load(SeqCst));
        assert!(soon(|| lock(&ear.said).join("").contains("daily limit")).await, "{:?}", lock(&ear.said));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn spoken_stop_drops_a_request_not_started_yet_and_forgets_it() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("stopspawn", &ear, Slow(vec![(0, "Four.")]));
        a.ask_heard("what is two plus two".into(), a.halts.load(SeqCst));
        a.stop_work().await;
        tokio::time::sleep(Duration::from_millis(200)).await;
        assert!(a.history.all().is_empty(), "the stopped request ran");
        assert!(lock(&a.keyed).voiced.is_empty(), "the stopped words stayed in memory");
        a.ask_heard("what is two plus two".into(), a.halts.load(SeqCst));
        assert!(soon(|| !a.history.all().is_empty()).await, "a request after Stop did not run");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// A stop said in free talk: "stop" takes back a waiting shutdown, "wait" does not, and the AI's own stop never does.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_spoken_stop_takes_back_a_waiting_shutdown() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("stopspoken", &ear, Slow(vec![]));
        a.ask("shut down in 20 minutes").await.unwrap();
        a.talking.store(true, SeqCst);
        a.stop_work().await;
        a.person_stops_work("Wait.").await;
        assert!(crate::schedule::power_waits(&a));
        a.person_stops_work("Stop.").await;
        assert!(!crate::schedule::power_waits(&a), "free talk itself is nothing that runs");
        assert!(lock(&ear.said).join(" ").contains("The PC stays on"), "{:?}", lock(&ear.said));
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r36g2: an order said twice while busy ("volume up", "volume up") is meant twice; typed twice, it waits once.
    #[tokio::test]
    async fn a_spoken_order_said_twice_while_busy_runs_twice() {
        let dir = std::env::temp_dir().join(format!("sc-app-twice-{}", std::process::id()));
        let a = App::at(dir.clone(), Box::new(NoUi), Box::new(Mute));
        *lock(&a.cancel) = Some(Arc::new(Cancel::default()));
        for _ in 0..2 {
            lock(&a.keyed).voiced.push("volume up".into());
            a.ask_at("volume up", None, a.halts.load(SeqCst), Origin::Person).await.unwrap();
        }
        assert_eq!(lock(&a.queue).len(), 2, "said twice, done twice");
        for _ in 0..2 {
            a.ask_at("open paint", None, a.halts.load(SeqCst), Origin::Person).await.unwrap();
        }
        assert_eq!(lock(&a.queue).len(), 3, "typed twice, waits once");
        *lock(&a.cancel) = None;
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33c: what the person said is answered aloud; what they typed is not, unless they chose it.
    #[tokio::test(flavor = "multi_thread")]
    async fn spoken_requests_are_answered_aloud_and_typed_ones_are_not() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("aloud", &ear, Slow(vec![(0, "Four.")]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.speak_typed", json!(false)).unwrap());
        a.ask("what is two plus two").await.unwrap();
        assert!(lock(&ear.said).is_empty(), "typed: silent {:?}", lock(&ear.said));
        lock(&ear.heard).push_back(Ok("what is two plus two".into()));
        a.talk(true).await.unwrap();
        assert!(soon(|| lock(&ear.said).join("") == "Four.").await, "spoken: {:?}", lock(&ear.said));
        a.talk(false).await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33c: the overlay shows only the reply, and "Thinking" when it takes longer than 700 ms; never the request.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_overlay_never_echoes_the_request() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("echo", Box::new(Rec(got.clone())), &ear, Slow(vec![(1500, "Done.")]));
        a.ask("close the top window please").await.unwrap();
        let r = replies(&got);
        assert!(!r.iter().any(|e| e.to_lowercase().contains("top window")), "{r:?}");
        assert!(r.iter().any(|e| e.contains("\"Thinking\"") && e.contains("\"done\":false")), "{r:?}");
        assert!(r.last().is_some_and(|e| e.contains("\"done\":true")), "the reply ends it: {r:?}");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33c: a pause after "open the" is not the end of the order: the rest joins it.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_unfinished_sentence_waits_for_the_rest() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("join", &ear, Slow(vec![(0, "Opened.")]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.mode", json!("hands_free")).unwrap());
        a.talk(true).await.unwrap();
        lock(&ear.heard).push_back(Ok("Open the".into()));
        tokio::time::sleep(Duration::from_millis(500)).await;
        lock(&ear.heard).push_back(Ok("downloads folder.".into()));
        assert!(soon(|| !a.history.all().is_empty()).await);
        tokio::time::sleep(Duration::from_millis(1500)).await;
        let all: Vec<String> = a.history.all().iter().map(|r| r.text.clone()).collect();
        assert_eq!(all, ["Open the downloads folder."]);
        a.talk(false).await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33ra: talking freely, the sentence still being said when the talk key stops listening is asked, not lost.
    #[tokio::test(flavor = "multi_thread")]
    async fn the_last_sentence_before_the_stop_tap_is_asked() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("lasttap", &ear, Slow(vec![(0, "Opened.")]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.mode", json!("hands_free")).unwrap());
        a.talk(true).await.unwrap();
        tokio::time::sleep(Duration::from_millis(100)).await;
        *lock(&ear.closing) = Some("open YouTube");
        a.talk(false).await.unwrap();
        assert!(soon(|| !a.history.all().is_empty()).await, "the last sentence was lost");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33ra: Hold with Right Ctrl (a key that only taps) listens on one tap, whichever of press and release comes
    /// first, and a hearing error is said once.
    #[tokio::test(flavor = "multi_thread")]
    async fn hold_with_a_tap_key_listens_and_errors_are_said_once() {
        let (ear, got) = (Arc::new(Ear::default()), Arc::new(Mutex::new(vec![])));
        let (a, dir) = app_with_ui("holdtap", Box::new(Rec(got.clone())), &ear, Slow(vec![]));
        a.edit(|s| {
            store::set_setting(&mut s.state.settings, "voice.mode", json!("hold")).unwrap();
            store::set_setting(&mut s.state.settings, "keys.talk", json!("rightctrl")).unwrap();
        });
        a.on_note(Note::TalkUp).await;
        a.on_note(Note::TalkDown).await;
        assert!(a.talking.load(SeqCst), "one tap listens");
        tokio::time::sleep(Duration::from_millis(500)).await;
        *lock(&ear.broken) = Some("Hearing stopped unexpectedly.");
        a.on_note(Note::TalkDown).await;
        a.on_note(Note::TalkUp).await;
        assert!(!a.talking.load(SeqCst), "the next tap stops");
        let said = lock(&got).iter().filter(|e| e.contains("Hearing stopped unexpectedly")).count();
        assert_eq!(said, 1, "{:?}", lock(&got));
        let _ = std::fs::remove_dir_all(dir);
    }

    #[test]
    fn orders_that_end_on_a_joining_word_are_unfinished() {
        for t in ["open the", "Open, um", "close Discord and", "turn the volume down to"] {
            assert!(unfinished(t), "{t}");
        }
        for t in ["open YouTube", "what time is it?", "close the tab."] {
            assert!(!unfinished(t), "{t}");
        }
    }

    /// r33l: "stop" said in free talk ends the request and the voice within 300 ms, without the brain, and listening goes on.
    /// "Use" on the person's own voice model: it runs from its folder, also when it only looks like one of the catalog.
    #[tokio::test(flavor = "multi_thread")]
    async fn an_own_voice_is_used_from_its_folder() {
        let (a, dir) = app_with("ownvoice", &Arc::new(Ear::default()), Slow(vec![]));
        let own = dir.join("my models").join("my-parakeet");
        std::fs::create_dir_all(&own).unwrap();
        for f in ["encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"] {
            std::fs::write(own.join(f), b"x").unwrap();
        }
        let mut found = crate::runtime::scan::scan(&own).unwrap().remove(0);
        for voice in [None, Some("moonshine-tiny-int8".to_string())] {
            a.edit(|s| s.state.roles.insert("hear".into(), None));
            found.voice = voice;
            assert_eq!(a.use_found(found.clone()).await.unwrap(), "my-parakeet hears you now.");
            assert_eq!(lock(&a.saved).state.roles["hear"].as_deref(), Some(&*own.to_string_lossy()));
        }
        std::fs::remove_file(own.join("tokens.txt")).unwrap();
        assert_eq!(a.use_found(found).await.unwrap_err(), "This model is missing tokens.txt.");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33rf: "What's the weather" ... "in Dhaka" is one question: the first part asked alone ends, it is not
    /// answered as well.
    #[tokio::test(flavor = "multi_thread")]
    async fn a_question_and_its_rest_are_asked_once() {
        let ear = Arc::new(Ear::default());
        let (a, dir) = app_with("weatherin", &ear, Slow(vec![(u64::MAX, "")]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.mode", json!("hands_free")).unwrap());
        a.talk(true).await.unwrap();
        lock(&ear.heard).push_back(Ok("What's the weather?".into()));
        assert!(soon(|| lock(&a.cancel).is_some()).await, "the first part was asked");
        lock(&ear.heard).push_back(Ok("in Dhaka".into()));
        assert!(soon(|| lock(&ear.heard).is_empty()).await);
        assert!(soon(|| lock(&a.queue).is_empty() && lock(&a.cancel).is_some()).await, "the first part still runs");
        a.stop().await;
        let _ = std::fs::remove_dir_all(dir);
    }

    #[tokio::test(flavor = "multi_thread")]
    async fn saying_stop_ends_the_work_and_the_voice_at_once() {
        let ear = Arc::new(Ear::default());
        let long = "The first part of a long answer is spoken now. ";
        let (a, dir) = app_with("saystop", &ear, Slow(vec![(0, long), (u64::MAX, "")]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.mode", json!("hands_free")).unwrap());
        a.talk(true).await.unwrap();
        let me = a.clone();
        let run = tokio::spawn(async move { me.ask("tell me a long story about boats").await });
        assert!(soon(|| lock(&ear.said).iter().any(|s| s.contains("first part"))).await);
        let t = Instant::now();
        lock(&ear.heard).push_back(Ok("Stop.".into()));
        assert!(soon(|| lock(&ear.stopped).is_some_and(|s| s >= t)).await, "voice hushed");
        assert!(soon(|| lock(&a.cancel).is_none()).await, "request ended");
        assert!(t.elapsed() < Duration::from_millis(300), "{:?}", t.elapsed());
        let _ = run.await;
        assert!(a.history.all().iter().all(|r| r.text != "Stop."), "not a request");
        assert!(a.talking.load(SeqCst), "still listening");
        a.talk(false).await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }

    /// f32: talking over the voice in hands-free cuts the reply just as the talk key does.
    #[tokio::test(flavor = "multi_thread")]
    async fn talking_over_the_voice_hands_free_cuts_the_reply() {
        let ear = Arc::new(Ear::default());
        let long = "The first part of a long answer is spoken now. ";
        let (a, dir) = app_with("talkover", &ear, Slow(vec![(0, long), (3000, "The second part should never be spoken.")]));
        a.edit(|s| store::set_setting(&mut s.state.settings, "voice.mode", json!("hands_free")).unwrap());
        a.talk(true).await.unwrap();
        let me = a.clone();
        let run = tokio::spawn(async move { me.ask("tell me a long story about boats").await });
        assert!(soon(|| lock(&ear.said).iter().any(|s| s.contains("first part"))).await, "{:?}", lock(&ear.said));
        let t = Instant::now();
        ear.over.store(true, SeqCst);
        assert!(soon(|| lock(&ear.stopped).is_some_and(|s| s >= t)).await, "reply hushed");
        run.await.unwrap().unwrap();
        let said = lock(&ear.said).clone();
        assert!(!said.iter().any(|s| s.contains("second part")), "nothing after the cut: {said:?}");
        let last = format!("{:?}", lock(&a.turns).1.msgs(Instant::now()).last().unwrap());
        assert!(last.contains("cut in"), "{last}");
        a.talk(false).await.unwrap();
        let _ = std::fs::remove_dir_all(dir);
    }
}
