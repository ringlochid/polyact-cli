//! P's thread history is append-only. Rendering changes the projection, never the
//! recorded model/tool items that a later mount can still read at full detail.

use polyact_protocol::models::ResponseItem;
use serde::Deserialize;
use serde::Serialize;
use std::collections::HashMap;

mod mount;
mod native;
#[cfg(test)]
mod tests;

pub(crate) use mount::limit_mount;
use native::Calls;
pub(super) use native::PendingTools;
pub(super) use native::diagnostics;
pub(super) use native::reply_text;
pub(super) use native::search_output;
pub(super) use native::user_text;

const IDLE_MS: i64 = 6 * 60 * 60 * 1000;
const KEEP_RECENT: usize = 3;
const TIER_ONE: &str = "Your context was compacted to fit the window: your earlier nodes are shown shorter now. Mount one of them to see more of it.";
const TIER_TWO: &str = "Your context was compacted to fit the window. Earlier nodes now show their questions and answers. Larger tool results in this node may appear as placeholders. If a placeholder names a file, it holds the recorded text only. Media and text already truncated by the tool cannot be recovered from that file. Read only the parts you still need.";
const IDLE_NOTICE: &str = "Your earlier nodes are shown shorter after a period of inactivity. Mount one of them to see more of it.";
const WRAP_UP: &str = "Your context window is almost full. Stop working and write your answer now, so that a new thread can continue from it: the goal, constraints and preferences, progress (done, in progress, blocked), key decisions, next steps, and what must be kept. Copy exact file paths, function names and error texts. Say plainly that the work is unfinished.";

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SteerSource {
    User,
    Scheduler,
    Harness,
}

impl SteerSource {
    fn label(self) -> &'static str {
        match self {
            Self::User => "user",
            Self::Scheduler => "scheduler",
            Self::Harness => "harness",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(crate) enum ThreadItem {
    Log {
        text: String,
        up_to: usize,
    },
    LogStart {
        summary: String,
        text: String,
        up_to: usize,
    },
    Plan(String),
    Table(String),
    TableChange(String),
    Question {
        node: String,
        text: String,
    },
    /// References only. Full user images live once in the process journal.
    Images {
        node: String,
        refs: Vec<String>,
    },
    Steer {
        node: String,
        source: SteerSource,
        text: String,
    },
    Message {
        node: String,
        #[serde(with = "native::stored")]
        item: ResponseItem,
        output_file: Option<String>,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        diagnostics: Option<Box<polyact_protocol::models::ToolDiagnostics>>,
    },
    /// An attempt that failed before acceptance is retained for diagnostics only.
    Failure {
        node: String,
        error: String,
    },
    /// None means answered. A failed or stopped node supplies its display reason.
    End {
        node: String,
        level3: String,
        reason: Option<String>,
        at_ms: i64,
    },
    /// Only outputs recorded *before* this item are masked.
    Level2 {
        node: String,
    },
    Level3 {
        node: String,
        text: String,
    },
    Compaction {
        tier: u8,
        table: String,
    },
}

pub(super) fn reported_tokens(usage: &polyact_protocol::protocol::TokenUsage) -> Option<usize> {
    // An output-only or empty usage report cannot describe the input prefix.
    if usage.input_tokens <= 0 {
        return None;
    }
    let total = if usage.total_tokens > 0 {
        usage.total_tokens
    } else {
        usage
            .input_tokens
            .saturating_add(usage.output_tokens.max(0))
    };
    usize::try_from(total).ok()
}

pub(super) fn item_tokens(item: &ResponseItem) -> usize {
    usize::try_from(crate::context_manager::estimate_item_token_count(item)).unwrap_or_default()
}

impl ThreadItem {
    // Only additions to an existing projection. A new question or a shortening
    // rebuilds the projection instead. Never serialize large tool outputs here.
    pub(super) fn added_tokens(&self) -> usize {
        match self {
            Self::Message { item, .. } => item_tokens(item),
            Self::TableChange(text) => polyact_utils_string::approx_token_count(text),
            Self::Steer { source, text, .. } => item_tokens(&user_text(steer_text(*source, text))),
            _ => 0,
        }
    }

    fn node(&self) -> Option<&str> {
        match self {
            Self::Question { node, .. }
            | Self::Images { node, .. }
            | Self::Steer { node, .. }
            | Self::Message { node, .. }
            | Self::Failure { node, .. }
            | Self::End { node, .. }
            | Self::Level2 { node }
            | Self::Level3 { node, .. } => Some(node),
            _ => None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub(crate) struct ThreadContext {
    thread_id: String,
    items: Vec<ThreadItem>,
    // Derived from the journal's fork marker. Mounts always retain the prefix.
    #[serde(skip)]
    model_start: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Fit {
    pub(crate) tier: Option<u8>,
    pub(crate) after: usize,
    pub(crate) enough: bool,
}

#[derive(Default)]
struct Node<'a> {
    end: Option<(&'a str, i64)>,
    masked_before: usize,
    level3: Option<&'a str>,
    wrapping: bool,
}

impl Node<'_> {
    fn level(&self) -> u8 {
        if self.level3.is_some() {
            3
        } else if self.masked_before != 0 {
            2
        } else {
            1
        }
    }
}

#[derive(Default)]
struct View<'a> {
    order: Vec<&'a str>,
    nodes: HashMap<&'a str, Node<'a>>,
    log_start: Option<(usize, &'a str)>,
    compacted: Option<usize>,
}

impl<'a> View<'a> {
    fn of(items: &'a [ThreadItem]) -> Self {
        let mut view = Self::default();
        for (index, entry) in items.iter().enumerate() {
            match entry {
                ThreadItem::LogStart { text, .. } => view.log_start = Some((index, text)),
                ThreadItem::Compaction { .. } => view.compacted = Some(index),
                ThreadItem::Question { node, .. } => {
                    view.order.push(node);
                    view.nodes.entry(node).or_default();
                }
                ThreadItem::End {
                    node,
                    level3,
                    at_ms,
                    ..
                } => {
                    view.nodes.entry(node).or_default().end = Some((level3, *at_ms));
                }
                ThreadItem::Level2 { node } => {
                    view.nodes.entry(node).or_default().masked_before = index;
                }
                ThreadItem::Level3 { node, text } => {
                    view.nodes.entry(node).or_default().level3 = Some(text);
                }
                ThreadItem::Steer {
                    node,
                    source: SteerSource::Harness,
                    text,
                } if text == WRAP_UP => {
                    view.nodes.entry(node).or_default().wrapping = true;
                }
                _ => {}
            }
        }
        view
    }

    fn running(&self) -> Option<&'a str> {
        self.order
            .last()
            .copied()
            .filter(|id| self.nodes[id].end.is_none())
    }

    fn changes(&self, tier: u8) -> Vec<ThreadItem> {
        let old_count = self.order.len() - usize::from(self.running().is_some());
        let mut changes = Vec::new();
        for (i, &id) in self.order.iter().enumerate() {
            let state = &self.nodes[id];
            if let Some((text, _)) = state.end {
                if tier == 1 && i >= old_count.saturating_sub(KEEP_RECENT) {
                    if state.level() == 1 {
                        changes.push(ThreadItem::Level2 { node: id.into() });
                    }
                } else if state.level() < 3 {
                    changes.push(ThreadItem::Level3 {
                        node: id.into(),
                        text: text.into(),
                    });
                }
            } else if tier == 2 {
                // The running node has grown in full since any prior lowering.
                changes.push(ThreadItem::Level2 { node: id.into() });
            }
        }
        changes
    }
}

fn steer_text(source: SteerSource, text: &str) -> String {
    let marker = match source {
        SteerSource::Harness => "[harness]".to_string(),
        _ => format!("[steer from the {}]", source.label()),
    };
    format!("{marker}\n{text}")
}

impl ThreadContext {
    pub(crate) fn new(thread_id: String) -> Self {
        Self::from_items(thread_id, Vec::new())
    }

    pub(crate) fn from_items(thread_id: String, items: Vec<ThreadItem>) -> Self {
        Self {
            thread_id,
            items,
            model_start: 0,
        }
    }

    pub(super) fn reset_model(&mut self) {
        self.model_start = self.items.len();
    }

    pub(super) fn active_items(&self) -> &[ThreadItem] {
        &self.items[self.model_start..]
    }

    pub(crate) fn items(&self) -> &[ThreadItem] {
        &self.items
    }

    pub(super) fn items_mut(&mut self) -> &mut [ThreadItem] {
        &mut self.items
    }

    pub(crate) fn append(&mut self, item: ThreadItem) {
        self.items.push(item);
    }

    /// The system instructions and tool declarations are supplied by the caller.
    #[cfg(test)]
    pub(crate) fn render(&self) -> Vec<ResponseItem> {
        self.render_with_images(&Default::default())
    }

    pub(super) fn render_with_images(
        &self,
        images: &indexmap::IndexMap<String, polyact_protocol::models::ContentItem>,
    ) -> Vec<ResponseItem> {
        self.render_projection(images, 0, false)
    }

    pub(super) fn scheduler_projection(&self, before: usize) -> Vec<ResponseItem> {
        self.render_projection(&Default::default(), before, false)
    }

    /// While a tool runs, the model projection has no matched result yet.
    /// Its next request must fit the call (including arguments) and its output.
    pub(super) fn budget_projection(&self, before: usize) -> Vec<ResponseItem> {
        self.render_projection(&Default::default(), before, true)
    }

    /// Split only at a previously rendered log boundary. Keep the journal
    /// and the budget's replaceable suffix in their original logical form.
    pub(super) fn scheduler_input(
        &self,
        before: usize,
        prefix: usize,
    ) -> (Vec<ResponseItem>, usize) {
        let mut input = self.scheduler_projection(before);
        let Some(ThreadItem::Log { text, .. }) = self.items.first() else {
            return (input, 0);
        };
        if prefix == 0 || prefix >= text.len() || !text.is_char_boundary(prefix) {
            return (input, 1);
        }
        let (stable, tail) = text.split_at(prefix);
        input.splice(..1, [user_text(stable), user_text(tail)]);
        (input, 2)
    }

    pub(super) fn scheduler_question(&mut self) -> Option<&mut String> {
        self.items.iter_mut().find_map(|item| match item {
            ThreadItem::Question { text, .. } => Some(text),
            _ => None,
        })
    }

    fn render_projection(
        &self,
        images: &indexmap::IndexMap<String, polyact_protocol::models::ContentItem>,
        masked_before: usize,
        count_pending: bool,
    ) -> Vec<ResponseItem> {
        let items = self.active_items();
        let view = View::of(items);
        let calls = Calls::of(items);
        let mut result = Vec::new();
        let mut ahead: Vec<&str> = Vec::new();
        if let Some((_, text)) = view.log_start {
            result.push(user_text(text));
        }
        for (index, entry) in items.iter().enumerate() {
            let before_log = view.log_start.is_some_and(|(start, _)| index <= start);
            let before_table = before_log || view.compacted.is_some_and(|at| index <= at);
            let state = entry.node().and_then(|id| view.nodes.get(id));
            let brief = state.and_then(|node| node.level3);
            match entry {
                ThreadItem::Plan(text) | ThreadItem::Table(text) if !before_table => {
                    ahead.push(text);
                    continue;
                }
                ThreadItem::Question { text, .. } => {
                    // The log is a separate cacheable prefix. Everything specific to
                    // this question (plan, table, question) shares one user message.
                    ahead.push(brief.unwrap_or(text));
                    result.push(user_text(ahead.join("\n\n")));
                    ahead.clear();
                    continue;
                }
                _ if !ahead.is_empty() => {
                    result.push(user_text(ahead.join("\n\n")));
                    ahead.clear();
                }
                _ => {}
            }
            match entry {
                ThreadItem::Images { refs, .. } if brief.is_none() => {
                    if let Some(ResponseItem::Message { role, content, .. }) = result.last_mut()
                        && role == "user"
                    {
                        content.extend(refs.iter().filter_map(|id| images.get(id).cloned()));
                    }
                }
                ThreadItem::Log { text, .. } if !before_log => result.push(user_text(text)),
                ThreadItem::TableChange(text) if !before_table => {
                    // New siblings may start after the initial table was
                    // captured but before the first model request. Keep that
                    // delta as its own content part in the question, so there
                    // is one varying user message after the shared prefix.
                    // Never pack a later update across a call, reply or steer.
                    let initial = matches!(
                        items.first(),
                        Some(ThreadItem::Log { .. } | ThreadItem::LogStart { .. })
                    ) && result.len() == 2
                        && index > 0
                        && matches!(
                            items[index - 1],
                            ThreadItem::Question { .. } | ThreadItem::Images { .. }
                        );
                    if initial
                        && let Some(ResponseItem::Message { role, content, .. }) = result.last_mut()
                        && role == "user"
                    {
                        content.push(polyact_protocol::models::ContentItem::InputText {
                            text: format!("\n\n{text}"),
                        });
                    } else {
                        result.push(user_text(text));
                    }
                }
                ThreadItem::Compaction { table, .. }
                    if !before_log && view.compacted == Some(index) =>
                {
                    result.push(user_text(table));
                }
                ThreadItem::Steer { source, text, .. } if brief.is_none() => {
                    result.push(user_text(steer_text(*source, text)));
                }
                ThreadItem::Message {
                    node,
                    item,
                    output_file,
                    ..
                } if brief.is_none() => {
                    if count_pending
                        && state.is_none_or(|state| state.end.is_none())
                        && calls.pending(node, item)
                    {
                        result.push(item.clone());
                        continue;
                    }
                    let lowered =
                        index < masked_before || state.is_some_and(|s| index < s.masked_before);
                    if matches!(item, ResponseItem::Reasoning { .. })
                        && (lowered || state.is_some_and(|s| s.end.is_some()))
                    {
                        continue;
                    }
                    if let Some(message) =
                        calls.project(node, item, output_file.as_deref(), &self.thread_id, lowered)
                    {
                        result.push(message);
                    }
                }
                _ => {}
            }
        }
        if !ahead.is_empty() {
            result.push(user_text(ahead.join("\n\n")));
        }
        result
    }

    #[cfg(test)]
    pub(crate) fn estimated_tokens(&self) -> usize {
        self.estimate_with_images(&Default::default())
    }

    pub(super) fn estimate_with_images(
        &self,
        images: &indexmap::IndexMap<String, polyact_protocol::models::ContentItem>,
    ) -> usize {
        self.render_projection(images, 0, true)
            .iter()
            .map(item_tokens)
            .fold(0, usize::saturating_add)
    }

    /// Only the running node retains reasoning. Like native history, supplement
    /// usage excluding reasoning only up to the last user instruction boundary.
    pub(super) fn reported_size(
        &self,
        reported: usize,
        includes_reasoning: bool,
        masked_before: usize,
    ) -> usize {
        if includes_reasoning {
            return reported;
        }
        let mut earlier = false;
        let mut total = reported;
        for (i, entry) in self.items.iter().enumerate().rev() {
            if i < masked_before.max(self.model_start) {
                break;
            }
            match entry {
                ThreadItem::Question { .. }
                | ThreadItem::End { .. }
                | ThreadItem::Level2 { .. } => break,
                ThreadItem::Steer { .. } | ThreadItem::TableChange(_) => earlier = true,
                ThreadItem::Message {
                    item:
                        item @ ResponseItem::Reasoning {
                            encrypted_content: Some(_),
                            ..
                        },
                    ..
                } if earlier => {
                    total = total.saturating_add(item_tokens(item));
                }
                _ => {}
            }
        }
        total
    }

    /// Call before delivering the next question, never on a timer or mid-node.
    pub(crate) fn lower_if_idle(&mut self, now_ms: i64, table: &str) -> bool {
        let view = View::of(self.active_items());
        let Some((_, ended)) = view.order.last().and_then(|id| view.nodes[id].end) else {
            return false;
        };
        if now_ms.saturating_sub(ended) < IDLE_MS {
            return false;
        }
        let changes = view.changes(1);
        if changes.is_empty() {
            return false;
        }
        self.items.extend(changes);
        self.append(ThreadItem::Compaction {
            tier: 1,
            table: format!("{IDLE_NOTICE}\n\n{table}"),
        });
        true
    }

    /// Test each tier against the original history, committing only the selected
    /// projection. Scale the rendered size by the caller's last provider count.
    #[cfg(test)]
    pub(crate) fn fit_window(&mut self, used: usize, limit: usize, table: &str) -> Fit {
        self.fit_with_images(used, limit, table, &Default::default())
    }

    pub(super) fn fit_with_images(
        &mut self,
        used: usize,
        limit: usize,
        table: &str,
        images: &indexmap::IndexMap<String, polyact_protocol::models::ContentItem>,
    ) -> Fit {
        let unchanged = Fit {
            tier: None,
            after: used,
            enough: used < limit,
        };
        if used < limit {
            return unchanged;
        }
        let view = View::of(self.active_items());
        let running = view.running();
        if running.is_some_and(|node| view.nodes[node].wrapping) {
            return unchanged;
        }
        let before = self.estimate_with_images(images).max(1);
        let initial_len = self.items.len();
        let target = (limit as u128 * 4) / 5;
        for tier in [1, 2] {
            let view = View::of(self.active_items());
            let changes = view.changes(tier);
            let changed = !changes.is_empty();
            let mut after = used;
            if changed {
                self.items.extend(changes);
                let notice = if tier == 1 { TIER_ONE } else { TIER_TWO };
                self.append(ThreadItem::Compaction {
                    tier,
                    table: format!("{notice}\n\n{table}"),
                });
                after = scaled(used, before, self.estimate_with_images(images));
            }
            let enough = (after as u128) <= target;
            if !enough && tier == 1 {
                self.items.truncate(initial_len);
                continue;
            }
            if !enough && let Some(node) = View::of(self.active_items()).running() {
                self.append(ThreadItem::Steer {
                    node: node.into(),
                    source: SteerSource::Harness,
                    text: WRAP_UP.into(),
                });
                after = scaled(used, before, self.estimate_with_images(images));
            }
            return Fit {
                tier: changed.then_some(tier),
                after,
                enough,
            };
        }
        unreachable!("tier two always decides")
    }
}

fn scaled(used: usize, before: usize, after: usize) -> usize {
    let scaled = (used as u128 * after as u128).div_ceil(before as u128);
    usize::try_from(scaled).unwrap_or(usize::MAX)
}
