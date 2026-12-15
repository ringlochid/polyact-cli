use super::Reply;
use super::ReplyMark;
use super::ReplyMark::Answer;
use super::ReplyMark::Intent;
use super::ReplyMark::Judgement;
use super::ReplyMark::ToUser;
use super::parse_marked_replies;
use super::scheduler_prompt;
use super::thread_prompt;
use pretty_assertions::assert_eq;
use serde_json::json;

fn reply(mark: ReplyMark, text: &str, answers: &[&str]) -> Reply {
    Reply {
        mark,
        text: text.to_owned(),
        answers: answers.iter().map(|id| (*id).to_owned()).collect(),
        attachments: Vec::new(),
        reuse: None,
    }
}

// The six examples in the experiment's marks.test.ts.
#[test]
fn splits_at_marks_starting_a_line() {
    let text = "[judgement] #1 is fine.\nIt passed the tests.\n[intent] Next: the docs.\n  [To User] Half done.";
    assert_eq!(
        parse_marked_replies(text, Answer),
        vec![
            reply(Judgement, "#1 is fine.\nIt passed the tests.", &[]),
            reply(Intent, "Next: the docs.", &[]),
            reply(ToUser, "Half done.", &[]),
        ]
    );
}

#[test]
fn unmarked_prefix_uses_the_callers_default() {
    assert_eq!(
        parse_marked_replies("Looking at it.\n[answer] Sent #2.", Intent),
        vec![
            reply(Intent, "Looking at it.", &[]),
            reply(Answer, "Sent #2.", &[]),
        ]
    );
}

#[test]
fn accepts_spelling_variants() {
    let text = "[ judgement ] Fine.\n[Judgment] Also fine.\n[to-user] Done.";
    assert_eq!(
        parse_marked_replies(text, Answer),
        vec![
            reply(Judgement, "Fine.", &[]),
            reply(Judgement, "Also fine.", &[]),
            reply(ToUser, "Done.", &[]),
        ]
    );
}

#[test]
fn reads_message_ids_and_resets_them_at_the_next_mark() {
    let text = "[to user u2] Task two is done, see #4.\n[To User: u3, U5] Both are in #6.\n[to user] Still working.";
    assert_eq!(
        parse_marked_replies(text, Answer),
        vec![
            reply(ToUser, "Task two is done, see #4.", &["u2"]),
            reply(ToUser, "Both are in #6.", &["u3", "u5"]),
            reply(ToUser, "Still working.", &[]),
        ]
    );
}

#[test]
fn literal_marks_in_code_do_not_split_a_message() {
    for example in [
        "````md\n[to user u3] not a message\n```\n[answer] literal\n````",
        "~~~\r\n[intent] example\r\n~~~~",
        "- ```text\n  [answer] literal\n  ```",
        "1. ~~~\n   [to user u4] literal\n   ~~~",
        "  - + ```\n      [intent] literal\n      ```",
        "* ```\n  [answer] literal",
        "    [answer] indented\n\t[to user] literal",
        "\\[to user u2] escaped",
    ] {
        let body = format!("Sample:\n{example}\nend.");
        assert_eq!(
            parse_marked_replies(&format!("[to user u1] {body}\n[answer] done"), Intent),
            vec![reply(ToUser, &body, &["u1"]), reply(Answer, "done", &[])]
        );
    }
}

#[test]
fn only_to_user_can_have_ids() {
    assert_eq!(
        parse_marked_replies("[answer u2] Sent #2.", Intent),
        vec![reply(Intent, "[answer u2] Sent #2.", &[])]
    );
}

#[test]
fn ignores_inline_marks_and_drops_empty_replies() {
    assert_eq!(
        parse_marked_replies("The node said [answer] twice.\n[intent]\n", Answer),
        vec![reply(Answer, "The node said [answer] twice.", &[])]
    );
}

#[test]
fn handles_multibyte_bodies_and_crlf_without_rewriting_interior_whitespace() {
    let text = "\u{feff}[to_user: U2, u2]\t完成\r\n继续。\r\n\u{3000}[touser] 好。";
    assert_eq!(
        parse_marked_replies(text, Intent),
        vec![
            reply(ToUser, "完成\r\n继续。", &["u2", "u2"]),
            reply(ToUser, "好。", &[]),
        ]
    );
}

#[test]
fn delivery_marks_keep_message_ids_and_attachments_separate() {
    let mut expected = reply(ToUser, "Ready.", &["u1", "u7"]);
    expected.attachments = vec!["#34".into(), "#5".into()];
    assert_eq!(
        parse_marked_replies("[to user u1 u7 #34 #5] Ready.", Intent),
        [expected]
    );
}

#[test]
fn reuse_is_explicit_and_does_not_turn_node_ids_into_user_ids() {
    let mut direct = reply(ToUser, "", &["u2", "u3"]);
    direct.reuse = Some("#10".to_string());
    assert_eq!(
        parse_marked_replies("[judgement] Complete.\n[to user u2 u3 use #10]", Answer),
        [reply(Judgement, "Complete.", &[]), direct]
    );
    assert!(parse_marked_replies("[to user u1 #3]", Answer).is_empty());
    for body in [
        "use #3",
        "`[to user u1 use #3]`",
        "~~~\n[to user u1 use #3]\n~~~",
    ] {
        assert_eq!(
            parse_marked_replies(&format!("[to user u1] {body}"), Answer),
            [reply(ToUser, body, &["u1"])]
        );
    }
}

#[test]
fn malformed_ids_never_open_a_user_reply() {
    for text in [
        "[to user u1 use] x",
        "[to user u1 use#3] x",
        "[to user u1 use #3 #4] x",
        "[to user u1 #4 use #3] x",
        "[to user u1 use #3x] x",
        "[to user u1 use S1] x",
        "[to user u1 #] x",
        "[to user u1 #2x] x",
        "[to user u1#2] x",
        "[to  user] x",
        "[to useru2] x",
        "[to user u3,] x",
        "[to user u2a] x",
        "[to user u２] x",
        "[to user: ] x",
        "[to user U] x",
    ] {
        assert_eq!(
            parse_marked_replies(text, Intent),
            vec![reply(Intent, text, &[])]
        );
    }
}

#[test]
fn serde_matches_the_log_and_defaults_missing_ids() -> serde_json::Result<()> {
    let replies = parse_marked_replies("[to user u4] Yes.\n[answer] Done.", Intent);
    let value = json!([
        {"mark": "to_user", "text": "Yes.", "answers": ["u4"]},
        {"mark": "answer", "text": "Done."},
    ]);
    assert_eq!(serde_json::to_value(&replies)?, value);
    assert_eq!(serde_json::from_value::<Vec<Reply>>(value)?, replies);
    Ok(())
}

#[test]
fn role_prefixes_have_their_own_scope_and_the_same_log_rules() {
    let scheduler = scheduler_prompt();
    let thread = thread_prompt("You are PolyAct.");
    for prompt in [&scheduler, &thread] {
        assert!(prompt.contains("The log: every node the scheduler has judged"));
        assert!(prompt.contains("mount reads nodes"));
        assert!(prompt.contains("Omit decorative emoji unless requested"));
        assert!(prompt.contains("Preserve emoji in quoted text, code and data"));
        assert!(prompt.contains("Distinguish what you found from what you tested"));
        assert!(prompt.contains("update_plan"));
        assert!(!prompt.contains("your calls to them are refused"));
        assert!(!prompt.contains("task_program"));
    }
    assert!(scheduler.contains("judge, plan, act"));
    assert!(scheduler.contains("final-answer phase does not route text"));
    assert!(scheduler.contains("A log-summary wake has no user delivery"));
    assert!(thread.contains("Shortening can start earlier"));
    assert!(thread.contains("A partial mount does not advance its cursor"));
    assert!(thread.contains("script's own output can be truncated separately"));
    for role in [&thread, &scheduler] {
        assert!(role.contains("only the recorded text"));
        assert!(role.contains("already have truncated"));
    }
    assert!(scheduler.contains("[to user u2 u3]"));
    assert!(scheduler.contains("[to user u2 use #3]"));
    assert!(scheduler.contains("State each finding once"));
    assert!(thread.contains("show your answer unchanged"));
    assert!(scheduler.contains("A good question points instead of restating"));
    assert!(scheduler.contains("without sending a question"));
    assert!(scheduler.contains("Slots may stay unused"));
    assert!(scheduler.contains("can mount a running node"));
    assert!(!scheduler.contains("about half as much"));
    assert!(!scheduler.contains("you are not woken in between"));
    assert!(!scheduler.contains("Your role as a thread"));
    assert!(thread.contains("The question comes from the scheduler"));
    assert!(thread.contains("Only the scheduler communicates directly with the user"));
    assert!(thread.contains("Routine calls need none"));
    assert!(!thread.contains("[judgement]"));
}

#[test]
fn thread_prefix_replaces_only_the_initial_identity_and_preserves_the_base() {
    let base = "You are Codex, an agent.\nUse gpt-5.2-codex.\nExample: You are Codex.";
    let renamed = "You are PolyAct, an agent.\nUse gpt-5.2-codex.\nExample: You are Codex.";
    let thread = thread_prompt(base);
    assert!(thread.starts_with(renamed));
    assert_eq!(thread, thread_prompt(renamed));
    assert!(thread_prompt("You are Codextra.").starts_with("You are Codextra."));
    assert!(thread_prompt("").starts_with("You work inside PolyAct"));
}

#[test]
fn process_prompts_do_not_assign_user_channels_to_a_worker() {
    let base = "You are Codex, an agent based on GPT-6. You and the user share a workspace.\n\
        ## Writing style\nUse plain words.\n\
        ## Intermediate commentary\nWrite every 60 seconds.\n\
        ## Final answer\nYour final response ends the user's task.\n\
        # When to ask for permission\nAsk before a destructive change.\n\
        # Working with the user\nUse request_user_input_async. You will be automatically compacted.\n\
        # Using skills\nCheck applicable skills.";
    let worker = thread_prompt(base);
    assert!(worker.starts_with("You are PolyAct."));
    assert!(worker.contains("Ask before a destructive change."));
    assert!(worker.contains("Check applicable skills."));
    assert!(!worker.contains("request_user_input_async"));
    assert!(!worker.contains("60 seconds"));
    assert!(!worker.contains("automatically compacted"));
    let scheduler = super::scheduler_with_style(base);
    assert!(scheduler.starts_with(&scheduler_prompt()));
    assert!(scheduler.contains("Use plain words."));
    assert!(!scheduler.contains("request_user_input_async"));
}

#[test]
fn frozen_scheduler_protocol_updates_only_legacy_routing_lines() {
    let current = scheduler_prompt();
    assert!(current.contains("[internal]"));
    let mut old = current.replace("[internal]", "[answer]");
    old.push_str("\n\nWriting to the user\nQuote [answer] when documenting legacy logs.");
    let expected =
        format!("{current}\n\nWriting to the user\nQuote [answer] when documenting legacy logs.");
    super::refresh_scheduler_protocol(&mut old);
    super::refresh_scheduler_protocol(&mut old);
    assert_eq!(old, expected);
    let mut worker = thread_prompt("Example: [answer].");
    let before = worker.clone();
    super::refresh_scheduler_protocol(&mut worker);
    assert_eq!(worker, before);
}

#[test]
fn internal_alias_keeps_the_persisted_answer_variant_and_literals() {
    for tag in ["[internal]", "[answer]", "\u{feff}[ InTeRnAl ]"] {
        let parts = parse_marked_replies(&format!("{tag} wait\r\n[to_user: U3] Done."), Intent);
        assert_eq!(
            serde_json::to_value(&parts).unwrap(),
            json!([
                {"mark":"answer","text":"wait"},
                {"mark":"to_user","text":"Done.","answers":["u3"]}
            ])
        );
        assert_eq!(super::summary_body(&format!("{tag} summary")), "summary");
    }
    let text = "[answer](https://example.org)\n[internal docs](https://example.org/docs)";
    let parsed = super::parse_scheduler_reply(text, Answer);
    assert!(!parsed.marked && !parsed.misplaced_mark);
    assert_eq!(parsed.parts[0].text, text);
}
