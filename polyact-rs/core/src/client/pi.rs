//! Opt-in Pi inference transport. Only provider-specific credentials and settings
//! go over the private pipe. Do not pass native Responses metadata or login state.
use super::InferenceTraceAttempt;
use super::ModelClientSession;
use super::ModelInfo;
use super::OpenedModelResponse;
use super::PolyActResponsesMetadata;
use super::Prompt;
use super::SamplingOptions;
use super::SessionTelemetry;
use polyact_api::ApiError;
use polyact_api::ResponseEvent;
use polyact_api::ResponseStream;
use polyact_protocol::error::PolyActErr;
use polyact_protocol::error::Result;
use polyact_protocol::models::ResponseItem;
use polyact_protocol::protocol::TokenUsage;
use serde::Deserialize;
use serde::Serialize;
use std::collections::HashMap;
use std::path::PathBuf;
use std::process::Stdio;
use std::sync::Arc;
use std::time::Duration;
use tokio::io::AsyncBufReadExt;
use tokio::io::AsyncWriteExt;
use tokio::io::BufReader;
use tokio::sync::Mutex;
use tokio::sync::mpsc;
use uuid::Uuid;

const MARKER: &str = "polyact-pi:1:";

pub(super) fn strip_signatures(input: &mut Vec<ResponseItem>) {
    input.retain_mut(|item| {
        match item {
            ResponseItem::Reasoning {
                encrypted_content: Some(value),
                ..
            } if value.starts_with(MARKER) => return false,
            ResponseItem::FunctionCall {
                encrypted_content, ..
            }
            | ResponseItem::CustomToolCall {
                encrypted_content, ..
            } if encrypted_content
                .as_deref()
                .is_some_and(|s| s.starts_with(MARKER)) =>
            {
                *encrypted_content = None
            }
            _ => {}
        }
        true
    });
}

fn required(name: &str) -> Result<String> {
    std::env::var(name)
        .ok()
        .filter(|s| !s.trim().is_empty())
        .ok_or_else(|| {
            PolyActErr::InvalidRequest(format!("Set {name} before using this Pi model."))
        })
}

fn env_value(name: &str) -> Option<String> {
    std::env::var(name).ok().filter(|s| !s.trim().is_empty())
}

// Explicit per-request configuration only. No untrusted model id or
// credential data is used to construct an environment variable name.
fn cloud_settings(provider: &str, has_key: bool) -> Result<HashMap<String, String>> {
    let mut settings = HashMap::new();
    let names: &[&str] = match provider {
        "azure" => &[
            "AZURE_OPENAI_RESOURCE_NAME",
            "AZURE_OPENAI_DEPLOYMENT_NAME_MAP",
            "AZURE_OPENAI_API_VERSION",
        ],
        "cloudflare-ai-gateway" => &["CLOUDFLARE_ACCOUNT_ID", "CLOUDFLARE_GATEWAY_ID"],
        "cloudflare-workers-ai" => &["CLOUDFLARE_ACCOUNT_ID"],
        "google-vertex" if !has_key => &[
            "GOOGLE_CLOUD_PROJECT",
            "GCLOUD_PROJECT",
            "GOOGLE_CLOUD_LOCATION",
            "GOOGLE_APPLICATION_CREDENTIALS",
        ],
        "amazon-bedrock" if has_key => &["AWS_REGION", "AWS_DEFAULT_REGION"],
        "amazon-bedrock" if env_value("AWS_PROFILE").is_some() => {
            &["AWS_PROFILE", "AWS_REGION", "AWS_DEFAULT_REGION"]
        }
        "amazon-bedrock" => &[
            "AWS_ACCESS_KEY_ID",
            "AWS_SECRET_ACCESS_KEY",
            "AWS_SESSION_TOKEN",
            "AWS_REGION",
            "AWS_DEFAULT_REGION",
        ],
        _ => &[],
    };
    for name in names {
        if let Some(value) = env_value(name) {
            if matches!(
                *name,
                "CLOUDFLARE_ACCOUNT_ID" | "CLOUDFLARE_GATEWAY_ID" | "AZURE_OPENAI_RESOURCE_NAME"
            ) && !value
                .chars()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, '-' | '_'))
            {
                return Err(PolyActErr::InvalidRequest(format!("Invalid {name}")));
            }
            settings.insert((*name).to_owned(), value);
        } else if name.starts_with("CLOUDFLARE_") {
            return Err(PolyActErr::InvalidRequest(format!(
                "Set {name} for {provider}"
            )));
        }
    }
    if provider == "google-vertex" && !has_key {
        let path = settings
            .get("GOOGLE_APPLICATION_CREDENTIALS")
            .map(PathBuf::from)
            .or_else(|| {
                dirs::home_dir()
                    .map(|home| home.join(".config/gcloud/application_default_credentials.json"))
            })
            .filter(|p| p.is_absolute() && p.is_file());
        if let Some(path) = path
            && settings.contains_key("GOOGLE_CLOUD_LOCATION")
            && (settings.contains_key("GOOGLE_CLOUD_PROJECT")
                || settings.contains_key("GCLOUD_PROJECT"))
        {
            settings.insert(
                "GOOGLE_APPLICATION_CREDENTIALS".into(),
                path.to_string_lossy().into_owned(),
            );
        } else {
            return Err(PolyActErr::InvalidRequest(
                "Set GOOGLE_CLOUD_API_KEY or configure Vertex ADC with project and location".into(),
            ));
        }
    }
    if provider == "amazon-bedrock"
        && !has_key
        && !settings.contains_key("AWS_PROFILE")
        && !(settings.contains_key("AWS_ACCESS_KEY_ID")
            && settings.contains_key("AWS_SECRET_ACCESS_KEY"))
    {
        return Err(PolyActErr::InvalidRequest(
            "Set AWS_BEARER_TOKEN_BEDROCK, AWS_PROFILE or AWS credentials".into(),
        ));
    }
    Ok(settings)
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
struct WireRequest<'a> {
    id: &'a str,
    provider: &'a str,
    model: &'a str,
    base_url: Option<String>,
    api_key: Option<String>,
    env: HashMap<String, String>,
    effort: Option<super::ReasoningEffortConfig>,
    instructions: &'a str,
    tools: &'a [polyact_tools::ToolSpec],
    input: Vec<ResponseItem>,
    idle_ms: u128,
}

fn prepare_input(input: &mut Vec<ResponseItem>) {
    input.retain_mut(|item| {
        item.clear_internal_chat_message_metadata_passthrough();
        item.clear_content_item_metadata();
        match item {
            ResponseItem::FunctionCall {
                encrypted_function_args,
                ..
            } => *encrypted_function_args = None,
            ResponseItem::Message { .. }
            | ResponseItem::CustomToolCall { .. }
            | ResponseItem::FunctionCallOutput { .. }
            | ResponseItem::CustomToolCallOutput { .. }
            | ResponseItem::AdditionalTools { .. }
            | ResponseItem::Reasoning { .. } => {}
            _ => return false,
        }
        match item {
            ResponseItem::Reasoning {
                encrypted_content: Some(data),
                ..
            }
            | ResponseItem::FunctionCall {
                encrypted_content: Some(data),
                ..
            }
            | ResponseItem::CustomToolCall {
                encrypted_content: Some(data),
                ..
            } if data.starts_with(MARKER) => {}
            ResponseItem::Reasoning { .. } => return false,
            _ => item.clear_encrypted_content(),
        }
        true
    });
}

impl ModelClientSession {
    pub(super) async fn open_pi(
        &mut self,
        prompt: &Prompt,
        model_info: &ModelInfo,
        telemetry: &SessionTelemetry,
        sampling: SamplingOptions,
        metadata: &PolyActResponsesMetadata,
    ) -> Result<OpenedModelResponse> {
        let route = polyact_models_manager::pi::route(&model_info.slug).ok_or_else(|| {
            PolyActErr::InvalidRequest("Unknown Pi model. Run pa pi list to see model IDs.".into())
        })?;
        let provider = route.provider;
        let model = route.model;
        let url_var = match provider {
            "chat" => "POLYACT_PI_CHAT_BASE_URL",
            "anthropic" => "POLYACT_PI_ANTHROPIC_BASE_URL",
            "google" => "POLYACT_PI_GOOGLE_BASE_URL",
            "azure" => "AZURE_OPENAI_BASE_URL",
            _ => "",
        };
        if metadata.guardian_replay_tool.is_some() || prompt.output_schema.is_some() {
            return Err(PolyActErr::InvalidRequest(
                "Pi does not support encrypted review or strict output schemas.".into(),
            ));
        }
        let base = if provider == "chat" {
            Some(required(url_var)?)
        } else if url_var.is_empty() {
            None
        } else {
            env_value(url_var)
        };
        if let Some(value) = &base {
            let url = url::Url::parse(value)
                .map_err(|_| PolyActErr::InvalidRequest(format!("Invalid {url_var}")))?;
            if !(url.scheme() == "https"
                || url.scheme() == "http"
                    && matches!(url.host_str(), Some("127.0.0.1" | "localhost" | "[::1]")))
                || !url.username().is_empty()
                || url.password().is_some()
                || url.query().is_some()
                || url.fragment().is_some()
            {
                return Err(PolyActErr::InvalidRequest(format!(
                    "{url_var} requires HTTPS or loopback HTTP without credentials or query"
                )));
            }
        }
        let mut key = route.keys.iter().find_map(|k| env_value(k));
        if provider == "openrouter"
            && key.is_none()
            && let Some(home) = dirs::home_dir()
        {
            let file = home.join(".polyact-pi/openrouter.key");
            if tokio::fs::symlink_metadata(&file)
                .await
                .is_ok_and(|m| m.is_file() && m.len() <= 8192)
            {
                key = tokio::fs::read_to_string(file)
                    .await
                    .ok()
                    .filter(|s| !s.trim().is_empty());
            }
        }
        if key.is_none() && !matches!(provider, "google-vertex" | "amazon-bedrock") {
            return Err(PolyActErr::InvalidRequest(format!(
                "Set {} before using {provider}",
                route.keys.join(" or ")
            )));
        }
        let mut env = cloud_settings(provider, key.is_some())?;
        if provider == "azure" {
            if let Some(url) = base.as_ref() {
                env.insert("AZURE_OPENAI_BASE_URL".into(), url.clone());
            } else if !env.contains_key("AZURE_OPENAI_RESOURCE_NAME") {
                return Err(PolyActErr::InvalidRequest(
                    "Set AZURE_OPENAI_BASE_URL or AZURE_OPENAI_RESOURCE_NAME".into(),
                ));
            }
        }
        if key.as_deref().is_some_and(|s| s.contains("sk-ant-oat")) {
            return Err(PolyActErr::InvalidRequest(
                "Use an Anthropic API key, not an OAuth token".into(),
            ));
        }
        let client = &self.client;
        client.validate_required_cyber_access_program(None)?;
        let thread = client.state.thread_id.to_string();
        let kind = polyact_extension_api::ModelRequestKind::Generation;
        crate::model_request::check_budget(&client.request_contributors, &thread, kind).await?;
        client.check_generation_start(metadata)?;
        let interceptors = crate::model_request::prepare(
            &client.request_contributors,
            &thread,
            &model_info.slug,
            kind,
            &mut None,
        );
        let id = Uuid::new_v4().simple().to_string();
        let mut input = prompt.get_formatted_input_for_request(model_info);
        prepare_input(&mut input);
        let mut frame = serde_json::to_vec(&WireRequest {
            id: &id,
            provider,
            model,
            base_url: base,
            api_key: key,
            env,
            effort: sampling.reasoning_effort,
            instructions: &prompt.base_instructions.text,
            tools: prompt.tools.as_ref(),
            input,
            idle_ms: client
                .state
                .provider
                .info()
                .stream_idle_timeout()
                .as_millis(),
        })?;
        frame.push(b'\n');
        let stream = submit(id, frame).await?;
        Ok(OpenedModelResponse {
            stream,
            wait_for_output: false,
            telemetry: telemetry.clone(),
            trace: InferenceTraceAttempt::disabled(),
            client: Arc::clone(&client.state),
            interceptors,
            continuation: None,
        })
    }
}

type Events = mpsc::Sender<std::result::Result<ResponseEvent, ApiError>>;
struct Request {
    id: String,
    frame: Vec<u8>,
    events: Events,
}

// One owner multiplexes stdout. Reading and writing use different tasks so
// parallel large prompts cannot deadlock a child waiting for stdout to drain.
static BRIDGE: Mutex<Option<mpsc::Sender<Request>>> = Mutex::const_new(None);

async fn submit(id: String, frame: Vec<u8>) -> Result<ResponseStream> {
    let (events, rx_event) = mpsc::channel(super::RESPONSE_STREAM_CHANNEL_CAPACITY);
    let mut guard = BRIDGE.lock().await;
    if guard.as_ref().is_none_or(mpsc::Sender::is_closed) {
        *guard = Some(start()?);
    }
    let sender = guard.as_ref().expect("bridge initialized").clone();
    drop(guard);
    sender
        .send(Request { id, frame, events })
        .await
        .map_err(|_| PolyActErr::InvalidRequest("Pi bridge stopped".into()))?;
    Ok(ResponseStream {
        rx_event,
        routing_affinity: None,
        upstream_request_id: None,
        interrupt: None,
    })
}

fn start() -> Result<mpsc::Sender<Request>> {
    let script = PathBuf::from(required("POLYACT_PI_BRIDGE")?);
    if !script.is_absolute() || !script.is_file() {
        return Err(PolyActErr::InvalidRequest(
            "POLYACT_PI_BRIDGE must point to the installed bridge.mjs".into(),
        ));
    }
    let node = std::env::var_os("POLYACT_PI_NODE")
        .map(PathBuf::from)
        .or_else(|| which::which("node").ok())
        .filter(|p| p.is_absolute())
        .ok_or_else(|| {
            PolyActErr::InvalidRequest("Install Node.js 22.19 or newer to use Pi".into())
        })?;
    let mut command = tokio::process::Command::new(node);
    command.env_clear();
    for name in [
        "SystemRoot",
        "WINDIR",
        "TEMP",
        "TMP",
        "TMPDIR",
        "NODE_EXTRA_CA_CERTS",
        "SSL_CERT_FILE",
    ] {
        if let Some(value) = std::env::var_os(name) {
            command.env(name, value);
        }
    }
    let mut child = command
        .arg(&script)
        .current_dir(script.parent().unwrap_or(&script))
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .kill_on_drop(true)
        .spawn()
        .map_err(|err| PolyActErr::InvalidRequest(format!("Cannot start Pi bridge: {err}")))?;
    let mut stdin = child.stdin.take().expect("piped stdin");
    let stdout = child.stdout.take().expect("piped stdout");
    let (sender, mut requests) = mpsc::channel::<Request>(8);
    let (write, mut frames) = mpsc::channel::<Vec<u8>>(8);
    let mut writer = tokio::spawn(async move {
        while let Some(frame) = frames.recv().await {
            if stdin.write_all(&frame).await.is_err() {
                break;
            }
        }
    });
    tokio::spawn(async move {
        let mut lines = BufReader::new(stdout).lines();
        let mut pending = HashMap::<String, Events>::new();
        let mut tick = tokio::time::interval(Duration::from_millis(100));
        loop {
            tokio::select! {
                _ = &mut writer => break,
                request = requests.recv(), if write.capacity() > 0 => {
                    let Some(request) = request else { break };
                    if request.events.is_closed() {
                        continue;
                    }
                    pending.insert(request.id, request.events);
                    if write.try_send(request.frame).is_err() {
                        break;
                    }
                }
                _ = tick.tick() => {
                    if pending.is_empty() {
                        continue;
                    }
                    let cancelled: Vec<_> = pending.iter()
                        .filter(|(_, events)| events.is_closed())
                        .take(write.capacity())
                        .map(|(id, _)| id.clone())
                        .collect();
                    for id in cancelled {
                        pending.remove(&id);
                        let frame = format!("{{\"id\":\"{id}\",\"cancel\":true}}\n");
                        if write.try_send(frame.into_bytes()).is_err() {
                            break;
                        }
                    }
                }
                line = lines.next_line() => {
                    let Ok(Some(line)) = line else { break };
                    let Ok(reply) = serde_json::from_str::<Reply>(&line) else { break };
                    let Some(events) = pending.get(&reply.id) else { continue };
                    let event = reply.event.into_event(&reply.id);
                    let terminal = matches!(event, Ok(ResponseEvent::Completed { .. }) | Err(_));
                    if events.send(event).await.is_ok() && terminal {
                        pending.remove(&reply.id);
                    }
                }
            }
        }
        requests.close();
        writer.abort();
        let _ = child.kill().await;
        for events in pending.into_values() {
            let error = ApiError::InvalidRequest {
                message:
                    "Pi bridge stopped. Check Node.js >=22.19 and the installed pi-ai dependency."
                        .into(),
            };
            let _ = events.send(Err(error)).await;
        }
    });
    Ok(sender)
}

#[derive(Deserialize)]
struct Reply {
    id: String,
    #[serde(flatten)]
    event: Event,
}

#[derive(Deserialize)]
#[serde(tag = "type", rename_all = "snake_case")]
enum Event {
    Created,
    Added { item: ResponseItem },
    Item { item: ResponseItem },
    TextDelta { delta: String },
    ThinkingDelta { delta: String },
    Done { usage: TokenUsage },
    Error { reason: String },
}
impl Event {
    fn into_event(self, id: &str) -> std::result::Result<ResponseEvent, ApiError> {
        Ok(match self {
            Self::Created => ResponseEvent::Created {
                response_id: Some(id.to_string()),
            },
            Self::Added { item } => ResponseEvent::OutputItemAdded(item),
            Self::Item { item } => ResponseEvent::OutputItemDone(item),
            Self::TextDelta { delta } => ResponseEvent::OutputTextDelta(delta),
            Self::ThinkingDelta { delta } => ResponseEvent::ReasoningSummaryDelta {
                delta,
                summary_index: 0,
            },
            Self::Done { usage } => ResponseEvent::Completed {
                response_id: id.to_string(),
                token_usage: Some(usage),
                usage_metadata: None,
                reasoning_removals: None,
                end_turn: None,
            },
            Self::Error { reason } => {
                return Err(ApiError::InvalidRequest {
                    message: format!("Pi: {reason}"),
                });
            }
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn native_opaque_fields_are_not_forwarded_to_pi() {
        let mut input: Vec<ResponseItem> = serde_json::from_value(json!([
            {"type":"reasoning","summary":[],"encrypted_content":"native-blob"},
            {"type":"message","role":"assistant","content":[],"encrypted_content":"native-blob"},
            {"type":"function_call","name":"get","call_id":"a","arguments":"{}",
             "encrypted_content":"native-blob","encrypted_function_args":["native-blob"]},
            {"type":"custom_tool_call","name":"exec","call_id":"b","input":"42",
             "encrypted_content":"polyact-pi:1:[]"}
        ]))
        .unwrap();
        prepare_input(&mut input);
        assert_eq!(input.len(), 3);
        let wire = serde_json::to_string(&input).unwrap();
        assert!(!wire.contains("native-blob"));
        assert!(wire.contains(MARKER));
    }

    #[test]
    fn routes_are_explicit_and_never_use_openai_credentials() {
        use polyact_models_manager::pi::route;
        assert_eq!(route("pi/chat/vendor/model").unwrap().model, "vendor/model");
        assert_eq!(route("pi/google/gemini").unwrap().keys[0], "GEMINI_API_KEY");
        assert!(route("pi/google-ai-ultra/x").is_none());
        assert!(route("gpt-5").is_none());
        assert!(route("pi/chat/").is_none());
    }
    #[test]
    fn bridge_items_decode_and_pi_metadata_is_local() {
        let mut input = Vec::new();
        for item in [
            json!({"type":"message","id":"msg_1","role":"assistant","content":[{"type":"output_text","text":"hello"}]}),
            json!({"type":"reasoning","id":"rs_1","summary":[{"type":"summary_text","text":"ok"}],"encrypted_content":"polyact-pi:1:[]"}),
            json!({"type":"custom_tool_call","id":"ctc_1","name":"exec","call_id":"abc","input":"42","encrypted_content":"polyact-pi:1:[]"}),
            json!({"type":"function_call","id":"fc_1","name":"get","call_id":"def","arguments":"{}"}),
        ] {
            let reply: Reply =
                serde_json::from_value(json!({"id":"1","type":"item","item":item})).unwrap();
            let Event::Item { item } = reply.event else {
                panic!()
            };
            input.push(item);
        }
        strip_signatures(&mut input);
        assert_eq!(input.len(), 3);
        assert!(!serde_json::to_string(&input).unwrap().contains(MARKER));
    }
}
