use super::*;
use crate::hook_runtime::inspect_pending_input;
use crate::polyact::goals::mark_owner;
use crate::session::tests::make_session_and_context_with_rx;
use polyact_protocol::items::HookPromptFragment;
use polyact_protocol::models::ContentItemMetadata;
use polyact_protocol::protocol::SessionSource;
use pretty_assertions::assert_eq;

fn mark_process(session: &Session, turn: &TurnContext) {
    let mut config = turn.config.as_ref().clone();
    config.scheduler = true;
    mark_owner(
        &session.services.thread_extension_data,
        &SessionSource::Cli,
        &config,
        session.thread_id(),
        true,
    );
    assert!(is_owner(session));
}

fn input(text: &str) -> TurnInput {
    TurnInput::UserInput {
        content: vec![ResolvedUserInput::text(text.to_string())],
        client_id: Some("client".to_owned()),
        metadata: Default::default(),
    }
}

#[tokio::test]
async fn native_input_is_not_forwarded_but_owner_receives_unhooked_attachments_once() {
    let (session, turn, _rx) = make_session_and_context_with_rx().await;
    let mut prompt = input("initial");
    let TurnInput::UserInput { content, .. } = &mut prompt else {
        unreachable!()
    };
    content.push(ResolvedUserInput::LocalImage {
        path: "captured.png".into(),
        detail: None,
        bytes: Ok(Arc::from([1_u8, 2, 3])),
    });
    inspect_pending_input(&session, &turn, &prompt).await;
    assert!(turn.extension_data.get::<Mutex<Delivery>>().is_none());

    mark_process(&session, &turn);
    inspect_pending_input(&session, &turn, &prompt).await;
    assert_eq!(take_process_inputs(&turn), vec![prompt]);
    assert!(take_process_inputs(&turn).is_empty());
    assert!(take_process_notices(&turn).is_empty());
    let steer = input("steer");
    inspect_pending_input(&session, &turn, &steer).await;
    assert_eq!(take_process_inputs(&turn), vec![steer]);
    assert!(take_process_inputs(&turn).is_empty());
}

#[tokio::test]
async fn one_blocked_steer_does_not_escape_with_its_accepted_siblings() {
    let (session, turn, _rx) = make_session_and_context_with_rx().await;
    mark_process(&session, &turn);
    let first = input("first");
    let last = input("last");
    let allowed = HookRuntimeOutcome::default();
    accept(&session, &turn, Some(&first), &allowed);
    accept(
        &session,
        &turn,
        Some(&input("rejected")),
        &HookRuntimeOutcome {
            should_stop: true,
            additional_contexts: vec![HookContext::harness("rejected context".into())],
        },
    );
    accept(&session, &turn, Some(&last), &allowed);
    assert_eq!(take_process_inputs(&turn), vec![first, last]);
    assert!(take_process_notices(&turn).is_empty());
    assert_eq!(
        with_delivery(&turn, |data| data.notify_messages.clone()),
        vec!["first".to_owned(), "last".to_owned()]
    );
}

#[tokio::test]
async fn process_context_is_separate_from_user_content_and_never_flattens_encrypted_output() {
    let (session, turn, _rx) = make_session_and_context_with_rx().await;
    mark_process(&session, &turn);
    accept(
        &session,
        &turn,
        None,
        &HookRuntimeOutcome {
            should_stop: false,
            additional_contexts: vec![HookContext::harness("startup".into())],
        },
    );
    let prompt = input("question");
    accept(
        &session,
        &turn,
        Some(&prompt),
        &HookRuntimeOutcome {
            should_stop: false,
            additional_contexts: vec![
                HookContext::harness("submission".into()),
                HookContext {
                    metadata: ContentItemMetadata::harness(),
                    payload: HookContextPayload::EncryptedToolOutput {
                        name: "tool".into(),
                        namespace: None,
                        encrypted_content: "opaque".into(),
                    },
                },
            ],
        },
    );
    accept_contexts(&session, &turn, &[HookContext::harness("later".into())]);
    assert_eq!(
        take_process_notices(&turn),
        vec![
            "SessionStart hook context\nstartup".to_owned(),
            "UserPromptSubmit hook context\nsubmission".to_owned(),
            "Async hook context\nlater".to_owned(),
        ]
    );
    assert_eq!(take_process_inputs(&turn), vec![prompt]);
    assert!(take_process_notices(&turn).is_empty());
}

#[test]
fn blocking_stop_becomes_one_ordered_notice_without_repeating_the_raw_reason() {
    let result = StopOutcome {
        should_block: true,
        block_reason: Some("raw result".into()),
        continuation_fragments: vec![
            HookPromptFragment::from_single_hook("first & second", "run-1"),
            HookPromptFragment::from_single_hook("next", "run-2"),
        ],
        ..Default::default()
    };
    let notice = stop_notice(&result).expect("one scheduler notice");
    assert!(notice.contains("first &amp; second"));
    assert!(notice.find("run-1").unwrap() < notice.find("run-2").unwrap());
    assert!(!notice.contains("raw result"));
}

#[test]
fn stop_honors_termination_and_uses_only_actual_feedback() {
    assert_eq!(stop_notice(&StopOutcome::default()), None);
    let mut result = StopOutcome {
        should_block: true,
        block_reason: Some("missing check".into()),
        ..Default::default()
    };
    assert_eq!(
        stop_notice(&result),
        Some("Stop hook feedback\nmissing check".into())
    );
    result.block_reason = None;
    assert!(stop_notice(&result).is_some());
    result.continuation_fragments = vec![HookPromptFragment::from_single_hook("detail", "run")];
    result.should_block = false;
    assert!(stop_notice(&result).unwrap().contains("detail"));
    result.should_stop = true;
    assert_eq!(stop_notice(&result), None);
}

#[tokio::test]
async fn a_detached_owner_turn_does_not_fire_idle_callbacks() {
    let (session, turn, _rx) = make_session_and_context_with_rx().await;
    mark_process(&session, &turn);
    assert_eq!(
        run_process_stop_hooks(&session, &turn, false, None).await,
        None
    );
}
