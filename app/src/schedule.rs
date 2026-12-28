//! Scheduled requests and reminders: "in 20 minutes run Fill Name", "every weekday at 9:00 run Morning setup",
//! "remind me at 5 to call the shop". Kept in schedules.json in the app data folder. A due request runs as a
//! normal request (same rules and access level); one missed while the app was off is told once, never run.

use sc_core::pc::{Heard, Known, PLAY};
use sc_core::protocol::Win;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::Duration;

const DAY: i64 = 86_400;
const NAMES: [&str; 7] = ["Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday", "Sunday"];
/// Later than this and a due item counts as missed (the PC slept), so it is told, not run.
const GRACE: i64 = 600;

#[derive(Serialize, Deserialize, Clone, Copy, Debug, PartialEq, Default)]
#[serde(rename_all = "snake_case")]
pub enum Repeat {
    #[default]
    Once,
    Daily,
    Weekdays,
    /// 0 is Monday.
    Weekly(u8),
}

#[derive(Serialize, Deserialize, Clone, Debug, PartialEq, Default)]
pub struct Item {
    /// The request to run, in the person's words, or the reminder's text.
    pub what: String,
    #[serde(default)]
    pub remind: bool,
    #[serde(default)]
    pub repeat: Repeat,
    /// Local hour and minute; none for "in 20 minutes".
    #[serde(default)]
    pub at: Option<(u8, u8)>,
    /// Next run, Unix seconds.
    pub next: i64,
    /// The person's own words made it, not the AI: fixed code may do it when it is due.
    #[serde(default)]
    pub own: bool,
}

/// Local wall-clock seconds since 1970 to and from Unix seconds. DST lives here.
pub trait Zone {
    fn local(&self, utc: i64) -> i64;
    fn utc(&self, local: i64) -> i64;
}

/// This PC's time zone.
pub struct Here;

#[cfg(windows)]
impl Zone for Here {
    fn local(&self, utc: i64) -> i64 {
        convert(utc, true)
    }
    fn utc(&self, local: i64) -> i64 {
        convert(local, false)
    }
}

#[cfg(not(windows))]
impl Zone for Here {
    fn local(&self, utc: i64) -> i64 {
        utc
    }
    fn utc(&self, local: i64) -> i64 {
        local
    }
}

#[cfg(windows)]
fn convert(t: i64, to_local: bool) -> i64 {
    use windows::Win32::Foundation::SYSTEMTIME;
    use windows::Win32::System::Time::{SystemTimeToTzSpecificLocalTime, TzSpecificLocalTimeToSystemTime};
    let ((y, m, d), s) = (civil(t.div_euclid(DAY)), t.rem_euclid(DAY));
    let st = SYSTEMTIME {
        wYear: y as u16,
        wMonth: m as u16,
        wDay: d as u16,
        wHour: (s / 3600) as u16,
        wMinute: (s / 60 % 60) as u16,
        wSecond: (s % 60) as u16,
        ..Default::default()
    };
    let mut o = SYSTEMTIME::default();
    // SAFETY: reads and fills our own structs.
    let ok = unsafe {
        match to_local {
            true => SystemTimeToTzSpecificLocalTime(None, &st, &mut o),
            false => TzSpecificLocalTimeToSystemTime(None, &st, &mut o),
        }
    };
    if ok.is_err() {
        let off = crate::win::local_offset();
        return if to_local { t + off } else { t - off };
    }
    days(i64::from(o.wYear), i64::from(o.wMonth), i64::from(o.wDay)) * DAY
        + i64::from(o.wHour) * 3600
        + i64::from(o.wMinute) * 60
        + i64::from(o.wSecond)
}

/// Days since 1970 from a date (Howard Hinnant's algorithm).
fn days(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = y.div_euclid(400);
    let yoe = y - era * 400;
    let doy = (153 * ((m + 9) % 12) + 2) / 5 + d - 1;
    era * 146_097 + yoe * 365 + yoe / 4 - yoe / 100 + doy - 719_468
}

fn civil(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (yoe + era * 400 + i64::from(m <= 2), m, doy - (153 * mp + 2) / 5 + 1)
}

fn weekday(day: i64) -> u8 {
    // 1 Jan 1970 was a Thursday.
    (day + 3).rem_euclid(7) as u8
}

/// The first time after `after` the rule fits, compared in local wall-clock time, so a DST change keeps 9:00
/// at 9:00 and a clock set back never runs the same day twice.
pub fn next(repeat: Repeat, (h, m): (u8, u8), after: i64, z: &dyn Zone) -> i64 {
    let now = z.local(after);
    let mut day = now.div_euclid(DAY);
    loop {
        let l = day * DAY + i64::from(h) * 3600 + i64::from(m) * 60;
        let fits = match repeat {
            Repeat::Once | Repeat::Daily => true,
            Repeat::Weekdays => weekday(day) < 5,
            Repeat::Weekly(d) => weekday(day) == d,
        };
        if fits && l > now {
            return z.utc(l);
        }
        day += 1;
    }
}

fn day_named(w: &str) -> Option<u8> {
    let w = w.trim_end_matches('s');
    NAMES.iter().position(|n| n.to_lowercase() == w || (w.len() == 3 && n.to_lowercase().starts_with(w))).map(|i| i as u8)
}

/// "9", "9:30", "5pm", "17:00" as (hour, minute, Some(pm) when said).
fn clock(w: &str) -> Option<(u8, u8, Option<bool>)> {
    let (w, pm) = match () {
        _ if w.ends_with("pm") => (&w[..w.len() - 2], Some(true)),
        _ if w.ends_with("am") => (&w[..w.len() - 2], Some(false)),
        _ => (w, None),
    };
    let (h, m) = w.split_once(':').unwrap_or((w, "0"));
    let (h, m): (u8, u8) = (h.parse().ok()?, m.parse().ok()?);
    (h < 24 && m < 60 && (pm.is_none() || (1..=12).contains(&h))).then_some((h, m, pm))
}

/// A whole time phrase ("in 20 minutes", "every weekday at 9:00", "tomorrow at 8") as its rule and first run.
fn when(s: &str, now: i64, z: &dyn Zone) -> Option<Item> {
    let t: Vec<&str> = s.split(|c: char| c.is_whitespace() || c == ',').filter(|w| !w.is_empty()).collect();
    let (mut rel, mut rep, mut day_off, mut on, mut at, mut tonight) = (None, None, None, None, None, false);
    // "7 tomorrow morning", "tomorrow evening at 8": the half of the day.
    let mut half = None;
    let mut i = 0;
    while i < t.len() {
        match t[i] {
            "in" | "after" if t.get(i + 1) == Some(&"half") && t.get(i + 3).is_some_and(|u| u.starts_with("hour")) => {
                (rel, i) = (Some(1800), i + 4)
            }
            "in" | "after" => {
                let n: i64 = match *t.get(i + 1)? {
                    "a" | "an" | "one" => 1,
                    n => n.parse().ok().filter(|n| *n > 0)?,
                };
                let unit = match t.get(i + 2)?.trim_end_matches('s') {
                    "second" | "sec" => 1,
                    "minute" | "min" => 60,
                    "hour" | "hr" => 3600,
                    "day" => DAY,
                    _ => return None,
                };
                (rel, i) = (Some(n.checked_mul(unit)?), i + 3);
                if t.get(i..i + 3) == Some(&["and", "a", "half"][..]) {
                    (rel, i) = (rel.map(|r| r + unit / 2), i + 3);
                }
            }
            "half" | "quarter" if matches!(t.get(i + 1), Some(&"past" | &"to")) => {
                let ((h, _, pm), m) = (clock(t.get(i + 2)?)?, if t[i] == "half" { 30 } else { 15 });
                // "quarter to 5" is 4:45; with am/pm said, count back from the 24-hour time ("quarter to 1pm" = 12:45).
                let back = (pm.map_or(h + 12 * u8::from(h == 1), |p| h % 12 + 12 * u8::from(p)) + 23) % 24;
                let to = (back, 60 - m, pm.map(|_| back >= 12));
                (at, i) = (Some(if t[i + 1] == "past" { (h, m, pm) } else { to }), i + 3);
            }
            "every" | "each" => {
                rep = Some(match *t.get(i + 1)? {
                    "day" => Repeat::Daily,
                    "weekday" | "weekdays" => Repeat::Weekdays,
                    w => Repeat::Weekly(day_named(w)?),
                });
                i += 2;
            }
            w => {
                let after_at = i > 0 && t[i - 1] == "at";
                match w {
                    "daily" => rep = Some(Repeat::Daily),
                    "weekdays" => rep = Some(Repeat::Weekdays),
                    "today" => day_off = Some(0),
                    "tomorrow" => day_off = Some(1),
                    "tonight" => (day_off, tonight) = (Some(0), true),
                    "morning" | "evening" | "night" => half = Some(w),
                    "at" | "on" | "next" | "this" | "o'clock" => {}
                    // Bare numbers and "noon" only after "at": "5 things to do" is not a time.
                    "noon" if after_at => at = Some((12, 0, Some(true))),
                    "midnight" if after_at => at = Some((0, 0, Some(false))),
                    "am" | "a.m." | "a.m" | "pm" | "p.m." | "p.m" => {
                        let (h, m, _) = at?;
                        at = Some((h, m, Some(w.starts_with('p'))));
                    }
                    w if day_named(w).is_some() => {
                        let d = day_named(w)?;
                        // "on mondays" repeats; "on monday" is once.
                        match w.ends_with('s') {
                            true => rep = Some(Repeat::Weekly(d)),
                            false => on = Some(d),
                        }
                    }
                    w => at = Some(clock(w).filter(|c| after_at || c.2.is_some() || w.contains(':'))?),
                }
                i += 1;
            }
        }
    }
    if let Some(r) = rel {
        let alone = rep.is_none() && day_off.is_none() && on.is_none() && at.is_none();
        return alone.then_some(Item { repeat: Repeat::Once, next: now + r, ..Item::default() });
    }
    let (h, m, pm) = at?;
    // At night 12 is midnight and 3 is before the morning.
    let pm = pm.or_else(|| half.filter(|_| h <= 12).map(|x| x == "evening" || x == "night" && (5..12).contains(&h)));
    let first = |h: u8| {
        let at = (h, m);
        match (rep, on, day_off) {
            (Some(r), ..) => next(r, at, now, z),
            (_, Some(d), _) => next(Repeat::Weekly(d), at, now, z),
            (_, _, Some(k)) => next(Repeat::Daily, at, z.utc((z.local(now).div_euclid(DAY) + k) * DAY) - 1, z),
            _ => next(Repeat::Daily, at, now, z),
        }
    };
    let said_day = rep.is_some() || on.is_some() || day_off.is_some();
    let h = match pm {
        Some(pm) => h % 12 + if pm { 12 } else { 0 },
        None if h == 0 || h >= 12 => h,
        None if tonight => h % 12 + 12,
        // "every weekday at 9", "tomorrow at 8": mornings from 7, else afternoon.
        None if said_day => {
            if h >= 7 {
                h
            } else {
                h + 12
            }
        }
        // "at 5" alone: whichever comes first.
        None => [h, (h + 12) % 24].into_iter().min_by_key(|h| first(*h))?,
    };
    Some(Item { repeat: rep.unwrap_or_default(), at: Some((h, m)), next: first(h), ..Item::default() })
}

/// Whether the fixed parsers have a job for every word of `what`. A free name or text ("open <anything>", "send Tom
/// ...") may hold the time itself, so it goes to the AI, whose `schedule` tool reads the whole of it. `soon`: the time
/// was "in 10 minutes", which no button's name ends with.
fn known_order(what: &str, soon: bool, known: &Known) -> bool {
    use sc_hands::instant::Instant;
    match sc_core::pc::heard(what, known, None) {
        Some(Heard::Do(_)) => return true,
        Some(Heard::Then(_, rest)) if rest == PLAY => return true,
        _ => {}
    }
    let click = what.get(..6).filter(|w| w.eq_ignore_ascii_case("press ")).map(|_| format!("click {}", &what[6..]));
    match sc_hands::instant::parse(what).or_else(|| sc_hands::instant::parse(&click?)) {
        None | Some(Instant::Open(_) | Instant::Switch(_) | Instant::Type(_)) => false,
        Some(Instant::ClickName(_)) => soon,
        Some(_) => true,
    }
}

/// An order done now by fixed code, without the AI.
pub fn quick_order(text: &str, known: &Known) -> bool {
    let what = text.trim().trim_end_matches(['.', '!']);
    known_order(what, true, known) || for_a_while(what, known, 0, &Here).is_some()
}

/// A `quick_order` that leaves the person's own running task alone, so it need not wait: it names what it acts on, or
/// needs nothing. What acts on the window in front ("close it", "undo that") waits, so does what turns the PC off, and
/// what closes or changes the page of the window the task works in (`works_in`, its title).
pub fn stands_alone(text: &str, known: &Known, windows: &[Win], works_in: &str) -> bool {
    use sc_core::pc::{Pc, What};
    use sc_core::protocol::Capture;
    use sc_hands::instant::{Instant::*, Nav, keys_for, parse};
    use sc_hands::system_settings::{Final, Setting};
    let what = text.trim().trim_end_matches(['.', '!']);
    let titled = |w: &Win| w.title.split_whitespace().collect::<Vec<_>>().join(" ").starts_with(works_in);
    // Every window the task may be in; none found: its title changed, so nobody knows which one it is.
    let of_task: Vec<&Win> = windows.iter().filter(|w| !works_in.is_empty() && titled(w)).collect();
    let free = works_in.is_empty();
    let named = |w: &Win, name: &str| {
        let shown = format!("{} {}", w.title, w.program.rsplit('\\').next().unwrap_or_default()).to_lowercase();
        name.to_lowercase().split_whitespace().all(|n| shown.contains(n))
    };
    let closes_another = |name: &str| {
        free || !of_task.is_empty() && !of_task.iter().any(|w| named(w, name)) && windows.iter().any(|w| named(w, name))
    };
    let browser = |w: &&Win| keys_for(Nav::PrivateWindow, &w.program).is_ok();
    let alone = |o: &Pc| match o {
        Pc::Open { what: What::App(_), .. } | Pc::Window { what: What::App(_), .. } => true,
        // A site opens as a new tab of the browser in use, over the page the task reads there.
        Pc::Open { what: What::Site(_), place } => {
            free || place.window || place.private || !of_task.is_empty() && !of_task.iter().any(browser)
        }
        Pc::Close { what: What::App(name), .. } => closes_another(name),
        _ => false,
    };
    match sc_core::pc::heard(what, known, None) {
        Some(Heard::Do(o) | Heard::Then(o, _)) => !o.is_empty() && o.iter().all(alone),
        _ => match parse(what) {
            Some(Keys(k)) => ["volumeup", "volumedown", "playpause", "nexttrack", "prevtrack"].contains(&k),
            Some(System(Setting::Final(f))) => matches!(f, Final::Lock | Final::EmptyBin),
            Some(Capture(c)) => !matches!(c, Capture::Window { window: None, title: None } | Capture::Control { .. }),
            Some(Record { window, .. }) => !window,
            Some(Mute(_) | System(_) | App(_) | Screenshot | StopRecording | HideNumbers | Help) => true,
            Some(_) => false,
            None => plain(what, known, 0, &Here)
                .is_some_and(|(now, _)| !now.is_empty() && now.iter().all(|o| stands_alone(o, known, windows, works_in))),
        },
    }
}

/// The orders `sc_hands::plain` reads in `text`: those for now, and those for later.
fn plain(text: &str, known: &Known, now: i64, z: &dyn Zone) -> Option<(Vec<String>, Vec<Item>)> {
    let is_time = |s: &str| when(s, now, z).is_some();
    let sc_hands::plain::Plain::Do(parts) = sc_hands::plain::read(text, known, &is_time)? else { return None };
    let (mut at_once, mut later) = (vec![], vec![]);
    for p in parts {
        match p.at {
            None => at_once.push(p.order),
            Some(at) => later.push(Item { what: p.order, own: true, ..when(&at, now, z)? }),
        }
    }
    Some((at_once, later))
}

/// "mute for 10 minutes", "mute and lock": the orders to do now in plain English, and those for later, which are
/// scheduled once the first are done. None: all of it is for later, or the parsers know the words as they are.
pub fn for_a_while(text: &str, known: &Known, now: i64, z: &dyn Zone) -> Option<(String, Vec<Item>)> {
    let (at_once, later) = plain(text, known, now, z)?;
    (!at_once.is_empty()).then(|| (at_once.join(" and "), later))
}

/// What turns the PC off: said with how to stop it, and stopped by a bare "stop".
fn power(what: &str) -> Option<&'static str> {
    ["shut down the pc", "restart the pc", "sleep"].into_iter().find(|k| what.to_lowercase().starts_with(k))
}

/// Takes in what the person ordered for later; the words to say. A new time for the PC's shutdown replaces the old one.
fn add(v: &mut Vec<Item>, items: Vec<Item>, now: i64, z: &dyn Zone) -> String {
    let mut said = vec![];
    for it in items {
        let kind = power(&it.what).filter(|_| it.own && it.repeat == Repeat::Once);
        let stop = if kind.is_some() { " Say stop to cancel." } else { "" };
        if kind.is_some() {
            v.retain(|o| !(o.own && o.repeat == Repeat::Once && power(&o.what) == kind));
        }
        said.push(format!("Okay: {}.{stop}", describe(&it, now, z)));
        v.push(it);
    }
    said.join(" ")
}

/// "cancel that shutdown", "how long until it shuts down", and orders that are all for later.
fn plain_words(text: &str, f: &Path, now: i64, z: &dyn Zone, known: &Known) -> Option<Result<(String, &'static str), String>> {
    use sc_hands::plain::Plain;
    let of = |v: &[Item], kind: &str| v.iter().position(|it| it.own && it.what.to_lowercase().starts_with(kind));
    match sc_hands::plain::read(text, known, &|s| when(s, now, z).is_some())? {
        Plain::When => Some(Err("When? Say a time, for example: shut down in 20 minutes.".into())),
        // None waits here: its last seconds may be counted in Hands, which says so.
        Plain::Cancel(kind) => match change(f, |v| of(v, kind).map(|i| v.remove(i).what)) {
            Ok(None) => None,
            Ok(Some(what)) => Some(Ok((format!("Cancelled: {what}."), "Applied"))),
            Err(e) => Some(Err(e)),
        },
        Plain::Left(kind) => {
            Some(load(f).map(
                |v| match v.iter().filter(|it| of(std::slice::from_ref(it), kind).is_some()).min_by_key(|it| it.next) {
                    None => (format!("Nothing is scheduled to {kind} the PC."), "Explained"),
                    Some(it) => {
                        let m = (it.next - now + 59) / 60;
                        let left = match (m / 60, m % 60) {
                            (0, 1) => "1 minute".to_string(),
                            (0, m) => format!("{m} minutes"),
                            (1, 0) => "1 hour".into(),
                            (h, 0) => format!("{h} hours"),
                            (h, m) => format!("{h} h {m} min"),
                        };
                        (format!("In {left}: {}.", describe(it, now, z)), "Explained")
                    }
                },
            ))
        }
        Plain::Do(_) => {
            let (at_once, later) = plain(text, known, now, z)?;
            if !at_once.is_empty() {
                return None;
            }
            if later.iter().any(|it| it.next <= now) {
                return Some(Err("That time has passed today. Say tomorrow or a later time.".into()));
            }
            Some(change(f, |v| add(v, later, now, z)).map(|said| (said, "Applied")))
        }
    }
}

/// The person's stop while something waits that would turn the PC off. It is taken back, unless the stop `ended` something
/// else: then it is only named, for a second stop. In its last minute there is no time for a second one. The words to
/// say, and whether it still waits. None: nothing of that waits.
fn stop_power(v: &mut Vec<Item>, ended: bool, now: i64, z: &dyn Zone) -> Option<(String, bool)> {
    let waits = |it: &Item| it.own && it.repeat == Repeat::Once && power(&it.what).is_some();
    let first = v.iter().filter(|it| waits(it)).min_by_key(|it| it.next)?;
    if ended && first.next - now > 60 {
        let what = match power(&first.what) {
            Some("shut down the pc") => "A shutdown",
            Some("restart the pc") => "A restart",
            _ => "Sleep",
        };
        let at = rule(first, now, z);
        let at = at.trim_start_matches("today at ");
        return Some((format!("{what} is still waiting for {at}. Say stop again to cancel it."), true));
    }
    let gone: Vec<String> = v.iter().filter(|it| waits(it)).map(|it| it.what.clone()).collect();
    v.retain(|it| !waits(it));
    Some((format!("Cancelled: {}. The PC stays on.", gone.join(", ")), false))
}

/// A schedule phrase as a new item: None when the words are not one, an error when they half are.
pub fn parse(text: &str, now: i64, z: &dyn Zone, known: &Known) -> Option<Result<Item, String>> {
    let text = text.trim().trim_end_matches(['.', '!']);
    // "Open edge now and restart in an hour": a part of it is for now, so it is no single item.
    if for_a_while(text, known, now, z).is_some() {
        return None;
    }
    let lower = text.to_ascii_lowercase();
    let remind = lower.starts_with("remind me ");
    let start = if remind { "remind me ".len() } else { 0 };
    let (body, lb) = (&text[start..], &lower[start..]);
    let cuts: Vec<usize> = lb.match_indices(' ').map(|(i, _)| i).chain([lb.len()]).collect();
    let tidy = |w: &str| {
        let w = w.trim().trim_matches(',').trim();
        let lw = w.to_ascii_lowercase();
        let cut = ["to ", "that ", "then "].iter().find(|p| lw.starts_with(*p)).map_or(0, |p| p.len());
        w[cut..].trim().to_string()
    };
    // Time first: the longest phrase that is all time.
    let mut found = cuts.iter().rev().find_map(|&c| when(&lb[..c], now, z).map(|w| (w, tidy(&body[c..]))));
    // Reminders may end with it: "remind me to call the shop at 5".
    if remind && found.as_ref().is_none_or(|f| f.1.is_empty()) {
        found = cuts.iter().find_map(|&c| when(&lb[c..], now, z).map(|w| (w, tidy(&body[..c]))));
    }
    // An order may end with it too: "press Send in 10 minutes", "open YouTube at 8pm". Only behind a word that starts
    // a time ("play 4:44" has none), and only when the rest is an order of its own, so nothing is put off by mistake.
    if !remind && found.is_none() {
        found = cuts.iter().find_map(|&c| {
            let first = lb[c..].split_whitespace().next()?;
            ["in", "after", "at", "on", "every", "each", "today", "tomorrow", "tonight"].contains(&first).then_some(())?;
            let it = when(&lb[c..], now, z)?;
            known_order(&body[..c], it.at.is_none(), known).then(|| (it, tidy(&body[..c])))
        });
    }
    // "press Send later": not now, and only the person knows when.
    if !remind
        && found.is_none()
        && let Some(what) = lb.strip_suffix(" later")
        && known_order(what, true, known)
    {
        return Some(Err("When? Say a time, for example: press Send in 10 minutes.".into()));
    }
    let question = |w: &str| {
        let w = w.to_lowercase();
        w.ends_with('?') || ["i ", "i'm ", "it ", "it's ", "we "].iter().any(|p| w.starts_with(p))
    };
    match found {
        // "tomorrow at 9 I have an interview, what should I wear?" is a question, not a task.
        Some((_, w)) if !remind && question(&w) => None,
        Some((it, _)) if it.next <= now => Some(Err("That time has passed today. Say tomorrow or a later time.".into())),
        Some((it, what)) if !what.is_empty() => Some(Ok(Item { what, remind, own: true, ..it })),
        Some(_) if remind => Some(Err("Say what to remind you of, for example: remind me at 5 to call the shop.".into())),
        None if remind => Some(Err("Say when, for example: remind me at 5 to call the shop.".into())),
        _ => None,
    }
}

pub fn describe(it: &Item, now: i64, z: &dyn Zone) -> String {
    let rule = rule(it, now, z);
    match it.remind {
        true => format!("reminder \"{}\" {rule}", it.what),
        false => format!("\"{}\" {rule}", it.what),
    }
}

/// When it runs, in words: "today at 17:00", "every weekday at 9:00, next tomorrow".
fn rule(it: &Item, now: i64, z: &dyn Zone) -> String {
    let l = z.local(it.next);
    let (day, s) = (l.div_euclid(DAY), l.rem_euclid(DAY));
    let hm = format!("{}:{:02}", s / 3600, s / 60 % 60);
    let when = match day - z.local(now).div_euclid(DAY) {
        0 => "today".to_string(),
        1 => "tomorrow".to_string(),
        2..=6 => format!("on {}", NAMES[weekday(day) as usize]),
        _ => {
            let (y, m, d) = civil(day);
            format!("on {y}-{m:02}-{d:02}")
        }
    };
    match it.repeat {
        Repeat::Once => format!("{when} at {hm}"),
        Repeat::Daily => format!("every day at {hm}"),
        Repeat::Weekdays => format!("every weekday at {hm}, next {when}"),
        Repeat::Weekly(d) => format!("every {} at {hm}", NAMES[d as usize]),
    }
}

/// The Settings list: `next` names the item for its Cancel button.
fn listed(items: &[Item], now: i64, z: &dyn Zone) -> Vec<Value> {
    let row = |it: &Item| json!({"what": it.what, "when": rule(it, now, z), "remind": it.remind, "repeats": it.repeat != Repeat::Once, "next": it.next});
    items.iter().map(row).collect()
}

/// Removes the item the list showed; false when it ran or changed since.
fn cancel_exact(items: &mut Vec<Item>, what: &str, next: i64) -> bool {
    let i = items.iter().position(|it| it.what == what && it.next == next);
    i.map(|i| items.remove(i)).is_some()
}

fn list(items: &[Item], now: i64, z: &dyn Zone) -> String {
    match items.len() {
        0 => "Nothing is scheduled.".into(),
        _ => {
            let all: Vec<String> =
                items.iter().enumerate().map(|(i, it)| format!("{}) {}", i + 1, describe(it, now, z))).collect();
            format!("Scheduled: {}.", all.join("; "))
        }
    }
}

/// Takes out the items that are due: (to run now, missed). Repeating items move to their next time; others go.
/// r35m: `hold`: a request that starts only at unlock stays in the file until it has started (never while starting up).
pub fn due(items: &mut Vec<Item>, now: i64, grace: i64, z: &dyn Zone, hold: &dyn Fn(&Item) -> bool) -> (Vec<Item>, Vec<Item>) {
    let (mut run, mut missed) = (vec![], vec![]);
    items.retain_mut(|it| {
        if it.next > now {
            return true;
        }
        if grace > 0 && it.repeat == Repeat::Once && !it.remind && hold(it) {
            run.push(it.clone());
            return true;
        }
        match now - it.next > grace {
            true => missed.push(it.clone()),
            false => run.push(it.clone()),
        }
        match (it.repeat, it.at) {
            (Repeat::Once, _) | (_, None) => false,
            (r, Some(at)) => {
                it.next = next(r, at, now, z);
                true
            }
        }
    });
    (run, missed)
}

/// "cancel the 9:00 one", "delete the shop reminder". None when the words are about something else.
fn cancel(items: &mut Vec<Item>, lower: &str, z: &dyn Zone) -> Option<String> {
    let lower = lower.trim().trim_end_matches(['.', '!']);
    let rest = ["cancel ", "remove ", "delete ", "unschedule "].iter().find_map(|p| lower.strip_prefix(p))?;
    let ours = ["one", "reminder", "reminders", "scheduled", "schedule", "timer"];
    let filler = ["the", "my", "a", "at", "for", "to", "task", "tasks", "o'clock"];
    let words: Vec<&str> = rest.split_whitespace().collect();
    // "delete the email", "remove everything" are other requests; the planner's cancel always says "one".
    if !words.iter().any(|w| ours.contains(w)) {
        return None;
    }
    let target: Vec<&str> = words.iter().copied().filter(|w| !ours.contains(w) && !filler.contains(w)).collect();
    let pick: Vec<usize> = match target.as_slice() {
        [] | ["all"] | ["everything"] => (0..items.len()).filter(|&i| !rest.contains("reminder") || items[i].remind).collect(),
        t => {
            let t = t.join(" ");
            let time = clock(&t.replace(' ', ""));
            (0..items.len())
                .filter(|&i| match time {
                    Some((h, m, pm)) => {
                        let s = z.local(items[i].next).rem_euclid(DAY);
                        let (ih, im) = ((s / 3600) as u8, (s / 60 % 60) as u8);
                        im == m
                            && match pm {
                                Some(p) => ih == h % 12 + if p { 12 } else { 0 },
                                None if h > 12 => ih == h,
                                None => ih % 12 == h % 12,
                            }
                    }
                    None => items[i].what.to_lowercase().contains(&t),
                })
                .collect()
        }
    };
    let all = matches!(target.as_slice(), ["all"] | ["everything"]);
    match pick.len() {
        0 => Some("Nothing scheduled matches that.".into()),
        n if all || n == 1 => {
            let gone: Vec<String> = pick.iter().rev().map(|&i| items.remove(i).what).collect();
            Some(format!("Cancelled: {}.", gone.join(", ")))
        }
        _ => Some(format!("Which one? {}", list(&pick.iter().map(|&i| items[i].clone()).collect::<Vec<_>>(), 0, z))),
    }
}

// ---------------------------------------------------------------- the file and the app

static FILE: Mutex<()> = Mutex::new(());

/// The jobs in the file, and those that cannot be read (r31s bug 25: a weekday or time out of range, or another
/// shape), kept as they are: left out of every run and list, never dropped from the file.
fn read(f: &Path) -> Result<(Vec<Item>, Vec<Value>), String> {
    let all: Vec<Value> = match std::fs::read(f) {
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => vec![],
        Err(e) => return Err(format!("Could not read {}: {e}", f.display())),
        // A damaged file is never saved over.
        Ok(b) => serde_json::from_slice(&b)
            .map_err(|e| format!("{} could not be read ({e}), so it was left as it is.", f.display()))?,
    };
    let fits = |it: &Item| !matches!(it.repeat, Repeat::Weekly(d) if d > 6) && it.at.is_none_or(|(h, m)| h < 24 && m < 60);
    let (mut good, mut bad) = (vec![], vec![]);
    for v in all {
        match serde_json::from_value::<Item>(v.clone()) {
            Ok(it) if fits(&it) => good.push(it),
            _ => bad.push(v),
        }
    }
    Ok((good, bad))
}

fn load(f: &Path) -> Result<Vec<Item>, String> {
    read(f).map(|(v, _)| v)
}

/// Reads, changes and safely writes the file, one change at a time.
fn change<R>(f: &Path, op: impl FnOnce(&mut Vec<Item>) -> R) -> Result<R, String> {
    let _one = FILE.lock().unwrap_or_else(|e| e.into_inner());
    let (mut v, bad) = read(f)?;
    let before = v.clone();
    let r = op(&mut v);
    if v != before {
        let mut all = serde_json::to_value(&v).map_err(|e| e.to_string())?;
        if let Some(a) = all.as_array_mut() {
            a.extend(bad);
        }
        let bytes = serde_json::to_vec_pretty(&all).map_err(|e| e.to_string())?;
        crate::store::write_safely(f, &bytes)
            .map_err(|e| format!("Could not save the schedule: {}", crate::store::plain_io(&e)))?;
    }
    Ok(r)
}

fn unix_now() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs() as i64)
}

/// Typed or said: add, list or cancel. None when the words are not about the schedule.
pub fn words(text: &str, f: &Path) -> Option<Result<(String, &'static str), String>> {
    let (now, z) = (unix_now(), &Here);
    let lower = text.trim().trim_end_matches(['?', '.', '!']).to_lowercase();
    let asks = ["what", "show", "list"].iter().any(|w| lower.starts_with(w));
    if asks && ["scheduled", "reminders", "schedules"].iter().any(|w| lower.contains(w)) {
        return Some(load(f).map(|v| (list(&v, now, z), "Explained")));
    }
    match change(f, |v| cancel(v, &lower, z)) {
        Ok(Some(s)) => return Some(Ok((s, "Applied"))),
        // An unreadable file only answers words about the schedule.
        Err(e) if lower.starts_with("cancel ") && ["one", "reminder", "scheduled"].iter().any(|w| lower.contains(w)) => {
            return Some(Err(e));
        }
        _ => {}
    }
    if crate::quick::busy(text) == crate::quick::Busy::Stop
        && let Some(said) = change(f, |v| stop_power(v, false, now, z)).transpose()
    {
        return Some(said.map(|(s, _)| (s, "Applied")));
    }
    let known = sc_brain::planner::known_names();
    if let Some(r) = plain_words(text, f, now, z, &known) {
        return Some(r);
    }
    let it = parse(text, now, z, &known)?;
    Some(it.and_then(|it| Ok((change(f, |v| add(v, vec![it], now, z))?, "Applied"))))
}

/// The planner's `schedule` tool: {do: add|list|cancel, when, what, remind}. Returns what to tell the person.
pub fn tool(a: &Value, f: &Path) -> String {
    let (now, z) = (unix_now(), &Here);
    let s = |k: &str| a[k].as_str().unwrap_or("").trim().to_string();
    let r = match s("do").as_str() {
        "list" => load(f).map(|v| list(&v, now, z)),
        "cancel" => change(f, |v| {
            cancel(v, &format!("cancel the {} {} one", s("when"), s("what")).to_lowercase(), z)
                .unwrap_or_else(|| "Nothing scheduled matches that.".into())
        }),
        _ => match (when(&s("when").to_lowercase(), now, z), s("what")) {
            (Some(it), what) if !what.is_empty() && it.next > now => {
                let it = Item { what, remind: a["remind"] == true, ..it };
                let line = format!("Okay: {}.", describe(&it, now, z));
                change(f, |v| v.push(it)).map(|_| line)
            }
            (Some(it), _) if it.next <= now => Err("That time has passed today. Say tomorrow or a later time.".into()),
            _ => Err(format!("I could not read the time \"{}\". Try \"in 20 minutes\" or \"every weekday at 9:00\".", s("when"))),
        },
    };
    r.unwrap_or_else(|e| e)
}

// ---------------------------------------------------------------- the app's side: each change refreshes the list

type App = crate::app::App;
fn file(a: &App) -> PathBuf {
    a.data_dir().join("schedules.json")
}
/// r36n: something scheduled is due within `secs` (or overdue): an update waits for it.
pub fn soon(a: &App, secs: i64) -> bool {
    load(&file(a)).is_ok_and(|v| v.iter().any(|i| i.next - unix_now() < secs))
}
/// Set when the file changed: the timer looks again, as what comes next may be sooner now.
static CHANGED: tokio::sync::Notify = tokio::sync::Notify::const_new();

/// `for_a_while` for a request of this moment.
pub fn split(text: &str) -> Option<(String, Vec<Item>)> {
    for_a_while(text, &sc_brain::planner::known_names(), unix_now(), &Here)
}

/// Schedules what comes after the orders just done; the words to say about it.
pub fn take_back(a: &App, items: Vec<Item>) -> Result<String, String> {
    if items.is_empty() {
        return Ok(String::new());
    }
    let line = change(&file(a), |v| add(v, items, unix_now(), &Here))?;
    refresh(a);
    Ok(line)
}

/// `stop_power` for `App::about_shutdown`, the person's own stops only.
pub fn stopped(a: &App, ended: bool) -> Option<(String, bool)> {
    let r = change(&file(a), |v| stop_power(v, ended, unix_now(), &Here)).ok().flatten();
    if matches!(r, Some((_, false))) {
        refresh(a);
    }
    r
}

/// Something waits that would turn the PC off.
pub fn power_waits(a: &App) -> bool {
    load(&file(a)).is_ok_and(|v| v.iter().any(|it| it.own && it.repeat == Repeat::Once && power(&it.what).is_some()))
}

fn refresh(a: &App) {
    CHANGED.notify_one();
    a.emit("schedules", Value::Null);
    // r35h: a cancelled or changed request moves the wake timer now, not on a pass that a sleep may never reach.
    if let Ok(v) = load(&file(a)) {
        arm(wake_at(&v, a.settings()["general"]["wake_for_tasks"] == true, unix_now()));
    }
}

/// r35h: requests waiting for unlock, by their words: one copy each.
static WAITING: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn waiting(what: &str) -> bool {
    WAITING.lock().unwrap_or_else(|e| e.into_inner()).iter().any(|w| w == what)
}

/// `words` for the app's request path. Only the person's own words add or cancel (SEC-003): a scheduled job's or another
/// agent's go to the AI, whose `schedule` tool says why not.
pub fn heard(a: &App, text: &str, origin: crate::app::Origin) -> Option<Result<(String, &'static str), String>> {
    if origin != crate::app::Origin::Person {
        return None;
    }
    let r = words(text, &file(a));
    if matches!(r, Some(Ok((_, "Applied")))) {
        refresh(a);
    }
    r
}

/// `tool` for the planner's call.
pub fn asked(a: &App, args: &Value) -> String {
    let r = tool(args, &file(a));
    refresh(a);
    r
}

#[tauri::command]
pub fn schedules_list(a: tauri::State<'_, Arc<App>>) -> Result<Vec<Value>, String> {
    load(&file(&a)).map(|v| listed(&v, unix_now(), &Here))
}

#[tauri::command]
pub fn schedule_cancel(a: tauri::State<'_, Arc<App>>, what: String, next: i64) -> Result<(), String> {
    let gone = change(&file(&a), |v| cancel_exact(v, &what, next))?;
    refresh(&a);
    gone.then_some(()).ok_or("That one already ran or changed. The list is up to date now.".into())
}

/// r35e: Hands cannot act on a locked PC. A due request waits, says so once, and starts on unlock. It never
/// unlocks and never asks for the password.
async fn after_unlock(locked: impl Fn() -> bool, say: impl FnOnce()) {
    if !locked() {
        return;
    }
    say();
    while locked() {
        tokio::time::sleep(Duration::from_secs(1)).await;
    }
}

/// Orders that need no window, so a locked PC does them too: "shut down in 20 minutes", then Win+L.
fn while_locked(it: &Item) -> bool {
    use sc_hands::instant::Instant;
    it.own
        && (power(&it.what).is_some()
            || matches!(sc_hands::instant::parse(&it.what), Some(Instant::Mute(_) | Instant::System(_))))
}

/// When to wake a sleeping PC: the next request, only with "Wake this PC for tasks" on. A reminder does not wake it.
fn wake_at(items: &[Item], on: bool, now: i64) -> Option<i64> {
    // r35m: a request past its time waits for unlock: no wake for it.
    items.iter().filter(|it| on && !it.remind && it.next > now).map(|it| it.next).min()
}

/// A waitable timer that wakes the PC from sleep at `at` (Unix seconds), or none. Kept while the app runs.
#[cfg(windows)]
fn arm(at: Option<i64>) {
    use windows::Win32::Foundation::HANDLE;
    use windows::Win32::System::Threading::{CancelWaitableTimer, CreateWaitableTimerW, SetWaitableTimer};
    static TIMER: Mutex<(Option<isize>, Option<i64>)> = Mutex::new((None, None));
    let mut t = TIMER.lock().unwrap_or_else(|e| e.into_inner());
    if t.1 == at {
        return;
    }
    // SAFETY: our own unnamed timer, made once and kept for the life of the app.
    unsafe {
        let h = match t.0 {
            Some(h) => HANDLE(h as *mut _),
            None => match CreateWaitableTimerW(None, true, None) {
                Ok(h) => {
                    t.0 = Some(h.0 as isize);
                    h
                }
                Err(_) => return,
            },
        };
        let ok = match at {
            // Absolute time: 100 ns steps since 1601.
            Some(u) => SetWaitableTimer(h, &((u + 11_644_473_600) * 10_000_000), 0, None, None, true).is_ok(),
            None => CancelWaitableTimer(h).is_ok(),
        };
        if ok {
            t.1 = at;
        }
    }
}
#[cfg(not(windows))]
fn arm(_: Option<i64>) {}

/// How long the timer sleeps: to the start of the second the next one is due, and never over 20 s, as the PC's clock may
/// be set or the PC may sleep meanwhile.
fn pause(items: &[Item], now_ms: i64) -> Duration {
    let next = items.iter().map(|it| it.next * 1000 - now_ms).filter(|d| *d > 0).min().unwrap_or(i64::MAX);
    Duration::from_millis(next.min(20_000) as u64)
}

/// Runs what is due, to the second, while the app runs. The first pass tells, once, what was missed while it was off.
pub fn start(app: Arc<App>) {
    let f = file(&app);
    tokio::spawn(async move {
        // Told once: a job that cannot be read does not run, and stays in the file as it is.
        if let Ok((_, bad)) = read(&f)
            && !bad.is_empty()
        {
            app.toast(
                &format!(
                    "{} scheduled job(s) in {} could not be read, so they will not run. The file keeps them as they are.",
                    bad.len(),
                    f.display()
                ),
                "warn",
            );
        }
        let mut grace = 0;
        loop {
            let wake = app.settings()["general"]["wake_for_tasks"] == true;
            let hold = |it: &Item| app.locked() && !while_locked(it) || waiting(&it.what);
            match change(&f, |v| (due(v, unix_now(), grace, &Here, &hold), wake_at(v, wake, unix_now()))) {
                Ok(((run, missed), at)) => {
                    arm(at);
                    // A request already waiting for unlock is not started again.
                    let run: Vec<Item> = run.into_iter().filter(|it| !waiting(&it.what)).collect();
                    if !run.is_empty() || !missed.is_empty() {
                        refresh(&app);
                    }
                    if !missed.is_empty() {
                        let all: Vec<String> = missed.iter().map(|m| m.what.clone()).collect();
                        let away = if grace == 0 { "Space Command was off" } else { "the PC was asleep" };
                        app.toast_everywhere(&format!("Missed while {away}, so not run: {}.", all.join("; ")), "warn");
                    }
                    for it in run {
                        let a = app.clone();
                        tokio::spawn(async move {
                            let r = match it.remind {
                                true => {
                                    a.toast_everywhere(&format!("Reminder: {}", it.what), "info");
                                    // Spoken when the running task or the person's words end, never over them.
                                    a.tell(&format!("Reminder: {}", it.what));
                                    Ok(())
                                }
                                false => {
                                    // r35h: a repeating request due again while it still waits for unlock runs once.
                                    if a.locked() && !while_locked(&it) {
                                        WAITING.lock().unwrap_or_else(|e| e.into_inner()).push(it.what.clone());
                                    }
                                    // Locked only after it left the file: nothing to take back.
                                    let same = |i: &Item| i.what == it.what && i.next == it.next;
                                    let waited =
                                        a.locked() && !while_locked(&it) && load(&file(&a)).is_ok_and(|v| v.iter().any(same));
                                    after_unlock(
                                        || a.locked() && !while_locked(&it),
                                        || a.toast("The PC is locked. I will do it when you unlock it.", "info"),
                                    )
                                    .await;
                                    // r35m: a once-only request leaves the file only now that it starts.
                                    let left = (it.repeat == Repeat::Once)
                                        .then(|| change(&file(&a), |v| cancel_exact(v, &it.what, it.next)));
                                    WAITING.lock().unwrap_or_else(|e| e.into_inner()).retain(|w| *w != it.what);
                                    match left {
                                        Some(Ok(true)) => refresh(&a),
                                        // Taken back while it waited for the unlock.
                                        Some(Ok(false)) if waited => return,
                                        _ => {}
                                    }
                                    // The person's own plain order needs no AI and waits for no other request.
                                    match it.own && sc_hands::plain::by_code(&it.what, &sc_brain::planner::known_names()) {
                                        true => a.do_due(&it.what).await,
                                        false => a.ask_as(&it.what, None, crate::app::Origin::Schedule).await,
                                    }
                                }
                            };
                            if let Err(e) = r {
                                a.toast(&format!("Scheduled \"{}\": {e}", it.what), "warn");
                            }
                        });
                    }
                }
                Err(e) if grace == 0 => app.toast(&e, "warn"),
                Err(_) => {}
            }
            grace = GRACE;
            let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as i64);
            let nap = pause(&load(&f).unwrap_or_default(), now);
            let _ = tokio::time::timeout(nap, CHANGED.notified()).await;
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    /// UTC-5, and UTC-4 from `switch` on (spring forward); `back` sets it back again.
    struct Dst {
        switch: i64,
        back: i64,
    }
    impl Zone for Dst {
        fn local(&self, u: i64) -> i64 {
            u + if (self.switch..self.back).contains(&u) { -4 * 3600 } else { -5 * 3600 }
        }
        fn utc(&self, l: i64) -> i64 {
            // The earlier of the readings that give this wall time; a skipped time is read as standard time.
            [l + 4 * 3600, l + 5 * 3600].into_iter().find(|u| self.local(*u) == l).unwrap_or(l + 5 * 3600)
        }
    }
    struct Utc;
    impl Zone for Utc {
        fn local(&self, u: i64) -> i64 {
            u
        }
        fn utc(&self, l: i64) -> i64 {
            l
        }
    }
    const UTC: Utc = Utc;
    /// A PC with some programs.
    fn pc() -> Known {
        Known { programs: vec!["Google Chrome".into(), "Notepad".into()], ..Default::default() }
    }

    fn at(y: i64, mo: i64, d: i64, h: i64, mi: i64) -> i64 {
        days(y, mo, d) * DAY + h * 3600 + mi * 60
    }
    fn local(z: &dyn Zone, t: i64) -> (i64, i64, i64, i64, i64) {
        let l = z.local(t);
        let (y, m, d) = civil(l.div_euclid(DAY));
        (y, m, d, l.rem_euclid(DAY) / 3600, l.rem_euclid(DAY) / 60 % 60)
    }

    /// B1b: what each order comes to, read as the app reads it, against what it should.
    /// `SC_PLAIN=<file>` scores another file of the same kind.
    #[test]
    fn plain_orders_with_a_time_need_no_ai() {
        let known = Known {
            programs: ["Google Chrome", "Microsoft Edge", "Discord", "Spotify", "Notepad", "Calculator", "Telegram", "Steam"]
                .map(String::from)
                .to_vec(),
            ..Default::default()
        };
        let now = at(2026, 12, 25, 20, 0);
        let all = match std::env::var("SC_PLAIN") {
            Ok(f) => std::fs::read_to_string(f).unwrap(),
            Err(_) => {
                [include_str!("../../hands/tests/plain120.txt"), include_str!("../../hands/tests/plain_unseen.txt")].join("\n")
            }
        };
        let (mut n, mut good, mut unasked) = (0, 0, 0);
        for l in all.lines().filter(|l| !l.is_empty() && !l.starts_with('#')) {
            let (said, want) = l.split_once(" | ").expect(l);
            let waits = ["cancel ", "left "].iter().find_map(|p| want.trim().strip_prefix(p));
            // Orders of different times may be listed in any order.
            let by_time = |s: String| {
                let mut v: Vec<&str> = s.split(" + ").collect();
                v.sort_by_key(|p| p.split(' ').next());
                v.join(" + ")
            };
            let (want, got) = (by_time(wanted(want.trim(), &known)), by_time(would(said, waits, now, &known)));
            n += 1;
            good += u32::from(want == got);
            if want != got {
                let acts = got != "nothing" && got != "ask";
                unasked += u32::from(acts);
                println!("{}{said}\n      want {want}\n      got  {got}", if acts { "ACTS  " } else { "      " });
            }
        }
        println!("PLAIN {good} of {n}, {unasked} did something else");
        assert!(good * 100 >= n * 96 && unasked == 0, "{good} of {n}, {unasked} did something else");
    }

    /// One order as what is done, whichever parser reads it; "?" when only the AI can.
    fn done_by(order: &str, known: &Known) -> String {
        use sc_brain::planner::plain;
        match sc_core::pc::heard(order, known, None) {
            Some(Heard::Do(o)) => o.iter().map(plain).collect::<Vec<_>>().join(" + "),
            Some(Heard::Which(..) | Heard::Ask(_) | Heard::Say(_)) => "ask".into(),
            Some(Heard::Then(..)) => "?".into(),
            None => match sc_hands::instant::parse(order) {
                None | Some(sc_hands::instant::Instant::Switch(_)) => "?".into(),
                Some(i) => format!("{i:?}"),
            },
        }
    }

    fn wanted<'a>(want: &'a str, known: &Known) -> String {
        if want == "nothing" || want == "ask" {
            return want.into();
        }
        let mut at: &'a str = "now";
        let one = |p: &'a str| {
            // "now mute + lock the pc": the second at the same time.
            let is_time = |w: &str| {
                ["now", "cancel", "left"].contains(&w)
                    || w.starts_with(|c: char| c.is_ascii_digit()) && (w.ends_with('m') || w.contains(':'))
            };
            let (when, order) = p.split_once(' ').filter(|x| is_time(x.0)).unwrap_or((at, p));
            at = when;
            let r = done_by(order, known);
            assert!(!r.contains('?') && r != "ask", "the file's own words are not plain: {p}: {r}");
            format!("{when} {r}")
        };
        want.split(" + ").map(one).collect::<Vec<_>>().join(" + ")
    }

    /// Through the app's own steps: `words`, then `for_a_while`, then the parsers. `waits`: that order waits already.
    fn would(said: &str, waits: Option<&str>, now: i64, known: &Known) -> String {
        let f = std::env::temp_dir().join(format!("sc-plain-{}.json", std::process::id()));
        let old: Vec<Item> =
            waits.iter().map(|w| Item { what: w.to_string(), next: now + 2400, own: true, ..Item::default() }).collect();
        std::fs::write(&f, serde_json::to_vec(&old).unwrap()).unwrap();
        let done = |s: &str, when: &str| match done_by(s, known).as_str() {
            "?" => "nothing".to_string(),
            "ask" => "ask".into(),
            r => r.split(" + ").map(|o| format!("{when} {o}")).collect::<Vec<_>>().join(" + "),
        };
        let later = |it: &Item| {
            let m = (it.next - now) / 60;
            let when = match it.at {
                None => format!("{m}m"),
                Some((_, mi)) => format!("{}:{mi:02}", 20 + m / 60),
            };
            done(&it.what, &when)
        };
        let all = |v: &[Item]| v.iter().map(later).collect::<Vec<_>>();
        if let Some(r) = plain_words(said, &f, now, &UTC, known) {
            let left = load(&f).unwrap();
            return match (r, waits) {
                (Err(_), _) => "ask".into(),
                (Ok(_), Some(w)) if left.is_empty() => done(w, "cancel"),
                (Ok((s, "Explained")), Some(w)) if s.starts_with("In 40 minutes") => done(w, "left"),
                _ => all(&left).join(" + "),
            };
        }
        match parse(said, now, &UTC, known) {
            Some(Err(_)) => return "ask".into(),
            Some(Ok(it)) => return later(&it),
            None => {}
        }
        match for_a_while(said, known, now, &UTC) {
            // The orders for now go to the planner in one breath, which reads them again.
            Some((first, rest)) => {
                let first = sc_hands::plain::now(&first, known).unwrap_or(vec![first]);
                let first = first.iter().map(|o| done(o, "now"));
                first.chain(all(&rest)).collect::<Vec<_>>().join(" + ")
            }
            None => done(said, "now"),
        }
    }

    #[test]
    fn an_order_may_end_with_its_time() {
        let now = at(2026, 12, 19, 14, 0); // Saturday, 14:00
        for (said, what, next) in [
            ("press Send in 10 minutes", "press Send", now + 600),
            ("open YouTube at 8pm", "open YouTube", at(2026, 12, 19, 20, 0)),
            ("shut down the PC in 1 hour", "shut down the PC", now + 3600),
            ("close Chrome tomorrow at 9", "close Chrome", at(2026, 12, 20, 9, 0)),
        ] {
            let i = parse(said, now, &UTC, &pc()).unwrap_or_else(|| panic!("{said}: not scheduled")).unwrap();
            assert_eq!((i.what.as_str(), i.next, i.remind), (what, next, false), "{said}");
        }
        for (said, what) in [
            ("sleep in 30 minutes", "sleep"),
            ("mute after 10 minutes", "mute"),
            ("open notepad at 5", "open notepad"),
            ("play music at 8pm", "play music"),
            ("turn off wifi tonight at 11", "turn off wifi"),
        ] {
            assert_eq!(parse(said, now, &UTC, &pc()).expect(said).unwrap().what, what);
        }
        // The words of a name, a title or a message are never taken for the time of the order (A4).
        for s in [
            "open the 5pm meeting notes",
            "open the meeting notes 5pm",
            "open the notes from today at 5",
            "play 24 hours in A&E",
            "play 4:44",
            "open 9:30",
            "send Tom I will be there at 8pm",
            "take a note that we meet at 5",
            "save the note call mom at 5",
            "click Meeting at 5",
            "open the report I wrote at 5",
        ] {
            assert!(parse(s, now, &UTC, &pc()).is_none(), "{s}");
        }
        // "Later" is no time: it asks when, and never acts now.
        assert!(parse("press Send later", now, &UTC, &pc()).unwrap().is_err());
        assert!(parse("save this for later", now, &UTC, &pc()).is_none());
        // A time inside a text or a search stays there.
        for s in ["write see you in 10 minutes in Body", "type see you at 5", "search trains at 5", "press \"Send at 5\""] {
            assert!(parse(s, now, &UTC, &pc()).is_none(), "{s}");
        }
    }

    /// A4: "mute for 10 minutes" is mute now and unmute then.
    #[test]
    fn for_a_while_is_now_and_back_then() {
        let is = |s: &str| {
            for_a_while(s, &pc(), 0, &UTC).map(|(a, b)| format!("{a} | {} | {}", b[0].what, b[0].next)).unwrap_or_default()
        };
        assert_eq!(is("mute for 10 minutes"), "mute | unmute | 600");
        assert_eq!(is("Turn off wifi for half an hour."), "turn off wifi | turn on wifi | 1800");
        assert_eq!(is("turn on night light for 2 hours"), "turn on night light | turn off night light | 7200");
        // Nothing to take back, or a toggle that may have moved meanwhile: the AI reads it.
        for s in ["pause for 5 minutes", "open notepad for 5 minutes", "mute for now", "wait for 5 minutes", "mute"] {
            assert_eq!(is(s), "", "{s}");
        }
    }

    #[test]
    fn what_stands_alone_does_not_wait_for_a_task() {
        let win = |window, title: &str, program: &str| Win {
            window,
            title: title.into(),
            program: program.into(),
            front: false,
            administrator: false,
            area: [0; 4],
            ours: false,
        };
        let ws = [
            win(1, "Garden Diary", r"c:\apps\pad.exe"),
            win(2, "Shopping List", r"c:\apps\list.exe"),
            win(3, "Mail - Google Chrome", r"c:\chrome\chrome.exe"),
        ];
        let known = Known {
            programs: ["Notepad", "Calculator", "Google Chrome"].map(String::from).into(),
            windows: ws.iter().map(|w| w.title.clone()).collect(),
            ..Known::default()
        };
        let alone = |s: &str, works_in: &str| quick_order(s, &known) && stands_alone(s, &known, &ws, works_in);
        for s in [
            "mute",
            "volume up",
            "pause the music",
            "set the brightness to 40",
            "turn off wifi",
            "turn on night light",
            "take a screenshot",
            "open notepad",
            "mute for 10 minutes",
            "close shopping list",
            "open youtube",
            "lock my pc",
        ] {
            assert!(alone(s, "Garden Diary"), "{s}");
        }
        for s in [
            "close it",
            "close this",
            "minimise this",
            "undo that",
            "again",
            "scroll down",
            "press enter",
            "copy that",
            "shut down my pc",
            "restart my pc",
            "put my pc to sleep",
            "sign out",
            "close garden diary",
            "close everything",
            "close the tab",
            "next tab",
            "take a screenshot of this window",
            "record this window",
        ] {
            assert!(!alone(s, "Garden Diary"), "{s}");
        }
        // Where the task works decides: its window's title, its program, and a browser's page.
        assert!(alone("close garden diary", "Shopping List") && alone("close garden diary", ""));
        assert!(!alone("close chrome", "Mail - Google Chrome") && !alone("open youtube", "Mail - Google Chrome"));
        assert!(!alone("close shopping list", "A title that changed"), "nobody knows which window it is");
    }

    /// A4: to the second, and never over 20 s in one go.
    #[test]
    fn the_timer_wakes_when_the_next_one_is_due() {
        let it = |next| Item { what: "x".into(), remind: true, repeat: Repeat::Once, at: None, next, own: false };
        assert_eq!(pause(&[it(107), it(103), it(90)], 100_250), Duration::from_millis(2750));
        assert_eq!(pause(&[it(500)], 100_250), Duration::from_secs(20));
        assert_eq!(pause(&[], 0), Duration::from_secs(20));
    }

    #[test]
    fn phrases_give_what_and_when() {
        // Saturday 19 Dec 2026, 14:00.
        let now = at(2026, 12, 19, 14, 0);
        let p = |s: &str| parse(s, now, &UTC, &pc()).unwrap().unwrap();
        let a = p("in 20 minutes run Fill Name");
        assert_eq!((a.what.as_str(), a.remind, a.next, a.repeat), ("run Fill Name", false, now + 1200, Repeat::Once));
        let b = p("every weekday at 9:00 run Morning setup");
        assert_eq!((b.what.as_str(), b.repeat, b.at), ("run Morning setup", Repeat::Weekdays, Some((9, 0))));
        assert_eq!(local(&UTC, b.next), (2026, 12, 21, 9, 0), "Monday, not the weekend");
        let c = p("tomorrow at 8 open my email");
        assert_eq!((c.what.as_str(), local(&UTC, c.next)), ("open my email", (2026, 12, 20, 8, 0)));
        let d = p("remind me at 5 to call the shop");
        assert_eq!((d.what.as_str(), d.remind, local(&UTC, d.next)), ("call the shop", true, (2026, 12, 19, 17, 0)));
        let e = p("Remind me to call the shop in half an hour.");
        assert_eq!((e.what.as_str(), e.next), ("call the shop", now + 1800));
        let e = p("remind me after 10 minutes to call the shop");
        assert_eq!((e.what.as_str(), e.next), ("call the shop", now + 600));
        assert_eq!(local(&UTC, p("on monday at 7:30pm water the plants").next), (2026, 12, 21, 19, 30));
        assert_eq!(p("every friday at 17:15 run Backup").repeat, Repeat::Weekly(4));
        // Not schedule words, so the normal request handles them.
        for s in ["open my email", "in other words, what is this", "at the shop, what is open", "tomorrow open my email"] {
            assert!(parse(s, now, &UTC, &pc()).is_none(), "{s}");
        }
        assert!(parse("remind me to call the shop", now, &UTC, &pc()).unwrap().is_err());
        // Review r25g #4-#8.
        assert_eq!(local(&UTC, p("at half past 5 run Backup").next), (2026, 12, 19, 17, 30));
        assert_eq!(local(&UTC, p("tomorrow at quarter to 9 run Backup").next), (2026, 12, 20, 8, 45));
        assert_eq!(local(&UTC, p("remind me to call the shop at 5 p.m.").next), (2026, 12, 19, 17, 0));
        let f = p("in an hour and a half run Backup");
        assert_eq!((f.what.as_str(), f.next), ("run Backup", now + 5400));
        assert!(parse("today at 9 run Backup", now, &UTC, &pc()).unwrap().is_err(), "passed today");
        assert!(parse("tomorrow at 9 I have an interview, what should I wear?", now, &UTC, &pc()).is_none());
    }

    #[test]
    fn next_run_keeps_wall_time_over_dst_and_midnight() {
        // Spring forward at 07:00 UTC on Sunday 8 March 2026 (2:00 local becomes 3:00).
        let z = Dst { switch: at(2026, 3, 8, 7, 0), back: i64::MAX };
        let fri = at(2026, 3, 6, 15, 0); // 10:00 local
        let n = next(Repeat::Daily, (9, 0), fri, &z);
        assert_eq!(local(&z, n), (2026, 3, 7, 9, 0));
        let n = next(Repeat::Daily, (9, 0), n, &z);
        assert_eq!((local(&z, n), n), ((2026, 3, 8, 9, 0), at(2026, 3, 8, 13, 0)), "9:00 stays 9:00 after the change");
        let n = next(Repeat::Weekdays, (9, 0), n, &z);
        assert_eq!(local(&z, n), (2026, 3, 9, 9, 0));
        // Set back at 06:00 UTC on 1 Nov (1:00 to 2:00 local happens twice): 1:30 runs once that day.
        let z = Dst { switch: 0, back: at(2026, 11, 1, 6, 0) };
        let first = next(Repeat::Daily, (1, 30), at(2026, 11, 1, 4, 0), &z);
        assert_eq!(first, at(2026, 11, 1, 5, 30));
        assert_eq!(local(&z, next(Repeat::Daily, (1, 30), first, &z)), (2026, 11, 2, 1, 30));
        // Midnight: "at midnight" and "every day at 0:00" are the coming midnight; a minute before it is not past it.
        let late = at(2026, 12, 31, 23, 59);
        assert_eq!(local(&UTC, next(Repeat::Daily, (0, 0), late, &UTC)), (2027, 1, 1, 0, 0));
        let m = parse("at midnight run Backup", late, &UTC, &pc()).unwrap().unwrap();
        assert_eq!(m.next, late + 60);
        assert_eq!(local(&UTC, next(Repeat::Daily, (23, 59), late, &UTC)), (2027, 1, 1, 23, 59));
        // This PC's zone reads back what it wrote.
        assert_eq!(Here.utc(Here.local(late)), late);
    }

    #[test]
    fn due_items_run_once_and_missed_ones_are_told_not_run() {
        let now = at(2026, 12, 21, 9, 0);
        let once =
            Item { what: "run Fill Name".into(), remind: false, repeat: Repeat::Once, at: None, next: now - 5, own: false };
        let daily = Item { what: "run Morning setup".into(), repeat: Repeat::Weekdays, at: Some((9, 0)), ..once.clone() };
        let old = Item { what: "call the shop".into(), remind: true, next: now - 3 * 3600, ..once.clone() };
        let mut v = vec![once.clone(), daily.clone(), old.clone()];
        let (run, missed) = due(&mut v, now, GRACE, &UTC, &|_| false);
        assert_eq!((run, missed), (vec![once, daily], vec![old]));
        assert_eq!(v.len(), 1, "only the repeating one stays");
        assert_eq!(local(&UTC, v[0].next), (2026, 12, 22, 9, 0));
        let (run, missed) = due(&mut v, now + 30, GRACE, &UTC, &|_| false);
        assert!(run.is_empty() && missed.is_empty(), "ran once");
        // At start (grace 0) anything past was missed while off: told, not run.
        let mut v = vec![Item { next: now - 1, ..v[0].clone() }];
        let (run, missed) = due(&mut v, now, 0, &UTC, &|_| false);
        assert_eq!((run.len(), missed.len()), (0, 1));
    }

    /// r35t: the PC clock set back after a run never runs it twice; set forward past an item, it is told, not run.
    #[test]
    fn a_changed_clock_never_runs_twice_or_late() {
        let now = at(2026, 12, 21, 9, 0);
        let daily = Item {
            what: "run Morning setup".into(),
            remind: false,
            repeat: Repeat::Daily,
            at: Some((9, 0)),
            next: now,
            own: false,
        };
        let mut v = vec![daily.clone()];
        assert_eq!(due(&mut v, now, GRACE, &UTC, &|_| false).0.len(), 1);
        let back = due(&mut v, now - 3600, GRACE, &UTC, &|_| false);
        let again = due(&mut v, now + 60, GRACE, &UTC, &|_| false);
        assert!(back.0.is_empty() && again.0.is_empty(), "the clock an hour back: not again today");
        let once =
            Item { what: "call the shop".into(), remind: true, repeat: Repeat::Once, at: None, next: now + 600, own: false };
        let mut v = vec![once];
        let (run, missed) = due(&mut v, now + 5 * 3600, GRACE, &UTC, &|_| false);
        assert_eq!((run.len(), missed.len(), v.len()), (0, 1, 0), "five hours forward: told once, nothing runs late");
    }

    /// r35m: a once-only request that waits for unlock stays in the file, however long; at the next start it is missed.
    #[test]
    fn a_waiting_once_request_stays_in_the_file() {
        let now = at(2026, 12, 21, 9, 0);
        let once =
            Item { what: "run Fill Name".into(), remind: false, repeat: Repeat::Once, at: None, next: now - 5, own: false };
        let mut v = vec![once.clone()];
        let (run, _) = due(&mut v, now, GRACE, &UTC, &|_| true);
        assert_eq!((run, v.len()), (vec![once.clone()], 1), "taken to wait, still in the file");
        let (run, missed) = due(&mut v, now + 3 * 3600, GRACE, &UTC, &|_| true);
        assert_eq!((run.len(), missed.len(), v.len()), (1, 0, 1), "locked for hours: still waiting, never missed");
        let (run, missed) = due(&mut v, now + 4 * 3600, 0, &UTC, &|_| true);
        assert_eq!((run.len(), missed.len(), v.len()), (0, 1, 0), "after a quit: told as missed at start");
    }

    /// r31s bug 25: a schedules.json with a weekday out of range (hand-edited, or from a later version) must not
    /// hang the scheduler: `next` never finds a day, the 20 s check stops for good and holds the file lock, so every
    /// "what is scheduled" or "cancel the 9:00 one" waits forever.
    #[test]
    fn r31s_25_a_bad_weekday_in_the_file_does_not_hang() {
        let dir = std::env::temp_dir().join(format!("sc-r31s-25-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("schedules.json");
        let bad = r#"{"what": "run Backup", "repeat": {"weekly": 7}, "at": [9, 0], "next": 1000}"#;
        let good = r#"{"what": "call the shop", "remind": true, "next": 1500}"#;
        std::fs::write(&f, format!("[{bad}, {good}]")).unwrap();
        let (tx, rx) = std::sync::mpsc::channel();
        let g = f.clone();
        std::thread::spawn(move || {
            let r = change(&g, |v| due(v, 2000, GRACE, &UTC, &|_| false));
            let _ = tx.send(r);
        });
        let (run, _) = rx.recv_timeout(Duration::from_secs(3)).expect("the scheduler hangs").unwrap();
        // The others run; the one that cannot be read stays in the file as it was.
        assert_eq!(run.iter().map(|i| i.what.as_str()).collect::<Vec<_>>(), ["call the shop"]);
        let kept = std::fs::read_to_string(&f).unwrap();
        assert!(kept.contains("\"weekly\": 7") && !kept.contains("call the shop"), "{kept}");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn the_settings_list_shows_and_cancels_one_item() {
        let it =
            |what: &str, remind, repeat, next| Item { what: what.into(), remind, repeat, at: Some((9, 0)), next, own: false };
        let now = at(2026, 12, 21, 8, 0);
        let mut v =
            vec![it("run Backup", false, Repeat::Weekdays, now + 3600), it("call the shop", true, Repeat::Once, now + 60)];
        let l = listed(&v, now, &UTC);
        assert_eq!(
            l[0],
            serde_json::json!({"what": "run Backup", "when": "every weekday at 9:00, next today", "remind": false, "repeats": true, "next": now + 3600})
        );
        assert_eq!((l[1]["remind"].as_bool(), l[1]["when"].as_str()), (Some(true), Some("today at 8:01")));
        // Only the exact item goes; one changed since the list was shown stays.
        assert!(!cancel_exact(&mut v, "run Backup", now));
        assert!(cancel_exact(&mut v, "run Backup", now + 3600));
        assert_eq!(v.len(), 1);
    }

    #[test]
    fn cancel_leaves_other_requests_alone() {
        let it = |what: &str, remind| Item { what: what.into(), remind, repeat: Repeat::Once, at: None, next: 1000, own: false };
        let mut v = vec![it("open my email", false), it("call the shop", true)];
        assert_eq!(cancel(&mut v, "delete the email", &UTC), None);
        assert_eq!(cancel(&mut v, "remove everything", &UTC), None);
        assert!(cancel(&mut v, "cancel all reminders", &UTC).is_some());
        assert_eq!(v, vec![it("open my email", false)]);
    }

    #[test]
    fn r35e_a_request_for_later_wakes_the_pc_only_when_asked() {
        let it = |what: &str, remind, next| Item { what: what.into(), remind, repeat: Repeat::Once, at: None, next, own: false };
        let v = vec![it("call", true, 100), it("Fill Name", false, 300), it("Morning", false, 200)];
        assert_eq!(wake_at(&v, false, 0), None, "off by default: nothing wakes the PC");
        assert_eq!(wake_at(&v, true, 0), Some(200), "the next request; a reminder does not wake it");
        assert_eq!(wake_at(&v[..1], true, 0), None);
        assert_eq!(wake_at(&v, true, 250), Some(300), "r35m: one past its time waits for unlock, wakes nothing");
    }

    /// r35e: on a locked PC a due request says so once and starts on unlock (a fake clock and lock).
    #[tokio::test(start_paused = true)]
    async fn r35e_a_locked_pc_waits_for_unlock_and_says_so_once() {
        use std::sync::atomic::{AtomicBool, AtomicU32, Ordering::SeqCst};
        let (locked, said) = (Arc::new(AtomicBool::new(true)), AtomicU32::new(0));
        let l = locked.clone();
        tokio::spawn(async move {
            tokio::time::sleep(Duration::from_secs(3600)).await;
            l.store(false, SeqCst);
        });
        let began = tokio::time::Instant::now();
        after_unlock(|| locked.load(SeqCst), || _ = said.fetch_add(1, SeqCst)).await;
        let waited = began.elapsed().as_secs();
        assert!((3600..=3601).contains(&waited), "started on unlock, not before: {waited} s");
        assert_eq!(said.load(SeqCst), 1);
        // Unlocked: it starts at once and says nothing.
        after_unlock(|| false, || _ = said.fetch_add(1, SeqCst)).await;
        assert_eq!(said.load(SeqCst), 1);
    }

    #[test]
    fn saved_listed_and_cancelled() {
        let dir = std::env::temp_dir().join(format!("sc-schedule-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("schedules.json");
        assert!(words("what is scheduled?", &f).unwrap().unwrap().0.contains("Nothing"));
        assert_eq!(words("every weekday at 9:00 run Morning setup", &f).unwrap().unwrap().1, "Applied");
        assert!(words("remind me at 5 to call the shop", &f).unwrap().is_ok());
        let saved = load(&f).unwrap();
        assert_eq!(saved.len(), 2);
        assert!(!dir.join("schedules.tmp").exists());
        let listed = words("What's scheduled", &f).unwrap().unwrap().0;
        assert!(listed.contains("Morning setup") && listed.contains("call the shop"), "{listed}");
        assert!(words("cancel the download", &f).is_none(), "not about the schedule");
        assert_eq!(words("cancel the 9:00 one", &f).unwrap().unwrap().0, "Cancelled: run Morning setup.");
        assert_eq!(load(&f).unwrap().len(), 1);
        assert!(tool(&serde_json::json!({"do": "cancel", "what": "shop"}), &f).starts_with("Cancelled"));
        assert!(tool(&serde_json::json!({"do": "add", "when": "in 2 hours", "what": "run Backup"}), &f).starts_with("Okay"));
        assert_eq!(load(&f).unwrap()[0].what, "run Backup");
        // A damaged file is kept, not saved over.
        std::fs::write(&f, b"{broken").unwrap();
        assert!(words("in 5 minutes run Backup", &f).unwrap().is_err());
        assert_eq!(std::fs::read(&f).unwrap(), b"{broken");
        let _ = std::fs::remove_dir_all(&dir);
    }
}
