use super::*;
use crate::client_common::Prompt;
use crate::polyact::context::ThreadContext;
use crate::polyact::context::user_text;
use crate::polyact::render;
use crate::polyact::state::UserMessage;

fn measured(prompt: &Prompt) -> usize {
    let bytes = serde_json::to_vec(&(
        &prompt.base_instructions.text,
        &prompt.tools,
        &prompt.output_schema,
        &prompt.input,
    ))
    .unwrap();
    render::budget::estimate(&bytes)
}

fn long_history(count: usize) -> View {
    let mut view = View::default();
    for i in 1..=count {
        let wake = Wake {
            id: format!("S{i}"),
            events: vec![user(&format!("u{i}"), "x")],
            settings: settings(),
            parts: vec![answer("done")],
            ..Wake::default()
        };
        view.users.push(UserMessage {
            id: format!("u{i}"),
            node: wake.id.clone(),
            text: "x".into(),
            answered_in: Some(wake.id.clone()),
            inherited: false,
        });
        view.log.push(wake.id.clone());
        view.wakes.insert(wake.id.clone(), wake);
    }
    view.summary = Some(count - 1);
    view
}

fn prepare(view: &View, window: usize) -> (Prompt, ThreadContext, render::SchedulerBudget) {
    let (log, tail, budget) = render::scheduler_request(view, &view.wakeable(), 1, window);
    let mut context = ThreadContext::new(view.next_wake());
    assert!(!log.is_empty());
    context.append(ThreadItem::Log {
        text: log,
        up_to: view.log.len(),
    });
    context.append(ThreadItem::Question {
        node: view.next_wake(),
        text: tail,
    });
    let mut prompt = Prompt::default();
    prompt.base_instructions.text = "scheduler".repeat(100);
    prompt.tools = vec![polyact_tools::create_get_goal_tool()].into();
    prompt.input = context.render();
    crate::polyact::instructions::apply(
        &mut prompt.input,
        "project",
        "role",
        vec![user_text("dynamic instructions")],
        1,
    );
    (prompt, context, budget)
}

#[test]
fn current_thread_slots_survive_shortening_and_never_enter_the_shared_log() {
    let mut view = long_history(5000);
    view.queue.extend(["#10001".into(), "#10002".into()]);
    for (occupied, limit) in [(0, 8), (2, 3), (3, 3)] {
        view.thread_slots = Some(crate::polyact::state::ThreadSlots { occupied, limit });
        let (log, tail, _) = render::scheduler_request(&view, &view.wakeable(), 1, 8192);
        assert!(!log.contains("Thread concurrency"));
        assert!(tail.contains(&format!(
            "{occupied} of {limit} slots occupied, {} free, 2 questions queued",
            limit - occupied
        )));
        assert!(tail.contains("State table abbreviated"));
    }
}

#[test]
fn pi_window_switch_retains_overflowing_summary_and_the_pending_question() {
    let mut view = long_history(1200);
    view.summary = None;
    let question = user("u1201", "Keep the original user request intact.");
    view.pending.push_back(question.clone());
    let window = |model: &str| {
        polyact_models_manager::model_info::model_info_from_slug(model)
            .usable_context_window()
            .unwrap() as usize
    };
    let large = window("pi/deepseek/deepseek-flash");
    let small = window("pi/vercel-ai-gateway/spacexai/grok-voice-3.0");
    assert!(summary_event(&view, large).is_none());
    let summary = summary_event(&view, small).unwrap();
    view.pending.push_back(summary.clone());
    assert_eq!(view.wakeable(), [summary.clone()]);
    let before = view.pending.clone();
    let fit = |view: &View, window| {
        let (mut prompt, mut context, mut budget) = prepare(view, window);
        render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, usize::MAX)?;
        Ok::<_, std::io::Error>(serde_json::to_string(&prompt.input).unwrap())
    };
    let error = fit(&view, small).unwrap_err();
    assert!(error.to_string().contains("Pending events were retained"));
    assert_eq!(view.pending, before);
    assert!(fit(&view, large).unwrap().contains("S1200"));
    commit(&mut view, vec![summary], "Preserve the task.");
    assert_eq!(view.wakeable(), [question]);
    let body = fit(&view, small).unwrap();
    assert!(body.contains("Keep the original user request intact."));
    assert!(body.contains("Preserve the task."));
    assert!(node_text(&view, "S900", true).contains("u900"));
}

#[test]
fn five_thousand_archived_rows_fit_without_losing_events_or_changing_the_log() {
    let mut view = long_history(5000);
    view.pending
        .push_back(user("u5001", "Retain this query. 🤔"));
    view.pending.push_back(Event::Notice {
        text: "do not lose the second event".into(),
    });
    view.prior_replies.push("already delivered".into());
    let before = view.pending.clone();
    for window in [8192, 128_000] {
        let (mut prompt, mut context, mut budget) = prepare(&view, window);
        let prefix = prompt.input[..4].to_vec();
        render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, usize::MAX).unwrap();
        assert_eq!(prompt.input[..4], prefix);
        assert_eq!(view.pending, before);
        assert!(measured(&prompt) < window);
        let body = serde_json::to_string(&prompt.input).unwrap();
        for text in [
            "S5000",
            "S1 … S5000",
            "State table abbreviated",
            "Mount",
            "Retain this query. 🤔",
            "do not lose the second event",
            "already delivered",
        ] {
            assert!(body.contains(text), "{text} missing");
        }
        assert!(!body.contains("S1234  |"));
        assert!(render::node_text(&view, "S1234", true).contains("u1234"));
        assert!(
            render::state_table_at(&view, Some("A"), 1, window).contains("State table abbreviated")
        );
    }
}

#[test]
fn normal_request_keeps_exact_projection_and_later_dynamic_growth_only_shrinks_the_index() {
    let mut view = long_history(180);
    view.pending.push_back(user("u181", "keep me"));
    let (mut prompt, mut context, mut budget) = prepare(&view, 32_000);
    let normal = prompt.input.clone();
    assert!(serde_json::to_string(&normal).unwrap().contains("S12  |"));
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, usize::MAX).unwrap();
    assert_eq!(normal, prompt.input);
    assert_eq!(budget.used(&context), measured(&prompt));
    let extra = 32_000 - measured(&prompt) + 1200;
    prompt.input[3] = user_text("d".repeat(3 * extra));
    let prefix = prompt.input[..4].to_vec();
    assert!(measured(&prompt) > 32_000);
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, usize::MAX).unwrap();
    assert!(measured(&prompt) < 32_000);
    assert_eq!(prompt.input[..4], prefix);
    let compact = prompt.input[4].clone();
    prompt.input[3] = user_text("dynamic");
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, usize::MAX).unwrap();
    assert_eq!(compact, prompt.input[4]);
    assert_eq!(context.render()[1], compact);
}

#[test]
fn an_old_tool_batch_can_be_lowered_without_hiding_the_current_result() {
    let mut view = long_history(3);
    view.pending.push_back(user("u4", "Read both files."));
    let (mut prompt, mut context, mut budget) = prepare(&view, 16_000);
    let prefix = prompt.input[..4].to_vec();
    for (id, word) in [("first", "old"), ("second", "new")] {
        let call =
            response(json!({"type":"function_call","name":"read","arguments":"{}","call_id":id}));
        let mut result = response(
            json!({"type":"function_call_output","call_id":id,"output":word.repeat(9000)}),
        );
        if let ThreadItem::Message { output_file, .. } = &mut result {
            *output_file = Some(format!("/outputs/{id}.txt"));
        }
        context.append(call);
        context.append(result);
        prompt.input.truncate(4);
        prompt.input.extend(
            context
                .scheduler_projection(budget.masked_before)
                .into_iter()
                .skip(1),
        );
        render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, usize::MAX).unwrap();
        assert_eq!(prompt.input[..4], prefix);
    }
    let body = serde_json::to_string(&prompt.input).unwrap();
    assert!(body.contains("/outputs/first.txt"));
    assert!(!body.contains("oldold"));
    assert!(body.contains("newnew"));
    assert_eq!(budget.used(&context), measured(&prompt));
    assert_eq!(body.matches("function_call_output").count(), 2);
    assert!(
        serde_json::to_string(&context.render())
            .unwrap()
            .contains("oldold")
    );
}

#[test]
fn irreducible_event_batch_is_not_truncated_or_consumed() {
    let mut view = long_history(3);
    let text = "Important message".repeat(8000);
    view.pending.push_back(user("u4", &text));
    let (mut prompt, mut context, mut budget) = prepare(&view, 8192);
    assert!(render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, usize::MAX).is_err());
    assert!(
        serde_json::to_string(&prompt.input)
            .unwrap()
            .contains(&text)
    );
    assert!(matches!(view.pending.front(),Some(Event::User{text:saved,..}) if saved==&text));
}

#[test]
fn pipe_heavy_user_input_survives_byte_overestimate_and_soft_compaction() {
    let mut view = long_history(3);
    let text = "|".repeat(6500);
    view.pending.push_back(user("u4", &text));
    let (mut prompt, mut context, mut budget) = prepare(&view, 8192);
    let log = prompt.input[2].clone();
    assert!(measured(&prompt) > 8192);
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 3000).unwrap();
    assert!(measured(&prompt) > 8192);
    assert_eq!(prompt.input[2], log);
    assert!(
        serde_json::to_string(&prompt.input)
            .unwrap()
            .contains(&text)
    );
    assert!(
        matches!(view.pending.front(), Some(Event::User { text: saved, .. }) if saved == &text)
    );
}

#[test]
fn model_compaction_limit_reduces_optional_rows_but_cannot_reject_an_event() {
    let mut view = long_history(180);
    view.pending.push_back(user("u181", "preserve this event"));
    let (mut prompt, mut context, mut budget) = prepare(&view, 32_000);
    let original = measured(&prompt);
    assert!(original < 31_744);
    let prefix = prompt.input[..4].to_vec();
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 128).unwrap();
    assert_eq!(prompt.input[..4], prefix);
    assert!(measured(&prompt) < original);
    assert!(measured(&prompt) > 128);
    let serialized = serde_json::to_string(&prompt.input).unwrap();
    assert!(serialized.contains("State table abbreviated"));
    assert!(serialized.contains("preserve this event"));
}

#[test]
fn long_pending_arguments_are_charged_once_without_putting_an_orphan_call_on_the_wire() {
    for tool in ["mount", "read"] {
        let mut view = long_history(3);
        view.pending.push_back(user("u4", "inspect these nodes"));
        let (mut prompt, mut context, mut budget) = prepare(&view, 8192);
        let extra = 5600usize.saturating_sub(measured(&prompt));
        prompt.input[3] = user_text("x".repeat(3 * extra));
        render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 8192).unwrap();
        let before = budget.used(&context);
        let original = context.scheduler_input(0, 0);
        let arguments = if tool == "mount" {
            json!({"nodes": vec!["#1"; 450], "level": 1}).to_string()
        } else {
            json!({"path": format!("outputs/{}.txt", "x".repeat(3000))}).to_string()
        };
        context.append(response(json!({
            "type":"function_call", "name":tool, "arguments":arguments, "call_id":"long",
        })));
        assert_eq!(context.scheduler_input(0, 0), original);
        assert!(budget.used(&context) >= before + arguments.len() / 3);
        let text = "a".repeat(5300);
        let bounded = if tool == "mount" {
            let (result, complete) = budget.limit_mount(&context, text);
            assert!(!complete);
            result
        } else {
            budget.limit_read(&context, text)
        };
        assert!(bounded.contains("[cut here"));
        context.append(response(json!({
            "type":"function_call_output", "call_id":"long", "output":bounded,
        })));
        assert_eq!(
            context.budget_projection(0),
            context.scheduler_projection(0)
        );
        prompt.input.truncate(4);
        prompt
            .input
            .extend(context.scheduler_projection(0).into_iter().skip(1));
        assert!(measured(&prompt) <= 8192 - 256);
        assert!(budget.used(&context).abs_diff(measured(&prompt)) <= 1);
        render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 8192).unwrap();
    }
}

#[test]
fn an_overfull_pending_call_leaves_the_scheduler_cursor_untouched() {
    use crate::polyact::mounts::Mounts;
    let view = start();
    let (mut prompt, mut context, mut budget) = prepare(&long_history(3), 8192);
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 8192).unwrap();
    let before = context.clone();
    context.append(response(json!({
        "type":"function_call", "name":"mount", "call_id":"long",
        "arguments":json!({"nodes": vec!["#1"; 8000], "level": 1}).to_string(),
    })));
    let mut mounts = Mounts::default();
    let args = json!({"nodes":["#1"], "level":1});
    let read = |mounts: &mut Mounts, context: &ThreadContext| {
        mounts
            .read_with(&view, "S4", &args, |text| budget.limit_mount(context, text))
            .unwrap()
    };
    assert!(read(&mut mounts, &context).is_empty());
    assert!(read(&mut mounts, &before).contains("Question #1"));
    assert!(read(&mut mounts, &before).contains("(nothing new)"));
}

#[test]
fn mount_and_read_include_escaped_output_and_cut_notice_in_the_next_request() {
    for tool in ["mount", "read"] {
        for text in ["a".repeat(8000), "中|🙂\n\\\"".repeat(2000)] {
            let mut view = long_history(3);
            view.pending.push_back(user("u4", "inspect the result"));
            let (mut prompt, mut context, mut budget) = prepare(&view, 8192);
            let extra = 6000usize.saturating_sub(measured(&prompt));
            prompt.input[3] = user_text("x".repeat(3 * extra));
            render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 8192).unwrap();
            let call_id = "call".repeat(40);
            context.append(response(json!({
                "type":"function_call", "name":tool, "arguments":"{}", "call_id":call_id,
            })));
            let bounded = if tool == "mount" {
                let (bounded, complete) = budget.limit_mount(&context, text);
                assert!(!complete);
                assert!(bounded.len() <= 8192 * 8 / 5);
                bounded
            } else {
                budget.limit_read(&context, text)
            };
            assert!(bounded.contains("[cut here"));
            context.append(response(json!({
                "type":"function_call_output", "call_id":call_id, "output":bounded,
            })));
            prompt.input.truncate(4);
            prompt.input.extend(
                context
                    .scheduler_projection(budget.masked_before)
                    .into_iter()
                    .skip(1),
            );
            assert!(measured(&prompt) <= 8192 - 256);
            render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 8192).unwrap();
            assert!(
                serde_json::to_string(&prompt.input)
                    .unwrap()
                    .contains("[cut here")
            );
        }
    }
}

#[test]
fn scheduler_mount_cut_never_advances_any_cursor_and_full_retry_preserves_text() {
    use crate::polyact::mounts::Mounts;
    let mut view = start();
    let text = "mount-test|🙂".repeat(4000);
    view.apply(Change::Items {
        at_ms: None,
        thread: "A".into(),
        items: vec![reply(&text)],
    });
    let mut mounts = Mounts::default();
    let args = json!({"nodes":["#1"],"level":1});
    let (mut prompt, mut context, mut budget) = prepare(&long_history(3), 8192);
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 8192).unwrap();
    let cut = mounts
        .read_with(&view, "S4", &args, |text| {
            budget.limit_mount(&context, text)
        })
        .unwrap();
    assert!(cut.contains("[cut here"));
    assert!(cut.len() <= 8192 * 8 / 5);
    assert!(render::budget::estimate(&serde_json::to_vec(&cut).unwrap()) <= 8192 * 2 / 5);
    let (mut prompt, mut context, mut budget) = prepare(&long_history(3), 512_000);
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 512_000).unwrap();
    let complete = mounts
        .read_with(&view, "S4", &args, |text| {
            budget.limit_mount(&context, text)
        })
        .unwrap();
    assert!(complete.contains(&text));
    let delta = mounts
        .read_with(&view, "S4", &args, |text| {
            budget.limit_mount(&context, text)
        })
        .unwrap();
    assert!(!delta.contains(&text));
}

#[test]
fn search_size_tracks_the_textual_projection_including_its_actual_path() {
    let mut view = start();
    let item = serde_json::from_value(json!({
        "type":"tool_search_output","call_id":"s","execution":"client","status":"completed",
        "tools":[{"name":"lookup","description":"spec".repeat(5000)}]
    }))
    .unwrap();
    let file = format!("/process/{}/result.txt", "a".repeat(512));
    let (_, masked) =
        crate::polyact::context::search_output("#1", &item, Some(&file), "A").unwrap();
    let before = render::Transcript::new(&view).facts("#1").unwrap().sizes();
    view.apply(Change::Items {
        at_ms: None,
        thread: "A".into(),
        items: vec![ThreadItem::Message {
            node: "#1".into(),
            item,
            output_file: Some(file),
            diagnostics: None,
        }],
    });
    let after = render::Transcript::new(&view).facts("#1").unwrap().sizes();
    assert!(after.0 > before.0 + 4000);
    assert!((after.1 - before.1).abs_diff(tokens(&masked.unwrap())) <= 1);
}

#[test]
fn native_scheduler_baseline_includes_the_pending_call_but_not_its_result() {
    let mut view = long_history(3);
    view.pending.push_back(user("u4", "inspect"));
    let (mut prompt, mut context, mut budget) = prepare(&view, 8192);
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 8192).unwrap();
    context.append(response(
        json!({"type":"function_call","name":"mount","arguments":"{}","call_id":"x"}),
    ));
    budget.record_usage(&context, 1234, true);
    assert_eq!(budget.used(&context), 1234);
    let result = response(json!({"type":"function_call_output","call_id":"x","output":"结果"}));
    let extra = result.added_tokens();
    context.append(result);
    assert_eq!(budget.used(&context), 1234 + extra);
    budget.record_usage(&context, 1244, true);
    assert_eq!(budget.used(&context), 1244);
    prompt.input.truncate(4);
    prompt
        .input
        .extend(context.scheduler_projection(0).into_iter().skip(1));
    render::fit_scheduler(&mut prompt, &mut context, &mut budget, 4, 8192).unwrap();
    assert!(budget.used(&context).abs_diff(measured(&prompt)) <= 1);
}
