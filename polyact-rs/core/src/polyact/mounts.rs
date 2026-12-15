//! A reader observes committed identities and the original item stream. A
//! truncated multi-node read advances none of its per-reader cursors.

mod outputs;
#[cfg(test)]
mod tests;

use std::collections::HashMap;

use serde_json::Value;

use super::context::limit_mount;
use super::render::node_text;
use super::state::Status;
use super::state::View;
pub(super) use outputs::read_output;
pub(super) use outputs::save_output;

#[derive(Default)]
pub(super) struct Mounts {
    // Reader is the thread ID or a unique scheduler wake ID, never the role name.
    seen: HashMap<(String, String, u8), usize>,
}

impl Mounts {
    /// A retried wake has the same public name, but none of the previous
    /// attempt's tool results. Worker cursors belong to their own contexts.
    pub(super) fn end_attempt(&mut self, wake: &str) {
        self.seen.retain(|(reader, _, _), _| reader != wake);
    }

    pub fn read(
        &mut self,
        view: &View,
        reader: &str,
        args: &Value,
        window: usize,
        room: usize,
    ) -> Result<String, String> {
        self.read_with(view, reader, args, |text| limit_mount(text, window, room))
    }

    pub(super) fn read_with(
        &mut self,
        view: &View,
        reader: &str,
        args: &Value,
        fit: impl FnOnce(String) -> (String, bool),
    ) -> Result<String, String> {
        let level = args
            .get("level")
            .and_then(Value::as_u64)
            .filter(|level| (1..=3).contains(level))
            .ok_or("mount requires a level of 1, 2 or 3")? as u8;
        let nodes = args
            .get("nodes")
            .and_then(Value::as_array)
            .ok_or("mount requires an array of node IDs")?;
        let mut text = String::new();
        let mut advances = Vec::new();
        for (index, raw) in nodes.iter().enumerate() {
            let raw = raw.as_str().ok_or("node IDs must be strings")?.trim();
            let id = if !raw.is_empty() && raw.bytes().all(|byte| byte.is_ascii_digit()) {
                format!("#{raw}")
            } else {
                raw.to_owned()
            };
            if index != 0 {
                text.push_str("\n\n");
            }
            let (owner, context) = if let Some(node) = view.nodes.get(&id) {
                if matches!(node.status, Status::Queued | Status::Cancelled) {
                    text.push_str(&format!(
                        "[{id}] This question has not started and cannot be mounted."
                    ));
                    continue;
                }
                if node.thread == reader && node.status == Status::Running {
                    text.push_str(&format!(
                        "[{id}] This is the node you are working on. If a placeholder names an output file, read it for the recorded text. The tool may already have truncated that text."
                    ));
                    continue;
                }
                (
                    format!("thread {}", node.thread),
                    view.threads.get(&node.thread).map(|t| &t.context),
                )
            } else if view.wakes.contains_key(&id) {
                // Trace records can predate commit or belong to failed attempts.
                ("scheduler".to_owned(), view.scheduler_contexts.get(&id))
            } else {
                text.push_str(&format!(
                    "[{id}] There is no such node (a question that was sent and not committed yet cannot be mounted)."
                ));
                continue;
            };
            if level == 3 {
                // The current judgement (e.g. a later abandonment) is part of a
                // mount even when the shared log still has the original answer.
                text.push_str(&node_text(view, &id, true));
                continue;
            }
            let context = context.ok_or_else(|| format!("Missing process records for {id}."))?;
            let key = (reader.to_owned(), id.clone(), level);
            let after = self.seen.get(&key).copied();
            let (body, cursor) = context.render_process(
                &id,
                level,
                after,
                view.wakes.contains_key(&id),
                |_, _, _| {},
            );
            let delta = if after.is_some() {
                " · only what was added since your last mount"
            } else {
                ""
            };
            text.push_str(&format!("[{id} · {owner} · level {level}{delta}]\n"));
            text.push_str(if body.is_empty() {
                "(nothing new)"
            } else {
                &body
            });
            if let Some(cursor) = cursor {
                advances.push((key, cursor));
            }
        }
        let (text, complete) = fit(text);
        if complete {
            self.seen.extend(advances);
        }
        Ok(text)
    }
}
