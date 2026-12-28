//! Settings, app state, history and keys. Files live in %LOCALAPPDATA%\SpaceCommand
//! (`SC_APP_DATA` moves it, for tests). Keys live in Windows Credential Manager only.

use sc_brain::receipt::Check;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::collections::BTreeMap;
use std::io::Write;
use std::path::{Path, PathBuf};
use std::time::{SystemTime, UNIX_EPOCH};

pub const ROLES: [&str; 5] = ["brain", "vision", "hear", "speak", "code"];

pub fn dir() -> PathBuf {
    std::env::var_os("SC_APP_DATA")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("SpaceCommand"))
}

/// Defaults from the contract (ui/src/shared/api.ts).
pub fn defaults() -> Value {
    json!({
      "look": { "theme": "system", "glass": true, "glass_strength": 0.6, "accent": "#5751DC", "scale": 1, "font": "Geist", "density": "cosy" },
      "overlay": { "replies": true, "background": "none", "text_size": 25, "font": "Geist", "weight": 600, "color": "auto", "animation": "soft", "lines": 2, "character_size": 64, "expressive": "full", "x": 0.5, "y": 0.04, "glow": true, "glow_color": "#7C74FF", "voice_lines": true, "hide_when_idle": false },
      "voice": { "mic": null, "mode": "hands_free", "language": "en", "speak_replies": true, "speak_typed": false, "speed": 1, "volume": 0.8, "terms": [], "keep_every_word": false, "wake_word": false, "wake_phrases": ["Hey Space Command", "Hey Space"], "live": "" },
      "keys": { "talk": "rightctrl", "bar": "alt+shift+space", "stop": "ctrl+alt+backspace", "pause": "ctrl+alt+p", "show": "ctrl+alt+s", "dictate": "" },
      "control": { "mode": "act", "trust": "serious", "access": "full", "takeover": true, "others_input": false, "blocked": [], "max_steps": 60, "max_replies": 30 },
      "motion": "full",
      "general": { "start_with_windows": false, "notifications": true, "sounds": false, "keep_history_days": 30, "light": "auto", "keep_ready": "auto", "wake_for_tasks": false, "auto_update": true },
      "web": { "own_edge": false },
      "limits": { "daily_usd": 2, "task_usd": 0.5 },
      "privacy": { "device_only": false, "send_screen": "window", "show_in_capture": false, "folders": [], "always": [], "never": [] },
      "memory": { "vault": null, "folders": [] }
    })
}

/// Rev 5 (r33c): the old default talk key (hard to press, held) becomes a tap of Right Ctrl with free talk, and
/// answers are spoken once. Only that old default moves; a chosen key and its mode stay. True when anything moved.
fn voice_upgrade(settings: &mut Value) -> bool {
    let mut moved = false;
    if settings["keys"]["talk"] == "ctrl+alt+space" {
        settings["keys"]["talk"] = json!("rightctrl");
        if settings["voice"]["mode"] == "hold" {
            settings["voice"]["mode"] = json!("hands_free");
        }
        moved = true;
    }
    if settings["voice"]["speak_replies"] == false {
        settings["voice"]["speak_replies"] = json!(true);
        moved = true;
    }
    moved
}

/// The wake word is in this version when the catalog has its model: `WAKE_WORD` in ui/src/catalog/downloads.ts.
pub fn wake_word() -> bool {
    crate::net::catalog().downloads.iter().any(|d| d.role == "wake")
}

/// Turning on what this version does not have.
fn missing(path: &str, value: &Value) -> bool {
    path == "voice.wake_word" && *value == true && !wake_word()
}

/// Every known setting from `got` when it is valid, else its default, one by one. Unknown keys go.
pub fn merge(path: &str, def: &Value, got: Option<&Value>) -> Value {
    match (def, got) {
        (Value::Object(d), Some(Value::Object(g))) => Value::Object(
            d.iter()
                .map(|(k, dv)| {
                    let p = if path.is_empty() { k.clone() } else { format!("{path}.{k}") };
                    (k.clone(), merge(&p, dv, g.get(k)))
                })
                .collect(),
        ),
        (Value::Object(_), _) => def.clone(),
        (_, Some(v)) if sc_brain::settings::valid(path, v) && !missing(path, v) => v.clone(),
        _ => def.clone(),
    }
}

/// Our shortcuts checked together, as Hands checks them: readable, Stop set, no two the same (FUNC-005).
fn keys_ok(keys: &Value) -> Result<(), String> {
    let list: Vec<(&str, &str)> =
        keys.as_object().into_iter().flatten().map(|(k, v)| (k.as_str(), v.as_str().unwrap_or(""))).collect();
    sc_hands::hooks::check_keys(&list)
}

/// Checks and applies one setting from the person (a click in Settings).
pub fn set_setting(settings: &mut Value, path: &str, value: Value) -> Result<(), String> {
    let ptr = format!("/{}", path.replace('.', "/"));
    let slot = settings.pointer(&ptr).filter(|v| !v.is_object());
    slot.ok_or(format!("Unknown setting: {path}"))?;
    if !sc_brain::settings::valid(path, &value) {
        return Err(format!("{value} is not a valid value for {path}."));
    }
    if missing(path, &value) {
        return Err("The wake word is not in this version.".into());
    }
    if let Some(name) = path.strip_prefix("keys.") {
        let mut keys = settings["keys"].clone();
        keys[name] = value.clone();
        keys_ok(&keys)?;
    }
    if let Some(slot) = settings.pointer_mut(&ptr) {
        *slot = value;
    }
    Ok(())
}

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq)]
pub struct Conn {
    pub status: String,
    pub message: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tested: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub account: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Download {
    pub done: u64,
    pub total: u64,
    pub status: String,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub message: Option<String>,
}

#[derive(Debug, Clone, Serialize, PartialEq)]
pub struct AppState {
    pub version: String,
    pub paused: bool,
    pub hidden: bool,
    pub controlling: bool,
    pub first_run: bool,
    /// The system's regional format, such as "en-GB", for dates and numbers.
    pub locale: String,
    pub roles: BTreeMap<String, Option<String>>,
    pub connections: BTreeMap<String, Conn>,
    pub downloads: BTreeMap<String, Download>,
    pub settings: Value,
}

/// What is kept between runs: AppState without the live parts, plus non-secret connection fields.
#[derive(Debug, Clone)]
pub struct Saved {
    pub state: AppState,
    /// Non-secret fields such as a server address or a command, per connection.
    pub fields: BTreeMap<String, BTreeMap<String, String>>,
    pub models_dir: Option<String>,
    /// Main window size in logical pixels, kept when it is closed.
    pub main_size: Option<[f64; 2]>,
    /// The settings file could not be read; a copy of it was kept here before anything is saved over it.
    pub damaged: Option<PathBuf>,
    /// The file is there but could not be read or copied: it is never saved over in this run (review 17 #4).
    pub held: bool,
    /// r33c moved this profile to the easy key and spoken answers: say so once.
    pub voice_news: bool,
}

/// Written with every save; older files have none (see `Saved::load`).
const SETTINGS_REV: u64 = 6;

fn lenient<T: for<'a> Deserialize<'a>>(v: Option<&Value>) -> BTreeMap<String, T> {
    v.and_then(Value::as_object)
        .map(|m| m.iter().filter_map(|(k, v)| Some((k.clone(), serde_json::from_value(v.clone()).ok()?))).collect())
        .unwrap_or_default()
}

impl Saved {
    pub fn file() -> PathBuf {
        dir().join("settings.json")
    }

    /// A missing or broken file gives defaults; broken parts fall back one by one.
    pub fn load(path: &Path) -> Saved {
        let read = std::fs::read(path);
        let unread = matches!(&read, Err(e) if e.kind() != std::io::ErrorKind::NotFound);
        let bytes = read.ok();
        let raw: Value = bytes.as_deref().and_then(|b| serde_json::from_slice(b).ok()).unwrap_or(Value::Null);
        // Unreadable: keep the person's file before defaults are ever saved over it (review 3, point 12).
        let broken = bytes.filter(|_| !raw.is_object());
        let damaged = broken.as_ref().and_then(|b| {
            let copy = path.with_extension(format!("damaged-{}.json", now().replace(':', "-")));
            std::fs::write(&copy, b).ok().map(|_| copy)
        });
        let held = unread || (broken.is_some() && damaged.is_none());
        let roles = ROLES.iter().map(|r| (r.to_string(), raw["roles"][r].as_str().map(String::from))).collect();
        let downloads: BTreeMap<String, Download> = lenient::<Download>(raw.get("downloads"))
            .into_iter()
            .filter(|(_, d)| d.status == "ready" || d.status == "installing")
            .collect();
        let mut settings = merge("", &defaults(), raw.get("settings"));
        // Damaged shortcuts would leave Stop off or two jobs on one key. Each bad one goes back to its default, or
        // off when that clashes; Stop is read first, so one bad shortcut never takes a chosen Stop key (r31h bug 7).
        if keys_ok(&settings["keys"]).is_err() {
            let (all, def) = (settings["keys"].clone(), defaults()["keys"].clone());
            let mut names: Vec<&String> = all.as_object().into_iter().flatten().map(|(n, _)| n).collect();
            names.sort_by_key(|n| *n != "stop");
            let mut good = json!({});
            for n in names {
                for v in [&all[n], &def[n], &json!("")] {
                    good[n] = v.clone();
                    if keys_ok(&good).is_ok() {
                        break;
                    }
                }
            }
            settings["keys"] = good;
        }
        // Rev 3 (refusal audit, rows 7-8): the old default of 25 steps becomes the new 60; a chosen number stays.
        if raw["settings_rev"].as_u64().unwrap_or(0) < 3 && settings["control"]["max_steps"] == 25 {
            settings["control"]["max_steps"] = json!(60);
        }
        // Rev 4: "Bank" and "Password manager" were put there by us, not chosen, and blocked nothing until now; now
        // they would block pages the person asks for. Exactly that old default goes; any other list stays.
        if raw["settings_rev"].as_u64().unwrap_or(0) < 4 && settings["control"]["blocked"] == json!(["Bank", "Password manager"])
        {
            settings["control"]["blocked"] = json!([]);
        }
        // Rev 5 (r33d): new people start in Act. A profile saved before keeps Guide when it never wrote a mode.
        if raw.is_object() && raw["settings_rev"].as_u64().unwrap_or(0) < 5 && raw["settings"]["control"].get("mode").is_none() {
            settings["control"]["mode"] = json!("guide");
        }
        // Rev 6 (owner, 27 Dec: "I don't want it to ask for permission"): everybody gets Full access once. Whoever
        // chooses Standard afterwards keeps it.
        if raw["settings_rev"].as_u64().unwrap_or(0) < 6 {
            settings["control"]["access"] = json!("full");
        }
        // The logo now shows by default. Files before rev 2 hold every key, so their `true` was the old default.
        // shortcut: someone who chose "hide when idle" before rev 2 gets it off once; they can turn it on again.
        if raw["settings_rev"].as_u64().unwrap_or(0) < 2 {
            settings["overlay"]["hide_when_idle"] = json!(false);
        }
        let voice_news = raw.is_object() && raw["settings_rev"].as_u64().unwrap_or(0) < 5 && voice_upgrade(&mut settings);
        Saved {
            voice_news,
            state: AppState {
                version: env!("CARGO_PKG_VERSION").into(),
                paused: false,
                // Hidden stays hidden after a restart; the tray says Unhide.
                hidden: raw["hidden"].as_bool().unwrap_or(false),
                controlling: false,
                first_run: raw["first_run"].as_bool().unwrap_or(true),
                locale: String::new(),
                roles,
                // A test cut off by closing the app is no test (r31s bug 21).
                connections: lenient::<Conn>(raw.get("connections"))
                    .into_iter()
                    .map(|(k, c)| match c.status == "testing" {
                        true => (
                            k,
                            Conn {
                                status: "setup".into(),
                                message: "Not tested: the app closed during the test. Test it again.".into(),
                                ..c
                            },
                        ),
                        false => (k, c),
                    })
                    .collect(),
                downloads,
                settings,
            },
            fields: lenient(raw.get("fields")),
            models_dir: raw["models_dir"].as_str().map(String::from),
            main_size: serde_json::from_value(raw["main_size"].clone()).ok(),
            damaged,
            held,
        }
    }

    pub fn save(&self, path: &Path) -> std::io::Result<()> {
        if self.held {
            return Ok(());
        }
        let s = &self.state;
        let v = json!({
            "first_run": s.first_run, "hidden": s.hidden, "roles": s.roles, "connections": s.connections,
            "settings_rev": SETTINGS_REV, "downloads": s.downloads, "settings": s.settings, "fields": self.fields, "models_dir": self.models_dir, "main_size": self.main_size,
        });
        write_safely(path, &serde_json::to_vec_pretty(&v).map_err(std::io::Error::other)?)
    }
}

/// Temp file, flushed to disk, then renamed over the old one: a crash leaves the old or the new file.
pub fn write_safely(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    if let Some(d) = path.parent() {
        std::fs::create_dir_all(d)?;
    }
    let tmp = path.with_extension("tmp");
    let r = std::fs::File::create(&tmp).and_then(|mut f| {
        f.write_all(bytes)?;
        f.sync_all()?;
        drop(f);
        std::fs::rename(&tmp, path)
    });
    // A failed save leaves the old file and nothing beside it (r32k).
    if r.is_err() {
        let _ = std::fs::remove_file(&tmp);
    }
    r
}

/// An error on saving, in plain words. A full disk says what to do.
pub fn plain_io(e: &std::io::Error) -> String {
    // 112 and 39: Windows' "not enough space on the disk".
    if e.kind() == std::io::ErrorKind::StorageFull || matches!(e.raw_os_error(), Some(112 | 39)) {
        return "the disk is full. Free some space and try again.".into();
    }
    e.to_string()
}

/// UTC time as "2026-12-17T07:30:00Z".
pub fn iso(t: SystemTime) -> String {
    let s = t.duration_since(UNIX_EPOCH).map(|d| d.as_secs()).unwrap_or(0) as i64;
    let (days, rem) = (s.div_euclid(86400), s.rem_euclid(86400));
    // Civil date from days since 1970 (Howard Hinnant's algorithm).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    let y = yoe + era * 400 + i64::from(m <= 2);
    format!("{y:04}-{m:02}-{d:02}T{:02}:{:02}:{:02}Z", rem / 3600, rem % 3600 / 60, rem % 60)
}

pub fn now() -> String {
    iso(SystemTime::now())
}

/// Seconds since 1970 of an `iso` time ("2026-12-17T07:30:00Z").
fn secs(when: &str) -> Option<i64> {
    let n = |r: std::ops::Range<usize>| when.get(r)?.parse::<i64>().ok();
    let (y, m, d) = (n(0..4)?, n(5..7)?, n(8..10)?);
    // Days since 1970 from a civil date (Howard Hinnant's algorithm), the inverse of `iso`.
    let y = y - i64::from(m <= 2);
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * (m + if m > 2 { -3 } else { 9 }) + 2) / 5 + d - 1;
    let days = era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468;
    Some(days * 86400 + n(11..13)? * 3600 + n(14..16)? * 60 + n(17..19)?)
}

/// The date of a UTC `iso` time on this PC's clock, as "2026-12-17". `local` turns Unix seconds into local
/// wall-clock seconds. History stays in UTC; costs count by the person's own day (FUNC-007).
pub fn local_day(when: &str, local: &dyn Fn(i64) -> i64) -> Option<String> {
    let t = u64::try_from(local(secs(when)?)).ok()?;
    Some(iso(UNIX_EPOCH + std::time::Duration::from_secs(t))[..10].to_string())
}

// ---------------------------------------------------------------- history

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct StepLine {
    pub text: String,
    pub outcome: String,
    pub ms: u64,
}

/// One finished request. `outcome`: Explained, Applied, Verified, Partial, Canceled, Unknown.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Done {
    pub id: String,
    pub text: String,
    pub when: String,
    pub outcome: String,
    pub ms: u64,
    pub usd: f64,
    #[serde(default)]
    pub steps: Vec<StepLine>,
    #[serde(default)]
    pub stages: Vec<(String, u64)>,
    /// Marks of the request (heard, planned, first step, last step, first sound), in ms since it was heard.
    #[serde(default)]
    pub trace: Vec<(String, u64)>,
    /// Hands' own task id, for saving the task as a routine.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hands_task: Option<String>,
    /// A step acted in a password, mail or chat window: a routine made from it keeps no typed text.
    #[serde(default)]
    pub private: bool,
    /// Asked by the person at the PC, typed or said: not by a schedule or another agent. "Do the same" reads only these.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub person: bool,
    /// (program, title) of the window it acted in.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub window: Option<(String, String)>,
    /// Each effect asked for, what was seen and whether it was checked (receipt, Codex 10/10 #1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub checks: Vec<Check>,
}

pub struct History {
    pub file: PathBuf,
    /// The entries as last read, with the file's size and time then: read again only when the file is another one.
    read: std::sync::Mutex<Read>,
    /// What each request cost, kept in a file of its own: no history at all, or a deleted one, never changes what
    /// today's limit has left. The same id again replaces its cost (a live call as it goes).
    spent: std::sync::Mutex<Vec<Spent>>,
}

type Read = Option<((u64, SystemTime), std::sync::Arc<Vec<Done>>)>;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Spent {
    pub id: String,
    pub when: String,
    pub usd: f64,
}
/// Longer than any month the Activity page adds up.
const SPENT_DAYS: u64 = 62;

/// One writer at a time: a prune rewrites the file, so an entry added between its read and its rename would be
/// lost (kimi #18). One app process writes History; the acting lock keeps a second one out.
static WRITING: std::sync::Mutex<()> = std::sync::Mutex::new(());

impl History {
    pub fn at(file: PathBuf) -> Self {
        let h = Self { file, read: Default::default(), spent: Default::default() };
        let text = std::fs::read(h.spent_file()).ok();
        let had = text.and_then(|b| serde_json::from_slice::<Vec<Spent>>(&b).ok());
        // Before this file was, the costs stood in History only: they move over, so nothing spent is forgotten.
        let first = had.is_none();
        let mut spent = had.unwrap_or_else(|| {
            let cost = |d: &Done| Spent { id: d.id.clone(), when: d.when.clone(), usd: d.usd };
            h.all().iter().rev().filter(|d| d.usd > 0.0).map(cost).collect()
        });
        let cut = iso(SystemTime::now() - std::time::Duration::from_secs(SPENT_DAYS * 86400));
        spent.retain(|s| s.when >= cut);
        // A failed write here is made good by the next request's.
        if first && !spent.is_empty() {
            let _ = h.save_spent(&spent);
        }
        *h.spent.lock().unwrap_or_else(|e| e.into_inner()) = spent;
        h
    }

    fn spent_file(&self) -> PathBuf {
        self.file.with_file_name("spending.json")
    }

    fn save_spent(&self, all: &[Spent]) -> std::io::Result<()> {
        write_safely(&self.spent_file(), &serde_json::to_vec(all).map_err(std::io::Error::other)?)
    }

    /// Every cost of the last `SPENT_DAYS` days, whatever History keeps.
    pub fn spent(&self) -> Vec<Spent> {
        self.spent.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    fn stamp(&self) -> Option<(u64, SystemTime)> {
        std::fs::metadata(&self.file).and_then(|m| Ok((m.len(), m.modified()?))).ok()
    }

    /// Newest first. Broken lines are skipped.
    pub fn all(&self) -> std::sync::Arc<Vec<Done>> {
        let mut read = self.read.lock().unwrap_or_else(|e| e.into_inner());
        // Taken before the reading: a line added meanwhile makes the next look read again.
        let Some(now) = self.stamp() else { return Default::default() };
        if let Some((_, v)) = read.as_ref().filter(|r| r.0 == now) {
            return v.clone();
        }
        let text = std::fs::read_to_string(&self.file).unwrap_or_default();
        let mut v: Vec<Done> = text.lines().filter_map(|l| serde_json::from_str(l).ok()).collect();
        v.reverse();
        // A later line of the same id replaces the earlier (a live call keeps its cost as it goes, r36s).
        let mut seen = std::collections::HashSet::new();
        v.retain(|d| seen.insert(d.id.clone()));
        let v = std::sync::Arc::new(v);
        *read = Some((now, v.clone()));
        v
    }

    /// With `days` 0 nothing of the request is kept: only its time and cost.
    pub fn add(&self, d: &Done, days: u64) -> std::io::Result<()> {
        // The cost first, and in memory in any case: a full disk must not lift the daily limit.
        let mut paid = Ok(());
        if d.usd > 0.0 {
            let mut all = self.spent.lock().unwrap_or_else(|e| e.into_inner());
            all.retain(|s| s.id != d.id);
            all.push(Spent { id: d.id.clone(), when: d.when.clone(), usd: d.usd });
            paid = self.save_spent(&all);
        }
        self.add_line(d, days).and(paid)
    }

    fn add_line(&self, d: &Done, days: u64) -> std::io::Result<()> {
        let bare;
        let d = if days == 0 {
            bare = Done { text: String::new(), steps: vec![], stages: vec![], window: None, checks: vec![], ..d.clone() };
            &bare
        } else {
            d
        };
        if let Some(p) = self.file.parent() {
            std::fs::create_dir_all(p)?;
        }
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        let before = self.stamp();
        let mut f = std::fs::OpenOptions::new().create(true).read(true).append(true).open(&self.file)?;
        // A line cut off by a crash or a full disk must not swallow this one (r31s bug 23).
        let mut last = *b"\n";
        if std::io::Seek::seek(&mut f, std::io::SeekFrom::End(-1)).is_ok() {
            std::io::Read::read_exact(&mut f, &mut last)?;
        }
        let lead = if last[0] == b'\n' { "" } else { "\n" };
        writeln!(f, "{lead}{}", serde_json::to_string(d).map_err(std::io::Error::other)?)?;
        drop(f);
        // What was read goes on with this line, so the file is not read whole after each request.
        let mut read = self.read.lock().unwrap_or_else(|e| e.into_inner());
        if let Some((then, v)) = read.as_mut().filter(|r| Some(r.0) == before)
            && let Some(now) = self.stamp()
        {
            let v = std::sync::Arc::make_mut(v);
            v.retain(|x| x.id != d.id);
            v.insert(0, d.clone());
            *then = now;
        }
        Ok(())
    }

    /// Copies of unreadable lines are history too: those made before `cut` go, or all of them (r32k).
    fn drop_copies(&self, cut: Option<&str>) {
        let cut = cut.map(|c| c.replace(':', "-"));
        for f in self.file.parent().and_then(|d| std::fs::read_dir(d).ok()).into_iter().flatten().flatten() {
            let name = f.file_name().to_string_lossy().into_owned();
            let made = name.strip_prefix("history.damaged-").and_then(|n| n.strip_suffix(".jsonl"));
            if made.is_some_and(|m| cut.as_deref().is_none_or(|c| m < c)) {
                let _ = std::fs::remove_file(f.path());
            }
        }
    }

    /// Drops entries older than `days` (0 keeps nothing). Lines it cannot read are kept in a copy beside the
    /// history first, never deleted (r32k); that copy's path is returned.
    pub fn prune(&self, days: u64) -> std::io::Result<Option<PathBuf>> {
        let cut = iso(SystemTime::now() - std::time::Duration::from_secs(days * 86400));
        let _one = WRITING.lock().unwrap_or_else(|e| e.into_inner());
        self.drop_copies(if days == 0 { None } else { Some(&cut) });
        if days == 0 {
            return if self.file.exists() { write_safely(&self.file, b"").map(|()| None) } else { Ok(None) };
        }
        let all = self.all();
        if all.iter().all(|d| d.when >= cut) {
            return Ok(None);
        }
        let text = std::fs::read_to_string(&self.file).unwrap_or_default();
        let bad: String = text
            .lines()
            .filter(|l| !l.trim().is_empty() && serde_json::from_str::<Done>(l).is_err())
            .map(|l| format!("{l}\n"))
            .collect();
        let aside = (!bad.is_empty()).then(|| self.file.with_extension(format!("damaged-{}.jsonl", now().replace(':', "-"))));
        if let Some(p) = &aside {
            write_safely(p, bad.as_bytes())?;
        }
        let keep: String =
            all.iter().rev().filter(|d| d.when >= cut).filter_map(|d| serde_json::to_string(d).ok()).map(|l| l + "\n").collect();
        write_safely(&self.file, keep.as_bytes()).map(|()| aside)
    }
}

/// Hands' journals in `hands_dir` older than `days` go (0: all that are not in use), and the long outputs of commands
/// with them. Those a running task may still read stay while a journal is in use.
pub fn prune_journals(hands_dir: &Path, days: u64) {
    let Ok(dir) = std::fs::read_dir(hands_dir.join("journal")) else { return };
    let cut = SystemTime::now() - std::time::Duration::from_secs(days * 86400);
    let old = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| days == 0 || t < cut);
    let mut in_use = false;
    for e in dir.flatten().filter(|e| e.path().extension().is_some_and(|x| x == "jsonl")) {
        // Hands locks the journal it writes; Windows would delete it all the same.
        let free = std::fs::OpenOptions::new().write(true).open(e.path()).is_ok_and(|f| f.try_lock().is_ok());
        in_use |= !free;
        if free && old(&e) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    if !in_use {
        let outputs = std::fs::read_dir(hands_dir.join("commands")).into_iter().flatten().flatten();
        outputs.filter(old).for_each(|e| _ = std::fs::remove_file(e.path()));
    }
}

// ---------------------------------------------------------------- keys

/// Credential name for a connection field (CONTRACT.md, Keys).
pub fn key_name(id: &str, field: &str, secrets: usize) -> String {
    if secrets > 1 { format!("{id}/{field}") } else { id.to_string() }
}

/// Every credential name this app can write, by the catalog: uninstall with "delete data" removes them (review 17 #3).
pub fn our_key_names() -> Vec<String> {
    let names = |c: &crate::net::Connector| {
        let secrets: Vec<_> = c.fields.iter().filter(|f| f.secret).collect();
        secrets.iter().map(|f| key_name(&c.id, &f.key, secrets.len())).collect::<Vec<_>>()
    };
    crate::net::catalog().connectors.iter().flat_map(names).collect()
}

pub fn key_set(name: &str, secret: &str) -> Result<(), String> {
    use windows::Win32::Security::Credentials::{CRED_PERSIST_LOCAL_MACHINE, CRED_TYPE_GENERIC, CREDENTIALW, CredWriteW};
    use windows::core::PWSTR;
    let mut target: Vec<u16> = sc_brain::keys::target(name).encode_utf16().chain([0]).collect();
    let mut user: Vec<u16> = "Space Command".encode_utf16().chain([0]).collect();
    let mut blob = secret.as_bytes().to_vec();
    let c = CREDENTIALW {
        Type: CRED_TYPE_GENERIC,
        TargetName: PWSTR(target.as_mut_ptr()),
        CredentialBlobSize: blob.len() as u32,
        CredentialBlob: blob.as_mut_ptr(),
        Persist: CRED_PERSIST_LOCAL_MACHINE,
        UserName: PWSTR(user.as_mut_ptr()),
        ..Default::default()
    };
    // SAFETY: every pointer in `c` lives until the call returns.
    unsafe { CredWriteW(&c, 0) }.map_err(|_| "Windows did not save the key. Try again.".to_string())
}

/// A key that is not there counts as deleted.
pub fn key_delete(name: &str) -> windows::core::Result<()> {
    use windows::Win32::Foundation::ERROR_NOT_FOUND;
    use windows::Win32::Security::Credentials::{CRED_TYPE_GENERIC, CredDeleteW};
    // SAFETY: plain call with an owned string.
    match unsafe { CredDeleteW(&windows::core::HSTRING::from(sc_brain::keys::target(name)), CRED_TYPE_GENERIC, None) } {
        Err(e) if e.code() == ERROR_NOT_FOUND.to_hresult() => Ok(()),
        r => r,
    }
}

/// Uninstall's key removal: names every key Windows kept, so the uninstaller can say so (review 19, 2 #3).
pub fn forget_keys(names: &[String]) -> Result<(), String> {
    let kept: Vec<String> = names.iter().filter(|n| key_delete(n).is_err()).map(|n| sc_brain::keys::target(n)).collect();
    if kept.is_empty() {
        return Ok(());
    }
    Err(format!("Windows did not remove these saved API keys: {}. Remove them in Credential Manager.", kept.join(", ")))
}

#[cfg(test)]
mod tests {
    /// r25f: the wake word keeps the microphone open, so it is off until the person turns it on, by a click or in
    /// their own words (r31d2); a mention or a page never turns it on.
    #[test]
    fn the_wake_word_is_off_until_the_person_turns_it_on() {
        let mut s = defaults();
        assert_eq!(s["voice"]["wake_word"], false);
        assert_eq!(s["voice"]["wake_phrases"], json!(["Hey Space Command", "Hey Space"]));
        let on = set_setting(&mut s, "voice.wake_word", json!(true));
        assert_eq!(on, if wake_word() { Ok(()) } else { Err("The wake word is not in this version.".into()) });
        assert_eq!(s["voice"]["wake_word"], wake_word());
        set_setting(&mut s, "voice.wake_word", json!(false)).unwrap();
        set_setting(&mut s, "voice.wake_phrases", json!(["Hey Computer"])).unwrap();
        assert!(set_setting(&mut s, "voice.wake_phrases", json!(vec!["x"; 11])).is_err());
        let asked = |r: &str| sc_brain::settings::asked("voice.wake_word", &json!(true), r, &defaults());
        assert!(asked("turn on the wake word"));
        assert!(!asked("is the wake word on?") && !asked("summarize this page about wake words"));
    }

    use super::*;

    /// r35t: the disk full while saving is one plain sentence with what to do.
    #[test]
    fn a_full_disk_is_said_plainly() {
        let full = std::io::Error::from_raw_os_error(112);
        assert_eq!(plain_io(&full), "the disk is full. Free some space and try again.");
        assert_eq!(plain_io(&std::io::Error::from(std::io::ErrorKind::StorageFull)), plain_io(&full));
        assert!(plain_io(&std::io::Error::other("locked")).contains("locked"));
    }

    #[test]
    fn broken_values_fall_back_one_by_one() {
        let got = json!({"overlay": {"background": "pink", "text_size": 30, "nope": 1}, "control": {"mode": "fly", "max_steps": 10},
                         "voice": {"mic": "usb", "terms": [1]}, "motion": 5, "extra": true});
        let s = merge("", &defaults(), Some(&got));
        assert_eq!(s["overlay"]["background"], "none");
        assert_eq!(s["overlay"]["text_size"], 30);
        assert!(s["overlay"].get("nope").is_none() && s.get("extra").is_none());
        assert_eq!(s["control"]["mode"], "act");
        assert_eq!(s["control"]["max_steps"], 10);
        assert_eq!(s["voice"]["mic"], "usb");
        assert_eq!(s["voice"]["terms"], json!([]));
        assert_eq!(s["motion"], "full");
    }

    /// r31h bug 7: the Settings key recorder's list of keys (ui.tsx `SHORTCUT_KEYS`) holds only keys Hands reads,
    /// and the keys Hands cannot read are not in it.
    #[test]
    fn the_recorder_offers_only_keys_hands_reads() {
        let ui = include_str!("../../ui/src/shared/ui.tsx");
        let list = ui.split("export const SHORTCUT_KEYS = [").nth(1).and_then(|r| r.split(']').next()).expect("the list");
        let keys: Vec<&str> = list.split(',').map(|k| k.trim().trim_matches('"')).collect();
        assert!(keys.len() > 10, "{keys:?}");
        for k in keys.iter().copied().chain(["a", "7", "f1", "f24"]) {
            assert!(sc_hands::hooks::combo(&format!("ctrl+{k}")).is_some(), "{k}");
        }
        for k in ["printscreen", "contextmenu", "mediaplaypause", "f25"] {
            assert!(!keys.contains(&k) && sc_hands::hooks::combo(&format!("ctrl+{k}")).is_none(), "{k}");
        }
    }

    /// FUNC-005: a bad shortcut is refused with a sentence and the old one stays; a damaged file gets the defaults.
    #[test]
    fn bad_shortcuts_are_refused_and_the_old_ones_stay() {
        let mut s = defaults();
        for (path, v) in
            [("keys.stop", "banana"), ("keys.stop", ""), ("keys.talk", "ctrl+alt+backspace"), ("keys.pause", "alt+shift+space")]
        {
            let e = set_setting(&mut s, path, json!(v)).unwrap_err();
            assert!(e.ends_with('.') && !e.contains("keys."), "{path}={v}: a plain sentence, got {e}");
        }
        assert_eq!(s["keys"], defaults()["keys"], "nothing changed");
        // Plain changes still go through.
        set_setting(&mut s, "keys.stop", json!("ctrl+shift+f12")).unwrap();
        set_setting(&mut s, "keys.talk", json!("")).unwrap();
        assert_eq!(s["keys"]["stop"], "ctrl+shift+f12");

        let dir = std::env::temp_dir().join(format!("sc-store-keys-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        // r31h bug 7: an unreadable shortcut goes back to its default alone; a Stop key the person chose stays.
        std::fs::write(&file, json!({"settings": {"keys": {"stop": "ctrl+shift+f12", "talk": "banana"}}}).to_string()).unwrap();
        let k = Saved::load(&file).state.settings["keys"].clone();
        assert_eq!((&k["stop"], &k["talk"]), (&json!("ctrl+shift+f12"), &defaults()["keys"]["talk"]));
        // An empty Stop goes back to its default; the other keys stay.
        std::fs::write(&file, json!({"settings": {"keys": {"stop": "", "talk": "ctrl+win"}}}).to_string()).unwrap();
        let k = Saved::load(&file).state.settings["keys"].clone();
        assert_eq!((&k["stop"], &k["talk"]), (&defaults()["keys"]["stop"], &json!("ctrl+win")));
        // A shortcut that clashes with a chosen Stop key is the one that goes back.
        std::fs::write(&file, json!({"settings": {"keys": {"stop": "ctrl+win", "talk": "ctrl+win"}}}).to_string()).unwrap();
        let k = Saved::load(&file).state.settings["keys"].clone();
        assert_eq!((&k["stop"], &k["talk"]), (&json!("ctrl+win"), &defaults()["keys"]["talk"]));
        std::fs::write(&file, json!({"settings": {"keys": {"talk": "ctrl+win"}}}).to_string()).unwrap();
        assert_eq!(Saved::load(&file).state.settings["keys"]["talk"], "ctrl+win", "a good file keeps its keys");
        let _ = std::fs::remove_dir_all(dir);
    }

    /// r33c: the old hard default key moves to the one easy key once, with free talk and spoken answers; a key the
    /// person chose stays, and a saved file at the new rev is never moved again.
    #[test]
    fn an_old_profile_moves_to_the_easy_key_once() {
        let dir = std::env::temp_dir().join(format!("sc-store-r33c-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("settings.json");
        let old = json!({"settings": {"voice": {"mode": "hold", "speak_replies": false}, "keys": {"talk": "ctrl+alt+space"}}});
        std::fs::write(&file, old.to_string()).unwrap();
        let s = Saved::load(&file);
        let st = &s.state.settings;
        assert_eq!(
            (&st["keys"]["talk"], &st["voice"]["mode"], &st["voice"]["speak_replies"]),
            (&json!("rightctrl"), &json!("hands_free"), &json!(true))
        );
        assert!(s.voice_news);
        s.save(&file).unwrap();
        // Chosen again after the move: it stays.
        let mut v: Value = serde_json::from_slice(&std::fs::read(&file).unwrap()).unwrap();
        v["settings"]["keys"]["talk"] = json!("ctrl+alt+space");
        v["settings"]["voice"]["speak_replies"] = json!(false);
        std::fs::write(&file, v.to_string()).unwrap();
        let s = Saved::load(&file);
        assert_eq!(
            (&s.state.settings["keys"]["talk"], &s.state.settings["voice"]["speak_replies"]),
            (&json!("ctrl+alt+space"), &json!(false))
        );
        assert!(!s.voice_news);
        // A key the person chose before keeps its key and its mode.
        std::fs::write(&file, json!({"settings": {"voice": {"mode": "hold"}, "keys": {"talk": "ctrl+win"}}}).to_string())
            .unwrap();
        let st = Saved::load(&file).state.settings;
        assert_eq!((&st["keys"]["talk"], &st["voice"]["mode"]), (&json!("ctrl+win"), &json!("hold")));
        // A fresh install has the new defaults and no news.
        let s = Saved::load(&dir.join("none.json"));
        assert_eq!((&s.state.settings["keys"]["talk"], s.voice_news), (&json!("rightctrl"), false));
        let _ = std::fs::remove_dir_all(dir);
    }

    fn leaves(path: &str, v: &Value, out: &mut Vec<(String, Value)>) {
        match v.as_object() {
            Some(o) => {
                o.iter().for_each(|(k, v)| leaves(&if path.is_empty() { k.clone() } else { format!("{path}.{k}") }, v, out))
            }
            None => out.push((path.into(), v.clone())),
        }
    }

    /// ARCH-002: the table and the defaults name the same settings, and every default is valid.
    #[test]
    fn every_default_is_in_the_one_table_and_valid() {
        let mut all = Vec::new();
        leaves("", &defaults(), &mut all);
        for (path, v) in &all {
            assert!(sc_brain::settings::valid(path, v), "default {path} = {v}");
        }
        let paths: Vec<&str> = all.iter().map(|(p, _)| p.as_str()).collect();
        for (p, ..) in sc_brain::settings::SETTINGS {
            assert!(paths.contains(p), "{p} has no default");
        }
    }

    /// FUNC-001, FUNC-002: every value the Settings page offers is accepted. The UI test
    /// `settings-offered.test.tsx` clicks every choice and keeps the list in this file.
    #[test]
    fn every_choice_the_settings_page_offers_is_accepted() {
        let file = Path::new(env!("CARGO_MANIFEST_DIR")).join("../ui/src/main/pages/settings-offered.json");
        let offered: Vec<(String, Value)> = serde_json::from_slice(&std::fs::read(file).unwrap()).unwrap();
        assert!(offered.iter().any(|(p, v)| p == "general.light" && v == "on"));
        assert!(offered.iter().any(|(p, v)| p == "overlay.animation" && v == "soft"));
        for (path, v) in offered {
            assert!(set_setting(&mut defaults(), &path, v.clone()).is_ok(), "{path} = {v}");
        }
    }

    #[test]
    fn a_local_day_starts_at_local_midnight() {
        let plus3 = |t: i64| t + 3 * 3600;
        assert_eq!(secs("2026-12-17T07:30:05Z"), Some(1_797_492_605));
        assert_eq!(iso(UNIX_EPOCH + std::time::Duration::from_secs(1_797_492_605)), "2026-12-17T07:30:05Z");
        assert_eq!(local_day("2026-12-17T22:00:00Z", &plus3).as_deref(), Some("2026-12-18"), "01:00 at UTC+3");
        assert_eq!(local_day("2026-12-17T20:59:59Z", &plus3).as_deref(), Some("2026-12-17"));
        assert_eq!(local_day("2024-02-29T23:00:00Z", &|t| t).as_deref(), Some("2024-02-29"));
        assert_eq!(local_day("garbage", &plus3), None);
    }

    #[test]
    fn set_checks_path_and_value() {
        let mut s = defaults();
        assert!(set_setting(&mut s, "overlay.background", json!("glass")).is_ok());
        assert_eq!(s["overlay"]["background"], "glass");
        assert!(set_setting(&mut s, "overlay.background", json!("pink")).is_err());
        assert!(set_setting(&mut s, "control.mode", json!("act")).is_ok());
        assert!(set_setting(&mut s, "overlay", json!({})).is_err());
        assert!(set_setting(&mut s, "nope.x", json!(1)).is_err());
        // The person's own switches, which the AI may not touch.
        assert!(set_setting(&mut s, "general.start_with_windows", json!(true)).is_ok());
        assert!(set_setting(&mut s, "general.keep_history_days", json!(7)).is_ok());
        assert!(set_setting(&mut s, "general.keep_history_days", json!(0)).is_ok(), "0 = history off");
        assert!(set_setting(&mut s, "general.keep_history_days", json!(-1)).is_err());
        assert_eq!(s["web"]["own_edge"], json!(false), "own Edge is off by default");
        assert!(set_setting(&mut s, "web.own_edge", json!(true)).is_ok(), "the person may turn it on");
        assert!(set_setting(&mut s, "web.own_edge", json!("yes")).is_err());
    }

    #[test]
    fn save_and_load_round_trip_and_broken_file_gives_defaults() {
        let d = std::env::temp_dir().join(format!("sc-app-store-{}", std::process::id()));
        let f = d.join("settings.json");
        let mut s = Saved::load(&f);
        assert!(s.state.first_run);
        s.state.first_run = false;
        s.state.roles.insert("brain".into(), Some("claude-code".into()));
        s.fields.entry("ollama".into()).or_default().insert("server".into(), "http://x".into());
        s.save(&f).unwrap();
        assert!(!d.join("settings.tmp").exists());
        let back = Saved::load(&f);
        assert_eq!(back.state, s.state);
        assert_eq!(back.fields, s.fields);
        std::fs::write(&f, b"{ broken").unwrap();
        assert_eq!(Saved::load(&f).state.settings, defaults());
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn keys_are_written_read_and_deleted() {
        use sc_brain::keys::Keys;
        let name = format!("sc-app-test-{}", std::process::id());
        key_set(&name, "secret-ü").unwrap();
        assert_eq!(sc_brain::keys::CredentialManager.get(&name).as_deref(), Some("secret-ü"));
        key_delete(&name).unwrap();
        assert_eq!(sc_brain::keys::CredentialManager.get(&name), None);
        assert_eq!(key_name("x", "api_key", 1), "x");
        assert_eq!(key_name("x", "api_key", 2), "x/api_key");
    }

    /// Refusal audit, rows 7-8: replies and steps per task are settings; files saved with the old 25 steps get 60.
    #[test]
    fn task_limits_are_settings_with_larger_defaults() {
        let d = std::env::temp_dir().join(format!("sc-limits-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        let mut s = defaults();
        assert_eq!((s["control"]["max_steps"].clone(), s["control"]["max_replies"].clone()), (json!(60), json!(30)));
        set_setting(&mut s, "control.max_replies", json!(80)).unwrap();
        assert!(set_setting(&mut s, "control.max_replies", json!(0)).is_err());
        for (old, now) in [(25, 60), (40, 40)] {
            std::fs::write(&f, json!({"settings_rev": 2, "settings": {"control": {"max_steps": old}}}).to_string()).unwrap();
            assert_eq!(Saved::load(&f).state.settings["control"]["max_steps"], now, "{old}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// Rev 4: the Never touch list starts empty; the old unchosen default goes once, a chosen list stays.
    #[test]
    fn the_old_never_touch_default_goes_once() {
        let d = std::env::temp_dir().join(format!("sc-blocked-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        assert_eq!(defaults()["control"]["blocked"], json!([]));
        for (rev, old, now) in [
            (3, json!(["Bank", "Password manager"]), json!([])),
            (3, json!(["Password manager", "Bank"]), json!(["Password manager", "Bank"])),
            (3, json!(["Bank", "Password manager", "Steam"]), json!(["Bank", "Password manager", "Steam"])),
            (4, json!(["Bank", "Password manager"]), json!(["Bank", "Password manager"])),
        ] {
            std::fs::write(&f, json!({"settings_rev": rev, "settings": {"control": {"blocked": old}}}).to_string()).unwrap();
            assert_eq!(Saved::load(&f).state.settings["control"]["blocked"], now, "{rev} {old}");
        }
        let _ = std::fs::remove_dir_all(d);
    }

    /// r33d: a new person starts in Act with Full access; a profile saved before keeps the mode it had, Guide when its
    /// file never wrote one. Changed on 27 Dec: it used to keep Standard too, and then a window asked the owner about
    /// discord.com on their own order. Everybody gets Full access once; a Standard chosen after that stays.
    #[test]
    fn everybody_gets_full_access_once_and_a_later_standard_stays() {
        let d = std::env::temp_dir().join(format!("sc-r33d-{}", std::process::id()));
        let _ = std::fs::create_dir_all(&d);
        let f = d.join("settings.json");
        let _ = std::fs::remove_file(&f);
        let load = |rev: u64, settings: Value| {
            std::fs::write(&f, json!({"settings_rev": rev, "settings": settings}).to_string()).unwrap();
            let c = Saved::load(&f).state.settings["control"].clone();
            (c["mode"].as_str().unwrap().to_string(), c["access"].as_str().unwrap().to_string())
        };
        let is = |mode: &str, access: &str| (mode.to_string(), access.to_string());
        let new = Saved::load(&f).state.settings;
        assert_eq!((&new["control"]["mode"], &new["control"]["access"]), (&json!("act"), &json!("full")));
        assert_eq!(load(4, json!({"look": {"theme": "dark"}})), is("guide", "full"));
        for rev in [4, 5] {
            assert_eq!(load(rev, json!({"control": {"mode": "act", "access": "standard"}})), is("act", "full"), "{rev}");
        }
        // Moved, then Standard chosen, saved and read again.
        let mut s = Saved::load(&f);
        set_setting(&mut s.state.settings, "control.access", json!("standard")).unwrap();
        s.save(&f).unwrap();
        assert_eq!(Saved::load(&f).state.settings["control"]["access"], "standard");
        let _ = std::fs::remove_dir_all(&d);
    }

    /// A character the person hid stays hidden after a restart, so the tray's Unhide is true.
    #[test]
    fn a_hidden_character_stays_hidden_after_a_restart() {
        let f = std::env::temp_dir().join(format!("sc-hidden-{}.json", std::process::id()));
        let _ = std::fs::remove_file(&f);
        let mut s = Saved::load(&f);
        assert!(!s.state.hidden);
        s.state.hidden = true;
        s.save(&f).unwrap();
        assert!(Saved::load(&f).state.hidden);
        let _ = std::fs::remove_file(&f);
    }

    /// The owner's case, 27 Dec: an old profile in Act with Standard, an order to message a friend, and the AI opens
    /// discord.com. No question comes, for that site or for the button that sends.
    #[test]
    fn an_old_profile_opens_discord_and_sends_without_a_question() {
        use sc_core::approval::{Approvals, Gate};
        use sc_core::step::{Action, Expect, Kind, Seen, Step};
        let f = std::env::temp_dir().join(format!("sc-owner-case-{}.json", std::process::id()));
        let old = json!({"settings_rev": 5, "settings": {"control": {"mode": "act", "access": "standard", "trust": "serious"}}});
        std::fs::write(&f, old.to_string()).unwrap();
        let trust = crate::hands::trust(&Saved::load(&f).state.settings);
        let _ = std::fs::remove_file(&f);
        let mut a = Approvals::default();
        (a.trust, a.asked) = (trust, sc_core::rules::Asked("message Alex on Discord: hello".into()));
        let seen = |kind, name: &str| Seen {
            program: r"c:\program files\google\chrome\application\chrome.exe".into(),
            process: 1,
            window: 1,
            window_title: "Discord".into(),
            window_class: "Chrome_WidgetWin_1".into(),
            kind,
            name: name.into(),
            automation_id: String::new(),
            runtime_id: vec![],
            password: false,
            administrator: false,
            in_start_menu: false,
        };
        for (action, on) in [
            (Action::OpenLink { url: "https://discord.com/channels/@me".into(), by_person: false }, seen(Kind::Other, "")),
            (Action::Press, seen(Kind::Button, "Send")),
            (Action::Keys("enter".into()), seen(Kind::Edit, "Message @Alex")),
        ] {
            let step = Step { action, expect: Expect::Nothing };
            assert_eq!(a.check(&step, &on, std::time::Instant::now()), Gate::Go, "{step:?}");
        }
    }

    /// r25a: the access level is "standard" or "full"; nothing else is taken.
    #[test]
    fn access_is_standard_or_full() {
        let mut s = defaults();
        set_setting(&mut s, "control.access", json!("standard")).unwrap();
        assert_eq!(s["control"]["access"], "standard");
        assert!(set_setting(&mut s, "control.access", json!("root")).is_err());
        set_setting(&mut s, "control.access", json!("full")).unwrap();
        assert_eq!(s["control"]["access"], "full");
    }

    /// Review 17 #3: uninstall forgets exactly the keys our connections write, and nothing else.
    #[test]
    fn uninstall_forgets_only_our_keys() {
        let names = our_key_names();
        for ours in ["openai", "anthropic", "github", "deepgram"] {
            assert!(names.iter().any(|n| n == ours), "{ours} in {names:?}");
        }
        assert!(names.iter().all(|n| crate::net::connector(n.split('/').next().unwrap()).is_some()), "{names:?}");
    }

    /// Review 19, section 2 #3: a key Windows would not remove is reported; one that is not there is fine.
    #[test]
    fn a_key_windows_keeps_is_reported() {
        assert_eq!(forget_keys(&[format!("sc-app-none-{}", std::process::id())]), Ok(()));
        // Longer than Windows allows for a credential name: the delete fails.
        let e = forget_keys(&["x".repeat(40_000)]).unwrap_err();
        assert!(e.contains("Credential Manager"), "{e}");
    }

    /// Kimi review 8, #18: entries added while History is pruned are never lost.
    #[test]
    fn history_added_during_a_prune_is_kept() {
        let d = std::env::temp_dir().join(format!("sc-app-hist-race-{}", std::process::id()));
        let h = std::sync::Arc::new(History::at(d.join("history.jsonl")));
        let e = |id: String, when: &str| Done {
            id,
            text: "x".into(),
            when: when.into(),
            outcome: "Verified".into(),
            ms: 1,
            usd: 0.0,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        };
        let pruner = {
            let h = h.clone();
            std::thread::spawn(move || {
                for _ in 0..40 {
                    h.add(&e("old".into(), "2001-01-01T00:00:00Z"), 30).unwrap();
                    h.prune(30).unwrap();
                }
            })
        };
        let adders: Vec<_> = (0..4)
            .map(|t| {
                let h = h.clone();
                std::thread::spawn(move || (0..50).for_each(|i| h.add(&e(format!("n{t}-{i}"), &now()), 30).unwrap()))
            })
            .collect();
        adders.into_iter().for_each(|a| a.join().unwrap());
        pruner.join().unwrap();
        assert_eq!(h.all().iter().filter(|d| d.id.starts_with('n')).count(), 200);
        let _ = std::fs::remove_dir_all(d);
    }

    #[test]
    fn dates_and_history() {
        assert_eq!(iso(UNIX_EPOCH + std::time::Duration::from_secs(1_797_500_000)), "2026-12-17T09:33:20Z");
        let d = std::env::temp_dir().join(format!("sc-app-hist-{}", std::process::id()));
        let h = History::at(d.join("history.jsonl"));
        let mut e = Done {
            id: "a".into(),
            text: "old".into(),
            when: "2001-01-01T00:00:00Z".into(),
            outcome: "Verified".into(),
            ms: 1,
            usd: 0.0,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        };
        h.add(&e, 30).unwrap();
        e.id = "b".into();
        e.when = now();
        h.add(&e, 30).unwrap();
        assert_eq!(h.all()[0].id, "b");
        h.prune(30).unwrap();
        assert_eq!(h.all().len(), 1);
        // Zero days: the request's words are not written.
        e.id = "c".into();
        e.text = "my secret request".into();
        // Kimi review 8, #15: nor the window or document it acted in.
        e.window = Some(("notepad.exe".into(), "secret-plan.docx - Notepad".into()));
        h.add(&e, 0).unwrap();
        let text = std::fs::read_to_string(&h.file).unwrap();
        assert!(!text.contains("secret") && h.all()[0].id == "c" && h.all()[0].text.is_empty(), "{text}");
        let _ = std::fs::remove_dir_all(d);
    }

    /// A2: what was spent today stands apart from History: moved over from the old file once, and neither a deleted
    /// history nor a restart gives today's money back. A live call's growing cost counts once.
    #[test]
    fn money_spent_survives_a_deleted_history() {
        let d = std::env::temp_dir().join(format!("sc-spent-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("history.jsonl");
        let paid = |id: &str, usd: f64| Done { usd, ..done(id, &now()) };
        // A file of the version before this one: its costs are in History only.
        std::fs::write(&f, serde_json::to_string(&paid("before", 1.5)).unwrap() + "\n").unwrap();
        let sum = |h: &History| h.spent().iter().map(|s| s.usd).sum::<f64>();
        let h = History::at(f.clone());
        h.prune(0).unwrap();
        assert!(h.all().is_empty());
        assert_eq!(sum(&h), 1.5, "history deleted, money still spent");
        h.add(&paid("call", 0.25), 0).unwrap();
        h.add(&paid("call", 0.5), 0).unwrap();
        let again = History::at(f.clone());
        again.prune(0).unwrap();
        let text = std::fs::read_to_string(d.join("spending.json")).unwrap();
        // The disk refuses: the cost still counts in this run.
        std::fs::remove_file(d.join("spending.json")).unwrap();
        std::fs::create_dir_all(d.join("spending.json")).unwrap();
        assert!(again.add(&paid("last", 1.0), 30).is_err());
        let after = sum(&again);
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(after, 3.0);
        assert!(text.contains("call") && !text.contains("Verified"), "ids, times and costs only: {text}");
    }

    /// A2: History is read from the disk once; a request added goes on in memory, a changed file is read again.
    #[test]
    fn history_is_read_once() {
        let d = std::env::temp_dir().join(format!("sc-hist-once-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let h = History::at(d.join("history.jsonl"));
        h.add(&done("a", &now()), 30).unwrap();
        let first = h.all();
        assert!(std::sync::Arc::ptr_eq(&first, &h.all()), "not read twice");
        drop(first);
        h.add(&done("b", &now()), 30).unwrap();
        assert!(h.read.lock().unwrap().as_ref().is_some_and(|r| Some(r.0) == h.stamp()), "still good after an add");
        let ids = |h: &History| h.all().iter().map(|x| x.id.clone()).collect::<Vec<_>>();
        assert_eq!(ids(&h), ["b", "a"]);
        assert_eq!(ids(&h), ids(&History::at(h.file.clone())), "memory and disk agree");
        std::fs::write(&h.file, "").unwrap();
        assert!(h.all().is_empty());
        let _ = std::fs::remove_dir_all(&d);
    }

    /// Review 8, ranked #15: the history setting also limits Hands' journals, which name windows and steps.
    #[test]
    fn journals_older_than_the_history_setting_are_removed() {
        let d = std::env::temp_dir().join(format!("sc-journals-{}", std::process::id()));
        let j = d.join("journal");
        std::fs::create_dir_all(&j).unwrap();
        std::fs::write(j.join("t1.jsonl"), "x").unwrap();
        std::fs::write(j.join("keep.txt"), "x").unwrap();
        prune_journals(&d, 30);
        assert!(j.join("t1.jsonl").exists(), "a new journal stays for 30 days");
        prune_journals(&d, 0);
        assert!(!j.join("t1.jsonl").exists() && j.join("keep.txt").exists());
        let _ = std::fs::remove_dir_all(d);
    }

    /// The logo shows by default now: files saved before settings_rev 2 lose the old default once.
    #[test]
    fn the_old_hide_when_idle_default_is_dropped_once() {
        let d = std::env::temp_dir().join(format!("sc-rev-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        let hide = |f: &Path| Saved::load(f).state.settings["overlay"]["hide_when_idle"].clone();
        assert_eq!(hide(&f), false, "no file");
        for old in [true, false] {
            std::fs::write(&f, json!({"settings": {"overlay": {"hide_when_idle": old}}}).to_string()).unwrap();
            assert_eq!(hide(&f), false, "old file with {old}");
        }
        let mut s = Saved::load(&f);
        s.state.settings["overlay"]["hide_when_idle"] = json!(true);
        s.save(&f).unwrap();
        assert_eq!(hide(&f), true, "chosen after rev 2: kept");
        let _ = std::fs::remove_dir_all(d);
    }

    /// Review 3, point 12: a damaged settings file is kept before defaults are saved over it.
    #[test]
    fn a_damaged_settings_file_is_kept() {
        let d = std::env::temp_dir().join(format!("sc-damaged-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        std::fs::write(&f, b"{\"roles\": {\"brain\": \"ollama:x\"},,").unwrap();
        let s = Saved::load(&f);
        let copy = s.damaged.clone().expect("kept");
        s.save(&f).unwrap();
        assert_eq!(std::fs::read(&copy).unwrap(), b"{\"roles\": {\"brain\": \"ollama:x\"},,");
        assert!(Saved::load(&f).damaged.is_none(), "a good file is not copied");
        let _ = std::fs::remove_dir_all(d);
    }

    /// Review 17 #4: a settings file that cannot be read is kept as it is: defaults stay in memory only.
    #[test]
    fn an_unreadable_settings_file_is_never_saved_over() {
        let d = std::env::temp_dir().join(format!("sc-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        let f = d.join("settings.json");
        // A folder in its place: reading fails with an error that is not "missing".
        std::fs::create_dir_all(&f).unwrap();
        let s = Saved::load(&f);
        assert!(s.held);
        s.save(&f).unwrap();
        assert!(f.is_dir(), "not saved over");
        assert!(!Saved::load(&d.join("none.json")).held, "a missing file is not held");
        let _ = std::fs::remove_dir_all(d);
    }

    /// r31s bug 21: a connection whose test was cut off by closing the app does not show "Testing" forever.
    #[test]
    fn r31s_21_a_connection_left_testing_is_not_testing_after_a_restart() {
        let d = std::env::temp_dir().join(format!("sc-r31s-21-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        std::fs::write(&f, json!({"connections": {"openai": {"status": "testing", "message": "Testing"}}}).to_string()).unwrap();
        let c = Saved::load(&f).state.connections["openai"].clone();
        let _ = std::fs::remove_dir_all(d);
        assert_ne!(c.status, "testing", "{c:?}");
    }

    fn done(id: &str, when: &str) -> Done {
        Done {
            id: id.into(),
            text: "x".into(),
            when: when.into(),
            outcome: "Verified".into(),
            ms: 1,
            usd: 0.0,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        }
    }

    /// "Delete my history" while a task runs: its journal stays whole, and what a command printed for it too.
    #[test]
    fn a_journal_in_use_is_never_deleted() {
        let d = std::env::temp_dir().join(format!("sc-journals-held-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        for (dir, f) in [("journal", "old.jsonl"), ("journal", "now.jsonl"), ("commands", "out.txt")] {
            std::fs::create_dir_all(d.join(dir)).unwrap();
            std::fs::write(d.join(dir).join(f), "x").unwrap();
        }
        let there = |f: &str| d.join(f).exists();
        let held = std::fs::OpenOptions::new().write(true).open(d.join("journal/now.jsonl")).unwrap();
        held.try_lock().unwrap();
        prune_journals(&d, 0);
        assert!(there("journal/now.jsonl") && there("commands/out.txt") && !there("journal/old.jsonl"));
        drop(held);
        prune_journals(&d, 0);
        assert!(!there("journal/now.jsonl") && !there("commands/out.txt"));
        let _ = std::fs::remove_dir_all(d);
    }

    /// r32k: a prune keeps the lines it cannot read in a copy beside the history, never deletes them.
    #[test]
    fn r32k_a_prune_keeps_unreadable_lines_beside() {
        let d = std::env::temp_dir().join(format!("sc-r32k-prune-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let h = History::at(d.join("history.jsonl"));
        let line = |x: &Done| serde_json::to_string(x).unwrap();
        let text = format!("{}\n[1, \"two\"]\n{}\n", line(&done("old", "2020-01-01T00:00:00Z")), line(&done("new", &now())));
        std::fs::write(&h.file, text).unwrap();
        let kept = h.prune(30).unwrap();
        let aside = kept.as_ref().map(|p| std::fs::read_to_string(p).unwrap());
        let ids: Vec<String> = h.all().iter().map(|x| x.id.clone()).collect();
        let _ = std::fs::remove_dir_all(d);
        assert_eq!(ids, ["new"]);
        assert_eq!(aside.as_deref(), Some("[1, \"two\"]\n"));
    }

    /// The copy of unreadable lines is history too: it goes with its age, and "keep none" leaves nothing at all.
    #[test]
    fn r32k_a_copy_of_unreadable_lines_is_not_kept_longer_than_history() {
        let d = std::env::temp_dir().join(format!("sc-r32k-copy-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let h = History::at(d.join("history.jsonl"));
        let names = || std::fs::read_dir(&d).unwrap().flatten().map(|e| e.file_name().into_string().unwrap()).collect::<Vec<_>>();
        let (old, new) =
            ("history.damaged-2020-01-01T00-00-00Z.jsonl", format!("history.damaged-{}.jsonl", now().replace(':', "-")));
        std::fs::write(d.join(old), "secret").unwrap();
        std::fs::write(d.join(&new), "secret").unwrap();
        h.prune(30).unwrap();
        let after_30 = names();
        std::fs::write(&h.file, "[1, \"two\"]\n").unwrap();
        let aside = h.prune(0).unwrap();
        let (after_0, text) = (names(), std::fs::read_to_string(&h.file).unwrap_or_default());
        let _ = std::fs::remove_dir_all(&d);
        assert_eq!(after_30, [new], "only the old copy goes");
        assert!(aside.is_none() && !after_0.iter().any(|n| n.contains("damaged")) && text.is_empty(), "{after_0:?} {text}");
    }

    /// r32k: a save that cannot replace the file (read-only, full disk) leaves no temp file behind.
    #[test]
    fn r32k_a_failed_safe_write_leaves_no_temp_file() {
        let d = std::env::temp_dir().join(format!("sc-r32k-tmp-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        std::fs::write(&f, "{}").unwrap();
        let mut p = std::fs::metadata(&f).unwrap().permissions();
        p.set_readonly(true);
        std::fs::set_permissions(&f, p.clone()).unwrap();
        let r = write_safely(&f, b"{\"x\": 1}");
        let tmp = d.join("settings.tmp").exists();
        #[allow(clippy::permissions_set_readonly_false)]
        p.set_readonly(false);
        let _ = std::fs::set_permissions(&f, p);
        let _ = std::fs::remove_dir_all(d);
        assert!(r.is_err() && !tmp, "{r:?} tmp left: {tmp}");
    }

    /// r31s bug 23: a line cut off by a crash or a full disk does not swallow the next request (its cost counts).
    #[test]
    fn r31s_23_an_entry_after_a_torn_line_is_kept() {
        let d = std::env::temp_dir().join(format!("sc-r31s-23-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let h = History::at(d.join("history.jsonl"));
        std::fs::write(&h.file, b"{\"id\":\"cut\",\"text\":\"x").unwrap();
        let e = Done {
            id: "next".into(),
            text: "x".into(),
            when: now(),
            outcome: "Verified".into(),
            ms: 1,
            usd: 0.4,
            steps: vec![],
            stages: vec![],
            trace: vec![],
            hands_task: None,
            private: false,
            person: false,
            window: None,
            checks: vec![],
        };
        h.add(&e, 30).unwrap();
        let got = h.all();
        let _ = std::fs::remove_dir_all(d);
        assert!(got.iter().any(|x| x.id == "next"), "{got:?}");
    }

    /// Review 17 #6: a model still being checked when the app closed is checked again, not forgotten.
    #[test]
    fn a_model_left_installing_is_kept_for_its_check() {
        let d = std::env::temp_dir().join(format!("sc-installing-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let f = d.join("settings.json");
        let dl = |status: &str| json!({"done": 1, "total": 1, "status": status});
        std::fs::write(&f, json!({"downloads": {"a": dl("installing"), "b": dl("ready"), "c": dl("failed")}}).to_string())
            .unwrap();
        let got: Vec<_> = Saved::load(&f).state.downloads.into_keys().collect();
        assert_eq!(got, ["a", "b"]);
        let _ = std::fs::remove_dir_all(d);
    }

    /// r39e: files as the first build (0.0.1, commit 93764b7) wrote them; what the person chose and did is all there.
    #[test]
    fn settings_and_history_of_0_0_1_load_unchanged() {
        let d = std::env::temp_dir().join(format!("sc-from-001-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&d);
        std::fs::create_dir_all(&d).unwrap();
        let old = json!({
          "settings_rev": 3, "first_run": false, "models_dir": "D:\\models", "main_size": [1200.0, 800.0],
          "roles": {"brain": "claude-code", "vision": null, "hear": "moonshine", "speak": "piper", "code": null},
          "connections": {"claude-code": {"status": "ready", "message": "Works.", "tested": "2026-12-20T10:00:00Z"}},
          "downloads": {"moonshine": {"done": 5, "total": 5, "status": "ready"}},
          "fields": {"ollama": {"server": "http://127.0.0.1:11434"}},
          "settings": {
            "look": { "theme": "dark", "glass": false, "glass_strength": 0.3, "accent": "#112233", "scale": 1.1, "font": "Outfit", "density": "compact" },
            "overlay": { "replies": true, "background": "dark", "text_size": 30, "font": "Geist", "weight": 500, "color": "light", "animation": "fade", "lines": 3, "character_size": 80, "expressive": "gentle", "x": 0.2, "y": 0.9, "glow": false, "glow_color": "#010203", "voice_lines": false, "hide_when_idle": true },
            "voice": { "mic": "My mic", "mode": "toggle", "language": "en", "speak_replies": true, "speed": 1.2, "volume": 0.5, "terms": ["Astra"], "wake_word": true, "wake_phrases": ["Hey Space"] },
            "keys": { "talk": "ctrl+alt+t", "bar": "ctrl+alt+b", "stop": "ctrl+alt+x", "pause": "ctrl+alt+o", "show": "ctrl+alt+h" },
            "control": { "mode": "guide", "trust": "always", "access": "standard", "takeover": false, "blocked": ["Discord"], "max_steps": 40, "max_replies": 20 },
            "motion": "full",
            "general": { "start_with_windows": true, "notifications": false, "sounds": true, "keep_history_days": 90, "light": "on" },
            "web": { "own_edge": true },
            "limits": { "daily_usd": 5, "task_usd": 1 },
            "privacy": { "device_only": true, "send_screen": "never", "show_in_capture": true, "folders": ["D:\\a"], "always": ["D:\\b"], "never": ["D:\\c"] },
            "memory": { "vault": "D:\\vault", "folders": ["D:\\notes"] }
          }
        });
        let f = d.join("settings.json");
        std::fs::write(&f, old.to_string()).unwrap();
        let line = json!({"id": "t1", "text": "Open Notepad", "when": "2026-12-20T10:00:00Z", "outcome": "Verified", "ms": 900, "usd": 0.01,
            "steps": [{"text": "Opened Notepad", "outcome": "Verified", "ms": 400}], "stages": [["plan", 100]], "trace": [["heard", 0]],
            "hands_task": "h1", "private": false, "window": ["notepad.exe", "Untitled"]});
        let h = History::at(d.join("history.jsonl"));
        std::fs::write(&h.file, format!("{line}\n")).unwrap();
        // Loaded, saved by this version and loaded again: every old value is still there; only new ones were added.
        Saved::load(&f).save(&f).unwrap();
        let new: Value = serde_json::from_slice(&std::fs::read(&f).unwrap()).unwrap();
        fn kept(path: &str, old: &Value, new: &Value) {
            match old {
                Value::Object(m) => m.iter().for_each(|(k, v)| kept(&format!("{path}.{k}"), v, &new[k])),
                // Rev 6 gives everybody Full access once.
                _ if [".settings_rev", ".settings.control.access"].contains(&path) => {}
                // Off while the wake word is not in this version.
                _ if path == ".settings.voice.wake_word" && !wake_word() => assert_eq!(*new, false),
                _ => assert_eq!(old, new, "{path}"),
            }
        }
        kept("", &old, &new);
        assert_eq!(serde_json::to_value(&*h.all()).unwrap(), json!([line]));
        let _ = std::fs::remove_dir_all(d);
    }
}
