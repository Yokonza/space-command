//! Instant commands (part 12): "scroll down", "click 12", "open paint", matched by fixed code
//! without AI. Anything longer or unclear goes to the AI. To add a language, add tables like
//! `ENGLISH` and `ENGLISH_WITH_TEXT`, and its words for joining two requests.

#[derive(Debug, Clone, PartialEq)]
pub enum Instant {
    /// Keys from the known list, sent to the window in front.
    Keys(&'static str),
    /// Positive scrolls down.
    Scroll(i32),
    ClickNumber(u32),
    /// Number labels on the window in front: the first 48 (false) or the next 48 (true).
    ShowNumbers(bool),
    HideNumbers,
    ClickName(String),
    Type(String),
    Press(String),
    Open(String),
    Switch(String),
    Minimise,
    Maximise,
    Close,
    Screenshot,
    /// A screenshot of part of the screen, this window or a named control (r25b).
    Capture(sc_core::protocol::Capture),
    /// The sound should end up muted (true) or not (false), whatever it was before.
    Mute(bool),
    /// A built-in Windows app skill (`crate::system_apps`).
    App(crate::system_apps::Skill),
    /// A Windows setting or system control (system_settings.rs).
    System(crate::system_settings::Setting),
    /// Tab, history, reload and address keys: what they are depends on the program in front (`keys_for`).
    Nav(Nav),
    /// "again", "a bit more", "a bit less": the last scroll, volume or zoom, within 15 s (`again`).
    Again(Amount),
    /// "undo that": the last thing Space Command did (`crate::journal_undo`).
    Undo,
    /// "record the screen" or "record this window" (`window`), with the microphone only when asked.
    Record {
        window: bool,
        mic: bool,
    },
    StopRecording,
    /// r36o: "take dictation" (true), "stop dictation": the app listens and writes, Hands alone cannot.
    Dictate(bool),
    /// "what can I say": the app opens the list (`sc_core::instant::groups`); the answer is one sentence.
    Help,
}
use Instant::*;

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Nav {
    NewTab,
    CloseTab,
    NextTab,
    PrevTab,
    ReopenTab,
    Back,
    Forward,
    Reload,
    Address,
    NewWindow,
    PrivateWindow,
    /// r35p: subtitles on or off in the video player in front.
    Captions,
    /// r35p: a new folder in File Explorer.
    NewFolder,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Amount {
    Same,
    More,
    Less,
}

/// Words that mean the same thing, and what they do.
const ENGLISH: &[(&[&str], Instant)] = &[
    (&["scroll down", "down"], Scroll(5)),
    (&["scroll up", "up"], Scroll(-5)),
    (&["page down", "next page"], Keys("pagedown")),
    (&["page up", "previous page"], Keys("pageup")),
    (&["top", "go to top", "scroll to top", "go to the top"], Keys("ctrl+home")),
    (&["bottom", "go to bottom", "scroll to bottom", "go to the bottom"], Keys("ctrl+end")),
    (&["next tab", "go to the next tab", "switch tab"], Nav(Nav::NextTab)),
    (&["previous tab", "last tab", "go to the previous tab"], Nav(Nav::PrevTab)),
    (&["new tab", "open a new tab", "open new tab"], Nav(Nav::NewTab)),
    (&["close tab", "close this tab", "close the tab"], Nav(Nav::CloseTab)),
    (
        &[
            "reopen tab",
            "reopen the tab",
            "reopen closed tab",
            "reopen the closed tab",
            "reopen the last tab",
            "undo close tab",
            "bring back the tab",
            "bring the tab back",
            "open the closed tab",
            "open the closed tab again",
            "open the last closed tab",
        ],
        Nav(Nav::ReopenTab),
    ),
    (&["back", "go back"], Nav(Nav::Back)),
    (&["forward", "go forward"], Nav(Nav::Forward)),
    (
        &[
            "reload",
            "refresh",
            "reload the page",
            "refresh the page",
            "reload page",
            "refresh page",
            "reload this page",
            "refresh this page",
        ],
        Nav(Nav::Reload),
    ),
    (&["address bar", "go to the address bar", "focus the address bar", "select the address bar"], Nav(Nav::Address)),
    (&["new window", "open a new window", "open new window"], Nav(Nav::NewWindow)),
    (
        &[
            "private window",
            "new private window",
            "open a private window",
            "incognito",
            "incognito window",
            "new incognito window",
            "open an incognito window",
            "inprivate window",
            "new inprivate window",
        ],
        Nav(Nav::PrivateWindow),
    ),
    (
        &["find", "find on page", "find on the page", "find in page", "search the page", "search this page", "find on this page"],
        Keys("ctrl+f"),
    ),
    (&["select all", "select everything"], Keys("ctrl+a")),
    (&["copy", "copy that", "copy this", "copy it"], Keys("ctrl+c")),
    (&["paste", "paste it", "paste that", "paste here"], Keys("ctrl+v")),
    (&["clipboard history", "open clipboard history", "show clipboard history", "show me the clipboard history"], Keys("win+v")),
    (
        &[
            "take dictation",
            "take a dictation",
            "start dictation",
            "start dictating",
            "begin dictation",
            "dictation",
            "write what i say",
            "write down what i say",
            "type what i say",
            "write what i am saying",
            "write what i'm saying",
        ],
        Dictate(true),
    ),
    (&["stop dictation", "stop the dictation", "stop dictating", "end dictation"], Dictate(false)),
    // The program's own undo; "undo that" is Space Command's (`Undo`).
    (&["undo", "undo typing"], Keys("ctrl+z")),
    (&["redo", "redo that"], Keys("ctrl+y")),
    (
        &[
            "save",
            "save it",
            "save this",
            "save the file",
            "save file",
            "save this file",
            "save my file",
            "save this document",
            "save the document",
            "save my document",
            "save my work",
        ],
        Keys("ctrl+s"),
    ),
    (&["print", "print this", "print it", "print the page", "print page"], Keys("ctrl+p")),
    (&["zoom in", "bigger"], Keys("ctrl+plus")),
    (&["zoom out", "smaller"], Keys("ctrl+minus")),
    (&["reset zoom", "normal size", "reset the zoom", "zoom reset", "actual size"], Keys("ctrl+0")),
    (
        &["full screen", "fullscreen", "go full screen", "make it full screen", "exit full screen", "leave full screen"],
        Keys("f11"),
    ),
    // Windows' own last-used order: the window before this one.
    (
        &["next window", "previous window", "last window", "other window", "switch window", "switch windows", "switch back"],
        Keys("alt+tab"),
    ),
    (&["again", "do it again", "do that again", "once more", "one more time", "repeat", "repeat that"], Again(Amount::Same)),
    (&["a bit more", "a little more", "a little bit more", "bit more", "more", "some more", "keep going"], Again(Amount::More)),
    (&["a bit less", "a little less", "a little bit less", "bit less", "less", "too much", "go back a bit"], Again(Amount::Less)),
    (
        &[
            "undo that",
            "undo it",
            "undo the last thing",
            "undo what you did",
            "undo your last action",
            "take that back",
            "put it back",
            "put that back",
            "revert that",
            "change it back",
            "change that back",
        ],
        Undo,
    ),
    (
        &[
            "record the screen",
            "record my screen",
            "record screen",
            "record",
            "start recording",
            "start recording the screen",
            "screen record",
            "record the whole screen",
            "record a video of the screen",
        ],
        Record { window: false, mic: false },
    ),
    (
        &["record this window", "record the window", "record only this window", "record the window in front"],
        Record { window: true, mic: false },
    ),
    (
        &[
            "record the screen with the microphone",
            "record the screen with my voice",
            "record the screen with mic",
            "record my screen with the microphone",
            "record my screen with my voice",
        ],
        Record { window: false, mic: true },
    ),
    (&["record this window with the microphone", "record this window with my voice"], Record { window: true, mic: true }),
    (
        &[
            "stop recording",
            "stop the recording",
            "end recording",
            "end the recording",
            "finish recording",
            "stop the screen recording",
            "stop screen recording",
        ],
        StopRecording,
    ),
    (
        &[
            "what can i say",
            "what can you do",
            "what can you do for me",
            "what can you help me with",
            "help me",
            "hilfe",
            "was kannst du",
            "tumi ki korte paro",
            "ki korte paro",
            "help",
            "show me what i can say",
            "list the commands",
            "quick orders",
            "what are the commands",
            "commands",
        ],
        Help,
    ),
    (&["volume up", "louder"], Keys("volumeup")),
    (&["volume down", "quieter"], Keys("volumedown")),
    (&["mute", "mute the sound", "sound off", "sound bondho koro", "sound off koro"], Mute(true)),
    (&["unmute", "unmute the sound", "sound on", "sound chalu koro", "sound on koro"], Mute(false)),
    (&["play", "pause", "play pause"], Keys("playpause")),
    (&["next song", "next track"], Keys("nexttrack")),
    (&["previous song", "previous track"], Keys("prevtrack")),
    (&["minimise", "minimize", "minimise window", "minimize window", "minimise this", "minimize this"], Minimise),
    (&["maximise", "maximize", "maximise window", "maximize window", "maximise this", "maximize this"], Maximise),
    (&["close", "close window", "close this window", "close this"], Close),
    (&["screenshot", "take a screenshot", "take screenshot", "screenshot everything"], Screenshot),
    (&["show numbers", "show the numbers", "numbers", "show me the numbers"], ShowNumbers(false)),
    (&["more numbers", "show more numbers", "next numbers"], ShowNumbers(true)),
    (&["hide numbers", "hide the numbers", "no numbers"], HideNumbers),
];

type Make = fn(&str) -> Option<Instant>;
/// Commands followed by text. Longer prefixes first.
const ENGLISH_WITH_TEXT: &[(&str, Make)] = &[
    ("click on ", click),
    ("take a screenshot of ", screenshot),
    ("screenshot ", screenshot),
    ("snip ", snip),
    ("click ", click),
    ("press ", press),
    ("open ", open),
    ("launch ", open),
    ("start ", open),
    ("switch to ", switch),
    ("go to ", switch),
];
/// Words that join two requests. Such a sentence is for the AI.
const ENGLISH_JOINS: &[&str] = &[" and ", " then ", ", ", " after ", " before ", " but "];
/// "type" followed by these is a question or a description, not text to type.
const ENGLISH_NOT_TYPING: &[&str] = &["of ", "is ", "a ", "an ", "the ", "me ", "in ", "out ", "something", "some "];

/// r35p: words around a quick order that change nothing: "pause the video please", "scroll down a bit".
const FILLERS: &[&str] = &[
    "can you",
    "could you",
    "would you",
    "will you",
    "please",
    "pleas",
    "pls",
    "plz",
    "for me",
    "real quick",
    "right now",
    "now",
    "just",
    "a bit",
    "a little bit",
    "a little",
    "a tad",
    "some",
    "ok",
    "okay",
    "hey",
    "quickly",
    "in here",
    "here",
];
/// What a media order names: dropped, and then "stop" means the play key.
const MEDIA: &[&str] =
    &["the video", "this video", "the music", "this music", "the song", "this song", "the movie", "the show", "the track"];
/// A reason after the order: dropped with the rest of the sentence ("make it bigger i cant read it").
const REASONS: &[&str] = &[
    " i cant ",
    " i can't ",
    " i cannot ",
    " cant read",
    " can't read",
    " its too ",
    " it's too ",
    " it is too ",
    " too small",
    " im ",
    " i'm ",
    " i am ",
    " because ",
    " cause ",
    " cuz ",
    " coz ",
    " for my ",
];
/// Loose forms, once the fillers are out.
const LOOSE: &[(&[&str], Instant)] = &[
    (
        &[
            "pause it",
            "unpause",
            "unpause it",
            "resume it",
            "play it again",
            "stop it playing",
            "resume playing",
            "resume playback",
            "pause playback",
        ],
        Keys("playpause"),
    ),
    (
        &[
            "skip it",
            "skip this",
            "skip this one",
            "skip ahead to the next one",
            "next video",
            "skip to the next one",
            "skip to the next song",
            "play the next song",
            "play the next video",
            "next episode",
        ],
        Keys("nexttrack"),
    ),
    (&["previous video", "go to the previous song", "play the previous song", "last song"], Keys("prevtrack")),
    (
        &[
            "make it full screen",
            "make full screen",
            "put it in full screen",
            "put it on full screen",
            "full screen it",
            "go fullscreen",
            "make it fullscreen",
            "fullscreen it",
            "full screen mode",
            "fullscreen mode",
        ],
        Keys("f11"),
    ),
    (&["scroll down", "scroll it down", "scroll down more", "go down", "move down"], Scroll(5)),
    (&["scroll up", "scroll it up", "scroll up more", "go up", "move up"], Scroll(-5)),
    (
        &[
            "go back a page",
            "go back one page",
            "back a page",
            "go to the previous page",
            "go back to the previous page",
            "go back to the last page",
            "previous page please",
        ],
        Nav(Nav::Back),
    ),
    (
        &[
            "make the text bigger",
            "make text bigger",
            "bigger text",
            "text bigger",
            "make the font bigger",
            "make the letters bigger",
            "increase the text size",
            "increase the font size",
            "make it bigger",
            "make everything bigger",
            "zoom in more",
        ],
        Keys("ctrl+plus"),
    ),
    (
        &[
            "make the text smaller",
            "make text smaller",
            "smaller text",
            "text smaller",
            "make the font smaller",
            "make the letters smaller",
            "decrease the text size",
            "decrease the font size",
            "make it smaller",
            "make everything smaller",
            "zoom out more",
        ],
        Keys("ctrl+minus"),
    ),
    (
        &[
            "subtitles",
            "subtitles on",
            "subtitles off",
            "turn on subtitles",
            "turn off subtitles",
            "turn subtitles on",
            "turn subtitles off",
            "turn on the subtitles",
            "turn off the subtitles",
            "show subtitles",
            "show the subtitles",
            "hide subtitles",
            "hide the subtitles",
            "captions",
            "captions on",
            "captions off",
            "turn on captions",
            "turn off captions",
            "turn on the captions",
            "turn off the captions",
            "show captions",
            "hide captions",
        ],
        Nav(Nav::Captions),
    ),
    (
        &[
            "new folder",
            "make a new folder",
            "create a new folder",
            "make a folder",
            "create a folder",
            "make new folder",
            "create new folder",
            "add a new folder",
            "add a folder",
        ],
        Nav(Nav::NewFolder),
    ),
    (&["mute it", "mute this", "silence it"], Mute(true)),
    (&["unmute it", "unmute this"], Mute(false)),
];

/// r35p: a quick order said loosely: fillers, the media it names, a reason after it.
fn loose(lower: &str) -> Option<Instant> {
    let mut s = format!(" {lower} ").replace(['\u{2019}'], "'");
    if let Some(i) = REASONS.iter().filter_map(|r| s.find(r)).min() {
        s.truncate(i + 1);
    }
    for f in FILLERS {
        while let Some(i) = s.find(&format!(" {f} ")) {
            s.replace_range(i..i + f.len() + 1, "");
        }
    }
    let mut media = false;
    for m in MEDIA {
        if let Some(i) = s.find(&format!(" {m} ")) {
            s.replace_range(i..i + m.len() + 1, "");
            media = true;
        }
    }
    let s = s.split_whitespace().collect::<Vec<_>>().join(" ");
    // A bare word means the media key only when the sentence named the media: "stop" alone may be the task.
    if media {
        return match s.as_str() {
            "stop" | "pause" | "play" | "resume" | "continue" | "unpause" => Some(Keys("playpause")),
            "skip" | "next" => Some(Keys("nexttrack")),
            "previous" => Some(Keys("prevtrack")),
            "mute" => Some(Mute(true)),
            "unmute" => Some(Mute(false)),
            // F11 fills the screen with the browser, not the video in it: the AI presses the player's own key.
            // "close the video" is no order to close the window in front with all its tabs.
            _ => None,
        };
    }
    ENGLISH.iter().chain(LOOSE).find(|(w, _)| w.contains(&s.as_str())).map(|(_, i)| i.clone())
}

/// "press ctrl + s", "press pagedown", and keys said with spaces: "press control z".
fn press(s: &str) -> Option<Instant> {
    let joined = s.split_whitespace().collect::<Vec<_>>().join("+");
    [s.replace(' ', ""), joined].into_iter().find(|k| crate::input::parse_keys(k).is_ok()).map(Press)
}

/// The PC's clock, asked for with nothing more: "what time is it in Tokyo" is for the AI (28 Dec).
const TIME: &[&str] = &[
    "what time is it",
    "what's the time",
    "whats the time",
    "what is the time",
    "what's the time now",
    "time",
    "the time",
    "tell me the time",
    "wie spät ist es",
    "wie viel uhr ist es",
    "wieviel uhr ist es",
    "uhrzeit",
    "koyta baje",
    "koita baje",
    "koyta bajche",
    "ekhon koyta baje",
    "somoy koto",
    "ekhon somoy koto",
    "কয়টা বাজে",
    "এখন কয়টা বাজে",
    "সময় কত",
    "এখন সময় কত",
];
const DATE: &[&str] = &[
    "what day is it",
    "what day is today",
    "what's the date",
    "whats the date",
    "what is the date",
    "what's today's date",
    "whats todays date",
    "what is today's date",
    "what date is it",
    "the date",
    "welcher tag ist",
    "welcher tag ist heute",
    "welches datum ist heute",
    "welches datum haben wir",
    "ajke koto tarikh",
    "aj koto tarikh",
    "ajke ki bar",
    "aj ki bar",
    "আজ কত তারিখ",
    "আজকে কত তারিখ",
    "আজ কী বার",
    "আজ কি বার",
];
fn clock(lower: &str) -> Option<Instant> {
    let s = lower.replace('\u{2019}', "'");
    let s = ["can you tell me ", "tell me "].iter().fold(s.as_str(), |s, p| s.strip_prefix(p).unwrap_or(s));
    let s = [" please", " right now", " now", " today"].iter().fold(s, |s, p| s.strip_suffix(p).unwrap_or(s));
    // Bangla letters come in two spellings that look the same.
    let one = |list: &[&str]| list.iter().any(|w| crate::plain::fold(w) == crate::plain::fold(s));
    let date = one(DATE);
    (date || one(TIME)).then_some(System(crate::system_settings::Setting::Clock(date)))
}

/// "It is 3:42 PM", as the person's Windows writes it.
pub fn clock_says(date: bool) -> String {
    use windows::core::PCWSTR;
    windows::core::link!("kernel32.dll" "system" fn GetTimeFormatEx(locale: PCWSTR, flags: u32, at: *const u8, format: PCWSTR, out: *mut u16, n: i32) -> i32);
    windows::core::link!("kernel32.dll" "system" fn GetDateFormatEx(locale: PCWSTR, flags: u32, at: *const u8, format: PCWSTR, out: *mut u16, n: i32, calendar: PCWSTR) -> i32);
    let mut b = [0u16; 128];
    let none = PCWSTR::null();
    // SAFETY: the buffer is as long as said; null means the person's own format and the time now.
    let mut read = |day: Option<PCWSTR>| unsafe {
        let n = match (date, day) {
            (true, Some(day)) => GetDateFormatEx(none, 0, std::ptr::null(), day, b.as_mut_ptr(), 128, none),
            (true, None) => GetDateFormatEx(none, 2, std::ptr::null(), none, b.as_mut_ptr(), 128, none), // DATE_LONGDATE
            (false, _) => GetTimeFormatEx(none, 2, std::ptr::null(), none, b.as_mut_ptr(), 128),         // TIME_NOSECONDS
        };
        String::from_utf16_lossy(&b[..(n - 1).max(0) as usize])
    };
    let said = read(None);
    let day = if date { read(Some(windows::core::w!("dddd"))) } else { String::new() };
    if said.contains(&day) { format!("It is {said}") } else { format!("It is {day}, {said}") }
}

fn words(s: &str) -> usize {
    s.split_whitespace().count()
}
fn click(s: &str) -> Option<Instant> {
    let s = s.strip_prefix("number ").unwrap_or(s);
    // r33y: "click bold in sc board" names a window: the AI finds it there.
    if [" in ", " on the ", " of "].iter().any(|w| s.contains(w)) {
        return None;
    }
    match s.parse() {
        Ok(n) => Some(ClickNumber(n)),
        Err(_) => (words(s) <= 4).then(|| ClickName(s.to_string())),
    }
}
/// "the right half", "top left", "this window". Anything else (a thumbnail on a page) is for the AI to find.
/// The title that stands for whatever browser is open.
pub const BROWSER: &str = "browser";
fn screenshot(s: &str) -> Option<Instant> {
    use sc_core::protocol::Capture as Shot;
    let s = s.strip_prefix("of ").unwrap_or(s);
    if ["this window", "the window", "this"].contains(&s) {
        return Some(Capture(Shot::Window { window: None, title: None }));
    }
    let part = s.strip_prefix("the ").or(s.strip_prefix("my ")).unwrap_or(s);
    match part {
        "screen" | "whole screen" | "entire screen" | "full screen" | "everything" => return Some(Screenshot),
        BROWSER => return Some(Capture(Shot::Window { window: None, title: Some(BROWSER.into()) })),
        "first monitor" | "first screen" | "main monitor" | "main screen" => return Some(Capture(Shot::Monitor(0))),
        "second monitor" | "second screen" | "other monitor" | "other screen" => return Some(Capture(Shot::Monitor(1))),
        _ => {}
    }
    if let Some(n) = part.strip_prefix("monitor ").or(part.strip_prefix("screen ")) {
        return n.parse::<u32>().ok().filter(|&n| n > 0).map(|n| Capture(Shot::Monitor(n - 1)));
    }
    crate::capture::part(part, [0, 0, 2, 2]).map(|_| Capture(Shot::Part(part.to_string())))
}
/// "snip Save": the control with that name in the window in front; Hands checks there is exactly one.
fn snip(s: &str) -> Option<Instant> {
    let s = s.strip_prefix("the ").unwrap_or(s);
    (words(s) <= 4).then(|| Capture(sc_core::protocol::Capture::Control { window: None, name: s.to_string() }))
}
/// A name, not an address or a file: those go to the AI, which can open links. So does "open the tab with the map".
fn open(s: &str) -> Option<Instant> {
    let s = s.strip_prefix("the ").unwrap_or(s);
    let page_part = s.split(' ').any(|w| ["tab", "tabs", "window", "page", "link"].contains(&w));
    (words(s) <= 3 && !page_part && !s.contains(['.', '/', ':', '\\'])).then(|| Open(s.to_string()))
}
fn switch(s: &str) -> Option<Instant> {
    (words(s) <= 4 && !s.contains(['.', '/', ':'])).then(|| Switch(s.to_string()))
}

/// Programs that take tab, history, reload and address keys as a browser does.
const BROWSERS: &[&str] = &[
    "chrome.exe",
    "msedge.exe",
    "firefox.exe",
    "brave.exe",
    "vivaldi.exe",
    "opera.exe",
    "arc.exe",
    "chromium.exe",
    "librewolf.exe",
    "waterfox.exe",
    "floorp.exe",
    "zen.exe",
];

/// The keys `nav` is in the program `exe` (its file name), or one sentence why nothing was pressed (point 1): tab keys
/// in VS Code or Word would close or open documents. File Explorer, Terminal and Notepad have tabs of their own.
pub fn keys_for(nav: Nav, exe: &str) -> Result<&'static str, String> {
    use self::Nav::{
        Address, Back, Captions, CloseTab, Forward, NewFolder, NewTab, NewWindow, NextTab, PrevTab, PrivateWindow, Reload,
        ReopenTab,
    };
    // r36h: Windows 10 has no tabs in Explorer (11 22H2 on) or classic Notepad (System32): ctrl+w closes the window.
    let classic = exe.to_lowercase().contains("\\windows\\") && exe.to_lowercase().ends_with("notepad.exe");
    let exe = exe.rsplit(['\\', '/']).next().unwrap_or(exe).to_lowercase();
    let no_tabs = (exe == "notepad.exe" && classic) || (exe == "explorer.exe" && !explorer_tabs(windows_build()));
    if no_tabs && matches!(nav, NewTab | CloseTab | NextTab | PrevTab) {
        return Err(format!("{} has no tabs on this Windows, so I did nothing", exe.trim_end_matches(".exe")));
    }
    let browser = BROWSERS.contains(&exe.as_str());
    let keys = match (exe.as_str(), nav) {
        (_, NewTab) if browser || exe == "explorer.exe" => Some("ctrl+t"),
        (_, CloseTab) if browser || exe == "explorer.exe" || exe == "notepad.exe" => Some("ctrl+w"),
        (_, NextTab) if browser || ["explorer.exe", "windowsterminal.exe", "notepad.exe"].contains(&exe.as_str()) => {
            Some("ctrl+tab")
        }
        (_, PrevTab) if browser || ["explorer.exe", "windowsterminal.exe", "notepad.exe"].contains(&exe.as_str()) => {
            Some("ctrl+shift+tab")
        }
        (_, ReopenTab) if browser => Some("ctrl+shift+t"),
        (_, Back) if browser || exe == "explorer.exe" => Some("alt+left"),
        (_, Forward) if browser || exe == "explorer.exe" => Some("alt+right"),
        (_, Reload) if browser || exe == "explorer.exe" => Some("f5"),
        (_, Address) if browser || exe == "explorer.exe" => Some("ctrl+l"),
        ("firefox.exe" | "librewolf.exe" | "waterfox.exe" | "floorp.exe" | "zen.exe", PrivateWindow) => Some("ctrl+shift+p"),
        (_, PrivateWindow) if browser => Some("ctrl+shift+n"),
        ("windowsterminal.exe", NewTab) => Some("ctrl+shift+t"),
        ("windowsterminal.exe", CloseTab) => Some("ctrl+shift+w"),
        ("notepad.exe", NewTab) => Some("ctrl+n"),
        ("notepad.exe" | "windowsterminal.exe" | "code.exe", NewWindow) => Some("ctrl+shift+n"),
        ("explorer.exe", NewFolder) => Some("ctrl+shift+n"),
        ("vlc.exe", Captions) => Some("v"),
        (_, Captions) if browser => Some("c"),
        (_, NewWindow) => Some("ctrl+n"),
        _ => None,
    };
    keys.ok_or_else(|| {
        let name = exe.trim_end_matches(".exe");
        let name = if name.is_empty() { "No program" } else { name };
        let wanted = match nav {
            NewFolder => "File Explorer is not",
            Captions => "There is no video player",
            _ => "There is no browser",
        };
        format!("{wanted} in front ({name} is), so I did nothing")
    })
}

/// File Explorer has tabs from Windows 11 22H2 (build 22621).
fn explorer_tabs(build: u32) -> bool {
    build >= 22621
}

/// Windows' build number (19045 is Windows 10 22H2), read once; 0 when it cannot be read.
pub fn windows_build() -> u32 {
    static B: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *B.get_or_init(|| {
        use windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_SZ, RegGetValueW};
        use windows::core::w;
        let mut buf = [0u16; 16];
        let mut size = (buf.len() * 2) as u32;
        // SAFETY: fills our buffer up to `size` bytes.
        let r = unsafe {
            RegGetValueW(
                HKEY_LOCAL_MACHINE,
                w!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion"),
                w!("CurrentBuildNumber"),
                RRF_RT_REG_SZ,
                None,
                Some(buf.as_mut_ptr() as _),
                Some(&mut size),
            )
        };
        if r.is_err() {
            return 0;
        }
        String::from_utf16_lossy(&buf[..(size as usize / 2).saturating_sub(1)]).parse().unwrap_or(0)
    })
}

/// The last scroll, volume or zoom, and when, for "again" (point 2). One Hands per process.
static LAST: std::sync::Mutex<Option<(Instant, std::time::Instant)>> = std::sync::Mutex::new(None);
const AGAIN_FOR: std::time::Duration = std::time::Duration::from_secs(15);

/// Keeps `cmd` for "again" when it is a scroll, a volume step or a zoom. r33x: anything else is newer, so "again"
/// no longer repeats the scroll before it.
pub fn remember(cmd: &Instant) {
    use crate::system_settings::{Level, Setting};
    let keep = matches!(cmd, Scroll(_) | Keys("ctrl+plus" | "ctrl+minus") | System(Setting::Volume(Level::Up | Level::Down)));
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = keep.then(|| (cmd.clone(), std::time::Instant::now()));
}

/// r33x: something other than a quick order was done or asked (a PC order, a request for the AI): "again" is not
/// the scroll before it any more.
pub fn forget() {
    *LAST.lock().unwrap_or_else(|e| e.into_inner()) = None;
}

/// What "again", "a bit more" or "a bit less" means now. None: nothing to repeat in the last 15 s, so the AI takes it.
pub fn again(amount: Amount) -> Option<Instant> {
    use crate::system_settings::{Level, Setting::Volume};
    let mut last = LAST.lock().unwrap_or_else(|e| e.into_inner());
    let (cmd, at) = last.as_mut().filter(|(_, at)| at.elapsed() < AGAIN_FOR)?;
    *at = std::time::Instant::now();
    if amount != Amount::Less {
        return Some(cmd.clone());
    }
    Some(match cmd {
        // Back the other way, half as far.
        Scroll(n) => Scroll(-n.signum() * (n.abs() / 2).max(1)),
        Keys("ctrl+plus") => Keys("ctrl+minus"),
        Keys(_) => Keys("ctrl+plus"),
        System(Volume(Level::Up)) => System(Volume(Level::Down)),
        _ => System(Volume(Level::Up)),
    })
}

/// `None`: not an instant command, so it goes to the AI.
pub fn parse(text: &str) -> Option<Instant> {
    let raw = text.trim();
    let raw = raw.get(..7).filter(|p| p.eq_ignore_ascii_case("please ")).map_or(raw, |_| raw[7..].trim_start());
    if let Some(s) = crate::system_apps::parse(raw) {
        return Some(App(s));
    }
    // Typed text keeps its own capitals and punctuation.
    if raw.get(..5).is_some_and(|p| p.eq_ignore_ascii_case("type ")) {
        let body = &raw[5..];
        let lower = body.to_lowercase();
        let unclear = lower.trim().is_empty()
            || ENGLISH_NOT_TYPING.iter().any(|w| lower.starts_with(w))
            || [" and then ", " then "].iter().any(|j| lower.contains(j))
            // It names a place ("in Body", "into the search box"): the AI finds that place first.
            || [" in ", " into ", " inside ", " on the ", " to the "].iter().any(|w| lower.contains(w));
        if !lower.starts_with("what i say") {
            return (!unclear).then(|| Type(body.to_string()));
        }
    }
    let lower = raw.to_lowercase();
    let lower = lower.trim_end_matches(['.', '!', '?']).trim_end_matches(", please").trim();
    if ENGLISH_JOINS.iter().any(|j| lower.contains(j)) {
        return None;
    }
    if let Some(i) = crate::system_settings::parse(lower).or_else(|| clock(lower)) {
        return Some(i);
    }
    if let Some((_, i)) = ENGLISH.iter().find(|(w, _)| w.contains(&lower)) {
        return Some(i.clone());
    }
    if let Some(i) = loose(lower) {
        return Some(i);
    }
    let (prefix, make) = ENGLISH_WITH_TEXT.iter().find(|(p, _)| lower.starts_with(p))?;
    let rest = lower[prefix.len()..].trim();
    if rest.is_empty() { None } else { make(rest) }
}

#[cfg(test)]
mod tests {
    use super::*;

    use sc_core::protocol::Capture as Shot;

    #[test]
    fn instant_or_for_the_ai() {
        let table: &[(&str, Option<Instant>)] = &[
            ("Scroll down.", Some(Scroll(5))),
            ("please next tab", Some(Nav(Nav::NextTab))),
            ("go back", Some(Nav(Nav::Back))),
            ("Reload the page.", Some(Nav(Nav::Reload))),
            ("reopen closed tab", Some(Nav(Nav::ReopenTab))),
            ("select all", Some(Keys("ctrl+a"))),
            ("copy", Some(Keys("ctrl+c"))),
            ("Clipboard history.", Some(Keys("win+v"))),
            ("Take dictation.", Some(Dictate(true))),
            ("please start dictation", Some(Dictate(true))),
            ("Write what I say", Some(Dictate(true))),
            ("type what I say", Some(Dictate(true))),
            ("stop dictation", Some(Dictate(false))),
            ("write what I say to Sam in an email", None),
            ("undo", Some(Keys("ctrl+z"))),
            ("undo that", Some(Undo)),
            ("save this document", Some(Keys("ctrl+s"))),
            ("Save my work.", Some(Keys("ctrl+s"))),
            ("save this document as report", None),
            ("save this document to the desktop", None),
            ("save the document and close it", None),
            ("again", Some(Again(Amount::Same))),
            ("a bit less", Some(Again(Amount::Less))),
            ("full screen", Some(Keys("f11"))),
            ("record this window", Some(Record { window: true, mic: false })),
            ("record the screen with the microphone", Some(Record { window: false, mic: true })),
            ("stop recording", Some(StopRecording)),
            ("lock my screen", Some(System(crate::system_settings::Setting::Final(crate::system_settings::Final::Lock)))),
            ("What can I say?", Some(Help)),
            ("What can you do for me?", Some(Help)),
            ("help me", Some(Help)),
            ("Hilfe!", Some(Help)),
            ("Was kannst du?", Some(Help)),
            ("tumi ki korte paro", Some(Help)),
            ("help me write a letter", None),
            ("zoom in", Some(Keys("ctrl+plus"))),
            ("Volume up!", Some(System(crate::system_settings::Setting::Volume(crate::system_settings::Level::Up)))),
            ("mute", Some(Mute(true))),
            ("unmute", Some(Mute(false))),
            ("click 12", Some(ClickNumber(12))),
            ("Click on number 3", Some(ClickNumber(3))),
            ("Show numbers.", Some(ShowNumbers(false))),
            ("more numbers", Some(ShowNumbers(true))),
            ("hide the numbers", Some(HideNumbers)),
            ("click Save note", Some(ClickName("save note".into()))),
            ("type Hello, World!", Some(Type("Hello, World!".into()))),
            ("please type Hi", Some(Type("Hi".into()))),
            ("type salt and pepper", Some(Type("salt and pepper".into()))),
            ("press ctrl + s", Some(Press("ctrl+s".into()))),
            // r35j: the way through after "undo that" would not press Ctrl+Z.
            ("press control z", Some(Press("control+z".into()))),
            ("open Paint", Some(App(crate::system_apps::parse("open paint").unwrap()))),
            ("open the calculator", Some(App(crate::system_apps::parse("open calculator").unwrap()))),
            ("open Spotify", Some(Open("spotify".into()))),
            ("switch to notes", Some(Switch("notes".into()))),
            ("minimize", Some(Minimise)),
            ("close this window", Some(Close)),
            ("take a screenshot", Some(Screenshot)),
            // r25b: a part of the screen, this window, a named control.
            ("screenshot the right half", Some(Capture(Shot::Part("right half".into())))),
            ("Take a screenshot of the top left.", Some(Capture(Shot::Part("top left".into())))),
            ("screenshot the bottom", Some(Capture(Shot::Part("bottom".into())))),
            ("screenshot this window", Some(Capture(Shot::Window { window: None, title: None }))),
            ("screenshot of this window", Some(Capture(Shot::Window { window: None, title: None }))),
            ("take a screenshot of the whole screen", Some(Screenshot)),
            ("can you take a screenshot please", Some(Screenshot)),
            ("screenshot of my screen", Some(Screenshot)),
            ("screenshot of the browser", Some(Capture(Shot::Window { window: None, title: Some(BROWSER.into()) }))),
            ("take a screenshot of monitor 2", Some(Capture(Shot::Monitor(1)))),
            ("screenshot of the cat video", None),
            ("What time is it?", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("what\u{2019}s the time", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("time?", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("can you tell me what time is it now", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("Wie spät ist es?", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("koyta baje", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("ekhon somoy koto", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("কয়টা বাজে?", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("ক\u{9af}\u{9bc}টা বাজে", Some(System(crate::system_settings::Setting::Clock(false)))),
            ("what day is it", Some(System(crate::system_settings::Setting::Clock(true)))),
            ("what's the date today", Some(System(crate::system_settings::Setting::Clock(true)))),
            ("Welcher Tag ist heute?", Some(System(crate::system_settings::Setting::Clock(true)))),
            ("আজ কত তারিখ", Some(System(crate::system_settings::Setting::Clock(true)))),
            ("what time is it in tokyo", None),
            ("what time is the meeting", None),
            ("what day is it tomorrow", None),
            ("what's the date of the meeting", None),
            ("time in london", None),
            ("koyta baje london e", None),
            ("today", None),
            ("snip Save note", Some(Capture(Shot::Control { window: None, name: "save note".into() }))),
            ("screenshot the top thumbnail on youtube in chrome", None),
            ("snip the second picture in the third row of results", None),
            ("go to the top", Some(Keys("ctrl+home"))),
            // Longer or unclear requests go to the AI.
            ("open notepad and write a poem", None),
            ("go to youtube.com", None),
            ("open https://example.com", None),
            ("click save and then close it", None),
            ("type of music I like", None),
            ("type a message to Sam saying hi", None),
            ("type hello then press enter", None),
            ("Type hello in Body in SC Bench.", None),
            ("type my name into the search box", None),
            ("type 42 on the first line", None),
            ("press the blue button", None),
            ("open my report from last week in word", None),
            ("click the second link on the page under the picture", None),
            ("scroll down, then click the first result", None),
            ("close the tab after it loads", None),
            ("what is the weather", None),
            ("write me a poem about the sea", None),
            ("switch to the window with the invoice for march", None),
            ("start a timer for ten minutes", Some(App(crate::system_apps::Skill::Timer { secs: 600, name: None }))),
            ("click ", None),
            ("", None),
        ];
        for (text, want) in table {
            assert_eq!(&parse(text), want, "{text}");
        }
        assert!(table.len() >= 35);
    }

    /// Point 1: tab, history and reload keys only in a program where they mean that, over 12 programs.
    #[test]
    fn tab_keys_only_where_they_mean_that() {
        use Nav::*;
        let table: &[(&str, Nav, Option<&str>)] = &[
            (r"C:\Program Files\Google\Chrome\Application\chrome.exe", CloseTab, Some("ctrl+w")),
            ("msedge.exe", ReopenTab, Some("ctrl+shift+t")),
            ("firefox.exe", PrivateWindow, Some("ctrl+shift+p")),
            ("brave.exe", PrivateWindow, Some("ctrl+shift+n")),
            ("explorer.exe", NewTab, Some("ctrl+t")),
            ("explorer.exe", ReopenTab, None),
            ("WindowsTerminal.exe", NewTab, Some("ctrl+shift+t")),
            ("WindowsTerminal.exe", CloseTab, Some("ctrl+shift+w")),
            ("notepad.exe", NewTab, Some("ctrl+n")),
            ("notepad.exe", CloseTab, Some("ctrl+w")),
            ("Code.exe", CloseTab, None),
            ("Code.exe", NewWindow, Some("ctrl+shift+n")),
            ("WINWORD.EXE", CloseTab, None),
            ("WINWORD.EXE", Reload, None),
            ("EXCEL.EXE", NextTab, None),
            ("Discord.exe", Back, None),
            ("testwin.exe", CloseTab, None),
            ("vivaldi.exe", Address, Some("ctrl+l")),
            ("mspaint.exe", NewWindow, Some("ctrl+n")),
            // r36h: classic Notepad (Windows 10) has no tabs; the Store one (WindowsApps) has.
            (r"C:\Windows\System32\notepad.exe", CloseTab, None),
            (r"C:\WINDOWS\notepad.exe", NewTab, None),
            (
                r"C:\Program Files\WindowsApps\Microsoft.WindowsNotepad_11.2510.6.0_x64__8wekyb3d8bbwe\Notepad\Notepad.exe",
                CloseTab,
                Some("ctrl+w"),
            ),
        ];
        assert!(!explorer_tabs(19045) && explorer_tabs(22621), "Windows 10 Explorer has no tabs");
        assert!(windows_build() >= 10240, "the build is read");
        for (exe, nav, want) in table {
            assert_eq!(keys_for(*nav, exe).ok(), *want, "{exe} {nav:?}");
        }
        let said = keys_for(CloseTab, "Code.exe").unwrap_err();
        assert_eq!(said, "There is no browser in front (code is), so I did nothing");
    }

    /// r33x, point 3: every example on the page is understood by the real rules (a quick order here, or a PC order
    /// with this PC's names), without AI, or is marked as one for the AI.
    #[test]
    fn every_listed_example_is_understood_or_marked_for_the_ai() {
        let known = sc_core::pc::Known {
            programs: ["Notepad", "Discord", "Google Chrome", "Paint", "Settings"].map(String::from).to_vec(),
            ..Default::default()
        };
        let mut wrong = vec![];
        for g in sc_core::instant::groups() {
            for o in &g.orders {
                let rules = parse(&o.say).is_some() || sc_core::pc::heard(&o.say, &known, None).is_some();
                if rules == o.ai {
                    wrong.push(format!("{}: \"{}\" rules {rules}, marked for the AI {}", g.kind, o.say, o.ai));
                }
            }
        }
        assert!(wrong.is_empty(), "{wrong:#?}");
    }

    /// Point 2: everyday sentences that hold these words are for the AI. Zero wrong acts.
    #[test]
    fn everyday_sentences_with_these_words_stay_for_the_ai() {
        let all: Vec<&str> =
            include_str!("../../core/src/instant_for_ai.txt").lines().filter(|l| !l.is_empty() && !l.starts_with('#')).collect();
        assert!(all.len() >= 300, "{}", all.len());
        let wrong: Vec<String> = all.iter().filter_map(|l| parse(l).map(|i| format!("{l} => {i:?}"))).collect();
        assert!(wrong.is_empty(), "{} of {} act:\n{}", wrong.len(), all.len(), wrong.join("\n"));
    }

    /// Point 2: "again", "a bit more", "a bit less" follow the last scroll, volume or zoom.
    #[test]
    fn again_follows_the_last_scroll_volume_or_zoom() {
        *LAST.lock().unwrap() = None;
        assert_eq!(again(Amount::Same), None, "nothing to repeat: the AI takes it");
        remember(&Keys("ctrl+c"));
        assert_eq!(again(Amount::Same), None, "copy is not repeated");
        remember(&Scroll(5));
        assert_eq!(again(Amount::More), Some(Scroll(5)));
        assert_eq!(again(Amount::Less), Some(Scroll(-2)));
        remember(&Keys("ctrl+plus"));
        assert_eq!(again(Amount::Less), Some(Keys("ctrl+minus")));
        // r33x, point 4: the newest wins. A copy, a PC order or a request after the scroll is newer.
        remember(&Scroll(5));
        remember(&Keys("ctrl+c"));
        assert_eq!(again(Amount::Same), None, "the copy is newer than the scroll");
        remember(&Scroll(5));
        forget();
        assert_eq!(again(Amount::Same), None, "a PC order or a request is newer");
        *LAST.lock().unwrap() = Some((Scroll(5), std::time::Instant::now() - AGAIN_FOR));
        assert_eq!(again(Amount::Same), None, "15 s later it is a new request");
    }
}

/// r33x, point 5: words both parsers know. The brain asks the PC parser first, so where the two mean different
/// things the PC one acts; each such phrase is settled here by what a person means.
#[cfg(test)]
mod both {
    use super::*;

    const WORDS: &[&str] = &[
        "close",
        "close this",
        "close window",
        "close the window",
        "close this window",
        "close tab",
        "close this tab",
        "close the tab",
        "new window",
        "next window",
        "minimise",
        "minimise this",
        "minimise all",
        "maximise",
        "full screen",
        "show desktop",
        "switch to notes",
        "switch to chrome",
        "switch to discord",
        "open settings",
        "open paint",
        "open notepad",
        "close notepad",
        "open discord",
        "lock the pc",
        "turn off wifi",
        "turn off bluetooth",
        "mute",
        "unmute",
        "mute discord",
        "stop",
        "pause",
        "play",
        "play pause",
        "next song",
        "previous song",
        "go back",
        "go forward",
        "reload",
        "reopen closed tab",
        "reopen the tab",
        "private window",
        "new tab",
        "next tab",
        "previous tab",
        "restart discord",
        "sleep",
        "shut down",
        "turn off the pc",
        "restart the pc",
        "close everything",
        "close all",
        "close all tabs",
        "close other tabs",
        "close all the browsers",
        "go to youtube",
        "open youtube",
        "open downloads",
        "open the downloads folder",
        "show numbers",
        "take a screenshot",
        "screenshot",
        "stop recording",
        "record the screen",
        "turn off the camera",
        "volume up",
        "volume down",
        "zoom in",
        "search for cats",
        "play some music",
        "empty the recycle bin",
        "open file explorer",
        "open task manager",
        "address bar",
        "find on page",
        "print",
        "save",
        "undo",
        "undo that",
        "again",
        "new tab in chrome",
        "open a new tab",
        "open a new window",
        "close the browser",
        "quit",
        "exit",
        "hide",
        "hide this",
        "bring it back",
        "show discord",
        "go to discord",
        "open calculator",
        "minimize discord",
        "maximize chrome",
        "full screen chrome",
    ];

    /// Both know these and mean the same thing, so the PC order acts. "shut down" alone: the PC parser asks which
    /// (this PC or Space Command), as r33q settled. "go to X" and "switch to X": a program or site in front, started
    /// or opened when it is not. "show desktop": every window made small (Hands does it, and "undo that" brings
    /// them back). Settled the other way: "play pause" is the media key, never a search for "pause".
    const SAME: &[&str] = &[
        "close this",
        "close window",
        "close this window",
        "close tab",
        "close this tab",
        "close the tab",
        "minimise",
        "minimise this",
        "maximise",
        "show desktop",
        "switch to chrome",
        "switch to discord",
        "open settings",
        "open paint",
        "open notepad",
        "open discord",
        "reopen closed tab",
        "reopen the tab",
        "new tab",
        "next tab",
        "previous tab",
        "shut down",
        "turn off the pc",
        "restart the pc",
        "go to youtube",
        "open youtube",
        "open file explorer",
        "open task manager",
        "open a new tab",
        "go to discord",
        "open calculator",
    ];

    #[test]
    fn words_both_parsers_know_mean_the_same() {
        let known = sc_core::pc::Known {
            programs: ["Notepad", "Discord", "Google Chrome", "Paint", "Settings", "Calculator", "File Explorer", "Task Manager"]
                .map(String::from)
                .to_vec(),
            ..Default::default()
        };
        let both: Vec<&str> =
            WORDS.iter().copied().filter(|w| parse(w).is_some() && sc_core::pc::heard(w, &known, None).is_some()).collect();
        assert_eq!(both, SAME, "a phrase both parsers know: settle what a person means");
        for w in ["play pause", "play/pause", "play or pause"] {
            assert_eq!(sc_core::pc::heard(w, &known, None), None, "{w}: the media key");
        }
    }

    /// r35p cause 2: what Hands does by itself, said loosely, is still Hands' own; a sentence that wants more is not.
    #[test]
    fn loose_quick_orders_are_hands_own() {
        for (said, want) in [
            ("pause the video please", Keys("playpause")),
            ("can you stop the music", Keys("playpause")),
            ("skip to the next song", Keys("nexttrack")),
            ("scroll down a bit", Scroll(5)),
            ("go back a page", Nav(Nav::Back)),
            ("make the text bigger i cant read it", Keys("ctrl+plus")),
            ("turn on subtitles please", Nav(Nav::Captions)),
            ("make a new folder", Nav(Nav::NewFolder)),
            ("make a new folder here", Nav(Nav::NewFolder)),
            ("make it full screen", Keys("f11")),
            ("mute the video", Mute(true)),
        ] {
            assert_eq!(parse(said), Some(want), "{said}");
        }
        for said in [
            "stop",
            "next",
            "make a new folder called taxes",
            "full screen the video",
            "pause the download",
            "close the video",
            "close this video please",
            "minimise the music",
        ] {
            assert_eq!(parse(said), None, "{said}");
        }
        assert_eq!(keys_for(Nav::NewFolder, "explorer.exe"), Ok("ctrl+shift+n"));
        assert_eq!(keys_for(Nav::Captions, r"C:\x\chrome.exe"), Ok("c"));
        assert!(keys_for(Nav::Captions, "notepad.exe").unwrap_err().starts_with("There is no video player"));
    }

    /// r36a: core's 400 wordings as Hands reads them. A `quick X` row is Hands' own order; an `AI` row is none of Hands'.
    #[test]
    fn the_r36a_wordings_are_hands_own_or_none() {
        let mut bad = vec![];
        for line in include_str!("../../core/src/pc/words/r36a.txt").lines().filter(|l| !l.starts_with('#')) {
            let Some((text, want)) = line.split_once(" | ") else { continue };
            let got = parse(text).map(|i| format!("{i:?}"));
            let ok = match want.strip_prefix("quick ") {
                Some(q) => got.as_deref() == Some(q),
                None => want != "AI" || got.is_none(),
            };
            if !ok {
                bad.push(format!("{text} => {got:?} (want {want})"));
            }
        }
        assert!(bad.is_empty(), "{} wrong:\n{}", bad.len(), bad.join("\n"));
    }

    /// `HANDS_PROBE="a|b" cargo test -p sc-hands --lib hands_probe -- --ignored --nocapture`: what wordings come to.
    #[test]
    #[ignore]
    fn hands_probe() {
        for t in std::env::var("HANDS_PROBE").unwrap_or_default().split('|') {
            println!("PROBE {t} => {:?}", parse(t));
        }
    }
}
