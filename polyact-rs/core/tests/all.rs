// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
#![recursion_limit = "256"]
#![allow(clippy::expect_used)]

// Single integration test binary that aggregates all test modules.
// The submodules live in `tests/all/`.
pub use polyact_protocol::error;

mod suite;
