use super::*;
use pretty_assertions::assert_eq;

#[test]
fn running_clocks_use_each_nodes_own_start_and_tolerate_clock_skew() {
    let mut worker = PolyActNodeCell(update("owner", "running"));
    let mut scheduler = PolyActNodeCell(update("owner", "running"));
    scheduler.0.node.thread = None;
    scheduler.0.node.id = "S1".into();
    assert_eq!(worker.transcript_animation_tick(), None);
    worker.0.node.running_since_ms = Some(10_000);
    scheduler.0.node.running_since_ms = Some(3_605_000);
    assert_eq!(worker.elapsed_at(9_999), Some(0));
    assert_eq!(worker.elapsed_at(10_999), Some(0));
    assert_eq!(worker.elapsed_at(11_000), Some(1));
    let now = 3_613_000;
    assert!(
        worker
            .label_at(false, worker.elapsed_at(now))
            .contains("running 1h 00m 03s")
    );
    assert!(
        scheduler
            .label_at(true, scheduler.elapsed_at(now))
            .contains("scheduler S1")
    );
    assert!(
        scheduler
            .label_at(true, scheduler.elapsed_at(now))
            .contains("running 8s")
    );
    worker.0.node.status = "stopped".into();
    assert_eq!(worker.transcript_animation_tick(), None);
}

#[test]
fn context_and_cost_counters_are_separate_and_absent_from_collapsed_rows() {
    use polyact_protocol::protocol::PolyActNodeUsage;
    let mut snapshot = update("owner", "running");
    snapshot.node.usage = Some(PolyActNodeUsage {
        context_tokens: 800,
        context_window: 12000,
        input_tokens: 2500,
        cached_tokens: 2000,
        output_tokens: 50,
        process_tokens: 7700,
        process_cached_tokens: 4940,
    });
    let cell = PolyActNodeCell(snapshot);
    assert!(!cell.label(false).contains("tokens"));
    let text = cell
        .body()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("Context · 800 / 12000 tokens"));
    assert!(text.contains("Node · 2500 input (2000 cached) · 50 output"));
    assert!(text.contains("Process at this update · 7700 total tokens (4940 cached)"));
}

#[test]
fn picker_preserves_the_running_target_when_a_followup_is_queued() {
    let mut next = update("owner", "queued");
    next.node.id = "#2".into();
    let cells: Vec<Arc<dyn HistoryCell>> = vec![
        Arc::new(PolyActNodeCell(update("owner", "running"))),
        Arc::new(PolyActNodeCell(next)),
        Arc::new(PolyActNodeCell(update("another", "running"))),
    ];
    let threads = workers(&cells, "owner");
    assert_eq!(threads.len(), 1);
    assert_eq!(threads[0].id, "#1");
    assert_eq!(threads[0].count, 2);
}

pub(crate) fn update(thread_id: &str, status: &str) -> PolyActNodeUpdatedNotification {
    PolyActNodeUpdatedNotification {
        history_after: None,
        thread_id: thread_id.into(),
        turn_id: "turn-1".into(),
        node: PolyActNode {
            current_activity: None,
            running_since_ms: None,
            timing: None,
            activity: None,
            usage: None,
            id: "#1".into(),
            thread: Some("A".into()),
            title: "Inspect parser".into(),
            status: status.into(),
            workspace: Some("main".into()),
            question: "What consumes this flag?".into(),
            detail: "Call exec_command\nOutput of exec_command (succeeded):\nprivate detail".into(),
            answer: None,
            reason: None,
        },
    }
}

#[test]
fn only_uncommitted_scheduler_attempts_can_restart_in_the_same_row() {
    let mut old = update("owner", "stopped");
    let mut new = update("owner", "running");
    assert!(!accepts_revision(&old, &new));
    old.node.thread = None;
    old.node.id = "S1".into();
    new.node.thread = None;
    new.node.id = "S1".into();
    assert!(accepts_revision(&old, &new));
    old.node.status = "failed".into();
    new.node.status = "merged".into();
    assert!(accepts_revision(&old, &new));
    assert!(!accepts_revision(&new, &old));
}

#[test]
fn completed_worker_waits_for_scheduler_review_without_changing_wire_status() {
    let cell = PolyActNodeCell(update("owner", "uncommitted"));
    assert!(cell.label(false).contains("Awaiting review"));
    assert!(cell.label(true).contains("Awaiting review"));
    assert_eq!(cell.0.node.status, "uncommitted");
}

#[test]
fn exact_worker_label_is_shown_once() {
    let mut value = update("owner", "merged");
    value.node.title = "A · Inspect parser".into();
    let mut cell = PolyActNodeCell(value);
    assert_eq!(cell.label(false), "▸ A #1 · merged · Inspect parser");
    cell.0.node.title = "B · Inspect parser".into();
    assert!(cell.label(false).ends_with("B · Inspect parser"));
}

#[test]
fn compact_and_raw_rows_never_display_the_tool_payload() {
    let mut notification = update("owner", "merged");
    notification.node.title = "Inspect\n\u{1b}[31mparser\u{1b}[0m".into();
    notification.node.reason = Some("private reason".into());
    notification.node.answer = Some("private answer".into());
    let cell = PolyActNodeCell(notification);
    let summary = "▸ A #1 · merged · Inspect parser";
    assert_eq!(cell.label(false), summary);
    assert_eq!(cell.display_lines(100)[0].to_string(), summary);
    assert_eq!(cell.raw_lines()[0].to_string(), summary);
    assert!(cell.display_lines(18)[0].width() <= 18);
    assert!(!format!("{cell:?}").contains("private"));
    let all = cell
        .transcript_lines(100)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(all.contains("private detail"));
    assert!(all.contains("private answer"));
    assert!(all.contains("private reason"));
}

#[test]
fn harness_notices_do_not_split_calls_or_shift_disclosure_targets() {
    use polyact_protocol::protocol::PolyActActivity as Step;
    let mut n = update("owner", "merged");
    let notice = "Background command 50165 from W #70 exited with code 0. Use write_stdin in thread W to collect its output.";
    n.node.detail = format!("Steer from the harness: {notice}");
    let tool = |success, output: &str| Step::Tool {
        name: "exec".into(),
        command: None,
        success: Some(success),
        output: output.into(),
        input_range: None,
        result_range: None,
    };
    n.node.activity = Some(vec![
        tool(true, "Tool diagnostics: 3 1 0 1\nfirst"),
        Step::Steer {
            source: "harness".into(),
            text: notice.into(),
        },
        Step::Steer {
            source: "harness".into(),
            text: "Write your answer to the question now.".into(),
        },
        tool(false, "Tool diagnostics: 1 1 0 1\nsecond"),
    ]);
    let cell = PolyActNodeCell(n);
    let mut open = std::collections::HashSet::new();
    let view = cell.preview(100, &open);
    assert_eq!(view.tools.len(), 1);
    assert_eq!(
        view.tools[0].label,
        "▸ 2 tool calls · 1 failed · 2 nested errors · truncated"
    );
    assert!(
        view.lines
            .iter()
            .all(|line| !line.to_string().contains("harness"))
    );
    open.insert(view.tools[0].id.clone());
    let calls = cell.preview(100, &open);
    assert_eq!(calls.tools.len(), 3);
    assert!(calls.tools[2].label.contains("Failed · script"));
    open.insert(calls.tools[2].id.clone());
    let detail = cell.preview(100, &open);
    assert_eq!(detail.tools[3].output_step, Some(3));
    assert_eq!(cell.tool_output(3).unwrap().1, "second");
    assert!(
        cell.body()
            .iter()
            .any(|line| line.to_string().contains(notice))
    );
}

#[test]
fn harness_preview_preserves_warnings_failures_and_real_messages() {
    use polyact_protocol::protocol::PolyActActivity as Step;
    let mut n = update("owner", "running");
    let notice = "Background command 50165 from W #70 exited with code 9. Use write_stdin in thread W to collect its output.";
    let reminder = "Write your answer to the question now.";
    let steer = |source: &str, text: &str| Step::Steer {
        source: source.into(),
        text: text.into(),
    };
    n.node.activity = Some(vec![
        steer("harness", notice),
        steer(
            "harness",
            "Your context window is almost full. Stop working and write your answer now, so that a new thread can continue.",
        ),
        steer("harness", "Check permissions."),
        steer("scheduler", reminder),
        steer("user", reminder),
        Step::Message {
            text: reminder.into(),
        },
    ]);
    let view = PolyActNodeCell(n).preview(160, &Default::default());
    let lines = view
        .lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(lines.contains("exited with code 9"));
    assert!(lines.contains("Context nearly full"));
    assert!(lines.contains("Check permissions."));
    assert!(!lines.contains("write_stdin"));
    assert!(!lines.contains("Stop working"));
    assert_eq!(lines.matches(reminder).count(), 3);
}

#[test]
fn nested_errors_do_not_change_the_script_outcome() {
    use polyact_protocol::protocol::PolyActActivity as Step;
    let mut event = update("owner", "merged");
    event.node.activity = Some(vec![Step::Tool {
        name: "exec".into(),
        command: None,
        success: Some(true),
        output: "Shell stderr: 7 bytes\nTool diagnostics: 4 1 0 1\npartial".into(),
        input_range: None,
        result_range: None,
    }]);
    let cell = PolyActNodeCell(event);
    let (title, body) = cell.tool_output(0).expect("preview");
    assert_eq!(body, "partial");
    assert!(
        title.contains("Ran script · stderr (7 B) · 4 MCP calls · 1 request failed · truncated"),
        "{title}"
    );
}

#[test]
fn incomplete_tool_ranges_are_labeled_preview_and_stderr_is_not_a_failure() {
    use polyact_protocol::protocol::PolyActActivity as Step;
    for range in [None, Some([0, u32::MAX]), Some([0, 3])] {
        let mut event = update("owner", "merged");
        event.node.detail = "Call exec other".into();
        event.node.activity = Some(vec![Step::Tool {
            name: "exec".into(),
            command: Some("build".into()),
            success: Some(true),
            output: "Shell stderr: 17 bytes\npartial".into(),
            input_range: None,
            result_range: range,
        }]);
        let cell = PolyActNodeCell(event);
        let (title, text) = cell.tool_output(0).expect("preview");
        assert!(title.contains("Preview"), "{title}");
        assert!(title.contains("Ran build · stderr (17 B)"), "{title}");
        assert!(!title.contains("Failed"));
        assert!(text.contains("partial"));
    }
}

#[test]
fn node_preview_roles_and_nested_source_are_distinct_from_journal_text() {
    use polyact_protocol::protocol::PolyActActivity as Step;
    use ratatui::style::Color;
    use std::collections::HashSet;
    let mut n = update("owner", "merged");
    let source = "Call exec first\nsecond\nthird\n第四行";
    n.node.detail = format!("{source}\nOutput of exec (succeeded):\nfinished");
    n.node.answer = Some("**Done**".to_string());
    n.node.activity = Some(vec![Step::Tool {
        name: "exec".into(),
        command: Some("first".into()),
        success: Some(true),
        output: "finished".into(),
        input_range: Some([0, source.len() as u32]),
        result_range: Some([source.len() as u32 + 1, n.node.detail.len() as u32]),
    }]);
    let cell = PolyActNodeCell(n);
    let mut open = HashSet::new();
    let preview = cell.preview(72, &open);
    assert!(
        preview
            .lines
            .iter()
            .any(|line| line.to_string().contains("scheduler")
                && line.spans[0].style.fg == Some(Color::Cyan))
    );
    assert!(
        preview
            .lines
            .iter()
            .any(|line| line.to_string().contains("A · Answer")
                && line.spans[0].style.fg == Some(Color::Green))
    );
    open.insert(preview.tools[0].id.clone());
    let calls = cell.preview(72, &open);
    assert!(
        calls.tools[1]
            .label
            .contains("Input · first second third 第四行")
    );
    assert!(calls.tools[2].label.contains("Output · 1 line"));
    assert!(
        !calls
            .lines
            .iter()
            .any(|line| line.to_string().contains("第四行"))
    );
    open.insert(calls.tools[1].id.clone());
    let full = cell.preview(72, &open);
    assert!(
        full.lines
            .iter()
            .any(|line| line.to_string().contains("第四行"))
    );
    assert!(
        !full
            .lines
            .iter()
            .any(|line| line.to_string().contains("finished"))
    );
    assert_eq!(cell.tool_output(0).unwrap().1, "finished");
}

#[test]
fn input_preview_clips_whole_graphemes_and_retains_the_original() {
    use polyact_protocol::protocol::PolyActActivity as Step;
    let mut n = update("owner", "merged");
    let prefix = format!("{}e\u{301}", "中".repeat(119));
    n.node.detail = format!("Call exec {prefix}\nlast\u{1b}[31mword\u{1b}[0m");
    n.node.activity = Some(vec![Step::Tool {
        name: "exec".into(),
        command: None,
        success: Some(true),
        output: String::new(),
        input_range: Some([0, n.node.detail.len() as u32]),
        result_range: None,
    }]);
    let cell = PolyActNodeCell(n);
    let mut open = std::collections::HashSet::new();
    let group = cell.preview(320, &open);
    assert!(group.tools[0].label.ends_with(&format!("{prefix}…")));
    open.insert(group.tools[0].id.clone());
    let preview = cell.preview(320, &open);
    assert_eq!(preview.tools[1].label, format!("▸ Input · {prefix}…"));
    open.insert(preview.tools[1].id.clone());
    let expanded = cell.preview(50, &open);
    assert!(
        expanded
            .lines
            .iter()
            .any(|line| line.to_string().contains("lastword"))
    );
    assert!(
        expanded
            .lines
            .iter()
            .all(|line| !line.to_string().contains('\u{1b}'))
    );
}

#[test]
fn scheduler_preview_only_shows_a_real_plan_and_omits_the_input_table() {
    use polyact_protocol::protocol::PolyActActivity as Step;
    let mut n = update("owner", "merged");
    n.node.thread = None;
    n.node.detail = "Plan: none\nNodes\nid | status\nThreads\n...".into();
    n.node.activity = Some(vec![Step::Action {
        text: "sent #1 to thread A".into(),
    }]);
    let mut cell = PolyActNodeCell(n);
    let render = |cell: &PolyActNodeCell| {
        cell.preview(80, &Default::default())
            .lines
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n")
    };
    let empty = render(&cell);
    assert!(!empty.contains("Plan") && !empty.contains("Nodes") && empty.contains("sent #1"));
    cell.0.node.activity.as_mut().unwrap().push(Step::Plan {
        status: "completed".into(),
        text: "Inspect files".into(),
    });
    cell.0.node.answer = Some("Waiting for the build.".into());
    let planned = render(&cell);
    assert!(planned.contains("scheduler · Internal"));
    assert!(!planned.contains("scheduler · Answer"));
    assert!(planned.contains("Plan") && planned.contains("✓ Inspect files"));
}

#[test]
fn detail_does_not_duplicate_boundary_messages_from_the_journal() {
    let mut notification = update("owner", "merged");
    notification.node.answer = Some("src/flag.rs".into());
    notification.node.detail = "Question #1: What consumes this flag?\nReply: checking\nReply: src/flag.rs\n#1 ended with the last reply as its answer.".into();
    let lines = PolyActNodeCell(notification)
        .body()
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(lines.matches("src/flag.rs").count(), 1);
    assert_eq!(lines.matches("What consumes this flag?").count(), 1);
    assert!(lines.contains("Reply: checking"));
    assert!(lines.find("Question").unwrap() < lines.find("Activity").unwrap());
    assert!(lines.find("Activity").unwrap() < lines.find("Answer").unwrap());
}

#[test]
fn replay_cannot_regress_a_completed_node_but_can_abandon_it() {
    let merged = update("owner", "merged");
    let mut late = update("owner", "running");
    assert!(same_node(&late, &merged));
    assert!(accepts_revision(&late, &merged));
    assert!(!accepts_revision(&merged, &late));
    assert!(!accepts_revision(&merged, &merged));
    assert!(accepts_revision(&merged, &update("owner", "abandoned")));
    late.node.thread = Some("B".into());
    assert!(!accepts_revision(&late, &merged));
    assert!(!same_node(&merged, &update("other", "merged")));
}

#[test]
fn scheduler_and_worker_histories_do_not_mix_processes() {
    let mut scheduler = update("owner", "running");
    scheduler.node.id = "S1".into();
    scheduler.node.thread = None;
    scheduler.node.title = scheduler.node.question.clone();
    let scheduler = PolyActNodeCell(scheduler);
    assert_eq!(scheduler.label(false), "▸ scheduler S1 · running");
    let cells: Vec<Arc<dyn HistoryCell>> = vec![
        Arc::new(scheduler),
        Arc::new(PolyActNodeCell(update("owner", "queued"))),
        Arc::new(PolyActNodeCell(update("other", "running"))),
    ];
    assert_eq!(
        process_nodes(&cells, "owner")
            .map(|node| node.id.as_str())
            .collect::<Vec<_>>(),
        vec!["S1", "#1"]
    );
    assert_eq!(process_nodes(&cells, "other").count(), 1);
    assert!(
        cells[1]
            .scrollback_lines(80, HistoryRenderMode::Rich)
            .is_empty()
    );
}
