//! The Tauri commands the windows call by name (`ui/src/shared/api.ts`), one file per subject.

use super::*;

mod asking;
mod connections;
mod desktop;
mod history;
mod models;
mod routines;

pub(crate) use asking::*;
pub(crate) use connections::*;
pub(crate) use desktop::*;
pub(crate) use history::*;
pub(crate) use models::*;
pub(crate) use routines::*;

type A<'a> = State<'a, Arc<App>>;
