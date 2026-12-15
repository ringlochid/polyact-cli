use super::Fit;
use super::IDLE_MS;
use super::SteerSource;
use super::ThreadContext;
use super::ThreadItem;
use super::View;
use super::WRAP_UP;
use super::limit_mount;
use super::native::user_text;
use polyact_protocol::models::ResponseItem;
use serde_json::Value;
use serde_json::json;

fn item(value: Value) -> ResponseItem {
    serde_json::from_value(value).expect("valid Responses fixture")
}

fn question(node: &str) -> ThreadItem {
    ThreadItem::Question {
        node: node.into(),
        text: format!("do {node}"),
    }
}

fn message(node: &str, item: ResponseItem) -> ThreadItem {
    ThreadItem::Message {
        node: node.into(),
        item,
        output_file: None,
        diagnostics: None,
    }
}

fn reply(node: &str, text: &str) -> ThreadItem {
    message(
        node,
        item(json!({
            "type": "message", "role": "assistant", "phase": "commentary",
            "content": [{"type":"output_text", "text":text}]
        })),
    )
}

fn thinking(node: &str) -> ThreadItem {
    message(
        node,
        item(json!({
            "type":"reasoning", "summary":[], "encrypted_content":"thought"
        })),
    )
}

fn command(node: &str, id: &str, cmd: &str) -> ThreadItem {
    message(
        node,
        item(json!({
            "type":"function_call", "call_id":id, "name":"exec_command",
            "arguments":json!({"cmd":cmd}).to_string()
        })),
    )
}

fn output(node: &str, id: &str, text: &str) -> ThreadItem {
    let mut result = item(json!({"type":"function_call_output", "call_id":id, "output":text}));
    if let ResponseItem::FunctionCallOutput { output, .. } = &mut result {
        output.success = Some(false);
    }
    ThreadItem::Message {
        node: node.into(),
        item: result,
        output_file: Some(format!("/process/outputs/A-{id}.txt")),
        diagnostics: None,
    }
}

fn end(node: &str) -> ThreadItem {
    ThreadItem::End {
        node: node.into(),
        level3: format!("frozen {node}"),
        reason: None,
        at_ms: 100,
    }
}

fn context(items: Vec<ThreadItem>) -> ThreadContext {
    ThreadContext::from_items("A".into(), items)
}

#[test]
fn scheduler_refreshes_short_prefixes_only_after_reuse_and_commit() {
    use crate::polyact::state::{Change, View, Wake};
    let mut view = View::default();
    let seed = "开头";
    let longer = format!("{seed}\n{}", "A".repeat(2048));
    for (n, text, expected) in [
        (1, seed, None),
        (2, longer.as_str(), Some(seed.len())),
        (3, longer.as_str(), None),
    ] {
        let node = format!("S{n}");
        let mut context = ThreadContext::new(node.clone());
        context.append(ThreadItem::Log {
            text: text.into(),
            up_to: n,
        });
        assert_eq!(view.reusable_log_bytes(text), expected);
        view.apply(Change::Trace {
            node: node.clone(),
            context,
        });
        assert_eq!(view.reusable_log_bytes(text), expected);
        view.apply(Change::Commit {
            wake: Wake {
                id: node,
                ..Wake::default()
            },
        });
    }
    assert_eq!(
        view.reusable_log_bytes(&format!("{longer}B")),
        Some(longer.len())
    );
    assert_eq!(view.reusable_log_bytes(&"x".repeat(longer.len())), None);
}

#[test]
fn scheduler_appends_keep_completed_messages_and_the_exact_log() {
    let shared = "文件 🙂\r\n".repeat(1750);
    let build = |text: &str| {
        let ctx = context(vec![
            ThreadItem::Log {
                text: text.into(),
                up_to: 1,
            },
            question("S2"),
        ]);
        let (items, count) = ctx.scheduler_input(0, shared.len());
        let mut joined = String::new();
        for part in &items[..count] {
            let ResponseItem::Message { role, content, .. } = part else {
                panic!()
            };
            assert_eq!(role, "user");
            let [polyact_protocol::models::ContentItem::InputText { text }] = content.as_slice()
            else {
                panic!()
            };
            joined.push_str(text);
        }
        assert_eq!(joined, text);
        assert_eq!(items[count..], [user_text("do S2")]);
        assert_eq!(ctx.render()[0], user_text(text));
        items
    };
    let original = build(&shared);
    let next = build(&format!("{shared}\n{}", "附加节点\n".repeat(1600)));
    assert_eq!(original.len(), 2);
    assert_eq!(next.len(), 3);
    assert_eq!(original[0], next[0]);
    assert_eq!(build(&"A".repeat(9000)).len(), 2);
    assert_eq!(context(vec![question("S1")]).scheduler_input(0, 0).1, 0);
}

#[test]
fn display_steps_pair_in_parallel_without_parsing_output_as_activity() {
    use polyact_protocol::protocol::PolyActActivity as Step;
    let ctx = context(vec![
        question("#1"),
        thinking("#1"),
        reply("#1", "Checking **space**."),
        command("#1", "a", "df -h"),
        command("#1", "b", "pwd"),
        output("#2", "a", "another node"),
        output("#1", "b", "Reply: not an answer\nCall exec_command abc"),
        output("#1", "a", "one\ntwo\nthree\nfour"),
        reply("#1", "Finished"),
        end("#1"),
    ]);
    let (detail, steps) = ctx.display_activity("#1", Some("Finished"));
    assert_eq!(detail, ctx.node_process("#1", 1, None).0);
    let Step::Tool {
        input_range: Some([a, b]),
        result_range: Some([c, d]),
        ..
    } = steps[2]
    else {
        panic!("missing tool ranges")
    };
    assert!(detail[a as usize..b as usize].contains("pwd"));
    assert_eq!(
        &detail[c as usize..d as usize],
        "Output of exec_command (failed):\nReply: not an answer\nCall exec_command abc"
    );
    assert_eq!(steps.len(), 3);
    assert!(matches!(&steps[0], Step::Message { text } if text == "Checking **space**."));
    assert!(
        matches!(&steps[1], Step::Tool { success: Some(false), output, command: Some(cmd), .. }
        if cmd == "df -h" && output == "two\nthree\nfour")
    );
    assert!(
        matches!(&steps[2], Step::Tool { output, .. } if output.starts_with("Reply: not an answer"))
    );
    assert!(
        ctx.node_process("#1", 1, None)
            .0
            .contains("one\ntwo\nthree\nfour")
    );
}

fn projection(ctx: &ThreadContext) -> String {
    serde_json::to_string(&ctx.render()).expect("rendered prompt")
}

fn held(ctx: &ThreadContext) -> Vec<u8> {
    let view = View::of(ctx.items());
    view.order
        .iter()
        .map(|node| view.nodes[node].level())
        .collect()
}

#[test]
fn log_is_a_prefix_and_question_includes_the_plan_and_table() {
    let mut ctx = ThreadContext::new("A".into());
    ctx.append(ThreadItem::Log {
        text: "shared".into(),
        up_to: 1,
    });
    ctx.append(ThreadItem::Plan("plan".into()));
    ctx.append(ThreadItem::Table("state".into()));
    assert_eq!(
        ctx.render(),
        vec![user_text("shared"), user_text("plan\n\nstate")]
    );
    ctx.append(question("#1"));
    let prefix = ctx.render();
    assert_eq!(
        prefix,
        vec![user_text("shared"), user_text("plan\n\nstate\n\ndo #1")]
    );
    ctx.append(ThreadItem::TableChange("initial delta".into()));
    let initial = ctx.render();
    assert_eq!(initial.len(), 2);
    assert_eq!(initial[0], prefix[0]);
    let ResponseItem::Message { role, content, .. } = &initial[1] else {
        panic!("question")
    };
    assert_eq!(role, "user");
    assert_eq!(content.len(), 2);
    assert!(
        matches!(&content[0], polyact_protocol::models::ContentItem::InputText { text } if text == "plan\n\nstate\n\ndo #1")
    );
    assert!(
        matches!(&content[1], polyact_protocol::models::ContentItem::InputText { text } if text == "\n\ninitial delta")
    );
    ctx.append(reply("#1", "working"));
    let submitted = ctx.render();
    assert_eq!(&submitted[..2], &initial);
    ctx.append(ThreadItem::TableChange("new row".into()));
    ctx.append(ThreadItem::Steer {
        node: "#1".into(),
        source: SteerSource::Scheduler,
        text: "check it".into(),
    });
    ctx.append(ThreadItem::Failure {
        node: "#1".into(),
        error: "retry me".into(),
    });
    let result = ctx.render();
    assert_eq!(&result[..submitted.len()], &submitted);
    assert_eq!(
        &result[submitted.len()..],
        &[
            user_text("new row"),
            user_text("[steer from the scheduler]\ncheck it"),
        ]
    );
}

#[test]
fn initial_table_delta_follows_images_but_never_moves_across_a_call_or_steer() {
    use polyact_protocol::models::ContentItem;

    let image: ContentItem = serde_json::from_value(json!({
        "type":"input_image", "image_url":"data:image/png;base64,AA=="
    }))
    .unwrap();
    let images = indexmap::IndexMap::from([("img".to_owned(), image.clone())]);
    for log in [
        ThreadItem::Log {
            text: "shared".into(),
            up_to: 2,
        },
        ThreadItem::LogStart {
            summary: "S2".into(),
            text: "shared".into(),
            up_to: 2,
        },
    ] {
        let attachments = ThreadItem::Images {
            node: "#1".into(),
            refs: vec!["img".into()],
        };
        let mut ctx = context(vec![
            log,
            ThreadItem::Plan("plan".into()),
            ThreadItem::Table("table".into()),
            question("#1"),
            attachments.clone(),
            ThreadItem::TableChange("initial".into()),
        ]);
        let initial = ctx.render_with_images(&images);
        assert_eq!(initial.len(), 2);
        assert_eq!(initial[0], user_text("shared"));
        let ResponseItem::Message { role, content, .. } = &initial[1] else {
            panic!("question");
        };
        assert_eq!(role, "user");
        assert_eq!(
            content,
            &vec![
                ContentItem::InputText {
                    text: "plan\n\ntable\n\ndo #1".into()
                },
                image.clone(),
                ContentItem::InputText {
                    text: "\n\ninitial".into()
                },
            ]
        );
        ctx.append(command("#1", "call", "pwd"));
        ctx.append(output("#1", "call", "result"));
        ctx.append(ThreadItem::TableChange("after call".into()));
        ctx.append(ThreadItem::Steer {
            node: "#1".into(),
            source: SteerSource::Scheduler,
            text: "follow up".into(),
        });
        ctx.append(attachments);
        ctx.append(ThreadItem::TableChange("after steer".into()));
        let updated = ctx.render_with_images(&images);
        assert_eq!(&updated[..2], initial.as_slice());
        assert_eq!(updated[4], user_text("after call"));
        assert!(matches!(&updated[5], ResponseItem::Message { content, .. }
            if content.last() == Some(&image) && content.len() == 2));
        assert_eq!(updated[6], user_text("after steer"));
    }
}

#[test]
fn log_restart_replaces_old_deliveries_but_retains_private_nodes() {
    let ctx = context(vec![
        ThreadItem::Log {
            text: "old log".into(),
            up_to: 1,
        },
        ThreadItem::Plan("old plan".into()),
        ThreadItem::Table("old table".into()),
        question("#1"),
        reply("#1", "one"),
        end("#1"),
        ThreadItem::TableChange("old change".into()),
        ThreadItem::Level3 {
            node: "#1".into(),
            text: "pinned QA".into(),
        },
        ThreadItem::Compaction {
            tier: 1,
            table: "also old".into(),
        },
        ThreadItem::LogStart {
            summary: "S4".into(),
            text: "new log".into(),
            up_to: 8,
        },
        ThreadItem::Table("new table".into()),
        question("#2"),
        ThreadItem::TableChange("new change".into()),
        ThreadItem::Log {
            text: "extra".into(),
            up_to: 9,
        },
    ]);
    assert_eq!(
        ctx.render(),
        vec![
            user_text("new log"),
            user_text("pinned QA"),
            user_text("new table\n\ndo #2"),
            user_text("new change"),
            user_text("extra"),
        ]
    );
}

#[test]
fn ended_nodes_drop_reasoning_and_level_three_uses_the_exact_frozen_text() {
    let mut ctx = context(vec![question("#1"), thinking("#1"), reply("#1", "done")]);
    assert!(projection(&ctx).contains("thought"));
    assert!(!ctx.node_process("#1", 1, None).0.contains("thought"));
    ctx.append(end("#1"));
    assert!(!projection(&ctx).contains("thought"));
    assert!(projection(&ctx).contains("done"));
    ctx.append(ThreadItem::Level3 {
        node: "#1".into(),
        text: "pinned".into(),
    });
    assert_eq!(ctx.render(), vec![user_text("pinned")]);
    assert!(ctx.node_process("#1", 1, None).0.contains("Reply: done"));
    assert_eq!(
        ctx.node_process("#1", 3, Some(99)),
        ("frozen #1".into(), None)
    );
}

#[test]
fn search_mount_uses_the_saved_output_and_advances_without_stripping_model_tools() {
    let call = item(json!({
        "type":"tool_search_call","call_id":"find","execution":"client","arguments":{"query":"lookup"}
    }));
    let tools = json!([{"name":"lookup","description":"large-catalog".repeat(4000)}]);
    let result = item(json!({
        "type":"tool_search_output","call_id":"find","status":"completed",
        "execution":"client","tools":tools,
    }));
    let ctx = context(vec![
        question("#1"),
        message("#1", call),
        ThreadItem::Message {
            node: "#1".into(),
            item: result.clone(),
            output_file: Some("/process/outputs/search.txt".into()),
            diagnostics: None,
        },
        ThreadItem::Level2 { node: "#1".into() },
    ]);
    let (full, _) = ctx.node_process("#1", 1, None);
    assert!(full.contains("large-catalog"));
    assert!(!limit_mount(full, 1024, 1024).1);
    let (short, cursor) = ctx.node_process("#1", 2, None);
    assert!(short.contains("/process/outputs/search.txt"));
    assert!(!short.contains("large-catalog"));
    assert!(limit_mount(short, 1024, 1024).1);
    assert!(cursor.is_some());
    assert_eq!(ctx.node_process("#1", 2, cursor), (String::new(), cursor));
    assert!(ctx.render().contains(&result));
    let (_, replacement) = super::search_output("#1", &result, None, "A").unwrap();
    assert!(replacement.is_none());
}

#[test]
fn masking_preserves_short_results_and_later_work_and_replays_failure_status() {
    let mut ctx = context(vec![
        question("#1"),
        thinking("#1"),
        command("#1", "a", "cargo test\nignored"),
        command("#1", "b", "pwd"),
        output("#1", "b", "ok"),
        output("#1", "a", &"x".repeat(3000)),
        ThreadItem::Level2 { node: "#1".into() },
    ]);
    let before = ctx.render();
    assert_eq!(before.len(), 5);
    let value = serde_json::to_value(&before).unwrap();
    assert_eq!(value[3]["output"], "ok");
    assert_eq!(value[4]["call_id"], "a");
    assert_eq!(
        value[4]["output"],
        "[output of exec_command (cargo test) omitted: 3000 characters, failed; node #1 of thread A; recorded text in /process/outputs/A-a.txt]"
    );
    ctx.append(thinking("#1"));
    ctx.append(command("#1", "c", "ls"));
    ctx.append(output("#1", "c", &"y".repeat(3000)));
    assert_eq!(&ctx.render()[..before.len()], &before);
    assert!(projection(&ctx).contains("thought"));
    assert!(projection(&ctx).contains(&"y".repeat(3000)));
    let persisted = serde_json::to_vec(&ctx).unwrap();
    let replay: ThreadContext = serde_json::from_slice(&persisted).unwrap();
    assert_eq!(ctx, replay);
    assert_eq!(projection(&ctx), projection(&replay));
    assert_eq!(
        ctx.node_process("#1", 2, None),
        replay.node_process("#1", 2, None)
    );
    assert!(
        replay
            .node_process("#1", 1, None)
            .0
            .contains(&"x".repeat(3000))
    );
}

#[test]
fn custom_calls_stay_paired_and_level_two_removes_images() {
    let mut ctx = context(vec![
        question("#1"),
        message(
            "#1",
            item(json!({
                "type":"custom_tool_call","name":"apply_patch","input":"edit","call_id":"a"
            })),
        ),
        message(
            "#1",
            item(json!({
                "type":"custom_tool_call_output","call_id":"a","output":[
                    {"type":"input_text","text":"ok"},
                    {"type":"input_image","image_url":"image-data"}
                ]
            })),
        ),
    ]);
    assert!(projection(&ctx).contains("image-data"));
    let (mounted, _) = ctx.node_process("#1", 1, None);
    assert!(!mounted.contains("image-data"));
    assert!(mounted.contains("Non-text content omitted"));
    ctx.append(ThreadItem::Level2 { node: "#1".into() });
    let messages = ctx.render();
    assert!(matches!(&messages[1], ResponseItem::CustomToolCall { call_id, .. } if call_id == "a"));
    assert!(
        matches!(&messages[2], ResponseItem::CustomToolCallOutput { call_id, output, .. }
        if call_id == "a" && output.text_content().is_some_and(|text| text.contains("output of apply_patch")))
    );
    assert!(!projection(&ctx).contains("image-data"));
    assert!(projection(&ctx).contains("non-text content omitted"));
    assert!(!projection(&ctx).contains("full output"));
}

#[test]
fn unanswered_and_orphan_calls_never_pair_across_nodes() {
    let ctx = context(vec![
        question("#1"),
        command("#1", "a", "pending"),
        ThreadItem::End {
            node: "#1".into(),
            level3: "stopped".into(),
            reason: Some("stopped (aborted)".into()),
            at_ms: 1,
        },
        question("#2"),
        output("#2", "a", "wrong result"),
        message(
            "#2",
            item(
                json!({"type":"function_call_output","name":"notice","output":"unpaired by design"}),
            ),
        ),
    ]);
    assert_eq!(ctx.render().len(), 3);
    assert_eq!(ctx.budget_projection(0), ctx.render());
    assert!(projection(&ctx).contains("unpaired by design"));
    let transcript = ctx.node_process("#1", 1, None).0;
    assert!(transcript.contains("pending"));
    assert!(transcript.contains("ended without an answer: stopped (aborted)."));
    assert!(!transcript.contains("(running)"));
}

#[test]
fn running_mount_lists_pending_calls_and_only_new_items_after_cursor() {
    let mut ctx = context(vec![
        question("#1"),
        command("#1", "a", "first"),
        command("#1", "b", "second"),
        output("#1", "a", "first result"),
    ]);
    let (body, cursor) = ctx.node_process("#1", 2, None);
    assert_eq!(body.matches("(running)").count(), 1);
    assert!(body.contains("second\"} (running)"));
    assert!(body.ends_with("#1 is still running."));
    assert_eq!(cursor, Some(3));
    assert_eq!(ctx.node_process("#1", 2, cursor), (String::new(), cursor));
    ctx.append(output("#1", "b", &"y".repeat(2000)));
    ctx.append(reply("#1", "ok"));
    ctx.append(end("#1"));
    let (delta, next) = ctx.node_process("#1", 2, cursor);
    assert!(delta.starts_with("[output of exec_command (second) omitted"));
    assert!(delta.contains("Reply: ok"));
    assert!(delta.ends_with("#1 ended with the last reply as its answer."));
    assert!(!delta.contains("first result"));
    assert_eq!(next, Some(6));
}

#[test]
fn running_level_three_shows_steers_and_latest_command_never_private_outputs() {
    let ctx = context(vec![
        question("#1"),
        ThreadItem::Steer {
            node: "#1".into(),
            source: SteerSource::Scheduler,
            text: "change".into(),
        },
        ThreadItem::Steer {
            node: "#1".into(),
            source: SteerSource::Harness,
            text: "private".into(),
        },
        command("#1", "a", "first"),
        output("#1", "a", "private output"),
        reply("#1", "checking"),
        command("#1", "b", "second\nhidden line"),
        thinking("#1"),
    ]);
    assert_eq!(ctx.node_process("#1", 3, Some(1)), (
        "[#1 · thread A · running]\nQuestion #1: do #1\n(no reply before this steer)\nSteer from the scheduler: change\nReply: checking\nLatest call: exec_command: second".into(),
        None,
    ));
}

#[test]
fn truncated_mount_keeps_the_previous_cursor_and_obeys_both_limits() {
    let ctx = context(vec![
        question("#1"),
        command("#1", "a", "test"),
        output("#1", "a", &"y".repeat(4000)),
    ]);
    let (body, proposed) = ctx.node_process("#1", 1, None);
    assert_eq!(proposed, Some(2));
    let mut cursor = None;
    let (cut, complete) = limit_mount(body.clone(), 1000, 50_000);
    if complete {
        cursor = proposed;
    }
    assert_eq!(cut.len(), 1600);
    assert!(cut.ends_with(ThreadContext::MOUNT_CUT));
    let (again, _) = ctx.node_process("#1", 1, cursor);
    assert_eq!(again, body);
    let (cut, complete) = limit_mount(again, 100_000, 100);
    assert!(!complete);
    assert_eq!(cut.len(), 400);
    assert!(cut.ends_with(ThreadContext::MOUNT_CUT));
    assert_eq!(limit_mount(body.clone(), 9000, 9000), (body, true));
    assert_eq!(limit_mount("abc".into(), 1000, 0), (String::new(), false));
    assert_eq!(limit_mount("abc😃".into(), 1000, 1), ("a…".into(), false));
    assert_eq!(limit_mount("😃😃😃".into(), 1000, 1), ("…".into(), false));
    let (cut, complete) = limit_mount("测🙂".repeat(800), 1000, 50_000);
    assert!(!complete);
    assert!(cut.len() <= 1600);
    assert!(cut.ends_with(ThreadContext::MOUNT_CUT));
}

fn with_nodes() -> ThreadContext {
    let mut ctx = ThreadContext::new("A".into());
    for index in 1..=5 {
        let node = format!("#{index}");
        ctx.append(question(&node));
        ctx.append(command(&node, "same", "echo"));
        ctx.append(output(&node, "same", &"x".repeat(6000)));
        if index < 5 {
            ctx.append(reply(&node, "done"));
            ctx.append(end(&node));
        }
    }
    ctx
}

#[test]
fn idle_only_lowers_finished_nodes_before_reuse_after_six_hours() {
    let mut ctx = with_nodes();
    assert!(!ctx.lower_if_idle(i64::MAX, "table"));
    ctx.append(end("#5"));
    assert!(!ctx.lower_if_idle(99 + IDLE_MS, "table"));
    assert!(ctx.lower_if_idle(100 + IDLE_MS, "table"));
    assert_eq!(held(&ctx), [3, 3, 2, 2, 2]);
    assert!(!ctx.lower_if_idle(i64::MAX, "table"));
    assert!(projection(&ctx).contains("frozen #2"));
    assert!(projection(&ctx).contains("inactivity"));
    assert!(!projection(&ctx).contains(&"x".repeat(6000)));
}

#[test]
fn tier_one_keeps_three_old_nodes_at_two_and_the_running_one_intact() {
    let mut ctx = with_nodes();
    let before = ctx.estimated_tokens();
    let used = before * 2;
    let fit = ctx.fit_window(used, used, "state");
    assert_eq!(fit.tier, Some(1));
    assert!(fit.enough);
    assert_eq!(held(&ctx), [3, 2, 2, 2, 1]);
    assert_eq!(fit.after, ctx.estimated_tokens() * 2);
    assert_eq!(projection(&ctx).matches(&"x".repeat(6000)).count(), 1);
}

#[test]
fn tier_two_can_lower_a_running_node_again_without_raising_old_ones() {
    let mut ctx = with_nodes();
    let fit = ctx.fit_window(ctx.estimated_tokens(), 1500, "state");
    assert_eq!(fit.tier, Some(2));
    assert!(fit.enough);
    assert_eq!(held(&ctx), [3, 3, 3, 3, 2]);
    assert_eq!(projection(&ctx).matches("state").count(), 1);
    ctx.append(command("#5", "new", "next"));
    ctx.append(output("#5", "new", &"y".repeat(7000)));
    assert!(projection(&ctx).contains(&"y".repeat(7000)));
    let fit = ctx.fit_window(ctx.estimated_tokens(), 1500, "replacement");
    assert_eq!(fit.tier, Some(2));
    assert!(!projection(&ctx).contains(&"y".repeat(7000)));
    assert!(!projection(&ctx).contains("state"));
    assert_eq!(held(&ctx), [3, 3, 3, 3, 2]);
}

#[test]
fn no_lowering_below_limit_and_wrap_up_once_when_even_tier_two_does_not_fit() {
    let mut ctx = with_nodes();
    let len = ctx.items().len();
    assert_eq!(
        ctx.fit_window(99, 100, "table"),
        Fit {
            tier: None,
            after: 99,
            enough: true
        }
    );
    assert_eq!(ctx.items().len(), len);
    let fit = ctx.fit_window(ctx.estimated_tokens(), 10, "table");
    assert!(!fit.enough);
    assert_eq!(fit.tier, Some(2));
    let len = ctx.items().len();
    assert_eq!(projection(&ctx).matches(WRAP_UP).count(), 1);
    let mut replay = ThreadContext::from_items("A".into(), ctx.items().to_vec());
    let fit = replay.fit_window(replay.estimated_tokens(), 10, "new");
    assert_eq!(fit.tier, None);
    assert!(!fit.enough);
    assert_eq!(replay.items().len(), len);
}

#[test]
fn native_worker_estimates_visible_items_without_json_escaping_or_transport_ids() {
    for text in [
        "今天完成了三项工作。",
        "the quick brown fox",
        r#"fn f() { print!("a\nb"); }"#,
    ] {
        let mut ctx = ThreadContext::new("A".into());
        ctx.append(ThreadItem::Question {
            node: "#1".into(),
            text: text.into(),
        });
        let expected = crate::context_manager::estimate_item_token_count(&user_text(text)) as usize;
        assert_eq!(ctx.estimated_tokens(), expected);
    }
}

#[test]
fn native_usage_never_counts_cache_twice_or_rebases_from_output_only() {
    let mut usage = polyact_protocol::protocol::TokenUsage {
        input_tokens: 100,
        cached_input_tokens: 80,
        output_tokens: 15,
        reasoning_output_tokens: 9,
        total_tokens: 119,
        ..Default::default()
    };
    assert_eq!(super::reported_tokens(&usage), Some(119));
    usage.total_tokens = 0;
    assert_eq!(super::reported_tokens(&usage), Some(115));
    usage.input_tokens = 0;
    assert_eq!(super::reported_tokens(&usage), None);
}

#[test]
fn native_reasoning_supplement_is_bounded_by_the_current_node_and_last_instruction() {
    let thought = message(
        "#1",
        item(json!({
            "type":"reasoning","summary":[], "encrypted_content": "x".repeat(2048)
        })),
    );
    let extra = thought.added_tokens();
    assert!(extra > 0);
    let mut ctx = context(vec![
        question("#1"),
        thought.clone(),
        ThreadItem::TableChange("change".into()),
        thought,
    ]);
    assert_eq!(ctx.reported_size(123, false, 0), 123 + extra);
    assert_eq!(ctx.reported_size(123, true, 0), 123);
    assert_eq!(ctx.reported_size(123, false, 2), 123);
    ctx.append(end("#1"));
    ctx.append(question("#2"));
    assert_eq!(ctx.reported_size(123, false, 0), 123);
}
