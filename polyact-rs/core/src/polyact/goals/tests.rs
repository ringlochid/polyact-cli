use super::*;
use polyact_utils_absolute_path::AbsolutePathBuf;
use tempfile::tempdir;

mod revisions;

fn open(
    home: &Path,
    id: ThreadId,
    cwd: PathBuf,
    ephemeral: bool,
    settings: Settings,
) -> io::Result<Opened> {
    let pool = WorktreeSettings::for_cli(home, None).map_err(io::Error::other)?;
    open_with_pool(home, id, cwd, ephemeral, settings, pool)
}

fn goal() -> Goal {
    update(
        None,
        100,
        Some("  finish the report  "),
        None,
        Some(Some(500)),
        None,
        20,
    )
    .unwrap()
}

#[test]
fn objective_and_budget_validation_matches_native_goal_contract() {
    assert!(update(None, 0, None, Some(ThreadGoalStatus::Paused), None, None, 0).is_err());
    for objective in ["   ".to_string(), "x".repeat(4001)] {
        assert!(update(None, 0, Some(&objective), None, None, None, 1).is_err());
    }
    for bad in [-1, 0, 101] {
        assert!(update(None, 0, Some("goal"), None, Some(Some(bad)), Some(100), 1).is_err());
    }
    let goal = update(None, 30, Some("goal"), None, None, Some(100), 1).unwrap();
    assert_eq!(goal.token_budget, Some(100));
    assert_eq!(goal.started_at_tokens, 30);
    assert_eq!(goal.status, "active");
}

#[test]
fn omission_keeps_current_budget_null_restores_the_managed_default() {
    let goal = goal();
    assert_eq!(goal.objective, "finish the report");
    let edited = update(Some(&goal), 200, Some("revised"), None, None, None, 42).unwrap();
    assert_eq!(edited.started_at_tokens, 100);
    assert_eq!(edited.created_at, 20);
    assert_eq!(edited.updated_at, 42);
    assert_eq!(edited.token_budget, Some(500));
    assert_eq!(edited.objective, "revised");
    assert_eq!(
        update(Some(&goal), 200, None, None, Some(None), None, 43)
            .unwrap()
            .token_budget,
        None
    );
    let capped = update(Some(&goal), 200, None, None, Some(None), Some(80), 44).unwrap();
    assert_eq!(capped.token_budget, Some(80));
    assert_eq!(capped.status, "budget_limited");
}

#[test]
fn exhausted_goals_cannot_resume_until_the_budget_allows_it() {
    let limited = update(
        Some(&goal()),
        600,
        None,
        Some(ThreadGoalStatus::Active),
        None,
        None,
        30,
    )
    .unwrap();
    assert_eq!(limited.status, "budget_limited");
    let edited = update(Some(&limited), 600, Some("revised"), None, None, None, 31).unwrap();
    assert_eq!(edited.status, "budget_limited");
    let resumed = update(
        Some(&limited),
        600,
        None,
        Some(ThreadGoalStatus::Active),
        Some(Some(600)),
        None,
        32,
    )
    .unwrap();
    assert_eq!(resumed.status, "active");
    assert_eq!(resumed.started_at_tokens, 100);
    for status in [
        ThreadGoalStatus::Paused,
        ThreadGoalStatus::Blocked,
        ThreadGoalStatus::UsageLimited,
        ThreadGoalStatus::Complete,
    ] {
        let goal = update(Some(&goal()), 700, None, Some(status), None, None, 42).unwrap();
        assert_eq!(status_of(&goal.status).unwrap(), status);
    }
}

#[tokio::test]
async fn new_process_uses_config_while_resume_uses_the_journal_identity() {
    let root = tempdir().unwrap();
    let (session, _) = crate::session::tests::make_session_and_context().await;
    let mut config = Arc::unwrap_or_clone(session.get_config().await);
    config.polyact_home = AbsolutePathBuf::from_absolute_path(root.path()).unwrap();
    config.scheduler = true;
    let id = ThreadId::new();
    for (source, creating, expected) in [
        (SessionSource::Cli, true, true),
        (SessionSource::Exec, true, true),
        (SessionSource::VSCode, true, true),
        (SessionSource::Cli, false, false),
        (SessionSource::Custom("other".into()), true, false),
    ] {
        let store = ExtensionData::new(id.to_string());
        mark_owner(&store, &source, &config, id, creating);
        assert_eq!(uses_process_runtime(&store), expected);
    }
    config.scheduler = false;
    let path = directory(root.path(), id);
    std::fs::create_dir_all(&path).unwrap();
    std::fs::write(path.join("journal.lock"), []).unwrap();
    let resumed = ExtensionData::new(id.to_string());
    mark_owner(&resumed, &SessionSource::Cli, &config, id, false);
    assert!(uses_process_runtime(&resumed));
    let native = ExtensionData::new(id.to_string());
    mark_owner(&native, &SessionSource::Cli, &config, id, true);
    assert!(!uses_process_runtime(&native));
}

#[tokio::test]
async fn cold_goal_requires_an_existing_complete_process_header() {
    let root = tempdir().unwrap();
    let cwd = root.path().join("real-project");
    std::fs::create_dir(&cwd).unwrap();
    for initial in [
        None,
        Some(&b""[..]),
        Some(&b"{\"version\":1,\"record\":"[..]),
    ] {
        let id = ThreadId::new();
        let dir = directory(root.path(), id);
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("journal.lock"), []).unwrap();
        let journal = dir.join("journal.jsonl");
        if let Some(bytes) = initial {
            std::fs::write(&journal, bytes).unwrap();
        }
        let error = stored_goal(root.path(), id).await.unwrap_err();
        assert_eq!(
            error.kind(),
            if initial.is_some() {
                io::ErrorKind::InvalidData
            } else {
                io::ErrorKind::NotFound
            }
        );
        assert_eq!(std::fs::read(&journal).ok().as_deref(), initial);
        let opened = open(root.path(), id, cwd.clone(), false, Settings::default()).unwrap();
        let expected = opened.engine.lock().await.store.meta.clone();
        assert_eq!(expected.cwd, cwd);
        assert!(expected.started_ms > 0);
        drop(opened);
        assert_eq!(
            Store::open_existing(&dir, &id.to_string()).unwrap().meta,
            expected
        );
    }
}

#[tokio::test]
async fn goal_snapshot_replays_across_cold_open_without_native_state() {
    let root = tempdir().unwrap();
    let id = ThreadId::new();
    let cwd = root.path().join("project");
    std::fs::create_dir(&cwd).unwrap();
    let opened = open(root.path(), id, cwd.clone(), false, Settings::default()).unwrap();
    let expected = {
        let mut engine = opened.engine.lock().await;
        assert_eq!(engine.store.meta.cwd, cwd);
        engine
            .store
            .record(Change::Tokens {
                node: "#1".into(),
                window: 60000,
                response: "r1".into(),
                reader: "A".into(),
                input: 150,
                cached: 80,
                output: 10,
            })
            .unwrap();
        engine
            .store
            .record(Change::Goal { goal: Some(goal()) })
            .unwrap();
        let snapshot = snapshot(&engine.store, id).unwrap().unwrap();
        assert_eq!(snapshot.thread_id, id);
        assert_eq!(snapshot.tokens_used, 60);
        assert_eq!(snapshot.status, ThreadGoalStatus::Active);
        assert_eq!(snapshot.created_at, 20);
        snapshot
    };
    drop(opened);
    assert_eq!(
        stored_goal(root.path(), id).await.unwrap(),
        Some(expected.clone())
    );
    let owner = Owner::default();
    assert!(owner.remember(Some(expected.clone())));
    assert!(!owner.remember(Some(expected)));
    assert!(owner.remember(None));
    let reopened = open(root.path(), id, cwd, false, Settings::default()).unwrap();
    reopened
        .engine
        .lock()
        .await
        .store
        .record(Change::Goal { goal: None })
        .unwrap();
    drop(reopened);
    assert!(stored_goal(root.path(), id).await.unwrap().is_none());
}

#[test]
fn ephemeral_process_does_not_share_or_retain_a_persistent_directory() {
    let root = tempdir().unwrap();
    let id = ThreadId::new();
    let opened = open(
        root.path(),
        id,
        root.path().to_path_buf(),
        true,
        Settings::default(),
    )
    .unwrap();
    let path = opened._temporary.as_ref().unwrap().path().to_path_buf();
    assert!(path.join("journal.lock").is_file());
    assert!(!stored(root.path(), id));
    drop(opened);
    assert!(!path.exists());
}
