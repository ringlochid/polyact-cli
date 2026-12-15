use super::*;
use crate::polyact::state::Goal;
use crate::polyact::state::SendEntry;
use crate::polyact::state::Wake;
use crate::polyact::store::Metadata;
use crate::polyact::store::Store;
use crate::session::tests::make_session_and_context_with_rx;
use crate::tasks::GRACEFULL_INTERRUPTION_TIMEOUT_MS;
use crate::tasks::RegularTask;
use crate::tasks::SessionTask;
use pretty_assertions::assert_eq;
use std::time::Duration;
use tempfile::TempDir;

#[tokio::test]
async fn process_worker_reuse_waits_for_interrupt_ack_or_loop_termination() {
    use crate::agent::AgentStatus;
    use crate::session::SessionIo;
    use crate::session::submission::SubmissionOp;
    use futures::FutureExt;

    for acknowledge in [true, false] {
        let (tx_sub, submissions) = async_channel::bounded(2);
        let (_tx_event, rx_event) = async_channel::unbounded();
        let ended = CancellationToken::new();
        let io = SessionIo {
            tx_sub,
            rx_event,
            agent_status: tokio::sync::watch::channel(AgentStatus::PendingInit).1,
            session_loop_termination: ended.clone().cancelled_owned().boxed().shared(),
        };
        io.submit(Op::Interrupt).await.unwrap();
        let mut drain = std::pin::pin!(io.interrupt_process_worker());
        assert!(futures::poll!(drain.as_mut()).is_pending());
        assert!(matches!(
            submissions.try_recv().unwrap().op,
            SubmissionOp::Protocol(op) if matches!(*op, Op::Interrupt)
        ));
        let SubmissionOp::InterruptProcessWorker(reply) = submissions.try_recv().unwrap().op else {
            panic!("expected an ordered worker interruption");
        };
        // Neither successful queueing nor an empty submission queue is an
        // indication that the native callback has finished.
        assert!(futures::poll!(drain.as_mut()).is_pending());
        if acknowledge {
            reply.send(()).unwrap();
        } else {
            drop(reply);
            assert!(futures::poll!(drain.as_mut()).is_pending());
            ended.cancel();
        }
        tokio::time::timeout(Duration::from_secs(1), drain)
            .await
            .unwrap();
    }
}

fn engine(root: &TempDir) -> Engine {
    let store = Store::open(
        root.path(),
        Metadata {
            id: "p".into(),
            cwd: root.path().to_owned(),
            started_ms: 1,
        },
    )
    .unwrap();
    Engine::new(
        store,
        Workspaces::new(root.path(), "p", root.path()).unwrap(),
        Settings {
            window: 128_000,
            ..Settings::default()
        },
    )
}

#[test]
fn pi_resumed_window_is_bounded_and_switches_only_affect_new_nodes() {
    let root = TempDir::new().unwrap();
    let mut e = engine(&root);
    let host = e.settings.clone();
    new_work(&mut e, &["A", "B"]);
    e.start_question("#1".into()).unwrap();
    for (model, expected) in [
        ("pi/vercel-ai-gateway/spacexai/grok-voice-3.0", 3891),
        ("pi/deepseek/deepseek-flash", 128_000),
    ] {
        e.store
            .record(Change::Model {
                scheduler: false,
                settings: Settings {
                    model: model.into(),
                    window: 500_000,
                    effort: None,
                },
            })
            .unwrap();
        refresh_roles(&mut e, host.clone());
        assert_eq!(e.window(), expected);
        assert_eq!(e.admitted(Some("A")).unwrap().window, 128_000);
        if expected == 3891 {
            e.start_question("#2".into()).unwrap();
        }
        assert_eq!(e.admitted(Some("B")).unwrap().window, 3891);
    }
}

#[test]
fn process_turn_refresh_only_changes_inherited_roles() {
    let root = TempDir::new().unwrap();
    let mut e = engine(&root);
    let pinned = Settings {
        model: "selected".into(),
        window: 80_000,
        ..Settings::default()
    };
    let next = Settings {
        model: "host".into(),
        window: 420_000,
        effort: Some("medium".into()),
    };
    e.store
        .record(Change::Model {
            scheduler: false,
            settings: pinned.clone(),
        })
        .unwrap();
    refresh_roles(&mut e, next.clone());
    assert_eq!(e.settings, next);
    assert_eq!(e.thread_settings, pinned);
    assert_eq!(e.window(), 80_000);
}

fn new_work(e: &mut Engine, threads: &[&str]) {
    e.store.input("task".into()).unwrap();
    let mut wake = Wake {
        id: e.store.view.next_wake(),
        events: e.store.view.wakeable(),
        ..Wake::default()
    };
    for thread in threads {
        let node = e.store.view.next_question();
        let opens = !e.store.view.threads.contains_key(*thread);
        e.store
            .record(Change::Reserve {
                question: true,
                thread: opens,
                workspace: false,
            })
            .unwrap();
        wake.sends.push(SendEntry {
            thread: (*thread).into(),
            node,
            title: "check".into(),
            text: "question".into(),
            opens: opens.then(|| "main".into()),
            images: Vec::new(),
            steer: false,
        });
    }
    e.store.record(Change::Commit { wake }).unwrap();
}

fn started(root: &TempDir) -> Engine {
    let mut e = engine(root);
    new_work(&mut e, &["A", "B"]);
    e.start_question("#1".into()).unwrap();
    e.store
        .record(Change::Goal {
            goal: Some(Goal {
                created_at: 1,
                updated_at: 1,
                objective: "task".into(),
                status: "active".into(),
                token_budget: None,
                started_at_tokens: 0,
            }),
        })
        .unwrap();
    e.store.input("steer during work".into()).unwrap();
    e.start_wake().unwrap();
    e
}

fn assert_stopped(e: &Engine) {
    let v = &e.store.view;
    assert!(e.awake.is_none());
    assert!(v.queue.is_empty());
    assert_eq!(v.nodes["#2"].status, Status::Cancelled);
    assert_eq!(v.nodes["#1"].status, Status::Uncommitted);
    assert!(
        v.nodes["#1"]
            .failure
            .as_deref()
            .unwrap()
            .starts_with("stopped")
    );
    assert_eq!(v.goal.as_ref().unwrap().status, "paused");
    assert_eq!(v.scheduler_calls_failed, 0);
    assert_eq!(v.pending.len(), 2);
    assert!(
        matches!(v.pending.front(), Some(Event::User { text, .. }) if text == "steer during work")
    );
    assert!(matches!(v.pending.back(), Some(Event::Failed { node, .. }) if node == "#1"));
}

#[tokio::test]
async fn pa_0001_forced_teardown_settles_live_and_queued_work_before_resume() {
    let root = TempDir::new().unwrap();
    let engine = Arc::new(Mutex::new(started(&root)));
    let (session, turn, _events) = make_session_and_context_with_rx().await;
    let drive = turn.extension_data.get_or_init(Drive::default);
    let owner = session
        .services
        .thread_extension_data
        .get_or_init(Owner::default);
    let process = Process {
        engine: Arc::clone(&engine),
        workers: HashMap::new(),
        drive_owner: Some(Arc::clone(&drive)),
        scheduler: None,
        stopping: Vec::new(),
        display: Default::default(),
        refresh: None,
        refresh_revision: 0,
        #[cfg(windows)]
        output_access: Arc::new(OnceCell::new()),
    };
    assert!(owner.0.set(Mutex::new(process)).is_ok());
    let entered = CancellationToken::new();
    let blocked = entered.clone();
    let holder = Arc::clone(&owner);
    let mut task = tokio::spawn(async move {
        let _guard = holder.0.get().unwrap().lock().await;
        blocked.cancel();
        std::future::pending::<()>().await;
    });
    entered.cancelled().await;
    assert!(
        tokio::time::timeout(
            Duration::from_millis(GRACEFULL_INTERRUPTION_TIMEOUT_MS),
            &mut task
        )
        .await
        .is_err()
    );
    task.abort();
    assert!(task.await.unwrap_err().is_cancelled());
    RegularTask::new()
        .abort(session.clone(), turn.clone())
        .await;
    assert!(drive.settled.is_cancelled());
    assert_stopped(&*engine.lock().await);
    // An old callback cannot wait behind, or clean up, the next owner's work.
    {
        let mut process = owner.0.get().unwrap().lock().await;
        process.drive_owner = Some(Arc::new(Drive::default()));
        tokio::time::timeout(Duration::from_secs(1), interrupt_process(&session, &turn))
            .await
            .unwrap()
            .unwrap();
        assert!(!process.drive_owner.as_ref().unwrap().settled.is_cancelled());
    }
    drop(owner);
    session.services.thread_extension_data.remove::<Owner>();
    drop(session);
    drop(engine);
    assert_stopped(&self::engine(&root));
}

#[test]
fn pa_0001_interrupted_projection_is_idempotent_before_and_after_replay() {
    let root = TempDir::new().unwrap();
    let mut e = started(&root);
    settle_interrupted(&mut e).unwrap();
    settle_interrupted(&mut e).unwrap();
    assert_stopped(&e);
    drop(e);
    let mut e = engine(&root);
    settle_interrupted(&mut e).unwrap();
    assert_stopped(&e);
}

#[test]
fn pa_0002_abandon_after_staging_retries_the_whole_wake_without_reusing_ids() {
    let root = TempDir::new().unwrap();
    let mut e = engine(&root);
    new_work(&mut e, &["A"]);
    e.start_question("#1".into()).unwrap();
    e.finish("#1", Some("first answer".into()), None).unwrap();
    let wake = Wake {
        id: e.store.view.next_wake(),
        events: e.store.view.wakeable(),
        ..Wake::default()
    };
    e.store.record(Change::Commit { wake }).unwrap();
    e.store.input("follow up".into()).unwrap();
    e.start_wake().unwrap();
    e.store
        .record(Change::Reserve {
            question: true,
            thread: false,
            workspace: false,
        })
        .unwrap();
    e.awake.as_mut().unwrap().draft.wake.sends.push(SendEntry {
        node: "#2".into(),
        thread: "A".into(),
        title: "new".into(),
        text: "new question".into(),
        images: Vec::new(),
        opens: None,
        steer: false,
    });
    let change = e.store.view.abandoned_change("#1", "wrong result").unwrap();
    e.store.record(change).unwrap();
    e.close_wake(true, false).unwrap();
    assert!(!e.store.view.nodes.contains_key("#2"));
    assert!(e.store.view.queue.is_empty());
    assert_eq!(e.store.view.scheduler_calls_failed, 0);
    drop(e);
    let mut e = engine(&root);
    assert_eq!(e.store.view.next_question(), "#3");
    assert_eq!(e.store.view.next_wake(), "S3");
    assert_eq!(e.store.view.threads["A"].closed_by.as_deref(), Some("#1"));
    e.start_wake().unwrap();
    assert!(
        matches!(e.awake.as_ref().unwrap().draft.wake.events.as_slice(),
        [Event::User {text, ..}, Event::Abandoned { node, reason }]
        if text == "follow up" && node == "#1" && reason == "wrong result")
    );
}

#[tokio::test]
async fn slow_checkout_does_not_hold_the_engine_and_cancellation_preserves_the_writer_fence() {
    let dir = TempDir::new().unwrap();
    let mut state = engine(&dir);
    new_work(&mut state, &["A", "B"]);
    state.start_question("#1".into()).unwrap();
    state.start_question("#2".into()).unwrap();
    let ws = state.workspaces.clone();
    let token = CancellationToken::new();
    let (started, ready) = tokio::sync::oneshot::channel();
    let (release, held) = std::sync::mpsc::channel();
    let slow = checkout_job(&ws, &token, move |_| {
        let _ = started.send(());
        held.recv_timeout(Duration::from_secs(10)).unwrap();
        Ok(())
    });
    tokio::pin!(slow);
    tokio::select! {
        result = &mut slow => panic!("checkout finished too soon: {result:?}"),
        result = ready => result.unwrap()
    }
    state.store.input("What is the status?".into()).unwrap();
    let node = state.start_wake().unwrap();
    assert_eq!(node, "S2");
    let wake = &state.awake.as_ref().unwrap().draft.wake;
    assert!(matches!(wake.events.as_slice(), [Event::User {id,..}] if id == "u2"));
    token.cancel();
    assert!(slow.await.is_err());
    assert!(ws.checkout.try_lock().is_err());
    let cancelled = CancellationToken::new();
    cancelled.cancel();
    let attempt = checkout_job(&ws, &cancelled, |_| -> std::io::Result<()> {
        panic!("a cancelled waiter entered its workspace")
    });
    assert!(attempt.await.is_err());
    release.send(()).unwrap();
    let next = CancellationToken::new();
    tokio::time::timeout(Duration::from_secs(3), checkout_job(&ws, &next, |_| Ok(())))
        .await
        .unwrap()
        .unwrap();
    state.close_wake(true, false).unwrap();
    assert_eq!(state.store.view.users.len(), 2);
    assert!(state.store.view.pending.is_empty());
}

#[tokio::test]
async fn pending_workspace_refresh_cannot_block_a_follow_up_or_report_a_false_merge() {
    let (release, wait) = tokio::sync::oneshot::channel();
    let mut slot: Option<WorkspaceJob> = Some(tokio::spawn(async move {
        wait.await.unwrap();
        Ok(vec!["Workspace w1: has unmerged changes.".to_owned()])
    }));
    for user in [true, false] {
        let notes = tokio::time::timeout(Duration::from_secs(1), refresh_notes(&mut slot, user))
            .await
            .unwrap();
        assert!(notes[0].contains("pending"));
        assert!(slot.is_some());
    }
    release.send(()).unwrap();
    let notes = refresh_notes(&mut slot, false).await;
    assert!(slot.is_none());
    assert!(notes[1].contains("has unmerged changes"));
}

fn stage_correction(e: &mut Engine) {
    e.store.input("Use 17 instead.".into()).unwrap();
    e.start_wake().unwrap();
    e.awake.as_mut().unwrap().draft.wake.sends.push(SendEntry {
        node: "#1".into(),
        thread: "A".into(),
        title: "correct".into(),
        text: "PRIVATE_FIX 17".into(),
        images: Vec::new(),
        opens: None,
        steer: true,
    });
}

#[test]
fn startup_failure_before_commit_retries_the_correction_with_the_failure() {
    let root = TempDir::new().unwrap();
    let mut e = engine(&root);
    new_work(&mut e, &["A"]);
    e.start_question("#1".into()).unwrap();
    stage_correction(&mut e);
    e.finish("#1", None, Some("checkout failed".into()))
        .unwrap();
    e.close_wake(true, false).unwrap();
    assert!(e.store.view.steers.is_empty());
    assert_eq!(e.store.view.wakes.len(), 1);
    e.start_wake().unwrap();
    assert!(
        matches!(e.awake.as_ref().unwrap().draft.wake.events.as_slice(),
        [Event::User {text,..}, Event::Failed { node,.. }]
        if text == "Use 17 instead." && node == "#1")
    );
}

#[test]
fn interrupted_start_after_commit_reports_the_undelivered_steer_once() {
    for failure in ["checkout failed", "stopped (interrupted)"] {
        let root = TempDir::new().unwrap();
        let mut e = engine(&root);
        new_work(&mut e, &["A", "B"]);
        e.start_question("#1".into()).unwrap();
        e.start_question("#2".into()).unwrap();
        stage_correction(&mut e);
        e.close_wake(true, false).unwrap();
        assert_eq!(e.store.view.steers.len(), 1);
        e.finish("#1", None, Some(failure.into())).unwrap();
        assert_eq!(e.store.view.nodes["#2"].status, Status::Running);
        assert!(e.store.view.steers.is_empty());
        e.finish("#2", Some("unrelated".into()), None).unwrap();
        drop(e);
        let e = engine(&root);
        assert!(matches!(e.store.view.wakeable().as_slice(),
            [Event::Failed {node,error,..},Event::Answer{..}] if node=="#1"
                && error.contains("Undelivered scheduler instructions from S2")
                && !error.contains("PRIVATE_FIX")));
    }
}

#[test]
fn a_worker_finishing_after_a_scan_started_invalidates_its_clean_result() {
    let root = TempDir::new().unwrap();
    let mut e = engine(&root);
    new_work(&mut e, &["A"]);
    e.start_question("#1".into()).unwrap();
    let revision = e.store.view.workspace_revision;
    publish_workspace_notes(&mut e.store.view, revision, vec!["w1 clean".into()]);
    assert_eq!(e.store.view.workspace_notes, ["w1 clean"]);
    e.finish("#1", Some("committed edits".into()), None)
        .unwrap();
    assert!(e.store.view.workspace_notes[0].contains("pending"));
    publish_workspace_notes(&mut e.store.view, revision, vec!["w1 clean".into()]);
    assert!(e.store.view.workspace_notes[0].contains("pending"));
    assert!(!e.store.view.workspace_notes[0].contains("clean"));
}
