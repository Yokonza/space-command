//! `family::detect` by file names, and (ignored) a real run of every family in $R33L_MODELS.
use sc_voice::family::{Family, detect};
use std::path::PathBuf;

fn folder(name: &str, files: &[&str]) -> PathBuf {
    let d = std::env::temp_dir().join(format!("sc-fam-{}", std::process::id())).join(name);
    let _ = std::fs::remove_dir_all(&d);
    for f in files {
        let p = d.join(f);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        if !f.ends_with('/') {
            std::fs::write(p, "").unwrap();
        }
    }
    d
}

fn family(name: &str, files: &[&str]) -> (Option<Family>, Option<&'static str>, Option<String>) {
    let m = detect(&folder(name, files));
    (m.as_ref().map(|m| m.family), m.as_ref().map(|m| m.kind), m.and_then(|m| m.why))
}

#[test]
fn each_family_is_known_by_its_files() {
    use Family::*;
    let ok = |n: &str, f: &[&str], fam: Family, kind: &str| assert_eq!(family(n, f), (Some(fam), Some(kind), None), "{n}");
    ok("w", &["tiny.en-encoder.int8.onnx", "tiny.en-decoder.int8.onnx", "tiny.en-tokens.txt"], Whisper, "hear");
    ok(
        "m1",
        &["preprocess.onnx", "encode.int8.onnx", "uncached_decode.int8.onnx", "cached_decode.int8.onnx", "tokens.txt"],
        Moonshine,
        "hear",
    );
    ok("m2", &["encoder_model.ort", "decoder_model_merged.ort", "tokens.txt"], Moonshine, "hear");
    ok(
        "parakeet",
        &["encoder.int8.onnx", "decoder.int8.onnx", "joiner.int8.onnx", "tokens.txt", "silero_vad.onnx"],
        Transducer,
        "hear",
    );
    ok(
        "x",
        &["a/encoder-epoch-99-avg-1-chunk-16-left-128.onnx", "a/decoder-epoch-99.onnx", "a/joiner-epoch-99.onnx", "a/tokens.txt"],
        StreamingTransducer,
        "hear",
    );
    ok("sherpa-onnx-sense-voice", &["model.int8.onnx", "tokens.txt"], SenseVoice, "hear");
    ok("paraformer-zh", &["model.int8.onnx", "tokens.txt"], Paraformer, "hear");
    ok("streaming-paraformer", &["encoder.onnx", "decoder.onnx", "tokens.txt"], StreamingParaformer, "hear");
    ok("vits-piper-amy", &["en_US-amy-low.onnx", "tokens.txt", "lexicon.txt", "espeak-ng-data/"], Vits, "speak");
    ok("kokoro", &["model.onnx", "voices.bin", "tokens.txt", "lexicon-gb-en.txt"], Kokoro, "speak");
    ok("kitten-nano", &["model.fp16.onnx", "voices.bin", "tokens.txt", "lexicon.txt"], Kitten, "speak");
    ok("matcha-ljspeech", &["model-steps-3.onnx", "hifigan_v2.onnx", "tokens.txt", "lexicon.txt"], Matcha, "speak");
    // whisper.cpp in a sibling folder, as the app's own Whisper download.
    folder("whisper-cpp", &["Release/whisper-server.exe"]);
    ok("mine", &["ggml-tiny.en.bin"], WhisperGgml, "hear");
}

#[test]
fn nothing_or_a_broken_model_says_so() {
    assert_eq!(family("empty", &["notes.txt", "photo.png"]), (None, None, None));
    let (f, _, why) = family("broken", &["encoder.onnx", "decoder.onnx", "joiner.onnx"]);
    assert_eq!(f, Some(Family::Transducer));
    assert_eq!(why.as_deref(), Some("This model is missing tokens.txt."));
    let (_, _, why) = family("matcha", &["model-steps-3.onnx", "tokens.txt", "lexicon.txt"]);
    assert!(why.unwrap().contains("vocoder"));
    let (_, _, why) = family("solo/kokoro-old", &["model.onnx", "voices.bin", "tokens.txt", "espeak-ng-data/"]);
    assert!(why.unwrap().contains("word list"));
}

/// 16 kHz samples of Windows' voice saying `text`.
fn windows_says(text: &str) -> Vec<f32> {
    use sc_voice::Speak;
    let mut w = sc_voice::speak::Windows::open(None, 1.0).unwrap();
    let mut out = Vec::new();
    w.speak(text, &mut |s, rate| {
        out.extend(sc_voice::audio::resample(s, rate, sc_voice::audio::RATE));
        true
    })
    .unwrap();
    out
}

fn hear(h: &mut dyn sc_voice::Hear, wav: &[f32]) -> String {
    h.start();
    for c in wav.chunks(1600) {
        h.feed(c);
    }
    h.finish().unwrap_or_else(|e| format!("error: {e}"))
}

/// cargo test -p sc-voice --test families -- --ignored --nocapture, with R33L_MODELS set.
#[test]
#[ignore]
fn every_family_runs_for_real() {
    use std::time::Instant;
    let root = PathBuf::from(std::env::var("R33L_MODELS").expect("R33L_MODELS"));
    if !beside_dlls() {
        return;
    }
    let said = windows_says("Open the downloads folder.");
    let mut dirs: Vec<PathBuf> = std::fs::read_dir(&root).unwrap().flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
    dirs.sort();
    let mut judge: Option<Box<dyn sc_voice::Hear>> = None;
    let mut voices = Vec::new();
    for d in &dirs {
        let name = d.file_name().unwrap().to_string_lossy();
        let Some(m) = detect(d) else { continue };
        let t = Instant::now();
        if m.kind == "speak" {
            voices.push(d.clone());
            continue;
        }
        match sc_voice::hear::open_dir(d, "en") {
            Ok(mut h) => {
                let ms = t.elapsed().as_millis();
                println!("{name} | {:?} | ok {ms} ms | {}", m.family, hear(h.as_mut(), &said));
                if m.family == Family::Whisper {
                    judge = Some(h);
                }
            }
            Err(e) => println!("{name} | {:?} | {e}", m.family),
        }
    }
    for d in voices {
        let name = d.file_name().unwrap().to_string_lossy();
        let fam = detect(&d).unwrap().family;
        let t = Instant::now();
        match sc_voice::speak::open_dir(&d, 1.0) {
            Ok(mut v) => {
                let ms = t.elapsed().as_millis();
                let mut wav = Vec::new();
                let r = v.speak("Open the downloads folder.", &mut |s, rate| {
                    wav.extend(sc_voice::audio::resample(s, rate, sc_voice::audio::RATE));
                    true
                });
                let back = judge.as_mut().map(|j| hear(j.as_mut(), &wav)).unwrap_or_default();
                println!(
                    "{name} | {fam:?} | ok {ms} ms | {:.1} s of speech {r:?}, heard back: {back}",
                    wav.len() as f32 / 16000.0
                );
            }
            Err(e) => println!("{name} | {fam:?} | {e}"),
        }
    }
}

/// System32's old onnxruntime.dll would load first, so this test runs again from a copy beside our DLLs.
/// True = run here.
fn beside_dlls() -> bool {
    if std::env::var_os("SC_VOICE_BESIDE_DLLS").is_some() {
        return true;
    }
    let dir = PathBuf::from(env!("CARGO_BIN_EXE_sc-voice-cli")).parent().unwrap().to_path_buf();
    let copy = dir.join("voice-families.exe");
    std::fs::copy(std::env::current_exe().unwrap(), &copy).unwrap();
    let st = std::process::Command::new(&copy)
        .args(["every_family_runs_for_real", "--exact", "--ignored", "--nocapture"])
        .env("SC_VOICE_BESIDE_DLLS", "1")
        .status()
        .unwrap();
    let _ = std::fs::remove_file(&copy);
    assert!(st.success());
    false
}
