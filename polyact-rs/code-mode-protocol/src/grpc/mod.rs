// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
#![allow(clippy::double_must_use)] // Emitted by async_trait in the generated tonic service.

#[cfg(polyact_bazel)]
pub use code_mode_proto::polyact::code_mode::v1::*;

#[cfg(not(polyact_bazel))]
tonic::include_proto!("polyact.code_mode.v1");

pub const MAX_IDENTIFIER_BYTES: usize = 256;

/// Decimal nanoseconds a completed result was buffered before a wait or terminate retrieved it.
/// Zero means immediate delivery. Hosts omit this metadata if no completed result was retrieved.
pub const RESULT_BUFFERED_FOR_NS_METADATA: &str = "polyact-code-mode-result-buffered-for-ns";
