// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Checks code-mode timing headers, including absent and zero host measurements.

use super::*;
use polyact_protocol::models::ImageReference;
use pretty_assertions::assert_eq;

#[test]
fn child_status_survives_projection_without_treating_stdout_as_evidence() {
    let commands = CommandOutcomes::default();
    commands.mcp(
        &serde_json::json!({"isError":false,"content":"HTTP 404"}),
        false,
    );
    commands.mcp(&serde_json::json!({"isError":true,"content":"done"}), false);
    commands.mcp(
        &serde_json::json!({"structuredContent":{"isError":true}}),
        false,
    );
    commands.mcp(&serde_json::json!({"isError":false}), true);
    commands.tool_error();
    commands.record(
        &serde_json::json!({"exit_code":0,"output_truncated":true}),
        None,
        true,
    );
    let mut reply = CodeModeToolOutput::new(
        FunctionToolOutput::from_text("selected text".into(), Some(true)),
        "Script completed".into(),
        Duration::ZERO,
        Some(Duration::ZERO),
    )
    .with_commands(Some(commands));
    reply.set_handler_duration_ms(42);
    assert_eq!(
        reply.tool_diagnostics(),
        Some(ToolDiagnostics {
            mcp: 4,
            errors: 3,
            unspecified: 1,
            truncated: true,
            stderr: false
        })
    );
    assert_eq!(reply.output.success, Some(true));
    let text = reply.log_output();
    assert!(text.contains("Script completed · MCP 4 calls, 2 failed, 1 without explicit status"));
    assert!(text.contains("nested tool errors: 1"));
    assert!(text.contains("command outputs truncated: 1"));
    assert!(!text.contains("HTTP 404"));
}

#[test]
fn tool_diagnostics_count_each_child_once_across_yields() {
    let commands = CommandOutcomes::default();
    let observe = || -> Box<dyn ToolOutput> {
        Box::new(
            CodeModeToolOutput::new(
                FunctionToolOutput::from_text(
                    "Script completed · MCP 99 calls, 99 failed".into(),
                    Some(true),
                ),
                "Script completed".into(),
                Duration::ZERO,
                None,
            )
            .with_commands(Some(commands.clone())),
        )
    };
    commands.mcp(&serde_json::json!({"isError":true}), false);
    commands.record(
        &serde_json::json!({"exit_code":0,"stderr_bytes":7,"output_truncated":true}),
        None,
        true,
    );
    let first = observe();
    let next = observe();
    assert_eq!(
        first.tool_diagnostics(),
        Some(ToolDiagnostics {
            mcp: 1,
            errors: 1,
            unspecified: 0,
            truncated: true,
            stderr: true
        })
    );
    assert_eq!(next.tool_diagnostics(), Some(ToolDiagnostics::default()));
    assert_eq!(first.log_output(), next.log_output());
    commands.tool_error();
    assert_eq!(observe().tool_diagnostics().unwrap().errors, 1);
    assert_eq!(next.tool_diagnostics(), Some(ToolDiagnostics::default()));
}

#[test]
fn nested_exit_status_survives_a_successful_script_and_polling() {
    let reply = || {
        CodeModeToolOutput::new(
            FunctionToolOutput::from_text("text that omits the exit code".into(), Some(true)),
            "Script completed".into(),
            Duration::ZERO,
            None,
        )
    };
    let commands = CommandOutcomes::default();
    commands.record(&serde_json::json!({"session_id":12}), None, true);
    assert_eq!(
        reply().with_commands(Some(commands.clone())).output.success,
        None
    );
    commands.record(&serde_json::json!({"exit_code":0}), Some(12), true);
    assert_eq!(
        reply().with_commands(Some(commands.clone())).output.success,
        Some(true)
    );
    commands.record(&serde_json::json!({"exit_code":17}), None, true);
    commands.record(&serde_json::json!({"exit_code":0}), None, true);
    let result = reply().with_commands(Some(commands));
    assert_eq!(result.output.success, Some(false));
    assert!(
        result
            .log_output()
            .contains("nested command failed (exit 17)")
    );
    assert_eq!(reply().with_commands(None).status, "Script completed");
}

#[test]
fn stderr_survives_a_text_only_script_without_double_counting_polls_or_claiming_failure() {
    let payload = ToolPayload::Custom {
        input: "text(result.output)".into(),
    };
    for track_status in [true, false] {
        let commands = CommandOutcomes::default();
        commands.record(
            &serde_json::json!({"session_id": 12, "stderr_bytes": 12}),
            None,
            track_status,
        );
        commands.record(
            &serde_json::json!({"session_id": 12, "stderr_bytes": 14}),
            Some(12),
            track_status,
        );
        commands.record(
            &serde_json::json!({"exit_code":0,"stderr_bytes":14,"output":""}),
            Some(12),
            track_status,
        );
        let mut reply = CodeModeToolOutput::new(
            FunctionToolOutput::from_text("last command".into(), Some(true)),
            "Script completed".into(),
            Duration::ZERO,
            Some(Duration::ZERO),
        )
        .with_commands(Some(commands));
        reply.set_handler_duration_ms(300);
        let ResponseInputItem::CustomToolCallOutput { output, .. } =
            reply.to_response_item("c", &payload)
        else {
            panic!("expected custom output")
        };
        assert_eq!(output.success, Some(true));
        assert_eq!(
            ShellStderr::header("exec", &output),
            Some("Shell stderr: 14 bytes")
        );
        let text = output.body.to_text().unwrap();
        assert!(text.contains("exit 0") && text.contains("last command"));
    }
}

#[test]
fn committed_patch_is_not_a_shell_failure_and_unknown_errors_are_preserved() {
    let commands = CommandOutcomes::default();
    commands.record(
        &serde_json::json!({"applied_patch":true,"output":"done"}),
        None,
        true,
    );
    commands.record(
        &serde_json::json!({"exit_code":0,"output":"Traceback: failure"}),
        None,
        true,
    );
    let summary = commands.0.lock().unwrap();
    assert_eq!(summary.failed, 0);
    assert_eq!(summary.stderr_bytes, 0);
    assert!(summary.pending.is_empty());
    drop(summary);
    commands.record(&serde_json::json!({"output":"success"}), None, true);
    assert_eq!(commands.0.lock().unwrap().failed, 1);
}

#[test]
fn completed_timing_preserves_content_and_distinguishes_zero_from_unavailable() {
    let content = vec![
        FunctionCallOutputContentItem::InputText {
            text: "result".to_string(),
        },
        FunctionCallOutputContentItem::InputImage {
            image: ImageReference::Inline {
                image_url: "data:image/png;base64,image".to_string(),
            },
            detail: None,
        },
        FunctionCallOutputContentItem::inline_audio("data:audio/wav;base64,audio".to_string()),
    ];
    for (host_duration, expected_timing) in [
        (
            Some(Duration::from_millis(/*millis*/ 750)),
            "Wall time 1.250 seconds (code-mode 0.750 seconds; overhead 0.500 seconds)",
        ),
        (
            Some(Duration::ZERO),
            "Wall time 1.250 seconds (code-mode 0.000 seconds; overhead 1.250 seconds)",
        ),
        (
            Some(Duration::from_micros(/*micros*/ 1_251_400)),
            "Wall time 1.250 seconds (code-mode 1.251 seconds; overhead -0.001 seconds)",
        ),
        (None, "Wall time 0.8 seconds"),
    ] {
        let mut output = CodeModeToolOutput::new(
            FunctionToolOutput::from_content(content.clone(), Some(false)),
            "Script failed".to_string(),
            Duration::from_millis(/*millis*/ 750),
            host_duration,
        );
        output.set_handler_duration_ms(/*handler_duration_ms*/ 1_250);
        let mut expected_content = vec![FunctionCallOutputContentItem::InputText {
            text: format!("Script failed\n{expected_timing}\nOutput:\n"),
        }];
        expected_content.extend(content.clone());
        let expected = FunctionToolOutput::from_content(expected_content, Some(false));
        for payload in [
            ToolPayload::Custom {
                input: "text('result')".to_string(),
            },
            ToolPayload::Function {
                arguments: r#"{"cell_id":"1"}"#.to_string(),
            },
        ] {
            let response = output.to_response_item("call", &payload);
            assert_eq!(response, expected.to_response_item("call", &payload));
            // Serialization must reuse the completed value, including on retries.
            assert_eq!(output.to_response_item("call", &payload), response);
        }
        assert_eq!(output.success_for_logging(), false);
    }
}
