//! Snapshots for the terminal, independent of the model's context levels.
//! The screen can inspect tool outputs but never receives raw reasoning items.
use super::context::ThreadItem;
use super::engine::Engine;
use super::prompt::ReplyMark;
use super::render;
use super::state::{Event, Part, PlanItem, Status, Wake};
use polyact_protocol::protocol::PolyActActivity;
use polyact_protocol::protocol::PolyActNode;
use polyact_protocol::protocol::PolyActNodeTiming;
use std::collections::HashMap;

#[derive(Default)]
pub(super) struct Display {
    versions: HashMap<String, (usize, String, bool)>,
    // A cancelled or failed attempt is not a committed wake. Its live row
    // still needs a final revision, even when there will be no next wake.
    active: Option<PolyActNode>,
}

impl Display {
    pub fn changes(&mut self, e: &Engine) -> Vec<PolyActNode> {
        self.changes_where(e, |_| true)
    }

    pub(super) fn changes_where(
        &mut self,
        e: &Engine,
        include: impl Fn(&str) -> bool,
    ) -> Vec<PolyActNode> {
        let mut changes = Vec::new();
        let v = &e.store.view;
        if e.awake.is_none()
            && let Some(mut snapshot) = self.active.take()
            && !v.wakes.contains_key(&snapshot.id)
        {
            self.versions.remove(&snapshot.id);
            snapshot.running_since_ms = None;
            snapshot.current_activity = None;
            snapshot.status = if v.scheduler_calls_failed > 0 {
                "failed"
            } else {
                "stopped"
            }
            .into();
            snapshot.usage = v.usage.get(&snapshot.id).cloned();
            if include(&snapshot.id) {
                changes.push(snapshot);
            }
        }
        // Replay the plan at this wake, never the latest plan on older rows.
        let mut plan = &[][..];
        for id in v
            .wakes
            .keys()
            .chain(e.awake.iter().map(|a| &a.draft.wake.id))
        {
            let (wake, active) = match v.wakes.get(id) {
                Some(w) => (w, false),
                None => (&e.awake.as_ref().expect("active wake").draft.wake, true),
            };
            let status = if active { "running" } else { "merged" };
            if let Some(items) = wake.plan.as_deref() {
                plan = items;
            }
            if !include(id) {
                continue;
            }
            let context = if active {
                e.awake.as_ref().map(|a| &a.context)
            } else {
                v.scheduler_contexts.get(id)
            };
            let count = context.map_or(0, |c| c.items().len()) + wake.parts.len();
            let live = e.awake.as_ref().filter(|_| active);
            let sampling = live.is_some_and(|a| a.sampling);
            if !self.dirty(id, count, status, sampling) {
                continue;
            }
            let mut snapshot = scheduler(wake, status, plan);
            snapshot.current_activity =
                live.and_then(|a| current_activity(sampling, &a.pending_tools));
            snapshot.usage = v.usage.get(id).cloned();
            if let Some(c) = context {
                let activity = snapshot.activity.get_or_insert_default();
                // Successful scheduler actions are already recorded in wake.parts.
                // Retain rejected calls too, without exposing the wake's input tables.
                let (steps, preview) = c.display_snapshot(id, None, !active);
                activity.extend(preview.into_iter().filter(|step| {
                    matches!(
                        step,
                        PolyActActivity::Tool {
                            success: Some(false),
                            ..
                        }
                    )
                }));
                if !steps.is_empty() {
                    snapshot.detail = steps;
                }
            }
            if active {
                self.active = Some(snapshot.clone());
            }
            changes.push(snapshot);
        }
        for n in v.nodes.values() {
            if !include(&n.id) {
                continue;
            }
            let t = &v.threads[&n.thread];
            let status = match n.status {
                Status::Queued => "queued",
                Status::Cancelled => "cancelled",
                Status::Abandoned => "abandoned",
                Status::Running => "running",
                _ if n.failure.as_ref().is_some_and(|s| s.starts_with("stopped")) => "stopped",
                _ if n.failure.is_some() => "failed",
                Status::Inherited => "inherited",
                Status::Uncommitted => "uncommitted",
                Status::Merged => "merged",
            };
            let count = if n.status == Status::Running {
                t.context.items().len()
            } else {
                0
            };
            let sampling = n.status == Status::Running && e.sampling(&n.thread);
            if !self.dirty(&n.id, count, status, sampling) {
                continue;
            }
            let (detail, activity) = t.context.display_activity(&n.id, n.answer.as_deref());
            changes.push(PolyActNode {
                current_activity: if n.status == Status::Running {
                    current_activity(sampling, &t.pending_tools)
                } else {
                    None
                },
                running_since_ms: (n.status == Status::Running).then_some(n.at_ms),
                timing: t.context.items().iter().rev().find_map(|item| match item {
                    ThreadItem::End { node, at_ms, .. } if node == &n.id => {
                        Some(PolyActNodeTiming {
                            started_at_ms: n.at_ms,
                            completed_at_ms: *at_ms,
                        })
                    }
                    _ => None,
                }),
                activity: Some(activity),
                usage: v.usage.get(&n.id).cloned(),
                id: n.id.clone(),
                thread: Some(n.thread.clone()),
                title: n.title.clone(),
                status: status.into(),
                workspace: Some(t.workspace.clone()),
                question: n.question.clone(),
                detail,
                answer: n.answer.clone(),
                reason: n
                    .abandoned
                    .as_ref()
                    .map(|a| a.1.clone())
                    .or_else(|| n.failure.clone()),
            });
        }
        changes
    }
    fn dirty(&mut self, id: &str, n: usize, status: &str, sampling: bool) -> bool {
        if self
            .versions
            .get(id)
            .is_some_and(|(len, last, active)| *len == n && last == status && *active == sampling)
        {
            return false;
        }
        self.versions
            .insert(id.to_string(), (n, status.into(), sampling));
        true
    }
}

fn current_activity(sampling: bool, tools: &super::context::PendingTools) -> Option<String> {
    match tools.oldest() {
        Some((name, _, 1)) => Some(format!("Running {name}")),
        Some((_, _, count)) => Some(format!("Running {count} tools")),
        None if sampling => Some("Thinking".into()),
        None => None,
    }
}

fn scheduler(w: &Wake, status: &str, plan: &[PlanItem]) -> PolyActNode {
    let question = w
        .events
        .iter()
        .map(|e| match e {
            Event::User { text, .. } => text.clone(),
            Event::Answer { node, thread, .. } => format!("Thread {thread} answered {node}"),
            Event::Failed { node, error, .. } => format!("{node}: {error}"),
            Event::LogFull { .. } => "Summarize the log".into(),
            Event::Abandoned { node, reason } => format!("User abandoned {node}: {reason}"),
            // The terminal may use this as fallback text before the scheduler
            // has replied. Keep collection instructions in the full trace.
            Event::CommandDone { text, thread } => text
                .strip_suffix(&format!(
                    ". Use write_stdin in thread {thread} to collect its output."
                ))
                .unwrap_or(text)
                .to_owned(),
            Event::Goal { text } | Event::Notice { text } => text.clone(),
        })
        .collect::<Vec<_>>()
        .join("\n");
    // Never put raw user text, intermediate replies or error output in a
    // collapsed scheduler row.
    let title = match w.events.as_slice() {
        [Event::LogFull { .. }] => "Summarize the log".to_string(),
        [Event::Answer { node, thread } | Event::Failed { node, thread, .. }] => {
            format!("Review {thread} {node}")
        }
        [Event::CommandDone { thread, .. }] => format!("Review background work on {thread}"),
        _ if !w.sends.is_empty() => "Dispatch work".to_string(),
        _ => "Review incoming events".to_string(),
    };
    let answer = w.parts.iter().rev().find_map(|p| match p {
        Part::Reply(r) if r.mark == ReplyMark::Answer => Some(r.text.clone()),
        _ => None,
    });
    let mut activity = Vec::new();
    for part in &w.parts {
        match part {
            // ToUser is already a separate native chat message. The terminal
            // renders Answer after these steps. Keep both in the full journal.
            Part::Reply(reply)
                if matches!(reply.mark, ReplyMark::Judgement | ReplyMark::Intent) =>
            {
                activity.push(PolyActActivity::Message {
                    text: reply.text.clone(),
                });
            }
            Part::Action(text) if !text.starts_with("wrote the plan (") => {
                activity.push(PolyActActivity::Action { text: text.clone() });
            }
            _ => {}
        }
    }
    activity.extend(plan.iter().map(|entry| PolyActActivity::Plan {
        text: entry.text.clone(),
        status: entry.status.clone(),
    }));
    if activity.is_empty()
        && answer.is_none()
        && w.parts
            .iter()
            .any(|part| matches!(part, Part::Reply(r) if r.mark == ReplyMark::ToUser))
    {
        activity.push(PolyActActivity::Action {
            text: "Reply to user".into(),
        });
    }
    PolyActNode {
        current_activity: None,
        running_since_ms: (status == "running").then_some(w.at_ms),
        timing: w.completed_at_ms.map(|completed_at_ms| PolyActNodeTiming {
            started_at_ms: w.at_ms,
            completed_at_ms,
        }),
        activity: Some(activity),
        usage: None,
        id: w.id.clone(),
        thread: None,
        title,
        status: status.into(),
        question,
        detail: render::wake_text(w),
        answer,
        workspace: None,
        reason: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polyact::prompt::Reply;
    use pretty_assertions::assert_eq;

    #[test]
    fn current_activity_matches_pending_calls_by_id_without_exposing_arguments() {
        let mut tools = super::super::context::PendingTools::default();
        assert_eq!(current_activity(false, &tools), None);
        for id in ["a", "b"] {
            let call = serde_json::from_value(serde_json::json!({
                "type":"function_call","name":"exec","arguments":"private script","call_id":id
            }))
            .unwrap();
            tools.observe("#1", &call, None);
        }
        assert_eq!(
            current_activity(true, &tools).as_deref(),
            Some("Running 2 tools")
        );
        for (id, expected) in [("b", "Running exec"), ("a", "Thinking")] {
            let result = serde_json::from_value(serde_json::json!({
                "type":"function_call_output","call_id":id,"output":"private output"
            }))
            .unwrap();
            tools.observe("#1", &result, None);
            assert_eq!(current_activity(true, &tools).as_deref(), Some(expected));
        }
    }

    #[test]
    fn scheduler_preview_omits_only_the_runtime_collection_instruction() {
        let text = "Background command 50165 from W #70 exited with code 1. Use write_stdin in thread W to collect its output.";
        let wake = Wake {
            id: "S1".into(),
            events: vec![
                Event::CommandDone {
                    thread: "W".into(),
                    text: text.into(),
                },
                Event::Notice { text: text.into() },
            ],
            ..Wake::default()
        };
        let snapshot = scheduler(&wake, "running", &[]);
        assert_eq!(
            snapshot.question,
            format!("Background command 50165 from W #70 exited with code 1\n{text}")
        );
        assert!(snapshot.detail.contains(text));
    }

    #[test]
    fn scheduler_preview_keeps_the_judgement_without_repeating_visible_messages() {
        let reply = |mark, text: &str| {
            Part::Reply(Reply {
                mark,
                text: text.into(),
                answers: vec![],
                attachments: vec![],
                reuse: None,
            })
        };
        let wake = Wake {
            id: "S2".into(),
            parts: vec![
                reply(ReplyMark::Judgement, "A confirmed the size."),
                reply(ReplyMark::ToUser, "The file is 17 bytes."),
            ],
            ..Wake::default()
        };
        let snapshot = scheduler(&wake, "merged", &[]);
        assert_eq!(
            snapshot.activity.unwrap(),
            vec![PolyActActivity::Message {
                text: "A confirmed the size.".into()
            }]
        );
        assert!(snapshot.detail.contains("The file is 17 bytes."));
    }
}
