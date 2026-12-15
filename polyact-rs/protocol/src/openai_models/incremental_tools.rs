// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Optional model-catalog overrides for harness-owned incremental tool notices.

use polyact_utils_cached_str::PolyActCachedStr;
use schemars::JsonSchema;
use serde::Deserialize;
use serde::Serialize;
use ts_rs::TS;

/// Incremental tool notice overrides; missing/null or >512-byte values use bundled defaults.
/// Empty strings omit static text but retain runtime names and instructions.
#[derive(Debug, Default, Serialize, Deserialize, Clone, PartialEq, Eq, TS, JsonSchema)]
pub struct IncrementalToolMessages {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tool_update_hint: Option<PolyActCachedStr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed_tools_header: Option<PolyActCachedStr>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub removed_namespaces_header: Option<PolyActCachedStr>,
    /// Prefix supporting `{name}`; the namespace instructions are appended verbatim.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace_instructions_prefix: Option<PolyActCachedStr>,
    /// Message supporting `{name}` when a namespace's instructions are cleared.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub namespace_instructions_cleared: Option<PolyActCachedStr>,
    /// Literal hint before changed Code Mode tool definitions and namespace instructions.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec_tools_update_hint: Option<PolyActCachedStr>,
    /// Literal header before removed Code Mode tool and namespace-instruction identities.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub exec_tools_removed_definitions_header: Option<PolyActCachedStr>,
}
