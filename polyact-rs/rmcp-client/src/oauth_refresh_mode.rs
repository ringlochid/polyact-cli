// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Selects the owner of MCP OAuth refresh and credential persistence.

/// MCP OAuth policy pinned for the lifetime of a connection.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum McpOAuthRefreshMode {
    /// Keep PolyAct's existing refresh and persistence path.
    #[default]
    Legacy,
    /// Let RMCP coordinate refresh through PolyAct's credential store.
    Coordinated,
}
