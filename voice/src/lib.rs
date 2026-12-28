//! Space Command's voice: microphone, hearing, end of speech, speaking. No UI here; the app joins it.
pub mod audio;
pub mod family;
pub mod hear;
pub mod idle;
pub mod listen;
pub mod speak;
pub mod wake;

pub use audio::{Mic, Player, Samples, Source};
pub use hear::Hear;
pub use listen::{Event, Heard, Vad, listen};
pub use speak::{Speak, Speaker};
