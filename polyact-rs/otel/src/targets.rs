// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
pub(crate) const OTEL_TARGET_PREFIX: &str = "polyact_otel";
pub(crate) const OTEL_LOG_ONLY_TARGET: &str = "polyact_otel.log_only";
pub(crate) const OTEL_TRACE_SAFE_TARGET: &str = "polyact_otel.trace_safe";

pub(crate) fn is_log_export_target(target: &str) -> bool {
    target.starts_with(OTEL_TARGET_PREFIX) && !is_trace_safe_target(target)
}

pub(crate) fn is_trace_safe_target(target: &str) -> bool {
    target.starts_with(OTEL_TRACE_SAFE_TARGET)
}
