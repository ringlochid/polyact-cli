// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use polyact_code_mode::CellId;
use polyact_code_mode::CodeModeNestedToolCall;
use polyact_code_mode::CodeModeSessionDelegate;
use polyact_code_mode::CodeModeToolResult;
use polyact_code_mode::NotificationFuture;
use polyact_code_mode::ToolInvocationFuture;
use polyact_protocol::ToolName;
use pretty_assertions::assert_eq;
use serde_json::json;
use tokio::sync::Semaphore;
use tokio_util::sync::CancellationToken;

pub(crate) struct LargeToolResultDelegate {
    pub(crate) started: Semaphore,
    pub(crate) release: Semaphore,
}

impl CodeModeSessionDelegate for LargeToolResultDelegate {
    fn invoke_tool<'a>(
        &'a self,
        invocation: CodeModeNestedToolCall,
        _cancellation: CancellationToken,
    ) -> ToolInvocationFuture<'a> {
        Box::pin(async move {
            if invocation.tool_name == ToolName::plain("fast") {
                return Ok(CodeModeToolResult::from(json!({ "value": "isolated" })));
            }
            assert_eq!(invocation.tool_name, ToolName::plain("large"));
            self.started.add_permits(/*n*/ 1);
            self.release
                .acquire()
                .await
                .map_err(|_| "large tool release closed".to_string())?
                .forget();
            Ok(CodeModeToolResult::from(
                json!({ "value": "x".repeat(8 * 1024 * 1024) }),
            ))
        })
    }

    fn notify<'a>(
        &'a self,
        _call_id: String,
        _cell_id: CellId,
        _text: String,
        _cancellation: CancellationToken,
    ) -> NotificationFuture<'a> {
        Box::pin(async { Ok(()) })
    }

    fn cell_closed(&self, _cell_id: &CellId) {}
}
