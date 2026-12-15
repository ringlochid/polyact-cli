// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use polyact_protocol::openai_models::ToolMessage;
use polyact_tools::JsonSchema;
use polyact_tools::ResponsesApiTool;
use polyact_tools::ToolSpec;
use polyact_tools::with_catalog_tool_message;
use std::collections::BTreeMap;

pub(crate) const NEW_CONTEXT_WINDOW_TOOL_NAME: &str = "new_context";

pub fn create_new_context_window_tool(messages: Option<&ToolMessage>) -> ToolSpec {
    let tool = ResponsesApiTool {
        name: NEW_CONTEXT_WINDOW_TOOL_NAME.to_string(),
        description: "Start a new context window. Does not clear, reset, or otherwise affect environment state.".to_string(),
        strict: false,
        defer_loading: None,
        parameters: JsonSchema::object(BTreeMap::new(), /*required*/ None, Some(false.into())),
        output_schema: None,
    };
    ToolSpec::Function(with_catalog_tool_message(tool, messages))
}
