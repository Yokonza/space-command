//! Which voice model a folder holds, judged only by file names. The app's folder scan and the voice
//! code both use `detect`, so what the picker offers is what the voice code can open.
use std::path::{Path, PathBuf};

/// A model family sherpa-onnx (or whisper.cpp) runs. `Model::files` holds its key files in the order
/// noted here; a missing piece leaves `files` short and says so in `why`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Family {
    /// encoder, decoder, tokens
    Whisper,
    /// ggml-*.bin, whisper-server.exe
    WhisperGgml,
    /// preprocess, encode, uncached_decode, cached_decode, tokens; or encoder, merged decoder, tokens
    Moonshine,
    /// Parakeet, offline Zipformer: encoder, decoder, joiner, tokens
    Transducer,
    /// Streaming Zipformer: encoder, decoder, joiner, tokens
    StreamingTransducer,
    /// model, tokens
    SenseVoice,
    /// model, tokens
    Paraformer,
    /// encoder, decoder, tokens
    StreamingParaformer,
    /// Piper too: model, tokens
    Vits,
    /// model, voices, tokens
    Kokoro,
    /// acoustic model, vocoder, tokens
    Matcha,
    /// model, voices, tokens
    Kitten,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Model {
    /// "hear" or "speak".
    pub kind: &'static str,
    pub family: Family,
    pub files: Vec<PathBuf>,
    /// One plain sentence when it cannot run.
    pub why: Option<String>,
}

/// The model in `dir`, or in one of its subfolders (archives unpack into one). None: no model here.
pub fn detect(dir: &Path) -> Option<Model> {
    one(dir).or_else(|| {
        let mut subs: Vec<PathBuf> = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect();
        subs.sort();
        subs.iter().find_map(|d| one(d))
    })
}

struct Files {
    dir: PathBuf,
    names: Vec<String>,
    /// Folder, parent folder and file names, lower case: where "streaming" or "kitten" shows.
    words: String,
}

impl Files {
    /// The file whose lower-case name passes `f`, preferring int8. Never Silero VAD, which the app keeps beside hearing models.
    fn pick(&self, f: impl Fn(&str) -> bool) -> Option<PathBuf> {
        let mut hits: Vec<&String> = self.names.iter().filter(|n| !n.starts_with("silero") && f(n)).collect();
        hits.sort_by_key(|n| (!n.contains("int8"), n.len()));
        hits.first().map(|n| self.dir.join(n))
    }
    fn model(&self, start: &str) -> Option<PathBuf> {
        self.pick(|n| n.starts_with(start) && (n.ends_with(".onnx") || n.ends_with(".ort")))
    }
    fn has(&self, word: &str) -> bool {
        self.words.contains(word)
    }
}

fn one(dir: &Path) -> Option<Model> {
    let rd = std::fs::read_dir(dir).ok()?;
    let names: Vec<String> = rd.flatten().map(|e| e.file_name().to_string_lossy().to_lowercase()).collect();
    let name = |p: Option<&Path>| p.and_then(|p| p.file_name()).map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
    let words = format!("{} {} {}", name(dir.parent()), name(Some(dir)), names.join(" "));
    let f = Files { dir: dir.to_path_buf(), names, words };
    let tokens = f.pick(|n| n.ends_with("tokens.txt"));
    let onnx = f.pick(|n| n.ends_with(".onnx"));
    let (kind, family, want): (&str, Family, Vec<(Option<PathBuf>, &str)>) = if let Some(g) =
        f.pick(|n| n.starts_with("ggml-") && n.ends_with(".bin"))
    {
        ("hear", Family::WhisperGgml, vec![(Some(g), ""), (whisper_server(dir), "whisper.cpp (whisper-server.exe)")])
    } else if f.model("preprocess").is_some() {
        let m = |s| f.model(s);
        (
            "hear",
            Family::Moonshine,
            vec![
                (m("preprocess"), ""),
                (m("encode"), "the encoder"),
                (m("uncached_decode"), "uncached_decode"),
                (m("cached_decode"), "cached_decode"),
                (tokens, "tokens.txt"),
            ],
        )
    } else if let Some(merged) = f.pick(|n| n.contains("decoder_model_merged")) {
        ("hear", Family::Moonshine, vec![(f.model("encoder"), "the encoder"), (Some(merged), ""), (tokens, "tokens.txt")])
    } else if f.has("voices.bin") {
        let fam = if f.has("kitten") { Family::Kitten } else { Family::Kokoro };
        ("speak", fam, vec![(onnx, "the .onnx model"), (f.pick(|n| n == "voices.bin"), ""), (tokens, "tokens.txt")])
    } else if f.has("paraformer") {
        match f.model("encoder") {
            Some(e) => (
                "hear",
                Family::StreamingParaformer,
                vec![(Some(e), ""), (f.model("decoder"), "the decoder"), (tokens, "tokens.txt")],
            ),
            None => ("hear", Family::Paraformer, vec![(f.model("model"), "model.onnx"), (tokens, "tokens.txt")]),
        }
    } else if f.model("joiner").is_some() || (f.model("encoder").is_some() && f.model("decoder").is_some()) {
        let fam = if f.has("streaming") || f.has("chunk") { Family::StreamingTransducer } else { Family::Transducer };
        (
            "hear",
            fam,
            vec![
                (f.model("encoder"), "the encoder"),
                (f.model("decoder"), "the decoder"),
                (f.model("joiner"), "the joiner"),
                (tokens, "tokens.txt"),
            ],
        )
    } else if f.has("-encoder") && f.pick(|n| n.contains("-decoder")).is_some() {
        let p = |s: &'static str| f.pick(move |n| n.contains(s) && n.ends_with(".onnx"));
        ("hear", Family::Whisper, vec![(p("-encoder"), "the encoder"), (p("-decoder"), "the decoder"), (tokens, "tokens.txt")])
    } else if f.has("sense") && onnx.is_some() {
        ("hear", Family::SenseVoice, vec![(f.model("model"), "model.onnx"), (tokens, "tokens.txt")])
    } else if f.has("matcha") || f.model("model-steps").is_some() {
        let voc = f.pick(|n| (n.starts_with("vocos") || n.starts_with("hifigan")) && n.ends_with(".onnx"));
        let acoustic = f.pick(|n| n.ends_with(".onnx") && !n.starts_with("vocos") && !n.starts_with("hifigan"));
        (
            "speak",
            Family::Matcha,
            vec![(acoustic, "the acoustic model"), (voc, "a vocoder (vocos or hifigan .onnx)"), (tokens, "tokens.txt")],
        )
    } else if onnx.is_some()
        && (f.has("espeak-ng-data") || f.has("lexicon") || f.has("vits") || f.has("piper") || f.has(".onnx.json"))
    {
        ("speak", Family::Vits, vec![(onnx, ""), (tokens, "tokens.txt")])
    } else {
        return None;
    };
    let missing: Vec<&str> = want.iter().filter(|(p, _)| p.is_none()).map(|(_, w)| *w).collect();
    let files: Vec<PathBuf> = want.into_iter().filter_map(|(p, _)| p).collect();
    let why = if missing == ["tokens.txt"] && f.has(".onnx.json") {
        Some("This is the voice as Piper ships it. Get the sherpa-onnx version, which has tokens.txt in its folder.".into())
    } else if !missing.is_empty() {
        Some(format!("This model is missing {}.", missing.join(" and ")))
    } else if kind == "speak" && !f.has("lexicon") && crate::speak::lexicon_source(dir).is_none() {
        Some("This voice needs a word list. Get Kokoro or a Piper voice under Voice first, then choose this folder again.".into())
    } else {
        None
    };
    Some(Model { kind, family, files, why })
}

/// whisper.cpp's server: in the folder, its Release folder, or a sibling folder (the app's own Whisper download).
pub fn whisper_server(dir: &Path) -> Option<PathBuf> {
    let near = |d: &Path| [d.join("whisper-server.exe"), d.join("Release").join("whisper-server.exe")];
    let sibs = dir.parent().and_then(|p| std::fs::read_dir(p).ok()).into_iter().flatten().flatten().map(|e| e.path());
    std::iter::once(dir.to_path_buf()).chain(sibs).flat_map(|d| near(&d)).find(|p| p.exists())
}
