//! Windows' own apps, handled at once by fixed code (r25c): "set a timer for 5 minutes", "what is 23 times 17 in
//! calculator", "write milk in a new note", "open Downloads". The phrase is matched here, every action goes through a
//! Hands task (rules, journal, proof), and the result is read back from the app. Anything else goes to the AI.

/// What the person asked for.
#[derive(Debug, Clone, PartialEq)]
pub enum Skill {
    /// A new countdown, started at once.
    Timer {
        secs: u32,
        name: Option<String>,
    },
    /// Start, pause or reset the timer showing first in Clock.
    TimerDo(Ctl),
    /// 24-hour time.
    Alarm {
        hour: u8,
        minute: u8,
    },
    Stopwatch(Ctl),
    /// `a op b`, `op` one of + - * /.
    Calc {
        a: f64,
        op: char,
        b: f64,
    },
    Note(String),
    Snip,
    Open(&'static SysApp),
    /// A folder Windows knows by name, opened in File Explorer.
    Folder(Folder),
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Ctl {
    Start,
    Pause,
    Reset,
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum Folder {
    Downloads,
    Documents,
    Desktop,
    Pictures,
    Music,
    Videos,
}

/// A built-in app: the names a person uses, the Store app ids to try in order (the first installed wins), or an
/// .exe, and the title its window shows.
#[derive(Debug, PartialEq)]
pub struct SysApp {
    pub said: &'static [&'static str],
    pub ids: &'static [&'static str],
    pub exe: &'static str,
    pub title: &'static str,
}

pub const CLOCK: SysApp = SysApp {
    said: &["clock", "clock app", "alarms", "alarms and clock", "timer", "stopwatch"],
    ids: &["Microsoft.WindowsAlarms_8wekyb3d8bbwe!App"],
    exe: "",
    title: "Clock",
};
pub const CALCULATOR: SysApp = SysApp {
    said: &["calculator", "calc"],
    ids: &["Microsoft.WindowsCalculator_8wekyb3d8bbwe!App"],
    exe: "",
    title: "Calculator",
};
/// r36h: Windows 10 has only the classic Notepad and Paint in System32, no Store package.
pub const NOTEPAD: SysApp = SysApp {
    said: &["notepad"],
    ids: &["Microsoft.WindowsNotepad_8wekyb3d8bbwe!App"],
    exe: r"C:\Windows\System32\notepad.exe",
    title: "Notepad",
};
pub const SNIPPING: SysApp = SysApp {
    said: &["snipping tool", "snip tool", "snipping", "screen snip"],
    ids: &["Microsoft.ScreenSketch_8wekyb3d8bbwe!App"],
    exe: "",
    title: "Snipping Tool",
};
/// The same package is called Snip & Sketch on Windows 10.
pub const SNIP_SKETCH: SysApp = SysApp { title: "Snip & Sketch", ..SNIPPING };
/// Everything "open ..." reaches here. Mail and Calendar live in Outlook on new Windows (the old Mail app is gone).
pub const APPS: &[SysApp] = &[
    CLOCK,
    CALCULATOR,
    NOTEPAD,
    SNIPPING,
    SysApp {
        said: &["paint", "ms paint", "microsoft paint"],
        ids: &["Microsoft.Paint_8wekyb3d8bbwe!App"],
        exe: r"C:\Windows\System32\mspaint.exe",
        title: "Paint",
    },
    SysApp {
        said: &["calendar", "my calendar"],
        ids: &["Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows"],
        exe: "",
        title: "Outlook",
    },
    SysApp {
        said: &["mail", "email", "my mail", "my email", "inbox"],
        ids: &["Microsoft.OutlookForWindows_8wekyb3d8bbwe!Microsoft.OutlookforWindows"],
        exe: "",
        title: "Outlook",
    },
    SysApp { said: &["camera", "camera app"], ids: &["Microsoft.WindowsCamera_8wekyb3d8bbwe!App"], exe: "", title: "Camera" },
    SysApp {
        said: &["photos", "photos app", "my photos"],
        ids: &["Microsoft.Windows.Photos_8wekyb3d8bbwe!App", "Microsoft.OneDrive.Photos_8wekyb3d8bbwe!OneDrive.App"],
        exe: "",
        title: "Photos",
    },
    SysApp { said: &["task manager", "taskmanager"], ids: &[], exe: r"C:\Windows\System32\Taskmgr.exe", title: "Task Manager" },
    SysApp { said: &["file explorer", "explorer", "files"], ids: &[], exe: r"C:\Windows\explorer.exe", title: "File Explorer" },
];

mod parse;
pub use parse::{parse, said_time};

#[cfg(windows)]
pub use win::{open_for, run};

/// The error that hands a request back to the AI, with nothing left open (Clock's 12-hour alarm box not as expected).
pub const FOR_THE_AI: &str = "for the AI";

/// A 24-hour hour on a 12-hour dial: 1 to 12, and whether it is PM.
pub fn twelve(hour: u8) -> (u8, bool) {
    (if hour.is_multiple_of(12) { 12 } else { hour % 12 }, hour >= 12)
}

/// Windows only: launching, pressing and reading back through a Hands task.
#[cfg(windows)]
mod win;

#[cfg(test)]
mod tests {
    use super::*;
    use Skill::*;

    fn t(secs: u32, name: Option<&str>) -> Option<Skill> {
        Some(Timer { secs, name: name.map(String::from) })
    }

    #[test]
    fn phrases() {
        let table: &[(&str, Option<Skill>)] = &[
            ("set a timer for 5 minutes", t(300, None)),
            ("Set a timer for five minutes.", t(300, None)),
            ("please set a timer for twenty five minutes", t(1500, None)),
            ("timer for 90 seconds", t(90, None)),
            ("start a timer for ten minutes", t(600, None)),
            ("set a 5 minute timer", t(300, None)),
            ("set a timer for 1 hour and 30 minutes", t(5400, None)),
            ("timer for an hour", t(3600, None)),
            ("set a timer for half an hour", t(1800, None)),
            ("set a timer for one and a half minutes", t(90, None)),
            ("set a timer for 2 and a half hours", t(9000, None)),
            ("set a timer for 1h 5m", t(3900, None)),
            ("set a timer called pasta for 10 minutes", t(600, Some("pasta"))),
            ("set a timer for 10 minutes called pasta", t(600, Some("pasta"))),
            ("set a pasta timer for 10 minutes", t(600, Some("pasta"))),
            ("set a 10 minute pasta timer", t(600, Some("pasta"))),
            ("set a timer for 3 minutes for the eggs", t(180, Some("eggs"))),
            ("set a timer named tea break for 4 minutes", t(240, Some("tea break"))),
            ("start the timer", Some(TimerDo(Ctl::Start))),
            ("resume my timer", Some(TimerDo(Ctl::Start))),
            ("pause the timer", Some(TimerDo(Ctl::Pause))),
            ("stop timer", Some(TimerDo(Ctl::Pause))),
            ("reset the timer", Some(TimerDo(Ctl::Reset))),
            ("set an alarm for 7:30", Some(Alarm { hour: 7, minute: 30 })),
            ("set an alarm for 7:30 pm", Some(Alarm { hour: 19, minute: 30 })),
            ("alarm at 6am", Some(Alarm { hour: 6, minute: 0 })),
            ("set an alarm for seven thirty", Some(Alarm { hour: 7, minute: 30 })),
            ("set an alarm for 12 am", Some(Alarm { hour: 0, minute: 0 })),
            ("set an alarm for 12:15 pm", Some(Alarm { hour: 12, minute: 15 })),
            ("set alarm for 0645", Some(Alarm { hour: 6, minute: 45 })),
            ("set an alarm for 6 o'clock", Some(Alarm { hour: 6, minute: 0 })),
            ("set an alarm for noon", Some(Alarm { hour: 12, minute: 0 })),
            ("set an alarm for 23.05", Some(Alarm { hour: 23, minute: 5 })),
            ("set an alarm for 25:00", None),
            ("set an alarm for 7:75", None),
            ("set an alarm for 13 pm", None),
            ("set an alarm for 7 and call mum", None),
            ("start the stopwatch", Some(Stopwatch(Ctl::Start))),
            ("stop the stopwatch", Some(Stopwatch(Ctl::Pause))),
            ("reset stopwatch", Some(Stopwatch(Ctl::Reset))),
            ("what is 23 times 17 in calculator", Some(Calc { a: 23.0, op: '*', b: 17.0 })),
            ("What's 23*17 on the calculator?", Some(Calc { a: 23.0, op: '*', b: 17.0 })),
            ("calculate 5 plus three in calculator", Some(Calc { a: 5.0, op: '+', b: 3.0 })),
            ("use the calculator to work out 9 divided by 3", Some(Calc { a: 9.0, op: '/', b: 3.0 })),
            ("what is 2.5 minus 10 in calculator", Some(Calc { a: 2.5, op: '-', b: 10.0 })),
            ("what is 6 x 7 in calc", Some(Calc { a: 6.0, op: '*', b: 7.0 })),
            ("what is 2 plus 3 times 4 in calculator", None),
            ("what is 23 times 17", None),
            ("write buy milk in a new note", Some(Note("buy milk".into()))),
            ("Write Salt and Pepper in a new note.", Some(Note("Salt and Pepper".into()))),
            ("write \"Hi there\" in notepad", Some(Note("Hi there".into()))),
            ("new note call the bank at 3", Some(Note("call the bank at 3".into()))),
            ("make a note saying Dentist Friday", Some(Note("Dentist Friday".into()))),
            ("write in a new note", None),
            // FUNC-006: a letter that grows in lower case moves no position.
            ("new note saying İstanbul İİ", Some(Note("İstanbul İİ".into()))),
            ("Write İzmir İİ in a new note", Some(Note("İzmir İİ".into()))),
            ("NEW NOTE İİİ call Ayşe", Some(Note("İİİ call Ayşe".into()))),
            ("new snip", Some(Snip)),
            ("take a snip", Some(Snip)),
            ("open snipping tool", Some(Open(&APPS[3]))),
            ("open Paint", Some(Open(&APPS[4]))),
            ("open the calculator", Some(Open(&APPS[1]))),
            ("launch clock", Some(Open(&APPS[0]))),
            ("open calendar", Some(Open(&APPS[5]))),
            ("open mail", Some(Open(&APPS[6]))),
            ("open camera", Some(Open(&APPS[7]))),
            ("open the photos app", Some(Open(&APPS[8]))),
            ("open task manager", Some(Open(&APPS[9]))),
            ("open file explorer", Some(Open(&APPS[10]))),
            ("open Downloads", Some(Folder(super::Folder::Downloads))),
            ("open my documents folder", Some(Folder(super::Folder::Documents))),
            ("open the desktop folder", Some(Folder(super::Folder::Desktop))),
            ("open pictures", Some(Folder(super::Folder::Pictures))),
            ("cancel the 5 minute timer", None),
            ("how do i set a timer for 5 minutes", None),
            ("start the 10 minute timer", None),
            ("set a timer for 1 hour 30", t(5400, None)),
            ("set a timer for an hour and a half", t(5400, None)),
            ("set a second timer for 5 minutes", t(300, None)),
            ("make a note to email my boss in outlook", None),
            ("take a note of this page", None),
            ("open word", None),
            ("set an alarm for noon", Some(Alarm { hour: 12, minute: 0 })),
            ("show desktop", None),
            ("open the timer", Some(Open(&APPS[0]))),
            ("open notepad and write a poem", None),
            ("what is the weather", None),
            ("set a timer", None),
            ("", None),
        ];
        let bad: Vec<String> = table
            .iter()
            .filter(|(s, want)| parse(s) != *want)
            .map(|(s, want)| format!("{s:?}: got {:?}, want {want:?}", parse(s)))
            .collect();
        assert!(bad.is_empty(), "{}", bad.join("\n"));
    }

    #[test]
    fn twelve_hour_dial() {
        assert_eq!([0, 7, 12, 19, 23].map(twelve), [(12, false), (7, false), (12, true), (7, true), (11, true)]);
    }
}
