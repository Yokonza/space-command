//! r36n: updates by themselves, through Tauri's own updater plugin, which checks the signature before anything runs.
//! Once a day (with "Look for updates" on) the address in tauri.conf.json is read; a newer version downloads in the
//! background, is checked, and waits in `<data>/update` until the app is closed next, or "Update now". Never while
//! something runs. Offline, no such page yet, a bad file or no room: silence, and nothing is kept.

use crate::app::{App, lock};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering::SeqCst};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use tauri::{AppHandle, Runtime};
use tauri_plugin_updater::{Update, Updater, UpdaterExt};

/// A new version on disk, checked against its signature.
pub struct Ready {
    pub update: Update,
    file: PathBuf,
}

static READY: Mutex<Option<Ready>> = Mutex::new(None);
/// "Update now": the new version starts once it is in. A close puts it in and starts nothing.
pub static RESTART: AtomicBool = AtomicBool::new(false);
/// Said wherever updates show while this build has no address or key for them.
const OFF: &str = "Updates start when Space Command is published.";
const SETUP: &str = "setup.bin";
const META: &str = "update.json";

/// The updater from tauri.conf.json. Err while no key or no real address is set there (not published yet).
pub fn updater<R: Runtime>(h: &AppHandle<R>) -> Result<Updater, String> {
    let conf = h.config().plugins.0.get("updater").cloned().unwrap_or_default();
    // ".invalid" is the stand-in address until the owner has one (docs/PUBLISH.md): nothing can be found there.
    let address = conf["endpoints"][0].as_str().and_then(|u| tauri::Url::parse(u).ok());
    if conf["pubkey"].as_str().unwrap_or_default().is_empty()
        || address.is_none_or(|u| u.host_str().is_none_or(|h| h.ends_with(".invalid")))
    {
        return Err(OFF.into());
    }
    // r39b: a line that hangs ends the look; the whole file has this long too.
    h.updater_builder().timeout(Duration::from_secs(1800)).build().map_err(|e| e.to_string())
}

/// "Look for updates" in Settings.
fn on(settings: &Value) -> bool {
    settings["general"]["auto_update"] != false
}

/// The daily look: never with "Only this PC" on, when nothing goes online by itself (A6). "Check for updates" is the
/// person's own.
fn looks(settings: &Value) -> bool {
    on(settings) && settings["privacy"]["device_only"] != true
}

/// This build has an address and its daily look has begun.
pub static BEGUN: AtomicBool = AtomicBool::new(false);

/// The app looks by itself, with these settings: "What do you send to the internet?" names it.
pub fn daily(settings: &Value) -> bool {
    BEGUN.load(SeqCst) && looks(settings)
}

/// Looks for a newer version; if there is one, downloads it, checks it and keeps it in `dir`.
/// Ok(None): nothing newer. Err: offline, no list, a wrong signature, a cut download or no room; nothing is kept.
pub async fn fetch(u: &Updater, dir: &Path) -> Result<Option<Ready>, String> {
    let Some(update) = u.check().await.map_err(|e| e.to_string())? else { return Ok(None) };
    if let Some(r) = restore(u, dir).filter(|r| r.update.version == update.version) {
        return Ok(Some(r));
    }
    // `download` checks the signature and the signed version.
    let bytes = update.download(|_, _| {}, || {}).await.map_err(|e| e.to_string())?;
    keep(dir, &bytes, &update.raw_json, crate::net::free_on(dir))?;
    Ok(Some(Ready { update, file: dir.join(SETUP) }))
}

/// Writes the checked file and its release line, or nothing at all.
fn keep(dir: &Path, bytes: &[u8], meta: &Value, free: u64) -> Result<(), String> {
    let _ = std::fs::remove_dir_all(dir);
    // Room for this copy and the installer's own copy in Temp.
    if free < 2 * bytes.len() as u64 + (64 << 20) {
        return Err("Not enough free space for the new version.".into());
    }
    let r = (|| {
        std::fs::create_dir_all(dir)?;
        std::fs::write(dir.join("setup.part"), bytes)?;
        std::fs::rename(dir.join("setup.part"), dir.join(SETUP))?;
        std::fs::write(dir.join(META), meta.to_string())
    })();
    if r.is_err() {
        let _ = std::fs::remove_dir_all(dir);
    }
    r.map_err(|e| crate::store::plain_io(&e))
}

/// The version kept in `dir` when it is still newer and its file still matches its signature; else it is removed.
pub fn restore(u: &Updater, dir: &Path) -> Option<Ready> {
    let meta: Option<Value> = std::fs::read(dir.join(META)).ok().and_then(|b| serde_json::from_slice(&b).ok());
    let found = meta
        .and_then(|m| u.restore_update(m).ok().flatten())
        .filter(|up| std::fs::read(dir.join(SETUP)).is_ok_and(|b| up.verify(&b).is_ok()));
    if found.is_none() {
        let _ = std::fs::remove_dir_all(dir);
    }
    found.map(|update| Ready { update, file: dir.join(SETUP) })
}

/// The file's bytes, checked against the signature now: days may lie between the download and the close, and
/// Tauri's `install` checks nothing (A6). A file that does not match is removed.
fn checked(r: &Ready) -> Result<Vec<u8>, String> {
    let b = std::fs::read(&r.file).map_err(|e| crate::store::plain_io(&e))?;
    if r.update.verify(&b).is_err() {
        let _ = r.file.parent().map(std::fs::remove_dir_all);
        return Err("The new version's file was changed after it was checked, so it was not put in and was removed.".into());
    }
    Ok(b)
}

/// Puts the version in: on Windows the installer starts and this process ends. Returns only on failure.
pub fn install(r: Ready, restart: bool) -> String {
    match checked(&r) {
        Ok(b) => r.update.restart_after_install(restart).install(b).map_or_else(|e| e.to_string(), |()| String::new()),
        Err(e) => e,
    }
}

/// Why an update must wait now, if it must: a task, listening or speaking, or a reminder due within 2 minutes.
pub fn wait(a: &App) -> Option<&'static str> {
    if a.busy() {
        return Some("Something is running now. The update waits until it ends.");
    }
    crate::schedule::soon(a, 120).then_some("A reminder or a scheduled task is due soon. The update waits until after it.")
}

/// A close puts a ready version in only with "Look for updates" on (r39b); "Update now" always does.
fn at_close(settings: &Value, update_now: bool) -> bool {
    on(settings) || update_now
}

/// At quit: the ready version, when nothing runs. It stays for the next close otherwise.
pub fn take_at_quit(a: &App) -> Option<Ready> {
    if !at_close(&a.settings(), RESTART.load(SeqCst)) || wait(a).is_some() {
        return None;
    }
    lock(&READY).take()
}

/// For Settings: why this build cannot look for updates, or what is ready.
pub fn shown<R: Runtime>(h: &AppHandle<R>) -> Option<Value> {
    updater(h).err().map(|e| json!({"off": e})).or_else(ready)
}

/// The version that is ready and what is new in it, at most three lines.
pub fn ready() -> Option<Value> {
    lock(&READY).as_ref().map(|r| json!({"version": r.update.version, "notes": notes(r.update.body.as_deref())}))
}

fn notes(body: Option<&str>) -> Vec<String> {
    body.unwrap_or_default()
        .lines()
        .map(|l| l.trim().trim_start_matches(['-', '*', ' ']).to_string())
        .filter(|l| !l.is_empty())
        .take(3)
        .collect()
}

fn dir() -> PathBuf {
    crate::store::dir().join("update")
}

/// The person asked: look now and say what was found in one line.
pub async fn check_now<R: Runtime>(h: &AppHandle<R>, settings: &Value) -> String {
    let version = h.package_info().version.to_string();
    let u = match updater(h) {
        Ok(u) => u,
        Err(e) => return format!("This is version {version}. {e}"),
    };
    match fetch(&u, &dir()).await {
        Ok(Some(r)) => {
            let v = r.update.version.clone();
            *lock(&READY) = Some(r);
            match on(settings) {
                true => format!("Version {v} is ready. It goes in when you close Space Command, or now from Settings."),
                false => format!("Version {v} is ready. Put it in from Settings, General."),
            }
        }
        Ok(None) => format!("This is version {version}, the newest."),
        Err(_) => "Could not look for a new version now. Check the internet and try again.".into(),
    }
}

/// Once a day, in a release build with "Look for updates" on. A kept version that is still newer waits again.
pub fn start(h: AppHandle, a: Arc<App>) {
    if cfg!(debug_assertions) {
        return;
    }
    tauri::async_runtime::spawn(async move {
        let Ok(u) = updater(&h) else { return };
        BEGUN.store(true, SeqCst);
        let u = Arc::new(u);
        let u2 = u.clone();
        if let Ok(Some(r)) = tokio::task::spawn_blocking(move || restore(&u2, &dir())).await {
            *lock(&READY) = Some(r);
        }
        // When the last look was, in Unix seconds; none yet: the person has not been told about updates.
        let mark = crate::store::dir().join("update-checked");
        let now = || std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        // Away from the start, and after the windows listen for the one-time note.
        tokio::time::sleep(Duration::from_secs(60)).await;
        loop {
            let look = looks(&a.settings()) && !a.state().first_run;
            let last = std::fs::read_to_string(&mark).ok().and_then(|t| t.trim().parse::<u64>().ok());
            if look && last.is_none_or(|t| now().saturating_sub(t) >= 23 * 3600) && lock(&READY).is_none() {
                if !mark.exists() {
                    a.toast("Space Command looks for a new version once a day and puts it in when you close it. You can turn this off in Settings.", "info");
                }
                let _ = std::fs::write(&mark, now().to_string());
                if let Ok(Some(r)) = fetch(&u, &dir()).await {
                    a.toast(&format!("Version {} is ready. It goes in when you close Space Command.", r.update.version), "info");
                    *lock(&READY) = Some(r);
                }
            }
            tokio::time::sleep(Duration::from_secs(3600)).await;
        }
    });
}

#[cfg(test)]
mod tests;
