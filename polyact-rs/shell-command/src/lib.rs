// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Command parsing and safety utilities shared across PolyAct crates.

pub mod shell_detect;
pub mod shell_snapshot;
mod startup;

pub use startup::shell_startup_script;

pub mod bash;
pub(crate) mod command_safety;
pub mod parse_command;
pub mod powershell;

pub use command_safety::is_dangerous_command;
