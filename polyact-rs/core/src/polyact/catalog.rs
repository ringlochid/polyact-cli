//! Retain a role's original tool order on resume. A stored declaration is
//! never authority to execute a tool. Keep the live schema and restrictions
//! for each surviving tool, including nested MCP namespaces.
use polyact_tools::ResponsesApiNamespaceTool;
use polyact_tools::ToolSpec;
use serde_json::Value;
use std::collections::HashMap;
use std::sync::Arc;

fn identity(tool: &ToolSpec) -> (&str, &str) {
    let kind = match tool {
        ToolSpec::Function(_) => "function",
        ToolSpec::Freeform(_) => "custom",
        ToolSpec::Namespace(_) => "namespace",
        ToolSpec::ToolSearch { .. } => "tool_search",
        ToolSpec::WebSearch { .. } => "web_search",
    };
    (kind, tool.name())
}

fn stored(value: &Value) -> Option<(&str, &str)> {
    let kind = value.get("type")?.as_str()?;
    Some((
        kind,
        value.get("name").and_then(Value::as_str).unwrap_or(kind),
    ))
}

fn member(tool: &ResponsesApiNamespaceTool) -> (&str, &str) {
    match tool {
        ResponsesApiNamespaceTool::Function(t) => ("function", &t.name),
        ResponsesApiNamespaceTool::Custom(t) => ("custom", &t.name),
    }
}

pub(super) fn restore(tools: &mut Arc<[ToolSpec]>, snapshot: &Value) {
    let Some(list) = snapshot.as_array() else {
        return;
    };
    if list.len() == tools.len()
        && list.iter().zip(tools.iter()).all(|(old, t)| {
            stored(old) == Some(identity(t))
                && match t {
                    ToolSpec::Namespace(ns) => old["tools"].as_array().is_some_and(|items| {
                        items.len() == ns.tools.len()
                            && items
                                .iter()
                                .zip(&ns.tools)
                                .all(|(s, m)| stored(s) == Some(member(m)))
                    }),
                    _ => true,
                }
        })
    {
        return;
    }
    let mut current: HashMap<_, _> = tools.iter().map(|t| (identity(t), t)).collect();
    let mut ordered = Vec::new();
    for item in list {
        let Some(tool) = stored(item).and_then(|id| current.remove(&id)) else {
            continue;
        };
        let mut tool = tool.clone();
        if let ToolSpec::Namespace(ns) = &mut tool {
            // The native memory extension is role-scoped and switchable.
            // Use only today's live members, including on old processes.
            if ns.name == "memories" {
                ordered.push(tool);
                continue;
            }
            let mut members: HashMap<_, _> = ns.tools.iter().map(|t| (member(t), t)).collect();
            ns.tools = item["tools"]
                .as_array()
                .into_iter()
                .flatten()
                .filter_map(|s| members.remove(&stored(s)?).cloned())
                .collect();
            if ns.tools.is_empty() {
                continue;
            }
        }
        ordered.push(tool);
    }
    if let Some(memory) = current.remove(&("namespace", "memories")) {
        ordered.push(memory.clone());
    }
    // Old processes predate worker history tools. Only append declarations
    // that survived the current role and policy checks in the live registry.
    for name in ["list_processes", "read_log", "read_node"] {
        if let Some(tool) = current.remove(&("function", name)) {
            ordered.push(tool.clone());
        }
    }
    *tools = ordered.into();
}

#[cfg(test)]
mod tests {
    use super::*;
    use polyact_tools::FreeformTool;
    use polyact_tools::FreeformToolFormat;
    use polyact_tools::ResponsesApiNamespace;
    use pretty_assertions::assert_eq;
    use serde_json::json;

    fn tool(name: &str) -> FreeformTool {
        FreeformTool {
            name: name.into(),
            description: "live".into(),
            defer_loading: None,
            format: FreeformToolFormat {
                r#type: "grammar".into(),
                syntax: "lark".into(),
                definition: "start: WORD".into(),
            },
        }
    }

    #[test]
    fn legacy_catalog_keeps_live_history_tools_only() {
        use super::super::tools::ProcessTool;
        use crate::tools::registry::ToolExecutor;
        let mut live: Arc<[ToolSpec]> =
            vec![ProcessTool::Mount.spec(), ProcessTool::ReadNode.spec()].into();
        restore(&mut live, &json!([{"type":"function","name":"mount"}]));
        assert_eq!(
            live.iter().map(ToolSpec::name).collect::<Vec<_>>(),
            ["mount", "read_node"]
        );
    }

    #[test]
    fn memory_follows_the_live_role_after_resume() {
        let member = |name: &str| ResponsesApiNamespaceTool::Custom(tool(name));
        let memory = |name: &str| {
            ToolSpec::Namespace(ResponsesApiNamespace {
                name: "memories".into(),
                description: String::new(),
                tools: vec![member(name)],
            })
        };
        let mut current: Arc<[ToolSpec]> = vec![memory("search")].into();
        restore(&mut current, &json!([]));
        assert_eq!(current.as_ref(), &[memory("search")]);
        let saved = json!([{"type":"namespace","name":"memories","tools":[{"name":"add_ad_hoc_note","type":"custom"}]}]);
        restore(&mut current, &saved);
        assert_eq!(current.as_ref(), &[memory("search")]);
        let mut disabled: Arc<[ToolSpec]> = vec![].into();
        restore(&mut disabled, &saved);
        assert!(disabled.is_empty());
    }

    #[test]
    fn resume_reorders_surviving_tools_without_granting_stale_permissions() {
        let mut live: Arc<[ToolSpec]> = vec![
            ToolSpec::Freeform(tool("a")),
            ToolSpec::Freeform(tool("b")),
            ToolSpec::Namespace(ResponsesApiNamespace {
                name: "service".into(),
                description: String::new(),
                tools: vec![
                    ResponsesApiNamespaceTool::Custom(tool("added")),
                    ResponsesApiNamespaceTool::Custom(tool("existing")),
                ],
            }),
            ToolSpec::Freeform(tool("changed_kind")),
        ]
        .into();
        let saved = json!([
            {"type":"namespace","name":"service","tools":[{"name":"existing","type":"custom"},{"name":"removed","type":"custom"}]},
            {"type":"function","name":"changed_kind"},
            {"type":"custom","name":"removed"},
            {"type":"custom","name":"b","description":"old"},
            {"type":"custom","name":"a"}
        ]);
        restore(&mut live, &saved);
        assert_eq!(
            live.iter().map(ToolSpec::name).collect::<Vec<_>>(),
            ["service", "b", "a"]
        );
        let ToolSpec::Namespace(ns) = &live[0] else {
            panic!("missing service")
        };
        assert_eq!(
            ns.tools,
            vec![ResponsesApiNamespaceTool::Custom(tool("existing"))]
        );
        assert_eq!(live[1], ToolSpec::Freeform(tool("b")));
    }
}
