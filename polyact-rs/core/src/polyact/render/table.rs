//! State is a view of committed nodes and in-flight observations. A table
//! change accompanies the next request; it never schedules a request itself.

use super::super::state::Event;
use super::super::state::Node;
use super::super::state::Status;
use super::super::state::Thread;
use super::super::state::View;
use super::super::state::Wake;
use super::Transcript;
use super::chars;
use super::formatted;
use super::percent;
use super::prefix;
use super::size;
use super::summary;
use super::tokens;
use super::wake_text;
use std::collections::HashMap;
use std::collections::HashSet;

const COLUMNS: &str = "id  |  thread  |  status  |  level 1  |  level 2  |  level 3  |  title";

fn short(text: &str) -> String {
    let line = text.trim().lines().next().unwrap_or_default();
    if chars(line) > 100 {
        format!("{}...", prefix(line, 97))
    } else {
        line.to_string()
    }
}

fn title(event: &Event) -> String {
    match event {
        Event::User { id, .. } => format!("user message {id}"),
        Event::Answer { node, .. } => format!("answer {node}"),
        Event::Failed { node, .. } => format!("{node} failed"),
        Event::CommandDone { thread, .. } => format!("command of thread {thread} ended"),
        Event::LogFull { nodes, .. } => format!(
            "summary of the log up to {}",
            nodes.last().map_or("-", String::as_str)
        ),
        Event::Abandoned { node, .. } => format!("user abandoned {node}"),
        Event::Goal { .. } => "process goal".into(),
        Event::Notice { .. } => "process notice".into(),
    }
}

fn wake_row(view: &View, transcript: &Transcript<'_>, wake: &Wake, suffix: &str) -> String {
    let title = short(&wake.events.iter().map(title).collect::<Vec<_>>().join("; "));
    let level3 = tokens(&wake_text(wake));
    // The wake's question also saw every answer it judged. Its public log
    // contains event labels only. Estimate from what the journal retained.
    let judged = wake
        .events
        .iter()
        .map(|event| match event {
            Event::Answer { node, .. } | Event::Failed { node, .. } => view
                .nodes
                .get(node)
                .map_or(0, |n| tokens(&transcript.node_text(n, false))),
            _ => 0,
        })
        .sum::<usize>();
    let size = formatted(level3 + judged);
    format!(
        "{}  |  scheduler  |  merged{suffix}  |  {size}  |  {size}  |  {}  |  {title}",
        wake.id,
        formatted(level3)
    )
}

fn node_row(transcript: &Transcript<'_>, node: &Node, suffix: &str, change: bool) -> String {
    let mut status = match node.status {
        Status::Queued => "queued",
        Status::Running => "running",
        Status::Inherited => "inherited",
        Status::Uncommitted => "uncommitted",
        Status::Merged => "merged",
        Status::Abandoned => "abandoned",
        Status::Cancelled => "cancelled",
    }
    .to_owned();
    status.push_str(suffix);
    let facts = transcript.facts(&node.id);
    if let Some((_, reason)) = &node.abandoned
        && !reason.is_empty()
        && (change || !node.abandoned_at_merge)
    {
        status.push_str(&format!(": {}", short(reason)));
    }
    if node.status == Status::Running && facts.is_some_and(|f| f.user_steered) {
        status.push_str(" (has steer)");
    }
    let answered = node.answer.is_some() || node.failure.is_some();
    let mut sizes = ["-".to_string(), "-".to_string(), "-".to_string()];
    if answered || (node.status == Status::Running && !change) {
        if let Some(facts) = facts {
            let (full, masked) = facts.sizes();
            sizes[0] = formatted(full);
            sizes[1] = formatted(masked);
        }
        if answered {
            sizes[2] = formatted(tokens(&transcript.node_text(node, false)));
        }
    }
    format!(
        "{}  |  {}  |  {status}  |  {}  |  {}",
        node.id,
        node.thread,
        sizes.join("  |  "),
        node.title
    )
}

fn thread_row(
    view: &View,
    transcript: &Transcript<'_>,
    thread: &Thread,
    reader: Option<&str>,
    now_ms: i64,
    brief: bool,
) -> String {
    let name = if reader == Some(thread.id.as_str()) {
        format!("{} (you)", thread.id)
    } else {
        thread.id.clone()
    };
    let active = view.active(&thread.id);
    let running = active.filter(|node| node.status == Status::Running);
    let mut status = if let Some(node) = running {
        let elapsed = |since| now_ms.saturating_sub(since).max(0) / 1000;
        if let Some((name, since, count)) = thread.pending_tools.oldest() {
            let mut text = format!("running, waiting for {name}");
            if let Some(since) = since {
                let seconds = elapsed(since);
                if seconds < 60 {
                    text.push_str(&format!(" {seconds}s"));
                } else {
                    text.push_str(&format!(" {} min", seconds / 60));
                }
            }
            if count > 1 {
                text.push_str(&format!(" (+{} more)", count - 1));
            }
            text
        } else {
            let quiet = elapsed(thread.last_active_ms.max(node.at_ms));
            if quiet >= 60 {
                format!("running, quiet for {} min", quiet / 60)
            } else {
                format!("running, last activity {quiet}s ago")
            }
        }
    } else if active.is_some() {
        "queued".into()
    } else if thread.closed_by.is_some() {
        "closed".into()
    } else {
        "idle".into()
    };
    if active.is_some() && thread.closed_by.is_some() {
        status.push_str(", then closed");
    }
    let model = running
        .or_else(|| {
            thread
                .nodes
                .iter()
                .rev()
                .filter_map(|id| view.nodes.get(id))
                .find(|node| node.settings.window > 0)
        })
        .filter(|node| node.settings.window > 0)
        .map_or_else(
            || "-".to_string(),
            |node| {
                format!(
                    "{} / {}",
                    node.settings.model,
                    formatted(node.settings.window)
                )
            },
        );
    let used = if thread.limit > 0 {
        format!(
            "{} / {} ({}%)",
            formatted(thread.used),
            formatted(thread.limit),
            percent(thread.used, thread.limit)
        )
    } else {
        "-".into()
    };
    let mut held = thread
        .nodes
        .iter()
        .skip(if brief {
            thread
                .nodes
                .len()
                .saturating_sub(3)
                .max(thread.inherited_nodes)
        } else {
            thread.inherited_nodes
        })
        .filter_map(|id| {
            let facts = transcript.facts(id)?;
            (facts.level > 0).then(|| format!("{id}({})", facts.level))
        })
        .collect::<Vec<_>>()
        .join(" ");
    if held.is_empty() {
        held.push('-');
    }
    let counts = running.map_or_else(
        || "-".into(),
        |node| {
            transcript.facts(&node.id).map_or_else(
                || "0 / 0".into(),
                |f| format!("{} / {}", f.replies, f.calls),
            )
        },
    );
    [
        name,
        status,
        model,
        used,
        held,
        counts,
        thread.workspace.clone(),
    ]
    .join("  |  ")
}

fn fork_workspace_note(view: &View, lines: &mut Vec<String>) {
    if view
        .threads
        .values()
        .any(|t| t.inherited_nodes > 0 && t.workspace != "main")
    {
        lines.push("Fork: main is shared. Separate workspaces in inherited records belong to the source process. The same names here refer to independent checkouts starting from main's HEAD, without the source's unmerged work.".into());
    }
}

pub(super) fn render(
    view: &View,
    transcript: &Transcript<'_>,
    reader: Option<&str>,
    now_ms: i64,
    window: usize,
    log_tokens: usize,
    events: &[Event],
) -> String {
    let size = size(log_tokens, window);
    let start = view.summary.unwrap_or_default();
    let log_line = if let Some(at) = view.summary {
        let summary = &view.log[at];
        let ranges = summary::ranges(&view.log[..at]);
        let visible = view.log.len() - at;
        format!(
            "Log: starts with the summary {summary}, which replaces {ranges} (rows marked compacted; mount them to read them); {visible} nodes, {size}"
        )
    } else {
        format!("Log: {} nodes, {size}", view.log.len())
    };
    let mut lines = vec![log_line, "\nNodes".to_string(), COLUMNS.to_string()];
    let mut listed = HashSet::new();
    for (i, id) in view.log.iter().enumerate() {
        let suffix = if i < start { ", compacted" } else { "" };
        if let Some(wake) = view.wakes.get(id) {
            lines.push(wake_row(view, transcript, wake, suffix));
        } else if let Some(node) = view.nodes.get(id) {
            lines.push(node_row(transcript, node, suffix, false));
            listed.insert(id.as_str());
        }
    }
    for node in view.nodes.values() {
        if !listed.contains(node.id.as_str()) {
            lines.push(node_row(transcript, node, "", false));
        }
    }
    lines.push("\nUser messages".into());
    lines.push("id  |  node  |  status  |  first line".into());
    let mut seen = HashSet::new();
    for message in &view.users {
        seen.insert(message.id.as_str());
        let status = message.answered_in.as_ref().map_or_else(
            || {
                if message.inherited {
                    "fork history".to_string()
                } else {
                    "not answered".to_string()
                }
            },
            |id| format!("answered in {id}"),
        );
        lines.push(format!(
            "{}  |  {}  |  {status}  |  {}",
            message.id,
            message.node,
            short(&message.text)
        ));
    }
    for event in events.iter().chain(&view.pending) {
        if let Event::User { id, text } = event
            && seen.insert(id.as_str())
        {
            lines.push(format!("{id}  |  -  |  not answered  |  {}", short(text)));
        }
    }
    lines.push("\nThreads".into());
    lines.push("name  |  status  |  model / window  |  size / limit  |  nodes held (level)  |  replies / calls  |  workspace".into());
    for thread in view.threads.values() {
        lines.push(thread_row(view, transcript, thread, reader, now_ms, false));
    }
    lines.push(String::new());
    fork_workspace_note(view, &mut lines);
    if view.workspace_notes.is_empty() {
        lines.push("Workspaces not in use: none".into());
    } else {
        lines.extend(view.workspace_notes.iter().cloned());
    }
    lines.extend(view.background.iter().cloned());
    lines.join("\n")
}

/// A bounded index for large histories. Keep live and unjudged work, all
/// pending users, the reader, and links to the original, mountable records.
/// The committed log and the scheduler's actual event texts are separate.
pub(super) fn brief(
    view: &View,
    transcript: &Transcript<'_>,
    reader: Option<&str>,
    now_ms: i64,
    window: usize,
    log_tokens: usize,
    recent: usize,
) -> String {
    let start = view.summary.unwrap_or_default();
    let mut lines = vec![format!(
        "Log: {} nodes, {}. State table abbreviated to fit. Mount older scheduler nodes by S number and worker nodes by # number.",
        view.log.len().saturating_sub(start),
        size(log_tokens, window)
    )];
    if let Some(at) = view.summary {
        lines.push(format!(
            "Summary {} replaces {at} earlier log entries.",
            view.log[at]
        ));
    }
    let span = |first: Option<&String>, last: Option<&String>| match (first, last) {
        (Some(a), Some(b)) => format!("{a} … {b}"),
        _ => "none".into(),
    };
    lines.push(format!(
        "Scheduler IDs: {}. Worker node IDs: {}. Ranges may have gaps.",
        span(view.wakes.keys().next(), view.wakes.keys().next_back()),
        span(view.nodes.keys().next(), view.nodes.keys().next_back())
    ));
    lines.push("\nNodes".into());
    lines.push(COLUMNS.into());
    let mut live = HashSet::new();
    for node in view.nodes.values().filter(|node| {
        matches!(
            node.status,
            Status::Running | Status::Queued | Status::Uncommitted
        )
    }) {
        live.insert(node.thread.as_str());
        lines.push(node_row(transcript, node, "", false));
    }
    for id in view
        .log
        .iter()
        .skip(start.max(view.log.len().saturating_sub(recent)))
    {
        if let Some(wake) = view.wakes.get(id) {
            lines.push(wake_row(view, transcript, wake, ""));
        } else if let Some(node) = view.nodes.get(id) {
            lines.push(node_row(transcript, node, "", false));
        }
    }
    lines.push("\nUser messages".into());
    let tail = view.users.len().saturating_sub(recent);
    let mut older = view.users[..tail]
        .iter()
        .filter(|user| !user.inherited && user.answered_in.is_none());
    if let Some(first) = older.next() {
        let mut count = 1;
        let mut last = first;
        for user in older {
            count += 1;
            last = user;
        }
        lines.push(format!("{count} older unanswered messages between {} ({}) and {} ({}); mount their scheduler nodes for the original text.",first.id,first.node,last.id,last.node));
    }
    for user in &view.users[tail..] {
        let status = user.answered_in.as_ref().map_or_else(
            || {
                if user.inherited {
                    "fork history".into()
                } else {
                    "not answered".into()
                }
            },
            |id| format!("answered in {id}"),
        );
        lines.push(format!(
            "{}  |  {}  |  {status}  |  {}",
            user.id,
            user.node,
            short(&user.text)
        ));
    }
    for event in &view.pending {
        if let Event::User { id, text } = event {
            lines.push(format!("{id}  |  -  |  not answered  |  {}", short(text)));
        }
    }
    lines.push("\nThreads (last three held levels shown)".into());
    lines.push("name  |  status  |  model / window  |  size / limit  |  nodes held (level)  |  replies / calls  |  workspace".into());
    let mut idle = 0;
    let mut closed = 0;
    for (index, thread) in view.threads.values().enumerate() {
        if reader == Some(thread.id.as_str())
            || live.contains(thread.id.as_str())
            || index >= view.threads.len().saturating_sub(recent)
        {
            lines.push(thread_row(view, transcript, thread, reader, now_ms, true));
        } else if thread.closed_by.is_some() {
            closed += 1;
        } else {
            idle += 1;
        }
    }
    if idle + closed > 0 {
        lines.push(format!(
            "Earlier threads not shown: {idle} idle, {closed} closed."
        ));
    }
    fork_workspace_note(view, &mut lines);
    lines.extend(view.workspace_notes.iter().cloned());
    lines.extend(view.background.iter().cloned());
    lines.join("\n")
}

/// An in-memory cursor. Always take a fresh snapshot after actually delivering
/// the new rows, after receiving a full table, or after a window rebuild.
#[derive(Clone, Debug, Default)]
pub(in super::super) struct TableSeen {
    statuses: HashMap<String, Status>,
    closed: HashSet<String>,
    quarter: usize,
}

fn quarter(thread: &Thread) -> usize {
    thread
        .used
        .saturating_mul(4)
        .checked_div(thread.limit)
        .unwrap_or_default()
}

pub(in super::super) fn table_seen(view: &View, reader: &str) -> TableSeen {
    TableSeen {
        statuses: view
            .nodes
            .values()
            .map(|n| (n.id.clone(), n.status))
            .collect(),
        closed: view
            .threads
            .values()
            .filter(|t| t.closed_by.is_some())
            .map(|t| t.id.clone())
            .collect(),
        quarter: view.threads.get(reader).map_or(0, quarter),
    }
}

pub(in super::super) fn table_changes_at(
    view: &View,
    seen: &TableSeen,
    reader: &str,
    threshold: usize,
) -> Option<String> {
    let mut changed = view
        .nodes
        .values()
        .filter(|n| seen.statuses.get(&n.id) != Some(&n.status))
        .peekable();
    let mut lines = Vec::new();
    if changed.peek().is_some() {
        let transcript = Transcript::new(view);
        lines.push("State table, changed while you work:".to_string());
        lines.push(COLUMNS.to_string());
        for node in changed {
            lines.push(node_row(&transcript, node, "", true));
        }
    }
    let closed = view
        .threads
        .values()
        .filter(|thread| thread.closed_by.is_some() && !seen.closed.contains(&thread.id))
        .map(|thread| {
            if reader == thread.id {
                format!("{reader} (you)")
            } else {
                thread.id.clone()
            }
        })
        .collect::<Vec<_>>();
    if !closed.is_empty() {
        if lines.is_empty() {
            lines.push("State table, changed while you work:".to_string());
            lines.push(COLUMNS.to_string());
        }
        lines.push(format!(
            "Closed (given no further question): thread {}",
            closed.join(", ")
        ));
    }
    if let Some(thread) = view.threads.get(reader)
        && thread.limit > 0
    {
        if lines.is_empty() && quarter(thread) <= seen.quarter {
            return None;
        }
        lines.push(format!(
            "Your context now: {} / {} ({}% of the window). Shortening is checked at {threshold} tokens using reported usage plus estimated additions when available.",
            formatted(thread.used),
            formatted(thread.limit),
            percent(thread.used, thread.limit)
        ));
    }
    (!lines.is_empty()).then(|| lines.join("\n"))
}
