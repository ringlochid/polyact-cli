//! A complete revision of one PolyAct node. Compact views never use tool
//! output, questions or answers as fallback titles. Detailed views render
//! plain text, without interpreting untrusted command output as terminal links.

mod preview;
pub(crate) mod replies;

use super::FinalMessageSeparator;
use super::HistoryCell;
use super::HistoryRenderMode;
use super::sanitize_user_text;
use crate::line_truncation::truncate_line_with_ellipsis_if_overflow;
use crate::terminal_hyperlinks::HyperlinkLine;
use polyact_app_server_protocol::PolyActNode;
use polyact_app_server_protocol::PolyActNodeUpdatedNotification;
pub(crate) use preview::NodeTools;
use ratatui::style::Stylize;
use ratatui::text::Line;
use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;
use std::sync::Arc;

pub(crate) struct PolyActNodeCell(pub(crate) PolyActNodeUpdatedNotification);

// History events can be traced while collapsed. Avoid logging the payload.
impl fmt::Debug for PolyActNodeCell {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PolyActNodeCell")
            .field("id", &self.0.node.id)
            .field("status", &self.0.node.status)
            .finish_non_exhaustive()
    }
}

fn single_line(text: &str) -> String {
    sanitize_user_text(Cow::Borrowed(text))
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn worker_title(node: &PolyActNode) -> String {
    let title = single_line(&node.title);
    // Some scheduler titles already include the thread label. Remove only
    // an exact redundant label, never a leading word in the task itself.
    if let Some(thread) = &node.thread
        && let Some((owner, task)) = title.split_once(" · ")
        && owner == thread
    {
        return task.to_owned();
    }
    title
}

fn status_rank(status: &str) -> u8 {
    match status {
        "queued" => 0,
        "running" => 1,
        "uncommitted" => 2,
        "merged" | "cancelled" | "failed" | "stopped" => 3,
        "abandoned" => 4,
        _ => 0,
    }
}

pub(crate) fn same_node(
    old: &PolyActNodeUpdatedNotification,
    new: &PolyActNodeUpdatedNotification,
) -> bool {
    old.thread_id == new.thread_id && old.node.id == new.node.id
}

pub(crate) fn accepts_revision(
    old: &PolyActNodeUpdatedNotification,
    new: &PolyActNodeUpdatedNotification,
) -> bool {
    // Reconnect may replay a start after the outcome has already arrived.
    // Only committed scheduler wakes consume an ID. Its next attempt may
    // replace an interrupted one. Worker IDs are never reused.
    let retry = old.node.thread.is_none()
        && matches!(old.node.status.as_str(), "stopped" | "failed")
        && matches!(new.node.status.as_str(), "running" | "merged");
    old.node.thread == new.node.thread
        && old.node != new.node
        && (retry
            || old.node.status == new.node.status
            || status_rank(&old.node.status) < status_rank(&new.node.status))
}

/// Zero-height historical slot for an active node. It follows page joins
/// and stream consolidation without keeping a second copy of the payload.
#[derive(Debug)]
pub(crate) struct RunningSlot(pub(crate) String);

impl HistoryCell for RunningSlot {
    fn display_lines(&self, _width: u16) -> Vec<Line<'static>> {
        Vec::new()
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        Vec::new()
    }
}

pub(crate) fn is_running(cell: &Arc<dyn HistoryCell>) -> bool {
    cell.as_any()
        .downcast_ref::<PolyActNodeCell>()
        .is_some_and(|row| row.0.node.status == "running")
}

impl PolyActNodeCell {
    pub(crate) fn reference(&self) -> crate::task_mentions::ProcessMention {
        let node = &self.0.node;
        let owner = node.thread.as_deref().unwrap_or("Scheduler");
        crate::task_mentions::ProcessMention {
            target: node.id.clone(),
            description: format!(
                "{owner} · {} · {}",
                single_line(&node.status),
                worker_title(node).chars().take(120).collect::<String>()
            ),
        }
    }

    pub(crate) fn finished(&self) -> bool {
        status_rank(&self.0.node.status) >= 3
    }

    pub(crate) fn label(&self, expanded: bool) -> String {
        self.label_at(expanded, self.transcript_animation_tick())
    }

    fn elapsed_at(&self, now_ms: i64) -> Option<u64> {
        let node = &self.0.node;
        if node.status != "running" {
            return None;
        }
        let start = node.running_since_ms?;
        Some(now_ms.saturating_sub(start).max(0) as u64 / 1000)
    }

    fn label_at(&self, expanded: bool, elapsed: Option<u64>) -> String {
        let node = &self.0.node;
        let arrow = if expanded { "▾" } else { "▸" };
        let thread = single_line(node.thread.as_deref().unwrap_or("scheduler"));
        let id = single_line(&node.id);
        let mut status = if node.status == "running" {
            self.running_label()
        } else if node.status == "uncommitted" {
            "Awaiting review".to_owned()
        } else {
            single_line(&node.status)
        };
        if let Some(seconds) = elapsed {
            let duration = crate::status_indicator_widget::fmt_elapsed_compact(seconds);
            status = format!("{status} {duration}");
        } else if let Some(timing) = &node.timing
            && let Some(elapsed) = timing.completed_at_ms.checked_sub(timing.started_at_ms)
            && let Ok(elapsed) = u64::try_from(elapsed)
            && let Some(at) = chrono::DateTime::from_timestamp_millis(timing.completed_at_ms)
            && let Some(label) = FinalMessageSeparator::new(Some(elapsed / 1000), None)
                .with_completed_at(
                    at.with_timezone(&chrono::Local),
                    crate::clock_format::ClockFormat::system(),
                )
                .display_label()
        {
            status = if status == "merged" {
                label
            } else {
                format!("{status} · {label}")
            };
        }
        let title =
            if node.thread.is_none() && node.question.lines().next() == Some(node.title.as_str()) {
                String::new()
            } else {
                worker_title(node)
            };
        if title.is_empty() {
            format!("{arrow} {thread} {id} · {status}")
        } else {
            format!("{arrow} {thread} {id} · {status} · {title}")
        }
    }

    fn running_label(&self) -> String {
        self.0
            .node
            .current_activity
            .as_deref()
            .map(single_line)
            .filter(|text| !text.is_empty())
            .unwrap_or_else(|| "running".into())
    }

    /// Leave clipped text, elapsed time, disclosure hit targets and the title
    /// untouched. Even a tool with a long name only animates the verb.
    pub(crate) fn paint_activity(
        &self,
        label: &str,
        area: ratatui::layout::Rect,
        buf: &mut ratatui::buffer::Buffer,
    ) -> bool {
        use ratatui::style::Modifier;
        use unicode_width::UnicodeWidthStr;
        if self.0.node.status != "running" {
            return false;
        }
        let Some((owner, status)) = label.split_once(" · ") else {
            return false;
        };
        let Some(verb @ ("Thinking" | "Running" | "running")) = status.split_whitespace().next()
        else {
            return false;
        };
        let offset = owner.width() + " · ".width();
        if offset + verb.len() > usize::from(area.width) {
            return false;
        }
        let x = area.x + offset as u16;
        let spans = crate::motion::shimmer_text(verb, crate::motion::MotionMode::Animated);
        for (i, span) in spans.iter().enumerate() {
            let cell = &mut buf[(x + i as u16, area.y)];
            cell.modifier.remove(Modifier::DIM);
            cell.set_style(span.style);
        }
        true
    }

    pub(crate) fn body(&self) -> Vec<Line<'static>> {
        let node = &self.0.node;
        // The level-1 journal can include both boundary messages. Preserve
        // arbitrary tool output verbatim, trimming only exact bookends.
        let mut activity = node.detail.as_str();
        let question = format!("Question {}: {}", node.id, node.question);
        if let Some(rest) = activity.strip_prefix(&question)
            && (rest.is_empty() || rest.starts_with('\n'))
        {
            activity = rest.trim_start_matches('\n');
        }
        if let Some(answer) = &node.answer {
            let ending = format!(
                "Reply: {answer}\n{} ended with the last reply as its answer.",
                node.id
            );
            if let Some(rest) = activity.strip_suffix(&ending)
                && (rest.is_empty() || rest.ends_with('\n'))
            {
                activity = rest.trim_end_matches('\n');
            }
        }
        let mut lines = Vec::new();
        if let Some(usage) = &node.usage {
            let context = if usage.context_window > 0 {
                format!("{} / {} tokens", usage.context_tokens, usage.context_window)
            } else {
                format!("{} tokens", usage.context_tokens)
            };
            lines.push(Line::from(format!("    Context · {context}")).dim());
            lines.push(
                Line::from(format!(
                    "    Node · {} input ({} cached) · {} output",
                    usage.input_tokens, usage.cached_tokens, usage.output_tokens,
                ))
                .dim(),
            );
            lines.push(
                Line::from(format!(
                    "    Process at this update · {} total tokens ({} cached)",
                    usage.process_tokens, usage.process_cached_tokens,
                ))
                .dim(),
            );
        }
        for (caption, text) in [
            ("Workspace", node.workspace.as_deref().unwrap_or_default()),
            ("Question", node.question.as_str()),
            ("Activity", activity),
            (
                if node.thread.is_none() {
                    "Internal"
                } else {
                    "Answer"
                },
                node.answer.as_deref().unwrap_or_default(),
            ),
            ("Reason", node.reason.as_deref().unwrap_or_default()),
        ] {
            if text.trim().is_empty() {
                continue;
            }
            lines.push(Line::from(format!("    {caption}")).bold());
            lines.extend(
                sanitize_user_text(Cow::Borrowed(text))
                    .lines()
                    .map(|line| Line::from(format!("      {line}"))),
            );
        }
        lines
    }
}

impl HistoryCell for PolyActNodeCell {
    fn display_lines(&self, width: u16) -> Vec<Line<'static>> {
        vec![truncate_line_with_ellipsis_if_overflow(
            Line::from(self.label(false)).dim(),
            usize::from(width),
        )]
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        vec![Line::from(self.label(false))]
    }

    fn scrollback_lines(&self, width: u16, mode: HistoryRenderMode) -> Vec<HyperlinkLine> {
        // Native scrollback cannot update rows already printed. Commit only
        // the final header there. The transcript can show live revisions.
        if self.finished() {
            self.display_hyperlink_lines_for_mode(width, mode)
        } else {
            Vec::new()
        }
    }

    fn transcript_lines(&self, _width: u16) -> Vec<Line<'static>> {
        let mut lines = vec![Line::from(self.label(true)).bold()];
        lines.extend(self.body());
        lines
    }

    fn transcript_animation_tick(&self) -> Option<u64> {
        self.0.node.running_since_ms?;
        self.elapsed_at(chrono::Utc::now().timestamp_millis())
    }

    fn activity_ids(&self) -> Vec<String> {
        vec![format!("polyact:{}:{}", self.0.thread_id, self.0.node.id)]
    }
}

/// Shared read model for the thread picker, mentions and node actions. The
/// caller supplies one view's transcript, so replay, clear and switching
/// conversations require no secondary mutable cache.
#[cfg(test)]
pub(crate) fn process_nodes<'a>(
    cells: &'a [Arc<dyn HistoryCell>],
    thread_id: &'a str,
) -> impl DoubleEndedIterator<Item = &'a PolyActNode> + 'a {
    cells.iter().filter_map(move |cell| {
        let node = cell.as_any().downcast_ref::<PolyActNodeCell>()?;
        (node.0.thread_id == thread_id).then_some(&node.0.node)
    })
}

/// Compact entries for mentions and the picker. Never clone tool transcripts
/// into the composer. Prefer the active node over a queued follow-up.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Worker {
    pub(crate) name: String,
    pub(crate) title: String,
    pub(crate) id: String,
    pub(crate) status: String,
    pub(crate) count: usize,
}

#[cfg(test)]
pub(crate) fn workers(cells: &[Arc<dyn HistoryCell>], owner: &str) -> Vec<Worker> {
    worker_list(process_nodes(cells, owner))
}

pub(crate) fn worker_list<'a>(nodes: impl Iterator<Item = &'a PolyActNode>) -> Vec<Worker> {
    let mut workers = BTreeMap::<&str, (&PolyActNode, usize)>::new();
    for node in nodes {
        let Some(name) = node.thread.as_deref() else {
            continue;
        };
        if name.is_empty() || !name.bytes().all(|c| c.is_ascii_uppercase()) {
            continue;
        }
        let (selected, count) = workers.entry(name).or_insert((node, 0));
        *count += 1;
        if selected.status != "running" {
            *selected = node;
        }
    }
    workers
        .into_iter()
        .map(|(name, (node, count))| Worker {
            name: name.to_owned(),
            title: worker_title(node).chars().take(120).collect(),
            id: single_line(&node.id),
            status: single_line(&node.status),
            count,
        })
        .collect()
}

#[cfg(test)]
pub(crate) mod tests;
