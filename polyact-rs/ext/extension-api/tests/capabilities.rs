// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use polyact_extension_api::NoopResponseItemInjector;
use polyact_extension_api::ResponseItemInjector;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::ResponseInputItem;
use pretty_assertions::assert_eq;

#[tokio::test]
async fn noop_response_item_injector_returns_original_items() {
    let items = vec![ResponseInputItem::Message {
        role: "user".to_string(),
        content: vec![ContentItem::InputText {
            text: "keep this input".to_string(),
        }],
        phase: None,
    }];

    let returned_items = NoopResponseItemInjector
        .inject_response_items(items.clone())
        .await
        .expect_err("noop injector should reject same-turn injection");

    assert_eq!(returned_items, items);
}
