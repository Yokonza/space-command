//! Orders about the PC itself, understood without an AI: open, close and switch programs, sites, tabs and windows.
//! The brain turns the person's words into a `Pc`; Hands knows what is installed and running, and does it.

use serde::{Deserialize, Serialize};

mod allow;
mod ask;
mod bangla;
mod forbid;
mod hear;
mod leftover;
mod lex;
mod names;
mod near;
mod open;
mod order;
mod power;
pub use near::{spoken, whole};
pub use power::power_said;
mod search;
mod tab;
#[cfg(test)]
mod tests;
pub use allow::{asked, beyond, unordered};
pub use forbid::not_ordered;
pub use hear::{Heard, PLAY, conditional, heard, heard_choosing, held_back, orders, orders_as_said, sounds_like_order};
pub use names::{Known, known_page, near};

/// One order. Names are the person's words ("my discord", "light8bb"); Hands finds what they mean on this PC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum Pc {
    /// Opens it, or brings it to the front when it already runs.
    Open {
        what: What,
        place: Place,
    },
    /// Closes it as its own X does; `force` ends its processes ("end task", "kill", "force close").
    Close {
        what: What,
        force: bool,
    },
    Window {
        what: What,
        to: WindowTo,
    },
    Tab {
        to: TabTo,
        browser: Option<String>,
    },
    /// r33o: the PC itself, only on the person's own plain order: shut down (`shutdown /s /t 5`), restart, sleep,
    /// log out.
    Power(Power),
    /// r36o: the box that has the cursor, only on the person's own words: dictated text and the marked text.
    Field(FieldOrder),
}

#[derive(Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum FieldOrder {
    /// Dictation begins: the window in front with its text box is the one the words go to.
    Start,
    /// Dictated words, at the cursor. Not done: `said` is why it waits, `near` the words still to write.
    Write { text: String },
    /// "scratch that": the piece written last goes out again.
    Back,
    /// Gives the marked text in `said`; with nothing marked all of the box, and `near` is then ["all"].
    Marked,
    /// Goes in place of the text `Marked` gave, if it is still marked there.
    Replace { text: String },
}

/// Never the words: the journal and the logs keep orders by this.
impl std::fmt::Debug for FieldOrder {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let n = |t: &str| t.chars().count();
        match self {
            Self::Start => f.write_str("Start"),
            Self::Write { text } => write!(f, "Write({} characters)", n(text)),
            Self::Back => f.write_str("Back"),
            Self::Marked => f.write_str("Marked"),
            Self::Replace { text } => write!(f, "Replace({} characters)", n(text)),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Power {
    Shutdown,
    Restart,
    Sleep,
    Logout,
    /// r33q: "stop", "cancel", "wait" while one of the others waits: nothing turns off.
    Cancel,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum What {
    /// "this", "the top window", "it": the person's window in front, never one of ours.
    This,
    App(String),
    /// A site by name or address: "YouTube", "github.com".
    Site(String),
    /// Every browser that runs, whatever its name.
    Browsers,
    /// Every program window; `but` are the ones to keep ("close everything except Discord").
    Everything {
        but: Vec<String>,
    },
}

/// Where a site or a new window opens. Empty: the browser and the profile the person uses now.
/// r33a: `profile: Some("other")` is "my other Chrome profile": one that is not the one in use.
/// r33o: `profile: Some("here")` is "in the chrome I have open", "here": a new tab in the browser window in front, or
/// the one last in front, in its own profile; never a new or guest profile.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Place {
    pub browser: Option<String>,
    pub profile: Option<String>,
    /// r35a: a private window (Chrome, Brave, Vivaldi `--incognito`, Edge `--inprivate`, Firefox `-private-window`,
    /// Opera `--private`), in the profile named.
    #[serde(default)]
    pub private: bool,
    /// r35a: a new window of the browser ("in a new window"), not a tab.
    #[serde(default)]
    pub window: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum WindowTo {
    Front,
    Smallest,
    Largest,
    Normal,
    Left,
    Right,
    /// r33y: the same place on the next screen.
    NextScreen,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabTo {
    New,
    Close,
    CloseOthers,
    CloseAll,
    Reopen,
    Next,
    Previous,
    /// The tab at this place, from 1.
    At(u8),
    /// The tab whose title or site matches these words.
    Named(String),
    CloseNamed(String),
    /// r33o: every tab but the one whose title or site matches these words.
    CloseAllBut(String),
    /// r35a: the tabs picked (`keep: false`), or every tab but them (`keep: true`), in the browser window in front;
    /// each closed and checked, and the answer says how many. A pick that fits no tab closes nothing.
    Shut {
        keep: bool,
        tabs: Vec<TabPick>,
    },
}

/// r35a: a tab by its place or words: "tab 3", "the last one", "this one", "the mail", "the tabs to the right".
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub enum TabPick {
    /// From 1, left to right.
    At(u8),
    Last,
    /// r35m: the last n tabs.
    End(u8),
    /// The tab in front.
    This,
    /// Every tab whose title or site has these words.
    Named(String),
    /// Every tab right of the one in front.
    Right,
    Left,
}

/// r33g: a question about the PC, answered from Hands' own lists: "is Discord open", "what is open", "which
/// browsers are open", "how many tabs".
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Question {
    Open(String),
    What,
    Browsers,
    Tabs,
}

/// What came of it. `said` is one short sentence for the person; `near` holds close names when nothing fits.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PcDone {
    pub done: bool,
    pub said: String,
    pub near: Vec<String>,
}
