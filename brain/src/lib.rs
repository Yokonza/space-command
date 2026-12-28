//! The brain: models, planner, tools, memory. No Tauri, no desktop access of its own:
//! everything on the desktop goes through a `Desk` (Hands).

pub mod access;
pub mod cli_agent;
pub mod codex_live;
pub mod desk;
pub mod diff;
pub mod effects;
pub mod files;
pub mod hands_client;
pub mod instructions;
pub mod keys;
pub mod live;
pub mod mcp;
pub mod memory;
pub mod model;
pub mod mood;
pub mod own;
pub mod planner;
pub mod providers;
pub mod receipt;
pub mod selfedit;
pub mod settings;
pub mod tools;
