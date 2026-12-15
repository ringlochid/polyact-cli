// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use std::sync::LazyLock;
use std::time::Duration;

use crate::facts::AppInvocation;
use crate::facts::ArtifactOperation;
use crate::facts::ArtifactOperationLifecycle;
use crate::facts::PolyActCompactionEvent;
use crate::facts::PolyActErrKind;
use crate::facts::PolyActGoalEvent;
use crate::facts::CompactionImplementation;
use crate::facts::CompactionPhase;
use crate::facts::CompactionReason;
use crate::facts::CompactionStatus;
use crate::facts::CompactionStrategy;
use crate::facts::CompactionTrigger;
use crate::facts::ElicitationType;
use crate::facts::GoalEventKind;
use crate::facts::HookRunFact;
use crate::facts::ImagePreparationMetadata;
use crate::facts::InvocationType;
use crate::facts::PluginEventMetadata;
use crate::facts::PluginInstallRequested;
use crate::facts::PluginState;
use crate::facts::SubAgentThreadStartedInput;
use crate::facts::ThreadInitializationMode;
use crate::facts::TrackEventsContext;
use crate::facts::TurnAnalyticsMetadata;
use crate::facts::TurnStatus;
use crate::facts::TurnSteerRejectionReason;
use crate::facts::TurnSteerResult;
use crate::facts::TurnSubmissionType;
use crate::guardian_v2::GuardianV2EventRequest;
use crate::now_unix_millis;
use polyact_app_server_protocol::PolyActErrorInfo;
use polyact_app_server_protocol::CommandExecutionSource;
use polyact_login::default_client::originator;
use polyact_plugin::PluginId;
use polyact_plugin::PluginTelemetryMetadata;
use polyact_plugin_archive_verification::PluginInstallTelemetry;
use polyact_protocol::approvals::NetworkApprovalProtocol;
use polyact_protocol::error::PolyActErrorSubreason;
use polyact_protocol::models::AdditionalPermissionProfile;
use polyact_protocol::models::SandboxPermissions;
use polyact_protocol::protocol::GuardianAssessmentOutcome;
use polyact_protocol::protocol::GuardianCommandSource;
use polyact_protocol::protocol::GuardianRiskLevel;
use polyact_protocol::protocol::GuardianUserAuthorization;
use polyact_protocol::protocol::HookEventName;
use polyact_protocol::protocol::HookExecutionMode;
use polyact_protocol::protocol::HookHandlerType;
use polyact_protocol::protocol::HookRunStatus;
use polyact_protocol::protocol::HookSource;
use polyact_protocol::protocol::SubAgentSource;
use polyact_protocol::protocol::ThreadSource;
use polyact_protocol::protocol::TokenUsage;
use serde::Serialize;
use std::collections::BTreeMap;

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppServerRpcTransport {
    Stdio,
    Websocket,
    InProcess,
}

#[derive(Serialize)]
pub(crate) struct TrackEventsRequest {
    pub(crate) events: Vec<TrackEventRequest>,
}

#[derive(Serialize)]
#[serde(untagged)]
pub(crate) enum TrackEventRequest {
    SkillInvocation(SkillInvocationEventRequest),
    ThreadInitialized(ThreadInitializedEvent),
    ThreadArchive(ThreadArchiveEvent),
    GuardianReview(Box<GuardianReviewEventRequest>),
    GuardianV2(Box<GuardianV2EventRequest>),
    AppMentioned(PolyActAppMentionedEventRequest),
    AppUsed(PolyActAppUsedEventRequest),
    HookRun(PolyActHookRunEventRequest),
    Compaction(Box<PolyActCompactionEventRequest>),
    Goal(Box<PolyActGoalEventRequest>),
    ThreadHintStatus(Box<crate::thread_hint::ThreadHintStatusEventRequest>),
    McpRuntimeRefresh(Box<crate::mcp_runtime_refresh::McpRuntimeRefreshEventRequest>),
    TurnEvent(Box<PolyActTurnEventRequest>),
    TurnSteer(PolyActTurnSteerEventRequest),
    ArtifactOperation(PolyActArtifactOperationEventRequest),
    CommandExecution(PolyActCommandExecutionEventRequest),
    PluginMeasurement(PolyActPluginMeasurementEventRequest),
    FileChange(PolyActFileChangeEventRequest),
    CuaToolCallStarted(PolyActCuaToolCallStartedEventRequest),
    McpToolCall(PolyActMcpToolCallEventRequest),
    DynamicToolCall(PolyActDynamicToolCallEventRequest),
    ControlToolCall(PolyActControlToolCallEventRequest),
    CollabAgentToolCall(PolyActCollabAgentToolCallEventRequest),
    WebSearch(PolyActWebSearchEventRequest),
    ImageGeneration(PolyActImageGenerationEventRequest),
    AcceptedLineFingerprints(Box<PolyActAcceptedLineFingerprintsEventRequest>),
    #[allow(dead_code)]
    ReviewEvent(PolyActReviewEventRequest),
    PluginUsed(PolyActPluginUsedEventRequest),
    PluginInstallRequested(PolyActPluginInstallRequestedEventRequest),
    PluginInstalled(PolyActPluginEventRequest),
    PluginUninstalled(PolyActPluginEventRequest),
    PluginEnabled(PolyActPluginEventRequest),
    PluginDisabled(PolyActPluginEventRequest),
    PluginInstallFailed(PolyActPluginInstallFailedEventRequest),
    ExternalAgentConfigImportCompleted(PolyActOnboardingExternalAgentImportCompleteEventRequest),
    ExternalAgentConfigImportFailure(PolyActOnboardingExternalAgentImportFailureEventRequest),
}

#[derive(Serialize)]
pub(crate) struct PolyActArtifactOperationEventParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) turn_trigger: Option<String>,
    pub(crate) thread_id: String,
    pub(crate) turn_id: String,
    pub(crate) item_id: String,
    pub(crate) lifecycle: ArtifactOperationLifecycle,
    pub(crate) occurred_at_ms: u64,
    pub(crate) product_client_id: String,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) model_slug: String,
    pub(crate) plugin_id: String,
    pub(crate) script_path: String,
    pub(crate) skill: String,
    pub(crate) artifact_type: String,
    pub(crate) operation_kind: String,
    pub(crate) expected_output_count: u32,
    pub(crate) output_format: String,
    pub(crate) execution_backend: String,
}

#[derive(Serialize)]
pub(crate) struct PolyActArtifactOperationEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActArtifactOperationEventParams,
}

pub(crate) fn polyact_artifact_operation_event_request(
    tracking: TrackEventsContext,
    operation: ArtifactOperation,
) -> PolyActArtifactOperationEventRequest {
    let turn = tracking.turn_metadata.as_deref();
    PolyActArtifactOperationEventRequest {
        event_type: "polyact_artifact_operation",
        event_params: PolyActArtifactOperationEventParams {
            turn_trigger: turn.and_then(TurnAnalyticsMetadata::turn_trigger),
            thread_id: tracking.thread_id,
            turn_id: tracking.turn_id,
            item_id: operation.item_id,
            lifecycle: operation.lifecycle,
            occurred_at_ms: operation.occurred_at_ms,
            product_client_id: tracking.product_client_id,
            runtime: current_runtime_metadata(),
            model_slug: tracking.model_slug,
            plugin_id: operation.plugin_id,
            script_path: operation.script_path,
            skill: operation.skill,
            artifact_type: operation.artifact_type,
            operation_kind: operation.operation_kind,
            expected_output_count: operation.expected_output_count,
            output_format: operation.output_format,
            execution_backend: operation.execution_backend,
        },
    }
}

impl TrackEventRequest {
    pub(crate) fn event_type(&self) -> &'static str {
        match self {
            Self::SkillInvocation(event) => event.event_type,
            Self::ThreadInitialized(event) => event.event_type,
            Self::ThreadArchive(event) => event.event_type,
            Self::GuardianReview(event) => event.event_type,
            Self::GuardianV2(event) => event.event_type,
            Self::AppMentioned(event) => event.event_type,
            Self::AppUsed(event) => event.event_type,
            Self::HookRun(event) => event.event_type,
            Self::Compaction(event) => event.event_type,
            Self::Goal(event) => event.event_type,
            Self::ThreadHintStatus(event) => event.event_type,
            Self::McpRuntimeRefresh(event) => event.event_type,
            Self::TurnEvent(event) => event.event_type,
            Self::TurnSteer(event) => event.event_type,
            Self::ArtifactOperation(event) => event.event_type,
            Self::CommandExecution(event) => event.event_type,
            Self::PluginMeasurement(event) => event.event_type,
            Self::FileChange(event) => event.event_type,
            Self::CuaToolCallStarted(event) => event.event_type,
            Self::McpToolCall(event) => event.event_type,
            Self::DynamicToolCall(event) => event.event_type,
            Self::ControlToolCall(event) => event.event_type,
            Self::CollabAgentToolCall(event) => event.event_type,
            Self::WebSearch(event) => event.event_type,
            Self::ImageGeneration(event) => event.event_type,
            Self::AcceptedLineFingerprints(event) => event.event_type,
            Self::ReviewEvent(event) => event.event_type,
            Self::PluginUsed(event) => event.event_type,
            Self::PluginInstallRequested(event) => event.event_type,
            Self::PluginInstalled(event)
            | Self::PluginUninstalled(event)
            | Self::PluginEnabled(event)
            | Self::PluginDisabled(event) => event.event_type,
            Self::PluginInstallFailed(event) => event.event_type,
            Self::ExternalAgentConfigImportCompleted(event) => event.event_type,
            Self::ExternalAgentConfigImportFailure(event) => event.event_type,
        }
    }

    pub(crate) fn should_send_in_isolated_request(&self) -> bool {
        matches!(self, Self::AcceptedLineFingerprints(_))
    }

    pub(crate) fn can_send_with_api_key_auth(&self) -> bool {
        match self {
            Self::PluginUsed(event) => event.event_params.plugin.plugin_id.is_some(),
            Self::SkillInvocation(event) => event.event_params.plugin_id.is_some(),
            Self::CuaToolCallStarted(event) => event.event_params.plugin_id.is_some(),
            Self::McpToolCall(event) => event.event_params.plugin_id.is_some(),
            Self::ArtifactOperation(event) => !event.event_params.plugin_id.is_empty(),
            Self::PluginMeasurement(event) => !event.event_params.plugin_id.is_empty(),
            _ => false,
        }
    }
}

#[derive(Serialize)]
pub(crate) struct PolyActAcceptedLineFingerprintsEventParams {
    pub(crate) event_type: &'static str,
    pub(crate) turn_id: String,
    pub(crate) thread_id: String,
    pub(crate) product_surface: Option<String>,
    pub(crate) model_slug: Option<String>,
    pub(crate) completed_at: u64,
    pub(crate) repo_hash: Option<String>,
    pub(crate) accepted_added_lines: u64,
    pub(crate) accepted_deleted_lines: u64,
    // Analytics ingestion and warehouse schemas require this field on the wire.
    // Keep it statically empty; line fingerprints are no longer generated.
    pub(crate) line_fingerprints: [(); 0],
}

#[derive(Serialize)]
pub(crate) struct PolyActAcceptedLineFingerprintsEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActAcceptedLineFingerprintsEventParams,
}

#[derive(Serialize)]
pub(crate) struct SkillInvocationEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) skill_id: String,
    pub(crate) skill_name: String,
    pub(crate) event_params: SkillInvocationEventParams,
}

#[derive(Serialize)]
pub(crate) struct SkillInvocationEventParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) turn_trigger: Option<String>,
    pub(crate) product_client_id: Option<String>,
    pub(crate) skill_scope: Option<String>,
    pub(crate) plugin_id: Option<String>,
    pub(crate) remote_plugin_id: Option<String>,
    pub(crate) thread_id: Option<String>,
    pub(crate) turn_id: Option<String>,
    pub(crate) voice_session_id: Option<String>,
    pub(crate) invoke_type: Option<InvocationType>,
    pub(crate) model_slug: Option<String>,
}

#[derive(Clone, Serialize)]
pub(crate) struct PolyActAppServerClientMetadata {
    pub(crate) product_client_id: String,
    pub(crate) client_name: Option<String>,
    pub(crate) client_version: Option<String>,
    pub(crate) rpc_transport: AppServerRpcTransport,
    pub(crate) experimental_api_enabled: Option<bool>,
}

#[derive(Clone, Serialize)]
pub(crate) struct PolyActRuntimeMetadata {
    pub(crate) polyact_rs_version: String,
    pub(crate) runtime_os: String,
    pub(crate) runtime_os_version: String,
    pub(crate) runtime_arch: String,
}

#[derive(Serialize)]
pub(crate) struct ThreadInitializedEventParams {
    pub(crate) thread_id: String,
    pub(crate) session_id: String,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) model: String,
    pub(crate) ephemeral: bool,
    /// Whether the thread's checkout is a validated linked Git worktree, if known.
    pub(crate) is_worktree: Option<bool>,
    pub(crate) thread_source: Option<ThreadSource>,
    pub(crate) initialization_mode: ThreadInitializationMode,
    pub(crate) subagent_source: Option<String>,
    pub(crate) parent_thread_id: Option<String>,
    pub(crate) forked_from_thread_id: Option<String>,
    pub(crate) created_at: u64,
}

#[derive(Serialize)]
pub(crate) struct ThreadInitializedEvent {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: ThreadInitializedEventParams,
}

#[derive(Clone, Copy, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ThreadArchiveAction {
    Archived,
    Unarchived,
}

#[derive(Serialize)]
pub(crate) struct ThreadArchiveEventParams {
    pub(crate) thread_id: String,
    pub(crate) action: ThreadArchiveAction,
    pub(crate) occurred_at_ms: u64,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) app_server_client: Option<PolyActAppServerClientMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) runtime: Option<PolyActRuntimeMetadata>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) thread_source: Option<ThreadSource>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) parent_thread_id: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct ThreadArchiveEvent {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: ThreadArchiveEventParams,
}

#[derive(Serialize)]
pub(crate) struct GuardianReviewEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: GuardianReviewEventPayload,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardianReviewDecision {
    Approved,
    Denied,
    Aborted,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardianReviewTerminalStatus {
    Approved,
    Denied,
    Aborted,
    TimedOut,
    FailedClosed,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardianReviewFailureReason {
    StaleAuthorization,
    Timeout,
    Cancelled,
    PromptBuildError,
    SessionError,
    ParseError,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardianReviewSessionKind {
    TrunkNew,
    TrunkReused,
    EphemeralForked,
}

#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum GuardianApprovalRequestSource {
    /// Approval requested directly by the main PolyAct turn.
    MainTurn,
    /// Approval requested by a delegated subagent and routed through the parent
    /// session for guardian review.
    DelegatedSubagent,
}

/// Path-free permission metadata for a Guardian reviewed action.
#[derive(Clone, Debug, Serialize)]
pub struct GuardianAdditionalPermissions {
    network: Option<GuardianNetworkPermissions>,
}

#[derive(Clone, Debug, Serialize)]
struct GuardianNetworkPermissions {
    enabled: Option<bool>,
}

impl From<&AdditionalPermissionProfile> for GuardianAdditionalPermissions {
    fn from(permissions: &AdditionalPermissionProfile) -> Self {
        Self {
            network: permissions
                .network
                .as_ref()
                .map(|network| GuardianNetworkPermissions {
                    enabled: network.enabled,
                }),
        }
    }
}

#[derive(Clone, Debug, Serialize)]
#[serde(tag = "type", rename_all = "snake_case")]
pub enum GuardianReviewedAction {
    NativeToolCall {},
    Shell {
        sandbox_permissions: SandboxPermissions,
        additional_permissions: Option<GuardianAdditionalPermissions>,
    },
    UnifiedExec {
        sandbox_permissions: SandboxPermissions,
        additional_permissions: Option<GuardianAdditionalPermissions>,
        tty: bool,
    },
    WriteStdin {
        tty: bool,
    },
    Execve {
        source: GuardianCommandSource,
        additional_permissions: Option<GuardianAdditionalPermissions>,
    },
    ApplyPatch {},
    NetworkAccess {
        protocol: NetworkApprovalProtocol,
        port: u16,
    },
    McpToolCall {
        server: String,
        tool_name: String,
        connector_id: Option<String>,
        connector_name: Option<String>,
        tool_title: Option<String>,
    },
    RequestPermissions {},
}

#[derive(Clone, Serialize)]
pub struct GuardianReviewEventParams {
    pub guardian_context_mode: Option<&'static str>,
    pub thread_id: String,
    pub turn_id: String,
    pub root_turn_id: Option<String>,
    pub review_id: String,
    pub target_item_id: Option<String>,
    pub approval_request_source: GuardianApprovalRequestSource,
    pub reviewed_action: GuardianReviewedAction,
    pub reviewed_action_truncated: bool,
    pub decision: GuardianReviewDecision,
    pub terminal_status: GuardianReviewTerminalStatus,
    pub failure_reason: Option<GuardianReviewFailureReason>,
    pub attempt_count: i64,
    pub risk_level: Option<GuardianRiskLevel>,
    pub user_authorization: Option<GuardianUserAuthorization>,
    pub outcome: Option<GuardianAssessmentOutcome>,
    pub guardian_thread_id: Option<String>,
    pub guardian_session_kind: Option<GuardianReviewSessionKind>,
    pub guardian_model: Option<String>,
    pub guardian_reasoning_effort: Option<String>,
    pub guardian_default_review_model_id: Option<String>,
    pub guardian_catalog_contains_auto_review: Option<bool>,
    pub guardian_review_model_overridden: Option<bool>,
    pub guardian_review_model_override: Option<String>,
    pub guardian_model_provider_id: Option<String>,
    pub had_prior_review_context: Option<bool>,
    /// Configured overall review budget in milliseconds; zero means unlimited.
    pub review_timeout_ms: u64,
    pub tool_call_count: Option<u64>,
    pub time_to_first_token_ms: Option<u64>,
    pub completion_latency_ms: Option<u64>,
    pub started_at: u64,
    pub completed_at: Option<u64>,
    pub input_tokens: Option<i64>,
    pub cached_input_tokens: Option<i64>,
    pub cache_write_input_tokens: Option<i64>,
    pub output_tokens: Option<i64>,
    pub reasoning_output_tokens: Option<i64>,
    pub total_tokens: Option<i64>,
}

pub struct GuardianReviewTrackContext {
    thread_id: String,
    turn_id: String,
    root_turn_id: Option<String>,
    review_id: String,
    target_item_id: Option<String>,
    approval_request_source: GuardianApprovalRequestSource,
    reviewed_action: GuardianReviewedAction,
    review_timeout_ms: u64,
    pub started_at_ms: u64,
}

impl GuardianReviewTrackContext {
    #[allow(clippy::too_many_arguments)]
    pub fn new(
        thread_id: String,
        turn_id: String,
        root_turn_id: Option<String>,
        review_id: String,
        target_item_id: Option<String>,
        approval_request_source: GuardianApprovalRequestSource,
        reviewed_action: GuardianReviewedAction,
        review_timeout_ms: u64,
    ) -> Self {
        Self {
            thread_id,
            turn_id,
            root_turn_id,
            review_id,
            target_item_id,
            approval_request_source,
            reviewed_action,
            review_timeout_ms,
            started_at_ms: now_unix_millis(),
        }
    }

    pub(crate) fn event_params(
        &self,
        result: GuardianReviewAnalyticsResult,
        completed_at_ms: u64,
        elapsed: Duration,
    ) -> GuardianReviewEventParams {
        let completion_latency_ms = u64::try_from(elapsed.as_millis()).unwrap_or(u64::MAX);
        GuardianReviewEventParams {
            guardian_context_mode: result.guardian_context_mode,
            thread_id: self.thread_id.clone(),
            turn_id: self.turn_id.clone(),
            root_turn_id: self.root_turn_id.clone(),
            review_id: self.review_id.clone(),
            target_item_id: self.target_item_id.clone(),
            approval_request_source: self.approval_request_source,
            reviewed_action: self.reviewed_action.clone(),
            reviewed_action_truncated: result.reviewed_action_truncated,
            decision: result.decision,
            terminal_status: result.terminal_status,
            failure_reason: result.failure_reason,
            attempt_count: result.attempt_count,
            risk_level: result.risk_level,
            user_authorization: result.user_authorization,
            outcome: result.outcome,
            guardian_thread_id: result.guardian_thread_id,
            guardian_session_kind: result.guardian_session_kind,
            guardian_model: result.guardian_model,
            guardian_reasoning_effort: result.guardian_reasoning_effort,
            guardian_default_review_model_id: result.guardian_default_review_model_id,
            guardian_catalog_contains_auto_review: result.guardian_catalog_contains_auto_review,
            guardian_review_model_overridden: result.guardian_review_model_overridden,
            guardian_review_model_override: result.guardian_review_model_override,
            guardian_model_provider_id: result.guardian_model_provider_id,
            had_prior_review_context: result.had_prior_review_context,
            review_timeout_ms: self.review_timeout_ms,
            // TODO(rhan-oai): plumb nested Guardian review session tool-call counts.
            tool_call_count: None,
            time_to_first_token_ms: result.time_to_first_token_ms,
            completion_latency_ms: Some(completion_latency_ms),
            started_at: self.started_at_ms / 1_000,
            completed_at: Some(completed_at_ms / 1_000),
            input_tokens: result.token_usage.as_ref().map(|usage| usage.input_tokens),
            cached_input_tokens: result
                .token_usage
                .as_ref()
                .map(|usage| usage.cached_input_tokens),
            cache_write_input_tokens: result
                .token_usage
                .as_ref()
                .map(|usage| usage.cache_write_input_tokens),
            output_tokens: result.token_usage.as_ref().map(|usage| usage.output_tokens),
            reasoning_output_tokens: result
                .token_usage
                .as_ref()
                .map(|usage| usage.reasoning_output_tokens),
            total_tokens: result.token_usage.as_ref().map(|usage| usage.total_tokens),
        }
    }
}

#[derive(Debug)]
pub struct GuardianReviewAnalyticsResult {
    pub guardian_context_mode: Option<&'static str>,
    /// Local completion time of the final attempt's accepted assessment, before feedback and cleanup.
    pub verdict_validated_at: Option<std::time::Instant>,
    pub decision: GuardianReviewDecision,
    pub terminal_status: GuardianReviewTerminalStatus,
    pub failure_reason: Option<GuardianReviewFailureReason>,
    pub attempt_count: i64,
    /// An allow was validated against changed parent/root authorization or review context.
    /// Retained across attempts; this does not identify the cause of a later cancellation.
    pub context_changed: bool,
    pub risk_level: Option<GuardianRiskLevel>,
    pub user_authorization: Option<GuardianUserAuthorization>,
    pub outcome: Option<GuardianAssessmentOutcome>,
    pub guardian_thread_id: Option<String>,
    pub guardian_session_kind: Option<GuardianReviewSessionKind>,
    pub guardian_model: Option<String>,
    pub guardian_reasoning_effort: Option<String>,
    pub guardian_default_review_model_id: Option<String>,
    pub guardian_catalog_contains_auto_review: Option<bool>,
    pub guardian_review_model_overridden: Option<bool>,
    pub guardian_review_model_override: Option<String>,
    pub guardian_model_provider_id: Option<String>,
    pub had_prior_review_context: Option<bool>,
    pub reviewed_action_truncated: bool,
    pub token_usage: Option<TokenUsage>,
    pub time_to_first_token_ms: Option<u64>,
}

impl GuardianReviewAnalyticsResult {
    pub fn without_session() -> Self {
        Self {
            guardian_context_mode: None,
            verdict_validated_at: None,
            decision: GuardianReviewDecision::Denied,
            terminal_status: GuardianReviewTerminalStatus::FailedClosed,
            failure_reason: None,
            attempt_count: 1,
            context_changed: false,
            risk_level: None,
            user_authorization: None,
            outcome: None,
            guardian_thread_id: None,
            guardian_session_kind: None,
            guardian_model: None,
            guardian_reasoning_effort: None,
            guardian_default_review_model_id: None,
            guardian_catalog_contains_auto_review: None,
            guardian_review_model_overridden: None,
            guardian_review_model_override: None,
            guardian_model_provider_id: None,
            had_prior_review_context: None,
            reviewed_action_truncated: false,
            token_usage: None,
            time_to_first_token_ms: None,
        }
    }

    pub fn from_session(params: GuardianReviewSessionAnalyticsParams) -> Self {
        Self {
            guardian_thread_id: Some(params.guardian_thread_id),
            guardian_session_kind: Some(params.guardian_session_kind),
            guardian_model: Some(params.guardian_model),
            guardian_reasoning_effort: params.guardian_reasoning_effort,
            guardian_default_review_model_id: Some(params.guardian_default_review_model_id),
            guardian_catalog_contains_auto_review: Some(
                params.guardian_catalog_contains_auto_review,
            ),
            guardian_review_model_overridden: Some(params.guardian_review_model_overridden),
            guardian_review_model_override: params.guardian_review_model_override,
            guardian_model_provider_id: Some(params.guardian_model_provider_id),
            had_prior_review_context: Some(params.had_prior_review_context),
            ..Self::without_session()
        }
    }
}

pub struct GuardianReviewSessionAnalyticsParams {
    pub guardian_thread_id: String,
    pub guardian_session_kind: GuardianReviewSessionKind,
    pub guardian_model: String,
    pub guardian_reasoning_effort: Option<String>,
    pub guardian_default_review_model_id: String,
    pub guardian_catalog_contains_auto_review: bool,
    pub guardian_review_model_overridden: bool,
    pub guardian_review_model_override: Option<String>,
    pub guardian_model_provider_id: String,
    pub had_prior_review_context: bool,
}

#[derive(Serialize)]
pub(crate) struct GuardianReviewEventPayload {
    pub(crate) session_id: String,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    #[serde(flatten)]
    pub(crate) guardian_review: GuardianReviewEventParams,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum FinalApprovalOutcome {
    Unknown,
    NotNeeded,
    ConfigAllowed,
    PolicyForbidden,
    GuardianApproved,
    GuardianDenied,
    GuardianAborted,
    UserApproved,
    UserApprovedForSession,
    UserDenied,
    UserAborted,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ToolItemTerminalStatus {
    Completed,
    Failed,
    Rejected,
    Interrupted,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ToolItemFailureKind {
    ToolError,
    ApprovalDenied,
    ApprovalAborted,
    SandboxDenied,
    PolicyForbidden,
}

/// The immediate initiator of the tool request associated with an analytics event.
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ToolEventType {
    /// The event item ID matches a tool call emitted in a sampled model response.
    ModelToolCall,
    /// The event item ID matches a child call dispatched by an executing tool.
    InnerToolCall,
}

#[derive(Serialize)]
pub(crate) struct PolyActToolItemEventBase {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) turn_trigger: Option<String>,
    pub(crate) thread_id: String,
    pub(crate) session_id: String,
    pub(crate) turn_id: String,
    pub(crate) root_turn_id: Option<String>,
    /// App-server ThreadItem.id. For tool-originated items this generally
    /// corresponds to the originating core call_id.
    pub(crate) item_id: String,
    pub(crate) cell_id: Option<String>,
    pub(crate) parent_call_id: Option<String>,
    pub(crate) originating_response_id: Option<String>,
    pub(crate) subsequent_response_id: Option<String>,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) thread_source: Option<ThreadSource>,
    pub(crate) subagent_source: Option<String>,
    pub(crate) parent_thread_id: Option<String>,
    pub(crate) tool_name: String,
    /// Absent when origin evidence is unavailable or conflicting at emission time.
    pub(crate) tool_event_type: Option<ToolEventType>,
    pub(crate) started_at_ms: u64,
    pub(crate) completed_at_ms: u64,
    // Observed item lifecycle duration. This may undercount end-to-end execution
    // for tools where app-server only sees part of the upstream flow.
    pub(crate) duration_ms: Option<u64>,
    pub(crate) execution_duration_ms: Option<u64>,
    pub(crate) review_count: u64,
    pub(crate) guardian_review_count: u64,
    pub(crate) user_review_count: u64,
    pub(crate) final_approval_outcome: FinalApprovalOutcome,
    pub(crate) terminal_status: ToolItemTerminalStatus,
    pub(crate) failure_kind: Option<ToolItemFailureKind>,
    pub(crate) requested_additional_permissions: bool,
    pub(crate) requested_network_access: bool,
}

#[derive(Serialize)]
pub(crate) struct PolyActCuaToolCallStartedEventParams {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) turn_trigger: Option<String>,
    pub(crate) thread_id: String,
    pub(crate) session_id: String,
    pub(crate) turn_id: String,
    pub(crate) root_turn_id: Option<String>,
    pub(crate) item_id: String,
    pub(crate) cell_id: Option<String>,
    pub(crate) parent_call_id: Option<String>,
    pub(crate) originating_response_id: Option<String>,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) thread_source: Option<ThreadSource>,
    pub(crate) subagent_source: Option<String>,
    pub(crate) parent_thread_id: Option<String>,
    pub(crate) tool_event_type: Option<ToolEventType>,
    pub(crate) started_at_ms: u64,
    pub(crate) mcp_server_name: String,
    pub(crate) mcp_tool_name: String,
    pub(crate) plugin_id: Option<String>,
    pub(crate) connector_id: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActCuaToolCallStartedEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActCuaToolCallStartedEventParams,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReviewSubjectKind {
    CommandExecution,
    WriteStdin,
    FileChange,
    McpToolCall,
    Permissions,
    NetworkAccess,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum Reviewer {
    Guardian,
    User,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReviewTrigger {
    Initial,
    SandboxDenial,
    NetworkPolicyDenial,
    ExecveIntercept,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReviewStatus {
    Approved,
    Denied,
    Aborted,
    TimedOut,
}

#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ReviewResolution {
    None,
    SessionApproval,
    ExecPolicyAmendment,
    NetworkPolicyAmendment,
}

#[derive(Serialize)]
pub(crate) struct PolyActReviewEventParams {
    pub(crate) thread_id: String,
    pub(crate) turn_id: String,
    pub(crate) item_id: Option<String>,
    pub(crate) review_id: String,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) thread_source: Option<ThreadSource>,
    pub(crate) subagent_source: Option<String>,
    pub(crate) parent_thread_id: Option<String>,
    pub(crate) subject_kind: ReviewSubjectKind,
    pub(crate) subject_name: String,
    pub(crate) reviewer: Reviewer,
    pub(crate) trigger: ReviewTrigger,
    pub(crate) status: ReviewStatus,
    pub(crate) resolution: ReviewResolution,
    pub(crate) started_at_ms: u64,
    pub(crate) completed_at_ms: u64,
    pub(crate) duration_ms: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct PolyActReviewEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActReviewEventParams,
}
#[allow(dead_code)]
#[derive(Clone, Copy, Debug, Serialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum WebSearchActionKind {
    Search,
    OpenPage,
    FindInPage,
    Other,
}

#[derive(Serialize)]
pub(crate) struct PolyActCommandExecutionEventParams {
    pub(crate) sandbox_backend: Option<String>,
    pub(crate) model_slug: Option<String>,
    pub(crate) reasoning_effort: Option<String>,
    #[serde(flatten)]
    pub(crate) base: PolyActToolItemEventBase,
    pub(crate) plugin_id: Option<String>,
    pub(crate) script_path: Option<String>,
    pub(crate) command_execution_source: CommandExecutionSource,
    pub(crate) exit_code: Option<i32>,
    pub(crate) command_total_action_count: u64,
    pub(crate) command_read_action_count: u64,
    pub(crate) command_list_files_action_count: u64,
    pub(crate) command_search_action_count: u64,
    pub(crate) command_unknown_action_count: u64,
}

#[derive(Serialize)]
pub(crate) struct PolyActCommandExecutionEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActCommandExecutionEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginMeasurementEventParams {
    pub(crate) thread_id: String,
    pub(crate) turn_id: String,
    pub(crate) item_id: String,
    pub(crate) originator: String,
    pub(crate) model_slug: Option<String>,
    pub(crate) reasoning_effort: Option<String>,
    pub(crate) plugin_id: String,
    pub(crate) execution_id: String,
    pub(crate) operation: String,
    pub(crate) measurement_name: String,
    pub(crate) number_value: f64,
    pub(crate) dimensions: Option<BTreeMap<String, String>>,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginMeasurementEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActPluginMeasurementEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActFileChangeEventParams {
    #[serde(flatten)]
    pub(crate) base: PolyActToolItemEventBase,
    pub(crate) file_change_count: u64,
    pub(crate) file_add_count: u64,
    pub(crate) file_update_count: u64,
    pub(crate) file_delete_count: u64,
    pub(crate) file_move_count: u64,
}

#[derive(Serialize)]
pub(crate) struct PolyActFileChangeEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActFileChangeEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActMcpToolCallEventParams {
    #[serde(flatten)]
    pub(crate) base: PolyActToolItemEventBase,
    pub(crate) mcp_server_name: String,
    pub(crate) mcp_tool_name: String,
    pub(crate) mcp_error_present: bool,
    pub(crate) plugin_id: Option<String>,
    pub(crate) connector_id: Option<String>,
    pub(crate) voice_session_id: Option<String>,
    pub(crate) elicitation_type: Option<ElicitationType>,
}

#[derive(Serialize)]
pub(crate) struct PolyActMcpToolCallEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActMcpToolCallEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActDynamicToolCallEventParams {
    #[serde(flatten)]
    pub(crate) base: PolyActToolItemEventBase,
    pub(crate) dynamic_tool_name: String,
    pub(crate) success: Option<bool>,
    pub(crate) output_content_item_count: Option<u64>,
    pub(crate) output_text_item_count: Option<u64>,
    pub(crate) output_image_item_count: Option<u64>,
    pub(crate) output_audio_item_count: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct PolyActDynamicToolCallEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActDynamicToolCallEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActControlToolCallEventParams {
    #[serde(flatten)]
    pub(crate) base: PolyActToolItemEventBase,
    pub(crate) success: bool,
}

#[derive(Serialize)]
pub(crate) struct PolyActControlToolCallEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActControlToolCallEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActCollabAgentToolCallEventParams {
    #[serde(flatten)]
    pub(crate) base: PolyActToolItemEventBase,
    pub(crate) sender_thread_id: String,
    pub(crate) receiver_thread_count: u64,
    pub(crate) receiver_thread_ids: Option<Vec<String>>,
    pub(crate) requested_model: Option<String>,
    pub(crate) requested_reasoning_effort: Option<String>,
    pub(crate) agent_state_count: Option<u64>,
    pub(crate) completed_agent_count: Option<u64>,
    pub(crate) failed_agent_count: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct PolyActCollabAgentToolCallEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActCollabAgentToolCallEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActWebSearchEventParams {
    #[serde(flatten)]
    pub(crate) base: PolyActToolItemEventBase,
    pub(crate) web_search_action: Option<WebSearchActionKind>,
    pub(crate) query_present: bool,
    pub(crate) query_count: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct PolyActWebSearchEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActWebSearchEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActImageGenerationEventParams {
    #[serde(flatten)]
    pub(crate) base: PolyActToolItemEventBase,
    pub(crate) revised_prompt_present: bool,
    pub(crate) saved_path_present: bool,
    pub(crate) transparent_background: Option<bool>,
    pub(crate) imagegen_request_id: Option<String>,
    pub(crate) generation_id: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActImageGenerationEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActImageGenerationEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActAppMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) turn_trigger: Option<String>,
    pub(crate) connector_id: Option<String>,
    pub(crate) thread_id: Option<String>,
    pub(crate) turn_id: Option<String>,
    pub(crate) app_name: Option<String>,
    pub(crate) product_client_id: Option<String>,
    pub(crate) invoke_type: Option<InvocationType>,
    pub(crate) model_slug: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActAppMentionedEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActAppMetadata,
}

#[derive(Serialize)]
pub(crate) struct PolyActAppUsedMetadata {
    #[serde(flatten)]
    pub(crate) app: PolyActAppMetadata,
    pub(crate) voice_session_id: Option<String>,
    pub(crate) elicitation_type: Option<ElicitationType>,
}

#[derive(Serialize)]
pub(crate) struct PolyActAppUsedEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActAppUsedMetadata,
}

#[derive(Serialize)]
pub(crate) struct PolyActHookRunMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) turn_trigger: Option<String>,
    pub(crate) thread_id: Option<String>,
    pub(crate) turn_id: Option<String>,
    pub(crate) product_client_id: Option<String>,
    pub(crate) model_slug: Option<String>,
    pub(crate) hook_name: Option<String>,
    pub(crate) hook_source: Option<&'static str>,
    pub(crate) handler_type: Option<HookHandlerType>,
    pub(crate) execution_mode: Option<HookExecutionMode>,
    pub(crate) status: Option<HookRunStatus>,
}

#[derive(Serialize)]
pub(crate) struct PolyActHookRunEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActHookRunMetadata,
}

#[derive(Serialize)]
pub(crate) struct PolyActCompactionEventParams {
    pub(crate) thread_id: String,
    pub(crate) session_id: String,
    pub(crate) turn_id: String,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) thread_source: Option<ThreadSource>,
    pub(crate) subagent_source: Option<String>,
    pub(crate) parent_thread_id: Option<String>,
    pub(crate) trigger: CompactionTrigger,
    pub(crate) reason: CompactionReason,
    pub(crate) implementation: CompactionImplementation,
    pub(crate) phase: CompactionPhase,
    pub(crate) strategy: CompactionStrategy,
    pub(crate) status: CompactionStatus,
    pub(crate) voice_session_id: Option<String>,
    pub(crate) polyact_error_kind: Option<PolyActErrKind>,
    pub(crate) polyact_error_http_status_code: Option<u16>,
    pub(crate) usage_limit_window_minutes: Option<u16>,
    pub(crate) active_context_tokens_before: i64,
    pub(crate) active_context_tokens_after: i64,
    pub(crate) retained_image_count: Option<usize>,
    pub(crate) compaction_summary_tokens: Option<i64>,
    pub(crate) cached_input_tokens: Option<i64>,
    pub(crate) cache_write_input_tokens: Option<i64>,
    pub(crate) started_at: u64,
    pub(crate) completed_at: u64,
    pub(crate) duration_ms: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct PolyActCompactionEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActCompactionEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActGoalEventParams {
    pub(crate) thread_id: String,
    pub(crate) session_id: String,
    pub(crate) turn_id: Option<String>,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) thread_source: Option<ThreadSource>,
    pub(crate) subagent_source: Option<String>,
    pub(crate) parent_thread_id: Option<String>,
    pub(crate) goal_id: String,
    pub(crate) event_kind: GoalEventKind,
    pub(crate) goal_status: polyact_state::ThreadGoalStatus,
    pub(crate) has_token_budget: bool,
    pub(crate) cumulative_tokens_accounted: Option<i64>,
    pub(crate) cumulative_time_accounted_seconds: Option<i64>,
}

#[derive(Serialize)]
pub(crate) struct PolyActGoalEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActGoalEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActTurnEventParams {
    #[serde(flatten)]
    pub(crate) critical_path: crate::turn_critical_path::CriticalPathEventParams,
    pub(crate) thread_id: String,
    pub(crate) session_id: String,
    pub(crate) turn_id: String,
    /// First received active plugin inventory. Null is unknown; [] is observed empty.
    pub(crate) active_plugin_ids_at_turn_start: Option<Vec<String>>,
    pub(crate) voice_session_id: Option<String>,
    pub(crate) root_turn_id: Option<String>,
    pub(crate) turn_trigger: Option<String>,
    pub(crate) polyact_turn_source: Option<String>,
    // TODO(rhan-oai): Populate once queued/default submission type is plumbed from
    // the turn/start callsites instead of always being reported as None.
    pub(crate) submission_type: Option<TurnSubmissionType>,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) ephemeral: bool,
    pub(crate) thread_source: Option<ThreadSource>,
    pub(crate) initialization_mode: ThreadInitializationMode,
    pub(crate) subagent_source: Option<String>,
    pub(crate) parent_thread_id: Option<String>,
    pub(crate) model: Option<String>,
    pub(crate) model_provider: String,
    pub(crate) sandbox_policy: Option<&'static str>,
    pub(crate) reasoning_effort: Option<String>,
    pub(crate) reasoning_summary: Option<String>,
    pub(crate) service_tier: String,
    pub(crate) approval_policy: String,
    pub(crate) approvals_reviewer: String,
    pub(crate) guardian_v2_enabled: bool,
    pub(crate) multi_agent_version: polyact_protocol::protocol::MultiAgentVersion,
    pub(crate) sandbox_network_access: bool,
    pub(crate) collaboration_mode: Option<&'static str>,
    pub(crate) personality: Option<String>,
    pub(crate) workspace_kind: Option<String>,
    pub(crate) num_input_images: usize,
    pub(crate) image_preparations: Vec<ImagePreparationMetadata>,
    pub(crate) is_first_turn: bool,
    pub(crate) status: Option<TurnStatus>,
    /// Client wall-clock time for the first non-startup turn/interrupt request
    /// that later received a successful response.
    pub(crate) explicit_client_interrupt_requested_at_ms: Option<u64>,
    pub(crate) turn_error: Option<PolyActErrorInfo>,
    pub(crate) polyact_error_kind: Option<PolyActErrKind>,
    pub(crate) polyact_error_subreason: Option<PolyActErrorSubreason>,
    pub(crate) polyact_error_http_status_code: Option<u16>,
    /// The server-selected window responsible for a usage limit, when known.
    pub(crate) usage_limit_window_minutes: Option<u16>,
    pub(crate) steer_count: Option<usize>,
    /// True when any accepted input used dictation. False requires known attribution for every input.
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) used_dictation: Option<bool>,
    pub(crate) total_tool_call_count: Option<usize>,
    pub(crate) shell_command_count: Option<usize>,
    pub(crate) file_change_count: Option<usize>,
    pub(crate) mcp_tool_call_count: Option<usize>,
    pub(crate) dynamic_tool_call_count: Option<usize>,
    pub(crate) subagent_tool_call_count: Option<usize>,
    pub(crate) web_search_count: Option<usize>,
    pub(crate) image_generation_count: Option<usize>,
    pub(crate) input_tokens: Option<i64>,
    pub(crate) cached_input_tokens: Option<i64>,
    pub(crate) cache_write_input_tokens: Option<i64>,
    pub(crate) output_tokens: Option<i64>,
    pub(crate) reasoning_output_tokens: Option<i64>,
    pub(crate) total_tokens: Option<i64>,
    pub(crate) before_first_sampling_ms: u64,
    pub(crate) sampling_ms: u64,
    pub(crate) compaction_ms: u64,
    pub(crate) between_sampling_overhead_ms: u64,
    pub(crate) tool_blocking_ms: u64,
    pub(crate) after_last_sampling_ms: u64,
    pub(crate) sampling_request_count: u32,
    pub(crate) sampling_retry_count: u32,
    pub(crate) tools_change_count: u32,
    pub(crate) duration_ms: Option<u64>,
    pub(crate) started_at: Option<u64>,
    pub(crate) completed_at: Option<u64>,
}

#[derive(Serialize)]
pub(crate) struct PolyActTurnEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActTurnEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActTurnSteerEventParams {
    pub(crate) thread_id: String,
    pub(crate) session_id: String,
    pub(crate) expected_turn_id: Option<String>,
    pub(crate) accepted_turn_id: Option<String>,
    pub(crate) app_server_client: PolyActAppServerClientMetadata,
    pub(crate) runtime: PolyActRuntimeMetadata,
    pub(crate) thread_source: Option<ThreadSource>,
    pub(crate) subagent_source: Option<String>,
    pub(crate) parent_thread_id: Option<String>,
    pub(crate) num_input_images: usize,
    pub(crate) result: TurnSteerResult,
    pub(crate) rejection_reason: Option<TurnSteerRejectionReason>,
    pub(crate) created_at: u64,
}

#[derive(Serialize)]
pub(crate) struct PolyActTurnSteerEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActTurnSteerEventParams,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginMetadata {
    #[serde(flatten)]
    pub(crate) install_telemetry: PluginInstallTelemetry,
    pub(crate) plugin_id: Option<String>,
    pub(crate) remote_plugin_id: Option<String>,
    pub(crate) plugin_name: Option<String>,
    pub(crate) marketplace_name: Option<String>,
    pub(crate) has_skills: Option<bool>,
    pub(crate) mcp_server_count: Option<usize>,
    pub(crate) connector_ids: Option<Vec<String>>,
    pub(crate) product_client_id: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginUsedMetadata {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub(crate) turn_trigger: Option<String>,
    #[serde(flatten)]
    pub(crate) plugin: PolyActPluginMetadata,
    pub(crate) mcp_server_names: Option<Vec<String>>,
    pub(crate) thread_id: Option<String>,
    pub(crate) turn_id: Option<String>,
    pub(crate) model_slug: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginInstallRequestedPluginMetadata {
    pub(crate) plugin_id: String,
    pub(crate) remote_plugin_id: Option<String>,
    pub(crate) plugin_name: String,
    pub(crate) connector_ids: Vec<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginInstallRequestedMetadata {
    pub(crate) suggestion_id: String,
    pub(crate) plugins: Vec<PolyActPluginInstallRequestedPluginMetadata>,
    pub(crate) source: crate::facts::PluginInstallRequestSource,
    pub(crate) thread_id: String,
    pub(crate) turn_id: String,
    pub(crate) model_slug: String,
    pub(crate) product_client_id: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginInstallRequestedEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActPluginInstallRequestedMetadata,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActPluginMetadata,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginInstallFailedMetadata {
    #[serde(flatten)]
    pub(crate) plugin: PolyActPluginMetadata,
    pub(crate) source: crate::facts::PluginInstallSource,
    pub(crate) error_type: String,
    pub(crate) sub_error_type: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginInstallFailedEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActPluginInstallFailedMetadata,
}

#[derive(Serialize)]
pub(crate) struct PolyActOnboardingExternalAgentImportCompleteMetadata {
    pub(crate) import_id: String,
    pub(crate) source: String,
    pub(crate) provider_id: String,
    #[serde(rename = "type")]
    pub(crate) item_type: String,
    pub(crate) success_count: usize,
    pub(crate) failed_count: usize,
    pub(crate) product_client_id: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActOnboardingExternalAgentImportCompleteEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActOnboardingExternalAgentImportCompleteMetadata,
}

#[derive(Serialize)]
pub(crate) struct PolyActOnboardingExternalAgentImportFailureMetadata {
    pub(crate) import_id: String,
    pub(crate) source: String,
    pub(crate) provider_id: String,
    #[serde(rename = "type")]
    pub(crate) item_type: String,
    pub(crate) failure_stage: String,
    pub(crate) error_type: String,
    pub(crate) sub_error_type: Option<String>,
    pub(crate) product_client_id: Option<String>,
}

#[derive(Serialize)]
pub(crate) struct PolyActOnboardingExternalAgentImportFailureEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActOnboardingExternalAgentImportFailureMetadata,
}

#[derive(Serialize)]
pub(crate) struct PolyActPluginUsedEventRequest {
    pub(crate) event_type: &'static str,
    pub(crate) event_params: PolyActPluginUsedMetadata,
}

pub(crate) fn plugin_state_event_type(state: &PluginState) -> &'static str {
    match state {
        PluginState::Installed => "polyact_plugin_installed",
        PluginState::Uninstalled => "polyact_plugin_uninstalled",
        PluginState::Enabled => "polyact_plugin_enabled",
        PluginState::Disabled => "polyact_plugin_disabled",
    }
}

pub(crate) fn polyact_app_metadata(
    tracking: &TrackEventsContext,
    app: AppInvocation,
) -> PolyActAppMetadata {
    let turn = tracking.turn_metadata.as_deref();
    PolyActAppMetadata {
        turn_trigger: turn.and_then(TurnAnalyticsMetadata::turn_trigger),
        connector_id: app.connector_id,
        thread_id: Some(tracking.thread_id.clone()),
        turn_id: Some(tracking.turn_id.clone()),
        app_name: app.app_name,
        product_client_id: Some(tracking.product_client_id.clone()),
        invoke_type: app.invocation_type,
        model_slug: Some(tracking.model_slug.clone()),
    }
}

impl From<PluginEventMetadata> for PolyActPluginMetadata {
    fn from(metadata: PluginEventMetadata) -> Self {
        Self {
            install_telemetry: metadata.install_telemetry,
            ..polyact_plugin_metadata(metadata.plugin)
        }
    }
}

pub(crate) fn polyact_plugin_metadata(plugin: PluginTelemetryMetadata) -> PolyActPluginMetadata {
    polyact_plugin_metadata_with_product_client_id(plugin, originator().value)
}

fn polyact_plugin_metadata_with_product_client_id(
    plugin: PluginTelemetryMetadata,
    product_client_id: String,
) -> PolyActPluginMetadata {
    let PluginTelemetryMetadata {
        plugin_id,
        remote_plugin_id,
        capability_summary,
    } = plugin;
    PolyActPluginMetadata {
        install_telemetry: PluginInstallTelemetry::default(),
        plugin_id: plugin_id.as_ref().map(PluginId::as_key),
        remote_plugin_id,
        plugin_name: plugin_id
            .as_ref()
            .map(|plugin_id| plugin_id.plugin_name.clone()),
        marketplace_name: plugin_id.map(|plugin_id| plugin_id.marketplace_name),
        has_skills: capability_summary
            .as_ref()
            .map(|summary| summary.has_skills),
        mcp_server_count: capability_summary
            .as_ref()
            .map(|summary| summary.mcp_server_names.len()),
        connector_ids: capability_summary.map(|summary| {
            summary
                .app_connector_ids
                .into_iter()
                .map(|connector_id| connector_id.0)
                .collect()
        }),
        product_client_id: Some(product_client_id),
    }
}

pub(crate) fn polyact_plugin_install_requested_metadata(
    tracking: &TrackEventsContext,
    request: PluginInstallRequested,
) -> PolyActPluginInstallRequestedMetadata {
    PolyActPluginInstallRequestedMetadata {
        suggestion_id: request.suggestion_id,
        plugins: request
            .plugins
            .into_iter()
            .map(|plugin| PolyActPluginInstallRequestedPluginMetadata {
                plugin_id: plugin.plugin_id,
                remote_plugin_id: plugin.remote_plugin_id,
                plugin_name: plugin.plugin_name,
                connector_ids: plugin.connector_ids,
            })
            .collect(),
        source: request.source,
        thread_id: tracking.thread_id.clone(),
        turn_id: tracking.turn_id.clone(),
        model_slug: tracking.model_slug.clone(),
        product_client_id: Some(originator().value),
    }
}

pub(crate) fn polyact_compaction_event_params(
    input: PolyActCompactionEvent,
    session_id: String,
    app_server_client: PolyActAppServerClientMetadata,
    runtime: PolyActRuntimeMetadata,
    thread_source: Option<ThreadSource>,
    subagent_source: Option<String>,
    parent_thread_id: Option<String>,
) -> PolyActCompactionEventParams {
    PolyActCompactionEventParams {
        thread_id: input.thread_id,
        session_id,
        turn_id: input.turn_id,
        app_server_client,
        runtime,
        thread_source,
        subagent_source,
        parent_thread_id,
        trigger: input.trigger,
        reason: input.reason,
        implementation: input.implementation,
        phase: input.phase,
        strategy: input.strategy,
        status: input.status,
        voice_session_id: None,
        polyact_error_kind: input.polyact_error_kind,
        polyact_error_http_status_code: input.polyact_error_http_status_code,
        usage_limit_window_minutes: input.usage_limit_window_minutes,
        active_context_tokens_before: input.active_context_tokens_before,
        active_context_tokens_after: input.active_context_tokens_after,
        retained_image_count: input.retained_image_count,
        compaction_summary_tokens: input.compaction_summary_tokens,
        cached_input_tokens: input.cached_input_tokens,
        cache_write_input_tokens: input.cache_write_input_tokens,
        started_at: input.started_at,
        completed_at: input.completed_at,
        duration_ms: input.duration_ms,
    }
}

pub(crate) fn polyact_goal_event_params(
    input: PolyActGoalEvent,
    session_id: String,
    app_server_client: PolyActAppServerClientMetadata,
    runtime: PolyActRuntimeMetadata,
    thread_source: Option<ThreadSource>,
    subagent_source: Option<String>,
    parent_thread_id: Option<String>,
) -> PolyActGoalEventParams {
    PolyActGoalEventParams {
        thread_id: input.thread_id,
        session_id,
        turn_id: input.turn_id,
        app_server_client,
        runtime,
        thread_source,
        subagent_source,
        parent_thread_id,
        goal_id: input.goal_id,
        event_kind: input.event_kind,
        goal_status: input.goal_status,
        has_token_budget: input.has_token_budget,
        cumulative_tokens_accounted: input.cumulative_tokens_accounted,
        cumulative_time_accounted_seconds: input.cumulative_time_accounted_seconds,
    }
}

pub(crate) fn polyact_plugin_used_metadata(
    tracking: &TrackEventsContext,
    plugin: PluginTelemetryMetadata,
) -> PolyActPluginUsedMetadata {
    let mcp_server_names = plugin
        .capability_summary
        .as_ref()
        .map(|summary| summary.mcp_server_names.clone());
    let turn = tracking.turn_metadata.as_deref();
    PolyActPluginUsedMetadata {
        turn_trigger: turn.and_then(TurnAnalyticsMetadata::turn_trigger),
        plugin: polyact_plugin_metadata_with_product_client_id(
            plugin,
            tracking.product_client_id.clone(),
        ),
        mcp_server_names,
        thread_id: Some(tracking.thread_id.clone()),
        turn_id: Some(tracking.turn_id.clone()),
        model_slug: Some(tracking.model_slug.clone()),
    }
}

pub(crate) fn polyact_hook_run_metadata(
    tracking: &TrackEventsContext,
    hook: HookRunFact,
) -> PolyActHookRunMetadata {
    let turn = tracking.turn_metadata.as_deref();
    PolyActHookRunMetadata {
        turn_trigger: turn.and_then(TurnAnalyticsMetadata::turn_trigger),
        thread_id: Some(tracking.thread_id.clone()),
        turn_id: Some(tracking.turn_id.clone()),
        product_client_id: Some(tracking.product_client_id.clone()),
        model_slug: Some(tracking.model_slug.clone()),
        hook_name: Some(analytics_hook_event_name(hook.event_name).to_owned()),
        hook_source: Some(analytics_hook_source(hook.hook_source)),
        handler_type: Some(hook.handler_type),
        execution_mode: Some(hook.execution_mode),
        status: Some(analytics_hook_status(hook.status)),
    }
}

fn analytics_hook_event_name(event_name: HookEventName) -> &'static str {
    match event_name {
        HookEventName::PreToolUse => "PreToolUse",
        HookEventName::PermissionRequest => "PermissionRequest",
        HookEventName::PostToolUse => "PostToolUse",
        HookEventName::PreCompact => "PreCompact",
        HookEventName::PostCompact => "PostCompact",
        HookEventName::PreModelRequest => "PreModelRequest",
        HookEventName::PostModelRequest => "PostModelRequest",
        HookEventName::SessionStart => "SessionStart",
        HookEventName::SessionEnd => "SessionEnd",
        HookEventName::UserPromptSubmit => "UserPromptSubmit",
        HookEventName::SubagentStart => "SubagentStart",
        HookEventName::SubagentStop => "SubagentStop",
        HookEventName::Stop => "Stop",
        HookEventName::Interrupt => "Interrupt",
    }
}

fn analytics_hook_source(source: HookSource) -> &'static str {
    match source {
        HookSource::System => "system",
        HookSource::User => "user",
        HookSource::Project => "project",
        HookSource::Mdm => "mdm",
        HookSource::SessionFlags => "session_flags",
        HookSource::Plugin => "plugin",
        HookSource::CloudRequirements => "cloud_requirements",
        HookSource::CloudManagedConfig => "cloud_managed_config",
        HookSource::LegacyManagedConfigFile => "legacy_managed_config_file",
        HookSource::LegacyManagedConfigMdm => "legacy_managed_config_mdm",
        HookSource::Unknown => "unknown",
    }
}

pub(crate) fn current_runtime_metadata() -> PolyActRuntimeMetadata {
    // Runtime metadata is stable; avoid launching OS discovery subprocesses per event.
    static OS_INFO: LazyLock<os_info::Info> = LazyLock::new(os_info::get);
    let os_info = &*OS_INFO;
    PolyActRuntimeMetadata {
        polyact_rs_version: env!("CARGO_PKG_VERSION").to_string(),
        runtime_os: std::env::consts::OS.to_string(),
        runtime_os_version: os_info.version().to_string(),
        runtime_arch: std::env::consts::ARCH.to_string(),
    }
}

pub(crate) fn subagent_thread_started_event_request(
    input: SubAgentThreadStartedInput,
) -> ThreadInitializedEvent {
    let event_params = ThreadInitializedEventParams {
        thread_id: input.thread_id,
        session_id: input.session_id,
        app_server_client: PolyActAppServerClientMetadata {
            product_client_id: input.product_client_id,
            client_name: input.client_name,
            client_version: input.client_version,
            rpc_transport: AppServerRpcTransport::InProcess,
            experimental_api_enabled: None,
        },
        runtime: current_runtime_metadata(),
        model: input.model,
        ephemeral: input.ephemeral,
        is_worktree: None,
        thread_source: input.thread_source,
        initialization_mode: input.initialization_mode,
        subagent_source: Some(subagent_source_name(&input.subagent_source)),
        parent_thread_id: input.parent_thread_id,
        forked_from_thread_id: input.forked_from_thread_id,
        created_at: input.created_at,
    };
    ThreadInitializedEvent {
        event_type: "polyact_thread_initialized",
        event_params,
    }
}

pub(crate) fn subagent_source_name(subagent_source: &SubAgentSource) -> String {
    subagent_source.kind().to_string()
}

fn analytics_hook_status(status: HookRunStatus) -> HookRunStatus {
    match status {
        // Running is unexpected here and normalized defensively.
        HookRunStatus::Running => HookRunStatus::Failed,
        other => other,
    }
}
