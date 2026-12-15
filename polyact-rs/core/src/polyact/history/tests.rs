use super::super::engine::Engine;
use super::super::state::SendEntry;
use super::super::state::Wake;
use super::super::store::Metadata;
use super::super::workspace::Workspaces;
use super::*;
use polyact_protocol::ThreadId;
use std::fs;
use std::time::Duration;
use std::time::SystemTime;
use tempfile::TempDir;

fn open(root: &TempDir, id: ThreadId) -> Store {
    Store::open(
        &root.path().join("processes").join(id.to_string()),
        Metadata {
            id: id.to_string(),
            cwd: root.path().to_owned(),
            started_ms: 1,
        },
    )
    .unwrap()
}

#[tokio::test]
async fn resume_uses_only_pi_respects_both_roles_while_owner_is_live() {
    let root = TempDir::new().unwrap();
    let home = root.path();
    let id = ThreadId::new();
    let pi = Some("pi/chat/fake");
    assert!(resume_uses_only_pi(home, id, pi).await);
    assert!(!resume_uses_only_pi(home, id, None).await);
    let mut store = open(&root, id);
    assert!(resume_uses_only_pi(home, id, pi).await);
    for (scheduler, model, expected_pi, expected_native) in [
        (false, "native", false, false),
        (true, "pi/chat/a", false, false),
        (false, "pi/chat/b", true, true),
        (true, "native", false, false),
    ] {
        store
            .record(Change::Model {
                scheduler,
                settings: Settings {
                    model: model.into(),
                    window: 4096,
                    effort: None,
                },
            })
            .unwrap();
        assert_eq!(resume_uses_only_pi(home, id, pi).await, expected_pi);
        assert_eq!(
            resume_uses_only_pi(home, id, Some("native")).await,
            expected_native
        );
    }
}

fn snapshot(id: &str) -> PolyActNode {
    PolyActNode {
        current_activity: None,
        running_since_ms: None,
        timing: None,
        activity: None,
        id: id.to_owned(),
        thread: None,
        title: "example".into(),
        status: "merged".into(),
        workspace: None,
        question: String::new(),
        detail: String::new(),
        answer: None,
        reason: None,
        usage: None,
    }
}

#[test]
fn interrupted_scheduler_row_stops_and_retries_in_place() {
    let root = TempDir::new().unwrap();
    let mut store = open(&root, ThreadId::new());
    store.input("inspect".into()).unwrap();
    let workspace = Workspaces::new(root.path(), "p", root.path()).unwrap();
    let mut e = Engine::new(store, workspace, Settings::default());
    let mut display = Display::default();
    assert_eq!(e.start_wake().unwrap(), "S1");
    assert_eq!(display.changes(&e)[0].status, "running");
    e.awake.as_mut().unwrap().sampling = true;
    assert_eq!(
        display.changes(&e)[0].current_activity.as_deref(),
        Some("Thinking")
    );
    assert!(display.changes(&e).is_empty());
    e.close_wake(false, true).unwrap();
    let stopped = display.changes(&e);
    assert_eq!(stopped[0].status, "stopped");
    assert_eq!(stopped[0].running_since_ms, None);
    assert_eq!(stopped[0].current_activity, None);
    assert!(display.changes(&e).is_empty());
    assert_eq!(e.start_wake().unwrap(), "S1");
    let retry = display.changes(&e);
    assert_eq!(retry[0].status, "running");
    assert_eq!(retry[0].current_activity, None);
    assert!(retry[0].running_since_ms.is_some());
    e.close_wake(true, false).unwrap();
    let merged = display.changes(&e);
    assert_eq!(merged[0].status, "merged");
    assert_eq!(merged[0].running_since_ms, None);
    assert_eq!(
        merged[0].timing.as_ref().map(|timing| timing.started_at_ms),
        retry[0].running_since_ms
    );
    assert!(display.changes(&e).is_empty());
}

#[test]
fn process_history_page_renders_only_nodes_from_requested_turns() {
    let root = TempDir::new().unwrap();
    let store = open(&root, ThreadId::new());
    let workspace = Workspaces::new(root.path(), "p", root.path()).unwrap();
    let mut engine = Engine::new(store, workspace, Settings::default());
    for key in ["first", "second"] {
        engine.store.input(key.into()).unwrap();
        let id = engine.start_wake().unwrap();
        engine.close_wake(true, false).unwrap();
        remember(&mut engine.store, key, &[snapshot(&id)], 0).unwrap();
    }
    let selected = HashSet::from(["second".to_owned()]);
    let rows = history_page(&engine, Some(&selected));
    assert_eq!(rows.len(), 1);
    assert_eq!(rows[0].node.id, "S2");
    assert_eq!(rows[0].turn_id, "second");
    assert_eq!(history_page(&engine, None).len(), 2);
}

#[test]
fn anchors_survive_replay_and_a_revision_does_not_move_a_node() {
    let root = TempDir::new().unwrap();
    let id = ThreadId::new();
    let mut s = open(&root, id);
    s.input("first".into()).unwrap();
    s.record(Change::Said {
        text: "first answer".into(),
    })
    .unwrap();
    remember(&mut s, "turn-1", &[snapshot("S1"), snapshot("#1")], 1).unwrap();
    s.input("second".into()).unwrap();
    remember(&mut s, "turn-2", &[snapshot("S2"), snapshot("#1")], 0).unwrap();
    drop(s);
    let s = open(&root, id);
    let rows = ordered(
        &s.view,
        vec![snapshot("S2"), snapshot("#1"), snapshot("S1")],
        0,
    );
    let order = rows
        .iter()
        .map(|row| {
            (
                row.node.id.as_str(),
                row.turn_id.as_str(),
                row.messages_after,
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            ("S1", "turn-1", 2),
            ("#1", "turn-1", 2),
            ("S2", "turn-2", 0)
        ]
    );
}

#[test]
fn old_journal_restores_a_stopped_worker_at_dispatch_not_judgement() {
    let root = TempDir::new().unwrap();
    let id = ThreadId::new();
    let mut store = open(&root, id);
    store.input("inspect".into()).unwrap();
    let wake = Wake {
        id: "S1".into(),
        events: store.view.wakeable(),
        sends: vec![SendEntry {
            node: "#1".into(),
            thread: "A".into(),
            title: "inspect".into(),
            text: "read it".into(),
            images: vec![],
            opens: Some("main".into()),
            steer: false,
        }],
        ..Wake::default()
    };
    store
        .record(Change::Reserve {
            question: true,
            thread: true,
            workspace: false,
        })
        .unwrap();
    store.record(Change::Commit { wake }).unwrap();
    store
        .start("#1".into(), Settings::default(), 5, vec![])
        .unwrap();
    assert_eq!(
        process_reference_targets(root.path(), id).unwrap(),
        [
            ("A".to_string(), "Thread".to_string()),
            ("S1".to_string(), "Scheduler".to_string()),
            ("#1".to_string(), "A · inspect".to_string()),
        ]
    );
    let workspace = Workspaces::new(root.path(), "p", root.path()).unwrap();
    let live = Engine::new(store, workspace, Settings::default());
    let updates = Display::default().changes(&live);
    let worker = updates.iter().find(|row| row.id == "#1").unwrap();
    assert_eq!(worker.running_since_ms, Some(5));
    drop(live);
    let workspace = Workspaces::new(root.path(), "p", root.path()).unwrap();
    let engine = Engine::new(open(&root, id), workspace, Settings::default());
    let rows = ordered(&engine.store.view, Display::default().changes(&engine), 0);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].node.id, "S1");
    assert_eq!(rows[1].node.id, "#1");
    assert_eq!(rows[1].node.status, "stopped");
    assert_eq!(rows[1].messages_after, 0);
}

#[tokio::test]
async fn owner_delete_is_explicit_and_failure_leaves_journal_in_place() {
    let home = TempDir::new().unwrap();
    let id = ThreadId::new();
    let other = ThreadId::new();
    let store = open(&home, id);
    let dir = store.dir.clone();
    let other_dir = open(&home, other).dir.clone();
    assert!(DeleteProcess::prepare(home.path(), id).await.is_err());
    drop(store);
    fs::create_dir(dir.join("outputs")).unwrap();
    fs::write(
        dir.join("outputs/aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.txt"),
        "output",
    )
    .unwrap();
    let guard = DeleteProcess::prepare(home.path(), id)
        .await
        .unwrap()
        .unwrap();
    drop(guard); // Native archive/delete refused or the request was interrupted.
    assert!(dir.join("journal.jsonl").is_file());
    DeleteProcess::prepare(home.path(), id)
        .await
        .unwrap()
        .unwrap()
        .finish()
        .await
        .unwrap();
    assert!(!dir.exists());
    assert!(other_dir.join("journal.jsonl").is_file());
    assert!(
        DeleteProcess::prepare(home.path(), id)
            .await
            .unwrap()
            .is_none()
    );
}

#[tokio::test]
async fn interrupted_staging_in_journal_and_outputs_cannot_block_process_deletion() {
    use super::super::journal::staging;
    use std::io::Write;

    let home = TempDir::new().unwrap();
    let id = ThreadId::new();
    let dir = open(&home, id).dir.clone();
    let outputs = dir.join("outputs");
    fs::create_dir(&outputs).unwrap();
    for root in [&dir, &outputs] {
        let mut temp = staging::temporary(root).unwrap();
        temp.write_all(b"partial").unwrap();
        let (handle, path) = temp.keep().unwrap();
        drop(handle);
        assert!(path.is_file());
    }
    let reopened = open(&home, id);
    assert_eq!(reopened.meta.id, id.to_string());
    drop(reopened);
    DeleteProcess::prepare(home.path(), id)
        .await
        .unwrap()
        .unwrap()
        .finish()
        .await
        .unwrap();
    assert!(!dir.exists());
}

#[tokio::test]
async fn lookalike_temporary_names_without_the_owner_are_not_deleted() {
    use super::super::journal::staging;
    let home = TempDir::new().unwrap();
    let other = open(&home, ThreadId::new()).dir.clone();
    let original = staging::temporary(&other).unwrap();
    for in_outputs in [false, true] {
        let id = ThreadId::new();
        let dir = open(&home, id).dir.clone();
        let root = if in_outputs {
            dir.join("outputs")
        } else {
            dir.clone()
        };
        fs::create_dir_all(&root).unwrap();
        drop(staging::temporary(&root).unwrap());
        for name in [
            original.path().file_name().unwrap().to_str().unwrap(),
            ".journal-ABCDEF",
            ".tmp123456",
        ] {
            let foreign = root.join(name);
            fs::write(&foreign, "user notes").unwrap();
            assert!(DeleteProcess::prepare(home.path(), id).await.is_err());
            assert_eq!(fs::read_to_string(&foreign).unwrap(), "user notes");
            fs::remove_file(foreign).unwrap();
        }
    }
}

#[tokio::test]
async fn unrelated_files_and_wrong_owner_are_never_removed() {
    let home = TempDir::new().unwrap();
    let id = ThreadId::new();
    let dir = open(&home, id).dir.clone();
    let foreign = dir.join("notes.txt");
    fs::write(&foreign, "user notes").unwrap();
    assert!(DeleteProcess::prepare(home.path(), id).await.is_err());
    assert_eq!(fs::read_to_string(&foreign).unwrap(), "user notes");
    let other = ThreadId::new();
    let other_dir = open(&home, other).dir.clone();
    fs::copy(dir.join("journal.jsonl"), other_dir.join("journal.jsonl")).unwrap();
    assert!(DeleteProcess::prepare(home.path(), other).await.is_err());
    assert!(other_dir.join("journal.jsonl").is_file());
}

#[cfg(unix)]
#[tokio::test]
async fn linked_outputs_block_deletion_without_touching_the_target() {
    let home = TempDir::new().unwrap();
    let foreign = TempDir::new().unwrap();
    let id = ThreadId::new();
    let dir = open(&home, id).dir.clone();
    let output = foreign.path().join("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa.txt");
    fs::write(&output, "unrelated").unwrap();
    std::os::unix::fs::symlink(foreign.path(), dir.join("outputs")).unwrap();
    assert!(DeleteProcess::prepare(home.path(), id).await.is_err());
    assert_eq!(fs::read_to_string(output).unwrap(), "unrelated");
}

#[tokio::test]
async fn cold_records_stay_locked_while_live_and_can_be_read_after_compression() {
    let home = TempDir::new().unwrap();
    let id = ThreadId::new();
    let mut store = open(&home, id);
    store.input("keep this".into()).unwrap();
    let dir = store.dir.clone();
    let path = dir.join("journal.jsonl");
    assert!(!maintenance::compress(home.path(), id).unwrap());
    fs::File::options()
        .write(true)
        .open(&path)
        .unwrap()
        .set_modified(SystemTime::now() - Duration::from_secs(8 * 24 * 60 * 60))
        .unwrap();
    assert!(!maintenance::compress(home.path(), id).unwrap());
    drop(store);
    assert!(maintenance::compress(home.path(), id).unwrap());
    assert!(dir.join("journal.jsonl.zst").is_file());
    assert!(!path.exists());
    let store = open(&home, id);
    assert!(matches!(store.view.pending.front(),Some(Event::User{text,..}) if text=="keep this"));
    assert!(path.is_file());
}
