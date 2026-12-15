// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
pub use polyact_protocol::models::DEFAULT_IMAGE_DETAIL;
pub use polyact_protocol::models::ImageDetail;
use serde::Deserialize;
use serde::Serialize;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum FunctionCallOutputContentItem {
    InputText {
        text: String,
    },
    InputImage {
        image_url: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        detail: Option<ImageDetail>,
    },
    InputAudio {
        audio_url: String,
    },
}
