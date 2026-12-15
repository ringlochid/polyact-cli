// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use polyact_protocol::models::DEFAULT_IMAGE_DETAIL;
use polyact_protocol::models::FunctionCallOutputContentItem;
use polyact_protocol::models::ImageReference;

trait IntoProtocol<T> {
    fn into_protocol(self) -> T;
}

pub(super) fn into_function_call_output_content_items(
    items: Vec<polyact_code_mode::FunctionCallOutputContentItem>,
) -> Vec<FunctionCallOutputContentItem> {
    items.into_iter().map(IntoProtocol::into_protocol).collect()
}

impl IntoProtocol<FunctionCallOutputContentItem>
    for polyact_code_mode::FunctionCallOutputContentItem
{
    fn into_protocol(self) -> FunctionCallOutputContentItem {
        let value = self;
        match value {
            polyact_code_mode::FunctionCallOutputContentItem::InputText { text } => {
                FunctionCallOutputContentItem::InputText { text }
            }
            polyact_code_mode::FunctionCallOutputContentItem::InputImage { image_url, detail } => {
                FunctionCallOutputContentItem::InputImage {
                    image: ImageReference::Inline { image_url },
                    detail: detail.or(Some(DEFAULT_IMAGE_DETAIL)),
                }
            }
            polyact_code_mode::FunctionCallOutputContentItem::InputAudio { audio_url } => {
                FunctionCallOutputContentItem::inline_audio(audio_url)
            }
        }
    }
}
