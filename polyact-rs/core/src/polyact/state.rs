//! Committed state, in insertion order. Only journal transactions update this
//! projection. A scheduler can prepare several effects without exposing them.
use super::context::ThreadContext;
use super::context::ThreadItem;
use super::prompt::Reply;
use super::prompt::ReplyMark;
use indexmap::IndexMap;
use serde::Deserialize;
use serde::Serialize;
use std::collections::VecDeque;
use uuid::Uuid;

#[derive(Debug, Clone, Default, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Settings {
    pub model: String,
    pub effort: Option<String>,
    pub window: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Quote {
    pub id: Option<String>,
    pub node: String,
    pub thread: Option<String>,
    pub text: String,
    pub cut: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
#[serde(tag = "type", rename_all = "snake_case")]
pub(super) enum Event {
    User {
        id: String,
        text: String,
    },
    Answer {
        node: String,
        thread: String,
    },
    Failed {
        node: String,
        thread: String,
        error: String,
    },
    CommandDone {
        thread: String,
        text: String,
    },
    LogFull {
        tokens: usize,
        window: usize,
        nodes: Vec<String>,
        earlier: Option<String>,
        said: Vec<Quote>,
    },
    Abandoned {
        node: String,
        reason: String,
    },
    Goal {
        text: String,
    },
    Notice {
        text: String,
    },
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) enum Part {
    Reply(Reply),
    Action(String),
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct PlanItem {
    pub text: String,
    pub status: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct SendEntry {
    #[serde(default)]
    pub images: Vec<String>,
    pub node: String,
    pub thread: String,
    pub title: String,
    pub text: String,
    pub steer: bool,
    pub opens: Option<String>,
}

#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub(super) struct Wake {
    /// Old journals record only the start. Never infer an end from the next wake.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub completed_at_ms: Option<i64>,
    pub id: String,
    pub events: Vec<Event>,
    pub parts: Vec<Part>,
    pub sends: Vec<SendEntry>,
    pub marks: Vec<(String, String)>,
    pub plan: Option<Vec<PlanItem>>,
    pub settings: Settings,
    pub at_ms: i64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Status {
    Queued,
    Running,
    Uncommitted,
    // Work captured before judgement is readable, but never runnable.
    Inherited,
    Merged,
    Abandoned,
    Cancelled,
}

#[derive(Debug, Clone)]
pub(super) struct Node {
    pub images: Vec<String>,
    pub id: String,
    pub thread: String,
    pub title: String,
    pub question: String,
    pub status: Status,
    pub settings: Settings,
    pub answer: Option<String>,
    pub failure: Option<String>,
    pub abandoned: Option<(String, String)>,
    pub abandoned_at_merge: bool,
    pub at_ms: i64,
}

#[derive(Debug, Clone)]
pub(super) struct Thread {
    pub id: String,
    pub workspace: String,
    pub nodes: Vec<String>,
    pub inherited_nodes: usize,
    pub closed_by: Option<String>,
    pub context: ThreadContext,
    pub log_up_to: usize,
    pub last_active_ms: i64,
    pub pending_tools: super::context::PendingTools,
    // Context only. A Usage record replaces the estimate through that item,
    // later observations increment it. Cumulative spending lives in Tokens.
    pub used: usize,
    pub limit: usize,
}

impl Thread {
    fn append_delta(&mut self, item: ThreadItem) {
        self.used = self.used.saturating_add(item.added_tokens());
        self.context.append(item);
    }
}

#[derive(Debug, Clone)]
pub(super) struct UserMessage {
    pub id: String,
    pub text: String,
    pub node: String,
    pub answered_in: Option<String>,
    pub inherited: bool,
}

/// A scheduler reply can be shown before its wake is committed. Keep the
/// exact native display text even if later decisions change referenced nodes.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct PendingReply {
    pub id: Uuid,
    pub original: String,
    pub expanded: String,
    /// Missing on legacy records that only saved display text.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub recipients: Option<Vec<String>>,
}

/// A process terminal handle is unique while the process is live. Including
/// the source node keeps it distinct after restart, even on a reused thread.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct CommandNotice {
    pub source: String,
    pub handle: i32,
    pub thread: String,
    pub text: String,
}

#[derive(Debug, Default)]
pub(super) struct View {
    pub scheduler_settings: Option<Settings>,
    pub worker_settings: Option<Settings>,
    pub images: IndexMap<String, polyact_protocol::models::ContentItem>,
    pub scheduler_contexts: IndexMap<String, ThreadContext>,
    // Transport hint derived from traces, including when replaying an old journal.
    pub scheduler_log_anchor: Option<String>,
    pub prefixes: IndexMap<String, (String, serde_json::Value)>,
    pub goal: Option<Goal>,
    // Rebuilt from the journal. User edits can be identical, even down to
    // the second, after clearing and recreating a goal during a model call.
    pub goal_revision: u64,
    pub total_tokens: u64,
    pub cached_tokens: u64,
    pub responses: std::collections::HashSet<String>,
    pub usage: IndexMap<String, polyact_protocol::protocol::PolyActNodeUsage>,
    pub threads: IndexMap<String, Thread>,
    pub nodes: IndexMap<String, Node>,
    pub wakes: IndexMap<String, Wake>,
    pub users: Vec<UserMessage>,
    pub plan: Vec<PlanItem>,
    pub log: Vec<String>,
    pub summary: Option<usize>,
    pub pending: VecDeque<Event>,
    pub queue: VecDeque<String>,
    pub steers: VecDeque<SendEntry>,
    pub command_notices: IndexMap<String, Vec<CommandNotice>>,
    pub command_exits: std::collections::HashSet<(String, i32)>,
    pub prior_replies: Vec<String>,
    pub prior_deliveries: Vec<(Option<Vec<String>>, String)>,
    pub outbox: VecDeque<PendingReply>,
    pub display_order: IndexMap<String, (String, usize)>,
    pub display_messages: usize,
    pub next_user: usize,
    pub reserved_nodes: usize,
    pub reserved_threads: usize,
    pub reserved_workspaces: usize,
    pub scheduler_calls_failed: usize,
    pub workspace_notes: Vec<String>,
    pub workspace_revision: u64,
    pub background: Vec<String>,
    // Live driver snapshot. Never persist a stale ceiling across resume.
    pub thread_slots: Option<ThreadSlots>,
}

#[derive(Debug, Clone, Copy)]
pub(super) struct ThreadSlots {
    pub occupied: usize,
    pub limit: usize,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Goal {
    #[serde(default)]
    pub created_at: i64,
    #[serde(default)]
    pub updated_at: i64,
    pub objective: String,
    pub status: String,
    pub token_budget: Option<u64>,
    pub started_at_tokens: u64,
}

impl Goal {
    pub(super) fn enforce_budget(&mut self, total_tokens: u64) -> bool {
        if self.status == "active"
            && self
                .token_budget
                .is_some_and(|budget| total_tokens.saturating_sub(self.started_at_tokens) >= budget)
        {
            self.status = "budget_limited".into();
            return true;
        }
        false
    }
}

/// One transaction is one line. In particular we never separate delivery from
/// committing its wake or the answer from the event that reports the answer.
#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(tag = "op", rename_all = "snake_case")]
pub(super) enum Change {
    /// Ends the inherited prefix. Replaying this row always discards live state.
    Fork {
        source: String,
        through: String,
        at_ms: i64,
        turns: Vec<(usize, String)>,
    },
    Model {
        scheduler: bool,
        settings: Settings,
    },
    UserImages {
        text: String,
        images: Vec<polyact_protocol::models::ContentItem>,
    },
    Display {
        turn: String,
        nodes: Vec<String>,
        after: usize,
    },
    Trace {
        node: String,
        context: ThreadContext,
    },
    Prefix {
        key: String,
        text: String,
        tools: serde_json::Value,
    },
    Goal {
        goal: Option<Goal>,
    },
    Tokens {
        #[serde(default)]
        node: String,
        #[serde(default)]
        window: usize,
        #[serde(default)]
        response: String,
        #[serde(default)]
        reader: String,
        input: u64,
        cached: u64,
        output: u64,
    },
    Input {
        event: Event,
    },
    Reserve {
        question: bool,
        thread: bool,
        workspace: bool,
    },
    // Old journals contain only the scheduler text and no native message ID.
    // Retain their original interpretation without replaying possible duplicates.
    Said {
        text: String,
    },
    QueueReplies {
        replies: Vec<PendingReply>,
    },
    DeliveredReplies {
        ids: Vec<Uuid>,
    },
    Retry {
        interrupted: bool,
    },
    Commit {
        wake: Wake,
    },
    CommitWithGoal {
        wake: Wake,
        goal: Goal,
    },
    Start {
        node: String,
        settings: Settings,
        at_ms: i64,
        prefix: Vec<ThreadItem>,
    },
    Items {
        // Only observed model/tool items carry time. Older journals and
        // context management records must not gain activity on replay.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        at_ms: Option<i64>,
        thread: String,
        items: Vec<ThreadItem>,
    },
    Usage {
        thread: String,
        used: usize,
        limit: usize,
    },
    Deliver {
        entry: SendEntry,
    },
    CommandExited {
        notice: CommandNotice,
    },
    DeliverCommands {
        node: String,
    },
    Finish {
        node: String,
        answer: Option<String>,
        failure: Option<String>,
        level3: String,
        at_ms: i64,
    },
    Cancel {
        node: String,
    },
    Abandon {
        node: String,
        reason: String,
    },
}

impl View {
    /// A different first log message on every wake defeats prefix reuse.
    /// Give each snapshot at least one reuse opportunity, then refresh when
    /// the growing tail matches the prefix or reaches the old large-log limit.
    pub fn reusable_log_bytes(&self, log: &str) -> Option<usize> {
        let id = self.scheduler_log_anchor.as_ref()?;
        let ThreadItem::Log { text, .. } = self.scheduler_contexts.get(id)?.items().first()? else {
            return None;
        };
        // Compare the actual rendered history. A summary or edit can invalidate
        // the boundary even when the byte length and node count are unchanged.
        let tail = log.strip_prefix(text.as_str())?;
        let first_reuse = self.wakes.last()?.0 == id;
        (first_reuse || tail.len() < text.len().min(64 * 1024)).then_some(text.len())
    }

    /// Check live targets just before committing. Older journal records
    /// still replay as written. A steer is bound to one running node.
    pub fn stale_dispatch(&self, wake: &Wake) -> bool {
        wake.sends.iter().any(|send| {
            if send.steer {
                return self
                    .nodes
                    .get(&send.node)
                    .is_none_or(|n| n.thread != send.thread || n.status != Status::Running);
            }
            send.opens.is_none()
                && self
                    .threads
                    .get(&send.thread)
                    .is_some_and(|thread| thread.closed_by.is_some())
        })
    }

    fn goal_changed(&mut self) {
        self.goal_revision += 1;
        // This event quotes the old objective and remaining budget verbatim.
        // Keep other arrivals in order, including a user message that arrived
        // while the original continuation was being sampled.
        self.pending
            .retain(|event| !matches!(event, Event::Goal { .. }));
    }

    /// A message already credited with a progress update can still be the
    /// recipient of a later result, even when only one other ID is open.
    pub fn has_prior_recipient(&self) -> bool {
        self.users
            .iter()
            .any(|u| !u.inherited && u.answered_in.is_some())
            || !self.prior_replies.is_empty()
    }

    pub fn next_wake(&self) -> String {
        format!("S{}", self.wakes.len() + 1)
    }
    pub fn next_question(&self) -> String {
        format!("#{}", self.reserved_nodes + 1)
    }
    pub fn next_thread(&self) -> String {
        let mut n = self.reserved_threads + 1;
        let mut name = String::new();
        while n != 0 {
            n -= 1;
            name.insert(0, char::from(b'A' + (n % 26) as u8));
            n /= 26;
        }
        name
    }
    pub fn active(&self, thread: &str) -> Option<&Node> {
        let mut nodes = self
            .threads
            .get(thread)?
            .nodes
            .iter()
            .rev()
            .filter_map(|id| self.nodes.get(id));
        nodes
            .clone()
            .find(|n| n.status == Status::Running)
            .or_else(|| nodes.find(|n| n.status == Status::Queued))
    }
    pub fn wakeable(&self) -> Vec<Event> {
        if let Some(event) = self
            .pending
            .iter()
            .find(|e| matches!(e, Event::LogFull { .. }))
        {
            return vec![event.clone()];
        }
        self.pending.iter().cloned().collect()
    }
    pub fn busy(&self) -> bool {
        self.nodes.values().any(|n| {
            matches!(
                n.status,
                Status::Running | Status::Queued | Status::Uncommitted
            )
        })
    }
    pub fn user_event(&self, text: String) -> Event {
        Event::User {
            id: format!("u{}", self.next_user + 1),
            text,
        }
    }
    pub fn abandoned_change(&self, node: &str, reason: &str) -> Result<Change, String> {
        let reason = reason.trim();
        if reason.is_empty() {
            return Err("A reason is required to abandon a node.".into());
        }
        let node = format!("#{}", node.trim().trim_start_matches('#'));
        if !self
            .nodes
            .get(&node)
            .is_some_and(|n| matches!(n.status, Status::Uncommitted | Status::Merged))
        {
            return Err("Only a completed, non-abandoned node can be abandoned.".into());
        }
        Ok(Change::Abandon {
            node,
            reason: reason.into(),
        })
    }
    fn abandon(&mut self, id: &str, by: &str, reason: &str, at_merge: bool) {
        let n = &mut self.nodes[id];
        n.status = Status::Abandoned;
        n.abandoned = Some((by.to_owned(), reason.to_owned()));
        n.abandoned_at_merge = at_merge;
        self.threads[&n.thread]
            .closed_by
            .get_or_insert_with(|| id.to_string());
    }
    fn commit(&mut self, wake: Wake) {
        let id = &wake.id;
        self.prior_replies.clear();
        self.prior_deliveries.clear();
        self.scheduler_calls_failed = 0;
        let mut marks: IndexMap<_, _> = wake.marks.iter().cloned().collect();
        for event in &wake.events {
            match event {
                Event::Answer { node, .. } | Event::Failed { node, .. } => {
                    let reason = marks.shift_remove(node);
                    if self.nodes[node].status != Status::Abandoned {
                        if let Some(why) = reason {
                            self.abandon(node, id, &why, true);
                        } else {
                            self.nodes[node].status = Status::Merged;
                        }
                    }
                    self.log.push(node.clone());
                }
                Event::User { id: uid, text } => self.users.push(UserMessage {
                    id: uid.clone(),
                    text: text.clone(),
                    node: id.clone(),
                    answered_in: None,
                    inherited: false,
                }),
                _ => {}
            }
        }
        for (node, reason) in marks {
            match self.nodes[&node].status {
                Status::Queued => {
                    self.queue.retain(|queued| queued != &node);
                    self.nodes[&node].status = Status::Cancelled;
                    self.nodes[&node].abandoned = Some((id.clone(), reason));
                }
                Status::Abandoned | Status::Cancelled => {}
                _ => self.abandon(&node, id, &reason, false),
            }
        }
        if wake
            .events
            .iter()
            .any(|e| matches!(e, Event::LogFull { .. }))
        {
            self.summary = Some(self.log.len());
        }
        self.log.push(id.clone());
        for send in &wake.sends {
            if send.steer {
                // A thread may finish while the scheduler is thinking.
                if self
                    .nodes
                    .get(&send.node)
                    .is_some_and(|n| n.status == Status::Running)
                {
                    self.steers.push_back(send.clone());
                }
                continue;
            }
            if let Some(workspace) = &send.opens {
                self.threads.insert(
                    send.thread.clone(),
                    Thread {
                        id: send.thread.clone(),
                        workspace: workspace.clone(),
                        closed_by: None,
                        nodes: vec![],
                        inherited_nodes: 0,
                        context: ThreadContext::new(send.thread.clone()),
                        log_up_to: 0,
                        pending_tools: Default::default(),
                        last_active_ms: wake.at_ms,
                        used: 0,
                        limit: 0,
                    },
                );
            }
            self.threads[&send.thread].nodes.push(send.node.clone());
            self.nodes.insert(
                send.node.clone(),
                Node {
                    id: send.node.clone(),
                    thread: send.thread.clone(),
                    images: send.images.clone(),
                    title: send.title.clone(),
                    question: send.text.clone(),
                    status: Status::Queued,
                    settings: Settings::default(),
                    answer: None,
                    failure: None,
                    abandoned: None,
                    abandoned_at_merge: false,
                    at_ms: wake.at_ms,
                },
            );
            self.queue.push_back(send.node.clone());
        }
        if let Some(plan) = &wake.plan {
            self.plan.clone_from(plan);
        }
        let replies = wake.parts.iter().filter_map(|p| {
            if let Part::Reply(reply) = p {
                Some(reply)
            } else {
                None
            }
        });
        let named: Vec<_> = replies.clone().flat_map(|r| &r.answers).collect();
        let implicit = named.is_empty()
            && !wake.sends.iter().any(|s| !s.steer)
            && replies.last().is_some_and(|r| r.mark == ReplyMark::ToUser);
        let busy = self.busy();
        for user in &mut self.users {
            if !user.inherited
                && user.answered_in.is_none()
                && (named.contains(&&user.id) || (implicit && (!busy || user.node == *id)))
            {
                user.answered_in = Some(id.clone());
            }
        }
        for event in &wake.events {
            if let Some(i) = self.pending.iter().position(|p| p == event) {
                self.pending.remove(i);
            }
        }
        // Traces precede commits. A failed attempt must not advance the anchor.
        match self
            .scheduler_contexts
            .get(id)
            .and_then(|ctx| ctx.items().first())
        {
            Some(ThreadItem::Log { text, .. }) if !text.is_empty() => {
                if self.reusable_log_bytes(text).is_none() {
                    self.scheduler_log_anchor = Some(id.clone());
                }
            }
            _ => self.scheduler_log_anchor = None,
        }
        self.wakes.insert(id.clone(), wake);
    }

    pub fn apply(&mut self, change: Change) {
        // A scan in flight before a worker changed state cannot establish
        // its current merge status, even if the workspace name is unchanged.
        let changed = match &change {
            Change::Commit { wake } | Change::CommitWithGoal { wake, .. } => {
                !wake.sends.is_empty() || !wake.marks.is_empty()
            }
            Change::Start { .. }
            | Change::Finish { .. }
            | Change::Cancel { .. }
            | Change::Abandon { .. } => true,
            _ => false,
        };
        if changed {
            self.workspace_revision += 1;
            if !self.workspace_notes.is_empty() {
                self.workspace_notes =
                    vec!["Workspace status pending. Merge state has not been verified.".to_owned()];
            }
        }
        match change {
            Change::Fork { turns, at_ms, .. } => self.reset_for_fork(&turns, at_ms),
            Change::Model {
                scheduler,
                settings,
            } => {
                if scheduler {
                    self.scheduler_settings = Some(settings);
                } else {
                    self.worker_settings = Some(settings);
                }
            }
            Change::UserImages { mut text, images } => {
                let user = self.next_user + 1;
                for (i, image) in images.into_iter().enumerate() {
                    let key = format!("u{user}-image-{}", i + 1);
                    if !text.is_empty() {
                        text.push('\n');
                    }
                    text.push_str(&format!(
                        "[User image: {key}. Pass this reference in send.images.]"
                    ));
                    self.images.insert(key, image);
                }
                self.apply(Change::Input {
                    event: self.user_event(text),
                });
            }
            Change::Display { turn, nodes, after } => {
                for id in nodes {
                    self.display_order
                        .entry(id)
                        .or_insert_with(|| (turn.clone(), after));
                }
            }
            Change::Trace { node, context } => {
                self.scheduler_contexts.insert(node, context);
            }
            Change::Prefix { key, text, tools } => {
                self.prefixes.insert(key, (text, tools));
            }
            Change::Goal { goal } => {
                self.goal = goal;
                self.goal_changed();
            }
            Change::Tokens {
                node,
                window,
                response,
                input,
                cached,
                output,
                ..
            } => {
                if !response.is_empty() && !self.responses.insert(response) {
                    return;
                }
                self.cached_tokens = self.cached_tokens.saturating_add(cached);
                self.total_tokens = self
                    .total_tokens
                    .saturating_add(input)
                    .saturating_add(output);
                if let Some(g) = &mut self.goal {
                    if g.status != "active" {
                        g.started_at_tokens = g
                            .started_at_tokens
                            .saturating_add(input)
                            .saturating_add(output);
                    } else if g.enforce_budget(self.total_tokens) {
                        self.goal_changed();
                    }
                }
                let u = self.usage.entry(node).or_default();
                let count = |n: u64| i64::try_from(n).unwrap_or(i64::MAX);
                u.context_tokens = count(input.saturating_add(output));
                u.context_window = i64::try_from(window).unwrap_or(i64::MAX);
                u.input_tokens = u.input_tokens.saturating_add(count(input));
                u.output_tokens = u.output_tokens.saturating_add(count(output));
                u.cached_tokens = u.cached_tokens.saturating_add(count(cached));
                u.process_tokens = count(self.total_tokens);
                u.process_cached_tokens = count(self.cached_tokens);
            }
            Change::Input { event } => {
                if matches!(event, Event::User { .. }) {
                    self.next_user += 1;
                    self.display_messages += 1;
                    self.scheduler_calls_failed = 0;
                }
                self.pending.push_back(event);
            }
            Change::Reserve {
                question,
                thread,
                workspace,
            } => {
                self.reserved_nodes += usize::from(question);
                self.reserved_threads += usize::from(thread);
                self.reserved_workspaces += usize::from(workspace);
            }
            Change::Said { text } => {
                self.display_messages += 1;
                self.prior_deliveries.push((None, text.clone()));
                self.prior_replies.push(text)
            }
            Change::QueueReplies { replies } => {
                self.display_messages += replies.len();
                for reply in replies {
                    self.prior_replies.push(reply.original.clone());
                    self.prior_deliveries
                        .push((reply.recipients.clone(), reply.expanded.clone()));
                    self.outbox.push_back(reply);
                }
            }
            Change::DeliveredReplies { ids } => {
                // The store validated the exact prefix before the append.
                // Delivery is independent of judging and committing the wake.
                self.outbox.drain(..ids.len());
            }
            Change::Retry { interrupted } => {
                if !interrupted {
                    self.scheduler_calls_failed += 1;
                }
            }
            Change::Commit { wake } => self.commit(wake),
            Change::CommitWithGoal { wake, mut goal } => {
                self.commit(wake);
                // The scheduler may spend the entire new budget between
                // create_goal and committing this wake.
                goal.enforce_budget(self.total_tokens);
                self.goal = Some(goal);
                self.goal_changed();
            }
            Change::Start {
                node,
                settings,
                at_ms,
                prefix,
            } => {
                self.queue.retain(|n| n != &node);
                let n = &mut self.nodes[&node];
                n.status = Status::Running;
                n.at_ms = at_ms;
                n.settings = settings;
                let t = &mut self.threads[&n.thread];
                t.limit = n.settings.window;
                t.last_active_ms = at_ms;
                t.pending_tools = Default::default();
                for item in prefix {
                    if let ThreadItem::Log { up_to, .. } | ThreadItem::LogStart { up_to, .. } =
                        &item
                    {
                        t.log_up_to = *up_to;
                    }
                    t.context.append(item);
                }
                t.context.append(ThreadItem::Question {
                    node: node.clone(),
                    text: n.question.clone(),
                });
                if !n.images.is_empty() {
                    t.context.append(ThreadItem::Images {
                        node,
                        refs: n.images.clone(),
                    });
                }
                // The next node can change model, replace the log, drop the
                // previous reasoning or compact. Its old total is no baseline.
                t.used = t.context.estimate_with_images(&self.images);
            }
            Change::Items {
                thread,
                items,
                at_ms,
            } => {
                let t = &mut self.threads[&thread];
                for item in items {
                    if let ThreadItem::Message { node, item, .. } = &item
                        && self
                            .nodes
                            .get(node)
                            .is_some_and(|n| n.status == Status::Running && n.thread == thread)
                    {
                        if let Some(at) = at_ms {
                            t.last_active_ms = t.last_active_ms.max(at);
                        }
                        t.pending_tools.observe(node, item, at_ms);
                    }
                    t.append_delta(item);
                }
            }
            Change::Usage {
                thread,
                used,
                limit,
            } => {
                let t = &mut self.threads[&thread];
                t.used = used;
                t.limit = limit;
            }
            Change::Deliver { entry } => {
                if let Some(idx) = self.steers.iter().position(|s| s == &entry) {
                    self.steers.remove(idx);
                    self.threads[&entry.thread].append_delta(ThreadItem::Steer {
                        node: entry.node.clone(),
                        source: super::context::SteerSource::Scheduler,
                        text: entry.text,
                    });
                    if !entry.images.is_empty() {
                        let t = &mut self.threads[&entry.thread];
                        let parts = entry
                            .images
                            .iter()
                            .filter_map(|id| self.images.get(id).cloned());
                        let mut message = super::context::user_text("");
                        if let polyact_protocol::models::ResponseItem::Message { content, .. } =
                            &mut message
                        {
                            content.extend(parts);
                        }
                        t.used = t.used.saturating_add(super::context::item_tokens(&message));
                        t.context.append(ThreadItem::Images {
                            node: entry.node,
                            refs: entry.images,
                        });
                    }
                }
            }
            Change::CommandExited { notice } => {
                if !self
                    .command_exits
                    .insert((notice.source.clone(), notice.handle))
                {
                    return;
                }
                if let Some(recipient) = self
                    .active(&notice.thread)
                    .filter(|node| node.status == Status::Running)
                    .map(|node| node.id.clone())
                {
                    self.command_notices
                        .entry(recipient)
                        .or_default()
                        .push(notice);
                } else {
                    self.pending.push_back(Event::CommandDone {
                        thread: notice.thread,
                        text: notice.text,
                    });
                }
            }
            Change::DeliverCommands { node } => {
                if let Some(notices) = self.command_notices.shift_remove(&node) {
                    for notice in notices {
                        self.threads[&notice.thread].append_delta(ThreadItem::Steer {
                            node: node.clone(),
                            source: super::context::SteerSource::Harness,
                            text: notice.text,
                        });
                    }
                }
            }
            Change::Finish {
                node,
                answer,
                failure,
                level3,
                at_ms,
            } => {
                let n = &mut self.nodes[&node];
                let thread = n.thread.clone();
                n.status = Status::Uncommitted;
                n.answer = answer;
                n.failure = failure.clone();
                let t = &mut self.threads[&thread];
                t.last_active_ms = at_ms;
                t.pending_tools = Default::default();
                t.context.append(ThreadItem::End {
                    node: node.clone(),
                    level3,
                    reason: failure.clone(),
                    at_ms,
                });
                self.steers.retain(|s| s.node != node);
                // The recipient ended before the next sampling boundary.
                // Re-route undelivered results in the very same transaction,
                // including when cold recovery settles an interrupted node.
                if let Some(notices) = self.command_notices.shift_remove(&node) {
                    for notice in notices {
                        self.pending.push_back(Event::CommandDone {
                            thread: notice.thread,
                            text: notice.text,
                        });
                    }
                }
                self.pending.push_back(match failure {
                    Some(error) => Event::Failed {
                        node,
                        thread,
                        error,
                    },
                    None => Event::Answer { node, thread },
                });
            }
            Change::Cancel { node } => {
                self.queue.retain(|n| n != &node);
                self.nodes[&node].status = Status::Cancelled;
            }
            Change::Abandon { node, reason } => {
                let at_merge = self.nodes[&node].status == Status::Uncommitted;
                self.abandon(&node, "user", &reason, at_merge);
                self.pending.push_back(Event::Abandoned { node, reason });
            }
        }
    }
}
