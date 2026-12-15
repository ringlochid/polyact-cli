//! One serializable boundary for a process. The lock is never held during
//! model sampling or while waiting for other turns to finish.
use super::context::{SteerSource, ThreadContext, ThreadItem, reply_text};
use super::mounts::{self, Mounts};
use super::prompt;
use super::render;
use super::state::{Change, Event, Goal, PlanItem, Settings, Status};
use super::store::Store;
use super::wake::{Decision, Draft};
use super::workspace::Workspaces;
use crate::client_common::Prompt;
use polyact_history::ResponseItemEnvelope;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::ResponseItem;
use serde_json::Value;
use std::collections::HashMap;
use std::io;
use std::sync::Arc;
use tokio::sync::{Mutex, Notify};
use tokio_util::sync::CancellationToken;

pub(super) fn now() -> i64 {
    chrono::Utc::now().timestamp_millis()
}

pub(super) struct ActiveWake {
    pub(super) sampling: bool,
    pub(super) pending_tools: super::context::PendingTools,
    stable_log_bytes: usize,
    budget: render::SchedulerBudget,
    goal_revision: u64,
    staged_goal: Option<Goal>,
    created_goal: bool,
    pub draft: Draft,
    pub context: ThreadContext,
}

impl ActiveWake {
    /// Paused/blocked goals freeze usage by moving their baseline, without
    /// changing the user revision. Never roll that adjustment back on commit.
    fn sync_goal_usage(&mut self, view: &super::state::View) {
        if !self.created_goal
            && self.goal_revision == view.goal_revision
            && let (Some(staged), Some(live)) = (&mut self.staged_goal, &view.goal)
        {
            staged.started_at_tokens = live.started_at_tokens;
        }
    }

    fn stale_goal_event(&self, revision: u64) -> bool {
        self.goal_revision != revision
            && self
                .draft
                .wake
                .events
                .iter()
                .any(|e| matches!(e, Event::Goal { .. }))
    }
}

#[derive(Default)]
struct Progress {
    sampling: bool,
    seen: Option<render::TableSeen>,
    calls: usize,
    fixed_tokens: usize,
    dynamic_tokens: usize,
    last: Option<String>,
    reminded: bool,
    finishing: bool,
}

pub(super) struct Engine {
    pub store: Store,
    pub workspaces: Workspaces,
    pub awake: Option<ActiveWake>,
    pub settings: Settings,
    pub thread_settings: Settings,
    pub max_goal_token_budget: Option<i64>,
    pub changed: Arc<Notify>,
    progress: HashMap<String, Progress>,
    mounts: Mounts,
    warmup: super::warmup::Warmup,
}

impl Engine {
    /// Live display only. A running node may still be preparing a workspace.
    pub(super) fn sampling(&self, thread: &str) -> bool {
        self.progress.get(thread).is_some_and(|p| p.sampling)
    }

    pub fn new(store: Store, workspaces: Workspaces, settings: Settings) -> Self {
        Self {
            store,
            workspaces,
            awake: None,
            settings: settings.clone(),
            thread_settings: settings,
            max_goal_token_budget: None,
            changed: Arc::default(),
            progress: HashMap::new(),
            mounts: Mounts::default(),
            warmup: Default::default(),
        }
    }
    pub fn window(&self) -> usize {
        self.settings.window.min(self.thread_settings.window)
    }

    /// A running wake or question retains the settings that were admitted
    /// with it even when the user changes the next node's model.
    pub fn admitted(&self, thread: Option<&str>) -> io::Result<&Settings> {
        match thread {
            Some(name) => self
                .store
                .view
                .active(name)
                .filter(|n| n.status == Status::Running)
                .map(|n| &n.settings),
            None => self.awake.as_ref().map(|a| &a.draft.wake.settings),
        }
        .ok_or_else(|| io::Error::other("no active node for this role"))
    }

    /// One continuation per idle edge. A scheduler that just handled an idle
    /// goal without dispatching anything must wait for a different event.
    pub fn goal_if_idle(&mut self, requested: bool) -> io::Result<()> {
        let view = &self.store.view;
        let Some(goal) = view.goal.as_ref().filter(|g| g.status == "active") else {
            return Ok(());
        };
        if self.awake.is_some() || view.busy() || !view.pending.is_empty() {
            return Ok(());
        }
        if !requested
            && view
                .wakes
                .last()
                .is_some_and(|(_, w)| matches!(w.events.as_slice(), [Event::Goal { .. }]))
        {
            return Ok(());
        }
        let used = view.total_tokens.saturating_sub(goal.started_at_tokens);
        let budget = goal.token_budget.map_or_else(
            || "no token budget".into(),
            |budget| format!("budget {budget}, remaining {}", budget.saturating_sub(used)),
        );
        self.store.record(Change::Input {
            event: Event::Goal {
                text: format!(
                    "Active goal: {}\nTokens used by this process for the goal: {used}; {budget}.",
                    goal.objective
                ),
            },
        })
    }

    pub fn start_wake(&mut self) -> io::Result<String> {
        let now = now();
        let window = self.window();
        if !self
            .store
            .view
            .pending
            .iter()
            .any(|e| matches!(e, Event::LogFull { .. }))
            && let Some(event) = render::summary_event(&self.store.view, window)
        {
            self.store.record(Change::Input { event })?;
        }
        let v = &self.store.view;
        let events = v.wakeable();
        let (log, state, budget) = render::scheduler_request(v, &events, now, window);
        let mut settings = self.settings.clone();
        settings.window = window;
        let draft = Draft::new(v, events, settings, now, self.workspaces.isolated());
        let id = draft.wake.id.clone();
        // Keep this boundary fixed for all model requests in the wake.
        let stable_log_bytes = v.reusable_log_bytes(&log).unwrap_or(log.len());
        let mut context = ThreadContext::new(id.clone());
        if !log.is_empty() {
            context.append(ThreadItem::Log {
                text: log,
                up_to: v.log.len(),
            });
        }
        context.append(ThreadItem::Question {
            node: id.clone(),
            text: state,
        });
        self.awake = Some(ActiveWake {
            sampling: false,
            pending_tools: Default::default(),
            stable_log_bytes,
            budget,
            goal_revision: self.store.view.goal_revision,
            staged_goal: None,
            created_goal: false,
            draft,
            context,
        });
        Ok(id)
    }

    pub fn close_wake(&mut self, success: bool, interrupted: bool) -> io::Result<()> {
        let mut active = self
            .awake
            .take()
            .ok_or_else(|| io::Error::other("no active scheduler wake"))?;
        self.mounts.end_attempt(&active.draft.wake.id);
        active.sync_goal_usage(&self.store.view);
        let result = if active.stale_goal_event(self.store.view.goal_revision)
            || self.store.view.stale_dispatch(&active.draft.wake)
        {
            // A user edit invalidated the draft. Leave the event prefix intact
            // and let a fresh wake decide with the latest goal and closures.
            self.store.record(Change::Retry { interrupted: true })
        } else if success {
            let mut wake = active.draft.wake;
            wake.completed_at_ms = Some(now());
            let change = match active.staged_goal {
                // A user pause/clear during a wake has priority over a stale model decision.
                Some(goal) if active.goal_revision == self.store.view.goal_revision => {
                    Change::CommitWithGoal {
                        wake: wake.clone(),
                        goal,
                    }
                }
                _ => Change::Commit { wake: wake.clone() },
            };
            self.store
                .record(Change::Trace {
                    node: wake.id,
                    context: active.context,
                })
                .and_then(|()| self.store.record(change))
                .map(|()| self.warmup.commit(&wake.sends))
        } else {
            self.store.record(Change::Retry { interrupted })
        };
        self.changed.notify_waiters();
        result
    }

    pub fn start_question(&mut self, node: String) -> io::Result<()> {
        let at = now();
        let v = &self.store.view;
        let thread = v.nodes[&node].thread.clone();
        let t = &v.threads[&thread];
        let mut context = t.context.clone();
        let offset = context.items().len();
        let table = render::state_table_at(v, Some(&thread), at, self.window());
        context.lower_if_idle(at, &table);
        let start = v.summary.unwrap_or(0);
        // A reused thread starts with no model context after a fork. Include
        // its own earlier answers in the first shared log as well.
        let exclude = (t.inherited_nodes == 0 || !t.context.active_items().is_empty())
            .then_some(thread.as_str());
        let text = render::log_segment(v, t.log_up_to, exclude);
        if start >= t.log_up_to && v.summary.is_some() {
            context.append(ThreadItem::LogStart {
                summary: v.log[start].clone(),
                text,
                up_to: v.log.len(),
            });
        } else if !text.is_empty() {
            context.append(ThreadItem::Log {
                text,
                up_to: v.log.len(),
            });
        }
        let plan = render::plan_text(v);
        if !plan.is_empty() {
            context.append(ThreadItem::Plan(plan));
        }
        context.append(ThreadItem::Table(table));
        let mut settings = self.thread_settings.clone();
        settings.window = self.window();
        self.store
            .start(node, settings, at, context.items()[offset..].to_vec())?;
        let seen = render::table_seen(&self.store.view, &thread);
        self.progress.insert(
            thread,
            Progress {
                seen: Some(seen),
                ..Progress::default()
            },
        );
        Ok(())
    }

    pub fn finish(
        &mut self,
        node: &str,
        answer: Option<String>,
        failure: Option<String>,
    ) -> io::Result<()> {
        self.warmup.release(node);
        if self
            .store
            .view
            .nodes
            .get(node)
            .is_none_or(|n| n.status != Status::Running)
        {
            return Ok(());
        }
        // Capture level 3 with the outcome, without projecting a second copy of
        // the final reply. The durable projection changes only after fsync.
        let v = &mut self.store.view;
        let n = &mut v.nodes[node];
        n.answer = answer.clone();
        n.failure = failure.clone();
        let level3 = render::node_text(v, node, false);
        let n = &mut v.nodes[node];
        n.answer = None;
        n.failure = None;
        self.store.record(Change::Finish {
            node: node.into(),
            answer,
            failure,
            level3,
            at_ms: now(),
        })?;
        self.changed.notify_waiters();
        Ok(())
    }

    fn deliver(&mut self, thread: &str) -> io::Result<bool> {
        let mut any = super::background::deliver(&mut self.store, thread)?;
        while let Some(entry) = self
            .store
            .view
            .steers
            .iter()
            .find(|s| s.thread == thread)
            .cloned()
        {
            self.store.record(Change::Deliver { entry })?;
            any = true;
        }
        Ok(any)
    }

    fn thread_input(
        &mut self,
        thread: &str,
        first: bool,
        limit: usize,
    ) -> io::Result<Vec<ResponseItem>> {
        if first {
            self.deliver(thread)?;
            let progress = self
                .progress
                .get_mut(thread)
                .ok_or_else(|| io::Error::other("worker outside a node"))?;
            if progress.calls >= 50_000 {
                return Err(io::Error::other("thread call limit reached"));
            }
            progress.calls += 1;
            progress.last = None;
            let view = &self.store.view;
            let change = progress
                .seen
                .as_ref()
                .and_then(|seen| render::table_changes_at(view, seen, thread, limit));
            progress.seen = Some(render::table_seen(view, thread));
            if let Some(text) = change {
                self.store.record(Change::Items {
                    at_ms: None,
                    thread: thread.into(),
                    items: vec![ThreadItem::TableChange(text)],
                })?;
            }
            let view = &self.store.view;
            let t = &view.threads[thread];
            if t.used >= limit {
                // Clone only when changing projections. Leave the native
                // instructions, tools and dynamic prefix outside the scaling.
                let fixed = progress
                    .fixed_tokens
                    .saturating_add(progress.dynamic_tokens);
                let before = t.context.items().len();
                let mut context = t.context.clone();
                let table = render::state_table_at(view, Some(thread), now(), t.limit);
                let fit = context.fit_with_images(
                    t.used.saturating_sub(fixed),
                    limit.saturating_sub(fixed),
                    &table,
                    &view.images,
                );
                if before < context.items().len() {
                    let window = t.limit;
                    self.store.record(Change::Items {
                        at_ms: None,
                        thread: thread.into(),
                        items: context.items()[before..].to_vec(),
                    })?;
                    self.store.record(Change::Usage {
                        thread: thread.into(),
                        used: fit.after.saturating_add(fixed),
                        limit: window,
                    })?;
                }
            }
        }
        Ok(self.store.view.threads[thread]
            .context
            .render_with_images(&self.store.view.images))
    }

    fn observe(&mut self, thread: Option<&str>, items: &[ResponseItemEnvelope]) -> io::Result<()> {
        let mut captured = Vec::new();
        for envelope in items {
            let item = &envelope.item;
            match item {
                ResponseItem::Message { role, .. } if role == "assistant" => {}
                ResponseItem::Reasoning { .. }
                | ResponseItem::LocalShellCall { .. }
                | ResponseItem::FunctionCall { .. }
                | ResponseItem::FunctionCallOutput { .. }
                | ResponseItem::CustomToolCall { .. }
                | ResponseItem::CustomToolCallOutput { .. }
                | ResponseItem::ToolSearchCall { .. }
                | ResponseItem::ToolSearchOutput { .. }
                | ResponseItem::WebSearchCall { .. }
                | ResponseItem::ImageGenerationCall { .. } => {}
                _ => continue,
            }
            let diagnostics = envelope
                .metadata
                .as_ref()
                .and_then(|meta| meta.tool_diagnostics.clone());
            let item = item.clone();
            let output_file = mounts::save_output(&self.store.dir, &item)?;
            let text = reply_text(&item);
            if let Some(t) = thread {
                let Some(n) = self
                    .store
                    .view
                    .active(t)
                    .filter(|n| n.status == Status::Running)
                else {
                    continue;
                };
                if let Some(p) = self.progress.get_mut(t)
                    && text.is_some()
                {
                    p.last = text;
                }
                captured.push(ThreadItem::Message {
                    node: n.id.clone(),
                    item,
                    output_file,
                    diagnostics,
                });
            } else if let Some(active) = &mut self.awake {
                if active.stale_goal_event(self.store.view.goal_revision) {
                    continue;
                }
                let had_tools = active.pending_tools.oldest().is_some();
                active
                    .pending_tools
                    .observe(&active.draft.wake.id, &item, None);
                if had_tools || active.pending_tools.oldest().is_some() {
                    self.changed.notify_one();
                }
                if let ResponseItem::Message { content, phase, .. } = &item {
                    for part in content {
                        if let ContentItem::InputText { text }
                        | ContentItem::OutputText { text, .. } = part
                        {
                            active.draft.stage_text(phase.clone(), text.clone());
                        }
                    }
                }
                active.context.append(ThreadItem::Message {
                    node: active.draft.wake.id.clone(),
                    item,
                    output_file,
                    diagnostics,
                });
            }
        }
        if let Some(thread) = thread
            && !captured.is_empty()
        {
            self.store.record(Change::Items {
                at_ms: Some(now()),
                thread: thread.into(),
                items: captured,
            })?;
            self.changed.notify_one();
        }
        Ok(())
    }
}

#[derive(Clone)]
pub(crate) struct Role {
    pub(super) engine: Arc<Mutex<Engine>>,
    pub(super) thread: Option<String>,
}

impl Role {
    pub(crate) async fn record_usage(
        &self,
        response: &str,
        usage: &polyact_protocol::protocol::TokenUsage,
    ) -> io::Result<()> {
        let mut e = self.engine.lock().await;
        let reader = self
            .thread
            .clone()
            .or_else(|| e.awake.as_ref().map(|a| a.draft.wake.id.clone()))
            .unwrap_or_default();
        if e.store.view.responses.contains(response) {
            return Ok(());
        }
        let input = usage.input_tokens.max(0) as u64;
        let output = usage.output_tokens.max(0) as u64;
        // Responses counts cached tokens as part of input. Retain the split
        // without counting reads a second time against a process goal.
        let cached = (usage.cached_input_tokens.max(0) as u64).min(input);
        let (node, window) = if let Some(t) = &self.thread {
            let Some(n) = e.store.view.active(t) else {
                return Ok(());
            };
            (n.id.clone(), n.settings.window)
        } else {
            (reader.clone(), e.admitted(None)?.window)
        };
        e.warmup.release(&node);
        e.store.record(Change::Tokens {
            node,
            window,
            response: response.to_owned(),
            reader,
            input,
            cached,
            output,
        })?;
        Ok(())
    }

    /// Called only for a successful context-bearing sample. Accounting above
    /// also sees incomplete and spending-only responses, which cannot rebase it.
    pub(crate) async fn record_context_usage(
        &self,
        usage: &polyact_protocol::protocol::TokenUsage,
        includes_reasoning: bool,
    ) -> io::Result<()> {
        let Some(total) = super::context::reported_tokens(usage) else {
            return Ok(());
        };
        let mut e = self.engine.lock().await;
        if let Some(thread) = &self.thread {
            if e.store.view.active(thread).is_none() {
                return Ok(());
            }
            let t = &e.store.view.threads[thread];
            let limit = t.limit;
            let used = t.context.reported_size(total, includes_reasoning, 0);
            e.store.record(Change::Usage {
                thread: thread.clone(),
                used,
                limit,
            })?;
        } else if let Some(active) = e.awake.as_mut() {
            active
                .budget
                .record_usage(&active.context, total, includes_reasoning);
        }
        Ok(())
    }

    pub(crate) fn is_scheduler(&self) -> bool {
        self.thread.is_none()
    }

    pub(crate) async fn observe(&self, items: &[ResponseItemEnvelope]) -> io::Result<()> {
        self.engine
            .lock()
            .await
            .observe(self.thread.as_deref(), items)
    }

    pub(crate) async fn requested_skills(&self) -> String {
        let Some(thread) = &self.thread else {
            return String::new();
        };
        let engine = self.engine.lock().await;
        let Some(node) = engine.store.view.active(thread) else {
            return String::new();
        };
        let mentions = polyact_skills::extract_tool_mentions(&node.question);
        mentions
            .plain_names()
            .collect::<std::collections::BTreeSet<_>>()
            .into_iter()
            .map(|name| format!("${name}"))
            .collect::<Vec<_>>()
            .join(" ")
    }

    pub(crate) async fn prepare(
        &self,
        prompt: &mut Prompt,
        model: &str,
        first: bool,
        limit: usize,
        native: super::instructions::NativeInstructions,
    ) -> io::Result<()> {
        if first && let Some(thread) = &self.thread {
            let pending = {
                let mut e = self.engine.lock().await;
                let node = e.store.view.active(thread).map(|n| n.id.clone());
                node.and_then(|id| e.warmup.take(&id))
            };
            if let Some(pending) = pending {
                pending.wait().await;
            }
        }
        let mut e = self.engine.lock().await;
        let key = format!(
            "{}:{model}",
            if self.is_scheduler() {
                "scheduler"
            } else {
                "thread"
            }
        );
        if !e.store.view.prefixes.contains_key(&key) {
            let text = if self.is_scheduler() {
                prompt::scheduler_with_style(&prompt.base_instructions.text)
            } else {
                prompt::thread_prompt(&prompt.base_instructions.text)
            };
            let tools = serde_json::to_value(&prompt.tools).map_err(io::Error::other)?;
            e.store.record(Change::Prefix {
                key: key.clone(),
                text,
                tools,
            })?;
        }
        prompt.base_instructions.text = e.store.view.prefixes[&key].0.clone();
        if self.is_scheduler() {
            prompt::refresh_scheduler_protocol(&mut prompt.base_instructions.text);
        }
        super::catalog::restore(&mut prompt.tools, &e.store.view.prefixes[&key].1);
        prompt.base_instructions.provenance = None;
        // All workers in a process begin with the same project description,
        // even when a worker runs in its own working tree.
        let role_key = format!("instructions:{key}");
        let project = [native.project, native.date]
            .into_iter()
            .filter(|t| !t.trim().is_empty())
            .collect::<Vec<_>>()
            .join("\n\n");
        for (name, text) in [("project", project), (role_key.as_str(), native.role)] {
            if !e.store.view.prefixes.contains_key(name) {
                e.store.record(Change::Prefix {
                    key: name.to_owned(),
                    text,
                    tools: Value::Null,
                })?;
            }
        }
        let log_end;
        if let Some(thread) = &self.thread {
            let selected = e.admitted(Some(thread))?.window;
            let threshold = limit.min(selected.saturating_mul(9).saturating_div(10).max(1));
            if first {
                let Engine {
                    progress, store, ..
                } = &mut *e;
                let p = progress
                    .get_mut(thread)
                    .ok_or_else(|| io::Error::other("worker outside a node"))?;
                let t = &store.view.threads[thread];
                let mut used = t.used.saturating_sub(p.dynamic_tokens);
                if p.calls == 0 {
                    let mut prefix = Vec::new();
                    super::instructions::apply(
                        &mut prefix,
                        &store.view.prefixes["project"].0,
                        &store.view.prefixes[&role_key].0,
                        Vec::new(),
                        0,
                    );
                    let tools = polyact_utils_string::serialized_json_bytes(&(
                        &prompt.tools,
                        &prompt.output_schema,
                    ))
                    .map_err(io::Error::other)?;
                    p.fixed_tokens = prefix
                        .iter()
                        .map(super::context::item_tokens)
                        .fold(
                            polyact_utils_string::approx_token_count(
                                &prompt.base_instructions.text,
                            ),
                            usize::saturating_add,
                        )
                        .saturating_add(render::byte_tokens(tools));
                    used = used.saturating_add(p.fixed_tokens);
                }
                p.dynamic_tokens = native
                    .dynamic
                    .iter()
                    .map(super::context::item_tokens)
                    .fold(0, usize::saturating_add);
                used = used.saturating_add(p.dynamic_tokens);
                if used != t.used {
                    store.record(Change::Usage {
                        thread: thread.clone(),
                        used,
                        limit: t.limit,
                    })?;
                }
            }
            prompt.input = e.thread_input(thread, first, threshold)?;
            let items = e.store.view.threads[thread].context.active_items();
            log_end = usize::from(
                matches!(items.first(), Some(ThreadItem::Log { .. }))
                    || items
                        .iter()
                        .any(|i| matches!(i, ThreadItem::LogStart { .. })),
            );
        } else {
            let active = e
                .awake
                .as_mut()
                .ok_or_else(|| io::Error::other("scheduler outside a wake"))?;
            if first {
                active.draft.begin_call().map_err(io::Error::other)?;
            }
            active.draft.reset_response();
            prompt.parallel_tool_calls = false;
            (prompt.input, log_end) = active
                .context
                .scheduler_input(active.budget.masked_before, active.stable_log_bytes);
        }
        let original_items = prompt.input.len();
        let dynamic_len = native.dynamic.len();
        super::instructions::apply(
            &mut prompt.input,
            &e.store.view.prefixes["project"].0,
            &e.store.view.prefixes[&role_key].0,
            native.dynamic,
            log_end,
        );
        let Engine { awake, store, .. } = &mut *e;
        if self.is_scheduler()
            && let Some(active) = awake.as_mut()
        {
            let question_at = prompt.input.len() - original_items + log_end;
            let images = super::instructions::wake_images(
                &store.view,
                &active.draft.wake.events,
                native.accepts_images,
            );
            active.budget.set_attachments(&images)?;
            render::fit_scheduler(
                prompt,
                &mut active.context,
                &mut active.budget,
                question_at,
                limit,
            )?;
            if !images.is_empty() {
                match prompt.input.get_mut(question_at) {
                    Some(ResponseItem::Message { role, content, .. }) if role == "user" => {
                        content.extend(images);
                    }
                    _ => return Err(io::Error::other("missing scheduler attachment message")),
                }
            }
            super::instructions::pack_scheduler_tail(
                &mut prompt.input,
                question_at,
                dynamic_len,
                log_end,
            );
        }
        // Announce the first request even when it adds no new journal items.
        // Further calls already generate notifications through tool results.
        let sampling = match &self.thread {
            Some(thread) => e.progress.get_mut(thread).map(|p| &mut p.sampling),
            None => e.awake.as_mut().map(|a| &mut a.sampling),
        };
        if let Some(active) = sampling
            && !std::mem::replace(active, true)
        {
            e.changed.notify_one();
        }
        Ok(())
    }

    /// Called only at a tool-batch boundary. The same lock covers the last
    /// steer check and making a worker's answer visible to the next wake.
    pub(crate) async fn continue_turn(
        &self,
        more: bool,
        cancel: &CancellationToken,
    ) -> io::Result<bool> {
        loop {
            let mut e = self.engine.lock().await;
            let Some(thread) = self.thread.as_deref() else {
                let Engine {
                    store,
                    awake,
                    changed,
                    ..
                } = &mut *e;
                let active = awake
                    .as_mut()
                    .ok_or_else(|| io::Error::other("scheduler outside a wake"))?;
                if active.stale_goal_event(store.view.goal_revision) {
                    return Ok(false);
                }
                let start = active.draft.said_to_user.len();
                let displayed = active.draft.finish_response(&store.view, more);
                if !displayed.is_empty() {
                    super::delivery::queue(
                        store,
                        &active.draft.said_to_user[start..],
                        &active.draft.recipients[start..],
                        displayed,
                    )?;
                    changed.notify_one();
                }
                if active.draft.at_limit() {
                    return Err(io::Error::other("scheduler wake reached the 60-call limit"));
                }
                if more {
                    return Ok(true);
                }
                let rest = store.view.queue.is_empty()
                    && !store
                        .view
                        .nodes
                        .values()
                        .any(|n| n.status == Status::Running)
                    && store.view.pending.len() == active.draft.wake.events.len();
                return match active.draft.decide(&store.view, rest) {
                    Decision::Continue => Ok(true),
                    Decision::End => Ok(false),
                    Decision::Remind(text) => {
                        active.context.append(ThreadItem::Steer {
                            node: active.draft.wake.id.clone(),
                            source: SteerSource::Harness,
                            text,
                        });
                        Ok(true)
                    }
                };
            };
            if more {
                return Ok(true);
            }
            if let Some(p) = e.progress.get_mut(thread) {
                p.sampling = false;
            }
            if e.awake.as_ref().is_some_and(|a| a.draft.holds(thread)) {
                let notified = e.changed.clone().notified_owned();
                drop(e);
                tokio::select! {_ = notified =>continue, _=cancel.cancelled()=>return Err(io::Error::other("thread interrupted"))}
            }
            // A real steer still takes priority. A background completion
            // alone must not demote a complete answer to commentary. Finish
            // hands any such notices to the scheduler in the same record.
            let answered = e.progress.get(thread).is_some_and(|p| p.last.is_some());
            let steered = e.store.view.steers.iter().any(|s| s.thread == thread);
            if (!answered || steered) && e.deliver(thread)? {
                return Ok(true);
            }
            let node = e
                .store
                .view
                .active(thread)
                .ok_or_else(|| io::Error::other("unknown active node"))?
                .id
                .clone();
            let p = e
                .progress
                .get_mut(thread)
                .ok_or_else(|| io::Error::other("worker not initialized"))?;
            let answer = p.last.clone();
            if answer.is_none() && !p.reminded {
                p.reminded = true;
                let item = ThreadItem::Steer {
                    node,
                    source: SteerSource::Harness,
                    text: "Write your answer to the question now.".into(),
                };
                e.store.record(Change::Items {
                    at_ms: None,
                    thread: thread.into(),
                    items: vec![item],
                })?;
                return Ok(true);
            }
            p.finishing = true;
            let failure = answer
                .is_none()
                .then(|| "no answer after reminder".to_string());
            e.finish(&node, answer, failure)?;
            return Ok(false);
        }
    }
}

fn string_arg<'a>(args: &'a Value, key: &str) -> Result<&'a str, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or_else(|| format!("Missing or empty {key}"))
}
impl Role {
    pub(crate) async fn tool(&self, name: &str, args: Value) -> Result<String, String> {
        let mut engine = self.engine.lock().await;
        let window = engine
            .admitted(self.thread.as_deref())
            .map_err(|err| err.to_string())?
            .window;
        let maximum = engine.max_goal_token_budget;
        let Engine {
            store,
            awake,
            mounts,
            ..
        } = &mut *engine;
        if name == "mount" {
            if let Some(thread) = &self.thread {
                let t = store.view.threads.get(thread).ok_or("Unknown thread")?;
                let used = t.used;
                return mounts.read(
                    &store.view,
                    thread,
                    &args,
                    window,
                    window.saturating_sub(used),
                );
            }
            let a = awake.as_ref().ok_or("No active wake")?;
            return mounts.read_with(&store.view, &a.draft.wake.id, &args, |text| {
                a.budget.limit_mount(&a.context, text)
            });
        }
        if self.thread.is_some() {
            return Err("A thread cannot use scheduler tools.".into());
        }
        let current = awake.as_mut().ok_or("No active wake")?;
        if current.stale_goal_event(store.view.goal_revision) && name != "get_goal" {
            return Err("This continuation was cancelled because the process goal changed.".into());
        }
        let draft = &mut current.draft;
        if draft
            .wake
            .events
            .iter()
            .any(|e| matches!(e, Event::LogFull { .. }))
            && name != "read"
        {
            return Err("This wake only writes the summary of the log.".into());
        }
        match name {
            "read" => mounts::read_output(&store.dir, &args)
                .map(|text| current.budget.limit_read(&current.context, text)),
            "send" => {
                let questions: Vec<super::wake::Question> =
                    serde_json::from_value(args["questions"].clone())
                        .map_err(|e| format!("Invalid questions: {e}"))?;
                if let Some(missing) = questions
                    .iter()
                    .flat_map(|q| &q.images)
                    .find(|key| !store.view.images.contains_key(*key))
                {
                    return Err(format!(
                        "Unknown image reference {missing}. Use the identifier from the user's message."
                    ));
                }
                let (result, reservations) = draft.send(&store.view, questions);
                for reservation in reservations {
                    store.record(reservation).map_err(|e| e.to_string())?;
                }
                result
            }
            "mark" => draft.mark(
                &store.view,
                string_arg(&args, "node")?,
                string_arg(&args, "reason")?,
            ),
            "update_plan" => {
                let entries = args["plan"].as_array().ok_or("plan must be a list")?;
                let mut items = Vec::new();
                for item in entries {
                    let status = match string_arg(item, "status")? {
                        "pending" => "pending",
                        "in_progress" => "in_progress",
                        "completed" => "done",
                        _ => return Err("Unknown plan status".into()),
                    };
                    items.push(PlanItem {
                        text: string_arg(item, "step")?.into(),
                        status: status.into(),
                    });
                }
                draft.plan(items)
            }
            "get_goal" | "create_goal" | "update_goal" => {
                current.sync_goal_usage(&store.view);
                if current.goal_revision != store.view.goal_revision {
                    current.staged_goal = None;
                    if name != "get_goal" {
                        return Err(
                            "The process goal changed during this wake. Leave it unchanged.".into(),
                        );
                    }
                }
                if let Some(goal) = &mut current.staged_goal {
                    goal.enforce_budget(store.view.total_tokens);
                }
                if name == "create_goal" {
                    if current
                        .staged_goal
                        .as_ref()
                        .or(store.view.goal.as_ref())
                        .is_some_and(|g| g.status != "complete")
                    {
                        return Err("An unfinished goal already exists.".into());
                    }
                    let budget = args
                        .get("token_budget")
                        .filter(|v| !v.is_null())
                        .map(|v| {
                            v.as_u64()
                                .filter(|n| *n > 0)
                                .ok_or("token_budget must be positive")
                        })
                        .transpose()?;
                    let budget = budget
                        .map(i64::try_from)
                        .transpose()
                        .map_err(|_| "token_budget too large")?;
                    let goal = super::goals::update(
                        None,
                        store.view.total_tokens,
                        Some(string_arg(&args, "objective")?),
                        None,
                        budget.map(Some),
                        maximum,
                        now() / 1000,
                    )
                    .map_err(|err| err.to_string())?;
                    current.created_goal = true;
                    current.staged_goal = Some(goal);
                }
                if name == "update_goal" {
                    let goal = current
                        .staged_goal
                        .as_ref()
                        .or(store.view.goal.as_ref())
                        .ok_or("No goal")?;
                    let status = string_arg(&args, "status")?;
                    if !matches!(status, "complete" | "paused" | "blocked") {
                        return Err("Invalid goal status".into());
                    }
                    let status = super::goals::status_of(status).map_err(|err| err.to_string())?;
                    let goal = super::goals::update(
                        Some(goal),
                        store.view.total_tokens,
                        None,
                        Some(status),
                        None,
                        maximum,
                        now() / 1000,
                    )
                    .map_err(|err| err.to_string())?;
                    current.staged_goal = Some(goal);
                }
                let goal = current
                    .staged_goal
                    .as_ref()
                    .or(store.view.goal.as_ref())
                    .map(|g| {
                        serde_json::json!({
                            "objective":g.objective,"status":g.status,"tokenBudget":g.token_budget,
                            "tokensUsed":store.view.total_tokens.saturating_sub(g.started_at_tokens)
                        })
                    });
                Ok(serde_json::json!({"goal":goal}).to_string())
            }
            _ => Err("Unsupported scheduler tool.".to_string()),
        }
    }
}
