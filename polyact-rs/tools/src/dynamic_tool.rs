// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use crate::ToolDefinition;
use crate::json_schema::parse_external_tool_input_schema;
use crate::mcp_call_tool_result_output_schema;
use polyact_protocol::dynamic_tools::DynamicToolFunctionSpec;

pub fn parse_dynamic_tool(
    tool: &DynamicToolFunctionSpec,
) -> Result<ToolDefinition, serde_json::Error> {
    Ok(ToolDefinition {
        name: tool.name.clone(),
        description: tool.description.clone(),
        input_schema: parse_external_tool_input_schema(
            &tool.input_schema,
            /*max_bytes*/ None,
        )?,
        output_schema: tool
            .output_schema
            .clone()
            .map(|schema| mcp_call_tool_result_output_schema(schema).into()),
        defer_loading: tool.defer_loading,
    })
}

#[cfg(test)]
#[path = "dynamic_tool_tests.rs"]
mod tests;
