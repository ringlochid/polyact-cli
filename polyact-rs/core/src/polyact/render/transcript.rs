//! Derive public replies and level sizes in one pass over each thread file.
//! Native reasoning and tool output are never part of the shared log.

use super::super::context::SteerSource;
use super::super::context::ThreadItem;
use super::super::state::Node;
use super::super::state::Status;
use super::super::state::Thread;
use super::super::state::View;
use super::byte_tokens;
use super::wake_text;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::FunctionCallOutputBody;
use polyact_protocol::models::FunctionCallOutputContentItem;
use polyact_protocol::models::LocalShellAction;
use polyact_protocol::models::ResponseItem;
use std::collections::HashMap;

enum Fragment<'a> {
    Reply(String),
    Steer(SteerSource, &'a str),
}

#[derive(Default)]
pub(super) struct Facts<'a> {
    parts: Vec<Fragment<'a>>,
    latest: Option<String>,
    text_bytes: usize,
    output_bytes: usize,
    search_level_two_bytes: usize,
    outputs: usize,
    failed: usize,
    child_errors: usize,
    clipped: usize,
    stderr: usize,
    last_failed: bool,
    pub(super) replies: usize,
    pub(super) calls: usize,
    pub(super) user_steered: bool,
    pub(super) level: u8,
}

impl Facts<'_> {
    pub(super) fn evidence(&self) -> Option<String> {
        if self.failed == 0 && self.clipped == 0 && self.child_errors == 0 && self.stderr == 0 {
            return None;
        }
        let last = if self.last_failed {
            " The last tool result was marked failed."
        } else {
            ""
        };
        Some(format!(
            "Recorded tool results: {} marked failed, {} nested tool errors, {} truncated, {} with stderr.{last} Counts can overlap and include earlier attempts. Stderr alone does not establish failure. The node can be mounted to check what was actually covered.",
            self.failed, self.child_errors, self.clipped, self.stderr
        ))
    }

    pub(super) fn sizes(&self) -> (usize, usize) {
        // Like the experiment, charge a fixed 160 bytes for a placeholder
        // when displaying sizes. Actual window fitting sizes the projection.
        (
            byte_tokens(self.text_bytes + self.output_bytes),
            byte_tokens(self.text_bytes + self.outputs * 160 + self.search_level_two_bytes),
        )
    }

    fn tool(&mut self, name: &str, arguments: &str, description: Option<&str>) {
        self.calls += 1;
        self.text_bytes += name.len() + arguments.len();
        self.latest = Some(
            if let Some(line) = description.and_then(|s| s.lines().next())
                && !line.trim().is_empty()
            {
                format!("{name}: {}", super::prefix(line.trim(), 120))
            } else {
                name.to_string()
            },
        );
    }

    fn record(
        &mut self,
        item: &ResponseItem,
        diagnostics: Option<&polyact_protocol::models::ToolDiagnostics>,
        node: &str,
        file: Option<&str>,
        thread: &str,
    ) {
        match item {
            ResponseItem::Message { role, content, .. } if role == "assistant" => {
                let text = content
                    .iter()
                    .filter_map(|part| match part {
                        ContentItem::InputText { text } | ContentItem::OutputText { text, .. } => {
                            Some(text.as_str())
                        }
                        _ => None,
                    })
                    .collect::<Vec<_>>()
                    .join("\n");
                self.text_bytes += text.len();
                if !text.trim().is_empty() {
                    self.parts.push(Fragment::Reply(text));
                    self.replies += 1;
                }
            }
            ResponseItem::FunctionCall {
                name, arguments, ..
            } => {
                let args = serde_json::from_str::<serde_json::Value>(arguments).ok();
                let description = args.as_ref().and_then(|args| {
                    ["cmd", "command", "description"]
                        .into_iter()
                        .find_map(|key| args.get(key)?.as_str())
                });
                self.tool(name, arguments, description);
            }
            ResponseItem::LocalShellCall {
                action: LocalShellAction::Exec(exec),
                ..
            } => {
                let command = exec.command.join(" ");
                self.tool("local_shell", &command, Some(&command));
            }
            ResponseItem::CustomToolCall { name, input, .. } => self.tool(name, input, None),
            ResponseItem::ToolSearchCall { arguments, .. } => {
                self.tool("tool_search", &arguments.to_string(), None)
            }
            ResponseItem::WebSearchCall { .. } => self.tool("web_search", "", None),
            ResponseItem::ImageGenerationCall { .. } => self.tool("image_generation", "", None),
            ResponseItem::FunctionCallOutput { output, .. }
            | ResponseItem::CustomToolCallOutput { output, .. } => {
                self.outputs += 1;
                let info = super::super::context::diagnostics(output, diagnostics);
                self.last_failed = output.success == Some(false);
                self.failed += usize::from(self.last_failed);
                self.child_errors = self.child_errors.saturating_add(info.errors);
                self.clipped += usize::from(info.truncated);
                self.stderr += usize::from(info.stderr);
                self.output_bytes += match &output.body {
                    FunctionCallOutputBody::Text(text) => text.len(),
                    FunctionCallOutputBody::ContentItems(items) => items
                        .iter()
                        .map(|part| match part {
                            FunctionCallOutputContentItem::InputText { text } => text.len(),
                            _ => 0,
                        })
                        .sum::<usize>(),
                };
            }
            ResponseItem::ToolSearchOutput { .. } => {
                if let Some((full, masked)) =
                    super::super::context::search_output(node, item, file, thread)
                {
                    self.output_bytes += full.len();
                    self.search_level_two_bytes += masked.as_deref().unwrap_or(&full).len();
                }
            }
            _ => {}
        }
    }

    pub(super) fn quotes(&self) -> impl DoubleEndedIterator<Item = &str> {
        self.parts.iter().filter_map(|part| match part {
            Fragment::Steer(SteerSource::User, text) => Some(*text),
            _ => None,
        })
    }
}

#[derive(Default)]
pub(super) struct Transcript<'a> {
    nodes: HashMap<&'a str, Facts<'a>>,
}

impl<'a> Transcript<'a> {
    pub(super) fn new(view: &'a View) -> Self {
        let mut transcript = Self::default();
        for thread in view.threads.values() {
            transcript.index(thread);
        }
        transcript
    }

    pub(super) fn for_thread(view: &'a View, id: &str) -> Self {
        let mut transcript = Self::default();
        if let Some(thread) = view.threads.get(id) {
            transcript.index(thread);
        }
        transcript
    }

    fn index(&mut self, thread: &'a Thread) {
        for entry in thread.context.items() {
            match entry {
                ThreadItem::Question { node, text } => {
                    let facts = self.nodes.entry(node).or_default();
                    facts.level = 1;
                    facts.text_bytes += text.len();
                }
                ThreadItem::Steer { node, source, text } => {
                    let facts = self.nodes.entry(node).or_default();
                    facts.text_bytes += text.len();
                    if *source != SteerSource::Harness {
                        facts.parts.push(Fragment::Steer(*source, text));
                    }
                    facts.user_steered |= *source == SteerSource::User;
                }
                ThreadItem::Message {
                    node,
                    item,
                    output_file,
                    diagnostics,
                } => self.nodes.entry(node).or_default().record(
                    item,
                    diagnostics.as_deref(),
                    node,
                    output_file.as_deref(),
                    &thread.id,
                ),
                ThreadItem::Level2 { node } => self.nodes.entry(node).or_default().level = 2,
                ThreadItem::Level3 { node, .. } => self.nodes.entry(node).or_default().level = 3,
                _ => {}
            }
        }
    }

    pub(super) fn facts(&self, id: &str) -> Option<&Facts<'a>> {
        self.nodes.get(id)
    }

    pub(super) fn log(&self, view: &View, after: usize, except: Option<&str>) -> String {
        let start = after.max(view.summary.unwrap_or_default());
        view.log
            .iter()
            .skip(start)
            .filter_map(|id| {
                if let Some(wake) = view.wakes.get(id) {
                    return Some(wake_text(wake));
                }
                let node = view.nodes.get(id)?;
                (except != Some(node.thread.as_str())).then(|| self.node_text(node, false))
            })
            .collect::<Vec<_>>()
            .join("\n\n")
    }

    pub(super) fn node_text(&self, node: &Node, judged: bool) -> String {
        let id = &node.id;
        let mut header = format!("[{id} · thread {}", node.thread);
        if (judged || node.abandoned_at_merge)
            && let Some((_, reason)) = &node.abandoned
        {
            header.push_str(&format!(" · abandoned: {reason}"));
        } else if node.status == Status::Running && node.answer.is_none() && node.failure.is_none()
        {
            header.push_str(" · running");
        } else if node.status == Status::Inherited {
            header.push_str(" · inherited without judgement");
        } else if node.status == Status::Cancelled {
            header.push_str(" · cancelled");
        } else if node.status == Status::Queued {
            header.push_str(" · queued");
        }
        header.push(']');
        let mut lines = vec![header, format!("Question {id}: {}", node.question)];
        let facts = self.facts(id);
        if let Some(facts) = facts {
            let mut parts = facts.parts.as_slice();
            // Only the last matching reply became the answer. Equal earlier
            // words, and replies followed by a steer, remain intermediate.
            if let Some((Fragment::Reply(text), rest)) = parts.split_last()
                && node.answer.as_ref() == Some(text)
            {
                parts = rest;
            }
            let mut after_reply = false;
            for part in parts {
                match part {
                    Fragment::Reply(text) => {
                        lines.push(format!("Reply: {text}"));
                        after_reply = true;
                    }
                    Fragment::Steer(source, text) => {
                        if !after_reply {
                            lines.push("(no reply before this steer)".into());
                        }
                        let label = if *source == SteerSource::User {
                            "user"
                        } else {
                            "scheduler"
                        };
                        lines.push(format!("Steer from the {label}: {text}"));
                        after_reply = false;
                    }
                }
            }
        }
        if let Some(answer) = &node.answer {
            lines.push(format!("Answer {id}: {answer}"));
        } else if let Some(failure) = &node.failure {
            if failure.starts_with("stopped (") || failure.starts_with("failed (") {
                lines.push(format!("No answer {id}: {failure}."));
            } else {
                lines.push(format!("No answer {id}: failed ({failure})."));
            }
        } else if let Some(latest) = facts.and_then(|facts| facts.latest.as_ref()) {
            lines.push(format!("Latest call: {latest}"));
        }
        lines.join("\n")
    }
}
