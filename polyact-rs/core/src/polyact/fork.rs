//! A process fork inherits a committed journal prefix. The new owner transcript
//! is derived from that same prefix: a single native turn can span many wakes.
//! No native history base, terminal, worktree lease or delivery is shared.

use super::context::{ThreadItem, user_text};
use super::engine::now;
use super::journal::{self, Journal};
use super::mounts;
use super::state::{Change, Event, PendingReply, Status, View, Wake};
use super::store::{Entry, Metadata, Store};
use polyact_history::RolloutItem;
use polyact_protocol::ThreadId;
use polyact_protocol::models::ResponseItem;
use polyact_protocol::protocol::{
    EventMsg, ItemCompletedEvent, ThreadHistoryMode, TurnCompleteEvent, TurnStartedEvent,
};
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use uuid::Uuid;

fn invalid(message: &str) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message)
}

fn committed(entry: &Entry) -> Option<&Wake> {
    match entry {
        Entry::Change(Change::Commit { wake } | Change::CommitWithGoal { wake, .. }) => Some(wake),
        _ => None,
    }
}

fn cut(records: &mut Vec<Entry>, at: &str) -> io::Result<String> {
    let through =
        if at == "latest" {
            records.iter().rposition(|row| committed(row).is_some())
        } else {
            records.iter().position(|row| {
                committed(row).is_some_and(|wake| {
                    wake.id == at || wake.events.iter().any(|event| matches!(
                event, Event::Answer { node, .. } | Event::Failed { node, .. } if node == at
            ))
                })
            })
        }
        .ok_or_else(|| {
            invalid("No matching scheduler commit. Choose a committed S node or a judged # node.")
        })?;
    let id = committed(&records[through])
        .expect("selected a commit")
        .id
        .clone();
    // User configuration and judgement edits can occur while the process
    // is idle. Preserve these at latest, never at a named earlier boundary.
    let tail = records.split_off(through + 1);
    if at == "latest" {
        records.extend(tail.into_iter().filter(|entry| {
            matches!(
                entry,
                Entry::Change(Change::Goal { .. } | Change::Model { .. } | Change::Abandon { .. })
            )
        }));
    }
    Ok(id)
}

// Save the retained response body again. Never follow paths found in the
// source journal. It can name a moved home or an output that no longer exists.
fn relocate(items: &mut [ThreadItem], stage: &Path, destination: &Path) -> io::Result<()> {
    for entry in items {
        if let ThreadItem::Message {
            output_file, item, ..
        } = entry
            && output_file.is_some()
        {
            let path = mounts::save_output(stage, item)?
                .ok_or_else(|| invalid("Missing saved tool output body"))?;
            let name = Path::new(&path)
                .file_name()
                .ok_or_else(|| invalid("Invalid output name"))?;
            *output_file = Some(
                destination
                    .join("outputs")
                    .join(name)
                    .to_str()
                    .ok_or_else(|| invalid("Invalid output directory"))?
                    .to_owned(),
            );
        }
    }
    Ok(())
}

/// Install a verified copy before starting the owner, so mark_owner sees
/// a process even when the user's current default is single-conversation mode.
pub async fn create(
    home: &Path,
    source: ThreadId,
    child: ThreadId,
    cwd: PathBuf,
    at: String,
    mode: ThreadHistoryMode,
) -> io::Result<Vec<RolloutItem>> {
    let root = home.join("processes");
    tokio::task::spawn_blocking(move || create_in(&root, source, child, cwd, &at, mode))
        .await
        .map_err(io::Error::other)?
}

fn create_in(
    root: &Path,
    source: ThreadId,
    child: ThreadId,
    cwd: PathBuf,
    at: &str,
    mode: ThreadHistoryMode,
) -> io::Result<Vec<RolloutItem>> {
    let mut transcript = Transcript {
        paginated_owner: (mode == ThreadHistoryMode::Paginated).then_some(child),
        ..Default::default()
    };
    let source = source.to_string();
    let child = child.to_string();
    let mut records = Journal::<Entry>::snapshot(&root.join(&source))?;
    if !matches!(records.first(), Some(Entry::Create(meta)) if meta.id == source) {
        return Err(invalid("Source process ID mismatch"));
    }
    let through = cut(&mut records, at)?;
    let dest = root.join(&child);
    if dest.try_exists()? {
        return Err(invalid("Destination process already exists"));
    }
    let staging = tempfile::Builder::new().prefix(".fork-").tempdir_in(root)?;
    // Staging markers bind to the leaf ID, which must survive the rename.
    let stage = staging.path().join(&child);
    let at_ms = now();
    records[0] = Entry::Create(Metadata {
        id: child.clone(),
        cwd,
        started_ms: at_ms,
    });
    for entry in &mut records {
        if let Entry::Change(change) = entry {
            match change {
                Change::Start { prefix, .. } => relocate(prefix, &stage, &dest)?,
                Change::Items { items, .. } => relocate(items, &stage, &dest)?,
                Change::Trace { context, .. } => relocate(context.items_mut(), &stage, &dest)?,
                _ => {}
            }
            transcript.record(change);
        }
    }
    transcript.finish();
    records.push(Entry::Change(Change::Fork {
        source,
        through,
        at_ms,
        turns: transcript.turns,
    }));
    journal::seed(&stage, &records)?;
    drop(records);
    // Exercise the same validation and projection as a future cold resume.
    drop(Store::open_existing(&stage, &child)?);
    fs::rename(&stage, &dest)?;
    journal::sync_directory(root)?;
    Ok(transcript.items)
}

impl View {
    pub(super) fn reset_for_fork(&mut self, turns: &[(usize, String)], at_ms: i64) {
        // Keep history, IDs and model preferences explicitly. Future runtime
        // fields start empty by default, including the outbox and pending queue.
        let old = std::mem::take(self);
        *self = Self {
            scheduler_settings: old.scheduler_settings,
            worker_settings: old.worker_settings,
            images: old.images,
            scheduler_contexts: old.scheduler_contexts,
            goal: old.goal.map(|mut goal| {
                goal.status = "paused".into();
                goal.started_at_tokens = 0;
                goal.updated_at = at_ms / 1000;
                goal
            }),
            threads: old.threads,
            nodes: old.nodes,
            wakes: old.wakes,
            users: old.users,
            plan: old.plan,
            log: old.log,
            summary: old.summary,
            display_messages: old.display_messages,
            display_order: old.display_order,
            next_user: old.next_user,
            reserved_nodes: old.reserved_nodes,
            reserved_threads: old.reserved_threads,
            reserved_workspaces: old.reserved_workspaces,
            ..Self::default()
        };
        for user in &mut self.users {
            user.inherited = true;
        }
        for node in self.nodes.values_mut() {
            if matches!(node.status, Status::Queued | Status::Running) {
                let t = &mut self.threads[&node.thread];
                if node.status == Status::Queued {
                    t.context.append(ThreadItem::Question {
                        node: node.id.clone(),
                        text: node.question.clone(),
                    });
                }
                let reason = "stopped (process fork)".to_owned();
                node.failure = Some(reason.clone());
                t.context.append(ThreadItem::End {
                    node: node.id.clone(),
                    level3: format!(
                        "Question {}: {}\nNo answer {}: {reason}.",
                        node.id, node.question, node.id
                    ),
                    reason: Some(reason),
                    at_ms,
                });
            }
            if matches!(
                node.status,
                Status::Queued | Status::Running | Status::Uncommitted
            ) {
                node.status = Status::Inherited;
            }
        }
        for t in self.threads.values_mut() {
            t.inherited_nodes = t.nodes.len();
            t.context.reset_model();
            t.log_up_to = 0;
            t.used = 0;
            t.limit = 0;
            t.last_active_ms = at_ms;
            t.pending_tools = Default::default();
        }
        // An early cut may precede the original display event for the last
        // commit. Anchor it here too, so paginated resume can find every row.
        for id in self.wakes.keys().chain(self.nodes.keys()) {
            let (turn, after) = self
                .display_order
                .entry(id.clone())
                .or_insert_with(|| (String::new(), self.display_messages));
            let i = turns.partition_point(|(start, _)| start <= &*after);
            if let Some((_, anchor)) = turns.get(i.saturating_sub(1)) {
                turn.clone_from(anchor);
            }
        }
    }
}

/// Mirror the owner messages at exactly the same cut as the node journal.
/// Use the expanded replies (including attachments) without republishing them.
#[derive(Default)]
struct Transcript {
    paginated_owner: Option<ThreadId>,
    items: Vec<RolloutItem>,
    turns: Vec<(usize, String)>,
    messages: usize,
}

impl Transcript {
    fn record(&mut self, change: &Change) {
        match change {
            Change::UserImages { text, images } => {
                let mut item = user_text(text);
                if let ResponseItem::Message { content, .. } = &mut item {
                    content.extend(images.iter().cloned());
                }
                self.push(item, true);
            }
            Change::Input {
                event: Event::User { text, .. },
            } => self.push(user_text(text), true),
            Change::QueueReplies { replies } => {
                for reply in replies {
                    self.push(reply.message(), false);
                }
            }
            Change::Said { text } => {
                let reply = PendingReply {
                    id: Uuid::now_v7(),
                    recipients: None,
                    original: text.clone(),
                    expanded: text.clone(),
                };
                self.push(reply.message(), false);
            }
            _ => {}
        }
    }

    fn push(&mut self, item: ResponseItem, user: bool) {
        if user || self.turns.is_empty() {
            self.finish();
            let turn_id = Uuid::now_v7().to_string();
            self.turns.push((self.messages + 1, turn_id.clone()));
            self.items.push(RolloutItem::EventMsg(EventMsg::TurnStarted(
                TurnStartedEvent {
                    turn_id,
                    turn_attribution: None,
                    client_turn_id: None,
                    root_turn_id: None,
                    trace_id: None,
                    started_at: None,
                    model_context_window: None,
                    collaboration_mode_kind: Default::default(),
                },
            )));
        }
        let visible = crate::parse_turn_item(&item);
        self.items.push(RolloutItem::ResponseItem(item.into()));
        if let Some(item) = visible {
            if let Some(thread_id) = self.paginated_owner {
                let turn_id = self.turns.last().expect("open transcript turn").1.clone();
                self.items
                    .push(RolloutItem::EventMsg(EventMsg::ItemCompleted(
                        ItemCompletedEvent {
                            thread_id,
                            turn_id,
                            item,
                            content_token_count: None,
                            started_at_ms: None,
                            completed_at_ms: 0,
                        },
                    )));
            } else {
                self.items.extend(
                    item.as_legacy_events(false)
                        .into_iter()
                        .map(RolloutItem::EventMsg),
                );
            }
        }
        self.messages += 1;
    }

    fn finish(&mut self) {
        if let Some((_, id)) = self.turns.last() {
            self.items
                .push(RolloutItem::EventMsg(EventMsg::TurnComplete(
                    TurnCompleteEvent {
                        turn_id: id.clone(),
                        root_turn_id: None,
                        client_turn_id: None,
                        started_at: None,
                        completed_at: None,
                        last_agent_message: None,
                        duration_ms: None,
                        time_to_first_token_ms: None,
                        error: None,
                    },
                )));
        }
    }
}

#[cfg(test)]
mod tests;
