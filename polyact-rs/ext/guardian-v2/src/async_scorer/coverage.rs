// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Selects tool calls for classification using the resolved model policy.

use polyact_extension_api::ToolPayload;
use polyact_protocol::ToolName;
use polyact_protocol::config_types::ApprovalsReviewer;
use polyact_protocol::openai_models::GuardianModelPolicy;
use polyact_protocol::openai_models::GuardianReviewMode::Adaptive;
use polyact_protocol::openai_models::GuardianScope;

/// Full Access can require inspecting selected environments; evaluate it only for Auto Review.
pub(super) fn background_scoring_allowed(
    reviewer: ApprovalsReviewer,
    full_access: impl FnOnce() -> bool,
) -> bool {
    reviewer == ApprovalsReviewer::AutoReview && !full_access()
}

pub(super) fn scores_tool(
    policy: &GuardianModelPolicy,
    tool: &ToolName,
    payload: &ToolPayload,
    scope: Option<GuardianScope>,
) -> bool {
    if scope.map_or(policy.other_tools, |scope| policy.review_mode(scope)) != Adaptive {
        return false;
    }
    if policy.sandboxed_exec_commands.unwrap_or(/*default*/ true)
        || !tool.is_default_namespace()
        || tool.name != "exec_command"
    {
        return true;
    }
    matches!(payload, ToolPayload::Function { arguments }
    if serde_json::from_str::<serde_json::Value>(arguments).ok().is_some_and(|arguments| {
        arguments.get("sandbox_permissions").and_then(serde_json::Value::as_str)
            == Some("require_escalated")
    }))
}
