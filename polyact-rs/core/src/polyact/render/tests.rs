use super::super::context::SteerSource;
use super::super::context::ThreadItem;
use super::super::prompt::Reply;
use super::super::prompt::ReplyMark;
use super::super::state::Change;
use super::super::state::Event;
use super::super::state::Part;
use super::super::state::PlanItem;
use super::super::state::Quote;
use super::super::state::SendEntry;
use super::super::state::Settings;
use super::super::state::View;
use super::super::state::Wake;
use super::log_segment;
use super::node_text;
use super::plan_text;
use super::scheduler_input;
use super::scheduler_messages;
use super::state_table;
use super::summary;
use super::summary_event;
use super::table_changes_at;
use super::table_seen;
use super::tokens;
use serde_json::json;

mod budget;

fn settings() -> Settings {
    Settings {
        model: "example".into(),
        window: 60_000,
        ..Settings::default()
    }
}

fn user(id: &str, text: &str) -> Event {
    Event::User {
        id: id.into(),
        text: text.into(),
    }
}

fn answer(text: &str) -> Part {
    Part::Reply(Reply {
        mark: ReplyMark::Answer,
        text: text.into(),
        answers: vec![],
        attachments: vec![],
        reuse: None,
    })
}

fn commit(view: &mut View, events: Vec<Event>, text: &str) {
    let wake = Wake {
        id: view.next_wake(),
        events,
        parts: vec![answer(text)],
        settings: settings(),
        ..Wake::default()
    };
    view.apply(Change::Commit { wake });
}

fn dispatch() -> Wake {
    Wake {
        id: "S1".into(),
        events: vec![user("u1", "Move the repository.\nPreserve the API.")],
        parts: vec![
            Part::Reply(Reply {
                mark: ReplyMark::Intent,
                text: "Survey first.".into(),
                answers: vec![],
                attachments: vec![],
                reuse: None,
            }),
            Part::Action("sent #1 to new thread A: survey".into()),
            answer("Waiting for the survey."),
        ],
        sends: vec![SendEntry {
            node: "#1".into(),
            thread: "A".into(),
            title: "survey".into(),
            text: "Find all usages.".into(),
            steer: false,
            opens: Some("main".into()),
            images: Vec::new(),
        }],
        settings: settings(),
        ..Wake::default()
    }
}

fn start() -> View {
    let mut view = View::default();
    view.apply(Change::Commit { wake: dispatch() });
    view.apply(Change::Start {
        node: "#1".into(),
        settings: settings(),
        at_ms: 100,
        prefix: vec![],
    });
    view
}

fn response(value: serde_json::Value) -> ThreadItem {
    ThreadItem::Message {
        node: "#1".into(),
        item: serde_json::from_value(value).unwrap(),
        output_file: None,
        diagnostics: None,
    }
}

fn reply(text: &str) -> ThreadItem {
    response(
        json!({"type":"message","role":"assistant","content":[{"type":"output_text","text":text}]}),
    )
}

fn finish(view: &mut View, text: &str) {
    view.apply(Change::Items {
        at_ms: None,
        thread: "A".into(),
        items: vec![reply(text)],
    });
    view.apply(Change::Finish {
        node: "#1".into(),
        answer: Some(text.into()),
        failure: None,
        level3: "stored at end".into(),
        at_ms: 200,
    });
}

#[test]
fn tool_diagnostics_survive_replay_without_changing_mount_or_model_input() {
    use polyact_protocol::models::ToolDiagnostics;
    let call =
        response(json!({"type":"function_call","name":"wait","arguments":"{}","call_id":"c"}));
    let legacy = response(json!({
        "type":"function_call_output", "call_id":"c",
        "output":[
            {"type":"input_text","text":"Script completed · MCP 9 calls, 8 failed\nWall time 0.1 seconds\nOutput:\n"},
            {"type":"input_text","text":"private command text"}
        ]
    }));
    let make_view = |result| {
        let mut view = start();
        view.apply(Change::Items {
            at_ms: None,
            thread: "A".into(),
            items: vec![call.clone(), result],
        });
        finish(&mut view, "Finished.");
        view
    };
    let old_json = serde_json::to_value(&legacy).unwrap();
    assert!(old_json["message"].get("diagnostics").is_none());
    let old = make_view(serde_json::from_value(old_json).unwrap());
    let (_, tail) = scheduler_messages(&old, &old.wakeable(), 300, 60_000);
    assert!(tail.contains("8 nested tool errors"), "{tail}");
    let mut result = legacy;
    let ThreadItem::Message { diagnostics, .. } = &mut result else {
        unreachable!()
    };
    *diagnostics = Some(Box::new(ToolDiagnostics {
        mcp: 3,
        errors: 2,
        unspecified: 1,
        truncated: true,
        stderr: true,
    }));
    let encoded = serde_json::to_vec(&result).unwrap();
    let new = make_view(serde_json::from_slice(&encoded).unwrap());
    let (log, tail) = scheduler_messages(&new, &new.wakeable(), 300, 60_000);
    assert!(
        tail.contains("2 nested tool errors, 1 truncated, 1 with stderr"),
        "{tail}"
    );
    assert!(!log.contains("private command text") && !tail.contains("private command text"));
    let before = &old.threads["A"].context;
    let after = &new.threads["A"].context;
    assert_eq!(before.render(), after.render());
    assert_eq!(before.estimated_tokens(), after.estimated_tokens());
    for level in 1..=3 {
        assert_eq!(
            before.node_process("#1", level, None),
            after.node_process("#1", level, None)
        );
    }
    let (_, steps) = after.display_activity("#1", None);
    assert!(steps.iter().any(|step| matches!(step,
        polyact_protocol::protocol::PolyActActivity::Tool { output, .. }
            if output.starts_with("Tool diagnostics: 3 2 1 1\n"))));
}

#[test]
fn scheduler_sees_evidence_limits_without_adding_tool_text_to_the_log() {
    let mut view = start();
    let mut result = response(json!({
        "type":"function_call_output","call_id":"probe",
        "output":"Warning: truncated output (original token count: 5000)\nprivate tool payload"
    }));
    if let ThreadItem::Message {
        item: polyact_protocol::models::ResponseItem::FunctionCallOutput { output, .. },
        ..
    } = &mut result
    {
        output.success = Some(false);
    }
    view.apply(Change::Items {
        at_ms: None,
        thread:"A".into(),
        items:vec![response(json!({"type":"function_call","name":"exec_command","arguments":"{}","call_id":"probe"})),result],
    });
    finish(&mut view, "Partial results.");
    let (log, tail) = scheduler_messages(&view, &view.wakeable(), 300, 60_000);
    assert!(!log.contains("private tool payload") && !tail.contains("private tool payload"));
    assert!(
        tail.contains("1 marked failed, 0 nested tool errors, 1 truncated"),
        "{tail}"
    );
    assert!(tail.contains("last tool result was marked failed"));
    assert!(tail.contains("[to user u1]"));
}

#[test]
fn user_only_opening_is_the_exact_prefix_of_the_committed_wake() {
    let mut view = View::default();
    let first = dispatch();
    view.apply(Change::Input {
        event: first.events[0].clone(),
    });
    let (log, body) = scheduler_messages(&view, &first.events, 0, 60_000);
    assert_eq!(
        log,
        "[S1 · scheduler]\nThe user wrote (u1): Move the repository.\nPreserve the API."
    );
    assert!(body.starts_with("Nodes in progress: none\n\nPlan: none\n\nLog: 0 nodes"));
    assert_eq!(body.matches("u1  |  -  |  not answered").count(), 1);
    assert!(!body.contains("Preserve the API."));
    assert!(body.contains(
        "The user wrote (u1): the message is at the end of the log above, under [S1 · scheduler]."
    ));
    let size_at = body.find("Your context as this wake starts:").unwrap();
    let event_at = body
        .find("Events for the scheduler (wake S1, 1 event):")
        .unwrap();
    assert!(size_at < event_at);
    view.apply(Change::Commit { wake: first });
    assert_eq!(
        log_segment(&view, 0, None),
        format!(
            "{log}\n[intent] Survey first.\n- sent #1 to new thread A: survey\n[internal] Waiting for the survey."
        )
    );
}

#[test]
fn mixed_wake_judges_uncommitted_answers_outside_the_log_then_appends_once() {
    let mut view = start();
    finish(&mut view, "Two usages.");
    view.apply(Change::Input {
        event: user("u2", "Also check tests."),
    });
    view.apply(Change::Said {
        text: "Started.".into(),
    });
    let events = view.wakeable();
    let (log, tail) = scheduler_messages(&view, &events, 300, 60_000);
    assert!(!log.contains("Two usages."));
    assert!(!log.contains("[S2"));
    assert!(!log.contains("Also check tests."));
    assert!(tail.contains("Thread A answered #1. Judge it.\n[#1 · thread A]\nQuestion #1: Find all usages.\nAnswer #1: Two usages."));
    assert_eq!(tail.matches("Two usages.").count(), 1);
    assert!(tail.contains("The user wrote (u2):\nAlso check tests."));
    assert!(tail.contains(
        "An earlier attempt at this wake failed after it had already told the user: Started."
    ));
    assert!(tail.contains("[to user uN]"));
    assert!(!tail.contains("[to user u1 u2]"));
    assert!(tail.contains("[to user uN use #1]"));
    assert_eq!(
        scheduler_input(&view, &events, 300),
        format!("{log}\n\n{tail}")
    );
    view.apply(Change::Commit {
        wake: Wake {
            id: "S2".into(),
            events,
            parts: vec![Part::Reply(Reply {
                mark: ReplyMark::ToUser,
                text: "See #1.".into(),
                answers: vec!["u1".into(), "u2".into()],
                attachments: vec!["#1".into()],
                reuse: None,
            })],
            ..Wake::default()
        },
    });
    let appended = log_segment(&view, 1, None);
    assert!(appended.starts_with(
        "[#1 · thread A]\nQuestion #1: Find all usages.\nAnswer #1: Two usages.\n\n[S2 · scheduler]"
    ));
    assert!(appended.ends_with("[to user u1 u2 #1] See #1."));
    assert!(!log_segment(&view, 1, Some("A")).contains("Question #1:"));
    assert!(log_segment(&view, 1, Some("A")).starts_with("[S2 · scheduler]"));
    assert!(state_table(&view, None, 300).contains("u2  |  S2  |  answered in S2"));
}

#[test]
fn late_user_abandon_changes_mount_and_table_but_never_the_logged_bytes() {
    let mut view = start();
    finish(&mut view, "answer");
    let events = view.wakeable();
    commit(&mut view, events, "Noted.");
    let before = log_segment(&view, 0, None);
    let seen = table_seen(&view, "A");
    view.apply(view.abandoned_change("#1", "wrong file").unwrap());
    assert_eq!(log_segment(&view, 0, None), before);
    assert!(node_text(&view, "#1", true).contains("abandoned: wrong file"));
    assert!(!node_text(&view, "#1", false).contains("abandoned"));
    let delta = table_changes_at(&view, &seen, "A", 54000).unwrap();
    assert!(delta.contains("abandoned: wrong file"));
    assert!(delta.contains("Closed (given no further question): thread A (you)"));
    let events = view.wakeable();
    commit(&mut view, events, "Redo it.");
    let now = log_segment(&view, 0, None);
    assert!(now.starts_with(&before));
    assert!(now.contains("The user abandoned #1: wrong file"));
}

#[test]
fn abandonment_at_judgement_is_part_of_the_log() {
    let mut view = start();
    finish(&mut view, "check me");
    let events = view.wakeable();
    view.apply(Change::Commit {
        wake: Wake {
            id: "S2".into(),
            events,
            marks: vec![("#1".into(), "wrong".into())],
            ..Wake::default()
        },
    });
    assert!(log_segment(&view, 1, None).starts_with("[#1 · thread A · abandoned: wrong]"));
}

#[test]
fn running_summary_preserves_intermediate_replies_and_steers_without_private_content() {
    let mut view = start();
    view.apply(Change::Items {at_ms:None,thread:"A".into(), items:vec![
        ThreadItem::Steer {node:"#1".into(),source:SteerSource::Scheduler,text:"Keep v1.".into()},
        ThreadItem::Steer {node:"#1".into(),source:SteerSource::Harness,text:"private reminder".into()},
        response(json!({"type":"reasoning","summary":[],"encrypted_content":"private reasoning"})),
        reply("Checking."),
        response(json!({"type":"function_call","name":"exec_command","arguments":json!({"cmd":"cargo test\nprivate command"}).to_string(),"call_id":"a"})),
        response(json!({"type":"function_call_output","call_id":"a","output":"private result"})),
    ]});
    let (_, tail) = scheduler_messages(
        &view,
        &[Event::Goal {
            text: "finish".into(),
        }],
        120_100,
        60_000,
    );
    assert!(tail.starts_with("Nodes in progress:\n\n[#1 · thread A · running]"));
    assert!(tail.contains("(no reply before this steer)\nSteer from the scheduler: Keep v1.\nReply: Checking.\nLatest call: exec_command: cargo test"));
    assert!(!tail.contains("private"));
    assert!(tail.contains("running, quiet for 2 min"));
    assert!(tail.contains("#1(1)  |  1 / 1  |  main"));
    finish(&mut view, "Checking.");
    let text = node_text(&view, "#1", true);
    assert_eq!(text.matches("Checking.").count(), 2);
    assert!(!text.contains("Latest call"));
    assert!(text.ends_with("Reply: Checking.\nAnswer #1: Checking."));
}

#[test]
fn worker_activity_replays_messages_and_parallel_tools_without_changing_start_time() {
    let mut view = start();
    let record = |view: &mut View, at_ms, items| {
        let row = Change::Items {
            thread: "A".into(),
            at_ms: Some(at_ms),
            items,
        };
        let bytes = serde_json::to_vec(&row).unwrap();
        view.apply(serde_json::from_slice(&bytes).unwrap());
    };
    record(&mut view, 180_000, vec![reply("Still checking.")]);
    assert!(state_table(&view, None, 192_000).contains("running, last activity 12s ago"));
    record(
        &mut view,
        200_000,
        vec![response(json!({
            "type":"function_call","name":"lookup","arguments":"{}","call_id":"a"
        }))],
    );
    record(
        &mut view,
        210_000,
        vec![response(json!({
            "type":"custom_tool_call","name":"exec","input":"private script","call_id":"a"
        }))],
    );
    assert_eq!(view.threads["A"].last_active_ms, 210_000);
    assert!(state_table(&view, None, 215_000).contains("waiting for lookup 15s (+1 more)"));
    let summary = node_text(&view, "#1", false);
    assert!(summary.ends_with("Latest call: exec"));
    assert!(!summary.contains("private"));
    record(
        &mut view,
        220_000,
        vec![response(json!({
            "type":"function_call_output","call_id":"a","output":"private result"
        }))],
    );
    record(
        &mut view,
        230_000,
        vec![response(json!({
            "type":"function_call","name":"lookup","arguments":"{}","call_id":"b"
        }))],
    );
    record(
        &mut view,
        330_000,
        vec![response(json!({
            "type":"function_call_output","call_id":"b","output":"private result"
        }))],
    );
    let text = scheduler_input(
        &view,
        &[Event::Goal {
            text: "check".into(),
        }],
        390_000,
    );
    assert!(text.contains("running, waiting for exec 3 min"), "{text}");
    assert!(!text.contains("private"));
    assert!(!text.contains("quiet for"));
    record(
        &mut view,
        391_000,
        vec![response(json!({
            "type":"custom_tool_call_output","call_id":"a","output":"private output"
        }))],
    );
    assert!(state_table(&view, None, 395_000).contains("running, last activity 4s ago"));
    assert!(state_table(&view, None, 512_000).contains("running, quiet for 2 min"));
    assert_eq!(view.nodes["#1"].at_ms, 100);
}

#[test]
fn worker_activity_legacy_rows_and_context_changes_never_invent_timestamps() {
    let mut view = start();
    let call = response(json!({
        "type":"custom_tool_call","name":"exec","input":"private script","call_id":"x"
    }));
    view.apply(
        serde_json::from_value(json!({
            "op":"items", "thread":"A", "items":[call]
        }))
        .unwrap(),
    );
    let text = scheduler_input(
        &view,
        &[Event::Goal {
            text: "check".into(),
        }],
        900_000,
    );
    assert!(text.contains("Latest call: exec"));
    assert!(text.contains("running, waiting for exec  |"), "{text}");
    assert!(!text.contains("private"));
    view.apply(Change::Items {
        at_ms: Some(900_000),
        thread: "A".into(),
        items: vec![ThreadItem::TableChange("new state".into())],
    });
    assert_eq!(view.threads["A"].last_active_ms, 100);
    finish(&mut view, "Stopped.");
    assert!(view.threads["A"].pending_tools.oldest().is_none());
    assert!(!state_table(&view, None, 900_000).contains("waiting for exec"));
}

#[test]
fn plan_and_queue_use_their_own_labels_without_exposing_uncommitted_actions() {
    let mut view = View::default();
    let mut wake = dispatch();
    wake.plan = Some(
        ["pending", "in_progress", "completed"]
            .iter()
            .map(|s| PlanItem {
                status: (*s).into(),
                text: "part".into(),
            })
            .collect(),
    );
    view.apply(Change::Commit { wake });
    assert_eq!(
        plan_text(&view),
        "Plan (as of S1; [>] in progress, [x] done):\n[ ] part\n[>] part\n[x] part"
    );
    let table = state_table(&view, Some("A"), 1);
    assert!(table.contains("#1  |  A  |  queued  |  -  |  -  |  -  |  survey"));
    assert!(table.contains("A (you)  |  queued"));
    assert!(!table.contains("pending"));
    let seen = table_seen(&view, "A");
    view.apply(Change::Cancel { node: "#1".into() });
    let delta = table_changes_at(&view, &seen, "A", 54000).unwrap();
    assert!(delta.contains("#1  |  A  |  cancelled"));
    assert!(!log_segment(&view, 0, None).contains("[#1 · thread"));
}

#[test]
fn table_deltas_track_quarters_without_scheduling_an_extra_request() {
    let mut view = start();
    view.workspace_notes
        .push("Workspaces not in use: w1 (has unmerged changes)".into());
    view.background
        .push("Background commands still running: A job 4".into());
    let before = table_seen(&view, "A");
    view.apply(Change::Usage {
        thread: "A".into(),
        used: 99,
        limit: 400,
    });
    assert_eq!(table_changes_at(&view, &before, "A", 320), None);
    view.apply(Change::Usage {
        thread: "A".into(),
        used: 100,
        limit: 400,
    });
    assert_eq!(
        table_changes_at(&view, &before, "A", 320).as_deref(),
        Some(
            "Your context now: 100 / 400 (25% of the window). Shortening is checked at 320 tokens using reported usage plus estimated additions when available."
        )
    );
    let table = state_table(&view, Some("A"), 0);
    assert!(table.contains("example / 60.0K  |  100 / 400 (25%)"));
    assert!(table.ends_with("Workspaces not in use: w1 (has unmerged changes)\nBackground commands still running: A job 4"));
    assert!(table_changes_at(&view, &table_seen(&view, "A"), "A", 320).is_none());
}

#[test]
fn summary_quotes_newest_first_with_a_one_fifth_budget_then_restores_chronology() {
    let mut view = View::default();
    for (id, len, letter) in [("u1", 1000, "a"), ("u2", 1000, "b"), ("u3", 300, "c")] {
        commit(&mut view, vec![user(id, &letter.repeat(len))], "Noted.");
    }
    let size = tokens(&log_segment(&view, 0, None));
    assert!(summary_event(&view, 3 * size).is_none());
    assert!(summary_event(&view, 3 * size - 1).is_some());
    let event = summary_event(&view, 1500).unwrap();
    let Event::LogFull {
        nodes,
        earlier,
        said,
        ..
    } = &event
    else {
        panic!("expected a summary")
    };
    assert_eq!(nodes, &["S1", "S2", "S3"]);
    assert!(earlier.is_none());
    assert_eq!(
        said,
        &[
            Quote {
                id: Some("u2".into()),
                node: "S2".into(),
                thread: None,
                text: "b".repeat(900),
                cut: true
            },
            Quote {
                id: Some("u3".into()),
                node: "S3".into(),
                thread: None,
                text: "c".repeat(300),
                cut: false
            },
        ]
    );
    let question = summary::text(&event, true);
    assert!(question.contains("send, mark and update_plan are refused"));
    assert!(question.contains("[u2, S2]"));
    assert!(question.contains("Mark it [internal]"));
    assert!(question.contains("[cut here; mount S2 for the whole message]"));
    let logged = summary::text(&event, false);
    assert!(!logged.contains("Write it for a reader"));
    assert!(logged.contains("stands for S1 to S3"));
}

#[test]
fn summary_restarts_the_visible_log_and_does_not_requote_its_own_copy() {
    let mut view = start();
    view.apply(Change::Items {
        at_ms: None,
        thread: "A".into(),
        items: vec![ThreadItem::Steer {
            node: "#1".into(),
            source: SteerSource::User,
            text: "Keep v1".into(),
        }],
    });
    finish(&mut view, &"R".repeat(4000));
    let events = view.wakeable();
    commit(&mut view, events, "Done.");
    let summary = summary_event(&view, 1500).unwrap();
    commit(&mut view, vec![summary], "Summary.");
    assert!(summary_event(&view, 10).is_none());
    let log = log_segment(&view, 0, None);
    assert!(log.starts_with("[S3 · scheduler]\nThe log had grown"));
    assert!(log.contains("[#1, said to thread A] Keep v1"));
    assert!(!log.contains(&"R".repeat(100)));
    let table = state_table(&view, None, 0);
    assert!(table.contains("starts with the summary S3, which replaces #1, S1 to S2"));
    assert!(table.contains("#1  |  A  |  merged, compacted"));
    commit(&mut view, vec![user("u2", "More")], &"D".repeat(5000));
    let event = summary_event(&view, 1500).unwrap();
    let Event::LogFull {
        nodes,
        earlier,
        said,
        ..
    } = &event
    else {
        panic!("expected another summary")
    };
    assert_eq!(nodes, &["S3", "S4"]);
    assert_eq!(earlier.as_deref(), Some("S3"));
    assert_eq!(
        said.iter().map(|q| q.text.as_str()).collect::<Vec<_>>(),
        ["Move the repository.\nPreserve the API.", "Keep v1", "More"]
    );
    assert!(summary::text(&event, true).contains("S3 is an earlier summary"));
}

#[test]
fn title_and_quote_budget_never_split_unicode() {
    let mut view = View::default();
    commit(
        &mut view,
        vec![user(
            "u1",
            &format!("abc😃{}\nsecond line", "x".repeat(120)),
        )],
        "ok",
    );
    let Event::LogFull { said, .. } = summary_event(&view, 5).unwrap() else {
        panic!("expected summary")
    };
    assert_eq!(said[0].text, "abc");
    assert!(said[0].cut);
    let table = state_table(&view, None, 0);
    assert!(!table.contains("second line"));
    assert!(table.contains("..."));
    assert_eq!(
        summary::ranges(&[
            "S4".into(),
            "#5".into(),
            "#1".into(),
            "#2".into(),
            "S1".into(),
            "S2".into()
        ]),
        "#1 to #2, #5, S1 to S2, S4"
    );
}

#[test]
fn failed_node_reaches_the_wake_without_counting_as_an_answer() {
    let mut view = start();
    view.apply(Change::Finish {
        node: "#1".into(),
        answer: None,
        failure: Some("offline".into()),
        level3: String::new(),
        at_ms: 900,
    });
    let text = scheduler_input(&view, &view.wakeable(), 1000);
    assert!(text.contains("Thread A could not continue #1: offline\n[#1 · thread A]"));
    assert!(text.contains("No answer #1: failed (offline)."));
    assert!(!text.contains("Judge it."));
}

#[test]
fn native_log_and_summary_use_utf8_for_chinese_english_and_code() {
    for body in [
        "中文过程与结果🙂",
        "answer followed by another question",
        r#"fn f() { print!("a\nb"); }"#,
    ] {
        let mut v = View::default();
        commit(&mut v, vec![user("u1", &body.repeat(200))], "ok");
        let log = log_segment(&v, 0, None);
        let expected = polyact_utils_string::approx_token_count(&log);
        assert_eq!(tokens(&log), expected);
        assert!(summary_event(&v, expected * 3).is_none());
        let window = expected * 3 - 1;
        let Some(Event::LogFull { tokens, said, .. }) = summary_event(&v, window) else {
            panic!("expected summary")
        };
        assert_eq!(tokens, expected);
        assert_eq!(said.len(), 1);
        assert!(said[0].cut);
        assert!(said[0].text.len() <= window * 4 / 5);
        assert!(body.repeat(200).starts_with(&said[0].text));
    }
}

#[test]
fn native_worker_usage_replaces_the_prefix_then_adds_only_new_items() {
    let mut view = start();
    let log = log_segment(&view, 0, None);
    let usage = |used| Change::Usage {
        thread: "A".into(),
        used,
        limit: 60_000,
    };
    let items = |item| Change::Items {
        thread: "A".into(),
        at_ms: None,
        items: vec![item],
    };
    view.apply(items(response(
        json!({"type":"function_call","name":"read","call_id":"x","arguments":"{}"}),
    )));
    view.apply(usage(1234));
    let output = response(json!({"type":"function_call_output","call_id":"x","output":"中文\n😃"}));
    let ThreadItem::Message { item, .. } = &output else {
        unreachable!()
    };
    let delta = crate::context_manager::estimate_item_token_count(item) as usize;
    view.apply(items(output));
    assert_eq!(view.threads["A"].used, 1234 + delta);
    assert_eq!(log_segment(&view, 0, None), log);
    view.apply(usage(1244));
    assert_eq!(view.threads["A"].used, 1244);
    view.apply(items(ThreadItem::TableChange("工具结果".into())));
    assert_eq!(view.threads["A"].used, 1247);
    assert_eq!(view.total_tokens, 0);
}
