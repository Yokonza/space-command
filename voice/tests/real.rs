//! Tests with real models, voices, speakers and microphone. Models: `SC_VOICE_MODELS` or D:\build\models\voice.
//! Each test says "skipped" and passes when what it needs is not on this PC.
use sc_voice::audio::{RATE, Samples, resample};
use sc_voice::speak::{Sherpa, Speak, Speaker};
use sc_voice::{Event, Hear, Mic, Source, Vad, hear, listen};
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

mod common;
use common::beside_dlls;

fn models() -> Option<PathBuf> {
    let p = PathBuf::from(std::env::var("SC_VOICE_MODELS").unwrap_or("D:/build/models/voice".into()));
    p.join("silero_vad.onnx").exists().then_some(p).or_else(|| {
        eprintln!("skipped: no models");
        None
    })
}

fn synth(v: &mut dyn Speak, text: &str) -> Vec<f32> {
    let mut out = Vec::new();
    v.speak(text, &mut |s, rate| {
        out.extend(resample(s, rate, RATE));
        true
    })
    .unwrap();
    out
}

fn words(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric() || *c == ' ').collect()
}

#[test]
fn spoken_sentence_is_heard_through_the_hands_free_path_quickly() {
    if !beside_dlls("spoken_sentence_is_heard_through_the_hands_free_path_quickly") {
        return;
    }
    let Some(m) = models() else { return };
    let mut voice = sc_voice::speak::Windows::open(None, 1.0).unwrap();
    let speech = synth(&mut voice, "Open the downloads folder.");
    let mut h = hear::open("parakeet-tdt-0.6b-v3-int8", &m.join("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"), "en").unwrap();
    let mut vad = Vad::open(&m.join("silero_vad.onnx"), 0.35).unwrap();
    let mut sound = vec![0.0; RATE as usize];
    sound.extend(&speech);
    sound.extend(vec![0.0; RATE as usize]);
    let mut ev = Vec::new();
    let heard =
        listen(&mut Samples::new(sound.clone(), false), h.as_mut(), Some(&mut vad), &AtomicBool::new(false), &mut |e| ev.push(e))
            .unwrap()
            .unwrap();
    assert_eq!(words(&heard.text), "open the downloads folder");
    assert!(heard.delay < Duration::from_millis(250), "{:?}", heard.delay);
    let loud = ev.iter().filter_map(|e| if let Event::Level(l) = e { Some(*l) } else { None }).fold(0.0, f32::max);
    assert!(loud > 0.5, "loudness should follow the voice, peak {loud}");
}

/// A room: the microphone hears what the speakers play (delayed, echoed, a little distorted) plus the person,
/// and the echo canceller takes the played voice out again, as `Mic` does.
struct Room {
    mic: Vec<f32>,
    echo: Vec<f32>,
    played: Vec<f32>,
    pos: Arc<std::sync::atomic::AtomicUsize>,
    /// Where our voice was stopped (talk-over): nothing plays from there on.
    cut: Arc<std::sync::atomic::AtomicUsize>,
    aec: sc_voice::audio::Aec,
}

impl Room {
    fn new(played: Vec<f32>, person: &[f32], at: usize, aec: sc_voice::audio::Aec) -> Self {
        // 30 ms to the mic, then walls at 9, 23 and 47 ms after it, and a soft-clipping speaker.
        let taps = [(480, 0.5), (624, -0.2), (848, 0.12), (1232, -0.06)];
        let echo: Vec<f32> = (0..played.len())
            .map(|i| {
                let e: f32 = taps.iter().map(|&(d, g)| if i >= d { g * played[i - d] } else { 0.0 }).sum();
                (1.5 * e).tanh() / 1.5
            })
            .collect();
        let mut mic = vec![0.0; played.len()];
        for (i, p) in person.iter().enumerate() {
            if let Some(m) = mic.get_mut(at + i) {
                *m += p;
            }
        }
        // A quiet room hum, so the canceller never sees pure silence.
        let mut seed = 1u32;
        for m in &mut mic {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            *m += (seed as f32 / u32::MAX as f32 - 0.5) * 0.002;
        }
        Self { mic, echo, played, pos: Arc::default(), cut: Arc::new(usize::MAX.into()), aec }
    }
}

impl Source for Room {
    fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
        let p = self.pos.load(Relaxed);
        if p >= self.mic.len() {
            return Ok(None);
        }
        let e = (p + 320).min(self.mic.len());
        let cut = self.cut.load(Relaxed);
        let on = |i: usize| i < cut;
        let mut b: Vec<f32> = (p..e).map(|i| self.mic[i] + if on(i.saturating_sub(480)) { self.echo[i] } else { 0.0 }).collect();
        let played: Vec<f32> = (p..e).map(|i| if on(i) { self.played[i] } else { 0.0 }).collect();
        self.aec.clean(&mut b, &played);
        self.pos.store(e, Relaxed);
        Ok(Some(b))
    }
    fn echo_left(&self) -> f32 {
        self.aec.left()
    }
}

#[test]
fn talk_over_stops_our_voice_fast_but_not_for_its_own_echo_or_a_cough() {
    if !beside_dlls("talk_over_stops_our_voice_fast_but_not_for_its_own_echo_or_a_cough") {
        return;
    }
    let Some(m) = models() else { return };
    let mut voice = sc_voice::speak::Windows::open(None, 1.0).unwrap();
    let ours = synth(
        &mut voice,
        "I found three files in your downloads folder. The largest one is a video from last week, and the newest is a \
         report you saved this morning. Shall I open the report, or move the video to another drive?",
    );
    let ours: Vec<f32> = ours.iter().map(|s| s * 0.6).collect();
    let mut h = hear::open("parakeet-tdt-0.6b-v3-int8", &m.join("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"), "en").unwrap();
    let mut vad = Vad::open(&m.join("silero_vad.onnx"), 0.4).unwrap();
    let speaking = AtomicBool::new(true);
    let mut aec = sc_voice::audio::Aec::default();
    // Our voice alone, several times over: it must never take itself for the person.
    let mut false_stops = 0;
    for _ in 0..3 {
        let mut room = Room::new(ours.clone(), &[], 0, aec);
        let r = listen(&mut room, h.as_mut(), Some(&mut vad), &speaking, &mut |e| false_stops += (e == Event::TalkOver) as i32)
            .unwrap();
        assert!(r.is_none(), "it heard itself: {r:?}");
        aec = room.aec;
    }
    eprintln!("false talk-overs from our own voice: {false_stops} in {:.0} s", 3.0 * ours.len() as f32 / RATE as f32);
    assert_eq!(false_stops, 0);
    // A cough (a 250 ms burst of noise as loud as speech) does not stop it.
    let mut seed = 7u32;
    let cough: Vec<f32> = (0..RATE as usize / 4)
        .map(|i| {
            seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
            (seed as f32 / u32::MAX as f32 - 0.5) * 0.8 * (1.0 - i as f32 / 4000.0)
        })
        .collect();
    let mut stops = 0;
    let mut room = Room::new(ours.clone(), &cough, 2 * RATE as usize, aec);
    let r = listen(&mut room, h.as_mut(), Some(&mut vad), &speaking, &mut |e| stops += (e == Event::TalkOver) as i32).unwrap();
    assert_eq!((stops, r.map(|r| r.text)), (0, None), "a cough stopped our voice");
    aec = room.aec;
    // The person talks over it: stopped within 300 ms of their first word, and every word heard.
    let dir = m.join("test-sentences");
    let person = sc_voice::audio::read_wav(&dir.join("00-windows-George.wav")).unwrap();
    let start = person.iter().position(|s| s.abs() > 0.02).unwrap();
    let at = 2 * RATE as usize;
    let mut room = Room::new(ours.clone(), &person, at, aec);
    let (pos, cut) = (room.pos.clone(), room.cut.clone());
    let mut when = None;
    let heard = listen(&mut room, h.as_mut(), Some(&mut vad), &speaking, &mut |e| {
        if e == Event::TalkOver {
            let p = *when.get_or_insert(pos.load(Relaxed));
            cut.store(p + 160, Relaxed); // the speakers fall silent after one 10 ms buffer
        }
    })
    .unwrap()
    .unwrap();
    let ms = (when.expect("no talk-over") as f32 - (at + start) as f32) / 16.0;
    eprintln!("talk-over noticed {ms:.0} ms after the first word; heard \"{}\"", heard.text);
    // 300 ms in all: this plus one speaker buffer (`speaker_..._stops_within_100ms` measures that part).
    assert!(ms < 270.0, "{ms} ms");
    assert_eq!(words(&heard.text), "open notepad and type hello world");
}

#[test]
fn kokoro_and_piper_speak_words_that_can_be_heard_back() {
    if !beside_dlls("kokoro_and_piper_speak_words_that_can_be_heard_back") {
        return;
    }
    let Some(m) = models() else { return };
    let mut h = hear::open("parakeet-tdt-0.6b-v3-int8", &m.join("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"), "en").unwrap();
    for dir in ["kokoro-multi-lang-v1_1", "vits-piper-en_US-lessac-high"] {
        if !m.join(dir).exists() {
            eprintln!("skipped: {dir}");
            continue;
        }
        let mut v = Sherpa::open(&m.join(dir), 0, 1.0).unwrap();
        let mut heard = |text: &str| {
            let speech = synth(&mut v, text);
            let t = listen(&mut Samples::new(speech, false), h.as_mut(), None, &AtomicBool::new(false), &mut |_| {})
                .unwrap()
                .unwrap()
                .text;
            // The hearing model sometimes writes "minute s".
            words(&t).replace(' ', "")
        };
        // "minutes" is missing from Kokoro's US list and was once dropped silently.
        let t = heard("Start a timer for ten minutes.");
        assert!(t.contains("timer") && t.contains("minutes"), "{dir}: {t}");
        // A first clause cut early ends with no mark; Kokoro once swallowed its last word.
        let t = heard("My sister lives in");
        assert!(t.contains("sisterlivesin"), "{dir}: {t}");
    }
}

/// A light PC has Piper's own download only: its archive and the word list beside it, no Kokoro.
#[test]
fn piper_speaks_from_its_own_download_without_kokoro() {
    if !beside_dlls("piper_speaks_from_its_own_download_without_kokoro") {
        return;
    }
    let Some(m) = models() else { return };
    let (piper, kokoro) = (m.join("vits-piper-en_US-lessac-medium"), m.join("kokoro-multi-lang-v1_1"));
    if !piper.exists() || !kokoro.exists() {
        return eprintln!("skipped: no Piper medium");
    }
    let t = std::env::temp_dir().join(format!("sc-piper-alone-{}", std::process::id()));
    let voice = t.join("piper-lessac-medium").join("vits-piper-en_US-lessac-medium");
    std::fs::create_dir_all(&voice).unwrap();
    for n in ["en_US-lessac-medium.onnx", "tokens.txt"] {
        std::fs::copy(piper.join(n), voice.join(n)).unwrap();
    }
    // The catalog's loose file: the same bytes as Kokoro's list.
    std::fs::copy(kokoro.join("lexicon-us-en.txt"), t.join("piper-lessac-medium").join("lexicon-us-en.txt")).unwrap();
    let samples = synth(&mut Sherpa::open(&voice, 0, 1.0).unwrap(), "Hello there, the light voice works.");
    let _ = std::fs::remove_dir_all(&t);
    assert!(samples.len() > RATE as usize, "{} samples", samples.len());
}

#[test]
fn speaker_speaks_as_text_arrives_reports_loudness_and_stops_within_100ms() {
    if std::env::var_os("SC_SCREEN_TURN").is_none() {
        return eprintln!("skipped: plays aloud, run in the screen turn");
    }
    if !beside_dlls("speaker_speaks_as_text_arrives_reports_loudness_and_stops_within_100ms") {
        return;
    }
    let levels = Arc::new(Mutex::new(Vec::new()));
    let l2 = levels.clone();
    let voice = Box::new(sc_voice::speak::Windows::open(None, 1.0).unwrap());
    let sp = match Speaker::new(voice, move |x| l2.lock().unwrap().push(x)) {
        Ok(s) => s,
        Err(e) => return eprintln!("skipped: {e}"),
    };
    sp.set_volume(0.05); // quiet: this PC is shared
    let t = Instant::now();
    sp.begin();
    sp.say("Opening your downloads. ");
    sp.say("This second sentence is long enough to still be playing when we stop it");
    while sp.first_sound().is_none() {
        assert!(t.elapsed() < Duration::from_secs(5), "no sound");
        std::thread::sleep(Duration::from_millis(5));
    }
    let first = sp.first_sound().unwrap() - t;
    assert!(first < Duration::from_millis(500), "first sound after {first:?}");
    std::thread::sleep(Duration::from_millis(300));
    let n = levels.lock().unwrap().len();
    assert!(n >= 6, "loudness about 30 a second, got {n} in {:?}", t.elapsed());
    let s = Instant::now();
    sp.stop();
    while sp.busy() {
        assert!(s.elapsed() < Duration::from_millis(100), "still speaking after stop");
        std::thread::sleep(Duration::from_millis(1));
    }
    // The rest of the reply never comes out.
    sp.end();
    std::thread::sleep(Duration::from_millis(300));
    assert!(!sp.busy());
    assert!(!sp.speaking().load(Relaxed));
    // After 12 s of silence the speakers are closed; the next answer starts no more than 100 ms later than the first.
    std::thread::sleep(Duration::from_secs(12));
    let t = Instant::now();
    sp.begin();
    sp.say("Opening your downloads. ");
    while sp.first_sound().is_none() {
        assert!(t.elapsed() < Duration::from_secs(5), "no sound after a rest: {:?}", sp.error());
        std::thread::sleep(Duration::from_millis(5));
    }
    let again = sp.first_sound().unwrap() - t;
    println!("first sound after {first:?}, after a rest {again:?}");
    assert!(again < first + Duration::from_millis(100), "after a rest {again:?}, before {first:?}");
}

#[test]
fn whisper_server_loads_while_used_and_leaves_no_process_behind() {
    if !beside_dlls("whisper_server_loads_while_used_and_leaves_no_process_behind") {
        return;
    }
    let Some(m) = models() else { return };
    let count = || {
        let o = std::process::Command::new("tasklist").args(["/FI", "IMAGENAME eq whisper-server.exe", "/NH"]).output().unwrap();
        String::from_utf8_lossy(&o.stdout).matches("whisper-server.exe").count()
    };
    let before = count();
    let mut voice = sc_voice::speak::Windows::open(None, 1.0).unwrap();
    let speech = synth(&mut voice, "Close this window.");
    {
        let mut h = hear::Whisper::open(&m.join("whisper"), "whisper-tiny.en", "en").unwrap();
        h.quiet = Duration::from_secs(1);
        assert!(!h.loaded(), "loads only when the person talks");
        for _ in 0..2 {
            let t = listen(&mut Samples::new(speech.clone(), false), &mut h, None, &AtomicBool::new(false), &mut |_| {})
                .unwrap()
                .unwrap();
            assert_eq!(words(&t.text), "close this window");
            assert_eq!(count(), before + 1);
            std::thread::sleep(Duration::from_millis(1500));
            assert!(!h.loaded(), "unloads after the quiet time");
            assert_eq!(count(), before);
        }
        h.quiet = Duration::from_secs(60);
        h.start();
        assert_eq!(count(), before + 1);
    }
    std::thread::sleep(Duration::from_millis(300));
    assert_eq!(count(), before);
}

#[test]
fn microphone_opens_only_while_listening_and_closes_on_key_up() {
    if std::env::var_os("SC_SCREEN_TURN").is_none() {
        return eprintln!("skipped: opens the microphone, run in the screen turn");
    }
    if !beside_dlls("microphone_opens_only_while_listening_and_closes_on_key_up") {
        return;
    }
    let mut mic = match Mic::open(None) {
        Ok(m) => m,
        Err(e) => return eprintln!("skipped: {e}"),
    };
    let t = Instant::now();
    let mut got = 0;
    while t.elapsed() < Duration::from_millis(300) {
        got += mic.next().unwrap().map_or(0, |b| b.len());
    }
    assert!(got > RATE as usize / 10, "only {got} samples in 300 ms");
    let t = Instant::now();
    mic.close().unwrap(); // key up: returns only once the stream is gone
    eprintln!("microphone closed {:?} after key up", t.elapsed());
    assert!(t.elapsed() < Duration::from_millis(300));
    let t = Instant::now();
    while mic.next().unwrap().is_some() {}
    assert!(t.elapsed() < Duration::from_millis(200));
}

/// A source that notes the peak loudness and the most sound left after echo removal.
struct Peek<'a>(&'a mut Mic, &'a mut f32, &'a mut f32);
impl Source for Peek<'_> {
    fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
        let b = self.0.next()?;
        if let Some(b) = &b {
            *self.1 = self.1.max(sc_voice::audio::level(b));
            *self.2 = self.2.max(self.0.echo_left().min(0.999));
        }
        Ok(b)
    }
    fn echo_left(&self) -> f32 {
        self.0.echo_left()
    }
}

/// The real room (screen turn only: it plays aloud and records): our voice from the speakers must not stop
/// itself, and a person's voice from another player (not ours, so not taken out) must.
#[test]
fn talk_over_in_the_real_room() {
    if std::env::var_os("SC_SCREEN_TURN").is_none() {
        return eprintln!("skipped: plays aloud, run in the screen turn");
    }
    if !beside_dlls("talk_over_in_the_real_room") {
        return;
    }
    let Some(m) = models() else { return };
    let text = "I found three files in your downloads folder. The largest one is a video from last week, and the \
                newest is a report you saved this morning. Shall I open the report, or move the video to another drive?";
    let spk = Arc::new(Speaker::new(Box::new(sc_voice::speak::Windows::open(None, 1.0).unwrap()), |_| {}).unwrap());
    spk.set_volume(0.5);
    let mut h = hear::open("parakeet-tdt-0.6b-v3-int8", &m.join("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"), "en").unwrap();
    let mut vad = Vad::open(&m.join("silero_vad.onnx"), 0.4).unwrap();
    // The mic that hears our speakers best (this PC also has silent virtual ones).
    let mut best = (0f32, None);
    for name in sc_voice::audio::mics() {
        let Ok(mut mic) = Mic::open(Some(&name)) else { continue };
        spk.say("Testing the microphone.");
        spk.end();
        let close = mic.closer();
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(1800));
            close.store(true, Relaxed);
        });
        let mut peak = 0f32;
        while let Ok(Some(b)) = mic.next() {
            peak = peak.max(sc_voice::audio::level(&b));
        }
        eprintln!("talk-over: mic {name}: peak {peak:.2}");
        if peak > best.0 {
            best = (peak, Some(name));
        }
    }
    let Some(chosen) = best.1.filter(|_| best.0 > 0.1) else {
        return eprintln!("skipped: no microphone hears the speakers (muted, blocked or far away)");
    };
    let mut run = |person: Option<&std::path::Path>| {
        let mut mic = match Mic::open(Some(&chosen)) {
            Ok(m) => m,
            Err(e) => panic!("no microphone: {e}"),
        };
        let close = mic.closer();
        spk.say(text);
        spk.end();
        let (s2, c2) = (spk.clone(), close.clone());
        let player = person.map(|p| {
            let p = p.to_path_buf();
            std::thread::spawn(move || {
                use std::io::BufRead;
                // Loaded first, then timed from "go", so PowerShell's start-up is not counted.
                let cmd = format!(
                    "$p = New-Object Media.SoundPlayer '{}'; $p.Load(); Start-Sleep 2; [Console]::Out.WriteLine('go'); $p.PlaySync()",
                    p.display()
                );
                let mut c = std::process::Command::new("powershell")
                    .args(["-NoProfile", "-Command", &cmd])
                    .stdout(std::process::Stdio::piped())
                    .spawn()
                    .unwrap();
                let mut line = String::new();
                std::io::BufReader::new(c.stdout.take().unwrap()).read_line(&mut line).unwrap();
                let t = Instant::now();
                c.wait().unwrap();
                t
            })
        });
        std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(500));
            while s2.busy() || s2.speaking().load(Relaxed) {
                std::thread::sleep(Duration::from_millis(50));
            }
            std::thread::sleep(Duration::from_millis(1500));
            c2.store(true, Relaxed);
        });
        let (mut overs, mut heard, mut loud, mut left) = (vec![], vec![], 0f32, 0f32);
        let muted = spk.speaking();
        let mut mic = Peek(&mut mic, &mut loud, &mut left);
        while let Some(r) = listen(&mut mic, h.as_mut(), Some(&mut vad), &muted, &mut |e| {
            if e == Event::TalkOver {
                spk.stop();
                overs.push(Instant::now());
            }
        })
        .unwrap()
        {
            heard.push(r.text);
        }
        eprintln!("talk-over: mic peak loudness {loud:.2} after echo removal, most left {left:.2}");
        (overs, heard, player.map(|p| p.join().unwrap()))
    };
    let (overs, heard, _) = run(None);
    eprintln!("talk-over: our own voice aloud stopped itself {} times; heard {heard:?}", overs.len());
    assert!(overs.is_empty() && heard.is_empty());
    // The person's sentence, quieter than our voice is played.
    let person: Vec<f32> = sc_voice::audio::read_wav(&m.join("test-sentences").join("00-windows-George.wav"))
        .unwrap()
        .iter()
        .map(|s| s * 0.5)
        .collect();
    let lead = person.iter().position(|s| s.abs() > 0.02).unwrap() as f32 / 16.0;
    let file = std::env::temp_dir().join("sc-talk-over-person.wav");
    std::fs::write(&file, sc_voice::audio::wav_bytes(&person, RATE)).unwrap();
    let (overs, heard, started) = run(Some(&file));
    let ms = overs.first().map(|o| (*o - started.unwrap()).as_secs_f32() * 1000.0 - lead);
    eprintln!(
        "talk-over: a person aloud stopped it {ms:?} ms after their first word (includes the player's start); heard {heard:?}"
    );
    assert!(ms.is_some_and(|ms| ms < 300.0), "talk-over took {ms:?} ms, the goal is under 300");
    assert!(heard.iter().any(|h| words(h).contains("notepad")), "{heard:?}");
}

/// Kokoro's quoting fix at its call site (`Sherpa::speak`): quote marks, brackets and a curly apostrophe stuck to
/// words reach the engine as words it knows, so each is heard back.
#[test]
fn kokoro_speaks_words_with_quotes_and_apostrophes_stuck_to_them() {
    if !beside_dlls("kokoro_speaks_words_with_quotes_and_apostrophes_stuck_to_them") {
        return;
    }
    let Some(m) = models() else { return };
    let kokoro = m.join("kokoro-multi-lang-v1_1");
    if !kokoro.exists() {
        return eprintln!("skipped: no Kokoro");
    }
    let mut h = hear::open("parakeet-tdt-0.6b-v3-int8", &m.join("sherpa-onnx-nemo-parakeet-tdt-0.6b-v3-int8"), "en").unwrap();
    let speech = synth(&mut Sherpa::open(&kokoro, 0, 1.0).unwrap(), "I said \"Thank you\" and (please) don’t worry.");
    let t =
        listen(&mut Samples::new(speech, false), h.as_mut(), None, &AtomicBool::new(false), &mut |_| {}).unwrap().unwrap().text;
    let t = words(&t).replace(' ', "");
    assert!(t.contains("thankyou") && t.contains("please") && t.contains("don"), "{t}");
}
