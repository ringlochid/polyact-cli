// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
mod artifact;
mod backend;
mod extension;
mod tool;

pub use extension::install;

pub(crate) const IMAGE_GEN_NAMESPACE: &str =
    polyact_config::types::ImageGenerationSettings::NAMESPACE;
pub(crate) const IMAGEGEN_TOOL_NAME: &str = "imagegen";
