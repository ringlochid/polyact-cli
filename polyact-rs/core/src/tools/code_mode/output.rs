// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Code-mode response headers use the host measurement and completed handler timing.
//! Content is already truncated; only the bounded header changes at completion.

use std::time::Duration;

use polyact_protocol::models::FunctionCallOutputContentItem;
use polyact_protocol::models::ResponseInputItem;
use polyact_protocol::models::ToolDiagnostics;

use crate::tools::context::FunctionToolOutput;
use crate::tools::context::ToolOutput;
use crate::tools::context::ToolPayload;
use crate::unified_exec::output::ShellStderr;

pub(super) struct CodeModeToolOutput {
    output: FunctionToolOutput,
    diagnostics: ToolDiagnostics,
    status: String,
    host_duration: Option<Duration>,
    stderr: Option<(ShellStderr, Option<i64>)>,
}

/// Per-cell measurements from native exec, before the script has a chance
/// to discard an exit code by printing only the output text.
#[derive(Default, Clone)]
pub(super) struct CommandOutcomes(std::sync::Arc<std::sync::Mutex<CommandSummary>>);

#[derive(Default)]
struct CommandSummary {
    mcp_calls: usize,
    mcp_errors: usize,
    mcp_unspecified: usize,
    tool_errors: usize,
    clipped: usize,
    failed: usize,
    code: Option<i64>,
    pending: std::collections::HashSet<i64>,
    stderr_bytes: usize,
    stderr_by_session: std::collections::HashMap<i64, usize>,
    stderr_exit: Option<i64>,
    // A yielded cell shares its CommandSummary with subsequent waits. The
    // visible header stays cumulative, but each child is counted only once.
    reported: ToolDiagnostics,
    reported_clipped: usize,
    reported_stderr_bytes: usize,
}

impl CommandOutcomes {
    // Count structured child results before JS projects or discards them.
    // Never parse tool text to infer success, or copy arguments into the header.
    pub(super) fn mcp(&self, value: &serde_json::Value, failed: bool) {
        let mut summary = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        summary.mcp_calls += 1;
        match value.get("isError").and_then(serde_json::Value::as_bool) {
            _ if failed => summary.mcp_errors += 1,
            Some(true) => summary.mcp_errors += 1,
            None => summary.mcp_unspecified += 1,
            Some(false) => {}
        }
    }

    pub(super) fn tool_error(&self) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .tool_errors += 1;
    }

    pub(super) fn record(
        &self,
        value: &serde_json::Value,
        polled: Option<i64>,
        track_status: bool,
    ) {
        // The interceptor committed a patch without starting a shell. This
        // field belongs to the native tool result, never to the output string.
        if value
            .get("applied_patch")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            return;
        }
        let mut summary = self
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let exit = value.get("exit_code").and_then(serde_json::Value::as_i64);
        let session = value.get("session_id").and_then(serde_json::Value::as_i64);
        if let Some(bytes) = value
            .get("stderr_bytes")
            .and_then(serde_json::Value::as_u64)
            .and_then(|n| usize::try_from(n).ok())
            .filter(|n| *n > 0)
        {
            // write_stdin returns a cumulative count, even if the last poll
            // has no text. Never add a previous poll's diagnostics twice.
            let delta = if let Some(id) = polled.or(session) {
                let previous = summary.stderr_by_session.entry(id).or_default();
                let delta = bytes.saturating_sub(*previous);
                *previous = (*previous).max(bytes);
                delta
            } else {
                bytes
            };
            summary.stderr_bytes = summary.stderr_bytes.saturating_add(delta);
            summary.stderr_exit = exit;
        }
        // Only process roles aggregate nested failures into their own status.
        // Ordinary sessions also see the stderr fact, with no change to status.
        if !track_status {
            return;
        }
        if value
            .get("output_truncated")
            .and_then(serde_json::Value::as_bool)
            == Some(true)
        {
            summary.clipped += 1;
        }
        if let Some(code) = exit {
            if let Some(id) = polled {
                summary.pending.remove(&id);
            }
            if code != 0 {
                summary.failed += 1;
                summary.code.get_or_insert(code);
            }
        } else if let Some(id) = session {
            summary.pending.insert(id);
        } else {
            summary.failed += 1;
        }
    }

    pub(super) fn error(&self) {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
            .failed += 1;
    }
}

impl CodeModeToolOutput {
    pub(super) fn with_commands(mut self, commands: Option<CommandOutcomes>) -> Self {
        let Some(commands) = commands else {
            return self;
        };
        let mut summary = commands
            .0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        let totals = ToolDiagnostics {
            mcp: summary.mcp_calls,
            errors: summary.mcp_errors.saturating_add(summary.tool_errors),
            unspecified: summary.mcp_unspecified,
            ..Default::default()
        };
        self.diagnostics = ToolDiagnostics {
            mcp: totals.mcp - summary.reported.mcp,
            errors: totals.errors - summary.reported.errors,
            unspecified: totals.unspecified - summary.reported.unspecified,
            truncated: self.diagnostics.truncated || summary.clipped > summary.reported_clipped,
            stderr: summary.stderr_bytes > summary.reported_stderr_bytes,
        };
        summary.reported = totals;
        summary.reported_clipped = summary.clipped;
        summary.reported_stderr_bytes = summary.stderr_bytes;
        if summary.stderr_bytes > 0 {
            self.stderr = Some((
                ShellStderr {
                    bytes: summary.stderr_bytes,
                },
                summary.stderr_exit,
            ));
        }
        if summary.failed > 0 {
            let code = summary
                .code
                .map(|code| format!(" (exit {code})"))
                .unwrap_or_default();
            let noun = if summary.failed == 1 {
                "command"
            } else {
                "commands"
            };
            self.status = format!(
                "{} nested {noun} failed{code} · {}",
                summary.failed, self.status
            );
            self.output.success = Some(false);
        } else if !summary.pending.is_empty() {
            self.status
                .push_str("; nested command returned a live session");
            if self.output.success == Some(true) {
                self.output.success = None;
            }
        }
        // A handled service error is independent of the script's own exit.
        // Keep that distinction even if the script only printed a subset.
        if summary.mcp_calls > 0 {
            self.status.push_str(&format!(
                " · MCP {} calls, {} failed",
                summary.mcp_calls, summary.mcp_errors
            ));
            if summary.mcp_unspecified > 0 {
                self.status.push_str(&format!(
                    ", {} without explicit status",
                    summary.mcp_unspecified
                ));
            }
        }
        if summary.tool_errors > 0 {
            self.status
                .push_str(&format!(" · nested tool errors: {}", summary.tool_errors));
        }
        if summary.clipped > 0 {
            self.status.push_str(&format!(
                " · command outputs truncated: {}",
                summary.clipped
            ));
        }
        if let Some(FunctionCallOutputContentItem::InputText { text }) =
            self.output.body.first_mut()
            && let Some((_, metrics)) = text.split_once('\n')
        {
            *text = format!("{}\n{metrics}", self.status);
        }
        self
    }

    pub(super) fn new(
        mut output: FunctionToolOutput,
        status: String,
        wall_time: Duration,
        host_duration: Option<Duration>,
    ) -> Self {
        // Use the host-only header when overhead is hidden or host timing is unavailable.
        let wall_time_seconds = (wall_time.as_secs_f32() * 10.0).round() / 10.0;
        // RuntimeResponse supplies only the formatted outer-budget warning.
        // This is independent of the native nested command clipping counter.
        let truncated = matches!(output.body.first(),
            Some(FunctionCallOutputContentItem::InputText { text })
            if text.starts_with("Warning: truncated output (original token count:"));
        output.body.insert(
            /*index*/ 0,
            FunctionCallOutputContentItem::InputText {
                text: format!("{status}\nWall time {wall_time_seconds:.1} seconds\nOutput:\n"),
            },
        );
        Self {
            output,
            status,
            host_duration,
            stderr: None,
            diagnostics: ToolDiagnostics {
                truncated,
                ..Default::default()
            },
        }
    }
}

impl ToolOutput for CodeModeToolOutput {
    fn tool_diagnostics(&self) -> Option<ToolDiagnostics> {
        Some(self.diagnostics)
    }

    fn output_budget_applied(&self) -> bool {
        true
    }

    fn log_output(&self) -> String {
        self.output.log_output()
    }

    fn success_for_logging(&self) -> bool {
        self.output.success_for_logging()
    }

    fn set_handler_duration_ms(&mut self, handler_duration_ms: u64) {
        let Some(host_duration) = self.host_duration else {
            return;
        };
        let total_seconds = handler_duration_ms as f64 / 1_000.0;
        let host_seconds = host_duration.as_secs_f64();
        // Match the logged measurements before rounding. Millisecond quantization of the
        // outer measurement can legitimately produce a small negative difference.
        let overhead_seconds = total_seconds - host_seconds;
        let status = &self.status;
        // The constructor owns this slot; script text and media stay untouched.
        self.output.body[0] = FunctionCallOutputContentItem::InputText {
            text: format!(
                "{status}\nWall time {total_seconds:.3} seconds (code-mode {host_seconds:.3} seconds; overhead {overhead_seconds:.3} seconds)\nOutput:\n"
            ),
        };
    }

    fn to_response_item(&self, call_id: &str, payload: &ToolPayload) -> ResponseInputItem {
        let item = self.output.to_response_item(call_id, payload);
        match &self.stderr {
            Some((stderr, exit)) => stderr.annotate(item, *exit),
            None => item,
        }
    }
}

#[cfg(test)]
#[path = "output_tests.rs"]
mod tests;
