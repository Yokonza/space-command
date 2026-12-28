//! Windows settings and system controls (r25d), matched and run by fixed code without AI: Settings pages,
//! volume, brightness, radios, night light, lock, Recycle Bin, sleep, restart, shut down. Each change is read back.
//! Windows code sits in `os` so other systems can add their own later.

use crate::instant::Instant;

#[derive(Debug, Clone, PartialEq)]
pub enum Level {
    Up,
    Down,
    To(u8),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Radio {
    Wifi,
    Bluetooth,
    /// Airplane mode: every radio. Windows has no public switch for the mode itself.
    All,
}

/// Calls that cannot be taken back from here. Tests stop at them with a fake.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Final {
    Lock,
    EmptyBin,
    Sleep,
    Restart,
    ShutDown,
}

#[derive(Debug, Clone, PartialEq)]
pub enum Setting {
    /// Settings page: its name and its `ms-settings:` page.
    Page(&'static str, &'static str),
    Volume(Level),
    Brightness(Level),
    Radio(Radio, bool),
    NightLight(bool),
    DoNotDisturb(bool),
    Final(Final),
    /// "what time is it"; true: "what day is it", the date. Read, not set.
    Clock(bool),
}
use Setting::*;

/// Names people use for a Settings page, its title and its `ms-settings:` page. First match wins.
const PAGES: &[(&[&str], &str, &str)] = &[
    (&["display", "screen", "resolution", "scale", "scaling"], "Display", "display"),
    (&["graphics"], "Graphics", "display-advancedgraphics"),
    (&["night light"], "Night light", "nightlight"),
    (&["sound", "audio", "volume", "speakers", "microphone"], "Sound", "sound"),
    (&["notifications", "do not disturb", "focus", "focus assist"], "Notifications", "notifications"),
    (&["power", "sleep", "power and sleep", "power and battery"], "Power", "powersleep"),
    (&["battery", "battery saver"], "Battery", "batterysaver"),
    (&["storage", "disk", "storage sense"], "Storage", "storagesense"),
    (&["multitasking", "snap"], "Multitasking", "multitasking"),
    (&["clipboard"], "Clipboard", "clipboard"),
    (&["remote desktop"], "Remote Desktop", "remotedesktop"),
    (&["about", "about this pc", "about my pc", "pc name", "device specs", "system"], "About", "about"),
    (&["bluetooth", "devices", "bluetooth and devices"], "Bluetooth and devices", "bluetooth"),
    (&["printers", "printer", "printers and scanners", "scanners"], "Printers", "printers"),
    (&["mouse"], "Mouse", "mousetouchpad"),
    (&["touchpad"], "Touchpad", "devices-touchpad"),
    (&["typing", "keyboard"], "Typing", "typing"),
    (&["pen", "pen and windows ink"], "Pen", "pen"),
    (&["autoplay"], "AutoPlay", "autoplay"),
    (&["usb"], "USB", "usb"),
    (&["camera", "cameras", "webcam"], "Cameras", "camera"),
    (&["network", "internet", "network and internet"], "Network", "network-status"),
    (&["wifi", "wi-fi", "wi fi", "wireless"], "Wi-Fi", "network-wifi"),
    (&["ethernet"], "Ethernet", "network-ethernet"),
    (&["vpn"], "VPN", "network-vpn"),
    (&["hotspot", "mobile hotspot"], "Mobile hotspot", "network-mobilehotspot"),
    (&["airplane mode", "aeroplane mode", "flight mode"], "Airplane mode", "network-airplanemode"),
    (&["proxy"], "Proxy", "network-proxy"),
    (&["personalisation", "personalization"], "Personalisation", "personalization"),
    (&["background", "wallpaper", "desktop background"], "Background", "personalization-background"),
    (&["colours", "colors", "colour", "color", "dark mode", "light mode"], "Colours", "colors"),
    (&["themes", "theme"], "Themes", "themes"),
    (&["lock screen"], "Lock screen", "lockscreen"),
    (&["start", "start menu"], "Start", "personalization-start"),
    (&["taskbar"], "Taskbar", "taskbar"),
    (&["fonts", "font"], "Fonts", "fonts"),
    (&["apps", "installed apps", "apps and features", "programs", "uninstall"], "Installed apps", "appsfeatures"),
    (&["default apps", "default browser", "default programs"], "Default apps", "defaultapps"),
    (&["startup", "startup apps"], "Startup apps", "startupapps"),
    (&["optional features"], "Optional features", "optionalfeatures"),
    (&["maps", "offline maps"], "Offline maps", "maps"),
    (&["accounts", "account"], "Accounts", "accounts"),
    (&["your info", "my info"], "Your info", "yourinfo"),
    (&["email", "email and accounts"], "Email and accounts", "emailandaccounts"),
    (
        &["sign-in", "sign in", "sign-in options", "sign in options", "password", "pin", "windows hello"],
        "Sign-in options",
        "signinoptions",
    ),
    (&["family"], "Family", "family"),
    (&["other users", "users"], "Other users", "otherusers"),
    (&["time", "date", "date and time", "time and date", "time zone", "clock"], "Date and time", "dateandtime"),
    (&["language", "languages", "language and region"], "Language", "regionlanguage"),
    (&["region", "region format"], "Region", "regionformatting"),
    (&["speech"], "Speech", "speech"),
    (&["gaming", "game bar"], "Game Bar", "gaming-gamebar"),
    (&["game mode"], "Game Mode", "gaming-gamemode"),
    (&["accessibility", "ease of access"], "Accessibility", "easeofaccess"),
    (&["text size"], "Text size", "easeofaccess-display"),
    (&["narrator"], "Narrator", "easeofaccess-narrator"),
    (&["magnifier"], "Magnifier", "easeofaccess-magnifier"),
    (&["contrast themes", "high contrast"], "Contrast themes", "easeofaccess-highcontrast"),
    (&["captions"], "Captions", "easeofaccess-closedcaptioning"),
    (&["privacy", "privacy and security"], "Privacy", "privacy"),
    (&["camera privacy", "camera permissions"], "Camera privacy", "privacy-webcam"),
    (&["microphone privacy", "microphone permissions"], "Microphone privacy", "privacy-microphone"),
    (&["location", "location privacy"], "Location", "privacy-location"),
    (&["windows security", "security", "antivirus", "virus protection"], "Windows Security", "windowsdefender"),
    (&["update", "updates", "windows update", "windows updates"], "Windows Update", "windowsupdate"),
    (&["recovery", "reset this pc"], "Recovery", "recovery"),
    (&["activation"], "Activation", "activation"),
    (&["troubleshoot", "troubleshooting"], "Troubleshoot", "troubleshoot"),
    (&["developers", "for developers", "developer mode"], "For developers", "developers"),
    (&["backup", "windows backup"], "Windows Backup", "backup"),
];

/// Toggled things and their names.
type Make = fn(bool) -> Setting;
const SWITCHES: &[(&[&str], Make)] = &[
    (&["wifi", "wi-fi", "wi fi", "wireless"], |on| Radio(Radio::Wifi, on)),
    (&["bluetooth"], |on| Radio(Radio::Bluetooth, on)),
    (&["airplane mode", "aeroplane mode", "flight mode"], |on| Radio(Radio::All, !on)), // mode on = radios off
    (&["night light", "night mode", "blue light filter"], NightLight),
    (&["do not disturb", "dnd", "focus", "focus mode", "focus assist"], DoNotDisturb),
];

const MEDIA: &[(&[&str], &str)] = &[
    (&["pause the music", "pause music", "play music", "resume music", "pause the song", "play the music"], "playpause"),
    (&["skip song", "skip this song", "skip track"], "nexttrack"),
    (&["last song", "go back a song"], "prevtrack"),
];

const FINALS: &[(&[&str], Final)] = &[
    (
        &[
            "lock pc",
            "lock the pc",
            "lock my pc",
            "lock the computer",
            "lock my computer",
            "lock the screen",
            "lock my screen",
            "lock screen now",
        ],
        Final::Lock,
    ),
    (&["empty the recycle bin", "empty recycle bin", "clear the recycle bin"], Final::EmptyBin),
    (&["go to sleep", "put the pc to sleep", "put the computer to sleep", "sleep the pc"], Final::Sleep),
    (
        &["restart the pc", "restart my pc", "restart the computer", "restart my computer", "restart windows", "reboot the pc"],
        Final::Restart,
    ),
    (
        &[
            "shut down",
            "shutdown",
            "shut down the pc",
            "shut down my pc",
            "shut down the computer",
            "turn off the pc",
            "turn off the computer",
            "power off",
        ],
        Final::ShutDown,
    ),
];

/// What `lower` (lower case, no "please", no end mark) asks for. `None`: not a system command.
pub fn parse(lower: &str) -> Option<Instant> {
    let asked = ["can you ", "could you "].iter().fold(lower.trim(), |s, p| s.strip_prefix(p).unwrap_or(s));
    // "i want to sleep" is about the person, not the PC.
    if let Some((_, f)) = FINALS.iter().find(|(w, _)| w.contains(&asked)) {
        return Some(Instant::System(Final(*f)));
    }
    let s = ["i want to ", "i'd like to "].iter().fold(asked, |s, p| s.strip_prefix(p).unwrap_or(s));
    let one = |list: &[&str]| list.contains(&s);
    if let Some((_, k)) = MEDIA.iter().find(|(w, _)| one(w)) {
        return Some(Instant::Keys(k));
    }
    if one(&[
        "show desktop",
        "show the desktop",
        "show my desktop",
        "minimise everything",
        "minimize everything",
        "minimise all",
        "minimize all",
        "hide all windows",
    ]) {
        return Some(Instant::Keys("win+d"));
    }
    if one(&["task manager", "open task manager", "start task manager", "show task manager"]) {
        return Some(Instant::Open("task manager".into()));
    }
    if one(&[
        "mute the volume",
        "mute the sound",
        "mute audio",
        "mute volume",
        "turn off the sound",
        "silence",
        "mute it",
        "mute sound",
    ]) {
        return Some(Instant::Mute(true));
    }
    if one(&["settings", "open settings", "windows settings", "open windows settings", "open the settings"]) {
        return Some(Instant::System(Page("Settings", "")));
    }
    level(s).or_else(|| switch(s)).or_else(|| page(s)).map(Instant::System)
}

fn level(s: &str) -> Option<Setting> {
    // r33y: "a bit", "a little" only soften it: "turn the volume down a little" is "turn the volume down".
    let s = ["a bit ", "a little ", "a little bit "].iter().fold(s, |s, p| s.strip_prefix(p).unwrap_or(s));
    let s = [" a little bit", " a bit", " a little", " slightly"].iter().fold(s, |s, p| s.strip_suffix(p).unwrap_or(s));
    if ["half volume", "volume half", "volume at half", "half the volume", "set the volume to half"].contains(&s) {
        return Some(Volume(Level::To(50)));
    }
    let named = |what: fn(Level) -> Setting, names: &[&str]| around(s, names).map(|(b, a)| (what, b, a));
    let Some((what, b, a)) =
        named(Volume, &["volume", "sound"]).or_else(|| named(Brightness, &["screen brightness", "brightness"]))
    else {
        return match s {
            "louder" | "turn it up" | "make it louder" | "too quiet" | "its too quiet" | "it's too quiet" | "i can't hear it" => {
                Some(Volume(Level::Up))
            }
            "quieter" | "turn it down" | "make it quieter" | "too loud" | "its too loud" | "it's too loud" | "softer" => {
                Some(Volume(Level::Down))
            }
            "brighter" | "make the screen brighter" => Some(Brightness(Level::Up)),
            "dimmer" | "darker" | "dim the screen" | "make the screen darker" => Some(Brightness(Level::Down)),
            _ => None,
        };
    };
    let lead =
        |words: &[&str]| words.iter().any(|w| [w.to_string(), format!("{w} the"), format!("{w} my")].contains(&b.to_string()));
    let level = if let Some(n) = number(a).filter(|_| b.is_empty() || lead(&["set", "change", "turn", "put", "make"])) {
        (n <= 100).then_some(Level::To(n as u8))?
    } else if ["max", "maximum", "full"].contains(&b) && a.is_empty()
        || ["max", "maximum", "full", "to max", "to maximum", "to full"].contains(&a) && (b.is_empty() || lead(&["set", "turn"]))
    {
        Level::To(100)
    } else if a == "up" && (b.is_empty() || lead(&["turn"])) || a.is_empty() && lead(&["increase", "raise", "turn up"]) {
        Level::Up
    } else if a == "down" && (b.is_empty() || lead(&["turn"]))
        || a.is_empty() && lead(&["decrease", "lower", "reduce", "turn down"])
    {
        Level::Down
    } else {
        return None;
    };
    Some(what(level))
}

/// The words before and after the first of `names` found as whole words: "set the volume to 30" gives "set the", "to 30".
fn around<'a>(s: &'a str, names: &[&str]) -> Option<(&'a str, &'a str)> {
    names.iter().find_map(|n| {
        let i = s.find(n)?;
        let (b, a) = (&s[..i], &s[i + n.len()..]);
        ((b.is_empty() || b.ends_with(' ')) && (a.is_empty() || a.starts_with(' '))).then(|| (b.trim(), a.trim()))
    })
}

/// "30", "30%", "30 percent", "to 30 %": the first whole number.
fn number(s: &str) -> Option<u32> {
    let t = s.trim().trim_start_matches("to ").trim_start_matches("at ").trim();
    let t = t.strip_suffix("percent").or_else(|| t.strip_suffix("per cent")).unwrap_or(t).trim().trim_end_matches('%').trim();
    t.bytes().all(|b| b.is_ascii_digit()).then(|| t.parse().ok()).flatten()
}

fn switch(s: &str) -> Option<Setting> {
    let on_words = ["turn on", "switch on", "enable", "start", "on"];
    let off_words = ["turn off", "switch off", "disable", "stop", "off", "end"];
    for (names, make) in SWITCHES {
        for n in *names {
            for the in ["", "the ", "my "] {
                for (words, on) in [(&on_words[..], true), (&off_words[..], false)] {
                    for w in words.iter() {
                        let front = format!("{w} {the}{n}");
                        let back = format!("{the}{n} {w}");
                        let turn_back = format!("turn {the}{n} {w}");
                        let switch_back = format!("switch {the}{n} {w}");
                        if [front, back, turn_back, switch_back].contains(&s.to_string()) {
                            return Some(make(on));
                        }
                    }
                }
            }
        }
    }
    None
}

fn page(s: &str) -> Option<Setting> {
    let s =
        ["show me ", "take me to ", "open ", "show ", "go to ", "change "].iter().fold(s, |s, p| s.strip_prefix(p).unwrap_or(s));
    let s = ["the ", "my "].iter().fold(s, |s, p| s.strip_prefix(p).unwrap_or(s));
    let name = s
        .strip_suffix(" in settings")
        .or_else(|| s.strip_suffix(" settings"))
        .or_else(|| s.strip_suffix(" setting"))
        .or_else(|| s.strip_prefix("settings for "))
        .or_else(|| s.strip_prefix("settings "))?
        .trim();
    let name = name.strip_prefix("the ").unwrap_or(name);
    PAGES.iter().find(|(names, _, _)| names.contains(&name)).map(|(_, title, uri)| Page(title, uri))
}

/// Runs `s` and reads the result back. `full`: the access level is "full", so nothing is asked first.
/// `ask`: asks the person; true is yes.
/// `person`: the person asked for it (typed, said, or named in their request), not the AI on its own.
pub fn run(s: &Setting, full: bool, person: bool, ask: &mut dyn FnMut(&str) -> bool) -> Result<String, String> {
    run_with(s, full, person, ask, &mut os::final_call)
}

/// `call` makes the calls that cannot be taken back; tests give a fake.
pub fn run_with(
    s: &Setting,
    full: bool,
    person: bool,
    ask: &mut dyn FnMut(&str) -> bool,
    call: &mut dyn FnMut(Final) -> Result<String, String>,
) -> Result<String, String> {
    match s {
        Page(title, uri) => os::open_page(title, uri),
        Clock(date) => Ok(crate::instant::clock_says(*date)),
        Volume(l) => {
            let now = os::volume()?;
            let was = os::volume_exact()?;
            let want = to(l, now, 10);
            os::set_volume(want)?;
            undo(format!("set the volume to {want}%"), Undo::Volume { level: was.0, mute: was.1 });
            let got = os::volume()?;
            Ok(if got == want {
                format!("Volume is {got}%")
            } else {
                format!("I set the volume to {want}%, but it reads {got}%")
            })
        }
        Brightness(l) => {
            let Some(now) = os::brightness()? else { return Ok(NO_BRIGHTNESS.into()) };
            let want = to(l, now, 10);
            os::set_brightness(want)?;
            undo(format!("set the brightness to {want}%"), Undo::Brightness(now));
            let got = os::brightness()?.unwrap_or(0);
            Ok(if got == want {
                format!("Brightness is {got}%")
            } else {
                format!("I set brightness to {want}%, but it reads {got}%")
            })
        }
        Radio(r, on) => {
            let said = os::radio(*r, *on)?;
            if said.ends_with(" is on") || said.ends_with(" is off") {
                let which = match r {
                    Radio::Wifi => "wifi",
                    Radio::Bluetooth => "bluetooth",
                    Radio::All => "all",
                };
                undo(format!("turned {said}").replace(" is ", " "), Undo::Radio { which: which.into(), on: !on });
            }
            Ok(said)
        }
        NightLight(on) => {
            let was = os::night_light()?;
            if was == *on {
                return Ok(format!("Night light is already {}", if *on { "on" } else { "off" }));
            }
            os::set_night_light(*on)?;
            undo(format!("turned night light {}", if *on { "on" } else { "off" }), Undo::NightLight(was));
            let got = os::night_light()?;
            Ok(if got == *on {
                format!("Night light is {}", if *on { "on" } else { "off" })
            } else {
                "I changed night light, but Windows did not take it".into()
            })
        }
        DoNotDisturb(_) => {
            os::open_page("Notifications", "notifications")?;
            Ok("Windows lets no app switch Do not disturb directly. I opened Notifications settings: the switch is at the top"
                .into())
        }
        Final(f) => {
            let (title, no) = match f {
                Final::Lock => ("Lock the PC now?", "The PC stays unlocked: you said no"),
                Final::EmptyBin => (
                    "Empty the Recycle Bin? The files in it are deleted for good.",
                    "I did not empty the Recycle Bin: you said no",
                ),
                Final::Sleep => ("Put the PC to sleep now?", "The PC stays awake: you said no"),
                Final::Restart => {
                    ("Restart the PC now? Unsaved work in open apps may be lost.", "I did not restart: you said no")
                }
                Final::ShutDown => {
                    ("Shut down the PC now? Unsaved work in open apps may be lost.", "I did not shut down: you said no")
                }
            };
            // Owner, 19 Dec: Full skips the question only when the person asked; one the AI chose is always asked.
            let asks = !person || *f != Final::Lock && !full;
            if asks && !ask(title) {
                return Ok(no.into());
            }
            call(*f)
        }
    }
}

/// The speakers muted or not, through Windows' volume as `Volume` is (never a key at the window in front), kept for
/// "undo that" and read back.
pub fn mute(want: bool) -> Result<String, String> {
    let (level, was) = os::volume_exact()?;
    if was == want {
        return Ok(if want { "It is already muted" } else { "It is already not muted" }.into());
    }
    os::set_volume_exact(level, want)?;
    undo(if want { "muted the sound" } else { "turned the sound back on" }.into(), Undo::Volume { level, mute: was });
    Ok(match (os::volume_exact()?.1 == want, want) {
        (true, true) => "Muted",
        (true, false) => "Unmuted",
        (false, _) => "I tried to change the sound, but it stayed as it was",
    }
    .into())
}

/// Kept for "undo that" (point 3).
fn undo(what: String, how: Undo) {
    crate::journal_undo::push(what, how);
}
use crate::journal_undo::Undo;

const NO_BRIGHTNESS: &str = "This screen does not let Windows change its brightness. Use the buttons on the monitor";

/// The new percent: `step` up or down from `now`, or the one asked for.
fn to(l: &Level, now: u8, step: u8) -> u8 {
    match l {
        Level::Up => now.saturating_add(step).min(100),
        Level::Down => now.saturating_sub(step),
        Level::To(n) => (*n).min(100),
    }
}

/// Night light's state lives in one binary value. Byte 18 is 0x15 when on, 0x13 when off; when on, 0x10 0x00 sits
/// at 23. Bytes 10..15 are the change time (seconds, 7 bits a byte): Windows applies a value only when it is newer.
pub fn night_is_on(data: &[u8]) -> Result<bool, String> {
    let known = data.len() >= 25
        && data[..4] == [0x43, 0x42, 0x01, 0x00]
        && data[8..10] == [0x2A, 0x06]
        && data[15..18] == [0x2A, 0x2B, 0x0E];
    match data.get(18) {
        Some(0x15) if known && data[23..25] == [0x10, 0x00] => Ok(true),
        Some(0x13) if known => Ok(false),
        _ => Err("night light's setting is in a form I do not know, so I left it alone".into()),
    }
}

pub fn night_with(data: &[u8], on: bool, unix_secs: u64) -> Result<Vec<u8>, String> {
    let was = night_is_on(data)?;
    let mut d = data.to_vec();
    match (was, on) {
        (false, true) => {
            d[18] = 0x15;
            d.splice(23..23, [0x10, 0x00]);
        }
        (true, false) => {
            d[18] = 0x13;
            d.drain(23..25);
        }
        _ => {}
    }
    for (i, b) in d[10..15].iter_mut().enumerate() {
        *b = ((unix_secs >> (7 * i)) & 0x7F) as u8 | if i < 4 { 0x80 } else { 0 };
    }
    Ok(d)
}

#[cfg(windows)]
pub(crate) mod os {
    use super::{Final, NO_BRIGHTNESS, Radio};
    use std::process::Command;
    use std::time::{Duration, Instant};
    use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
    use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eConsole, eRender};
    use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
    use windows::core::{HSTRING, PCWSTR};

    fn err(what: &str) -> impl Fn(windows::core::Error) -> String + '_ {
        move |e| format!("I cannot {what}: {}", e.message())
    }

    pub fn open_page(title: &str, uri: &str) -> Result<String, String> {
        use windows::Win32::UI::Shell::ShellExecuteW;
        use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
        let target = HSTRING::from(format!("ms-settings:{uri}"));
        let r = unsafe { ShellExecuteW(None, &HSTRING::from("open"), &target, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        if r.0 as isize <= 32 {
            return Err(format!("Windows did not open {title} settings"));
        }
        // Proof: the Settings window comes to the front.
        let end = Instant::now() + Duration::from_secs(4);
        while Instant::now() < end {
            if front_title().starts_with("Settings") {
                return Ok(if uri.is_empty() { "Opened Settings".into() } else { format!("Opened {title} settings") });
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        Ok(format!("I asked Windows to open {title} settings, but I did not see the Settings window come up"))
    }

    fn front_title() -> String {
        use windows::Win32::UI::WindowsAndMessaging::{GetForegroundWindow, GetWindowTextW};
        let mut buf = [0u16; 128];
        let n = unsafe { GetWindowTextW(GetForegroundWindow(), &mut buf) };
        String::from_utf16_lossy(&buf[..n.max(0) as usize])
    }

    fn speakers() -> Result<IAudioEndpointVolume, String> {
        let no = err("reach the speakers");
        unsafe {
            let _ = crate::com();
            let devices: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL).map_err(&no)?;
            let speakers = devices.GetDefaultAudioEndpoint(eRender, eConsole).map_err(&no)?;
            speakers.Activate(CLSCTX_ALL, None).map_err(&no)
        }
    }

    /// Percent, muted or not: setting it unmutes.
    pub fn volume() -> Result<u8, String> {
        let v = speakers()?;
        let no = err("read the volume");
        unsafe { Ok((v.GetMasterVolumeLevelScalar().map_err(&no)? * 100.0).round() as u8) }
    }

    /// Exact scalar and mute, for backups and "undo that".
    pub fn volume_exact() -> Result<(f32, bool), String> {
        let v = speakers()?;
        let no = err("read the volume");
        unsafe { Ok((v.GetMasterVolumeLevelScalar().map_err(&no)?, v.GetMute().map_err(&no)?.as_bool())) }
    }

    pub fn set_volume_exact(level: f32, mute: bool) -> Result<(), String> {
        let v = speakers()?;
        let no = err("change the volume");
        unsafe {
            v.SetMasterVolumeLevelScalar(level, std::ptr::null()).map_err(&no)?;
            v.SetMute(mute, std::ptr::null()).map_err(&no)
        }
    }

    pub fn set_volume(percent: u8) -> Result<(), String> {
        set_volume_exact(percent as f32 / 100.0, false)
    }

    // shortcut: brightness goes through PowerShell's WMI cmdlets (about half a second); call WMI over COM if it must be faster.
    fn wmi(script: &str) -> Result<Result<String, String>, String> {
        let out = Command::new(crate::win_exe(crate::POWERSHELL))
            .args(["-NoProfile", "-NonInteractive", "-Command", script])
            .output()
            .map_err(|e| format!("I cannot ask Windows for the brightness: {e}"))?;
        let text = String::from_utf8_lossy(&out.stdout).trim().to_string();
        Ok(if out.status.success() { Ok(text) } else { Err(String::from_utf8_lossy(&out.stderr).to_string()) })
    }

    /// `None`: this screen has no brightness Windows can change (most desktop monitors).
    pub fn brightness() -> Result<Option<u8>, String> {
        match wmi(
            "(Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightness -ErrorAction Stop | Select-Object -First 1).CurrentBrightness",
        )? {
            Ok(t) => Ok(t.parse().ok()),
            Err(_) => Ok(None),
        }
    }

    pub fn set_brightness(percent: u8) -> Result<(), String> {
        let script = format!(
            "Get-CimInstance -Namespace root/wmi -ClassName WmiMonitorBrightnessMethods -ErrorAction Stop | Select-Object -First 1 | Invoke-CimMethod -MethodName WmiSetBrightness -Arguments @{{Timeout=1;Brightness={percent}}} -ErrorAction Stop | Out-Null"
        );
        wmi(&script)?.map(|_| ()).map_err(|_| NO_BRIGHTNESS.into())
    }

    pub fn radio(which: Radio, on: bool) -> Result<String, String> {
        use windows::Devices::Radios::{Radio as R, RadioAccessStatus, RadioKind, RadioState};
        let no = err("reach the radios");
        let kind = |k: RadioKind| match which {
            Radio::Wifi => k == RadioKind::WiFi,
            Radio::Bluetooth => k == RadioKind::Bluetooth,
            Radio::All => k == RadioKind::WiFi || k == RadioKind::Bluetooth || k == RadioKind::MobileBroadband,
        };
        let name = match which {
            Radio::Wifi => "Wi-Fi",
            Radio::Bluetooth => "Bluetooth",
            Radio::All => "Every radio",
        };
        let want = if on { RadioState::On } else { RadioState::Off };
        let state = if on { "on" } else { "off" };
        let _ = crate::com();
        if R::RequestAccessAsync().and_then(|a| a.join()).map_err(&no)? != RadioAccessStatus::Allowed {
            return Ok(format!("Windows did not let me switch {name}. You can switch it in Quick Settings"));
        }
        let all = R::GetRadiosAsync().and_then(|a| a.join()).map_err(&no)?;
        let (mut found, mut changed) = (0, 0);
        for i in 0..all.Size().map_err(&no)? {
            let r = all.GetAt(i).map_err(&no)?;
            if !kind(r.Kind().map_err(&no)?) {
                continue;
            }
            found += 1;
            if r.State().map_err(&no)? == want {
                continue;
            }
            changed += 1;
            let done = r.SetStateAsync(want).and_then(|a| a.join()).map_err(&no)?;
            if done != RadioAccessStatus::Allowed || r.State().map_err(&no)? != want {
                return Ok(format!("Windows did not let me turn {name} {state}"));
            }
        }
        Ok(match (found, changed) {
            (0, _) => format!("This PC has no {name} radio"),
            (_, 0) => format!("{name} is already {state}"),
            _ => format!("{name} is {state}"),
        })
    }

    const NIGHT: &str = r"Software\Microsoft\Windows\CurrentVersion\CloudStore\Store\DefaultAccount\Current\default$windows.data.bluelightreduction.bluelightreductionstate\windows.data.bluelightreduction.bluelightreductionstate";

    pub fn night_bytes() -> Result<Vec<u8>, String> {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW};
        let mut buf = vec![0u8; 256];
        let mut n = buf.len() as u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(NIGHT),
                &HSTRING::from("Data"),
                RRF_RT_REG_BINARY,
                None,
                Some(buf.as_mut_ptr().cast()),
                Some(&mut n),
            )
        };
        if r.is_err() {
            return Err("I cannot read night light's setting. Open it once in Settings, Display, then ask again".into());
        }
        buf.truncate(n as usize);
        Ok(buf)
    }

    pub fn put_night_bytes(data: &[u8]) -> Result<(), String> {
        use windows::Win32::System::Registry::{HKEY_CURRENT_USER, REG_BINARY, RegSetKeyValueW};
        let r = unsafe {
            RegSetKeyValueW(
                HKEY_CURRENT_USER,
                &HSTRING::from(NIGHT),
                &HSTRING::from("Data"),
                REG_BINARY.0,
                Some(data.as_ptr().cast()),
                data.len() as u32,
            )
        };
        r.ok().map_err(|e| format!("I cannot change night light: {}", e.message()))
    }

    pub fn night_light() -> Result<bool, String> {
        super::night_is_on(&night_bytes()?)
    }

    pub fn set_night_light(on: bool) -> Result<(), String> {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        put_night_bytes(&super::night_with(&night_bytes()?, on, now)?)
    }

    pub fn bin_items() -> Result<i64, String> {
        use windows::Win32::UI::Shell::{SHQUERYRBINFO, SHQueryRecycleBinW};
        let mut info = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, ..Default::default() };
        unsafe { SHQueryRecycleBinW(PCWSTR::null(), &mut info) }.map_err(err("read the Recycle Bin"))?;
        Ok(info.i64NumItems)
    }

    /// The real calls that cannot be taken back. Never reached by a test.
    pub fn final_call(f: Final) -> Result<String, String> {
        match f {
            Final::Lock => unsafe { windows::Win32::System::Shutdown::LockWorkStation() }
                .map(|_| "Locked".into())
                .map_err(err("lock the PC")),
            Final::EmptyBin => {
                use windows::Win32::UI::Shell::{SHERB_NOCONFIRMATION, SHERB_NOPROGRESSUI, SHERB_NOSOUND, SHEmptyRecycleBinW};
                if bin_items()? == 0 {
                    return Ok("The Recycle Bin is already empty".into());
                }
                let _ = unsafe {
                    SHEmptyRecycleBinW(None, PCWSTR::null(), SHERB_NOCONFIRMATION | SHERB_NOPROGRESSUI | SHERB_NOSOUND)
                };
                let left = bin_items()?;
                Ok(if left == 0 {
                    "Emptied the Recycle Bin".into()
                } else {
                    format!("{left} items are still in the Recycle Bin")
                })
            }
            Final::Sleep => {
                let ok = unsafe { windows::Win32::System::Power::SetSuspendState(0, 0, 0) } != 0;
                if ok { Ok("The PC slept and is awake again".into()) } else { Err("Windows did not put the PC to sleep".into()) }
            }
            Final::Restart | Final::ShutDown => {
                // The same 10 seconds and the same "stop" as the person's plain order (r33q).
                let p = if f == Final::Restart { sc_core::pc::Power::Restart } else { sc_core::pc::Power::Shutdown };
                let d = crate::pc::power::order(p);
                if d.done { Ok(d.said) } else { Err(d.said) }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::instant::Instant::{Keys, Mute, Open, System};

    #[test]
    fn phrases() {
        let table: &[(&str, Option<Instant>)] = &[
            ("open display settings", Some(System(Page("Display", "display")))),
            ("display settings", Some(System(Page("Display", "display")))),
            ("open the sound settings", Some(System(Page("Sound", "sound")))),
            ("go to wifi settings", Some(System(Page("Wi-Fi", "network-wifi")))),
            ("show me bluetooth settings", Some(System(Page("Bluetooth and devices", "bluetooth")))),
            ("open settings for default apps", Some(System(Page("Default apps", "defaultapps")))),
            ("open windows update settings", Some(System(Page("Windows Update", "windowsupdate")))),
            ("privacy settings", Some(System(Page("Privacy", "privacy")))),
            ("storage settings", Some(System(Page("Storage", "storagesense")))),
            ("about settings", Some(System(Page("About", "about")))),
            ("open apps settings", Some(System(Page("Installed apps", "appsfeatures")))),
            ("open settings", Some(System(Page("Settings", "")))),
            ("settings", Some(System(Page("Settings", "")))),
            ("set volume to 30%", Some(System(Volume(Level::To(30))))),
            ("set the volume to 30 percent", Some(System(Volume(Level::To(30))))),
            ("volume 45", Some(System(Volume(Level::To(45))))),
            ("volume to 5 %", Some(System(Volume(Level::To(5))))),
            ("volume up", Some(System(Volume(Level::Up)))),
            ("turn the volume down", Some(System(Volume(Level::Down)))),
            ("turn volume up", Some(System(Volume(Level::Up)))),
            ("increase the volume", Some(System(Volume(Level::Up)))),
            ("lower the volume", Some(System(Volume(Level::Down)))),
            ("louder", Some(System(Volume(Level::Up)))),
            ("quieter", Some(System(Volume(Level::Down)))),
            ("a bit louder", Some(System(Volume(Level::Up)))),
            ("too loud", Some(System(Volume(Level::Down)))),
            ("turn the volume down a little", Some(System(Volume(Level::Down)))),
            ("volume down a bit", Some(System(Volume(Level::Down)))),
            ("half volume", Some(System(Volume(Level::To(50))))),
            ("a bit brighter", Some(System(Brightness(Level::Up)))),
            ("volume max", Some(System(Volume(Level::To(100))))),
            ("max volume", Some(System(Volume(Level::To(100))))),
            ("can you set the brightness to 70", Some(System(Brightness(Level::To(70))))),
            ("brightness up", Some(System(Brightness(Level::Up)))),
            ("lower the screen brightness", Some(System(Brightness(Level::Down)))),
            ("dim the screen", Some(System(Brightness(Level::Down)))),
            ("turn on wifi", Some(System(Radio(Radio::Wifi, true)))),
            ("turn wi-fi off", Some(System(Radio(Radio::Wifi, false)))),
            ("disable bluetooth", Some(System(Radio(Radio::Bluetooth, false)))),
            ("bluetooth on", Some(System(Radio(Radio::Bluetooth, true)))),
            ("turn on airplane mode", Some(System(Radio(Radio::All, false)))),
            ("airplane mode off", Some(System(Radio(Radio::All, true)))),
            ("turn the night light on", Some(System(NightLight(true)))),
            ("night light off", Some(System(NightLight(false)))),
            ("turn on do not disturb", Some(System(DoNotDisturb(true)))),
            ("stop focus", Some(System(DoNotDisturb(false)))),
            ("pause the music", Some(Keys("playpause"))),
            ("skip song", Some(Keys("nexttrack"))),
            ("previous", None),
            ("next", None),
            ("skip", None),
            ("resume", None),
            ("lock the pc", Some(System(Final(Final::Lock)))),
            ("lock", None),
            ("i want to sleep", None),
            ("i'd like to go to sleep", None),
            ("sleep", None),
            ("empty the trash", None),
            ("reboot", None),
            ("can you restart the pc", Some(System(Final(Final::Restart)))),
            ("i want to open display settings", Some(System(Page("Display", "display")))),
            ("volume +10", None),
            ("open display in settings", Some(System(Page("Display", "display")))),
            ("open task manager", Some(Open("task manager".into()))),
            ("show desktop", Some(Keys("win+d"))),
            ("empty the recycle bin", Some(System(Final(Final::EmptyBin)))),
            ("go to sleep", Some(System(Final(Final::Sleep)))),
            ("restart the computer", Some(System(Final(Final::Restart)))),
            ("shut down", Some(System(Final(Final::ShutDown)))),
            ("mute the sound", Some(Mute(true))),
            // Not system commands: the AI or other instant commands take them.
            ("restart", None),
            ("restart the game", None),
            ("set volume to 300", None),
            ("open paint settings", None),
            ("what is the volume", None),
            ("turn on the lights in the kitchen", None),
            ("the volume of a sphere", None),
            ("brightness of the stars", None),
            ("open paint", None),
            ("lock the door", None),
            ("", None),
        ];
        for (text, want) in table {
            assert_eq!(&parse(text), want, "{text}");
        }
    }

    #[test]
    fn levels_stay_in_range() {
        assert_eq!(to(&Level::Up, 95, 10), 100);
        assert_eq!(to(&Level::Down, 4, 10), 0);
        assert_eq!(to(&Level::To(30), 80, 10), 30);
    }

    #[test]
    fn final_calls_ask_first_unless_full() {
        for f in [Final::Lock, Final::EmptyBin, Final::Sleep, Final::Restart, Final::ShutDown] {
            for (full, person, yes) in
                [(false, true, false), (false, true, true), (true, true, false), (true, false, false), (false, false, true)]
            {
                let (mut asked, mut called) = (0, vec![]);
                let r = run_with(
                    &Final(f),
                    full,
                    person,
                    &mut |_| {
                        asked += 1;
                        yes
                    },
                    &mut |c| {
                        called.push(c);
                        Ok("fake".into())
                    },
                );
                // Owner, 19 Dec: one the AI chose on its own is always asked, also under Full and for Lock.
                let asks = !person || f != Final::Lock && !full;
                assert_eq!(asked, asks as i32, "{f:?} full={full} person={person}");
                let goes = !asks || yes;
                assert_eq!(called, if goes { vec![f] } else { vec![] }, "{f:?} full={full} yes={yes}");
                assert_eq!(r.unwrap() == "fake", goes);
            }
        }
    }

    // Night light's value read from this PC, off.
    const OFF: &[u8] = &[
        0x43, 0x42, 0x01, 0x00, 0x0A, 0x02, 0x01, 0x00, 0x2A, 0x06, 0xCF, 0x8B, 0x83, 0xD3, 0x06, 0x2A, 0x2B, 0x0E, 0x13, 0x43,
        0x42, 0x01, 0x00, 0xD0, 0x0A, 0x02, 0xC6, 0x14, 0x88, 0xF1, 0xC2, 0xE1, 0xE2, 0xBB, 0xC6, 0xEE, 0x01, 0x00, 0x00, 0x00,
        0x00,
    ];

    #[test]
    fn night_light_value() {
        assert!(!night_is_on(OFF).unwrap());
        // The time in it is 1784726991 seconds.
        assert_eq!(night_with(OFF, false, 1784726991).unwrap(), OFF);
        let on = night_with(OFF, true, 1784727000).unwrap();
        assert!(night_is_on(&on).unwrap());
        assert_eq!(on.len(), OFF.len() + 2);
        assert_eq!(on[23..25], [0x10, 0x00]);
        let off = night_with(&on, false, 1784726991).unwrap();
        assert_eq!(off, OFF);
        assert!(night_is_on(&[1, 2, 3]).is_err());
    }

    const BACKUP: &str = r"D:\build\test-backups\system-settings";

    /// Puts back what an earlier run that did not finish left in the backup folder.
    fn restore_left() {
        let dir = std::path::Path::new(BACKUP);
        if let Ok(t) = std::fs::read_to_string(dir.join("volume.txt")) {
            let (bits, mute) = t.trim().split_once(' ').expect("volume backup");
            os::set_volume_exact(f32::from_bits(bits.parse().expect("bits")), mute == "true").expect("restore volume");
            std::fs::remove_file(dir.join("volume.txt")).expect("remove");
        }
        if let Ok(b) = std::fs::read(dir.join("night.bin")) {
            os::set_night_light(night_is_on(&b).expect("night backup")).expect("restore night light");
            std::fs::remove_file(dir.join("night.bin")).expect("remove");
        }
        if let Ok(t) = std::fs::read_to_string(dir.join("brightness.txt")) {
            os::set_brightness(t.trim().parse().expect("brightness")).expect("restore brightness");
            std::fs::remove_file(dir.join("brightness.txt")).expect("remove");
        }
    }

    fn timed(s: Setting) -> String {
        let t = std::time::Instant::now();
        let r = run(&s, false, true, &mut |_| panic!("nothing here asks")).expect("runs");
        eprintln!("bench {s:?}: {} ms: {r}", t.elapsed().as_millis());
        r
    }

    /// Changes volume, night light and brightness for real, each backed up on disk first and always put back.
    #[test]
    fn real_settings_come_back() {
        if crate::no_turn() {
            return;
        }
        std::fs::create_dir_all(BACKUP).expect("backup folder");
        restore_left();
        // Put back even when an assert below fails.
        struct Back;
        impl Drop for Back {
            fn drop(&mut self) {
                let _ = std::panic::catch_unwind(restore_left);
            }
        }
        let _back = Back;
        let dir = std::path::Path::new(BACKUP);

        let (level, mute) = os::volume_exact().expect("volume");
        std::fs::write(dir.join("volume.txt"), format!("{} {mute}", level.to_bits())).expect("backup");
        let r = (timed(Volume(Level::To(30))), timed(Volume(Level::Up)), timed(Volume(Level::Down)));
        // Muted at 60%: up goes to 70%, not 10% (review r25d #4).
        os::set_volume_exact(0.6, true).expect("mute");
        let muted_up = timed(Volume(Level::Up));
        restore_left();
        assert_eq!(os::volume_exact().expect("volume"), (level, mute), "volume put back exactly");
        assert_eq!(r, ("Volume is 30%".into(), "Volume is 40%".into(), "Volume is 30%".into()));
        assert_eq!(muted_up, "Volume is 70%");

        // On a new PC the setting is empty until its first use.
        if crate::in_room() {
            os::put_night_bytes(OFF).expect("night light");
        }
        let was = os::night_bytes().expect("night light");
        let on = night_is_on(&was).expect("night light form");
        std::fs::write(dir.join("night.bin"), &was).expect("backup");
        let flipped = timed(NightLight(!on));
        let back = timed(NightLight(on));
        restore_left();
        assert_eq!(night_is_on(&os::night_bytes().expect("night light")).expect("form"), on, "night light put back");
        assert_eq!(flipped, format!("Night light is {}", if on { "off" } else { "on" }));
        assert!(back.starts_with("Night light is"), "{back}");

        // A Settings page opens and is closed again; the person's own Settings window is never touched.
        let settings = || unsafe {
            use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
            FindWindowW(&windows::core::HSTRING::from("ApplicationFrameWindow"), &windows::core::HSTRING::from("Settings")).ok()
        };
        if settings().is_none() {
            let r = timed(Page("Sound", "sound"));
            if let Some(w) = settings() {
                use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_CLOSE};
                let _ = unsafe { PostMessageW(Some(w), WM_CLOSE, Default::default(), Default::default()) };
            }
            assert_eq!(r, "Opened Sound settings");
        }

        match os::brightness().expect("brightness") {
            None => assert_eq!(timed(Brightness(Level::Up)), NO_BRIGHTNESS),
            Some(b) => {
                std::fs::write(dir.join("brightness.txt"), b.to_string()).expect("backup");
                let r = timed(Brightness(Level::To(if b == 50 { 60 } else { 50 })));
                restore_left();
                assert_eq!(os::brightness().expect("brightness"), Some(b), "brightness put back");
                assert!(r.starts_with("Brightness is"), "{r}");
            }
        }
    }
}
