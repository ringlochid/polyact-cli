//! Worker-only access to other saved processes. Account and ownership checks
//! precede journal access on every call, including continuations.
use super::ProcessTool;
use super::Role;
use crate::polyact::goals;
use crate::polyact::mounts::Mounts;
use crate::polyact::render;
use crate::polyact::state::View;
use crate::polyact::store::Store;
use crate::session::session::Session;
use polyact_protocol::ThreadId;
use polyact_thread_store::ListThreadsParams;
use polyact_thread_store::LocalHistoryAccount;
use polyact_thread_store::LocalThreadStore;
use polyact_thread_store::ReadThreadParams;
use polyact_thread_store::SortDirection;
use polyact_thread_store::ThreadSortKey;
use serde::Deserialize;
use serde_json::Value;
use serde_json::json;
use std::hash::DefaultHasher;
use std::hash::Hash;
use std::hash::Hasher;
use std::path::Path;

const UNAVAILABLE: &str = "Process not found or unavailable to this account.";
const INVALID_CURSOR: &str =
    "Invalid cursor or history changed. Restart the read without a cursor.";

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct List {
    query: Option<String>,
    cursor: Option<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Read {
    process: ThreadId,
    cursor: Option<String>,
    thread: Option<String>,
    nodes: Option<Vec<String>>,
    level: Option<u8>,
}

pub(super) async fn run(
    role: &Role,
    session: &Session,
    tool: ProcessTool,
    args: Value,
    output_bytes: usize,
) -> Result<String, String> {
    let name = role
        .thread
        .as_deref()
        .ok_or("Only workers can read process history.")?;
    let (current, budget) = {
        let engine = role.engine.lock().await;
        let window = engine
            .admitted(Some(name))
            .map_err(|e| e.to_string())?
            .window;
        let thread = engine
            .store
            .view
            .threads
            .get(name)
            .ok_or("Unknown thread")?;
        let room = window.saturating_sub(thread.used);
        (
            engine.store.meta.id.clone(),
            room.saturating_mul(4)
                .min(window.saturating_mul(8) / 5)
                .min(24 * 1024)
                .min(output_bytes),
        )
    };
    if !session
        .services
        .thread_store
        .as_any()
        .is::<LocalThreadStore>()
    {
        return Err("Process history requires a local thread store.".into());
    }
    let config = session.get_config().await;
    let home = config.polyact_home.as_path();
    let auth = session.services.auth_manager.auth_cached();
    // Match the app server's current-account-only discovery, including its
    // API key and pre-enforcement history behavior.
    let account =
        (!auth.as_ref().is_some_and(|a| a.is_api_key_auth())).then(|| LocalHistoryAccount {
            user_id: auth.as_ref().and_then(|a| a.get_chatgpt_user_id()),
            account_id: auth.as_ref().and_then(|a| a.get_account_id()),
        });
    if tool == ProcessTool::ListProcesses {
        let list = serde_json::from_value(args).map_err(|e| e.to_string())?;
        return list_processes(session, home, account.as_ref(), &current, list).await;
    }
    let request: Read = serde_json::from_value(args).map_err(|e| e.to_string())?;
    let id = request.process;
    if id.to_string() == current {
        return Err("Use mount for this process.".into());
    }
    let thread = session
        .services
        .thread_store
        .read_thread(ReadThreadParams {
            thread_id: id,
            include_archived: true,
            include_history: false,
        })
        .await
        .map_err(|_| UNAVAILABLE)?;
    if thread.thread_id != id {
        return Err(UNAVAILABLE.into());
    }
    if let Some(account) = account
        && !account
            .includes(home, id, thread.rollout_path.as_deref(), &[id], &mut None)
            .await
    {
        return Err(UNAVAILABLE.into());
    }
    let dir = goals::directory(home, id);
    tokio::task::spawn_blocking(move || {
        let view =
            Store::snapshot(&dir).map_err(|e| format!("Cannot read process history: {e}"))?;
        read(&view, tool, request, budget)
    })
    .await
    .map_err(|e| e.to_string())?
}

async fn list_processes(
    session: &Session,
    home: &Path,
    account: Option<&LocalHistoryAccount>,
    current: &str,
    list: List,
) -> Result<String, String> {
    let page = session
        .services
        .thread_store
        .list_threads(ListThreadsParams {
            included_thread_ids: None,
            page_size: 25,
            cursor: list.cursor,
            sort_key: ThreadSortKey::UpdatedAt,
            sort_direction: SortDirection::Desc,
            allowed_sources: Vec::new(),
            model_providers: None,
            cwd_filters: None,
            relation_filter: None,
            archived: false,
            section: None,
            project_id: None,
            search_term: list.query,
            use_state_db_only: false,
        })
        .await
        .map_err(|e| e.to_string())?;
    let ids = page
        .items
        .iter()
        .map(|item| item.thread_id)
        .collect::<Vec<_>>();
    let mut paths = None;
    let mut processes = Vec::new();
    for item in page.items {
        let id = item.thread_id;
        if id.to_string() == current || !goals::stored(home, id) {
            continue;
        }
        if let Some(account) = account
            && !account
                .includes(home, id, item.rollout_path.as_deref(), &ids, &mut paths)
                .await
        {
            continue;
        }
        processes.push(json!({
            "process": id,
            "title": item.name.as_deref().unwrap_or(&item.preview).chars().take(200).collect::<String>(),
            "updated_at": item.updated_at,
        }));
    }
    Ok(json!({"processes": processes, "next_cursor": page.next_cursor}).to_string())
}

fn read(view: &View, tool: ProcessTool, request: Read, budget: usize) -> Result<String, String> {
    let text = match tool {
        ProcessTool::ReadLog if request.nodes.is_none() && request.level.is_none() => {
            render::history_log(view, request.thread.as_deref())
        }
        ProcessTool::ReadNode if request.thread.is_none() => {
            let nodes = request.nodes.as_deref().ok_or("Expected node IDs.")?;
            if nodes.is_empty() || nodes.len() > 32 {
                return Err("Request between 1 and 32 nodes.".into());
            }
            let args = json!({"nodes": nodes, "level": request.level.unwrap_or(3)});
            // A fresh projection shares the exact mount rendering while keeping
            // its incremental cursor state entirely outside the live process.
            Mounts::default().read_with(view, "", &args, |text| (text, true))?
        }
        _ => return Err("Invalid arguments for this history tool.".into()),
    };
    page(&text, &request, budget.saturating_sub(256))
}

// Bind continuations to the request and previously returned prefix. Appending
// entries is safe, but revising a running node must never silently skip text.
fn page(text: &str, request: &Read, limit: usize) -> Result<String, String> {
    let cursor = |prefix: &str| {
        let mut hash = DefaultHasher::new();
        request.process.hash(&mut hash);
        request.thread.hash(&mut hash);
        request.nodes.hash(&mut hash);
        request.level.hash(&mut hash);
        prefix.hash(&mut hash);
        format!("{}-{:016x}", prefix.len(), hash.finish())
    };
    let start = if let Some(token) = request.cursor.as_deref() {
        let offset = token
            .split_once('-')
            .and_then(|(n, _)| n.parse::<usize>().ok())
            .ok_or(INVALID_CURSOR)?;
        if cursor(text.get(..offset).ok_or(INVALID_CURSOR)?) != token {
            return Err(INVALID_CURSOR.into());
        }
        offset
    } else {
        0
    };
    if limit < 4 {
        return Err("Insufficient context to read history.".into());
    }
    // A raw slice can grow sixfold in JSON. The model must receive the
    // entire page before following its cursor, including escaped tool output.
    let mut end = text.floor_char_boundary(start.saturating_add(limit).min(text.len()));
    loop {
        let encoded = serde_json::to_string(&text[start..end]).map_err(|e| e.to_string())?;
        if encoded.len() - 2 <= limit {
            break;
        }
        end = text.floor_char_boundary(start + (end - start) / 2);
        if end == start {
            return Err("Insufficient context to read history.".into());
        }
    }
    let next = (end < text.len()).then(|| cursor(&text[..end]));
    Ok(
        json!({"process": request.process, "next_cursor":next, "text": &text[start..end]})
            .to_string(),
    )
}
#[cfg(test)]
mod tests {
    use super::*;
    use crate::polyact::context::ThreadItem;
    use crate::polyact::state::Change;
    use crate::polyact::state::SendEntry;
    use crate::polyact::state::Settings;
    use crate::polyact::state::Wake;

    #[test]
    fn escaped_history_pages_fit_the_model_and_preserve_every_byte() {
        let mut view = View::default();
        for i in 1..=128 {
            let event = view.user_event(format!("{i}: {}", "中🙂\n\t\"\\\u{1}".repeat(200)));
            view.apply(Change::Input {
                event: event.clone(),
            });
            view.apply(Change::Commit {
                wake: Wake {
                    id: format!("S{i}"),
                    events: vec![event],
                    ..Default::default()
                },
            });
        }
        view.summary = Some(100);
        let id = ThreadId::new();
        for tool in [ProcessTool::ReadLog, ProcessTool::ReadNode] {
            let mut args = json!({"process":id});
            let count = if tool == ProcessTool::ReadNode {
                args["nodes"] = json!(&view.log[..32]);
                32
            } else {
                128
            };
            let expected = view.log[..count]
                .iter()
                .map(|key| render::node_text(&view, key, true))
                .collect::<Vec<_>>()
                .join("\n\n");
            let mut joined = String::new();
            loop {
                let request = serde_json::from_value(args.clone()).unwrap();
                let raw = read(&view, tool, request, 8192).unwrap();
                assert!(raw.len() <= 8192);
                let page: Value = serde_json::from_str(&raw).unwrap();
                let chunk = page["text"].as_str().unwrap();
                assert!(!chunk.is_empty());
                joined.push_str(chunk);
                assert!(joined.len() <= expected.len());
                if page["next_cursor"].is_null() {
                    break;
                }
                args["cursor"] = page["next_cursor"].clone();
            }
            assert_eq!(joined, expected);
        }
    }

    #[test]
    fn history_cursor_checks_process_level_and_already_returned_text() {
        let mut request: Read = serde_json::from_value(json!({
            "process": ThreadId::new(), "level": 1, "nodes":["#1"]
        }))
        .unwrap();
        let text = "中文🙂abc";
        let first: Value = serde_json::from_str(&page(text, &request, 7).unwrap()).unwrap();
        assert_eq!(first["text"], "中文");
        request.cursor = first["next_cursor"].as_str().map(str::to_string);
        let last: Value = serde_json::from_str(&page(text, &request, 7).unwrap()).unwrap();
        assert_eq!(last["text"], "🙂abc");
        assert!(last["next_cursor"].is_null());
        assert!(page("changed", &request, 7).is_err());
        request.level = Some(2);
        assert!(page(text, &request, 7).is_err());
        request.level = Some(1);
        request.process = ThreadId::new();
        assert!(page(text, &request, 7).is_err());
    }

    #[test]
    fn full_log_and_direct_nodes_are_independent_of_summary_and_mount_state() {
        let mut view = View::default();
        let event = view.user_event("Before summary".into());
        view.apply(Change::Input {
            event: event.clone(),
        });
        view.apply(Change::Commit {
            wake: Wake {
                id: "S1".into(),
                events: vec![event],
                parts: vec![
                    serde_json::from_value(json!({
                        "Reply":{"mark":"answer","text":"Waiting for A."}
                    }))
                    .unwrap(),
                ],
                sends: vec![SendEntry {
                    node: "#1".into(),
                    thread: "A".into(),
                    title: "example".into(),
                    text: "inspect".into(),
                    steer: false,
                    opens: Some("main".into()),
                    images: vec![],
                }],
                ..Default::default()
            },
        });
        view.apply(Change::Start {
            node: "#1".into(),
            settings: Settings::default(),
            at_ms: 1,
            prefix: vec![],
        });
        let output = "detail".repeat(400);
        view.apply(Change::Items {
            at_ms: None,
            thread: "A".into(),
            items: vec![ThreadItem::Message {
                node: "#1".into(),
                item: serde_json::from_value(
                    json!({"type":"function_call_output","call_id":"x","output":output}),
                )
                .unwrap(),
                output_file: Some("outputs/file.txt".into()),
                diagnostics: None,
            }],
        });
        view.apply(Change::Finish {
            node: "#1".into(),
            answer: Some("done".into()),
            failure: None,
            level3: "done".into(),
            at_ms: 2,
        });
        view.apply(Change::Commit {
            wake: Wake {
                id: "S2".into(),
                events: view.wakeable(),
                ..Default::default()
            },
        });
        view.summary = Some(2);
        let all = render::history_log(&view, None);
        assert!(all.contains("Before summary"));
        assert!(all.contains("[internal] Waiting for A."));
        assert!(render::node_text(&view, "S1", true).contains("[internal] Waiting for A."));
        assert!(view.users[0].answered_in.is_none());
        assert!(view.outbox.is_empty());
        assert!(all.find("[S1").unwrap() < all.find("[#1").unwrap());
        assert!(all.find("[#1").unwrap() < all.find("[S2").unwrap());
        assert!(!all.contains(&output));
        let a = render::history_log(&view, Some("A"));
        assert!(a.contains("Answer #1: done"));
        assert!(!a.contains("scheduler"));
        let id = ThreadId::new();
        let details = |level: u8| {
            let request =
                serde_json::from_value(json!({"process":id,"nodes":["#1"],"level":level})).unwrap();
            read(&view, ProcessTool::ReadNode, request, 10_000).unwrap()
        };
        assert!(details(3).contains("Answer #1: done"));
        assert!(details(2).contains("outputs/file.txt"));
        assert!(!details(2).contains(&output));
        assert!(details(1).contains(&output));
        assert_eq!(details(1), details(1));
    }
}
