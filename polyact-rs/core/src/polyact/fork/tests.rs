use super::super::context::ThreadContext;
use super::super::mounts::Mounts;
use super::super::state::{Goal, SendEntry, Settings};
use super::*;
use serde_json::json;

fn commit(store: &mut Store, sends: Vec<SendEntry>) -> io::Result<()> {
    let wake = Wake {
        id: store.view.next_wake(),
        events: store.view.wakeable(),
        sends,
        ..Default::default()
    };
    store.record(Change::Commit { wake })
}

fn send(store: &mut Store, thread: &str) -> io::Result<SendEntry> {
    let node = store.view.next_question();
    let new = !store.view.threads.contains_key(thread);
    store.record(Change::Reserve {
        question: true,
        thread: new,
        workspace: false,
    })?;
    Ok(SendEntry {
        node,
        thread: thread.into(),
        title: "test".into(),
        text: format!("task for {thread}"),
        steer: false,
        opens: new.then(|| "main".into()),
        images: Vec::new(),
    })
}

fn finish(store: &mut Store, id: &str, answer: &str) -> io::Result<()> {
    store.record(Change::Finish {
        node: id.into(),
        answer: Some(answer.into()),
        failure: None,
        level3: answer.into(),
        at_ms: 2,
    })
}

#[test]
fn pi_text_scheduler_can_delegate_images_after_fork_and_resume() -> io::Result<()> {
    use crate::polyact::instructions::wake_images;
    use polyact_protocol::models::ContentItem;
    use polyact_protocol::openai_models::InputModality;

    let root = tempfile::tempdir()?;
    let source = ThreadId::new();
    let dir = root.path().join(source.to_string());
    let mut store = Store::open(
        &dir,
        Metadata {
            id: source.to_string(),
            cwd: root.path().into(),
            started_ms: 1,
        },
    )?;
    let image: ContentItem = serde_json::from_value(json!({
        "type":"input_image", "image_url":"data:image/png;base64,YWJj"
    }))?;
    store.record(Change::UserImages {
        text: "Inspect the screenshot".into(),
        images: vec![image.clone()],
    })?;
    let events = store.view.wakeable();
    let info =
        polyact_models_manager::model_info::model_info_from_slug("pi/deepseek/deepseek-v4-pro");
    let parts = wake_images(
        &store.view,
        &events,
        info.input_modalities.contains(&InputModality::Image),
    );
    assert!(
        matches!(parts.as_slice(), [ContentItem::InputText { text }] if text.contains("send.images"))
    );
    assert!(matches!(events.as_slice(), [Event::User { text, .. }] if text.contains("u1-image-1")));
    commit(&mut store, vec![])?;
    drop(store);
    let child = ThreadId::new();
    create_in(
        root.path(),
        source,
        child,
        root.path().into(),
        "S1",
        ThreadHistoryMode::Paginated,
    )?;
    fs::remove_dir_all(dir)?;
    let child_dir = root.path().join(child.to_string());
    let mut fork = Store::open_existing(&child_dir, &child.to_string())?;
    assert!(fork.view.wakeable().is_empty());
    fork.input("Delegate the earlier screenshot to a vision worker.".into())?;
    let mut task = send(&mut fork, "A")?;
    task.images.push("u1-image-1".into());
    commit(&mut fork, vec![task])?;
    drop(fork);
    let mut resumed = Store::open_existing(&child_dir, &child.to_string())?;
    resumed.start(
        "#1".into(),
        Settings {
            model: "pi/google/gemini-2.5-flash".into(),
            window: 128_000,
            effort: None,
        },
        2,
        Vec::new(),
    )?;
    let input = resumed.view.threads["A"]
        .context
        .render_with_images(&resumed.view.images);
    assert!(
        matches!(input.last(), Some(ResponseItem::Message { content, .. }) if content.last() == Some(&image))
    );
    Ok(())
}

#[test]
fn process_fork_cuts_at_judgement_and_survives_source_removal() -> io::Result<()> {
    let root = tempfile::tempdir()?;
    let source = ThreadId::new();
    let dir = root.path().join(source.to_string());
    let mut store = Store::open(
        &dir,
        Metadata {
            id: source.to_string(),
            cwd: root.path().into(),
            started_ms: 1,
        },
    )?;
    store.input("hello".into())?;
    let first = send(&mut store, "A")?;
    let second = send(&mut store, "B")?;
    let third = send(&mut store, "C")?;
    commit(&mut store, vec![first, second, third])?;
    store.start("#1".into(), Settings::default(), 1, Vec::new())?;
    store.start("#2".into(), Settings::default(), 1, Vec::new())?;
    let output = "retained".repeat(450);
    let item = serde_json::from_value(json!({
        "type":"function_call_output", "call_id":"example", "output":output
    }))?;
    let path = mounts::save_output(&dir, &item)?.unwrap();
    store.record(Change::Items {
        at_ms: None,
        thread: "B".into(),
        items: vec![ThreadItem::Message {
            node: "#2".into(),
            item,
            output_file: Some(path.clone()),
            diagnostics: None,
        }],
    })?;
    finish(&mut store, "#2", "early")?;
    store.record(Change::Goal {
        goal: Some(Goal {
            created_at: 1,
            updated_at: 1,
            objective: "continue".into(),
            status: "active".into(),
            token_budget: Some(1000),
            started_at_tokens: 0,
        }),
    })?;
    store.record(Change::Tokens {
        node: "#2".into(),
        window: 100,
        response: "test".into(),
        reader: "B".into(),
        input: 7,
        cached: 2,
        output: 5,
    })?;
    store.record(Change::QueueReplies {
        replies: vec![PendingReply {
            id: Uuid::now_v7(),
            recipients: None,
            original: "answer".into(),
            expanded: "expanded answer".into(),
        }],
    })?;
    store.record(Change::Trace {
        node: "S2".into(),
        context: ThreadContext::from_items(
            "S2".into(),
            vec![ThreadItem::Question {
                node: "S2".into(),
                text: "review".into(),
            }],
        ),
    })?;
    commit(&mut store, vec![])?;
    let branch = |at: &str| {
        let child = ThreadId::new();
        let history = create_in(
            root.path(),
            source,
            child,
            root.path().into(),
            at,
            ThreadHistoryMode::Paginated,
        )?;
        let opened =
            Store::open_existing(&root.path().join(child.to_string()), &child.to_string())?;
        Ok::<_, io::Error>((opened, history))
    };
    assert!(branch("#1").is_err());
    assert!(branch("S3").is_err());
    finish(&mut store, "#1", "future answer")?;
    store.input("future user".into())?;
    commit(&mut store, vec![])?;
    let before = fs::read(dir.join("journal.jsonl"))?;
    let (mut child, history) = branch("#2")?;
    assert_eq!(child.view.log, branch("S2")?.0.view.log);
    assert_eq!(branch("latest")?.0.view.log, ["S1", "#2", "S2", "#1", "S3"]);
    assert_eq!(before, fs::read(dir.join("journal.jsonl"))?);
    assert_eq!(store.view.queue.len(), 1);
    drop(store);
    fs::remove_dir_all(dir)?;
    assert_eq!(child.view.log, ["S1", "#2", "S2"]);
    assert_eq!(child.view.nodes["#1"].status, Status::Inherited);
    assert!(child.view.nodes["#1"].answer.is_none());
    assert_eq!(child.view.nodes["#3"].status, Status::Inherited);
    assert!(child.view.queue.is_empty() && child.view.pending.is_empty());
    assert!(child.view.outbox.is_empty() && !child.view.busy());
    assert_eq!(child.view.next_question(), "#4");
    assert_eq!(child.view.next_thread(), "D");
    assert_eq!(child.view.goal.as_ref().unwrap().status, "paused");
    assert_eq!(child.view.total_tokens, 0);
    assert!(child.view.threads["B"].context.render().is_empty());
    let history = format!("{history:?}");
    assert!(history.contains("expanded answer") && !history.contains("future"));
    let mut mounts = Mounts::default();
    let text = mounts
        .read(
            &child.view,
            "D",
            &json!({"level":2,"nodes":["#2","S2"]}),
            10000,
            10000,
        )
        .unwrap();
    assert!(text.contains("review") && !text.contains(&path));
    let copied = fs::read_dir(child.dir.join("outputs"))?
        .filter_map(Result::ok)
        .find(|file| file.path().extension().is_some_and(|ext| ext == "txt"))
        .unwrap()
        .path();
    assert!(text.contains(copied.file_name().unwrap().to_str().unwrap()));
    assert_eq!(
        mounts::read_output(&child.dir, &json!({"path":copied})).unwrap(),
        output
    );
    child.input("new prompt".into())?;
    let followup = send(&mut child, "B")?;
    commit(&mut child, vec![followup])?;
    assert_eq!(child.view.log.last().unwrap(), "S3");
    assert_eq!(child.view.queue.front().unwrap(), "#4");
    let id = child.meta.id.clone();
    let dir = child.dir.clone();
    drop(child);
    let reopened = Store::open_existing(&dir, &id)?;
    assert_eq!(reopened.view.queue.len(), 1);
    assert!(reopened.view.users[0].inherited);
    assert!(!reopened.view.users[1].inherited);
    assert_eq!(reopened.view.users[0].answered_in, None);
    assert!(reopened.view.threads["B"].context.render().is_empty());
    Ok(())
}
