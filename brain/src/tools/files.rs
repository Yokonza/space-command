//! The file tools: finding files, reading one, and the clipboard.

use super::*;

impl Kit {
    /// Files by name, kind and age, in the usual folders or a folder the person named.
    pub(super) async fn find_files(&self, a: &Value, cancel: &Cancel) -> Result<String, String> {
        let folders = self.folders.clone();
        // Folders the person added are searched too; a Never folder is skipped inside `find`.
        let mut roots = crate::files::home_folders();
        roots.extend(folders.iter().filter(|(f, _)| f.contains('\\')).map(|(f, _)| f.into()));
        // Audit row 19: a folder or drive the person named, deep; the whole PC when they asked for it.
        let named = a["folder"].as_str().map(str::trim).filter(|f| !f.is_empty());
        let deep = named.is_some();
        if let Some(f) = named {
            let request = self.task.lock().expect("task").1.to_lowercase();
            let whole = ["all drives", "every drive", "whole pc", "whole computer", "entire pc", "entire computer", "everywhere"];
            roots = match f.to_lowercase().as_str() {
                "all drives" if whole.iter().any(|w| request.contains(w)) => {
                    (b'A'..=b'Z').map(|d| PathBuf::from(format!("{}:\\", d as char))).filter(|p| p.is_dir()).collect()
                }
                // A whole path of two letters or more: "\\" would be the whole drive, "a" the brain's own folder.
                low if low.trim_end_matches(['\\', '/']).len() >= 2
                    && std::path::Path::new(&format!("{low}\\")).is_absolute()
                    && request.contains(low.trim_end_matches(['\\', '/'])) =>
                {
                    let p = PathBuf::from(if f.ends_with(':') { format!("{f}\\") } else { f.to_string() });
                    if !p.is_dir() {
                        return Ok(format!("There is no folder {f}."));
                    }
                    vec![p]
                }
                _ => {
                    return Ok(format!(
                        "The person did not name the folder {f}, so it was not searched. Search their usual folders, or ask them."
                    ));
                }
            };
        }
        let max = a["max"].as_u64().map_or(10, |m| m.clamp(1, 200) as usize);
        let (words, kind) = (a["name_words"].as_str().unwrap_or("").to_string(), a["kind"].as_str().unwrap_or("").to_string());
        let days = a["days"].as_f64();
        let now = std::time::SystemTime::now();
        // Stop ends the walk too (review of r26b, 5).
        let stop = Arc::new(std::sync::atomic::AtomicBool::new(cancel.is_on()));
        let halt = stop.clone();
        let walk = tokio::task::spawn_blocking(move || {
            crate::files::find_in(&roots, &folders, &words, &kind, days, now, max, deep, &halt)
        });
        let found = tokio::select! {
            f = walk => f.map_err(|e| e.to_string())?,
            _ = cancel.wait() => {
                stop.store(true, std::sync::atomic::Ordering::SeqCst);
                return Err(crate::model::CANCELLED.into());
            }
        };
        Ok(info("file names", &crate::files::lines(&found, now)))
    }

    /// The text of a file the person asked about; a Never folder stays closed. `Ok(Err)`: why it stays unread.
    pub(crate) async fn text_of(&self, said: PathBuf) -> Result<Result<String, String>, String> {
        // Checked as written and as it really is: "..", a junction, a short name or "\\?\" lead to the same
        // folder (review of r26b, 4).
        let real = std::fs::canonicalize(&said).map_err(|e| format!("I could not read it: {e}"))?;
        let real = real.to_string_lossy().to_string();
        if real.starts_with(r"\\?\UNC\") {
            return Ok(Err("I read only files on this PC's own drives.".into()));
        }
        let path = PathBuf::from(real.trim_start_matches(r"\\?\"));
        let never =
            |p: &std::path::Path| matches!(sc_core::rules::access(p, &self.folders), Some((_, sc_core::rules::Access::Never)));
        if never(&said) || never(&path) {
            return Ok(Err("The person set this folder to Never in Settings, Privacy, so I did not read it.".into()));
        }
        let most = self.limit("file_bytes", 10_000_000);
        let read = tokio::task::spawn_blocking(move || {
            use std::io::Read;
            let mut b = vec![];
            std::fs::File::open(&path).and_then(|f| f.take(most as u64).read_to_end(&mut b)).map(|_| b)
        });
        // r39g: a file OneDrive keeps online only is fetched as it is read; without internet that may never end.
        let Ok(read) = tokio::time::timeout(std::time::Duration::from_secs(20), read).await else {
            return Ok(Err("The file did not open in 20 seconds. It may be online only (OneDrive), not on this PC.".into()));
        };
        let bytes = read.map_err(|e| e.to_string())?.map_err(|e| format!("I could not read it: {e}"))?;
        if bytes.iter().take(8000).any(|&b| b == 0) {
            return Ok(Err("This is not a text file, so I did not read it.".into()));
        }
        Ok(Ok(String::from_utf8_lossy(&bytes).into_owned()))
    }

    /// r42: the person wrote this file's own name, in an order of their own.
    fn named_file(&self, path: &std::path::Path) -> bool {
        let task = self.task.lock().expect("task");
        let name = path.file_name().unwrap_or_default().to_string_lossy().to_lowercase();
        task.2 != Origin::Agent && crate::effects::says(&task.1.to_lowercase(), &name)
    }

    /// The text of a file for the AI, a long one in parts.
    pub(super) async fn read_file(&self, a: &Value) -> Result<String, String> {
        let path = PathBuf::from(field(a, "path")?.trim().trim_matches('"'));
        // Judged as it really is too: a link or a short name leads to the same file.
        let real = std::fs::canonicalize(&path).unwrap_or_else(|_| path.clone());
        if (holds_keys(&path) || holds_keys(&real)) && !self.named_file(&path) {
            if self.full() {
                return Ok(
                    "Not read: this file may hold keys or passwords, and the person did not name it. Go on without it.".into()
                );
            }
            let why = format!("{}\nThe AI chose this file. It may hold keys, passwords or a program's own data.", real.display());
            if !self.asker.approve("Let the AI read this file?", &why).await {
                return Ok("Not read: this file may hold keys or passwords, the person did not name it and did not agree.".into());
            }
        }
        let text = match self.text_of(path).await? {
            Ok(t) => t,
            Err(why) => return Ok(why),
        };
        // r36c: a long file is read in parts, so a small AI reads it all; where the next part starts comes first,
        // since a request too big for the AI loses the end of a result.
        let all: Vec<char> = text.chars().take(self.limit("file_chars", 10_000_000)).collect();
        let from = a["from"].as_u64().map_or(0, |f| f as usize).min(all.len());
        let end = (from + self.limit("file_part_chars", 20_000)).min(all.len());
        let text: String = all[from..end].iter().collect();
        let more = match end < all.len() {
            true => format!("Characters {from} to {end} of {}. For the next part: read_file with from {end}.\n", all.len()),
            false if from > 0 => format!("Characters {from} to {end}, the end of the file.\n"),
            false => String::new(),
        };
        Ok(format!("{more}{}", info("file contents", &text)))
    }

    /// What the person copied.
    pub(super) fn read_clipboard(&self) -> Result<String, String> {
        let text = self.clipboard.and_then(|f| f()).ok_or("There is no text on the clipboard.")?;
        let text: String = text.chars().take(self.limit("clipboard_chars", 100_000)).collect();
        Ok(info("what the person copied", &text))
    }
}

/// r42: where keys, tokens and programs keep their own data: what a dot hides in the person's own folder (".ssh"), the
/// files named here anywhere, what lies in AppData besides Temp, and key files. A project's ".github" is none.
pub(super) fn holds_keys(path: &std::path::Path) -> bool {
    let low = path.to_string_lossy().to_lowercase().replace('/', "\\");
    let low = low.trim_start_matches("\\\\?\\");
    let key = [".pem", ".key", ".pfx", ".p12", ".ppk", ".kdbx"].iter().any(|e| low.ends_with(e));
    let name = low.rsplit('\\').next().unwrap_or_default();
    let named = name.starts_with(".env") || [".npmrc", ".netrc", ".git-credentials"].contains(&name);
    let home = std::env::var("USERPROFILE").unwrap_or_default().to_lowercase();
    // Those of the person's own folder, and the ones that only ever hold keys on any drive (a backup).
    let hidden = low.strip_prefix(&home).is_some_and(|rest| rest.starts_with("\\."))
        || low.split('\\').any(|p| [".ssh", ".aws", ".gnupg", ".kube"].contains(&p));
    key || named || hidden || low.contains("\\appdata\\") && !low.contains("\\appdata\\local\\temp\\")
}
