//! A process has exactly one durable writer. A wake commit consumes a specific
//! event batch and installs its entire outbox in the same durable record.
use super::context::ThreadItem;
use super::journal::Journal;
use super::state::{Change, Event, Settings, Status, View, Wake};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub(super) struct Metadata {
    pub id: String,
    pub cwd: PathBuf,
    pub started_ms: i64,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub(super) enum Entry {
    Create(Metadata),
    Change(Change),
}

pub(super) struct Store {
    journal: Journal<Entry>,
    pub meta: Metadata,
    pub dir: PathBuf,
    pub view: View,
    /// A previous writer (or an interrupted flush) may have persisted a prefix
    /// of the outbox to the owner transcript before recording delivery here.
    pub reconcile_outbox: bool,
}

fn invalid(s: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, s)
}
fn ensure(ok: bool, msg: &str) -> io::Result<()> {
    if ok { Ok(()) } else { Err(invalid(msg)) }
}

impl View {
    fn validate_commit(&self, wake: &Wake) -> io::Result<()> {
        ensure(wake.id == self.next_wake(), "out of order scheduler node")?;
        ensure(!wake.events.is_empty(), "wake with no events")?;
        // A summarization wake may have picked a non-front event; new arrivals
        // during a normal wake must survive in their original order.
        if matches!(wake.events.first(), Some(Event::LogFull { .. })) {
            ensure(
                wake.events.len() == 1 && self.pending.contains(&wake.events[0]),
                "summary event missing",
            )?;
        } else {
            ensure(
                self.pending
                    .iter()
                    .take(wake.events.len())
                    .eq(wake.events.iter()),
                "wake did not consume its event prefix",
            )?;
        }
        let mut judging = HashSet::new();
        for e in &wake.events {
            if let Event::Answer { node, thread } | Event::Failed { node, thread, .. } = e {
                ensure(
                    judging.insert(node)
                        && self.nodes.get(node).is_some_and(|n| {
                            &n.thread == thread
                                && matches!(n.status, Status::Uncommitted | Status::Abandoned)
                        }),
                    "unknown or already judged answer",
                )?;
            }
        }
        for (id, reason) in &wake.marks {
            ensure(
                !reason.trim().is_empty()
                    && self.nodes.get(id).is_some_and(|n| {
                        matches!(
                            n.status,
                            Status::Merged | Status::Queued | Status::Cancelled | Status::Abandoned
                        ) || judging.contains(id)
                    }),
                "invalid mark",
            )?;
        }
        let mut nodes = HashSet::new();
        let mut threads = HashSet::new();
        for s in &wake.sends {
            if s.steer {
                ensure(
                    self.nodes
                        .get(&s.node)
                        .is_some_and(|n| n.thread == s.thread),
                    "unknown steer target",
                )?;
                continue;
            }
            ensure(
                !self.nodes.contains_key(&s.node)
                    && nodes.insert(&s.node)
                    && threads.insert(&s.thread),
                "duplicate question",
            )?;
            ensure(
                s.opens.is_some() != self.threads.contains_key(&s.thread),
                "invalid thread creation",
            )?;
        }
        Ok(())
    }
    fn validate(&self, c: &Change) -> io::Result<()> {
        match c {
            Change::QueueReplies { replies } => {
                let mut ids: HashSet<_> = self.outbox.iter().map(|reply| reply.id).collect();
                ensure(
                    !replies.is_empty()
                        && replies
                            .iter()
                            .all(|reply| !reply.id.is_nil() && ids.insert(reply.id)),
                    "empty reply batch or duplicate reply ID",
                )
            }
            Change::DeliveredReplies { ids } => ensure(
                !ids.is_empty()
                    && self
                        .outbox
                        .iter()
                        .map(|reply| reply.id)
                        .take(ids.len())
                        .eq(ids.iter().copied()),
                "unexpected delivered reply IDs",
            ),
            Change::Input {
                event: Event::User { id, .. },
            } => ensure(
                *id == format!("u{}", self.next_user + 1),
                "unexpected user message id",
            ),
            Change::Input {
                event: Event::Answer { .. } | Event::Failed { .. },
            } => Err(invalid("answers must be recorded with their events")),
            Change::Commit { wake } | Change::CommitWithGoal { wake, .. } => {
                self.validate_commit(wake)
            }
            Change::Start { node, .. } => ensure(
                self.nodes.get(node).is_some_and(|n| {
                    n.status == Status::Queued
                        && !self
                            .active(&n.thread)
                            .is_some_and(|n| n.status == Status::Running)
                }),
                "question already started or thread busy",
            ),
            Change::Finish {
                node,
                answer,
                failure,
                ..
            } => ensure(
                self.nodes
                    .get(node)
                    .is_some_and(|n| n.status == Status::Running)
                    && answer.is_some() != failure.is_some(),
                "node is not running or invalid outcome",
            ),
            Change::Cancel { node } => ensure(
                self.nodes
                    .get(node)
                    .is_some_and(|n| n.status == Status::Queued),
                "question not queued",
            ),
            Change::Abandon { node, reason } => self
                .abandoned_change(node, reason)
                .map(|_| ())
                .map_err(|e| invalid(&e)),
            Change::Deliver { entry } => {
                ensure(self.steers.contains(entry), "steer already delivered")
            }
            Change::Items { thread, .. } | Change::Usage { thread, .. } => {
                ensure(self.threads.contains_key(thread), "unknown thread")
            }
            _ => Ok(()),
        }
    }
}

impl Store {
    pub fn open(dir: &Path, meta: Metadata) -> io::Result<Self> {
        Self::load(dir, &meta.id, Some(&meta))
    }

    pub(super) fn open_existing(dir: &Path, id: &str) -> io::Result<Self> {
        Self::load(dir, id, None)
    }

    /// Read an existing process without taking ownership or recovering interrupted work.
    pub(super) fn snapshot(dir: &Path) -> io::Result<View> {
        let id = dir
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or_else(|| invalid("invalid process directory"))?;
        let records = Journal::<Entry>::snapshot(dir)?;
        Self::project(records, id).map(|(_, view)| view)
    }

    fn project(records: Vec<Entry>, id: &str) -> io::Result<(Metadata, View)> {
        let mut view = View::default();
        let mut iter = records.into_iter();
        let Some(Entry::Create(found)) = iter.next() else {
            return Err(invalid("missing process header"));
        };
        ensure(found.id == id, "wrong process directory")?;
        // Older writers could still commit an in-flight continuation after
        // a pause or edit. Retain its exact former queue head for that one
        // historical transaction only. Never synthesize a goal event or
        // change the prefix check for current writes.
        let mut withdrawn = None;
        for entry in iter {
            let Entry::Change(change) = entry else {
                return Err(invalid("duplicate process header"));
            };
            match &change {
                Change::Commit { wake } | Change::CommitWithGoal { wake, .. }
                    if !matches!(wake.events.first(), Some(Event::LogFull { .. })) =>
                {
                    if let Some(event) = withdrawn.take()
                        && wake.events.first() == Some(&event)
                    {
                        view.pending.push_front(event);
                    }
                }
                Change::Input {
                    event: Event::Goal { .. },
                } => withdrawn = None,
                _ => {}
            }
            view.validate(&change)?;
            let head = match (&change, view.pending.front()) {
                (Change::Goal { .. } | Change::Tokens { .. }, Some(event @ Event::Goal { .. })) => {
                    Some(event.clone())
                }
                _ => None,
            };
            view.apply(change);
            if head.is_some() && head.as_ref() != view.pending.front() {
                withdrawn = head;
            }
        }
        Ok((found, view))
    }

    fn load(dir: &Path, id: &str, create: Option<&Metadata>) -> io::Result<Self> {
        let (mut journal, records) = if create.is_some() {
            Journal::<Entry>::open(dir)?
        } else {
            Journal::<Entry>::open_existing(dir)?
        };
        let (meta, view) = if records.is_empty() {
            let meta = create
                .cloned()
                .ok_or_else(|| invalid("missing process header"))?;
            journal.append(&Entry::Create(meta.clone()))?;
            (meta, View::default())
        } else {
            Self::project(records, id)?
        };
        let mut store = Self {
            journal,
            dir: dir.to_path_buf(),
            reconcile_outbox: !view.outbox.is_empty(),
            view,
            meta,
        };
        // Replay never restarts work with unknown side effects. Committed
        // questions that had not actually started are still on the queue.
        let interrupted = store
            .view
            .nodes
            .values()
            .filter(|n| n.status == Status::Running)
            .map(|n| n.id.clone())
            .collect::<Vec<_>>();
        for node in interrupted {
            let (mut description, _) = store.view.threads[&store.view.nodes[&node].thread]
                .context
                .node_process(&node, 3, None);
            description.push_str(&format!(
                "\nNo answer {node}: stopped (process interrupted)."
            ));
            store.record(Change::Finish {
                node,
                answer: None,
                failure: Some("stopped (process interrupted)".into()),
                level3: description,
                at_ms: chrono::Utc::now().timestamp_millis(),
            })?;
        }
        Ok(store)
    }
    pub fn record(&mut self, mut change: Change) -> io::Result<()> {
        self.view.validate(&change)?;
        // A startup error, interruption or crash recovery can settle a node
        // before the next worker sample. Include the undelivered steer IDs
        // in the same durable failure event, without exposing private text.
        if let Change::Finish {
            node,
            failure: Some(error),
            ..
        } = &mut change
        {
            let mut missing = self.view.steers.iter().filter(|s| s.node == *node).count();
            if missing != 0 {
                let mut sources = Vec::new();
                for (id, wake) in self.view.wakes.iter().rev() {
                    let count = wake
                        .sends
                        .iter()
                        .filter(|s| s.steer && s.node == *node)
                        .count();
                    if count > 0 {
                        sources.push(id.as_str());
                        missing = missing.saturating_sub(count);
                        if missing == 0 {
                            break;
                        }
                    }
                }
                sources.reverse();
                error.push_str(&format!(
                    ". Undelivered scheduler instructions from {}. Review those nodes before continuing.",
                    sources.join(", ")
                ));
            }
        }
        let entry = Entry::Change(change);
        self.journal.append(&entry)?;
        if let Entry::Change(change) = entry {
            self.view.apply(change);
        }
        Ok(())
    }

    pub fn start(
        &mut self,
        node: String,
        settings: Settings,
        at_ms: i64,
        prefix: Vec<ThreadItem>,
    ) -> io::Result<()> {
        self.record(Change::Start {
            node,
            settings,
            at_ms,
            prefix,
        })
    }

    pub fn input(&mut self, text: String) -> io::Result<()> {
        self.record(Change::Input {
            event: self.view.user_event(text),
        })
    }
}

#[cfg(test)]
mod tests;
