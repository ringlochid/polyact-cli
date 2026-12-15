// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! The unified mention popup used by default in the TUI.
//!
//! The `mentions_v2` feature flag remains temporarily as a rollback path: disabling it restores
//! the legacy split mention and file-search popups.

mod candidate;
mod filter;
mod footer;
mod popup;
mod render;
mod search_catalog;
mod search_mode;

pub(super) use candidate::Candidate;
pub(crate) use candidate::Selection as MentionV2Selection;
pub(crate) use popup::Popup as MentionV2Popup;
pub(crate) use search_catalog::build_search_catalog;
pub(crate) use search_catalog::plugin_mention_name;
pub(super) use search_catalog::plugin_name_and_marketplace;
pub(super) use search_catalog::process_mentions;
pub(crate) use search_catalog::worker_mentions;
