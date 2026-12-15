use super::*;
use polyact_protocol::ThreadId;
use polyact_protocol::approvals::ApplyPatchApprovalRequestEvent;
use polyact_protocol::approvals::ElicitationAction;
use polyact_protocol::approvals::ElicitationRequestEvent;
use polyact_protocol::approvals::ExecApprovalRequestEvent;
use polyact_protocol::protocol::FileChange;
use std::collections::HashMap;
use std::path::PathBuf;

fn command(turn: &str) -> Origin {
    Origin::Command {
        id: "same-call".into(),
        turn: turn.into(),
        network: true,
    }
}

fn enqueue(
    bridge: &Arc<Bridge>,
    worker_id: ThreadId,
    origin: Origin,
) -> (
    Ticket,
    CancellationToken,
    CancellationToken,
    oneshot::Receiver<Answer>,
) {
    let (tx, rx) = oneshot::channel();
    let ready = CancellationToken::new();
    let cancelled = CancellationToken::new();
    let ticket = bridge.enqueue(Prompt {
        key: format!("{PREFIX}{}", Uuid::new_v4()),
        parent_turn: "outer".into(),
        worker_id,
        origin,
        callback: Some(Callback::Operation(tx)),
        ready: ready.clone(),
        cancelled: cancelled.clone(),
    });
    (ticket, ready, cancelled, rx)
}

fn decision(key: &str, turn: &str) -> Op {
    Op::ExecApproval {
        id: key.into(),
        turn_id: Some(turn.into()),
        decision: ReviewDecision::ApprovedForSession,
    }
}

#[test]
fn polyact_relay_withdrawal_and_late_answers_are_scoped_to_one_prompt() {
    let bridge = Arc::new(Bridge::default());
    let (first, _, cancel_first, mut prior) = enqueue(&bridge, ThreadId::new(), command("a"));
    let (second, ready, cancel_second, mut next) = enqueue(&bridge, ThreadId::new(), command("b"));
    let closed = bridge.withdrawal(&first.key, "outer");
    assert!(!closed.is_cancelled());
    assert!(bridge.withdrawal(&first.key, "wrong-turn").is_cancelled());
    assert!(bridge.withdrawal(&second.key, "outer").is_cancelled());
    bridge.withdrawal(&first.key, "outer").cancel();
    assert!(!cancel_first.is_cancelled());
    cancel_first.cancel();
    assert!(closed.is_cancelled());
    let old_key = first.key.clone();
    drop(first);
    assert!(ready.is_cancelled());
    assert!(bridge.withdrawal(&old_key, "outer").is_cancelled());
    assert!(!bridge.claim(&old_key, Some("outer"), |origin| {
        translate(origin, &decision(&old_key, "outer"))
    }));
    assert!(prior.try_recv().is_err());
    assert!(next.try_recv().is_err());
    assert!(!cancel_second.is_cancelled());
    assert!(!bridge.withdrawal(&second.key, "outer").is_cancelled());
}

#[test]
fn polyact_relay_rejects_persistent_approval_without_file_changes() {
    for has_changes in [false, true] {
        let mut event = EventMsg::ApplyPatchApprovalRequest(ApplyPatchApprovalRequestEvent {
            call_id: "edit".into(),
            turn_id: "worker".into(),
            started_at_ms: 1,
            reason: None,
            grant_root: None,
            changes: if has_changes {
                HashMap::from([(
                    PathBuf::from("target"),
                    FileChange::Add {
                        content: "complete".into(),
                    },
                )])
            } else {
                HashMap::new()
            },
        });
        let origin = prepare(&mut event, "outer", "relay", "[A #1]");
        let op = Op::PatchApproval {
            id: "relay".into(),
            decision: ReviewDecision::ApprovedForSession,
        };
        let Some(Answer::Submit(action)) = translate(&origin, &op) else {
            panic!("expected a scoped response");
        };
        let Op::ExecApproval {
            id,
            turn_id,
            decision,
        } = *action
        else {
            panic!("expected a checked approval");
        };
        assert_eq!(id, "edit");
        assert_eq!(turn_id.as_deref(), Some("worker"));
        if has_changes {
            assert!(matches!(decision, ReviewDecision::ApprovedForSession));
        } else {
            assert!(matches!(decision, ReviewDecision::Denied { .. }));
        }
    }
}

#[tokio::test]
async fn duplicate_worker_call_ids_are_isolated_and_only_the_visible_owner_can_answer() {
    let (parent, _) = crate::session::tests::make_session_and_context().await;
    let bridge = parent
        .services
        .thread_extension_data
        .get_or_init(Bridge::default);
    let (a, first, _, mut rx_a) = enqueue(&bridge, ThreadId::new(), command("a"));
    let (b, second, _, mut rx_b) = enqueue(&bridge, ThreadId::new(), command("b"));
    assert!(first.is_cancelled());
    assert!(!second.is_cancelled());
    assert!(!route(&parent, &decision("native", "outer")));
    assert!(route(&parent, &decision(&b.key, "outer")));
    assert!(route(&parent, &decision(&a.key, "other")));
    assert!(rx_a.try_recv().is_err());
    assert!(rx_b.try_recv().is_err());
    assert!(route(&parent, &decision(&a.key, "outer")));
    let Answer::Submit(op) = rx_a.try_recv().unwrap() else {
        panic!("missing submission")
    };
    assert!(
        matches!(*op,Op::ExecApproval { id, turn_id:Some(turn),decision:ReviewDecision::ApprovedForSession } if id=="same-call" && turn=="a")
    );
    let first_key = a.key.clone();
    drop(a);
    assert!(second.is_cancelled());
    assert!(route(&parent, &decision(&first_key, "outer")));
    assert!(rx_b.try_recv().is_err());
    assert!(failed_command(&parent, &b.key, "outer"));
    assert!(matches!(rx_b.try_recv(),Ok(Answer::FailedCommand { turn, .. }) if turn=="b"));
}

#[test]
fn withdrawal_only_cancels_the_matching_worker_and_yields_its_slot() {
    let bridge = Arc::new(Bridge::default());
    let worker = ThreadId::new();
    let (a, _, cancelled_a, _) = enqueue(&bridge, worker, command("a"));
    let (b, second, cancelled_b, _) = enqueue(&bridge, ThreadId::new(), command("b"));
    let event = EventMsg::NetworkApprovalResolved {
        approval_id: "same-call".into(),
    };
    bridge.withdraw(worker, &event);
    assert!(cancelled_a.is_cancelled());
    assert!(!cancelled_b.is_cancelled());
    assert!(!bridge.claim(&a.key, Some("outer"), |origin| translate(
        origin,
        &decision(&a.key, "outer")
    )));
    drop(a);
    assert!(second.is_cancelled());
    drop(b);
    assert!(bridge.lock().is_empty());
}

#[test]
fn cancelling_a_queued_worker_never_displaces_the_active_request() {
    let bridge = Arc::new(Bridge::default());
    let (a, _, _, _) = enqueue(&bridge, ThreadId::new(), command("a"));
    let (b, _, _, _) = enqueue(&bridge, ThreadId::new(), command("b"));
    let (_c, last, _, _) = enqueue(&bridge, ThreadId::new(), command("c"));
    drop(b);
    assert!(!last.is_cancelled());
    drop(a);
    assert!(last.is_cancelled());
}

#[test]
fn original_command_and_decision_set_survive_relabelling() {
    let request: ExecApprovalRequestEvent = serde_json::from_value(serde_json::json!({
        "call_id": "call-1", "approval_id":"subcommand", "turn_id":"worker",
        "command":["echo","one two"], "cwd":"/workspace", "started_at_ms":1,
        "reason":"needs approval", "parsed_cmd":[],
        "available_decisions":["approved","abort"]
    }))
    .unwrap();
    let mut event = EventMsg::ExecApprovalRequest(request.clone());
    let origin = prepare(&mut event, "outer", "relay", "[A #1 · workspace]");
    assert!(
        matches!(origin,Origin::Command {ref id,ref turn,..} if id=="subcommand" && turn=="worker")
    );
    let EventMsg::ExecApprovalRequest(shown) = event else {
        panic!("wrong kind")
    };
    assert_eq!(shown.approval_id.as_deref(), Some("relay"));
    assert_eq!(shown.call_id, request.call_id);
    assert_eq!(shown.command, request.command);
    assert_eq!(shown.cwd, request.cwd);
    assert_eq!(shown.available_decisions, request.available_decisions);
    assert_eq!(
        shown.reason.as_deref(),
        Some("[A #1 · workspace] needs approval")
    );
    assert_eq!(shown.turn_id, "outer");
}

#[test]
fn patch_cancel_and_denial_retain_the_original_turn_and_paths() {
    let mut event = EventMsg::ApplyPatchApprovalRequest(ApplyPatchApprovalRequestEvent {
        call_id: "edit".into(),
        turn_id: "worker".into(),
        started_at_ms: 1,
        reason: None,
        grant_root: None,
        changes: HashMap::from([(
            PathBuf::from("important.txt"),
            FileChange::Add {
                content: "line".into(),
            },
        )]),
    });
    let origin = prepare(&mut event, "outer", "relay", "[B #2 · w2]");
    let EventMsg::ApplyPatchApprovalRequest(shown) = event else {
        panic!("wrong kind")
    };
    assert!(shown.reason.unwrap().contains("important.txt"));
    assert_eq!(shown.call_id, "relay");
    assert_eq!(shown.changes.len(), 1);
    assert!(translate(&origin, &decision("relay", "outer")).is_none());
    let cancel = Op::CancelPatchApproval {
        id: "relay".into(),
        turn_id: "outer".into(),
    };
    let Some(Answer::Submit(op)) = translate(&origin, &cancel) else {
        panic!("no cancel")
    };
    assert!(matches!(*op,Op::CancelPatchApproval {id,turn_id} if id=="edit" && turn_id=="worker"));
    let denial = Op::PatchApproval {
        id: "relay".into(),
        decision: ReviewDecision::denied("declined"),
    };
    let Some(Answer::Submit(op)) = translate(&origin, &denial) else {
        panic!("no denial")
    };
    assert!(
        matches!(*op,Op::ExecApproval {id,turn_id:Some(turn),decision:ReviewDecision::Denied{..}} if id=="edit" && turn=="worker")
    );
}

#[test]
fn mcp_reply_requires_same_server_and_keeps_numeric_request_id_and_schema() {
    let schema = serde_json::json!({"type":"object","properties":{}});
    let mut event = EventMsg::ElicitationRequest(ElicitationRequestEvent {
        turn_id: Some("worker".into()),
        server_name: "db".into(),
        environment_id: None,
        id: RequestId::Integer(42),
        request: ElicitationRequest::Form {
            meta: None,
            message: "approve?".into(),
            requested_schema: schema.clone(),
        },
    });
    let origin = prepare(&mut event, "outer", "relay", "[A #1]");
    let EventMsg::ElicitationRequest(shown) = event else {
        panic!("wrong kind")
    };
    assert_eq!(shown.id, RequestId::String("relay".into()));
    assert!(
        matches!(shown.request,ElicitationRequest::Form{message,requested_schema,..} if message=="[A #1] approve?" && requested_schema==schema)
    );
    let reply = |server: &str| Op::ResolveElicitation {
        server_name: server.into(),
        request_id: RequestId::String("relay".into()),
        decision: ElicitationAction::Cancel,
        content: None,
        meta: None,
    };
    assert!(translate(&origin, &reply("different")).is_none());
    let Some(Answer::Submit(op)) = translate(&origin, &reply("db")) else {
        panic!("missing response")
    };
    assert!(matches!(
        *op,
        Op::ResolveElicitation {
            request_id: RequestId::Integer(42),
            decision: ElicitationAction::Cancel,
            ..
        }
    ));
}
