//! PolyAct owns process state and constructs the two role-specific inputs.
//! Native sessions still drive Responses, tools, permissions and cancellation.

pub(crate) mod approvals;
pub(crate) mod background;
mod catalog;
mod context;
mod control;
mod delivery;
mod display;
mod driver;
mod engine;
pub mod fork;
pub mod goals;
pub mod history;
pub(crate) mod instructions;
mod journal;
mod memory;
mod mounts;
mod prompt;
mod render;
mod settings;
mod state;
mod store;
pub(crate) mod tools;
mod wake;
mod warmup;
mod workspace;

pub(crate) use control::has_wake;
pub(crate) use control::wake_if_idle;
pub(crate) use driver::interrupt_process;
pub(crate) use driver::run_process;
pub(crate) use engine::Role;
pub use memory::MemoryAccess;
pub use memory::MemoryTools;

/// Scoped to a single native scheduler session (one wake attempt). The
/// public ErrorEvent cannot represent every terminal sampling outcome.
pub(crate) struct TerminalWakeError;

pub(crate) fn validate_owner_input(
    input: &crate::session::TurnInput,
) -> polyact_protocol::error::Result<()> {
    use crate::session::TurnInput;
    use polyact_user_input::ResolvedUserInput;
    let unsupported = match input {
        TurnInput::FunctionCallOutput(_) => "direct tool output",
        TurnInput::UserInput { content, .. }
            if content.iter().any(|part| {
                matches!(
                    part,
                    ResolvedUserInput::Audio { .. } | ResolvedUserInput::LocalAudio { .. }
                )
            }) =>
        {
            "audio input"
        }
        _ => return Ok(()),
    };
    Err(polyact_protocol::error::PolyActErr::InvalidRequest(
        format!(
            "Scheduler mode does not support {unsupported}. Start a new conversation with --no-scheduler."
        ),
    ))
}
