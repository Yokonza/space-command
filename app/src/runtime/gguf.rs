//! Reads a GGUF file's own header.
//! Spec: https://github.com/ggml-org/ggml/blob/master/docs/gguf.md (versions 2 and 3, little endian).
//! Only the key-value section is read; tensors are never touched.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, BufReader, Read};
use std::path::Path;

const MAX_STR: u64 = 1 << 20;
const MAX_TEMPLATE: u64 = 64 << 20;
const MAX_COUNT: u64 = 1 << 26;

#[derive(Debug, Clone, Default, PartialEq)]
pub struct Info {
    pub arch: String,
    pub name: Option<String>,
    pub context: Option<u64>,
    pub tools: bool,
    pub thinks: bool,
    pub mmproj: bool,
    pub split: Option<(u16, u16)>,
    pub params: Option<f64>,
}

/// Reads the header of a GGUF file. Err: one plain English sentence (not GGUF, damaged, unreadable).
pub fn read(path: &Path) -> Result<Info, String> {
    let file = File::open(path).map_err(|e| format!("Could not open the model file: {e}."))?;
    parse(&mut BufReader::new(file)).map_err(|e| match e.kind() {
        io::ErrorKind::UnexpectedEof => "The model file ends too early, so it is damaged.".into(),
        io::ErrorKind::InvalidData => e.to_string(),
        _ => format!("Could not read the model file: {e}."),
    })
}

enum Val {
    Int(u64),
    Str(String),
    Other,
}

fn bad(msg: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, msg)
}

fn u32le(r: &mut impl Read) -> io::Result<u32> {
    let mut b = [0u8; 4];
    r.read_exact(&mut b)?;
    Ok(u32::from_le_bytes(b))
}

fn u64le(r: &mut impl Read) -> io::Result<u64> {
    let mut b = [0u8; 8];
    r.read_exact(&mut b)?;
    Ok(u64::from_le_bytes(b))
}

fn skip(r: &mut impl Read, n: u64) -> io::Result<()> {
    if io::copy(&mut r.by_ref().take(n), &mut io::sink())? != n {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(())
}

fn string(r: &mut impl Read, cap: u64) -> io::Result<String> {
    let n = u64le(r)?;
    if n > cap {
        return Err(bad("A text value in the model file is too long, so it is damaged."));
    }
    let mut buf = Vec::new();
    r.by_ref().take(n).read_to_end(&mut buf)?;
    if buf.len() as u64 != n {
        return Err(io::ErrorKind::UnexpectedEof.into());
    }
    Ok(String::from_utf8_lossy(&buf).into_owned())
}

/// Byte size of a fixed-size value type.
fn size(ty: u32) -> Option<usize> {
    match ty {
        0 | 1 | 7 => Some(1),
        2 | 3 => Some(2),
        4..=6 => Some(4),
        10..=12 => Some(8),
        _ => None,
    }
}

/// Reads one value. Strings are kept only when `cap > 0`; arrays are always skipped.
fn value(r: &mut impl Read, ty: u32, cap: u64, in_array: bool) -> io::Result<Val> {
    if let Some(n) = size(ty) {
        let mut b = [0u8; 8];
        r.read_exact(&mut b[..n])?;
        let negative = matches!(ty, 1 | 3 | 5 | 11) && b[n - 1] & 0x80 != 0;
        return Ok(if negative || matches!(ty, 6 | 12) { Val::Other } else { Val::Int(u64::from_le_bytes(b)) });
    }
    match ty {
        8 if cap > 0 => Ok(Val::Str(string(r, cap)?)),
        8 => {
            let n = u64le(r)?;
            skip(r, n)?;
            Ok(Val::Other)
        }
        // shortcut: arrays of arrays are rejected (spec allows them, no real model uses them; avoids deep recursion)
        9 if !in_array => {
            let t = u32le(r)?;
            let n = u64le(r)?;
            if n > MAX_COUNT {
                return Err(bad("A list in the model file is too long, so it is damaged."));
            }
            match size(t) {
                Some(s) => skip(r, n * s as u64)?,
                None => {
                    for _ in 0..n {
                        value(r, t, 0, true)?;
                    }
                }
            }
            Ok(Val::Other)
        }
        _ => Err(bad("The model file has an unknown value type, so it is damaged.")),
    }
}

fn parse(r: &mut impl Read) -> io::Result<Info> {
    let mut magic = [0u8; 4];
    r.read_exact(&mut magic)?;
    if &magic != b"GGUF" {
        return Err(bad("This file is not a GGUF model."));
    }
    if !(2..=3).contains(&u32le(r)?) {
        return Err(bad("This GGUF version is not supported."));
    }
    let _tensors = u64le(r)?;
    let kv = u64le(r)?;
    if kv > MAX_COUNT {
        return Err(bad("The model file has too many entries, so it is damaged."));
    }
    let mut ints = HashMap::new();
    let mut strs = HashMap::new();
    for _ in 0..kv {
        let key = string(r, MAX_STR)?;
        let ty = u32le(r)?;
        let cap = match key.as_str() {
            "tokenizer.chat_template" => MAX_TEMPLATE,
            "general.architecture" | "general.name" | "general.type" | "general.size_label" => MAX_STR,
            _ => 0,
        };
        match value(r, ty, cap, false)? {
            Val::Int(n) => {
                ints.insert(key, n);
            }
            Val::Str(s) => {
                strs.insert(key, s);
            }
            Val::Other => {}
        }
    }

    let arch = strs.remove("general.architecture").unwrap_or_default();
    let template = strs.get("tokenizer.chat_template").map_or("", |s| s.as_str());
    let count = ints.get("split.count").copied().unwrap_or(0);
    Ok(Info {
        context: ints.get(&format!("{arch}.context_length")).copied(),
        tools: template.contains("tools") || template.contains("tool_call"),
        thinks: template.contains("<think>") || template.contains("enable_thinking"),
        mmproj: strs.get("general.type").is_some_and(|t| t == "mmproj") || arch == "clip",
        split: (count > 1).then(|| (ints.get("split.no").copied().unwrap_or(0) as u16, count as u16)),
        params: strs.get("general.size_label").and_then(|s| params(s)),
        name: strs.remove("general.name"),
        arch,
    })
}

/// "4B" -> 4.0, "35B-A3B" -> 35.0, "8x7B" -> 56.0, "270M" -> 0.27.
fn params(label: &str) -> Option<f64> {
    let head = label.split('-').next()?.trim();
    let (mul, rest) = match head.split_once('x') {
        Some((a, b)) => (a.parse::<f64>().ok()?, b),
        None => (1.0, head),
    };
    let unit = match rest.chars().last()? {
        'B' | 'b' => 1.0,
        'M' | 'm' => 1e-3,
        'K' | 'k' => 1e-6,
        'T' | 't' => 1e3,
        _ => return None,
    };
    let n: f64 = rest[..rest.len() - 1].parse().ok()?;
    Some(mul * n * unit)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn s(b: &mut Vec<u8>, x: &str) {
        b.extend((x.len() as u64).to_le_bytes());
        b.extend(x.as_bytes());
    }
    fn kv_str(b: &mut Vec<u8>, k: &str, v: &str) {
        s(b, k);
        b.extend(8u32.to_le_bytes());
        s(b, v);
    }
    fn kv_num(b: &mut Vec<u8>, k: &str, ty: u32, v: &[u8]) {
        s(b, k);
        b.extend(ty.to_le_bytes());
        b.extend(v);
    }
    fn gguf(kvs: u64, body: &[u8]) -> Vec<u8> {
        let mut b = b"GGUF".to_vec();
        b.extend(3u32.to_le_bytes());
        b.extend(0u64.to_le_bytes());
        b.extend(kvs.to_le_bytes());
        b.extend(body);
        b
    }
    fn file(name: &str, bytes: &[u8]) -> PathBuf {
        let p = std::env::temp_dir().join(format!("sc-gguf-{}-{name}", std::process::id()));
        std::fs::write(&p, bytes).unwrap();
        p
    }
    fn normal() -> Vec<u8> {
        let mut b = Vec::new();
        kv_str(&mut b, "general.architecture", "qwen3");
        kv_str(&mut b, "general.name", "Tiny");
        kv_num(&mut b, "qwen3.context_length", 4, &40960u32.to_le_bytes());
        kv_num(&mut b, "qwen3.rope.freq_base", 6, &1.5f32.to_le_bytes());
        kv_num(&mut b, "general.offset", 5, &(-3i32).to_le_bytes());
        kv_str(&mut b, "general.size_label", "35B-A3B");
        kv_str(&mut b, "tokenizer.chat_template", "{% if tools %}<think>{% endif %}");
        gguf(7, &b)
    }

    #[test]
    fn reads_a_normal_model() {
        let info = read(&file("normal", &normal())).unwrap();
        let want = Info {
            arch: "qwen3".into(),
            name: Some("Tiny".into()),
            context: Some(40960),
            tools: true,
            thinks: true,
            params: Some(35.0),
            ..Info::default()
        };
        assert_eq!(info, want);
    }

    #[test]
    fn skips_big_arrays() {
        let mut b = Vec::new();
        s(&mut b, "tokenizer.ggml.tokens");
        b.extend(9u32.to_le_bytes());
        b.extend(8u32.to_le_bytes());
        b.extend(150_000u64.to_le_bytes());
        for i in 0..150_000 {
            s(&mut b, &format!("tok{i}"));
        }
        s(&mut b, "tokenizer.ggml.token_type");
        b.extend(9u32.to_le_bytes());
        b.extend(5u32.to_le_bytes());
        b.extend(1000u64.to_le_bytes());
        b.extend([1u8; 4000]);
        kv_str(&mut b, "general.architecture", "llama");
        kv_num(&mut b, "llama.context_length", 10, &8192u64.to_le_bytes());
        let info = read(&file("array", &gguf(4, &b))).unwrap();
        assert_eq!((info.arch.as_str(), info.context), ("llama", Some(8192)));
        assert!(!info.tools && !info.thinks && info.params.is_none());
    }

    #[test]
    fn spots_mmproj() {
        let mut b = Vec::new();
        kv_str(&mut b, "general.architecture", "clip");
        kv_str(&mut b, "general.type", "mmproj");
        assert!(read(&file("mmproj", &gguf(2, &b))).unwrap().mmproj);
    }

    #[test]
    fn reads_split_part() {
        let mut b = Vec::new();
        kv_str(&mut b, "general.architecture", "llama");
        kv_num(&mut b, "split.no", 2, &1u16.to_le_bytes());
        kv_num(&mut b, "split.count", 2, &3u16.to_le_bytes());
        let info = read(&file("split", &gguf(3, &b))).unwrap();
        assert_eq!(info.split, Some((1, 3)));
    }

    #[test]
    fn rejects_non_gguf() {
        let e = read(&file("text", b"hello, this is not a model at all")).unwrap_err();
        assert!(e.contains("not a GGUF"), "{e}");
    }

    #[test]
    fn rejects_truncated() {
        let b = normal();
        let e = read(&file("cut", &b[..b.len() - 5])).unwrap_err();
        assert!(e.contains("damaged"), "{e}");
    }

    #[test]
    fn rejects_huge_lengths() {
        let mut b = Vec::new();
        s(&mut b, "general.architecture");
        b.extend(8u32.to_le_bytes());
        b.extend(u64::MAX.to_le_bytes());
        assert!(read(&file("huge", &gguf(1, &b))).is_err());
    }

    #[test]
    fn parses_size_labels() {
        assert_eq!(params("4B"), Some(4.0));
        assert_eq!(params("35B-A3B"), Some(35.0));
        assert_eq!(params("8x7B"), Some(56.0));
        assert!((params("270M").unwrap() - 0.27).abs() < 1e-9);
        assert_eq!(params("big"), None);
    }

    #[test]
    fn reads_real_blobs() {
        let dir = Path::new("D:/build/models/ollama/blobs");
        let model = dir.join("sha256-a9d0a3e1d8c91732a3812becd31f8d4a8ff57414903f226306069f0437e2ac50");
        if model.exists() {
            let info = read(&model).unwrap();
            println!("model: {info:?}");
            assert!(!info.arch.is_empty() && info.context.is_some());
        }
        let proj = dir.join("sha256-e56a899b1540860385465756dd308c84417410b94dbc1c380adffd20a921ca60");
        if proj.exists() {
            let info = read(&proj).unwrap();
            println!("mmproj: {info:?}");
            assert!(info.mmproj);
        }
    }
}
