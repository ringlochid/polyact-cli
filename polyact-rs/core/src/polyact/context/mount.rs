//! A mount always reads the original journal, even after the owner has lowered
//! its own view. Keep a cursor per (reader, node, level), only for full reads.

use super::SteerSource;
use super::ThreadContext;
use super::ThreadItem;
use super::native::Calls;
use super::native::call;
use super::native::reply_text;

/// Apply once to the concatenation of all requested nodes, including headers.
/// Advance *all* proposed cursors only if the returned flag is true.
pub(crate) fn limit_mount(text: String, window_tokens: usize, room: usize) -> (String, bool) {
    let max = (window_tokens.saturating_mul(8) / 5).min(room.saturating_mul(4));
    // Use the native UTF-8 byte budget. The explanation is itself model input.
    ThreadContext::fit_tool_text(text, max, ThreadContext::MOUNT_CUT, |_| true)
}

impl ThreadContext {
    pub(in crate::polyact) const MOUNT_CUT: &str = "\n[cut here: a mount must fit both 40% of the window and the remaining context. No cursor advanced. Mount fewer nodes or a lower level.]";

    /// The scheduler budgets the serialized tool reply, including the cut
    /// notice. Work on character boundaries without estimating escaped JSON
    /// by the size of the source text. A partial read never advances cursors.
    pub(in crate::polyact) fn fit_tool_text(
        mut text: String,
        max_bytes: usize,
        notice: &str,
        fits: impl Fn(&str) -> bool,
    ) -> (String, bool) {
        if text.len() <= max_bytes && fits(&text) {
            return (text, true);
        }
        let Some(notice) = [notice, "\n[cut here]", "[cut]", "…"]
            .into_iter()
            .find(|note| note.len() <= max_bytes && fits(note))
        else {
            return (String::new(), false);
        };
        let mut high = text.floor_char_boundary((max_bytes - notice.len()).min(text.len()));
        // The scheduler also checks the escaped reply against its request budget.
        let mut low = if fits(&format!("{}{notice}", &text[..high])) {
            high
        } else {
            0
        };
        while low < high {
            let mid = low + (high - low).div_ceil(2);
            let prefix = &text[..text.floor_char_boundary(mid)];
            if fits(&format!("{prefix}{notice}")) {
                low = mid;
            } else {
                high = mid - 1;
            }
        }
        text.truncate(text.floor_char_boundary(low));
        text.push_str(notice);
        (text, false)
    }

    /// Returns the body and proposed cursor. Level 3 is a full snapshot and has
    /// no cursor. The process supplies the header and the no-new-items label.
    pub(crate) fn node_process(
        &self,
        node: &str,
        level: u8,
        after: Option<usize>,
    ) -> (String, Option<usize>) {
        self.render_process(node, level, after, false, |_, _, _| {})
    }

    /// Index the complete display text at the point where the boundaries
    /// are known. Tool output can itself contain any of the journal labels.
    pub(in crate::polyact) fn render_process(
        &self,
        node: &str,
        level: u8,
        after: Option<usize>,
        finished: bool,
        mut record: impl FnMut(usize, usize, &str),
    ) -> (String, Option<usize>) {
        let end = self.items.iter().find_map(|item| match item {
            ThreadItem::End {
                node: id, level3, ..
            } if id == node => Some(level3),
            _ => None,
        });
        if level == 3 {
            return (
                end.cloned().unwrap_or_else(|| self.running_node(node)),
                None,
            );
        }
        // Scheduler traces have no worker End record. Their owning snapshot
        // supplies completion, including when replaying an older journal.
        let running = !finished && end.is_none();
        let calls = Calls::of(&self.items);
        let mut cursor = after;
        let mut lines = Vec::new();
        let mut offset = 0;
        for (index, entry) in self.items.iter().enumerate() {
            if entry.node() != Some(node) || after.is_some_and(|last| index <= last) {
                continue;
            }
            cursor = Some(index);
            let before = lines.len();
            match entry {
                ThreadItem::Question { text, .. } => lines.push(format!("Question {node}: {text}")),
                ThreadItem::Steer { source, text, .. } => {
                    lines.push(format!("Steer from the {}: {text}", source.label()));
                }
                ThreadItem::Message {
                    item, output_file, ..
                } => {
                    if let Some(text) = reply_text(item) {
                        lines.push(format!("Reply: {text}"));
                    } else if let Some(tool) = call(item) {
                        let pending = if running && calls.pending(node, item) {
                            " (running)"
                        } else {
                            ""
                        };
                        lines.push(format!("Call {} {}{pending}", tool.name, tool.arguments));
                    } else if let Some(text) = calls.output_line(
                        node,
                        item,
                        output_file.as_deref(),
                        &self.thread_id,
                        level,
                    ) {
                        lines.push(text);
                    }
                }
                ThreadItem::End {
                    reason: Some(reason),
                    ..
                } => {
                    lines.push(format!("{node} ended without an answer: {reason}."));
                }
                ThreadItem::End { reason: None, .. } => {
                    lines.push(format!("{node} ended with the last reply as its answer."));
                }
                _ => {}
            }
            for line in &lines[before..] {
                record(index, offset, line);
                offset += line.len() + 1;
            }
        }
        if running && !lines.is_empty() {
            lines.push(format!("{node} is still running."));
        }
        (lines.join("\n"), cursor)
    }

    // Running nodes do not have a frozen question-and-answer text yet.
    fn running_node(&self, node: &str) -> String {
        let mut lines = Vec::new();
        let mut last_reply = false;
        let mut latest_call = None;
        for entry in self.items.iter().filter(|entry| entry.node() == Some(node)) {
            match entry {
                ThreadItem::Question { text, .. } => {
                    lines.push(format!("[{node} · thread {} · running]", self.thread_id));
                    lines.push(format!("Question {node}: {text}"));
                }
                ThreadItem::Steer { source, text, .. } if *source != SteerSource::Harness => {
                    if !last_reply {
                        lines.push("(no reply before this steer)".into());
                    }
                    lines.push(format!("Steer from the {}: {text}", source.label()));
                    last_reply = false;
                }
                ThreadItem::Message { item, .. } => {
                    if let Some(text) = reply_text(item) {
                        lines.push(format!("Reply: {text}"));
                        last_reply = true;
                    } else if let Some(tool) = call(item) {
                        let description = match item {
                            polyact_protocol::models::ResponseItem::CustomToolCall { .. } => None,
                            _ => tool.description(),
                        };
                        latest_call = Some(match description {
                            Some(description) => {
                                format!("Latest call: {}: {description}", tool.name)
                            }
                            None => format!("Latest call: {}", tool.name),
                        });
                    }
                }
                _ => {}
            }
        }
        lines.extend(latest_call);
        lines.join("\n")
    }
}
