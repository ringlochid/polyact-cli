use super::super::state::SendEntry;
use super::super::state::Settings;
use super::super::state::Wake;
use super::super::store::Metadata;
use super::super::workspace::Workspaces;
use super::*;
use polyact_utils_absolute_path::AbsolutePathBuf;
use tempfile::TempDir;

fn terminal(thread: &str, node: &str) -> Terminal {
    Terminal {
        thread: thread.into(),
        node: node.into(),
        turn: format!("native-{node}"),
        call: "same-call".into(),
        session: Weak::new(),
        process: Weak::new(),
        native_id: 1000,
        command: "example service".into(),
        cwd: AbsolutePathBuf::current_dir().unwrap().into(),
        yielded: false,
        collected: false,
    }
}

fn engine(temp: &TempDir) -> Engine {
    let store = Store::open(
        temp.path(),
        Metadata {
            id: "p".into(),
            cwd: temp.path().to_owned(),
            started_ms: 1,
        },
    )
    .unwrap();
    let workspaces = Workspaces::new(temp.path(), "p", temp.path()).unwrap();
    Engine::new(
        store,
        workspaces,
        Settings {
            window: 60_000,
            ..Settings::default()
        },
    )
}

fn question(engine: &mut Engine, node: &str) {
    if engine.store.view.pending.is_empty() {
        engine.store.input("task".into()).unwrap();
    }
    let view = &engine.store.view;
    let first = !view.threads.contains_key("A");
    let wake = Wake {
        id: view.next_wake(),
        events: view.wakeable(),
        sends: vec![SendEntry {
            node: node.into(),
            thread: "A".into(),
            text: "question".into(),
            title: "example".into(),
            opens: first.then(|| "main".into()),
            steer: false,
            images: vec![],
        }],
        ..Wake::default()
    };
    engine.store.record(Change::Commit { wake }).unwrap();
}

fn notice(source: &str, handle: i32) -> CommandNotice {
    CommandNotice {
        source: source.into(),
        handle,
        thread: "A".into(),
        text: format!("command {handle} from {source} finished"),
    }
}

#[test]
fn pa_0005_recipient_failure_cancel_and_crash_replay_old_exit_exactly_once() {
    for reason in [Some("worker failed"), Some("stopped (interrupted)"), None] {
        let temp = TempDir::new().unwrap();
        let mut e = engine(&temp);
        question(&mut e, "#1");
        e.start_question("#1".into()).unwrap();
        e.finish("#1", Some("started service".into()), None)
            .unwrap();
        question(&mut e, "#2");
        e.start_question("#2".into()).unwrap();
        assert!(!route(&mut e, notice("#1", FIRST_ID)).unwrap());
        assert!(!route(&mut e, notice("#1", FIRST_ID)).unwrap());
        assert!(e.store.view.pending.is_empty());
        assert_eq!(e.store.view.command_notices["#2"].len(), 1);
        if let Some(reason) = reason {
            e.finish("#2", None, Some(reason.into())).unwrap();
        }
        drop(e);
        let mut e = engine(&temp);
        assert!(e.store.view.command_notices.is_empty());
        assert!(!route(&mut e, notice("#1", FIRST_ID)).unwrap());
        let events = e.store.view.wakeable();
        assert!(matches!(events.as_slice(),
            [Event::CommandDone { thread, text }, Event::Failed { node, .. }]
            if thread == "A" && text == &notice("#1", FIRST_ID).text && node == "#2"));
        question(&mut e, "#3");
        e.start_question("#3".into()).unwrap();
        assert!(!deliver(&mut e.store, "A").unwrap());
        e.finish("#3", Some("done".into()), None).unwrap();
        drop(e);
        let e = engine(&temp);
        assert!(
            matches!(e.store.view.pending.front(), Some(Event::Answer { node, .. }) if node == "#3")
        );
        assert_eq!(e.store.view.pending.len(), 1);
    }
}

#[test]
fn pa_0005_delivered_exit_stays_in_the_original_context_after_later_failure() {
    let temp = TempDir::new().unwrap();
    let mut e = engine(&temp);
    question(&mut e, "#2");
    e.start_question("#2".into()).unwrap();
    assert!(!route(&mut e, notice("#1", FIRST_ID)).unwrap());
    assert!(deliver(&mut e.store, "A").unwrap());
    assert!(!deliver(&mut e.store, "A").unwrap());
    e.finish("#2", None, Some("failed later".into())).unwrap();
    drop(e);
    let mut e = engine(&temp);
    assert!(!route(&mut e, notice("#1", FIRST_ID)).unwrap());
    assert!(e.store.view.command_notices.is_empty());
    assert_eq!(e.store.view.pending.len(), 1);
    let (text, _) = e.store.view.threads["A"]
        .context
        .node_process("#2", 1, None);
    assert_eq!(text.matches(&notice("#1", FIRST_ID).text).count(), 1);
}

#[test]
fn pa_0005_a_ready_answer_keeps_pending_exits_for_the_scheduler() {
    let temp = TempDir::new().unwrap();
    let mut e = engine(&temp);
    question(&mut e, "#2");
    e.start_question("#2".into()).unwrap();
    assert!(!route(&mut e, notice("#1", FIRST_ID)).unwrap());
    assert!(!route(&mut e, notice("#2", FIRST_ID)).unwrap());
    e.finish("#2", Some("final reply".into()), None).unwrap();
    drop(e);
    let e = engine(&temp);
    let events = e.store.view.wakeable();
    assert!(matches!(events.as_slice(),
        [Event::CommandDone { text: first, .. }, Event::CommandDone { text: second, .. }, Event::Answer { node, .. }]
        if first != second && node == "#2"
    ));
    assert_eq!(
        e.store.view.nodes["#2"].answer.as_deref(),
        Some("final reply")
    );
}

#[tokio::test]
async fn late_exit_between_final_reply_and_turn_boundary_preserves_the_answer() {
    let temp = TempDir::new().unwrap();
    let mut e = engine(&temp);
    question(&mut e, "#1");
    e.start_question("#1".into()).unwrap();
    let worker = super::super::engine::Role {
        engine: Arc::new(tokio::sync::Mutex::new(e)),
        thread: Some("A".into()),
    };
    let answer = "The complete audit, including all findings.".repeat(60);
    let message = serde_json::from_value(serde_json::json!({
        "type":"message", "role":"assistant", "phase":"final_answer",
        "content":[{"type":"output_text","text":answer}]
    }))
    .unwrap();
    worker
        .observe(&[polyact_history::ResponseItemEnvelope::new(message)])
        .await
        .unwrap();
    {
        let mut e = worker.engine.lock().await;
        assert!(!route(&mut e, notice("#1", FIRST_ID)).unwrap());
    }
    assert!(
        !worker
            .continue_turn(false, &tokio_util::sync::CancellationToken::new())
            .await
            .unwrap()
    );
    let e = worker.engine.lock().await;
    assert_eq!(
        e.store.view.nodes["#1"].answer.as_deref(),
        Some(answer.as_str())
    );
    assert!(matches!(
        e.store.view.wakeable().as_slice(),
        [Event::CommandDone { .. }, Event::Answer { .. }]
    ));
}

fn watch(engine: &Arc<tokio::sync::Mutex<Engine>>, terminal: Terminal) -> (Publication, Exit) {
    let registry = Arc::new(Registry::default());
    let binding = Arc::new(Binding {
        parent: Weak::new(),
        engine: Arc::downgrade(engine),
        thread: terminal.thread.clone(),
        node: terminal.node.clone(),
        registry: Arc::clone(&registry),
    });
    let id = registry.lock().register(terminal).unwrap();
    let (tx, rx) = oneshot::channel();
    (
        Publication {
            binding: Arc::clone(&binding),
            id,
            yielded: tx,
        },
        Exit {
            binding,
            id,
            yielded: rx,
        },
    )
}

#[test]
fn stopping_current_node_does_not_select_old_services_or_other_threads() {
    let mut state = State::default();
    let old = state.register(terminal("A", "#1")).unwrap();
    let task = state.register(terminal("A", "#2")).unwrap();
    let other = state.register(terminal("B", "#3")).unwrap();
    assert!(old >= FIRST_ID && task != old && other != task);
    let selected = state.for_stop(Some("#2"));
    assert_eq!(selected.len(), 1);
    assert_eq!(selected[0].turn, "native-#2");
    assert!(state.register(terminal("A", "#2")).is_none());
    state.terminals.remove(&task);
    assert!(state.register(terminal("A", "#4")).unwrap() > other);
    assert!(state.terminals.contains_key(&old));
    assert!(state.terminals.contains_key(&other));
}

#[tokio::test]
async fn foreground_exit_does_not_wake_the_process() {
    let temp = TempDir::new().unwrap();
    let engine = Arc::new(tokio::sync::Mutex::new(engine(&temp)));
    let (publication, exit) = watch(&engine, terminal("A", "#1"));
    let registry = Arc::clone(&exit.binding.registry);
    drop(publication);
    exit.finished(Some(0), None).await;
    assert!(registry.lock().terminals.is_empty());
    assert!(engine.lock().await.store.view.pending.is_empty());
}

#[tokio::test]
async fn exit_racing_publication_is_recorded_exactly_once_and_survives_replay() {
    let temp = TempDir::new().unwrap();
    let engine = Arc::new(tokio::sync::Mutex::new(engine(&temp)));
    let (publication, exit) = watch(&engine, terminal("A", "#1"));
    let mut exit = Box::pin(exit.finished(Some(8), None));
    assert!(futures::poll!(&mut exit).is_pending());
    publication.publish().await;
    exit.await;
    let state = engine.lock().await;
    assert_eq!(state.store.view.pending.len(), 1);
    assert!(state.store.view.command_notices.is_empty());
    assert!(state.store.view.background.is_empty());
    let event = state.store.view.pending.front().unwrap().clone();
    assert!(matches!(&event, Event::CommandDone{thread,text}
        if thread=="A" && text.contains("1000 from A #1") && text.contains("exited with code 8")));
    drop(state);
    drop(engine);
    let reopened = Store::open(
        temp.path(),
        Metadata {
            id: "p".into(),
            cwd: temp.path().to_owned(),
            started_ms: 1,
        },
    )
    .unwrap();
    assert_eq!(reopened.view.pending.len(), 1);
    assert_eq!(reopened.view.pending.front(), Some(&event));
}

#[tokio::test]
async fn earlier_command_returns_to_the_current_node_of_the_same_thread() {
    let temp = TempDir::new().unwrap();
    let mut e = engine(&temp);
    question(&mut e, "#2");
    e.start_question("#2".into()).unwrap();
    let engine = Arc::new(tokio::sync::Mutex::new(e));
    let (publication, exit) = watch(&engine, terminal("A", "#1"));
    publication.publish().await;
    exit.finished(Some(0), None).await;
    let state = engine.lock().await;
    assert!(state.store.view.pending.is_empty());
    let notices = &state.store.view.command_notices["#2"];
    assert_eq!(notices.len(), 1);
    assert!(notices[0].text.contains("1000 from A #1"));
}

#[tokio::test]
async fn a_queued_question_does_not_consume_the_previous_commands_exit() {
    let temp = TempDir::new().unwrap();
    let mut e = engine(&temp);
    question(&mut e, "#2");
    let engine = Arc::new(tokio::sync::Mutex::new(e));
    let (publication, exit) = watch(&engine, terminal("A", "#1"));
    publication.publish().await;
    exit.finished(None, Some("service failed".into())).await;
    let state = engine.lock().await;
    assert!(state.store.view.command_notices.is_empty());
    assert!(
        matches!(state.store.view.pending.front(),Some(Event::CommandDone{thread,text})
        if thread=="A" && text.contains("service failed"))
    );
}

#[tokio::test]
async fn completed_poll_and_interrupt_do_not_generate_late_events() {
    let temp = TempDir::new().unwrap();
    let engine = Arc::new(tokio::sync::Mutex::new(engine(&temp)));
    for collected in [true, false] {
        let mut command = terminal("A", "#1");
        command.collected = collected;
        let (publication, exit) = watch(&engine, command);
        publication.publish().await;
        if !collected {
            let targets = exit.binding.registry.lock().for_stop(Some("#1"));
            assert_eq!(targets.len(), 1);
        }
        exit.finished(Some(-1), None).await;
    }
    let state = engine.lock().await;
    assert!(state.store.view.pending.is_empty());
    assert!(state.store.view.command_notices.is_empty());
}
