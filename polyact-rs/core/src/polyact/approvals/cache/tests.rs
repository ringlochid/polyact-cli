use super::*;
use crate::environment_selection::TurnEnvironmentState;
use crate::guardian::GuardianReviewContext;
use crate::session::tests::make_session_and_context;
use crate::session::turn_context::TurnContext;
use crate::tools::sandboxing::with_cached_approval;
use polyact_exec_server::LOCAL_ENVIRONMENT_ID;
use polyact_protocol::protocol::ReviewDecision;
use polyact_tools::ToolName;
use polyact_utils_path_uri::PathUri;
use pretty_assertions::assert_eq;

async fn worker(parent: &Session) -> Session {
    let (worker, _) = make_session_and_context().await;
    let mut init = ExtensionDataInit::new();
    attach_cache(parent, &mut init);
    worker
        .services
        .thread_extension_data
        .insert_arc(init.get::<WorkerCaches>().expect("worker attachment"));
    worker
}

fn context(turn: &Arc<TurnContext>) -> ApprovalContext {
    let mut review = GuardianReviewContext::from(turn);
    review.approval_policy = AskForApproval::OnRequest;
    review.approvals_reviewer = ApprovalsReviewer::User;
    ApprovalContext {
        exec_requirement: None,
        review_context: review,
        cancellation_token: None,
        call_id: "call".to_string(),
        tool_name: ToolName::plain("exec_command"),
        strict_auto_review: false,
        approval_reason: None,
        retry_reason: None,
        network_approval_context: None,
    }
}

async fn approve(
    session: &Session,
    context: &ApprovalContext,
    tool: &str,
    keys: Vec<&str>,
    if_prompted: ReviewDecision,
) -> ReviewDecision {
    with_cached_approval(
        &session.services,
        context,
        LOCAL_ENVIRONMENT_ID,
        tool,
        keys,
        || async move { if_prompted },
    )
    .await
}

#[tokio::test]
async fn session_approval_matches_native_keys_only_inside_the_same_process() {
    let (owner, turn) = make_session_and_context().await;
    let a = worker(&owner).await;
    let b = worker(&owner).await;
    let other = worker(&a).await;
    let ctx = context(&Arc::new(turn));
    let allowed = ReviewDecision::ApprovedForSession;
    let once = ReviewDecision::Approved;
    assert_eq!(
        approve(&a, &ctx, "unified_exec", vec!["command"], allowed.clone()).await,
        allowed
    );
    assert_eq!(
        approve(&b, &ctx, "unified_exec", vec!["command"], once.clone()).await,
        allowed
    );
    for session in [&owner, &other] {
        assert_eq!(
            approve(session, &ctx, "unified_exec", vec!["command"], once.clone()).await,
            once
        );
    }
    assert_eq!(
        approve(&b, &ctx, "apply_patch", vec!["command"], once.clone()).await,
        once
    );
    assert_eq!(
        approve(&b, &ctx, "unified_exec", vec!["different"], once.clone()).await,
        once
    );
    assert_eq!(
        approve(&a, &ctx, "apply_patch", vec!["a", "b"], allowed.clone()).await,
        allowed
    );
    assert_eq!(
        approve(&b, &ctx, "apply_patch", vec!["a"], once.clone()).await,
        allowed
    );
    assert_eq!(
        approve(&b, &ctx, "apply_patch", vec!["a", "c"], once.clone()).await,
        once
    );
}

#[tokio::test]
async fn one_time_approvals_and_rejections_never_grant_other_workers_access() {
    let (owner, turn) = make_session_and_context().await;
    let a = worker(&owner).await;
    let b = worker(&owner).await;
    let ctx = context(&Arc::new(turn));
    for decision in [
        ReviewDecision::Approved,
        ReviewDecision::denied("rejected"),
        ReviewDecision::Abort,
    ] {
        let result = approve(&a, &ctx, "unified_exec", vec!["cmd"], decision.clone()).await;
        assert_eq!(result, decision);
        let rejected = ReviewDecision::denied("no new approval");
        assert_eq!(
            approve(&b, &ctx, "unified_exec", vec!["cmd"], rejected.clone()).await,
            rejected
        );
    }
}

#[tokio::test]
async fn overlapping_requests_recheck_only_explicit_session_approvals_after_waiting() {
    let (owner, turn) = make_session_and_context().await;
    let a = worker(&owner).await;
    let b = worker(&owner).await;
    let ctx = context(&Arc::new(turn));
    let (tx, rx) = tokio::sync::oneshot::channel();
    let mut first = Box::pin(with_cached_approval(
        &a.services,
        &ctx,
        LOCAL_ENVIRONMENT_ID,
        "apply_patch",
        vec!["b", "a", "b"],
        || async move { rx.await.unwrap() },
    ));
    assert!(futures::poll!(first.as_mut()).is_pending());
    let mut second = Box::pin(with_cached_approval(
        &b.services,
        &ctx,
        LOCAL_ENVIRONMENT_ID,
        "apply_patch",
        vec!["a", "b"],
        || async { panic!("a session grant should suppress the second prompt") },
    ));
    assert!(futures::poll!(second.as_mut()).is_pending());
    // A different key or tool scope must not wait for this prompt.
    for (tool, key) in [("apply_patch", "c"), ("unified_exec", "a")] {
        let result = tokio::time::timeout(
            std::time::Duration::from_secs(1),
            approve(&b, &ctx, tool, vec![key], ReviewDecision::Approved),
        )
        .await
        .unwrap();
        assert_eq!(result, ReviewDecision::Approved);
    }
    tx.send(ReviewDecision::ApprovedForSession).unwrap();
    assert_eq!(first.await, ReviewDecision::ApprovedForSession);
    assert_eq!(second.await, ReviewDecision::ApprovedForSession);
}

#[tokio::test]
async fn concurrent_once_denied_and_cancelled_requests_do_not_share_permission() {
    let (owner, turn) = make_session_and_context().await;
    let a = worker(&owner).await;
    let b = worker(&owner).await;
    let ctx = context(&Arc::new(turn));
    for result in [
        ReviewDecision::Approved,
        ReviewDecision::denied("no"),
        ReviewDecision::Abort,
    ] {
        let (tx, rx) = tokio::sync::oneshot::channel();
        let mut first = Box::pin(with_cached_approval(
            &a.services,
            &ctx,
            LOCAL_ENVIRONMENT_ID,
            "unified_exec",
            vec!["cmd"],
            || async move { rx.await.unwrap() },
        ));
        assert!(futures::poll!(first.as_mut()).is_pending());
        let denied = ReviewDecision::denied("independent");
        let mut second = Box::pin(approve(
            &b,
            &ctx,
            "unified_exec",
            vec!["cmd"],
            denied.clone(),
        ));
        assert!(futures::poll!(second.as_mut()).is_pending());
        tx.send(result.clone()).unwrap();
        assert_eq!(first.await, result);
        assert_eq!(second.await, denied);
    }
    let mut owner_wait = Box::pin(with_cached_approval(
        &a.services,
        &ctx,
        LOCAL_ENVIRONMENT_ID,
        "unified_exec",
        vec!["cmd"],
        std::future::pending,
    ));
    assert!(futures::poll!(owner_wait.as_mut()).is_pending());
    let mut cancelled = ctx.clone();
    let cancel = tokio_util::sync::CancellationToken::new();
    cancelled.cancellation_token = Some(cancel.clone());
    let mut waiting = Box::pin(approve(
        &b,
        &cancelled,
        "unified_exec",
        vec!["cmd"],
        ReviewDecision::ApprovedForSession,
    ));
    assert!(futures::poll!(waiting.as_mut()).is_pending());
    cancel.cancel();
    assert_eq!(waiting.await, ReviewDecision::Abort);
    drop(owner_wait);
    assert_eq!(
        approve(
            &b,
            &ctx,
            "unified_exec",
            vec!["cmd"],
            ReviewDecision::Approved
        )
        .await,
        ReviewDecision::Approved
    );
}

#[tokio::test]
async fn changed_workspace_permissions_and_review_modes_never_reuse_a_grant() {
    let (owner, turn) = make_session_and_context().await;
    let a = worker(&owner).await;
    let turn = Arc::new(turn);
    let initial = context(&turn);
    let cache = |ctx: &ApprovalContext| {
        worker_cache(&a.services, ctx, LOCAL_ENVIRONMENT_ID, "unified_exec")
    };
    let original = cache(&initial).expect("ordinary local approval");
    let mut changed = initial.clone();
    changed.review_context.approval_policy = AskForApproval::UnlessTrusted;
    assert!(!Arc::ptr_eq(&original, &cache(&changed).unwrap()));
    for change_cwd in [true, false] {
        let mut environments = turn.initial_environments.clone();
        let TurnEnvironmentState::Ready(env) = &mut environments.environments[0] else {
            panic!("expected a ready local environment");
        };
        if change_cwd {
            env.selection.cwd = PathUri::from_abs_path(&turn.config.cwd.join("different"));
        } else {
            let previous = env.config().allow_login_shell;
            env.config_mut().allow_login_shell = !previous;
        }
        let mut ctx = context(&turn);
        let mut review = GuardianReviewContext::from_resolved_settings(
            Arc::clone(&turn),
            &turn.initial_settings,
            &environments,
            None,
        );
        review.approval_policy = initial.review_context.approval_policy;
        review.approvals_reviewer = initial.review_context.approvals_reviewer;
        ctx.review_context = review;
        assert!(!Arc::ptr_eq(&original, &cache(&ctx).unwrap()));
    }
    let mut fresh = initial.clone();
    fresh.exec_requirement = Some(ExecApprovalRequirement::NeedsHumanApproval { reason: None });
    assert!(cache(&fresh).is_none());
    let mut retry = initial.clone();
    retry.retry_reason = Some("retry".into());
    assert!(cache(&retry).is_none());
    let mut strict = initial.clone();
    strict.strict_auto_review = true;
    assert!(cache(&strict).is_none());
    let mut automatic = initial.clone();
    automatic.review_context.approvals_reviewer = ApprovalsReviewer::AutoReview;
    assert!(cache(&automatic).is_none());
    assert!(worker_cache(&a.services, &initial, "remote", "unified_exec").is_none());
    assert!(worker_cache(&a.services, &initial, LOCAL_ENVIRONMENT_ID, "mcp").is_none());
    assert!(Arc::ptr_eq(&original, &cache(&initial).unwrap()));
}
