use crate::polyact::approvals::forward;
use crate::session::SubmissionOp;
use crate::session::step_context::StepContext;
use crate::session::tests::make_session_and_context_with_rx;
use crate::session::tests::make_thread_for_session;
use crate::state::ActiveTurn;
use crate::tools::handlers::PreparedPermissionRequest;
use polyact_protocol::models::NetworkPermissions;
use polyact_protocol::protocol::EventMsg;
use polyact_protocol::protocol::SessionSource;
use polyact_protocol::request_permissions::RequestPermissionProfile;
use polyact_protocol::request_user_input::RequestUserInputArgs;
use polyact_protocol::request_user_input::RequestUserInputQuestion;
use polyact_protocol::request_user_input::RequestUserInputResponse;
use std::collections::HashMap;
use std::sync::Arc;
use std::time::Duration;
use tokio::time::timeout;
use tokio_util::sync::CancellationToken;

#[tokio::test]
async fn polyact_question_reply_returns_only_to_the_requesting_worker() {
    let (parent, mut turn, events) = make_session_and_context_with_rx().await;
    Arc::get_mut(&mut turn).unwrap().session_source = SessionSource::Cli;
    let (main, main_inbox) = make_thread_for_session(
        Arc::clone(&parent),
        &turn,
        events.clone(),
        SessionSource::Cli,
    )
    .await;
    let main = Arc::new(main);
    let (session, work, worker_events) = make_session_and_context_with_rx().await;
    let (thread, worker_inbox) = make_thread_for_session(
        Arc::clone(&session),
        &work,
        worker_events.clone(),
        SessionSource::Cli,
    )
    .await;
    let thread = Arc::new(thread);
    *session.active_turn.lock().await = Some(ActiveTurn::default());
    let mut asking = Box::pin(session.request_user_input(
        &work,
        "question".into(),
        RequestUserInputArgs {
            questions: vec![RequestUserInputQuestion {
                id: "choose".into(),
                header: "Choice".into(),
                question: "Which?".into(),
                is_other: false,
                is_secret: false,
                options: None,
            }],
            is_blocking: true,
            auto_resolution_ms: None,
        },
    ));
    let original = tokio::select! {
        _ = &mut asking => panic!("completed without a reply"),
        event = worker_events.recv() => event.unwrap(),
    };
    let token = CancellationToken::new();
    assert!(
        forward(&parent, &turn, &thread, "A #1", &original.msg, &token)
            .await
            .unwrap()
    );
    let shown = timeout(Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap();
    let EventMsg::RequestUserInput(question) = shown.msg else {
        panic!("missing question")
    };
    assert_eq!(question.turn_id, turn.sub_id);
    assert_eq!(question.questions[0].id, "choose");
    assert!(question.questions[0].question.contains("A #1"));
    let reply = main.question_reply(&question).await.unwrap();
    assert!(main.question_reply(&question).await.is_none());
    reply
        .send(RequestUserInputResponse {
            answers: HashMap::new(),
        })
        .await
        .unwrap();
    assert!(main_inbox.is_empty());
    let submitted = timeout(Duration::from_secs(5), worker_inbox.recv())
        .await
        .unwrap()
        .unwrap();
    let SubmissionOp::Answer(answer) = submitted.op else {
        panic!("missing answer")
    };
    answer.dispatch(&session).await;
    assert!(
        timeout(Duration::from_secs(5), asking)
            .await
            .unwrap()
            .is_some()
    );
}

#[tokio::test]
async fn polyact_interrupt_withdraws_a_bound_permission_prompt() {
    let (parent, mut turn, events) = make_session_and_context_with_rx().await;
    Arc::get_mut(&mut turn).unwrap().session_source = SessionSource::Cli;
    let (main, _) = make_thread_for_session(
        Arc::clone(&parent),
        &turn,
        events.clone(),
        SessionSource::Cli,
    )
    .await;
    let main = Arc::new(main);
    let (session, work, worker_events) = make_session_and_context_with_rx().await;
    let (thread, _) = make_thread_for_session(
        Arc::clone(&session),
        &work,
        worker_events.clone(),
        SessionSource::Cli,
    )
    .await;
    let thread = Arc::new(thread);
    *session.active_turn.lock().await = Some(ActiveTurn::default());
    let step = StepContext::for_test(work);
    let profile = RequestPermissionProfile {
        network: Some(NetworkPermissions {
            enabled: Some(true),
        }),
        ..RequestPermissionProfile::default()
    };
    let mut asking = Box::pin(session.request_permissions_for_environment(
        &step,
        "grant".into(),
        PreparedPermissionRequest {
            environment_id: polyact_exec_server::LOCAL_ENVIRONMENT_ID.to_owned(),
            reason: Some("network access".into()),
            permissions: profile.clone(),
        },
        CancellationToken::new(),
    ));
    let original = tokio::select! {
        _ = &mut asking => panic!("completed before approval"),
        event = worker_events.recv() => event.unwrap(),
    };
    let token = CancellationToken::new();
    assert!(
        forward(&parent, &turn, &thread, "B #2", &original.msg, &token)
            .await
            .unwrap()
    );
    let shown = timeout(Duration::from_secs(5), events.recv())
        .await
        .unwrap()
        .unwrap();
    let EventMsg::RequestPermissions(prompt) = shown.msg else {
        panic!("missing request")
    };
    assert_eq!(prompt.permissions, profile);
    assert_eq!(prompt.turn_id, turn.sub_id);
    assert!(prompt.reason.as_deref().unwrap().contains("B #2"));
    assert!(prompt.cwd.is_some());
    let reply = main.permissions_reply(&prompt).await.unwrap();
    token.cancel();
    timeout(Duration::from_secs(5), reply.closed())
        .await
        .unwrap();
    assert!(
        timeout(Duration::from_secs(5), asking)
            .await
            .unwrap()
            .is_none()
    );
}
