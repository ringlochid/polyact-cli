//! Process history lives next to the native conversation index. The latter
//! already owns listing, project/account filters, archive, name and timestamps.
//! Store just the first position of each node. Native owner messages are replayed
//! by the ordinary transcript path; duplicating them here would reorder replies.

mod maintenance;
#[cfg(test)]
mod tests;

use super::display::Display;
use super::goals;
use super::prompt::ReplyMark;
use super::state::Change;
use super::state::Event;
use super::state::Part;
use super::state::Settings;
use super::state::View;
use super::store::Store;
use crate::PolyActThread;
use indexmap::IndexMap;
use polyact_protocol::protocol::PolyActNode;
use std::cmp::Reverse;
use std::collections::HashSet;
use std::io;

pub use maintenance::DeleteProcess;
pub use maintenance::compress_listed;

/// Login preflight for a selected local conversation. The host model is the
/// fallback for each role independently. Never run recovery or take the owner
/// lock to inspect saved role overrides. Unknown state keeps native auth.
pub async fn resume_uses_only_pi(
    home: &std::path::Path,
    id: polyact_protocol::ThreadId,
    host_model: Option<&str>,
) -> bool {
    let host_pi = host_model.is_some_and(|model| model.starts_with("pi/"));
    let dir = goals::directory(home, id);
    tokio::task::spawn_blocking(move || {
        if !dir.join("journal.lock").is_file() {
            return host_pi;
        }
        let Ok(view) = Store::snapshot(&dir) else {
            return false;
        };
        let pi_role = |settings: Option<&Settings>| {
            settings.map_or(host_pi, |settings| settings.model.starts_with("pi/"))
        };
        pi_role(view.scheduler_settings.as_ref())
            && pi_role(view.worker_settings.as_ref())
            && view.queue.iter().all(|node| {
                view.nodes
                    .get(node)
                    .is_some_and(|node| pi_role(Some(&node.settings)))
            })
    })
    .await
    .unwrap_or(false)
}

/// Compact completion targets for a local process already selected by the
/// account-filtered conversation listing. Never render traces or recover the owner.
pub fn process_reference_targets(
    home: &std::path::Path,
    id: polyact_protocol::ThreadId,
) -> io::Result<Vec<(String, String)>> {
    let view = Store::snapshot(&home.join("processes").join(id.to_string()))?;
    Ok(view
        .threads
        .into_keys()
        .map(|name| (name, "Thread".to_owned()))
        .chain(
            view.wakes
                .into_keys()
                .map(|id| (id, "Scheduler".to_owned())),
        )
        .chain(
            view.nodes
                .into_values()
                .map(|node| (node.id, format!("{} · {}", node.thread, node.title))),
        )
        .collect())
}

/// One row on the host timeline. Multiple nodes may have the same position.
pub struct HistoryNode {
    pub turn_id: String,
    /// The TUI receives a suffix of the owner timeline on paginated resume.
    /// Counting from the end also works when earlier pages aren't loaded yet.
    pub messages_after: u32,
    pub node: PolyActNode,
}

/// Called under the engine lock just before publishing the snapshots. A
/// scheduler reply already in the journal may still be waiting to be shown.
pub(super) fn remember(
    store: &mut Store,
    turn: &str,
    snapshots: &[PolyActNode],
    waiting: usize,
) -> io::Result<()> {
    let nodes: Vec<_> = snapshots
        .iter()
        .filter(|snapshot| !store.view.display_order.contains_key(&snapshot.id))
        .map(|snapshot| snapshot.id.clone())
        .collect();
    if nodes.is_empty() {
        return Ok(());
    }
    store.record(Change::Display {
        turn: turn.to_string(),
        nodes,
        after: store.view.display_messages.saturating_sub(waiting),
    })
}

/// Older journals and a crash between the model commit and display update
/// may lack a position. Approximate it from the wake that first sent the
/// question, never from the later wake that judged the answer.
fn fallback(view: &View) -> IndexMap<&str, usize> {
    let mut positions = IndexMap::new();
    let mut count = 0_usize;
    for wake in view.wakes.values() {
        count += wake
            .events
            .iter()
            .filter(|e| matches!(e, Event::User { .. }))
            .count();
        positions.insert(wake.id.as_str(), count);
        for send in &wake.sends {
            if !send.steer {
                positions.entry(send.node.as_str()).or_insert(count);
            }
        }
        count += wake
            .parts
            .iter()
            .filter(|p| matches!(p, Part::Reply(r) if r.mark == ReplyMark::ToUser))
            .count();
    }
    positions
}

fn ordered(view: &View, nodes: Vec<PolyActNode>, waiting: usize) -> Vec<HistoryNode> {
    let visible = view.display_messages.saturating_sub(waiting);
    let fallback = nodes
        .iter()
        .any(|n| !view.display_order.contains_key(&n.id))
        .then(|| fallback(view));
    let mut snapshots: Vec<_> = nodes
        .into_iter()
        .map(|node| {
            let (turn_id, after) = view
                .display_order
                .get(&node.id)
                .cloned()
                .unwrap_or_else(|| {
                    let after = fallback
                        .as_ref()
                        .and_then(|map| map.get(node.id.as_str()))
                        .copied()
                        .unwrap_or(visible);
                    (String::new(), after)
                });
            HistoryNode {
                turn_id,
                messages_after: u32::try_from(visible.saturating_sub(after)).unwrap_or(u32::MAX),
                node,
            }
        })
        .collect();
    snapshots.sort_by_key(|row| {
        (
            Reverse(row.messages_after),
            view.display_order
                .get_index_of(&row.node.id)
                .or_else(|| fallback.as_ref()?.get_index_of(row.node.id.as_str()))
                .unwrap_or(usize::MAX),
        )
    });
    snapshots
}

fn history_page(
    engine: &super::engine::Engine,
    turns: Option<&HashSet<String>>,
) -> Vec<HistoryNode> {
    let view = &engine.store.view;
    // Skip rendering unrelated tool output. Old journals lack turn anchors,
    // so replay them on full restoration only, never on an arbitrary page.
    let nodes = Display::default().changes_where(engine, |node| {
        turns.is_none_or(|ids| {
            view.display_order
                .get(node)
                .is_some_and(|(id, _)| ids.contains(id))
        })
    });
    ordered(view, nodes, view.outbox.len())
}

impl PolyActThread {
    /// The engine is shared with /goal and the first host turn. Opening an old
    /// journal also classifies in-flight nodes left behind by a crash as stopped.
    pub async fn process_history(&self) -> io::Result<Vec<HistoryNode>> {
        self.process_history_for_turns(None).await
    }

    /// Restrict detailed snapshots to the requested owner turns before rendering.
    pub async fn process_history_for_turns(
        &self,
        turns: Option<&HashSet<String>>,
    ) -> io::Result<Vec<HistoryNode>> {
        if !self.owns_process_goal() {
            return Ok(Vec::new());
        }
        let config = self.config().await;
        let engine = goals::engine(
            &self.session,
            Settings {
                model: config.model.clone().unwrap_or_default(),
                effort: config
                    .model_reasoning_effort
                    .as_ref()
                    .map(|v| v.to_string()),
                window: config.model_context_window.unwrap_or(128_000).max(1) as usize,
            },
        )
        .await?;
        let engine = engine.lock().await;
        Ok(history_page(&engine, turns))
    }
}
