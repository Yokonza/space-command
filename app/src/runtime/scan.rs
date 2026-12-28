//! Looks through a folder the person chose for models: GGUF files (LM Studio keeps these too), an Ollama models
//! folder, and Whisper, Piper and sherpa-onnx voice models. Only reads: nothing is copied, moved or changed.

use super::gguf;
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Found {
    /// "brain", "hear" or "speak".
    pub kind: String,
    pub name: String,
    pub path: PathBuf,
    /// Bytes, all parts and the vision part counted.
    pub size: u64,
    pub context: Option<u64>,
    pub tools: bool,
    pub mmproj: Option<PathBuf>,
    pub params: Option<f64>,
    /// Where it came from: "GGUF file", "Ollama", "Whisper", "Piper" or "sherpa-onnx".
    pub source: String,
    /// The catalog voice it is, when it is one (`import_models` brings it in). None: it runs from its own folder.
    pub voice: Option<String>,
    /// Why it cannot be used, in one sentence. None: it can.
    pub why: Option<String>,
}

/// Everything usable under `folder`, three folders down (LM Studio keeps publisher\model\file.gguf).
pub fn scan(folder: &Path) -> Result<Vec<Found>, String> {
    if !folder.is_dir() {
        return Err("That folder is not there. Choose another.".into());
    }
    let mut files = vec![];
    walk(folder, 3, &mut files);
    let mut out = ollama(folder);
    let projectors: Vec<&PathBuf> = files.iter().filter(|p| is_gguf(p) && gguf::read(p).is_ok_and(|i| i.mmproj)).collect();
    for p in files.iter().filter(|p| is_gguf(p) && !projectors.contains(p)) {
        out.extend(gguf_model(p, &projectors));
    }
    out.extend(voices(&files));
    Ok(out)
}

fn is_gguf(p: &Path) -> bool {
    p.extension().is_some_and(|e| e.eq_ignore_ascii_case("gguf"))
}

fn walk(dir: &Path, depth: u32, out: &mut Vec<PathBuf>) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for e in rd.flatten().take(5000) {
        let p = e.path();
        if p.is_dir() && depth > 0 {
            walk(&p, depth - 1, out);
        } else if p.is_file() {
            out.push(p);
        }
    }
}

fn size(p: &Path) -> u64 {
    std::fs::metadata(p).map(|m| m.len()).unwrap_or(0)
}

/// One GGUF model: a split model is listed once, by its first part; a vision part in the same folder goes with it.
fn gguf_model(p: &Path, projectors: &[&PathBuf]) -> Option<Found> {
    let stem = p.file_stem()?.to_string_lossy().to_string();
    let mut f = Found { kind: "brain".into(), path: p.into(), source: "GGUF file".into(), ..Default::default() };
    match gguf::read(p) {
        Err(e) => (f.name, f.why) = (stem, Some(e)),
        Ok(i) => {
            // split.no counts from 0 (llama.cpp's gguf-split): only the first part is listed.
            if i.split.is_some_and(|(no, _)| no > 0) {
                return None;
            }
            let base = stem.split("-00001-of-").next().unwrap_or(&stem).to_string();
            f.size = match i.split {
                Some(_) => sibling_parts(p, &base).iter().map(|x| size(x)).sum(),
                None => size(p),
            };
            f.mmproj = projectors.iter().find(|m| m.parent() == p.parent()).map(|m| m.to_path_buf());
            f.size += f.mmproj.as_deref().map_or(0, size);
            (f.name, f.context, f.tools, f.params) = (base, i.context, i.tools, i.params);
            if !i.tools {
                f.why = Some("It cannot use tools, so it cannot act for you. It can only chat.".into());
            }
        }
    }
    Some(f)
}

fn sibling_parts(first: &Path, base: &str) -> Vec<PathBuf> {
    let Some(dir) = first.parent() else { return vec![] };
    let mut v = vec![];
    walk(dir, 0, &mut v);
    v.retain(|x| is_gguf(x) && x.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&format!("{base}-0"))));
    v
}

/// An Ollama models folder (the chosen one, or its `models` folder): each manifest's model and vision blobs.
fn ollama(folder: &Path) -> Vec<Found> {
    let root = [folder.to_path_buf(), folder.join("models")]
        .into_iter()
        .find(|d| d.join("manifests").is_dir() && d.join("blobs").is_dir());
    let Some(root) = root else { return vec![] };
    let mut manifests = vec![];
    walk(&root.join("manifests"), 4, &mut manifests);
    let blob = |digest: &str| root.join("blobs").join(digest.replace(':', "-"));
    manifests
        .iter()
        .filter_map(|m| {
            let v: serde_json::Value = serde_json::from_slice(&std::fs::read(m).ok()?).ok()?;
            let layer = |kind: &str| {
                v["layers"].as_array()?.iter().find(|l| l["mediaType"] == kind).and_then(|l| l["digest"].as_str()).map(blob)
            };
            let model = layer("application/vnd.ollama.image.model")?;
            // ...\manifests\registry.ollama.ai\library\qwen3.5\4b -> qwen3.5:4b
            let tag = m.file_name()?.to_string_lossy().to_string();
            let name = format!("{}:{tag}", m.parent()?.file_name()?.to_string_lossy());
            let mut f = gguf_model(&model, &[])?;
            f.mmproj = layer("application/vnd.ollama.image.projector").filter(|p| p.is_file());
            f.size = size(&model) + f.mmproj.as_deref().map_or(0, size);
            (f.name, f.source) = (name, "Ollama".into());
            if !model.is_file() {
                f.why = Some("Its model file is missing from the Ollama folder.".into());
            }
            Some(f)
        })
        .collect()
}

/// Voice models: Whisper `ggml-*.bin`, Piper `.onnx` with its `.onnx.json`, and sherpa-onnx folders (`tokens.txt`
/// beside `.onnx` files). A voice of the catalog is brought in; any other runs from its folder when
/// `family::detect` says it can.
fn voices(files: &[PathBuf]) -> Vec<Found> {
    let mut out: Vec<Found> = vec![];
    let name = |p: &Path| p.file_stem().map(|s| s.to_string_lossy().to_string()).unwrap_or_default();
    let tokens = |p: &Path| p.file_name().is_some_and(|n| n.to_string_lossy().to_lowercase().ends_with("tokens.txt"));
    for p in files {
        let file = p.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        let dir = p.parent().unwrap_or(p);
        let (kind, source, path) = if file.starts_with("ggml-") && file.ends_with(".bin") {
            ("hear", "Whisper", p.clone())
        } else if file.ends_with(".onnx")
            && p.with_extension("onnx.json").is_file()
            && !files.iter().any(|x| x.parent() == Some(dir) && tokens(x))
        {
            ("speak", "Piper", p.clone())
        } else if tokens(p) && files.iter().any(|x| x.parent() == Some(dir) && x.extension().is_some_and(|e| e == "onnx")) {
            let d = dir.to_string_lossy().to_lowercase();
            let speaks = ["vits", "kokoro", "piper", "tts", "matcha"].iter().any(|w| d.contains(w));
            (if speaks { "speak" } else { "hear" }, "sherpa-onnx", dir.to_path_buf())
        } else {
            continue;
        };
        if out.iter().any(|f| f.path == path) {
            continue;
        }
        let voice = catalog_voice(files, &path);
        let (mut kind, mut why) = (kind, None);
        if voice.is_none() {
            match sc_voice::family::detect(if path.is_dir() { &path } else { dir }) {
                Some(m) if path.is_dir() || m.files.first().is_none_or(|f| same_file(f, &path)) => (kind, why) = (m.kind, m.why),
                // The role holds a folder, and one folder runs one model.
                Some(_) => why = Some("Another model shares its folder. Put this one in a folder of its own.".into()),
                None => why = Some("Space Command does not know this kind of voice model.".into()),
            }
        }
        let size = if path.is_dir() { files.iter().filter(|x| x.starts_with(&path)).map(|x| size(x)).sum() } else { size(&path) };
        let n = if path.is_dir() {
            path.file_name().map(|s| s.to_string_lossy().to_string()).unwrap_or_default()
        } else {
            name(&path)
        };
        out.push(Found { kind: kind.into(), name: n, path, size, source: source.into(), voice, why, ..Default::default() });
    }
    out
}

/// `detect` gives file names in lower case.
fn same_file(a: &Path, b: &Path) -> bool {
    a.to_string_lossy().eq_ignore_ascii_case(&b.to_string_lossy())
}

/// The catalog voice whose files are all here by name and size (the checksum is checked when it is used).
fn catalog_voice(files: &[PathBuf], at: &Path) -> Option<String> {
    let near: Vec<&PathBuf> = files.iter().filter(|x| x.starts_with(at) || x.parent() == at.parent()).collect();
    let here = |want: u64| near.iter().any(|x| size(x) == want);
    let shared = |f: &crate::net::File| crate::net::file_name(&f.url).contains("silero");
    let voices = crate::net::catalog().downloads.iter().filter(|d| d.ollama.is_none() && d.files.iter().any(|f| !shared(f)));
    voices.filter(|d| d.files.iter().filter(|f| !shared(f)).all(|f| here(f.size))).map(|d| d.id.clone()).next()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_qwen_ollama_folder_is_found_with_its_vision_part_and_nothing_is_changed() {
        let dir = Path::new(r"D:\build\models\ollama");
        if !dir.is_dir() {
            return;
        }
        let before: Vec<_> =
            std::fs::read_dir(dir.join("blobs")).unwrap().flatten().map(|e| (e.path(), size(&e.path()))).collect();
        let found = scan(dir).unwrap();
        let q4 = found.iter().find(|f| f.name == "qwen3.5:4b").expect("qwen3.5:4b");
        assert_eq!((q4.kind.as_str(), q4.source.as_str(), q4.why.as_deref()), ("brain", "Ollama", None), "{q4:?}");
        assert!(q4.tools && q4.mmproj.is_some() && q4.context.is_some() && q4.size > 3_000_000_000, "{q4:?}");
        assert!(found.iter().any(|f| f.name == "qwen3.5:9b"));
        let after: Vec<_> =
            std::fs::read_dir(dir.join("blobs")).unwrap().flatten().map(|e| (e.path(), size(&e.path()))).collect();
        assert_eq!(before, after);
    }

    /// The person's own voices run from their folders: each is listed once with what it does, and what cannot run
    /// says why.
    #[test]
    fn own_voices_are_offered_when_they_can_run() {
        let dir = std::env::temp_dir().join(format!("sc-ownvoice-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let put = |folder: &str, files: &[&str]| {
            std::fs::create_dir_all(dir.join(folder)).unwrap();
            files.iter().for_each(|f| std::fs::write(dir.join(folder).join(f), b"x").unwrap());
        };
        put("My Whisper", &["tiny.en-encoder.onnx", "tiny.en-decoder.onnx", "tiny.en-tokens.txt"]);
        put("vits-piper-amy", &["en_US-amy.onnx", "en_US-amy.onnx.json", "tokens.txt", "lexicon.txt"]);
        put("raw", &["en_GB-Alan.onnx", "en_GB-Alan.onnx.json"]);
        put("ggml", &["ggml-tiny.bin", "ggml-Small.bin", "whisper-server.exe"]);
        let found = scan(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        let one = |n: &str| {
            let v: Vec<_> = found.iter().filter(|f| f.name == n).collect();
            assert_eq!(v.len(), 1, "{n}: {found:?}");
            (v[0].kind.clone(), v[0].why.clone())
        };
        assert_eq!(one("My Whisper"), ("hear".into(), None));
        assert_eq!(one("vits-piper-amy"), ("speak".into(), None));
        assert!(one("en_GB-Alan").1.unwrap().contains("sherpa-onnx version"));
        assert_eq!(one("ggml-tiny"), ("hear".into(), None));
        assert!(one("ggml-Small").1.unwrap().contains("a folder of its own"));
        assert_eq!(found.len(), 5, "{found:?}");
    }

    /// r33rc: a model split in two is one model, listed by its first part (split.no 0) with both parts' size.
    #[test]
    fn a_split_model_is_listed_once() {
        let part = |no: u16| {
            let mut b = b"GGUF".to_vec();
            b.extend(3u32.to_le_bytes());
            b.extend(0u64.to_le_bytes());
            b.extend(3u64.to_le_bytes());
            let key = |b: &mut Vec<u8>, k: &str, ty: u32| {
                b.extend((k.len() as u64).to_le_bytes());
                b.extend(k.as_bytes());
                b.extend(ty.to_le_bytes());
            };
            key(&mut b, "split.no", 2);
            b.extend(no.to_le_bytes());
            key(&mut b, "split.count", 2);
            b.extend(2u16.to_le_bytes());
            key(&mut b, "tokenizer.chat_template", 8);
            b.extend(5u64.to_le_bytes());
            b.extend(b"tools");
            b
        };
        let dir = std::env::temp_dir().join(format!("sc-split-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("m-00001-of-00002.gguf"), part(0)).unwrap();
        std::fs::write(dir.join("m-00002-of-00002.gguf"), part(1)).unwrap();
        let found = scan(&dir).unwrap();
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(found.len(), 1, "{found:?}");
        assert_eq!((found[0].name.as_str(), found[0].size), ("m", 2 * part(0).len() as u64), "{found:?}");
        assert!(found[0].path.ends_with("m-00001-of-00002.gguf") && found[0].why.is_none(), "{found:?}");
    }

    #[test]
    fn a_folder_that_is_not_there_says_so_and_voices_are_named() {
        assert!(scan(Path::new(r"Z:\no\such\folder")).is_err());
        let dir = std::env::temp_dir().join(format!("sc-scan-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(dir.join("piper")).unwrap();
        std::fs::write(dir.join("piper").join("en-x.onnx"), b"x").unwrap();
        std::fs::write(dir.join("piper").join("en-x.onnx.json"), b"{}").unwrap();
        std::fs::write(dir.join("ggml-tiny.bin"), b"x").unwrap();
        std::fs::write(dir.join("broken.gguf"), b"not a model").unwrap();
        let found = scan(&dir).unwrap();
        let kinds: Vec<(&str, &str)> = found.iter().map(|f| (f.kind.as_str(), f.source.as_str())).collect();
        assert!(
            kinds.contains(&("speak", "Piper"))
                && kinds.contains(&("hear", "Whisper"))
                && kinds.contains(&("brain", "GGUF file")),
            "{kinds:?}"
        );
        assert!(found.iter().all(|f| f.why.is_some()), "made-up files cannot be used, and each says why: {found:?}");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
