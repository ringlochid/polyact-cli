// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Constructs configured boards and installs tools over the shared board interface.
//! Storage, backend behavior and tool implementations live in `polyact-message-board`.

mod backend;
mod extension;
mod mcp;

pub use backend::BoardBackend;
pub use backend::install;

/// Storage selected by the agent consumer for opening, setup and permanent deletion.
pub fn local_board_options() -> polyact_message_board::LocalBoardOptions {
    polyact_message_board::LocalBoardOptions {
        storage_namespace: "agent_message_board".into(),
    }
}
