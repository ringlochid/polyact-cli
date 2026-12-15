use super::*;
use pretty_assertions::assert_eq;
use crate::PromptCacheKey;
use crate::client::ProcessPrefix;
use crate::client::ResponsesHttpExecutor;
use crate::cyber_access_program::ApiKeyCyberAccessPrograms;
use polyact_extension_api::ExtensionData;
use std::sync::OnceLock;

fn client_for(
    process: Option<ThreadId>,
    cache_key: String,
    session_id_override: Option<String>,
) -> ModelClient {
    let (client, _) = model_client_with_counting_attestation(true);
    let extensions = ExtensionData::new(client.state.thread_id.to_string());
    if let Some(id) = process {
        extensions.insert(ProcessPrefix(id));
    }
    let (tx, _) = async_channel::unbounded();
    client.with_session_context(
        PromptCacheKey::Custom(cache_key),
        session_id_override,
        tx,
        &extensions,
        ApiKeyCyberAccessPrograms::UnsupportedProvider,
        None,
    )
}

fn metadata(client: &ModelClient) -> PolyActResponsesMetadata {
    test_responses_metadata_for_client(
        client,
        Some("turn"),
        format!("{}:0", client.state.thread_id),
        None,
        TestPolyActResponsesRequestKind::Turn,
    )
}

fn request(
    client: &ModelClient,
    prompt: &Prompt,
    lite: bool,
) -> anyhow::Result<polyact_api::ResponsesApiRequest> {
    let mut model = test_model_info();
    model.use_responses_lite = lite;
    let mut request = client.build_responses_request(
        prompt,
        &model,
        None,
        polyact_protocol::config_types::ReasoningSummary::None,
        None,
        &metadata(client),
        true,
    )?;
    client.prepare_response_items_for_request(&mut request.input);
    Ok(request)
}

fn message(text: &str) -> ResponseItem {
    serde_json::from_value(json!({
        "type":"message", "role":"user", "content":[{"type":"input_text","text":text}]
    }))
    .unwrap()
}

#[test_case::test_case(false; "standard")]
#[test_case::test_case(true; "responses_lite")]
fn worker_prefix_bytes_match_until_the_private_question(lite: bool) -> anyhow::Result<()> {
    let owner = ThreadId::new();
    let key = format!("{owner}:worker");
    let a = client_for(Some(owner), key.clone(), None);
    let b = client_for(Some(owner), key.clone(), None);
    assert_ne!(a.state.thread_id, b.state.thread_id);
    let mut prompt = Prompt {
        base_instructions: BaseInstructions {
            text: "Shared role instructions".to_owned(),
            provenance: None,
        },
        tools: vec![crate::tools::handlers::plan_spec::create_update_plan_tool()].into(),
        input: vec![message("The shared log"), message("A: first task")],
        ..Default::default()
    };
    let first = request(&a, &prompt, lite)?;
    prompt.input[1] = message("B: second task");
    let second = request(&b, &prompt, lite)?;
    let instructions = usize::from(lite);
    let private = instructions + 2;
    assert_eq!(first.input.len(), private + 1);
    assert_eq!(
        serde_json::to_vec(&first.input[..private])?,
        serde_json::to_vec(&second.input[..private])?
    );
    assert_eq!(
        serde_json::to_vec(&first.tools)?,
        serde_json::to_vec(&second.tools)?
    );
    assert_ne!(first.input[private], second.input[private]);
    assert_eq!(first.prompt_cache_key.as_deref(), Some(key.as_str()));
    assert!(first.input[instructions].id().is_some());
    assert!(first.input[instructions + 1].id().is_none());
    let other = ThreadId::new();
    let different = request(
        &client_for(Some(other), format!("{other}:worker"), None),
        &prompt,
        lite,
    )?;
    assert_ne!(
        first.input[instructions].id(),
        different.input[instructions].id()
    );
    if lite {
        assert_ne!(first.input[0].id(), different.input[0].id());
    }
    Ok(())
}

#[test]
fn process_prefix_does_not_rekey_tool_history_or_change_ordinary_custom_keys() -> anyhow::Result<()>
{
    let owner = ThreadId::new();
    let key = format!("{owner}:worker");
    let worker = client_for(Some(owner), key.clone(), None);
    let ordinary = client_for(None, key.clone(), None);
    let mut call: ResponseItem = serde_json::from_value(json!({
        "type":"function_call", "namespace":"mcp__docs", "name":"lookup",
        "call_id":"real-call-id", "arguments":"{}"
    }))?;
    call.set_id(Some(worker.state.context_ids.next_item("fc")));
    let mut output: ResponseItem = serde_json::from_value(json!({
        "type":"function_call_output", "call_id":"real-call-id", "output":"result"
    }))?;
    output.set_id(Some(worker.state.context_ids.next_item("fco")));
    let prompt = Prompt {
        input: vec![message("Shared log"), message("Private task"), call, output],
        base_instructions: BaseInstructions {
            text: "role".into(),
            provenance: None,
        },
        ..Default::default()
    };
    let actual = request(&worker, &prompt, true)?;
    assert_eq!(&actual.input[1..], &prompt.input[..]);
    let ordinary_request = request(&ordinary, &prompt, true)?;
    assert_ne!(actual.input[0].id(), ordinary_request.input[0].id());
    assert_eq!(
        ordinary_request.prompt_cache_key.as_deref(),
        Some(key.as_str())
    );
    let own = metadata(&ordinary);
    assert_eq!(ordinary.responses_session_id(&own), own.session_id);
    Ok(())
}

#[tokio::test]
async fn only_process_affinity_is_shared_over_http_and_websocket() {
    let owner = ThreadId::new();
    for role in ["worker", "scheduler"] {
        let key = format!("{owner}:{role}");
        let client = client_for(Some(owner), key.clone(), None);
        let meta = metadata(&client);
        let headers = client.build_websocket_headers(&meta).await;
        let options = ResponsesHttpExecutor::new(&client)
            .build_responses_options(
                &Arc::new(OnceLock::new()),
                &meta,
                polyact_api::Compression::None,
                true,
            )
            .await;
        assert_eq!(options.session_id.as_deref(), Some(key.as_str()));
        assert_eq!(options.thread_id.as_deref(), Some(meta.thread_id.as_str()));
        assert_eq!(headers["session-id"], key);
        assert_eq!(headers["thread-id"], meta.thread_id);
        assert_eq!(headers["x-client-request-id"], meta.thread_id);
        assert_eq!(meta.session_id, client.state.thread_id.to_string());
    }
    let overridden = client_for(
        Some(owner),
        format!("{owner}:worker"),
        Some("review".into()),
    );
    assert_eq!(
        overridden.responses_session_id(&metadata(&overridden)),
        "review"
    );
}
