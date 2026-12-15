//! Script the same replies and interleavings as the frozen process tests.

use super::*;

fn submit(view: &mut View, text: &str) {
    let event = view.user_event(text.to_owned());
    view.apply(Change::Input { event });
}

fn draft(view: &View) -> Draft {
    Draft::new(view, view.wakeable(), Settings::default(), 10, true)
}

fn reply(wake: &mut Draft, view: &View, text: &str) -> Vec<String> {
    wake.begin_call().unwrap();
    wake.reply(view, text)
}

fn question(to: &str, title: &str) -> Question {
    Question {
        to: to.into(),
        title: title.into(),
        text: format!("Please {title}."),
        workspace: None,
        images: Vec::new(),
    }
}

fn send(wake: &mut Draft, view: &mut View, questions: Vec<Question>) -> Result<String, String> {
    let (answer, changes) = wake.send(view, questions);
    for change in changes {
        assert!(matches!(change, Change::Reserve { .. }));
        view.apply(change);
    }
    answer
}

fn commit(view: &mut View, wake: Draft) {
    view.apply(Change::Commit { wake: wake.wake });
}

fn start(view: &mut View, id: &str) {
    view.apply(Change::Start {
        node: id.into(),
        settings: Settings::default(),
        at_ms: 11,
        prefix: Vec::new(),
    });
}

fn finish(view: &mut View, id: &str, answer: &str) {
    view.apply(Change::Finish {
        node: id.into(),
        answer: Some(answer.into()),
        failure: None,
        level3: answer.into(),
        at_ms: 12,
    });
}

fn queued() -> View {
    let mut view = View::default();
    submit(&mut view, "Write the report.");
    let mut wake = draft(&view);
    reply(&mut wake, &view, "[intent] One thread.");
    send(&mut wake, &mut view, vec![question("new", "write")]).unwrap();
    commit(&mut view, wake);
    view
}

#[test]
fn a_reviewed_answer_is_the_primary_reply_without_executing_quoted_marks() {
    let mut view = queued();
    start(&mut view, "#1");
    let answer = "**核对完成**\n\n~~~\n[answer] literal\n[to user u99] literal\n~~~\n#1\n";
    finish(&mut view, "#1", answer);
    let mut wake = draft(&view);
    assert_eq!(
        reply(
            &mut wake,
            &view,
            "[judgement] Verified.\n[to user u1 use #1]"
        ),
        [answer]
    );
    assert_eq!(wake.said_to_user, [answer]);
    assert_eq!(wake.decide(&view, true), Decision::End);
    let log = super::super::render::wake_text(&wake.wake);
    assert!(log.ends_with("[to user u1 use #1]"), "{log}");
    assert!(!log.contains("literal"));
    let saved = serde_json::to_string(&wake.wake).unwrap();
    let restored: Wake = serde_json::from_str(&saved).unwrap();
    assert_eq!(super::super::render::wake_text(&restored), log);
    commit(&mut view, wake);
    assert_eq!(view.users[0].answered_in.as_deref(), Some("S2"));
    submit(&mut view, "Show that again with a note.");
    let mut later = draft(&view);
    assert_eq!(
        reply(&mut later, &view, "[to user u2 use #1] Note."),
        [format!("Note.\n\n{answer}")]
    );
}

#[test]
fn ten_threads_allow_synthesis_or_reuse_without_automatic_concatenation() {
    let mut view = View::default();
    submit(&mut view, "Which builds passed?");
    let mut dispatch = draft(&view);
    reply(&mut dispatch, &view, "[intent] Check the builds.");
    send(
        &mut dispatch,
        &mut view,
        (1..=10)
            .map(|i| question("new", &format!("Build {i}")))
            .collect(),
    )
    .unwrap();
    commit(&mut view, dispatch);
    for i in 1..=10 {
        let id = format!("#{i}");
        start(&mut view, &id);
        finish(
            &mut view,
            &id,
            if i == 10 {
                "Build 10 failed."
            } else {
                "Passed."
            },
        );
    }
    let mut summary = draft(&view);
    assert_eq!(
        reply(
            &mut summary,
            &view,
            "[judgement] Nine passed.\n[to user u1] 1–9 passed. 10 failed."
        ),
        ["1–9 passed. 10 failed."]
    );
    let mut supplemented = draft(&view);
    assert_eq!(
        reply(
            &mut supplemented,
            &view,
            "[judgement] Nine passed.\n[to user u1 use #10] Builds 1–9 passed."
        ),
        ["Builds 1–9 passed.\n\nBuild 10 failed."]
    );
}

#[test]
fn unavailable_answers_never_send_partial_text_or_consume_a_question() {
    let mut view = queued();
    start(&mut view, "#1");
    let mut early = draft(&view);
    finish(&mut view, "#1", "Worker reply");
    assert!(reply(&mut early, &view, "[to user u1 use #1] Early").is_empty());
    assert!(reply(&mut early, &view, "[to user u1 #1] Early").is_empty());
    let mut wake = draft(&view);
    wake.mark(&view, "#1", "obsolete").unwrap();
    assert!(reply(&mut wake, &view, "[to user u1 use #1] Obsolete").is_empty());
    assert!(wake.said_to_user.is_empty());
    assert!(matches!(wake.decide(&view, true), Decision::Remind(_)));
    assert_eq!(
        reply(&mut wake, &view, "[to user u1] Corrected"),
        ["Corrected"]
    );
    let mut missing = draft(&view);
    assert!(reply(&mut missing, &view, "[to user u1 use #99]").is_empty());
    commit(&mut view, missing);
    assert_eq!(view.users[0].answered_in, None);
}

#[test]
fn only_worker_ids_in_the_delivery_mark_attach_answers() {
    let mut view = queued();
    start(&mut view, "#1");
    finish(&mut view, "#1", "Prior evidence.");
    let mut wake = draft(&view);
    for body in [
        "Fixes #1 in the reader.",
        "Paste `[Image #1]`.",
        "https://example.org/page#1",
        "See #1.",
        "#1",
        "~~~text\n[to user u1 #1] sample\n~~~",
    ] {
        assert_eq!(
            reply(&mut wake, &view, &format!("[to user u1] {body}")),
            [body]
        );
    }
    assert_eq!(
        reply(&mut wake, &view, "[to user u1 #1 #1] Ready."),
        ["Ready.\n\n#1:\nPrior evidence."]
    );
    commit(&mut view, wake);
    assert_eq!(view.users[0].answered_in.as_deref(), Some("S2"));
}

#[test]
fn first_textless_reply_refuses_all_sends_then_allows_the_next_reply() {
    let mut view = View::default();
    let mut wake = draft(&view);
    reply(&mut wake, &view, "");
    for _ in 0..2 {
        let answer = send(&mut wake, &mut view, vec![question("new", "write")]);
        assert_eq!(answer.unwrap_err(), INTENT_REFUSAL);
    }
    assert!(wake.wake.parts.is_empty());
    assert_eq!(view.reserved_nodes, 0);
    reply(&mut wake, &view, "");
    let answer = send(&mut wake, &mut view, vec![question("new", "write")]).unwrap();
    assert_eq!(
        answer,
        "Question #1 goes to the new thread A when this wake ends."
    );
    reply(&mut wake, &view, "[intent] Next step.");
    assert_eq!(wake.decide(&view, true), Decision::End);
}

#[test]
fn unmarked_text_before_a_tool_is_intent_and_only_the_last_reply_is_answer() {
    let mut view = View::default();
    let mut wake = draft(&view);
    reply(&mut wake, &view, "Hand it to one thread.");
    send(&mut wake, &mut view, vec![question("new", "write")]).unwrap();
    reply(&mut wake, &view, "[answer] Explicit.");
    reply(&mut wake, &view, "Sent.");
    assert!(matches!(
        wake.wake.parts.as_slice(),
        [Part::Reply(first), Part::Action(action), Part::Reply(explicit), Part::Reply(last)]
            if first.mark == ReplyMark::Intent && first.text == "Hand it to one thread."
                && action == "sent #1 to the new thread A: write"
                && explicit.mark == ReplyMark::Answer && last.mark == ReplyMark::Answer
    ));
}

#[test]
fn mixed_send_reserves_only_accepted_questions_in_order_even_on_error() {
    let mut view = View::default();
    submit(&mut view, "Three parts.");
    let mut wake = draft(&view);
    reply(&mut wake, &view, "[intent] Two independent parts.");
    let questions = serde_json::from_str::<Vec<Question>>(
        r#"[
        {"to":"new","title":"part one","text":"Part one."},
        {"to":"Z","title":"part two","text":"Part two."},
        {"to":"new","title":"part three","text":"Part three.","images":["i1"]}
    ]"#,
    )
    .unwrap();
    let message = send(&mut wake, &mut view, questions).unwrap_err();
    assert_eq!(
        message,
        concat!(
            "1. Question #1 goes to the new thread A when this wake ends.\n",
            "2. Not sent: There is no thread \"Z\". Threads: none yet. Use \"new\" to open one.\n",
            "3. Question #2 goes to the new thread B when this wake ends."
        )
    );
    assert_eq!((view.reserved_nodes, view.reserved_threads), (2, 2));
    assert!(view.nodes.is_empty());
    assert!(view.threads.is_empty());
    assert_eq!(wake.wake.parts.len(), 3);
    assert!(wake.wake.sends[0].images.is_empty());
    let duplicate = send(&mut wake, &mut view, vec![question("A", "again")]).unwrap_err();
    assert!(duplicate.contains("already gets question #1"));
    send(&mut wake, &mut view, vec![question("new", "extra")]).unwrap();
    assert_eq!(wake.wake.sends[2].node, "#3");
    commit(&mut view, wake);
    assert_eq!(view.nodes["#2"].images, ["i1"]);
    assert_eq!(view.nodes["#3"].thread, "C");
}

#[test]
fn a_failed_wake_leaves_gaps_but_no_visible_questions_or_plan() {
    let mut view = View::default();
    view.reserved_threads = 25;
    submit(&mut view, "Edit.");
    let mut first = draft(&view);
    reply(&mut first, &view, "[intent] Separate copy.");
    let mut edit = question("new", "edit");
    edit.workspace = Some("new".into());
    send(&mut first, &mut view, vec![edit.clone()]).unwrap();
    first
        .plan(vec![PlanItem {
            text: "Edit".into(),
            status: "pending".into(),
        }])
        .unwrap();
    drop(first);
    assert!(view.plan.is_empty());
    assert!(view.log.is_empty());
    assert_eq!(view.pending.len(), 1);
    let mut second = draft(&view);
    reply(&mut second, &view, "[intent] Try again.");
    let mut follow = question("new", "continue");
    follow.workspace = Some("w2".into());
    send(&mut second, &mut view, vec![edit, follow]).unwrap();
    let requests = &second.wake.sends;
    assert_eq!(requests[0].node, "#2");
    assert_eq!(requests[0].thread, "AA");
    assert_eq!(requests[1].thread, "AB");
    assert_eq!(requests[0].opens.as_deref(), Some("w2"));
    assert_eq!(requests[1].opens.as_deref(), Some("w2"));
    assert_eq!(view.reserved_workspaces, 2);
}

#[test]
fn only_main_exists_without_git_and_a_thread_keeps_its_workspace() {
    let mut view = View::default();
    submit(&mut view, "Inspect.");
    let mut first = Draft::new(&view, view.wakeable(), Settings::default(), 9, false);
    reply(&mut first, &view, "[intent] Inspect.");
    let mut edit = question("new", "edit");
    edit.workspace = Some("new".into());
    assert!(
        send(&mut first, &mut view, vec![edit.clone()])
            .unwrap_err()
            .contains("not in a git repository")
    );
    send(&mut first, &mut view, vec![question("new", "inspect")]).unwrap();
    commit(&mut view, first);
    assert_eq!(view.threads["A"].workspace, "main");
    start(&mut view, "#1");
    finish(&mut view, "#1", "Done.");
    let mut second = draft(&view);
    reply(&mut second, &view, "[judgement] Reuse the result.");
    edit.to = "thread A".into();
    assert!(
        send(&mut second, &mut view, vec![edit])
            .unwrap_err()
            .contains("works in main")
    );
}

#[test]
fn steer_holds_the_target_and_a_stale_send_does_not_become_a_question() {
    let mut view = queued();
    start(&mut view, "#1");
    submit(&mut view, "In French.");
    let mut wake = draft(&view);
    reply(&mut wake, &view, "[intent] Pass the correction on.");
    let edit = question("Thread  A", "use French");
    let (response, reservations) = wake.send(&view, vec![edit.clone()]);
    assert!(response.is_ok());
    assert!(reservations.is_empty());
    assert!(wake.holds("A"));
    assert!(!wake.holds("B"));
    assert_eq!(wake.wake.sends[0].node, "#1");
    assert!(view.steers.is_empty());
    finish(&mut view, "#1", "The old result.");
    assert_eq!(
        send(&mut wake, &mut view, vec![edit]).unwrap_err(),
        "Thread A finished #1 after you woke up; its answer arrives with the next events. Nothing was sent."
    );
    assert_eq!(reply(&mut wake, &view, "[to user u2] #1"), ["#1"]);
    commit(&mut view, wake);
    assert!(view.steers.is_empty());
    assert_eq!(view.pending.len(), 1);
    assert_eq!(view.reserved_nodes, 1);
}

#[test]
fn queued_followup_is_a_question_and_mark_cancels_only_the_named_item() {
    let mut view = queued();
    submit(&mut view, "Next.");
    let mut wake = draft(&view);
    reply(&mut wake, &view, "[intent] Add a follow-up.");
    send(&mut wake, &mut view, vec![question("A", "follow up")]).unwrap();
    assert!(!wake.wake.sends[0].steer);
    wake.mark(&view, "1", " superseded ").unwrap();
    commit(&mut view, wake);
    assert_eq!(view.nodes["#1"].status, Status::Cancelled);
    assert_eq!(view.queue.len(), 1);
    assert_eq!(view.queue.front().map(String::as_str), Some("#2"));
    assert!(view.threads["A"].closed_by.is_none());
}

#[test]
fn mark_closes_a_thread_and_only_eligible_citations_reach_the_user_once() {
    let mut view = View::default();
    submit(&mut view, "Fix.");
    let mut first = draft(&view);
    reply(&mut first, &view, "[intent] Two parts.");
    send(
        &mut first,
        &mut view,
        vec![question("new", "one"), question("new", "two")],
    )
    .unwrap();
    commit(&mut view, first);
    start(&mut view, "#1");
    start(&mut view, "#2");
    finish(&mut view, "#1", "Wrong file.");
    finish(&mut view, "#2", "Correct file.\nExact detail.");
    let mut judge = draft(&view);
    reply(&mut judge, &view, "[judgement] Keep the second.");
    assert!(judge.mark(&view, "#1", "   ").is_err());
    assert!(judge.mark(&view, "#99", "missing").is_err());
    judge.mark(&view, "1", "wrong file").unwrap();
    assert!(
        send(&mut judge, &mut view, vec![question("A", "retry")])
            .unwrap_err()
            .contains("closed")
    );
    for mark in [
        "[to user u1 #99] See missing attachment.",
        "[to user u1 #2 #1] One abandoned.",
        "[to user u1 #2 #99] One missing.",
        "[to user u1 #2] Valid.\n[to user u1 #99] Missing.",
    ] {
        assert!(reply(&mut judge, &view, mark).is_empty());
        assert!(judge.said_to_user.is_empty());
        assert!(judge.recipients.is_empty());
    }
    assert!(matches!(judge.decide(&view, false), Decision::Remind(_)));
    let shown = reply(&mut judge, &view, "[to user u1 #2 #2] See #2 #1 #2 #99.");
    assert_eq!(
        shown,
        ["See #2 #1 #2 #99.\n\n#2:\nCorrect file.\nExact detail."]
    );
    assert_eq!(judge.said_to_user, ["See #2 #1 #2 #99."]);
    commit(&mut view, judge);
    assert_eq!(view.nodes["#1"].status, Status::Abandoned);
    assert_eq!(view.nodes["#2"].status, Status::Merged);
    assert_eq!(view.threads["A"].closed_by.as_deref(), Some("#1"));
    assert_eq!(view.users[0].answered_in.as_deref(), Some("S2"));
}

#[test]
fn marking_after_a_question_would_close_its_destination() {
    let mut view = queued();
    start(&mut view, "#1");
    finish(&mut view, "#1", "Done.");
    let mut wake = draft(&view);
    reply(&mut wake, &view, "[intent] Follow up.");
    send(&mut wake, &mut view, vec![question("A", "review")]).unwrap();
    assert_eq!(
        wake.mark(&view, "#1", "incomplete").unwrap_err(),
        "Abandoning #1 closes thread A, and this wake has already sent it question #2. Nothing was marked."
    );
    assert!(wake.wake.marks.is_empty());
}

#[test]
fn only_two_open_replies_continue_then_one_intent_reminder() {
    let mut view = View::default();
    submit(&mut view, "Do it.");
    let mut wake = draft(&view);
    for text in ["[judgement] Nothing yet.", "[intent] One thread."] {
        reply(&mut wake, &view, text);
        assert_eq!(wake.decide(&view, true), Decision::Continue);
    }
    reply(&mut wake, &view, "[intent] One thread.");
    assert_eq!(
        wake.decide(&view, true),
        Decision::Remind(OPEN_INTENT_REMINDER.into())
    );
    reply(&mut wake, &view, "[intent] One thread.");
    assert_eq!(wake.decide(&view, true), Decision::End);
    assert!(wake.wake.sends.is_empty());
    assert_eq!(wake.wake.parts.len(), 4);
}

#[test]
fn delivery_repair_reuses_only_an_explicitly_confirmed_unmarked_draft() {
    let mut view = View::default();
    submit(&mut view, "First");
    let mut wake = draft(&view);
    let original = "Fixes #1 in the reader.\n\n```\n[answer] literal\n```";
    assert!(reply(&mut wake, &view, original).is_empty());
    let Decision::Remind(text) = wake.decide(&view, true) else {
        panic!("missing reminder")
    };
    let confirm = "[to user u1] USE_PREVIOUS_DRAFT";
    assert!(text.ends_with(confirm));
    assert_eq!(reply(&mut wake, &view, confirm), [original]);
    assert_eq!(wake.said_to_user, [original]);
    assert_eq!(wake.wake.parts.len(), 1);
    assert_eq!(wake.decide(&view, true), Decision::End);
    commit(&mut view, wake);
    assert!(
        view.users
            .iter()
            .all(|u| u.answered_in.as_deref() == Some("S1"))
    );
}

#[test]
fn internal_or_revised_text_cannot_be_promoted_by_delivery_repair() {
    let mut view = View::default();
    submit(&mut view, "Question");
    for text in [
        "[answer] Private.",
        "Draft.\n[answer] Private.",
        "Revisable.",
    ] {
        let mut wake = draft(&view);
        assert!(reply(&mut wake, &view, text).is_empty());
        let Decision::Remind(reminder) = wake.decide(&view, true) else {
            panic!("missing reminder")
        };
        assert_eq!(
            reminder.contains("USE_PREVIOUS_DRAFT"),
            text == "Revisable."
        );
        assert_eq!(
            reply(&mut wake, &view, "[to user u1] Revised."),
            ["Revised."]
        );
    }
}

#[test]
fn reminder_includes_earlier_open_messages_and_is_only_sent_at_rest() {
    let mut view = View::default();
    submit(&mut view, "One.");
    let mut first = draft(&view);
    reply(&mut first, &view, "[answer] Waiting.");
    assert_eq!(first.decide(&view, false), Decision::End);
    commit(&mut view, first);
    submit(&mut view, "Two.");
    let mut next = draft(&view);
    reply(&mut next, &view, "Nothing else.");
    assert!(
        matches!(next.decide(&view, true), Decision::Remind(message) if message.contains("messages u1, u2 are not answered"))
    );
    reply(&mut next, &view, "[answer] Still nothing.");
    assert_eq!(next.decide(&view, true), Decision::End);
    let mut normal = draft(&view);
    reply(
        &mut normal,
        &view,
        "[judgement] Both done.\n[to user u1, u2] Ready.",
    );
    assert_eq!(normal.decide(&view, true), Decision::End);
}

#[test]
fn summary_wake_can_only_answer_and_empty_reply_is_reminded_separately() {
    let mut view = View::default();
    submit(&mut view, "Wait.");
    view.apply(Change::Input {
        event: Event::LogFull {
            tokens: 10,
            window: 20,
            nodes: Vec::new(),
            earlier: None,
            said: Vec::new(),
        },
    });
    let mut wake = draft(&view);
    reply(&mut wake, &view, "");
    assert_eq!(
        wake.decide(&view, true),
        Decision::Remind(EMPTY_ANSWER_REMINDER.into())
    );
    reply(&mut wake, &view, "[intent] Summary.");
    assert_eq!(wake.decide(&view, true), Decision::End);
    assert_eq!(
        wake.send(&view, vec![question("new", "edit")])
            .0
            .unwrap_err(),
        SUMMARY_REFUSAL
    );
    assert_eq!(wake.mark(&view, "#1", "no").unwrap_err(), SUMMARY_REFUSAL);
    assert_eq!(wake.plan(Vec::new()).unwrap_err(), SUMMARY_REFUSAL);
    assert_eq!(wake.wake.parts.len(), 1);
    commit(&mut view, wake);
    assert_eq!(view.pending.len(), 1);
    assert_eq!(view.summary, Some(0));
}

#[test]
fn only_a_repaired_unsent_final_draft_is_replaced_in_the_shared_log() {
    let mut view = View::default();
    submit(&mut view, "What is the plan?");
    let mut wake = draft(&view);
    reply(&mut wake, &view, "[intent] Check the dependencies.");
    reply(&mut wake, &view, "Unsent plan.");
    assert!(matches!(wake.decide(&view, true), Decision::Remind(_)));
    assert_eq!(
        reply(&mut wake, &view, "[to user u1] Final plan."),
        ["Final plan."]
    );
    assert_eq!(wake.wake.parts.len(), 2);
    assert!(matches!(&wake.wake.parts[0], Part::Reply(r) if r.text=="Check the dependencies."));
    assert!(matches!(&wake.wake.parts[1], Part::Reply(r) if r.mark==ReplyMark::ToUser));
}

#[test]
fn summary_cannot_deliver_or_acknowledge_user_messages() {
    let mut view = View::default();
    submit(&mut view, "open");
    let original = draft(&view);
    commit(&mut view, original);
    view.apply(Change::Input {
        event: Event::LogFull {
            tokens: 10,
            window: 20,
            nodes: vec![],
            earlier: None,
            said: vec![],
        },
    });
    let mut wake = draft(&view);
    assert!(reply(&mut wake, &view, "[to user u1] retained internally").is_empty());
    assert!(wake.said_to_user.is_empty());
    commit(&mut view, wake);
    assert!(view.users[0].answered_in.is_none());
    assert!(view.wakes["S2"].parts.iter().any(|p|matches!(p, Part::Reply(r) if r.mark==ReplyMark::Answer && r.text=="retained internally")));
}

#[test]
fn conflicting_in_progress_steps_leave_the_draft_intact() {
    let view = View::default();
    let mut wake = draft(&view);
    let step = PlanItem {
        text: "First".into(),
        status: "in_progress".into(),
    };
    wake.plan(vec![step.clone()]).unwrap();
    let prior = wake.wake.parts.clone();
    assert!(wake.plan(vec![step.clone(), step.clone()]).is_err());
    assert_eq!(wake.wake.parts, prior);
    assert_eq!(wake.wake.plan, Some(vec![step]));
}

#[test]
fn plan_is_replaced_in_the_draft_and_only_commit_exposes_it() {
    let mut view = View::default();
    submit(&mut view, "Plan.");
    let mut wake = draft(&view);
    let item = PlanItem {
        text: "Review".into(),
        status: "in_progress".into(),
    };
    wake.plan(Vec::new()).unwrap();
    wake.plan(vec![item.clone()]).unwrap();
    assert!(view.plan.is_empty());
    assert_eq!(
        wake.wake.parts,
        [
            Part::Action("wrote the plan (0 entries)".into()),
            Part::Action("wrote the plan (1 entry)".into()),
        ]
    );
    commit(&mut view, wake);
    assert_eq!(view.plan, [item]);
}

#[test]
fn a_wake_has_a_hard_limit_of_sixty_calls() {
    let mut wake = draft(&View::default());
    for _ in 0..60 {
        assert!(!wake.at_limit());
        wake.begin_call().unwrap();
    }
    assert!(wake.at_limit());
    assert!(wake.begin_call().is_err());
}

#[test]
fn background_build_and_concurrent_user_input_do_not_hide_the_paper_reply() {
    let mut view = queued();
    start(&mut view, "#1");
    submit(&mut view, "Can the paper ship before arXiv?");
    let mut work = draft(&view);
    reply(&mut work, &view, "[intent] Check hosting.");
    send(&mut work, &mut view, vec![question("new", "check hosts")]).unwrap();
    reply(&mut work, &view, "[internal] PRIVATE_WAIT");
    commit(&mut view, work);
    start(&mut view, "#2");
    finish(&mut view, "#2", "Static site and PDF are ready.");
    let mut review = draft(&view);
    reply(&mut review, &view, "[judgement] PRIVATE_REVIEW");
    let answer = "[Yes](https://example.org/paper). Publish the PDF now. HF Papers still requires an arXiv ID.";
    assert!(reply(&mut review, &view, answer).is_empty());
    submit(&mut view, "What is the build status?");
    let Decision::Remind(reminder) = review.decide(&view, false) else {
        panic!("no repair while busy")
    };
    assert!(reminder.contains("u1, u2"));
    assert!(!reminder.contains(CONFIRM) && !reminder.contains("u3"));
    let shown = reply(&mut review, &view, &format!("[to user u2] {answer}"));
    assert_eq!(shown, [answer]);
    assert_eq!(review.said_to_user, [answer]);
    assert_eq!(review.decide(&view, false), Decision::End);
    commit(&mut view, review);
    assert_eq!(view.users[0].answered_in, None);
    assert_eq!(view.users[1].answered_in.as_deref(), Some("S3"));
    assert!(matches!(view.pending.front(), Some(Event::User{id,..}) if id=="u3"));
    assert_eq!(view.nodes["#1"].status, Status::Running);
}

#[test]
fn progress_then_final_result_even_with_no_unanswered_messages() {
    let mut view = View::default();
    submit(&mut view, "Run tests.");
    let mut work = draft(&view);
    reply(&mut work, &view, "[intent] Launch.");
    send(
        &mut work,
        &mut view,
        vec![question("new", "tests"), question("new", "build")],
    )
    .unwrap();
    reply(&mut work, &view, "[to user u1] Tests started.");
    commit(&mut view, work);
    start(&mut view, "#1");
    start(&mut view, "#2");
    finish(&mut view, "#1", "9 passed, 1 failed.");
    let mut review = draft(&view);
    assert!(review.open_messages(&view).is_empty());
    let report = "9 tests passed. The timeout test failed. The build is still running.";
    reply(&mut review, &view, report);
    assert!(matches!(review.decide(&view, false), Decision::Remind(_)));
    assert_eq!(
        reply(&mut review, &view, &format!("[to user u1] {report}")),
        [report]
    );
    assert_eq!(review.decide(&view, false), Decision::End);
    commit(&mut view, review);
    assert_eq!(view.users[0].answered_in.as_deref(), Some("S1"));
}

#[test]
fn complete_sampling_boundaries_preserve_dispatch_and_discard_partial_attempts() {
    let mut view = View::default();
    submit(&mut view, "Build both targets.");
    let mut w = draft(&view);
    w.begin_call().unwrap();
    w.reset_response();
    w.stage_text(None, "[intent] PRIVATE_PREP".into());
    send(&mut w, &mut view, vec![question("new", "build")]).unwrap();
    assert!(w.finish_response(&view, true).is_empty());
    assert!(
        matches!(&w.wake.parts[..],[Part::Reply(r),Part::Action(_)] if r.mark == ReplyMark::Intent)
    );
    w.begin_call().unwrap();
    w.reset_response();
    w.stage_text(None, "[to user u1] INTERRUPTED".into());
    w.reset_response();
    w.stage_text(
        Some(MessagePhase::FinalAnswer),
        "The Linux build passed.".into(),
    );
    w.stage_text(
        Some(MessagePhase::FinalAnswer),
        "Windows remains unverified.".into(),
    );
    assert!(w.finish_response(&view, false).is_empty());
    assert!(matches!(w.decide(&view, false), Decision::Remind(_)));
    w.begin_call().unwrap();
    w.reset_response();
    w.stage_text(None, "[to user u1] USE_PREVIOUS_DRAFT".into());
    assert_eq!(
        w.finish_response(&view, false),
        ["The Linux build passed.\nWindows remains unverified."]
    );
    assert_eq!(w.said_to_user.len(), 1);
    assert_eq!(w.decide(&view, false), Decision::End);
    commit(&mut view, w);
    assert_eq!(view.queue.len(), 1);
}

#[test]
fn malformed_or_partial_deliveries_require_rewrite_and_never_emit_controls() {
    let mut view = View::default();
    submit(&mut view, "Status?");
    for blocks in [
        vec!["[to user u1] Finished.", "PRIVATE_ASIDE"],
        vec!["[to user u1]", "Finished."],
        vec!["[to user u1] Finished. [internal] PRIVATE_INLINE"],
        vec!["[to user u1] Finished.\n    [Internal] PRIVATE_INDENT"],
        vec!["[to user u1] Finished.\r\n[internal: PRIVATE_MALFORMED"],
        vec!["[to user u1] Finished.\n[answer u1] PRIVATE_OLD"],
        vec!["[to user u99] Finished."],
        vec!["[to user u1] USE_PREVIOUS_DRAFT"],
        vec!["[to user u1] USE_PREVIOUS_DRAFT and more"],
    ] {
        let mut w = draft(&view);
        w.reset_response();
        for block in blocks {
            w.stage_text(None, block.into());
        }
        assert!(w.finish_response(&view, false).is_empty());
        assert!(matches!(w.decide(&view, false), Decision::Remind(_)));
        assert_eq!(
            reply(
                &mut w,
                &view,
                "[to user u1] Linux passed.\r\n[internal] PRIVATE_AFTER"
            ),
            ["Linux passed."]
        );
        assert_eq!(w.said_to_user, ["Linux passed."]);
    }
}

#[test]
fn retry_and_duplicate_confirmations_do_not_publish_twice() {
    let mut view = View::default();
    submit(&mut view, "Status?");
    let mut w = draft(&view);
    reply(&mut w, &view, "The build passed.");
    assert!(matches!(w.decide(&view, false), Decision::Remind(_)));
    let confirm = "[to user u1] USE_PREVIOUS_DRAFT";
    assert_eq!(reply(&mut w, &view, confirm), ["The build passed."]);
    assert!(reply(&mut w, &view, confirm).is_empty());
    assert_eq!(w.said_to_user, ["The build passed."]);
    view.apply(Change::Said {
        text: w.said_to_user[0].clone(),
    });
    view.apply(Change::Retry { interrupted: true });
    let mut retry = draft(&view);
    assert!(reply(&mut retry, &view, "[to user u1] The build passed.").is_empty());
    assert_eq!(retry.decide(&view, true), Decision::End);
    commit(&mut view, retry);
    assert_eq!(view.users[0].answered_in.as_deref(), Some("S1"));
}

#[test]
fn inherited_unanswered_messages_cannot_claim_a_new_reply() {
    let mut view = queued();
    view.reset_for_fork(&[], 13);
    submit(&mut view, "What is next?");
    let mut w = draft(&view);
    assert_eq!(w.open_messages(&view), ["u2"]);
    assert!(reply(&mut w, &view, "[to user u1] Obsolete.").is_empty());
    assert_eq!(
        reply(&mut w, &view, "[to user] Ready for a new build."),
        ["Ready for a new build."]
    );
    commit(&mut view, w);
    assert_eq!(view.users[0].answered_in, None);
    assert_eq!(view.users[1].answered_in.as_deref(), Some("S2"));
}

#[test]
fn internal_worker_material_is_not_published_by_reference_or_attachment() {
    let mut view = queued();
    start(&mut view, "#1");
    finish(
        &mut view,
        "#1",
        "The build passed.\n[internal] PRIVATE_WORKER",
    );
    for mark in ["[to user u1 use #1]", "[to user u1 #1] See the build."] {
        let mut w = draft(&view);
        assert!(reply(&mut w, &view, mark).is_empty());
        assert!(matches!(w.decide(&view, false), Decision::Remind(_)));
        assert_eq!(
            reply(&mut w, &view, "[to user u1] The build passed."),
            ["The build passed."]
        );
    }
}

#[test]
fn long_parallel_conversation_delivers_only_the_reviewed_reports() {
    let mut view = View::default();
    submit(&mut view, "Build all targets.");
    let mut work = draft(&view);
    reply(&mut work, &view, "[intent] PRIVATE_BUILD");
    send(
        &mut work,
        &mut view,
        (0..12)
            .map(|i| question("new", &format!("target {i}")))
            .collect(),
    )
    .unwrap();
    reply(&mut work, &view, "[to user u1] Builds started.");
    commit(&mut view, work);
    for i in 1..=12 {
        start(&mut view, &format!("#{i}"));
    }
    let mut transcript = Vec::new();
    for i in 2..=129 {
        submit(
            &mut view,
            &format!("How many targets are still running? Check {i}."),
        );
        let mut w = draft(&view);
        if i % 12 == 0 {
            finish(&mut view, &format!("#{}", i / 12), "PRIVATE_RESULT");
        }
        let count = view
            .nodes
            .values()
            .filter(|n| n.status == Status::Running)
            .count();
        let body = format!(
            "Check {i}. {count} builds are still running. Completed builds have not yet been verified."
        );
        reply(&mut w, &view, "[judgement] PRIVATE_CHECK");
        assert!(reply(&mut w, &view, &body).is_empty());
        assert!(matches!(w.decide(&view, false), Decision::Remind(_)));
        let shown = reply(&mut w, &view, &format!("[to user u{i}] {body}"));
        assert_eq!(shown, [body]);
        transcript.extend(shown);
        assert_eq!(w.decide(&view, false), Decision::End);
        commit(&mut view, w);
        assert_eq!(
            view.users.last().unwrap().answered_in,
            Some(format!("S{i}"))
        );
    }
    assert_eq!(transcript.len(), 128);
    assert!(
        transcript
            .iter()
            .all(|s| !s.contains("PRIVATE") && !s.contains(CONFIRM))
    );
}

#[test]
fn follow_up_to_progress_does_not_consume_the_only_unrelated_open_message() {
    let mut view = View::default();
    submit(&mut view, "Build the package.");
    let mut w = draft(&view);
    reply(&mut w, &view, "[to user u1] The build is in progress.");
    commit(&mut view, w);
    submit(&mut view, "Where can we publish the paper?");
    let mut review = draft(&view);
    reply(&mut review, &view, "The build passed.");
    let Decision::Remind(reminder) = review.decide(&view, false) else {
        panic!("missing review")
    };
    assert!(!reminder.contains(CONFIRM));
    assert!(reply(&mut review, &view, "[to user] The build passed.").is_empty());
    assert!(matches!(review.decide(&view, false), Decision::Remind(_)));
    assert_eq!(
        reply(&mut review, &view, "[to user u1] The build passed."),
        ["The build passed."]
    );
    commit(&mut view, review);
    assert_eq!(view.users[1].answered_in, None);
    assert_eq!(view.users[0].answered_in.as_deref(), Some("S1"));
}

#[test]
fn review_and_unmarked_final_in_one_sampling_call_only_confirm_the_final() {
    let mut view = View::default();
    submit(&mut view, "Explain reply routing.");
    let mut w = draft(&view);
    w.reset_response();
    w.stage_text(
        Some(MessagePhase::Commentary),
        "[judgement] PRIVATE_CHECK".into(),
    );
    let result = "Example:\n~~~text\n[internal] example\n[to user u1] example\n~~~";
    w.stage_text(Some(MessagePhase::FinalAnswer), result.into());
    assert!(w.finish_response(&view, false).is_empty());
    let Decision::Remind(note) = w.decide(&view, false) else {
        panic!("missing confirmation")
    };
    assert!(note.ends_with("[to user u1] USE_PREVIOUS_DRAFT"));
    w.reset_response();
    w.stage_text(
        Some(MessagePhase::FinalAnswer),
        "[to user u1] USE_PREVIOUS_DRAFT".into(),
    );
    assert_eq!(w.finish_response(&view, false), [result]);
    assert_eq!(w.said_to_user, [result]);
    assert!(matches!(&w.wake.parts[..], [Part::Reply(r),Part::Reply(p)]
        if r.mark == ReplyMark::Judgement && p.mark == ReplyMark::ToUser));
}

#[test]
fn distinct_blocks_cannot_change_each_others_audience() {
    let mut view = View::default();
    submit(&mut view, "Status?");
    for blocks in [
        vec!["[judgement] PRIVATE", "The build passed."],
        vec!["PRIVATE_UNMARKED", "The build passed."],
        vec!["[to user u1] Result\n~~~", "[internal] PRIVATE", "~~~"],
        vec!["[to user u1] Result\n~~~", "[internal] PRIVATE"],
        vec!["[internal] PRIVATE\n~~~", "[to user u1] Status"],
        vec!["[to user u1] Result\n[internal](PRIVATE)"],
        vec!["[to user u1] Result\n[internal][A] PRIVATE"],
    ] {
        let mut w = draft(&view);
        w.reset_response();
        for block in blocks {
            w.stage_text(None, block.into());
        }
        assert!(w.finish_response(&view, false).is_empty());
        let Decision::Remind(note) = w.decide(&view, false) else {
            panic!("missing review")
        };
        assert!(!note.contains(CONFIRM));
        let clean = "[answer](https://example.com) and [internal docs](https://example.org/docs)";
        assert_eq!(
            reply(&mut w, &view, &format!("[to user u1] {clean}")),
            [clean]
        );
    }
    for body in [
        "[internal](PRIVATE)",
        "[internal][A] PRIVATE",
        "[intent] PRIVATE",
    ] {
        let mut v = queued();
        start(&mut v, "#1");
        finish(&mut v, "#1", body);
        for mark in ["[to user u1 use #1]", "[to user u1 #1] Result"] {
            let mut w = draft(&v);
            assert!(reply(&mut w, &v, mark).is_empty());
            assert!(matches!(w.decide(&v, false), Decision::Remind(_)));
        }
    }
}

#[test]
fn retry_key_includes_recipient_and_the_actual_expanded_answer() {
    let mut view = View::default();
    submit(&mut view, "First task.");
    let mut work = draft(&view);
    reply(&mut work, &view, "[intent] Two tasks.");
    send(
        &mut work,
        &mut view,
        vec![question("new", "first"), question("new", "second")],
    )
    .unwrap();
    commit(&mut view, work);
    for (id, result) in [("#1", "Linux passed."), ("#2", "Windows failed.")] {
        start(&mut view, id);
        finish(&mut view, id, result);
    }
    view.apply(Change::QueueReplies {
        replies: vec![super::super::state::PendingReply {
            id: uuid::Uuid::nil(),
            original: "Results".into(),
            expanded: "Results\n\n#1:\nLinux passed.".into(),
            recipients: Some(vec!["u1".into()]),
        }],
    });
    view.apply(Change::DeliveredReplies {
        ids: vec![uuid::Uuid::nil()],
    });
    view.apply(Change::Retry { interrupted: true });
    submit(&mut view, "Second task.");
    let mut retry = draft(&view);
    assert!(reply(&mut retry, &view, "[to user u1 #1] Results").is_empty());
    assert_eq!(
        reply(&mut retry, &view, "[to user u2 #2] Results"),
        ["Results\n\n#2:\nWindows failed."]
    );
    assert_eq!(
        reply(&mut retry, &view, "[to user u2 #1] Results"),
        ["Results\n\n#1:\nLinux passed."]
    );
    assert_eq!(
        reply(&mut retry, &view, "[to user u1 #2] Results"),
        ["Results\n\n#2:\nWindows failed."]
    );
    assert_eq!(retry.recipients, [vec!["u2"], vec!["u2"], vec!["u1"]]);
}
