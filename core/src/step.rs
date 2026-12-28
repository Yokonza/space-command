//! One step: a target, an action and an expected result (plan, section 2).

use crate::protocol::Button;
use serde::{Deserialize, Serialize};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Kind {
    Button,
    CheckBox,
    ComboBox,
    Document,
    Edit,
    Link,
    ListItem,
    MenuItem,
    RadioButton,
    Tab,
    TreeItem,
    Other,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Action {
    Press,
    SetText(String),
    /// Turn a switch on or off. A plain "toggle" could undo itself if repeated.
    SetSwitch(bool),
    Select,
    Scroll {
        down: bool,
    },
    /// Keys such as "ctrl+s" or "enter".
    Keys(String),
    /// `path` is a program path, or the name a person would say ("paint"). Hands finds it in Start, or runs the
    /// path itself. `by_person`: the person named this program or path (r26b).
    OpenApp {
        path: PathBuf,
        #[serde(default)]
        by_person: bool,
    },
    /// Opens in the default browser. `by_person`: the person typed this exact address.
    OpenLink {
        url: String,
        #[serde(default)]
        by_person: bool,
    },
    /// Runs in a hidden PowerShell (`cmd`: in cmd.exe) in `folder`, stopped after `timeout_s` seconds (0: 60, at most
    /// 3600). `by_person`: the person asked for this command (r26b); a command the AI chose on its own is refused.
    RunCommand {
        command: String,
        folder: PathBuf,
        #[serde(default)]
        by_person: bool,
        #[serde(default)]
        cmd: bool,
        #[serde(default)]
        timeout_s: u32,
    },
    /// Real mouse and keyboard, for apps that show no controls. Points are screen pixels.
    Click {
        at: [i32; 2],
        button: Button,
        times: u8,
    },
    Hover {
        at: [i32; 2],
    },
    Drag {
        from: [i32; 2],
        to: [i32; 2],
    },
    /// Keys ("shift", "w") held down for `ms`, then let go, also on stop or error. At most setting `limits.hold_s` (60 s by default).
    HoldKeys {
        keys: String,
        ms: u32,
    },
    /// A mouse button held down at a point for `ms`, then let go, also on stop or error. At most setting `limits.hold_s` (60 s by default).
    HoldButton {
        at: [i32; 2],
        button: Button,
        ms: u32,
    },
    /// Typed into the control that has the focus, as if from the keyboard.
    Type(String),
    Wheel {
        at: [i32; 2],
        clicks: i32,
    },
    /// Minimise, maximise, bring to the front or close the whole window.
    Window(WindowAction),
    /// Adds the text at the end of a field, on a new line when the field holds text. What was there is
    /// read before and must still be there after (review 6, #17).
    Append(String),
    /// Renames one file in the folder a File Explorer window shows. `from` is its exact name; without an
    /// ending it may name the one file with that name and any ending, which `to` then keeps. Never
    /// replaces another file; the old and new names are checked on disk after.
    Rename {
        from: String,
        to: String,
    },
    /// A file action Hands does on disk itself, not by clicking (idea 4).
    File(FileOp),
}

impl Action {
    /// Done on disk or by Windows itself, in no window: a task that has none may still do it.
    pub fn outside(&self) -> bool {
        matches!(self, Action::RunCommand { .. } | Action::File(_) | Action::OpenApp { .. } | Action::OpenLink { .. })
    }
}

/// One named file or folder, never a pattern. A path is full, or a name in the folder the step's File
/// Explorer window shows. Nothing is ever replaced; delete only puts it in the Recycle Bin. Proven on disk.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum FileOp {
    /// `to` is the new name only, in the same folder.
    Rename {
        path: PathBuf,
        to: String,
    },
    /// Into the folder `into`, keeping its name. A `*` or `?` in the last name of `path` is a pattern: every file
    /// that matches, in that folder (r26b). `replace`: the person said to replace what is there.
    Move {
        path: PathBuf,
        into: PathBuf,
        #[serde(default)]
        replace: bool,
    },
    /// A file or a whole folder into the folder `into`, keeping its name; a pattern as in `Move`.
    Copy {
        path: PathBuf,
        into: PathBuf,
        #[serde(default)]
        replace: bool,
    },
    NewFolder {
        path: PathBuf,
    },
    /// To the Recycle Bin; `permanent`: the person said "permanently", so it is deleted for good. A pattern as in
    /// `Move`.
    Recycle {
        path: PathBuf,
        #[serde(default)]
        permanent: bool,
    },
    /// Writes `text` to a text file, at its end with `append` (r26b).
    Write {
        path: PathBuf,
        text: String,
        #[serde(default)]
        append: bool,
    },
}

impl FileOp {
    /// A `*` or `?` in the last name: every file that matches (r26b).
    pub fn pattern(&self) -> bool {
        let p = match self {
            FileOp::Move { path, .. } | FileOp::Copy { path, .. } | FileOp::Recycle { path, .. } => path,
            _ => return false,
        };
        p.file_name().is_some_and(|n| n.to_string_lossy().contains(['*', '?']))
    }

    /// Every path it touches, the new place last.
    pub fn paths(&self) -> Vec<PathBuf> {
        match self {
            FileOp::Rename { path, to } => vec![path.clone(), path.with_file_name(to)],
            // The place it lands, so recreating a protected folder there counts (review 10, section 1).
            FileOp::Move { path, into, .. } | FileOp::Copy { path, into, .. } => {
                [path.clone(), into.clone()].into_iter().chain(path.file_name().map(|n| into.join(n))).collect()
            }
            FileOp::NewFolder { path } | FileOp::Recycle { path, .. } | FileOp::Write { path, .. } => vec![path.clone()],
        }
    }

    /// "move C:\a.txt into C:\b": for approvals, the journal and replies.
    pub fn said(&self) -> String {
        match self {
            FileOp::Rename { path, to } => format!("rename {} to {to}", path.display()),
            FileOp::Move { path, into, replace } => {
                format!(
                    "move {} into {}{}",
                    path.display(),
                    into.display(),
                    if *replace { ", replacing what is there" } else { "" }
                )
            }
            FileOp::Copy { path, into, replace } => {
                format!(
                    "copy {} into {}{}",
                    path.display(),
                    into.display(),
                    if *replace { ", replacing what is there" } else { "" }
                )
            }
            FileOp::NewFolder { path } => format!("make the folder {}", path.display()),
            FileOp::Recycle { path, permanent: false } => format!("put {} in the Recycle Bin", path.display()),
            FileOp::Recycle { path, permanent: true } => format!("delete {} for good, not to the Recycle Bin", path.display()),
            FileOp::Write { path, text, append } => {
                format!(
                    "{} {} characters {} {}",
                    if *append { "add" } else { "write" },
                    text.chars().count(),
                    if *append { "to the end of" } else { "to" },
                    path.display()
                )
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowAction {
    Minimise,
    Maximise,
    Front,
    Close,
}

/// How we will know that it worked.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum Expect {
    /// The target control itself now holds exactly this text.
    TextIs(String),
    SwitchIs(bool),
    /// The file holds exactly this text.
    FileIs {
        path: PathBuf,
        text: String,
    },
    /// Another control in the window now shows exactly this text.
    Shows {
        control: String,
        text: String,
    },
    WindowCloses,
    ControlAppears {
        name: String,
    },
    /// Nothing can be checked. The best it can ever be is "sent".
    Nothing,
}

/// What Hands itself saw. Never filled in by the AI.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Seen {
    /// Full path of the program that owns the control, lower case.
    pub program: String,
    pub process: u32,
    pub window: u64,
    pub window_title: String,
    pub window_class: String,
    pub kind: Kind,
    pub name: String,
    pub automation_id: String,
    pub runtime_id: Vec<i32>,
    pub password: bool,
    pub administrator: bool,
    /// Only for `OpenApp`: Hands found it in the Start menu.
    pub in_start_menu: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Step {
    pub action: Action,
    pub expect: Expect,
}
