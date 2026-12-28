//! Test program for sc-voice. Feeds sound files, our own synthetic speech or the microphone through
//! the same `Source` path the app uses.
//!
//!   sc-voice-cli devices
//!   sc-voice-cli make <out dir> <kokoro dir>          30 test sentences, Windows voices + Kokoro
//!   sc-voice-cli bench <sentences dir> <id> <model dir> [--realtime]
//!   sc-voice-cli bench-cloud <sentences dir> <openai-voice|groq-whisper|deepgram>   key from Credential Manager
//!   sc-voice-cli wav <id> <model dir> <file.wav> [--vad <silero_vad.onnx>]
//!   sc-voice-cli mic <id> <model dir> <seconds>           push-to-talk for that many seconds
//!   sc-voice-cli hands-free <id> <model dir> <silero_vad.onnx>
//!   sc-voice-cli say <windows|kokoro dir|piper dir> <text>      plays it quietly, measures first sound and stop
//!   sc-voice-cli tts <windows|kokoro dir|piper dir> <out.wav> <text>
//!   sc-voice-cli wake <models dir> <seconds>             waits for "Hey Space Command" on the microphone
use sc_voice::audio::{RATE, Samples, read_wav, wav_bytes};
use sc_voice::speak::{Sherpa, Speak, Speaker};
use sc_voice::{Mic, Vad, hear, listen};
use std::path::{Path, PathBuf};
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

const SENTENCES: [&str; 30] = [
    "Open Notepad and type hello world.",
    "Close this window.",
    "What is the weather like in London today?",
    "Search the web for cheap flights to Paris.",
    "Play some relaxing music on Spotify.",
    "Turn the volume down a little.",
    "Send a message to Sarah saying I will be late.",
    "Take a screenshot of the whole screen.",
    "Open the downloads folder.",
    "Create a new folder called projects on the desktop.",
    "Find the file named budget report.",
    "Switch to the browser window.",
    "Scroll down to the bottom of the page.",
    "Click the blue button that says continue.",
    "Read me the first paragraph of this article.",
    "Set a reminder for tomorrow morning at nine.",
    "Copy this text and paste it into a new email.",
    "Make the font bigger in this document.",
    "Minimize all windows and show the desktop.",
    "Open settings and turn on dark mode.",
    "How much free space is left on my drive?",
    "Translate this sentence into Spanish.",
    "Start a timer for ten minutes.",
    "Rename this file to final version.",
    "Open a new tab and go to the news website.",
    "Summarize the email from my manager.",
    "Pause the video and mute the sound.",
    "Show me the photos I took last week.",
    "Stop what you are doing right now.",
    "Thank you, that is all for today.",
];

fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let arg = |i: usize| a.get(i).map(String::as_str).unwrap_or("");
    let r = match arg(0) {
        "devices" => devices(),
        "make" => make(Path::new(arg(1)), Path::new(arg(2))),
        "bench" => bench(Path::new(arg(1)), arg(2), Path::new(arg(3)), a.iter().any(|x| x == "--realtime")),
        "bench-cloud" => bench_cloud(Path::new(arg(1)), arg(2)),
        "wav" => wav(
            arg(1),
            Path::new(arg(2)),
            Path::new(arg(3)),
            a.iter().position(|x| x == "--vad").map(|i| PathBuf::from(arg(i + 1))),
        ),
        "mic" => mic(arg(1), Path::new(arg(2)), arg(3).parse().unwrap_or(4.0)),
        "hands-free" => hands_free(arg(1), Path::new(arg(2)), Path::new(arg(3))),
        "say" => say(arg(1), &a[2.min(a.len())..].join(" ")),
        "wake" => wake(Path::new(arg(1)), arg(2).parse().unwrap_or(60.0)),
        "tts" => tts(arg(1), Path::new(arg(2)), &a[3.min(a.len())..].join(" ")),
        _ => Err("usage: see the top of sc-voice-cli.rs".into()),
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
    // Every engine and child process is dropped by now; end at once, leaving nothing behind.
    std::process::exit(0);
}

fn devices() -> Result<(), String> {
    println!("Microphones: {:?}", sc_voice::audio::mics());
    #[cfg(windows)]
    println!("Windows voices: {:?}", sc_voice::speak::Windows::voices());
    Ok(())
}

/// Speech from a voice, at 16 kHz.
fn synth(v: &mut dyn Speak, text: &str) -> Result<Vec<f32>, String> {
    let mut out = Vec::new();
    v.speak(text, &mut |s, rate| {
        out.extend(sc_voice::audio::resample(s, rate, RATE));
        true
    })?;
    Ok(out)
}

fn make(out: &Path, kokoro: &Path) -> Result<(), String> {
    std::fs::create_dir_all(out).map_err(|e| e.to_string())?;
    let mut voices: Vec<(String, Box<dyn Speak>)> = Vec::new();
    #[cfg(windows)]
    for n in sc_voice::speak::Windows::voices() {
        let short = n.split_whitespace().nth(1).unwrap_or("win").to_string();
        voices.push((format!("windows-{short}"), Box::new(sc_voice::speak::Windows::open(Some(&n), 1.0)?)));
    }
    for sid in 0..3 {
        voices.push((format!("kokoro-{sid}"), Box::new(Sherpa::open(kokoro, sid, 1.0)?)));
    }
    let mut list = String::new();
    for (i, s) in SENTENCES.iter().enumerate() {
        let n = voices.len();
        let (name, v) = &mut voices[i % n];
        let samples = synth(v.as_mut(), s)?;
        let file = format!("{i:02}-{name}.wav");
        std::fs::write(out.join(&file), wav_bytes(&samples, RATE)).map_err(|e| e.to_string())?;
        list += &format!("{file}\t{s}\n");
        println!("{file}\t{:.1} s\t{s}", samples.len() as f32 / RATE as f32);
    }
    std::fs::write(out.join("sentences.tsv"), list).map_err(|e| e.to_string())
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .replace(['-', '\''], " ")
        .split_whitespace()
        .map(|w| w.chars().filter(|c| c.is_alphanumeric()).collect::<String>())
        .filter(|w| !w.is_empty())
        .collect()
}

/// Word errors (substitutions + deletions + insertions) and reference length.
fn errors(reference: &str, heard: &str) -> (usize, usize) {
    let (r, h) = (words(reference), words(heard));
    let mut d: Vec<usize> = (0..=h.len()).collect();
    for (i, rw) in r.iter().enumerate() {
        let mut prev = d[0];
        d[0] = i + 1;
        for (j, hw) in h.iter().enumerate() {
            let cur = d[j + 1];
            d[j + 1] = (prev + usize::from(rw != hw)).min(d[j] + 1).min(cur + 1);
            prev = cur;
        }
    }
    (d[h.len()], r.len())
}

fn sentences(dir: &Path) -> Result<Vec<(PathBuf, String)>, String> {
    let t = std::fs::read_to_string(dir.join("sentences.tsv")).map_err(|e| format!("Run `make` first: {e}"))?;
    Ok(t.lines().filter_map(|l| l.split_once('\t')).map(|(f, s)| (dir.join(f), s.to_string())).collect())
}

fn folder_mb(p: &Path) -> f64 {
    fn size(p: &Path) -> u64 {
        if p.is_dir() {
            std::fs::read_dir(p).map(|r| r.filter_map(|e| e.ok()).map(|e| size(&e.path())).sum()).unwrap_or(0)
        } else {
            p.metadata().map(|m| m.len()).unwrap_or(0)
        }
    }
    size(p) as f64 / 1e6
}

fn run_bench(dir: &Path, h: &mut dyn sc_voice::Hear, realtime: bool, label: &str, load: Duration, mb: f64) -> Result<(), String> {
    let mut delays = Vec::new();
    let (mut errs, mut total) = (0, 0);
    let mut worst = (0, String::new());
    for (file, reference) in sentences(dir)? {
        // 0.3 s lead-in, as in real use (the gap after the talk key, or the hands-free pre-roll).
        let mut sound = vec![0.0; RATE as usize * 3 / 10];
        sound.extend(read_wav(&file)?);
        let mut src = Samples::new(sound, realtime);
        let heard = listen(&mut src, h, None, &AtomicBool::new(false), &mut |_| {})?.ok_or("No sound.")?;
        let (e, n) = errors(&reference, &heard.text);
        eprintln!("clip\t{}\t{:.0}\t{}", file.display(), heard.delay.as_secs_f64() * 1000.0, heard.text);
        errs += e;
        total += n;
        if e > worst.0 {
            worst = (e, format!("{reference} -> {}", heard.text));
        }
        delays.push(heard.delay.as_secs_f64() * 1000.0);
    }
    delays.sort_by(f64::total_cmp);
    let med = delays[delays.len() / 2];
    let p90 = delays[delays.len() * 9 / 10];
    println!(
        "| {label} | {:.1}% | {med:.0} | {p90:.0} | {:.1} | {mb:.0} |",
        100.0 * errs as f64 / total as f64,
        load.as_secs_f64()
    );
    if worst.0 > 0 {
        eprintln!("  worst: {}", worst.1);
    }
    Ok(())
}

fn bench(dir: &Path, id: &str, model: &Path, realtime: bool) -> Result<(), String> {
    let t = Instant::now();
    let mut h = hear::open(id, model, "en")?;
    let load = t.elapsed();
    let mb = if id.starts_with("whisper") {
        let size = id.trim_start_matches("whisper-");
        folder_mb(&model.join(format!("ggml-{size}.bin")))
    } else {
        folder_mb(model)
    };
    run_bench(dir, h.as_mut(), realtime, id, load, mb)
}

fn bench_cloud(dir: &Path, service: &str) -> Result<(), String> {
    let key = key(service).ok_or_else(|| format!("No key for {service} in Credential Manager; skipped."))?;
    let mut h = hear::Cloud::new(service, &key, "en")?;
    run_bench(dir, &mut h, false, service, Duration::ZERO, 0.0)
}

/// The person's key, read the same way the app stores it.
fn key(id: &str) -> Option<String> {
    #[cfg(windows)]
    {
        use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CREDENTIALW, CredFree, CredReadW};
        let name = windows::core::HSTRING::from(format!("SpaceCommand/{id}"));
        let mut cred: *mut CREDENTIALW = std::ptr::null_mut();
        // SAFETY: CredReadW fills `cred` on success; we copy the blob and free it once.
        unsafe {
            CredReadW(&name, CRED_TYPE_GENERIC, None, &mut cred).ok()?;
            let c = &*cred;
            let k = String::from_utf8(std::slice::from_raw_parts(c.CredentialBlob, c.CredentialBlobSize as usize).to_vec()).ok();
            CredFree(cred as *const _);
            k.filter(|k| !k.is_empty())
        }
    }
    #[cfg(not(windows))]
    None
}

fn print_event(e: sc_voice::Event) {
    if let sc_voice::Event::Heard { text, done } = e {
        println!("{} {text}", if done { "heard:" } else { "  ..." });
    }
}

fn wav(id: &str, model: &Path, file: &Path, vad: Option<PathBuf>) -> Result<(), String> {
    let mut h = hear::open(id, model, "en")?;
    let mut v = vad.map(|p| Vad::open(&p, 0.35)).transpose()?;
    // Hands-free needs silence after the words to notice the end.
    let mut s = read_wav(file)?;
    s.extend(vec![0.0; RATE as usize]);
    let mut src = Samples::new(s, true);
    let r = listen(&mut src, h.as_mut(), v.as_mut(), &AtomicBool::new(false), &mut print_event)?;
    println!("delay after end of speech: {:?}", r.map(|r| r.delay));
    Ok(())
}

fn mic(id: &str, model: &Path, secs: f32) -> Result<(), String> {
    let mut h = hear::open(id, model, "en")?;
    println!("Talk now for {secs} s.");
    let mut m = Mic::open(None)?;
    let close = m.closer();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_secs_f32(secs));
        close.store(true, std::sync::atomic::Ordering::Relaxed); // key up
    });
    let r = listen(&mut m, h.as_mut(), None, &AtomicBool::new(false), &mut print_event)?;
    println!("delay after key up: {:?}", r.map(|r| r.delay));
    Ok(())
}

fn hands_free(id: &str, model: &Path, vad: &Path) -> Result<(), String> {
    let mut h = hear::open(id, model, "en")?;
    let mut v = Vad::open(vad, 0.35)?;
    println!("Say something; it ends at your pause.");
    let mut m = Mic::open(None)?;
    let r = listen(&mut m, h.as_mut(), Some(&mut v), &AtomicBool::new(false), &mut print_event)?;
    println!("delay after the pause: {:?}", r.map(|r| r.delay));
    Ok(())
}

fn voice(engine: &str) -> Result<Box<dyn Speak>, String> {
    let t = Instant::now();
    let v: Box<dyn Speak> = match engine {
        #[cfg(windows)]
        "windows" => Box::new(sc_voice::speak::Windows::open(None, 1.0)?),
        dir => Box::new(Sherpa::open(Path::new(dir), 0, 1.0)?),
    };
    println!("voice loaded in {:?}", t.elapsed());
    Ok(v)
}

fn tts(engine: &str, out: &Path, text: &str) -> Result<(), String> {
    let mut v = voice(engine)?;
    let mut s = Vec::new();
    for _ in 0..3 {
        let t = Instant::now();
        s = synth(v.as_mut(), text)?;
        println!("{:.1} s of speech made in {:?}", s.len() as f32 / RATE as f32, t.elapsed());
    }
    std::fs::write(out, wav_bytes(&s, RATE)).map_err(|e| e.to_string())
}

fn say(engine: &str, text: &str) -> Result<(), String> {
    let v = voice(engine)?;
    let levels = std::sync::Arc::new(std::sync::Mutex::new(Vec::new()));
    let l2 = levels.clone();
    let sp = Speaker::new(v, move |x| l2.lock().unwrap().push(x))?;
    sp.set_volume(0.1); // quiet: this PC is shared
    let t = Instant::now();
    sp.say(text);
    sp.end();
    while !sp.busy() && t.elapsed() < Duration::from_secs(10) {
        std::thread::sleep(Duration::from_millis(1));
    }
    while sp.first_sound().is_none() && t.elapsed() < Duration::from_secs(30) {
        std::thread::sleep(Duration::from_millis(1));
    }
    // Measured where the speakers take the first loud sample, not at the lagging loudness meter.
    println!("first sound after {:?}", sp.first_sound().map(|f| f - t));
    std::thread::sleep(Duration::from_millis(1500));
    let t = Instant::now();
    sp.stop();
    println!("stopped in {:?}", t.elapsed());
    let l = levels.lock().unwrap();
    println!("{} loudness values, peak {:.2}", l.len(), l.iter().cloned().fold(0.0, f32::max));
    Ok(())
}

/// The wake word on the microphone for `secs`: prints each phrase heard (measure CPU from outside meanwhile).
fn wake(models: &Path, secs: f64) -> Result<(), String> {
    use sc_voice::wake::{Spotter, Waiting, model_dir};
    let dir = model_dir(models).ok_or("No wake word model there.")?;
    let spot = Spotter::open(&dir, &["Hey Space Command".into(), "Hey Space".into()])?;
    let m = Mic::open(None)?;
    let c = m.closer();
    let _w = Waiting::start(Box::new(m), Some(c), spot, || false, |p| println!("heard: {p}"), |e| eprintln!("lost: {e}"));
    std::thread::sleep(Duration::from_secs_f64(secs));
    println!("waited {secs} s");
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn word_errors() {
        assert_eq!(errors("Open the downloads folder.", "open the downloads folder"), (0, 4));
        assert_eq!(errors("Close this window.", "close the window please"), (2, 3));
        assert_eq!(errors("Thank you, that's all.", "thank you that s all"), (0, 5));
        assert_eq!(errors("a b c", ""), (3, 3));
    }
}
