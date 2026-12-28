//! Wake word on our own synthetic speech: the phrase is heard, other speech and noise are not.
//! Needs the KWS model in the app's download layout (SC_WAKE_MODELS, default E:/sc-docs-models/app); skips without it.
mod common;
use common::beside_dlls;
use sc_voice::wake::{Pieces, model_dir};
use std::path::PathBuf;

fn kws() -> Option<PathBuf> {
    let m = PathBuf::from(std::env::var("SC_WAKE_MODELS").unwrap_or("E:/sc-docs-models/app".into()));
    let d = model_dir(&m);
    if d.is_none() {
        eprintln!("skipped: no wake word model under {}", m.display());
    }
    d
}

/// Our sentencepiece cut matches the one the model's makers shipped for their own example phrases.
#[test]
fn phrases_are_cut_like_the_models_own_keyword_list() {
    let Some(d) = kws() else { return };
    let p = Pieces::read(&d.join("bpe.model")).unwrap();
    let raw = std::fs::read_to_string(d.join("keywords_raw.txt")).unwrap();
    let want = std::fs::read_to_string(d.join("keywords.txt")).unwrap();
    for (r, w) in raw.lines().zip(want.lines()) {
        assert_eq!(p.encode(r).as_deref(), Some(w.trim()), "{r}");
    }
}

/// Every English voice we can make here: Windows' voices, and Piper and Kokoro speakers when downloaded.
fn voices() -> Vec<(String, Box<dyn sc_voice::Speak>)> {
    use sc_voice::speak::{Sherpa, Windows};
    let mut v: Vec<(String, Box<dyn sc_voice::Speak>)> = vec![];
    for n in Windows::voices()
        .into_iter()
        .filter(|n| n.contains("English") || ["David", "Zira", "Mark", "George", "Hazel", "Susan"].iter().any(|x| n.contains(x)))
    {
        for speed in [0.9, 1.2] {
            if let Ok(w) = Windows::open(Some(&n), speed) {
                v.push((format!("{n} x{speed}"), Box::new(w)));
            }
        }
    }
    let m = PathBuf::from(std::env::var("SC_VOICE_MODELS").unwrap_or("D:/build/models/voice".into()));
    for (dir, sids) in [("vits-piper-en_US-lessac-medium", vec![0]), ("kokoro-multi-lang-v1_1", vec![0, 3, 6, 11, 21])] {
        for sid in sids {
            if let Ok(s) = Sherpa::open(&m.join(dir), sid, 1.0) {
                v.push((format!("{dir} {sid}"), Box::new(s)));
            }
        }
    }
    v
}

fn say(e: &mut dyn sc_voice::Speak, text: &str) -> Vec<f32> {
    let mut out = vec![];
    e.speak(text, &mut |s, rate| {
        out.extend(sc_voice::audio::resample(s, rate, sc_voice::audio::RATE));
        true
    })
    .unwrap();
    out
}

/// A quiet room: soft noise, so the spotter never gets digital silence.
fn noise(secs: f32, loud: f32, seed: &mut u32) -> Vec<f32> {
    (0..(secs * 16000.0) as usize)
        .map(|_| {
            *seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
            (*seed as f32 / u32::MAX as f32 - 0.5) * 2.0 * loud
        })
        .collect()
}

const OTHERS: [&str; 24] = [
    "Open Notepad and type hello world.",
    "What is the weather like in London today?",
    "Search the web for cheap flights to Paris.",
    "Play some relaxing music on Spotify.",
    "Send a message to Sarah saying I will be late.",
    "Take a screenshot of the whole screen.",
    "Create a new folder called projects on the desktop.",
    "Set a reminder for tomorrow morning at nine.",
    "Open settings and turn on dark mode.",
    "Hey, can you give me a hand with this?",
    "Space is the final frontier.",
    "The command line is faster than the mouse.",
    "Hey Siri, what time is it?",
    "Say hey to the space station crew.",
    "We need more space on the hard drive.",
    "Hey there, how are you doing today?",
    "Spacing between the lines is too small.",
    "The commander gave a short speech.",
    "Hey, stay calm and carry on.",
    "This place has plenty of space for everyone.",
    "Okay Google, turn off the lights.",
    "Hello, is anyone there?",
    "Paste the space command into the terminal.",
    "Heavy rain is expected this afternoon.",
];

/// The phrase said by each voice, with a sentence after it, is heard; 10+ minutes of other speech and noise is not.
/// Prints the numbers for docs/BENCHMARK.md "Wake word".
#[test]
fn the_wake_word_is_heard_and_other_speech_is_not() {
    if !beside_dlls("the_wake_word_is_heard_and_other_speech_is_not") {
        return;
    }
    let Some(d) = kws() else { return };
    let phrases = ["Hey Space Command".to_string(), "Hey Space".to_string()];
    let mut spot = sc_voice::wake::Spotter::open(&d, &phrases).unwrap();
    let mut seed = 7;
    let (mut heard, mut tried, mut missed) = (0, 0, vec![]);
    // Seconds of sound fed, and time spent spotting.
    let mut st = (0.0f64, std::time::Duration::ZERO);
    fn feed(spot: &mut sc_voice::wake::Spotter, s: &[f32], st: &mut (f64, std::time::Duration)) -> Vec<String> {
        let t0 = std::time::Instant::now();
        let hits: Vec<String> = s.chunks(320).filter_map(|b| spot.feed(b).map(|h| h.0)).collect();
        st.1 += t0.elapsed();
        st.0 += s.len() as f64 / 16000.0;
        hits
    }
    let mut vs = voices();
    assert!(vs.len() >= 2, "too few voices to test with");
    for (name, v) in vs.iter_mut() {
        for p in &phrases {
            spot.reset();
            let mut s = noise(0.5, 0.003, &mut seed);
            s.extend(say(v.as_mut(), &format!("{p}.")));
            s.extend(noise(0.3, 0.003, &mut seed));
            s.extend(say(v.as_mut(), "Open the downloads folder."));
            s.extend(noise(0.5, 0.003, &mut seed));
            tried += 1;
            if feed(&mut spot, &s, &mut st).is_empty() {
                missed.push(format!("{name}: {p}"));
            } else {
                heard += 1;
            }
        }
    }
    // Non-matching speech and noise, until it lasts 10 minutes.
    spot.reset();
    let (mut other, mut alarms, mut said);
    (alarms, said) = (vec![], 0);
    let start = st.0;
    'out: loop {
        for (name, v) in vs.iter_mut() {
            for t in OTHERS {
                let mut s = say(v.as_mut(), t);
                s.extend(noise(0.4, if said % 5 == 0 { 0.05 } else { 0.003 }, &mut seed));
                said += 1;
                for h in feed(&mut spot, &s, &mut st) {
                    alarms.push(format!("{name}: \"{t}\" -> {h}"));
                }
                other = st.0 - start;
                if other >= 600.0 {
                    break 'out;
                }
            }
        }
    }
    let cpu = st.1.as_secs_f64() / st.0 * 100.0;
    println!(
        "WAKE: voices {}, heard {heard}/{tried}, missed {missed:?}; other speech and noise {:.0} s ({said} sentences): {} false alarms {alarms:?}; decode {cpu:.1}% of one core",
        vs.len(),
        other,
        alarms.len()
    );
    assert!(heard * 10 >= tried * 9, "heard only {heard}/{tried}: {missed:?}");
    assert!(alarms.len() <= 1, "false alarms in 10 minutes: {alarms:?}");
}

/// "Hey Space Command open Paint" in one breath: the turn hears "open paint" from the wake word's own microphone
/// stream; nothing after the phrase is lost while the turn starts.
#[test]
fn words_right_after_the_phrase_reach_the_turn() {
    if !beside_dlls("words_right_after_the_phrase_reach_the_turn") {
        return;
    }
    let Some(d) = kws() else { return };
    let m = PathBuf::from(std::env::var("SC_VOICE_MODELS").unwrap_or("D:/build/models/voice".into())).join("moonshine-tiny-int8");
    if !m.exists() {
        return eprintln!("skipped: no Moonshine at {}", m.display());
    }
    let mut seed = 3;
    for (name, mut v) in voices() {
        let mut s = noise(0.5, 0.003, &mut seed);
        s.extend(say(v.as_mut(), "Hey Space Command open Paint."));
        s.extend(noise(1.0, 0.003, &mut seed));
        let spot = sc_voice::wake::Spotter::open(&d, &["Hey Space Command".to_string()]).unwrap();
        // Paced like a microphone: the turn claims the sound while it still comes in.
        let (tx, rx) = std::sync::mpsc::channel();
        let _w = sc_voice::wake::Waiting::start(
            Box::new(sc_voice::Samples::new(s, true)),
            None,
            spot,
            || false,
            move |p| {
                let _ = tx.send(p);
            },
            |_| {},
        );
        rx.recv_timeout(std::time::Duration::from_secs(20)).expect("phrase not heard");
        let mut tap = sc_voice::wake::claim().expect("no sound handed to the turn");
        let mut hear = sc_voice::hear::open("moonshine-tiny-int8", &m, "en").unwrap();
        let mut heard = |src: &mut dyn sc_voice::Source| {
            let h = sc_voice::listen(src, hear.as_mut(), None, &std::sync::atomic::AtomicBool::new(false), &mut |_| {});
            let t = h.unwrap().map(|h| h.text).unwrap_or_default().to_lowercase();
            t.split(|c: char| !c.is_alphabetic()).filter(|w| !w.is_empty()).collect::<Vec<_>>().join(" ")
        };
        let t = heard(&mut tap);
        eprintln!("WAKE turn {name}: \"{t}\"");
        // The first word whole and nothing of the phrase before it. The last word wobbles with the hearing model on
        // Kokoro's random speech ("paint", "pain", "page"), so only its start is checked.
        assert!(t.starts_with("open pa"), "{name}: the turn heard \"{t}\"");
    }
}

/// r25f review #2: a microphone that fails while the wake word waits is said, not lost silently.
#[test]
fn a_microphone_that_fails_while_waiting_is_said() {
    if !beside_dlls("a_microphone_that_fails_while_waiting_is_said") {
        return;
    }
    let Some(d) = kws() else { return };
    struct Unplugged(usize);
    impl sc_voice::Source for Unplugged {
        fn next(&mut self) -> Result<Option<Vec<f32>>, String> {
            self.0 += 1;
            if self.0 > 10 { Err("The microphone was unplugged.".into()) } else { Ok(Some(vec![0.0; 320])) }
        }
    }
    let spot = sc_voice::wake::Spotter::open(&d, &["Hey Space Command".to_string()]).unwrap();
    let (tx, rx) = std::sync::mpsc::channel();
    let _w = sc_voice::wake::Waiting::start(
        Box::new(Unplugged(0)),
        None,
        spot,
        || false,
        |_| {},
        move |e| {
            let _ = tx.send(e);
        },
    );
    let e = rx.recv_timeout(std::time::Duration::from_secs(5)).expect("the failure was not said");
    assert!(e.contains("unplugged"), "{e}");
}
