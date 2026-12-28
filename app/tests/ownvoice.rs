//! `space-command --try-voice <folder> <models>`: the person's own voice model is tried in a process of its own, so a
//! file that is no speech model never ends the app.

use std::path::Path;
use std::process::{Command, Output};

fn try_voice(dir: &Path) -> Output {
    Command::new(env!("CARGO_BIN_EXE_space-command")).arg("--try-voice").arg(dir).arg(dir).output().unwrap()
}

#[test]
fn a_file_that_is_no_speech_model_fails_apart() {
    let tmp = std::env::temp_dir().join(format!("sc-tryvoice-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&tmp);
    for (name, files) in [
        ("sense-voice", &["model.int8.onnx", "tokens.txt"][..]),
        ("parakeet", &["encoder.onnx", "decoder.onnx", "joiner.onnx", "tokens.txt"]),
        ("vits-piper", &["en_US-x.onnx", "tokens.txt", "lexicon.txt"]),
    ] {
        let dir = tmp.join(name);
        std::fs::create_dir_all(&dir).unwrap();
        files.iter().for_each(|f| std::fs::write(dir.join(f), b"a 1\n").unwrap());
        assert!(!try_voice(&dir).status.success(), "{name}");
    }
    let _ = std::fs::remove_dir_all(&tmp);
    assert!(!try_voice(Path::new("C:/no such folder")).status.success());
}
