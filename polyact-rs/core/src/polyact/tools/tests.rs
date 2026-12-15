use std::sync::Arc;

use super::*;
use polyact_extension_api::ToolPolicy;

#[test]
fn worker_memory_tools_are_read_only() {
    for op in ["read", "list", "search"] {
        assert!(!forbidden_for_thread(
            &ToolName::namespaced("memories", op),
            None
        ));
    }
    for op in ["add_ad_hoc_note", "write", "delete"] {
        assert!(forbidden_for_thread(
            &ToolName::namespaced("memories", op),
            None
        ));
    }
}

#[test]
fn scheduler_registers_only_process_tools_in_stable_order() {
    let mut registry = ToolRegistry::default();
    register_scheduler(&mut registry);
    let names = registry
        .entries()
        .map(|tool| {
            assert_eq!(tool.exposure, ToolExposure::DirectModelOnly);
            assert!(!tool.runtime.supports_parallel_tool_calls());
            tool.runtime.tool_name()
        })
        .collect::<Vec<_>>();
    assert_eq!(
        names,
        [
            ToolName::plain("send"),
            ToolName::plain("mark"),
            ToolName::plain("mount"),
            ToolName::plain("read"),
            ToolName::plain("update_plan"),
            ToolName::namespaced("goals", "get_goal"),
            ToolName::namespaced("goals", "create_goal"),
            ToolName::namespaced("goals", "update_goal"),
        ]
    );
}

#[test]
fn neither_role_can_expand_the_host_allowlist() {
    let policy = Arc::new(ToolPolicy {
        allowed_tools: Some(vec![ToolName::plain("send")]),
        ..ToolPolicy::default()
    });
    let mut scheduler = ToolRegistry::with_tool_policy(Arc::clone(&policy));
    register_scheduler(&mut scheduler);
    assert_eq!(scheduler.entries().count(), 1);
    assert!(
        scheduler
            .registered_tool(&ToolName::plain("send"))
            .is_some()
    );
    let mut worker = ToolRegistry::with_tool_policy(policy);
    register_thread(&mut worker);
    assert_eq!(worker.entries().count(), 0);
}

#[test]
fn process_specs_keep_the_frozen_send_and_mount_shapes_and_native_plan_and_goal() {
    let ToolSpec::Function(send) = ProcessTool::Send.spec() else {
        panic!("expected function");
    };
    let fields = serde_json::to_value(send.parameters).unwrap();
    assert_eq!(fields["required"], json!(["questions"]));
    assert_eq!(fields["properties"]["questions"]["minItems"], 1);
    let entry = &fields["properties"]["questions"]["items"];
    assert_eq!(entry["required"], json!(["to", "text", "title"]));
    assert_eq!(entry["properties"]["images"]["type"], "array");
    assert_eq!(entry["properties"]["workspace"]["type"], "string");
    let ToolSpec::Function(mount) = ProcessTool::Mount.spec() else {
        panic!("expected function");
    };
    let parameters = serde_json::to_value(mount.parameters).unwrap();
    assert_eq!(parameters["properties"]["level"]["enum"], json!([1, 2, 3]));
    let ToolSpec::Function(plan) = ProcessTool::Plan.spec() else {
        panic!("expected function");
    };
    let ToolSpec::Function(native) = create_update_plan_tool() else {
        panic!("expected function");
    };
    assert_eq!(plan.parameters, native.parameters);
    assert_eq!(ProcessTool::GetGoal.spec(), create_get_goal_tool());
    assert_eq!(ProcessTool::CreateGoal.spec(), create_create_goal_tool());
    assert_eq!(ProcessTool::UpdateGoal.spec(), create_update_goal_tool());
}

#[test]
fn raw_and_namespaced_agent_user_and_context_controls_do_not_reach_threads() {
    for name in [
        ToolName::plain("get_context_remaining"),
        ToolName::plain("new_context"),
        ToolName::plain("request_user_input"),
        ToolName::plain("send_message_to_user_async"),
        ToolName::plain("list_agent_models"),
        ToolName::namespaced("functions", "spawn_agent"),
        ToolName::namespaced("workers", "post"),
        ToolName::namespaced("collaboration", "send_message"),
        ToolName::namespaced("multi_agent_v1", "wait_agent"),
        ToolName::namespaced("goals", "get_goal"),
        ToolName::namespaced("message_user", "request_user_input_async"),
    ] {
        assert!(forbidden_for_thread(&name, Some("workers")), "{name}");
    }
    for name in [
        ToolName::plain("update_plan"),
        ToolName::plain("mount"),
        ToolName::plain("exec_command"),
        ToolName::plain("write_stdin"),
        ToolName::namespaced("permissions", "request_permissions"),
        ToolName::namespaced("mcp__docs", "read"),
    ] {
        assert!(!forbidden_for_thread(&name, None), "{name}");
    }
}

#[test]
fn read_rejects_invalid_inputs_before_process_resolution() {
    for value in [
        json!({}),
        json!("path"),
        json!({"path":"../project"}),
        json!({"path":"dir\\..\\outside"}),
    ] {
        assert!(
            ProcessTool::Read
                .arguments(ToolPayload::Function {
                    arguments: value.to_string(),
                })
                .is_err()
        );
    }
    let request = json!({"path":"outputs/A-3.txt","offset":1,"limit":40});
    let args = ProcessTool::Read
        .arguments(ToolPayload::Function {
            arguments: request.to_string(),
        })
        .unwrap();
    assert_eq!(args, request);
}
