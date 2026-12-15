use super::*;
use crate::polyact::journal::Journal;
use crate::polyact::state::Event;
use crate::polyact::state::Wake;
use crate::polyact::store::Entry;
use serde_json::Value;
use serde_json::json;
use tokio_util::sync::CancellationToken;

fn scheduler(root: &Path, id: ThreadId) -> Role {
    let settings = Settings {
        window: 128_000,
        ..Settings::default()
    };
    Role {
        engine: open(root, id, root.to_owned(), false, settings)
            .unwrap()
            .engine,
        thread: None,
    }
}

fn set(engine: &mut Engine, status: Option<&str>) {
    let goal = status.map(|status| Goal {
        status: status.to_owned(),
        started_at_tokens: 0,
        ..goal()
    });
    engine.store.record(Change::Goal { goal }).unwrap();
}

fn charge(engine: &mut Engine, amount: u64, id: &str) {
    engine
        .store
        .record(Change::Tokens {
            node: "S1".into(),
            window: 128_000,
            response: id.to_owned(),
            reader: "S1".into(),
            input: amount,
            cached: 0,
            output: 0,
        })
        .unwrap();
}

#[tokio::test]
async fn identical_user_replacement_fences_staged_status_without_losing_user_wake() {
    for read_again in [false, true] {
        let root = tempdir().unwrap();
        let id = ThreadId::new();
        let role = scheduler(root.path(), id);
        {
            let mut e = role.engine.lock().await;
            set(&mut e, Some("active"));
            e.store.input("continue the report".into()).unwrap();
            e.start_wake().unwrap();
        }
        role.tool("update_goal", json!({"status": "complete"}))
            .await
            .unwrap();
        {
            let mut e = role.engine.lock().await;
            let old = e.store.view.goal.clone();
            set(&mut e, None);
            set(&mut e, Some("active"));
            assert_eq!(e.store.view.goal, old);
        }
        if read_again {
            let current = role.tool("get_goal", json!({})).await.unwrap();
            assert_eq!(
                serde_json::from_str::<Value>(&current).unwrap()["goal"]["status"],
                "active"
            );
            assert!(
                role.tool("update_goal", json!({"status": "paused"}))
                    .await
                    .is_err()
            );
        }
        let mut e = role.engine.lock().await;
        e.close_wake(true, false).unwrap();
        assert_eq!(e.store.view.goal.as_ref().unwrap().status, "active");
        assert_eq!(e.store.view.users.len(), 1);
        assert!(e.store.view.pending.is_empty());
    }
}

#[tokio::test]
async fn an_explicit_clear_fences_an_unpublished_creation() {
    let root = tempdir().unwrap();
    let id = ThreadId::new();
    let role = scheduler(root.path(), id);
    {
        let mut e = role.engine.lock().await;
        e.store.input("set a goal".into()).unwrap();
        e.start_wake().unwrap();
    }
    role.tool("create_goal", json!({"objective":"draft"}))
        .await
        .unwrap();
    let mut e = role.engine.lock().await;
    assert!(e.store.view.goal.is_none());
    set(&mut e, None);
    e.close_wake(true, false).unwrap();
    assert!(e.store.view.goal.is_none());
    assert!(e.store.view.pending.is_empty());
}

#[tokio::test]
async fn edit_replaces_the_continuation_text_and_budget_before_dispatch() {
    let root = tempdir().unwrap();
    let role = scheduler(root.path(), ThreadId::new());
    let mut e = role.engine.lock().await;
    set(&mut e, Some("active"));
    e.goal_if_idle(true).unwrap();
    let edited = update(
        e.store.view.goal.as_ref(),
        0,
        Some("publish the appendix"),
        None,
        Some(Some(250)),
        None,
        21,
    )
    .unwrap();
    e.store.record(Change::Goal { goal: Some(edited) }).unwrap();
    e.goal_if_idle(true).unwrap();
    assert!(
        matches!(e.store.view.wakeable().as_slice(), [Event::Goal { text }]
        if text.contains("publish the appendix") && text.contains("remaining 250") && !text.contains("finish the report"))
    );
}

#[tokio::test]
async fn pause_cancels_only_the_stale_continuation_and_survives_cold_replay() {
    let root = tempdir().unwrap();
    let id = ThreadId::new();
    let role = scheduler(root.path(), id);
    {
        let mut e = role.engine.lock().await;
        set(&mut e, Some("active"));
        e.goal_if_idle(true).unwrap();
        e.start_wake().unwrap();
    }
    role.tool(
        "update_plan",
        json!({"plan":[{"step":"old plan","status":"pending"}]}),
    )
    .await
    .unwrap();
    {
        let mut e = role.engine.lock().await;
        e.store.input("unrelated question".into()).unwrap();
        set(&mut e, Some("paused"));
    }
    assert!(
        !role
            .continue_turn(true, &CancellationToken::new())
            .await
            .unwrap()
    );
    let rejected = role
        .tool(
            "send",
            json!({"questions":[{
                "to":"new","text":"Inspect this change.","title":"Inspect change"
            }]}),
        )
        .await
        .unwrap_err();
    assert!(rejected.contains("process goal changed"), "{rejected}");
    {
        let mut e = role.engine.lock().await;
        e.close_wake(true, false).unwrap();
        assert!(e.store.view.plan.is_empty());
        assert_eq!(e.store.view.scheduler_calls_failed, 0);
    }
    drop(role);
    let role = scheduler(root.path(), id);
    let mut e = role.engine.lock().await;
    assert_eq!(e.store.view.goal.as_ref().unwrap().status, "paused");
    assert!(
        matches!(e.store.view.wakeable().as_slice(), [Event::User { text, .. }] if text == "unrelated question")
    );
    e.start_wake().unwrap();
    e.close_wake(true, false).unwrap();
    e.goal_if_idle(true).unwrap();
    assert!(e.store.view.pending.is_empty());
    set(&mut e, Some("active"));
    e.goal_if_idle(true).unwrap();
    e.goal_if_idle(true).unwrap();
    assert!(matches!(
        e.store.view.wakeable().as_slice(),
        [Event::Goal { .. }]
    ));
    e.start_wake().unwrap();
    e.close_wake(true, false).unwrap();
    e.goal_if_idle(false).unwrap();
    assert!(e.store.view.pending.is_empty());
}

#[tokio::test]
async fn clear_or_stop_before_a_crash_withdraws_the_queued_retry() {
    for status in [
        None,
        Some("paused"),
        Some("blocked"),
        Some("complete"),
        Some("usage_limited"),
    ] {
        let root = tempdir().unwrap();
        let id = ThreadId::new();
        {
            let role = scheduler(root.path(), id);
            let mut e = role.engine.lock().await;
            set(&mut e, Some("active"));
            e.goal_if_idle(true).unwrap();
            e.start_wake().unwrap();
            e.close_wake(false, true).unwrap();
            set(&mut e, status);
        }
        let role = scheduler(root.path(), id);
        let mut e = role.engine.lock().await;
        e.goal_if_idle(true).unwrap();
        assert_eq!(
            e.store.view.goal.as_ref().map(|g| g.status.as_str()),
            status
        );
        assert!(e.store.view.pending.is_empty());
    }
}

#[tokio::test]
async fn exhausting_budget_during_a_goal_wake_stops_retries_and_freezes_usage() {
    let root = tempdir().unwrap();
    let id = ThreadId::new();
    let role = scheduler(root.path(), id);
    {
        let mut e = role.engine.lock().await;
        set(&mut e, Some("active"));
        e.goal_if_idle(true).unwrap();
        e.start_wake().unwrap();
    }
    role.tool("update_goal", json!({"status":"complete"}))
        .await
        .unwrap();
    let mut e = role.engine.lock().await;
    charge(&mut e, 500, "first");
    e.close_wake(true, false).unwrap();
    charge(&mut e, 20, "background");
    e.goal_if_idle(true).unwrap();
    assert!(e.store.view.pending.is_empty());
    let goal = snapshot(&e.store, id).unwrap().unwrap();
    assert_eq!(goal.status, ThreadGoalStatus::BudgetLimited);
    assert_eq!(goal.tokens_used, 500);
}

#[tokio::test]
async fn paused_usage_is_not_charged_when_a_staged_goal_is_committed() {
    let root = tempdir().unwrap();
    let id = ThreadId::new();
    let role = scheduler(root.path(), id);
    {
        let mut e = role.engine.lock().await;
        set(&mut e, Some("active"));
        charge(&mut e, 20, "active");
        let mut paused = e.store.view.goal.clone().unwrap();
        paused.status = "paused".into();
        e.store.record(Change::Goal { goal: Some(paused) }).unwrap();
        e.store.input("block until tomorrow".into()).unwrap();
        e.start_wake().unwrap();
    }
    role.tool("update_goal", json!({"status":"blocked"}))
        .await
        .unwrap();
    {
        let mut e = role.engine.lock().await;
        charge(&mut e, 10, "paused");
        e.close_wake(true, false).unwrap();
        assert_eq!(snapshot(&e.store, id).unwrap().unwrap().tokens_used, 20);
    }
    drop(role);
    let goal = stored_goal(root.path(), id).await.unwrap().unwrap();
    assert_eq!(goal.tokens_used, 20);
    assert_eq!(goal.status, ThreadGoalStatus::Blocked);
}

#[tokio::test]
async fn retry_gets_fresh_mounts_but_same_attempt_reads_only_deltas() {
    let root = tempdir().unwrap();
    let role = scheduler(root.path(), ThreadId::new());
    {
        let mut e = role.engine.lock().await;
        e.store.input("audit-a".into()).unwrap();
        e.start_wake().unwrap();
        e.close_wake(true, false).unwrap();
        e.store.input("audit-b".into()).unwrap();
    }
    for success in [false, true] {
        assert_eq!(role.engine.lock().await.start_wake().unwrap(), "S2");
        for level in [1, 2] {
            let args = json!({"nodes":["S1"],"level":level});
            let mounted = role.tool("mount", args.clone()).await.unwrap();
            assert!(mounted.contains("Question S1:"), "{mounted}");
            assert!(
                role.tool("mount", args)
                    .await
                    .unwrap()
                    .contains("(nothing new)")
            );
        }
        role.engine.lock().await.close_wake(success, false).unwrap();
    }
}

#[tokio::test]
async fn committed_scheduler_mount_is_never_running() {
    let root = tempdir().unwrap();
    let role = scheduler(root.path(), ThreadId::new());
    {
        let mut e = role.engine.lock().await;
        e.store.input("first".into()).unwrap();
        e.start_wake().unwrap();
        e.close_wake(true, false).unwrap();
        e.store.input("second".into()).unwrap();
        e.start_wake().unwrap();
    }
    for level in [1, 2] {
        let text = role
            .tool("mount", json!({"nodes":["S1"],"level":level}))
            .await
            .unwrap();
        assert!(!text.contains("S1 is still running."), "{text}");
    }
}

#[tokio::test]
async fn creation_respects_tokens_spent_before_commit() {
    let root = tempdir().unwrap();
    let id = ThreadId::new();
    let role = scheduler(root.path(), id);
    {
        let mut e = role.engine.lock().await;
        e.store.input("set a goal".into()).unwrap();
        e.start_wake().unwrap();
    }
    role.tool(
        "create_goal",
        json!({"objective":"report", "token_budget":20}),
    )
    .await
    .unwrap();
    {
        let mut e = role.engine.lock().await;
        assert!(e.store.view.goal.is_none());
        charge(&mut e, 25, "first");
        e.close_wake(true, false).unwrap();
        e.goal_if_idle(true).unwrap();
        assert!(e.store.view.pending.is_empty());
    }
    drop(role);
    let goal = stored_goal(root.path(), id).await.unwrap().unwrap();
    assert_eq!(goal.status, ThreadGoalStatus::BudgetLimited);
    assert_eq!(goal.tokens_used, 25);
}

#[test]
fn replay_recognizes_only_the_exact_previous_queue_head_of_an_older_writer() {
    for exact in [true, false] {
        let root = tempdir().unwrap();
        let meta = Metadata {
            id: "p".into(),
            cwd: root.path().to_owned(),
            started_ms: 0,
        };
        let dir = root.path().join("process");
        let mut store = Store::open(&dir, meta.clone()).unwrap();
        store.record(Change::Goal { goal: Some(goal()) }).unwrap();
        store
            .record(Change::Input {
                event: Event::Goal {
                    text: "saved".into(),
                },
            })
            .unwrap();
        store.record(Change::Goal { goal: None }).unwrap();
        let commit = Change::Commit {
            wake: Wake {
                id: "S1".into(),
                events: vec![Event::Goal {
                    text: if exact { "saved" } else { "different" }.into(),
                }],
                ..Wake::default()
            },
        };
        assert!(store.record(commit.clone()).is_err());
        drop(store);
        // Emulate a journal produced before withdrawing pending continuations.
        let (mut journal, _) = Journal::<Entry>::open(&dir).unwrap();
        journal.append(&Entry::Change(commit)).unwrap();
        drop(journal);
        let result = Store::open(&dir, meta);
        if exact {
            let store = result.unwrap();
            assert_eq!(store.view.wakes.len(), 1);
            assert!(store.view.goal.is_none());
            assert!(store.view.pending.is_empty());
        } else {
            assert!(result.is_err());
        }
    }
}
