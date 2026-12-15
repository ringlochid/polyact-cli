// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Read-path helpers for PolyAct memories.
//!
//! This crate owns memory injection, memory citation parsing, and telemetry
//! classification for read access to the memory folder. It intentionally does
//! not depend on the memory write pipeline.

pub mod citations;
mod metrics;
pub mod usage;

use polyact_utils_absolute_path::AbsolutePathBuf;

pub fn memory_root(polyact_home: &AbsolutePathBuf) -> AbsolutePathBuf {
    polyact_home.join("memories")
}
