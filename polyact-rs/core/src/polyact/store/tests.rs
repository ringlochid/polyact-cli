use super::super::delivery;
use super::super::prompt::{Reply, ReplyMark};
use super::super::state::{Part, SendEntry};
use super::*;
use pretty_assertions::assert_eq;
use tempfile::TempDir;

fn open(dir: &TempDir) -> Store {
    Store::open(
        dir.path(),
        Metadata {
            id: "p".into(),
            cwd: dir.path().to_owned(),
            started_ms: 0,
        },
    )
    .unwrap()
}
fn draft(s: &Store) -> Wake {
    Wake {
        id: s.view.next_wake(),
        events: s.view.wakeable(),
        ..Default::default()
    }
}
fn dispatch(s: &mut Store, thread: &str) -> String {
    let id = s.view.next_question();
    let mut w = draft(s);
    let new = !s.view.threads.contains_key(thread);
    w.sends.push(SendEntry {
        node: id.clone(),
        thread: thread.into(),
        text: "what?".into(),
        title: "task".into(),
        steer: false,
        opens: new.then(|| "main".into()),
        images: vec![],
    });
    s.record(Change::Reserve {
        question: true,
        thread: new,
        workspace: false,
    })
    .unwrap();
    s.record(Change::Commit { wake: w }).unwrap();
    id
}
fn finish(id: &str) -> Change {
    Change::Finish {
        node: id.into(),
        answer: Some("done".into()),
        failure: None,
        level3: "Q and A".into(),
        at_ms: 10,
    }
}
fn say(ids: &[&str]) -> Part {
    Part::Reply(Reply {
        mark: ReplyMark::ToUser,
        text: "done".into(),
        answers: ids.iter().map(|i| i.to_string()).collect(),
        attachments: Vec::new(),
        reuse: None,
    })
}

#[test]
fn replay_keeps_committed_outbox_and_judges_an_answer_exactly_once() {
    let dir = TempDir::new().unwrap();
    let mut s = open(&dir);
    s.input("hello".into()).unwrap();
    let node = dispatch(&mut s, "A");
    drop(s);
    let mut s = open(&dir);
    assert!(s.view.pending.is_empty());
    assert_eq!(s.view.queue.front(), Some(&node));
    s.start(node.clone(), Settings::default(), 0, vec![])
        .unwrap();
    s.record(finish(&node)).unwrap();
    drop(s);
    let mut s = open(&dir);
    assert_eq!(s.view.pending.len(), 1);
    let mut w = draft(&s);
    w.parts.push(say(&[]));
    s.input("next question".into()).unwrap();
    s.record(Change::Commit { wake: w.clone() }).unwrap();
    assert!(s.record(Change::Commit { wake: w }).is_err());
    assert!(s.record(finish(&node)).is_err());
    drop(s);
    let s = open(&dir);
    assert_eq!(s.view.log, ["S1", "#1", "S2"]);
    assert_eq!(s.view.users[0].answered_in.as_deref(), Some("S2"));
    assert!(matches!(s.view.pending.front(),Some(Event::User{id,..}) if id=="u2"));
    assert_eq!(s.view.pending.len(), 1);
}

#[test]
fn interrupted_wake_keeps_questions_invisible_and_never_recycles_numbers() {
    let dir = TempDir::new().unwrap();
    let mut s = open(&dir);
    s.input("hi".into()).unwrap();
    s.record(Change::Reserve {
        question: true,
        thread: true,
        workspace: true,
    })
    .unwrap();
    s.record(Change::Said {
        text: "checking".into(),
    })
    .unwrap();
    s.record(Change::Retry { interrupted: true }).unwrap();
    drop(s);
    let s = open(&dir);
    assert!(s.view.threads.is_empty() && s.view.log.is_empty());
    assert_eq!(s.view.prior_replies, ["checking"]);
    assert!(s.view.outbox.is_empty(), "legacy Said has no delivery ID");
    assert_eq!(s.view.scheduler_calls_failed, 0);
    assert_eq!(s.view.next_thread(), "B");
    assert_eq!(s.view.next_question(), "#2");
    assert_eq!(s.view.next_wake(), "S1");
    assert_eq!(s.view.pending.len(), 1);
}

#[test]
fn replies_survive_both_sides_of_a_wake_commit_without_changing_the_verdict() {
    let dir = TempDir::new().unwrap();
    let mut store = open(&dir);
    store.input("hello".into()).unwrap();
    delivery::queue(
        &mut store,
        &["#1".into(), "done".into()],
        &[vec!["u1".into()], vec!["u1".into()]],
        vec!["#1\n\n#1:\nanswer".into(), "done".into()],
    )
    .unwrap();
    let before = store.view.outbox.clone();
    assert_eq!(before[0].original, "#1");
    assert_eq!(before[0].expanded, "#1:\nanswer");
    assert_ne!(before[0].id, before[1].id);
    drop(store);

    let mut store = open(&dir);
    assert!(store.reconcile_outbox);
    assert_eq!(store.view.outbox, before);
    assert_eq!(store.view.prior_replies, ["#1", "done"]);
    assert_eq!(
        store.view.prior_deliveries[0],
        (Some(vec!["u1".into()]), "#1:\nanswer".into())
    );
    let mut wake = draft(&store);
    wake.parts.push(say(&["u1"]));
    store.record(Change::Commit { wake }).unwrap();
    drop(store);

    let mut store = open(&dir);
    assert_eq!(store.view.outbox, before);
    assert!(store.view.prior_replies.is_empty());
    assert_eq!(store.view.users[0].answered_in.as_deref(), Some("S1"));
    assert!(
        store
            .record(Change::DeliveredReplies {
                ids: vec![before[1].id]
            })
            .is_err()
    );
    store
        .record(Change::DeliveredReplies {
            ids: vec![before[0].id],
        })
        .unwrap();
    drop(store);
    let mut store = open(&dir);
    assert_eq!(store.view.outbox.len(), 1);
    assert_eq!(store.view.outbox.front(), Some(&before[1]));
    store
        .record(Change::DeliveredReplies {
            ids: vec![before[1].id],
        })
        .unwrap();
    drop(store);
    let store = open(&dir);
    assert!(!store.reconcile_outbox);
    assert!(store.view.outbox.is_empty());
    assert!(store.view.pending.is_empty());
    assert_eq!(store.view.log, ["S1"]);
    assert_eq!(store.view.display_messages, 3);
    assert_eq!(store.view.users[0].answered_in.as_deref(), Some("S1"));
}

#[test]
fn delivery_does_not_remove_the_retry_hint_or_consume_user_events() {
    let dir = TempDir::new().unwrap();
    let mut store = open(&dir);
    store.input("first".into()).unwrap();
    delivery::queue(
        &mut store,
        &["#1".into()],
        &[vec!["u1".into()]],
        vec!["#1:\nexpanded".into()],
    )
    .unwrap();
    let reply = store.view.outbox.front().unwrap().clone();
    assert!(
        store
            .record(Change::QueueReplies {
                replies: vec![reply.clone()]
            })
            .is_err()
    );
    assert!(delivery::queue(&mut store, &["bad".into()], &[], Vec::new()).is_err());
    store
        .record(Change::DeliveredReplies {
            ids: vec![reply.id],
        })
        .unwrap();
    store.record(Change::Retry { interrupted: true }).unwrap();
    drop(store);
    let store = open(&dir);
    assert_eq!(store.view.prior_replies, ["#1"]);
    assert!(store.view.outbox.is_empty());
    assert!(store.view.log.is_empty());
    assert_eq!(store.view.pending.len(), 1);
    assert!(matches!(store.view.pending.front(), Some(Event::User { id, .. }) if id == "u1"));
}

#[test]
fn recovering_running_work_never_repeats_it_or_loses_its_event() {
    let dir = TempDir::new().unwrap();
    let mut s = open(&dir);
    s.input("start".into()).unwrap();
    let node = dispatch(&mut s, "A");
    s.start(node.clone(), Settings::default(), 0, vec![])
        .unwrap();
    drop(s);
    drop(open(&dir));
    let s = open(&dir);
    assert_eq!(s.view.nodes[&node].status, Status::Uncommitted);
    assert!(s.view.queue.is_empty());
    assert_eq!(s.view.pending.len(), 1);
    assert!(matches!(s.view.pending.front(),Some(Event::Failed{node:id,..}) if id==&node));
}

#[test]
fn cancelling_a_queued_question_keeps_the_thread_open() {
    let dir = TempDir::new().unwrap();
    let mut s = open(&dir);
    s.input("first".into()).unwrap();
    let first = dispatch(&mut s, "A");
    s.input("second".into()).unwrap();
    let second = dispatch(&mut s, "A");
    s.start(first.clone(), Settings::default(), 0, vec![])
        .unwrap();
    assert_eq!(s.view.active("A").unwrap().id, first);
    assert!(
        s.start(second.clone(), Settings::default(), 0, vec![])
            .is_err()
    );
    s.input("cancel".into()).unwrap();
    let mut w = draft(&s);
    w.marks.push((second.clone(), "cancel".into()));
    s.record(Change::Commit { wake: w }).unwrap();
    assert!(s.view.threads["A"].closed_by.is_none());
    assert_eq!(s.view.nodes[&second].status, Status::Cancelled);
    assert!(s.view.queue.is_empty());
}

#[test]
fn user_abandon_requires_reason_and_keeps_committed_log_intact() {
    let dir = TempDir::new().unwrap();
    let mut s = open(&dir);
    s.input("first".into()).unwrap();
    let id = dispatch(&mut s, "A");
    s.start(id.clone(), Settings::default(), 0, vec![]).unwrap();
    s.record(finish(&id)).unwrap();
    let mut w = draft(&s);
    w.parts.push(say(&["u1"]));
    s.record(Change::Commit { wake: w }).unwrap();
    let log = s.view.log.clone();
    assert!(s.view.abandoned_change("1", "   ").is_err());
    s.record(s.view.abandoned_change("1", "bad sample").unwrap())
        .unwrap();
    drop(s);
    let s = open(&dir);
    assert_eq!(s.view.log, log);
    assert!(!s.view.nodes[&id].abandoned_at_merge);
    assert_eq!(s.view.threads["A"].closed_by.as_ref(), Some(&id));
    assert!(
        matches!(s.view.pending.front(),Some(Event::Abandoned{reason,..}) if reason=="bad sample")
    );
    assert_eq!(s.view.nodes[&id].answer.as_deref(), Some("done"));
}

#[test]
fn summary_takes_priority_but_does_not_consume_user_input() {
    let dir = TempDir::new().unwrap();
    let mut s = open(&dir);
    s.input("next".into()).unwrap();
    s.record(Change::Input {
        event: Event::LogFull {
            tokens: 90,
            window: 200,
            nodes: vec![],
            earlier: None,
            said: vec![],
        },
    })
    .unwrap();
    let w = draft(&s);
    assert!(matches!(w.events.as_slice(), [Event::LogFull { .. }]));
    s.record(Change::Commit { wake: w }).unwrap();
    assert_eq!(s.view.summary, Some(0));
    assert!(matches!(s.view.pending.front(), Some(Event::User { .. })));
    assert_eq!(s.view.pending.len(), 1);
}

#[test]
fn snapshot_does_not_recover_running_workers_or_block_a_writer() {
    let root = TempDir::new().unwrap();
    let dir = root.path().join("p");
    let mut store = Store::open(
        &dir,
        Metadata {
            id: "p".into(),
            cwd: root.path().to_owned(),
            started_ms: 0,
        },
    )
    .unwrap();
    store.input("hello".into()).unwrap();
    let node = dispatch(&mut store, "A");
    store
        .start(node.clone(), Settings::default(), 0, vec![])
        .unwrap();
    let bytes = std::fs::read(dir.join("journal.jsonl")).unwrap();
    let snapshot = Store::snapshot(&dir).unwrap();
    assert_eq!(snapshot.nodes[&node].status, Status::Running);
    assert!(snapshot.pending.is_empty());
    assert_eq!(std::fs::read(dir.join("journal.jsonl")).unwrap(), bytes);
    store.record(finish(&node)).unwrap();
    assert_eq!(
        Store::snapshot(&dir).unwrap().nodes[&node].status,
        Status::Uncommitted
    );
    assert_eq!(snapshot.nodes[&node].status, Status::Running);
}
