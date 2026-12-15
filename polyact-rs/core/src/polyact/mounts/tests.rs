use super::super::context::ThreadContext;
use super::super::context::ThreadItem;
use super::super::state::Change;
use super::super::state::SendEntry;
use super::super::state::Settings;
use super::super::state::Wake;
use super::*;
use polyact_protocol::models::ResponseItem;
use serde_json::json;
use std::fs;
use std::path::Path;

fn output(text: &str) -> ResponseItem {
    serde_json::from_value(json!({
        "type":"function_call_output", "call_id":"../not-a-filename", "output":text,
    }))
    .unwrap()
}

fn view() -> View {
    let mut view = View::default();
    let event = view.user_event("Read it.".into());
    view.apply(Change::Input {
        event: event.clone(),
    });
    view.apply(Change::Commit {
        wake: Wake {
            id: "S1".into(),
            events: vec![event],
            sends: vec![SendEntry {
                node: "#1".into(),
                thread: "A".into(),
                text: "Read it.".into(),
                title: "read".into(),
                steer: false,
                opens: Some("main".into()),
                images: vec![],
            }],
            ..Wake::default()
        },
    });
    view
}

fn running() -> View {
    let mut view = view();
    view.apply(Change::Start {
        node: "#1".into(),
        settings: Settings::default(),
        at_ms: 1,
        prefix: vec![],
    });
    view
}

fn append(view: &mut View, item: ResponseItem, file: Option<String>) {
    view.apply(Change::Items {
        at_ms: None,
        thread: "A".into(),
        items: vec![ThreadItem::Message {
            node: "#1".into(),
            item,
            output_file: file,
            diagnostics: None,
        }],
    });
}

fn request(id: &str, level: u8) -> Value {
    json!({"nodes":[id],"level":level})
}

#[test]
fn readers_and_levels_have_independent_incremental_cursors() {
    let mut view = running();
    let mut mounts = Mounts::default();
    let one = request(" 1 ", 1);
    let first = mounts.read(&view, "B", &one, 100_000, 50_000).unwrap();
    assert!(first.starts_with("[#1 · thread A · level 1]\nQuestion #1: Read it."));
    append(&mut view, output("new text"), None);
    let delta = mounts.read(&view, "B", &one, 100_000, 50_000).unwrap();
    assert!(delta.contains("new text"));
    assert!(!delta.contains("Question #1"));
    assert_eq!(
        mounts.read(&view, "B", &one, 100_000, 50_000).unwrap(),
        "[#1 · thread A · level 1 · only what was added since your last mount]\n(nothing new)"
    );
    for (reader, level) in [("B", 2), ("C", 1), ("B", 3), ("B", 3)] {
        let text = mounts
            .read(&view, reader, &request("#1", level), 100_000, 50_000)
            .unwrap();
        assert!(text.contains("Question #1"));
    }
}

#[test]
fn a_cut_or_invalid_batch_advances_no_cursor() {
    let mut view = running();
    append(&mut view, output(&"y".repeat(4000)), None);
    let mut mounts = Mounts::default();
    let both = json!({"nodes":["#1","#1"],"level":1});
    for (window, room, expected) in [
        (100_000, 100, 400),
        (1000, 50_000, 1600),
        (1000, 0, 0),
        (100_000, 1500, 6000),
    ] {
        let text = mounts.read(&view, "B", &both, window, room).unwrap();
        assert_eq!(text.len(), expected);
        if expected > 0 {
            assert!(text.ends_with(ThreadContext::MOUNT_CUT));
        }
        assert!(mounts.seen.is_empty());
    }
    for args in [
        json!({"nodes":["#1",1],"level":1}),
        request("#1", 0),
        request("#1", 4),
    ] {
        assert!(mounts.read(&view, "B", &args, 100_000, 50_000).is_err());
    }
    let all = mounts
        .read(&view, "B", &request("#1", 1), 100_000, 50_000)
        .unwrap();
    assert!(all.contains("Question #1"));
    assert!(all.contains(&"y".repeat(4000)));
}

#[test]
fn zero_room_never_advances_an_existing_worker_cursor() {
    let mut view = running();
    let mut mounts = Mounts::default();
    let args = request("#1", 1);
    let first = mounts.read(&view, "B", &args, 5000, 5000).unwrap();
    assert!(first.contains("Question #1"));
    let previous = mounts.seen.clone();
    append(&mut view, output("new text 🙂"), None);
    assert!(mounts.read(&view, "B", &args, 5000, 0).unwrap().is_empty());
    assert_eq!(mounts.seen, previous);
    let delta = mounts.read(&view, "B", &args, 5000, 5000).unwrap();
    assert!(!delta.contains("Question #1"));
    assert!(delta.contains("new text 🙂"));
    assert!(
        mounts
            .read(&view, "B", &args, 5000, 5000)
            .unwrap()
            .contains("(nothing new)")
    );
}

#[test]
fn reject_own_current_and_unstarted_nodes_but_show_new_judgements() {
    let mut mounts = Mounts::default();
    let waiting = view();
    let mut active = running();
    for level in [1, 2, 3] {
        let args = request("1", level);
        assert!(
            mounts
                .read(&waiting, "B", &args, 5000, 5000)
                .unwrap()
                .contains("not started")
        );
        assert!(
            mounts
                .read(&active, "A", &args, 5000, 5000)
                .unwrap()
                .contains("node you are working on")
        );
    }
    active.apply(Change::Finish {
        node: "#1".into(),
        answer: Some("original".into()),
        failure: None,
        level3: "older projection".into(),
        at_ms: 2,
    });
    assert!(
        mounts
            .read(&active, "A", &request("1", 3), 5000, 5000)
            .unwrap()
            .contains("Answer #1: original")
    );
    active.apply(Change::Abandon {
        node: "#1".into(),
        reason: "wrong file".into(),
    });
    assert!(
        mounts
            .read(&active, "A", &request("1", 3), 5000, 5000)
            .unwrap()
            .contains("abandoned: wrong file")
    );
}

#[test]
fn a_trace_is_visible_only_after_its_scheduler_wake_commits() {
    let mut view = View::default();
    let mut mounts = Mounts::default();
    let args = request("S1", 1);
    let mut trace = ThreadContext::new("S1".into());
    trace.append(ThreadItem::Question {
        node: "S1".into(),
        text: "scheduler events".into(),
    });
    view.scheduler_contexts.insert("S1".into(), trace);
    let hidden = mounts.read(&view, "A", &args, 5000, 5000).unwrap();
    assert!(hidden.contains("no such node"));
    assert!(!hidden.contains("scheduler events"));
    view.apply(Change::Commit {
        wake: Wake {
            id: "S1".into(),
            ..Wake::default()
        },
    });
    let shown = mounts.read(&view, "A", &args, 5000, 5000).unwrap();
    assert!(shown.starts_with("[S1 · scheduler · level 1]\nQuestion S1: scheduler events"));
}

#[test]
fn placeholder_names_the_intact_output_and_pages_are_independent() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let mut view = running();
    let full = format!("first\nsecond\n{}", "y".repeat(4000));
    let item = output(&full);
    let path = save_output(dir, &item).unwrap().unwrap();
    assert!(Path::new(&path).is_absolute());
    append(&mut view, item, Some(path.clone()));
    let mut mounts = Mounts::default();
    let text = mounts
        .read(&view, "B", &request("#1", 2), 5000, 5000)
        .unwrap();
    assert!(text.contains(&path));
    assert!(!text.contains("second"));
    assert_eq!(read_output(dir, &json!({"path":path})).unwrap(), full);
    let relative = Path::new("outputs").join(Path::new(&path).file_name().unwrap());
    let page = read_output(dir, &json!({"path":relative,"offset":2,"limit":1})).unwrap();
    assert!(page.starts_with("second\n"));
    assert!(page.contains("offset=3"));
    assert!(read_output(dir, &json!({"path":path,"offset":0})).is_err());
    assert!(read_output(dir, &json!({"path":path,"offset":8})).is_err());
    let big_line = "x".repeat(51 * 1024);
    let large = save_output(dir, &output(&format!("a\n{big_line}")))
        .unwrap()
        .unwrap();
    assert!(
        read_output(dir, &json!({"path":large}))
            .unwrap()
            .contains("offset=2")
    );
    assert!(
        read_output(dir, &json!({"path":large,"offset":2}))
            .unwrap()
            .contains("50 KiB")
    );
}

#[test]
fn save_only_text_from_tool_results_and_never_reasoning_or_images() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let thought: ResponseItem = serde_json::from_value(json!({
        "type":"reasoning","summary":[], "encrypted_content":"hidden"
    }))
    .unwrap();
    assert_eq!(save_output(dir, &thought).unwrap(), None);
    let image_only = serde_json::from_value(json!({
        "type":"custom_tool_call_output", "call_id":"image", "output":[
            {"type":"input_image","image_url":"private-image"}
        ]
    }))
    .unwrap();
    assert_eq!(save_output(dir, &image_only).unwrap(), None);
    assert!(!dir.join("outputs").exists());
    let mixed = serde_json::from_value(json!({
        "type":"custom_tool_call_output", "call_id":"id", "output":[
            {"type":"input_text","text":"line one"},
            {"type":"input_image","image_url":"private-image"},
            {"type":"input_text","text":"line two"}
        ]
    }))
    .unwrap();
    let file = save_output(dir, &mixed).unwrap().unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), "line one\nline two");
    let search = serde_json::from_value(json!({
        "type":"tool_search_output","call_id":"call","status":"completed",
        "execution":"client","tools":[{"name":"lookup"}]
    }))
    .unwrap();
    let file = save_output(dir, &search).unwrap().unwrap();
    assert_eq!(fs::read_to_string(file).unwrap(), r#"[{"name":"lookup"}]"#);
}

#[test]
fn oversized_search_line_is_stored_exactly_but_read_reports_its_page_limit() {
    let temp = tempfile::tempdir().unwrap();
    let tools = json!([{"name":"lookup", "description":"目录🙂".repeat(6000)}]);
    let item = serde_json::from_value(json!({
        "type":"tool_search_output", "call_id":"search", "execution":"client",
        "status":"completed", "tools":tools,
    }))
    .unwrap();
    let path = save_output(temp.path(), &item).unwrap().unwrap();
    let mut view = running();
    append(&mut view, item, Some(path.clone()));
    let mut mounts = Mounts::default();
    let page = mounts
        .read(&view, "B", &request("#1", 2), 5000, 5000)
        .unwrap();
    assert!(page.contains(&format!("recorded text in {path}")));
    assert!(!page.contains("目录"));
    let encoded = serde_json::to_string(&tools).unwrap();
    assert!(encoded.len() > 50 * 1024);
    assert_eq!(fs::read_to_string(&path).unwrap(), encoded);
    let line = read_output(temp.path(), &json!({"path":path})).unwrap();
    assert!(line.contains("50 KiB"));
    assert!(line.contains("Ask a thread"));
    assert!(!line.contains("目录"));
}

#[test]
fn read_cannot_escape_the_process_or_read_the_journal_even_through_a_hard_link() {
    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path();
    let journal = dir.join("journal.jsonl");
    fs::write(&journal, "private").unwrap();
    let output = save_output(dir, &output("allowed")).unwrap().unwrap();
    let name = Path::new(&output).file_name().unwrap();
    for path in [
        journal.clone(),
        dir.join(name),
        dir.join("outputs/../journal.jsonl"),
        dir.join("outputs").join("..").join("outputs").join(name),
        dir.join("outputs/unknown.txt"),
    ] {
        assert!(read_output(dir, &json!({"path":path})).is_err());
    }
    fs::remove_file(&output).unwrap();
    fs::hard_link(journal, &output).unwrap();
    assert!(read_output(dir, &json!({"path":output})).is_err());
}

#[cfg(unix)]
#[test]
fn directory_and_file_symlinks_are_rejected() {
    use std::os::unix::fs::symlink;

    let temp = tempfile::tempdir().unwrap();
    let dir = temp.path().join("process");
    let outside = temp.path().join("other");
    let path = save_output(&dir, &output("real")).unwrap().unwrap();
    fs::remove_file(&path).unwrap();
    fs::write(&outside, "private").unwrap();
    symlink(&outside, &path).unwrap();
    assert!(read_output(&dir, &json!({"path":path})).is_err());
    let alias = temp.path().join("alias");
    fs::create_dir(&alias).unwrap();
    symlink(dir.join("outputs"), alias.join("outputs")).unwrap();
    assert!(save_output(&alias, &output("new")).is_err());
    assert!(read_output(&alias, &json!({"path":path})).is_err());
}
