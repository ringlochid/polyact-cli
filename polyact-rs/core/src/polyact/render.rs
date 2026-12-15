//! Process projections. Never mutate the committed prefix to reflect a decision
//! made later. A mount can instead ask for the current judgement of a node.

mod budget;
mod summary;
mod table;
#[cfg(test)]
mod tests;
mod transcript;

use super::prompt::ReplyMark;
use super::prompt::scheduler_prompt;
use super::state::Event;
use super::state::Part;
use super::state::Status;
use super::state::View;
use super::state::Wake;
use polyact_utils_string::approx_token_count as tokens;
use transcript::Transcript;

pub(super) use budget::SchedulerBudget;
pub(super) use budget::fit_scheduler;
pub(super) use table::TableSeen;
pub(super) use table::table_changes_at;
pub(super) use table::table_seen;

fn chars(text: &str) -> usize {
    // Keep the same unit as String.length in the frozen harness.
    text.encode_utf16().count()
}

fn prefix(text: &str, mut left: usize) -> &str {
    for (index, ch) in text.char_indices() {
        if ch.len_utf16() > left {
            return &text[..index];
        }
        left -= ch.len_utf16();
    }
    text
}

pub(super) fn byte_tokens(bytes: usize) -> usize {
    usize::try_from(polyact_utils_string::approx_tokens_from_byte_count(bytes))
        .unwrap_or(usize::MAX)
}

fn formatted(tokens: usize) -> String {
    if tokens < 1000 {
        return tokens.to_string();
    }
    let tenths = tokens.saturating_add(50) / 100;
    format!("{}.{}K", tenths / 10, tenths % 10)
}

fn percent(used: usize, total: usize) -> String {
    if total == 0 {
        return "?".into();
    }
    ((used as u128 * 100 + total as u128 / 2) / total as u128).to_string()
}

fn size(used: usize, window: usize) -> String {
    format!(
        "{} tokens, {}% of the window",
        formatted(used),
        percent(used, window)
    )
}

#[cfg(test)]
fn window(view: &View) -> usize {
    view.wakes
        .values()
        .rev()
        .map(|wake| wake.settings.window)
        .chain(view.nodes.values().rev().map(|node| node.settings.window))
        .find(|&window| window > 0)
        .unwrap_or_default()
}

fn event_line(event: &Event) -> String {
    match event {
        Event::User { id, text } => format!("The user wrote ({id}): {text}"),
        Event::Answer { node, thread } => format!("Thread {thread} answered {node}."),
        Event::Failed {
            node,
            thread,
            error,
        } => format!("Thread {thread} could not continue {node}: {error}"),
        Event::CommandDone { thread, text } => {
            format!("A background command of thread {thread} ended: {text}")
        }
        Event::LogFull { .. } => summary::text(event, false),
        Event::Abandoned { node, reason } => format!("The user abandoned {node}: {reason}"),
        Event::Goal { text } => format!("Process goal: {text}"),
        Event::Notice { text } => text.clone(),
    }
}

fn opening(id: &str, events: &[Event]) -> String {
    let mut lines = vec![format!("[{id} · scheduler]")];
    lines.extend(events.iter().map(event_line));
    lines.join("\n")
}

pub(super) fn wake_text(wake: &Wake) -> String {
    let mut lines = vec![opening(&wake.id, &wake.events)];
    for part in &wake.parts {
        lines.push(match part {
            Part::Action(text) => format!("- {text}"),
            Part::Reply(reply) => {
                let mark = match reply.mark {
                    ReplyMark::Judgement => "[judgement]".to_string(),
                    ReplyMark::Intent => "[intent]".to_string(),
                    ReplyMark::Answer => "[internal]".to_string(),
                    ReplyMark::ToUser => {
                        let mut label = String::from("[to user");
                        for id in reply.answers.iter().chain(&reply.attachments) {
                            label.push(' ');
                            label.push_str(id);
                        }
                        if let Some(id) = &reply.reuse {
                            label.push_str(" use ");
                            label.push_str(id);
                        }
                        label.push(']');
                        label
                    }
                };
                if reply.text.is_empty() {
                    mark
                } else {
                    format!("{mark} {}", reply.text)
                }
            }
        });
    }
    lines.join("\n")
}

pub(super) fn node_text(view: &View, id: &str, judged: bool) -> String {
    if let Some(wake) = view.wakes.get(id) {
        return wake_text(wake);
    }
    let Some(node) = view.nodes.get(id) else {
        return format!("[{id}] There is no such node.");
    };
    Transcript::for_thread(view, &node.thread).node_text(node, judged)
}

/// Cross-process readers browse the entire log regardless of summaries.
pub(super) fn history_log(view: &View, thread: Option<&str>) -> String {
    let transcript = Transcript::new(view);
    view.log
        .iter()
        .filter_map(|id| {
            if let Some(wake) = view.wakes.get(id) {
                return thread.is_none().then(|| wake_text(wake));
            }
            let node = view.nodes.get(id)?;
            thread
                .is_none_or(|name| name == node.thread)
                .then(|| transcript.node_text(node, false))
        })
        .collect::<Vec<_>>()
        .join("\n\n")
}

pub(super) fn log_segment(view: &View, after: usize, except: Option<&str>) -> String {
    Transcript::new(view).log(view, after, except)
}

pub(super) fn plan_text(view: &View) -> String {
    if view.plan.is_empty() {
        return "Plan: none".into();
    }
    let author = view
        .wakes
        .values()
        .rev()
        .find(|wake| wake.plan.is_some())
        .map_or("", |wake| wake.id.as_str());
    let mut rows = vec![format!("Plan (as of {author}; [>] in progress, [x] done):")];
    for entry in &view.plan {
        let mark = match entry.status.as_str() {
            "in_progress" => "[>]",
            "done" | "completed" => "[x]",
            _ => "[ ]",
        };
        rows.push(format!("{mark} {}", entry.text));
    }
    rows.join("\n")
}

pub(super) fn summary_event(view: &View, window: usize) -> Option<Event> {
    summary::event(view, window)
}

#[cfg(test)]
pub(super) fn state_table(view: &View, reader: Option<&str>, now_ms: i64) -> String {
    state_table_at(view, reader, now_ms, window(view))
}

pub(super) fn state_table_at(
    view: &View,
    reader: Option<&str>,
    now_ms: i64,
    window: usize,
) -> String {
    let transcript = Transcript::new(view);
    let log_tokens = tokens(&transcript.log(view, 0, None));
    let mut table = table::render(view, &transcript, reader, now_ms, window, log_tokens, &[]);
    // A worker also receives the shared log. Rebuilding its context with
    // the same oversized state table would undo both levels of shortening.
    for recent in [16, 2] {
        if window == 0 || budget::estimate(table.as_bytes()) <= window / 3 {
            break;
        }
        let smaller = table::brief(
            view,
            &transcript,
            reader,
            now_ms,
            window,
            log_tokens,
            recent,
        );
        if smaller.len() < table.len() {
            table = smaller;
        }
    }
    table
}

fn question(
    view: &View,
    transcript: &Transcript<'_>,
    wake: &str,
    events: &[Event],
    in_log: bool,
) -> String {
    let count = events.len();
    let noun = if count == 1 { "event" } else { "events" };
    let mut texts = vec![format!(
        "Events for the scheduler (wake {wake}, {count} {noun}):"
    )];
    for event in events {
        let text = match event {
            Event::User { id, .. } if in_log => format!(
                "The user wrote ({id}): the message is at the end of the log above, under [{wake} · scheduler]."
            ),
            Event::User { id, text } => format!("The user wrote ({id}):\n{text}"),
            Event::Answer { node, .. } | Event::Failed { node, .. } => {
                let judge = if matches!(event, Event::Answer { .. }) {
                    " Judge it."
                } else {
                    ""
                };
                let qa = view.nodes.get(node).map_or_else(
                    || format!("[{node}] There is no such node."),
                    |n| transcript.node_text(n, false),
                );
                let mut result = format!("{}{judge}\n{qa}", event_line(event));
                if let Some(evidence) = transcript.facts(node).and_then(|f| f.evidence()) {
                    result.push('\n');
                    result.push_str(&evidence);
                }
                result
            }
            Event::CommandDone { thread, text } => {
                format!("A background command of thread {thread} ended:\n{text}")
            }
            Event::LogFull { .. } => summary::text(event, true),
            _ => event_line(event),
        };
        texts.push(text);
    }
    for said in &view.prior_replies {
        texts.push(format!(
            "An earlier attempt at this wake failed after it had already told the user: {said}"
        ));
    }
    // Keep current routing facts next to the events, even when resuming a
    // frozen role prefix. This tail is costed before fitting the state table.
    if !events.iter().any(|e| matches!(e, Event::LogFull { .. })) {
        let open = view
            .users
            .iter()
            .filter(|u| !u.inherited && u.answered_in.is_none())
            .map(|u| u.id.as_str())
            .chain(events.iter().filter_map(|e| match e {
                Event::User { id, .. } => Some(id.as_str()),
                _ => None,
            }))
            .take(9)
            .collect::<Vec<_>>();
        let mark = match open.len() {
            0 => "[to user]".to_owned(),
            1 if !view.has_prior_recipient() => format!("[to user {}]", open[0]),
            _ => "[to user uN]".to_owned(),
        };
        let mut delivery = format!(
            "For a user reply, {mark} starts your own answer (include only IDs answered). Use [internal] for coordination, including waits. Other threads can keep working while you reply. For a follow-up, name the original message even if it already received a progress update. State each finding once, with the requested detail and material limits."
        );
        if mark == "[to user uN]" {
            delivery.push_str(" Replace uN with the actual ID or IDs you answer. Other open messages can wait for their own results.");
        }
        let mut answered = events.iter().filter_map(|event| match event {
            Event::Answer { node, .. } => Some(node),
            _ => None,
        });
        if let Some(node) = answered.next() {
            let node = if answered.next().is_some() {
                "#N"
            } else {
                node.as_str()
            };
            let prefix = mark.trim_end_matches(']');
            delivery.push_str(&format!(
                " If one answer covers the request, {prefix} use {node}] alone delivers it unchanged. Text after that mark introduces it. {prefix} {node}] attaches it separately and may be collapsed."
            ));
        }
        texts.push(delivery);
    }
    texts.join("\n\n")
}

/// Keep the log separate from the volatile tail in model requests. A user-only
/// wake already knows the next node opening. When judging answers the opening
/// must wait, because those answers enter the log before the scheduler node.
#[cfg(test)]
pub(super) fn scheduler_messages(
    view: &View,
    events: &[Event],
    now_ms: i64,
    window: usize,
) -> (String, String) {
    let (log, state, _) = scheduler_request(view, events, now_ms, window);
    (log, state)
}

pub(super) fn scheduler_request(
    view: &View,
    events: &[Event],
    now_ms: i64,
    window: usize,
) -> (String, String, SchedulerBudget) {
    let wake = view.next_wake();
    let transcript = Transcript::new(view);
    let mut log = transcript.log(view, 0, None);
    let log_tokens = tokens(&log);
    let in_log = !events.is_empty() && events.iter().all(|e| matches!(e, Event::User { .. }));
    if in_log {
        if !log.is_empty() {
            log.push_str("\n\n");
        }
        log.push_str(&opening(&wake, events));
    }
    let mut busy = vec!["Nodes in progress:".to_string()];
    for thread in view.threads.values() {
        for id in &thread.nodes {
            if let Some(node) = view.nodes.get(id)
                && node.status == Status::Running
            {
                busy.push(transcript.node_text(node, true));
            }
        }
    }
    if busy.len() == 1 {
        busy[0].push_str(" none");
    }
    let busy = busy.join("\n\n");
    let plan = plan_text(view);
    let capacity = view.thread_slots.map_or_else(String::new, |slots| {
        format!(
            "Thread concurrency at wake start: {} of {} slots occupied, {} free, {} questions queued. The scheduler uses no slot.\n\n",
            slots.occupied,
            slots.limit,
            slots.limit.saturating_sub(slots.occupied),
            view.queue.len(),
        )
    });
    let question = question(view, &transcript, &wake, events, in_log);
    let fixed = scheduler_prompt().len() + log.len() + question.len();
    let state = |progress: &str, table: String| {
        let text = format!("{capacity}{progress}\n\n{plan}\n\n{table}");
        let used = byte_tokens(fixed + text.len());
        format!(
            "{text}\n\nYour context as this wake starts: {} ({}).\n\n",
            size(used, window),
            formatted(window)
        )
    };
    let mut tail = state(
        &busy,
        table::render(view, &transcript, None, now_ms, window, log_tokens, events),
    );
    let mut budget = SchedulerBudget::new(window, tail.len());
    for recent in [16, 2] {
        if recent == 16 && view.log.len() <= recent && view.threads.len() <= recent {
            continue;
        }
        let table = table::brief(view, &transcript, None, now_ms, window, log_tokens, recent);
        let progress = if recent == 2 && busy != "Nodes in progress: none" {
            "Nodes in progress: see running rows below. Mount the corresponding # IDs for full progress."
        } else {
            &busy
        };
        budget.offer(state(progress, table));
    }
    budget.fit_initial(
        &mut tail,
        log.len()
            .saturating_add(question.len())
            .saturating_add(scheduler_prompt().len()),
    );
    tail.push_str(&question);
    (log, tail, budget)
}

/// Plain text variant for hosts that do not need the message boundary.
#[cfg(test)]
pub(super) fn scheduler_input(view: &View, events: &[Event], now_ms: i64) -> String {
    let (log, tail) = scheduler_messages(view, events, now_ms, window(view));
    if log.is_empty() {
        tail
    } else {
        format!("{log}\n\n{tail}")
    }
}
