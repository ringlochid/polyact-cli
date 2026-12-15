//! Keep Responses item types, IDs and calls intact. A shorter tool result is
//! still a result for the original call, never an unrelated user message.

use super::ThreadItem;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::FunctionCallOutputBody;
use polyact_protocol::models::FunctionCallOutputContentItem;
use polyact_protocol::models::FunctionCallOutputPayload;
use polyact_protocol::models::LocalShellAction;
use polyact_protocol::models::ResponseItem;
use polyact_protocol::models::ToolDiagnostics as Diagnostics;
use std::borrow::Cow;
use std::collections::HashMap;
use std::collections::HashSet;

mod activity;

// Read only the reserved code-mode status item for child counters. Never
// promote matching text printed by the script to a child error.
pub(in crate::polyact) fn diagnostics(
    result: &FunctionCallOutputPayload,
    recorded: Option<&Diagnostics>,
) -> Diagnostics {
    if let Some(info) = recorded {
        return *info;
    }
    // Older process journals and tools without native counters.
    let mut info = Diagnostics::default();
    let cut = "Warning: truncated output (original token count:";
    let FunctionCallOutputBody::ContentItems(items) = &result.body else {
        if let FunctionCallOutputBody::Text(text) = &result.body {
            info.truncated = text.starts_with(cut);
        }
        return info;
    };
    info.stderr = crate::unified_exec::output::ShellStderr::header("exec", result).is_some();
    let items = &items[usize::from(info.stderr)..];
    let Some(FunctionCallOutputContentItem::InputText { text }) = items.first() else {
        return info;
    };
    info.truncated = text.starts_with(cut);
    let Some((status, rest)) = text.split_once("\nWall time ") else {
        return info;
    };
    if !rest.ends_with("\nOutput:\n") || !status.contains("Script ") {
        return info;
    }
    if let Some(FunctionCallOutputContentItem::InputText { text }) = items.get(1) {
        info.truncated |= text.starts_with(cut);
    }
    for field in status.split(" · ") {
        if let Some(mcp) = field.strip_prefix("MCP ") {
            let mut numbers = mcp.split(", ").map(|s| {
                s.split_whitespace()
                    .next()
                    .and_then(|v| v.parse::<usize>().ok())
                    .unwrap_or_default()
            });
            info.mcp = numbers.next().unwrap_or_default();
            info.errors = info
                .errors
                .saturating_add(numbers.next().unwrap_or_default());
            info.unspecified = numbers.next().unwrap_or_default();
        } else if let Some(errors) = field.strip_prefix("nested tool errors: ") {
            info.errors = info
                .errors
                .saturating_add(errors.parse().unwrap_or_default());
        } else if field.starts_with("command outputs truncated: ") {
            info.truncated = true;
        }
    }
    info
}

pub(in crate::polyact) fn user_text(text: impl Into<String>) -> ResponseItem {
    ResponseItem::Message {
        id: None,
        encrypted_content: None,
        status: None,
        role: "user".into(),
        content: vec![ContentItem::InputText { text: text.into() }],
        phase: None,
        internal_chat_message_metadata_passthrough: None,
    }
}

pub(in crate::polyact) fn reply_text(item: &ResponseItem) -> Option<String> {
    let ResponseItem::Message { role, content, .. } = item else {
        return None;
    };
    if role != "assistant" {
        return None;
    }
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
    (!text.trim().is_empty()).then_some(text)
}

fn output(item: &ResponseItem) -> Option<&FunctionCallOutputPayload> {
    match item {
        ResponseItem::FunctionCallOutput { output, .. }
        | ResponseItem::CustomToolCallOutput { output, .. } => Some(output),
        _ => None,
    }
}

/// Responses serializes a tool output as just its body and generated IDs as
/// strings. Store the non-wire fields beside it, so replay knows failures too.
pub(super) mod stored {
    use polyact_protocol::ResponseItemId;
    use polyact_protocol::models::ResponseItem;
    use serde::Deserialize;
    use serde::Deserializer;
    use serde::Serialize;
    use serde::Serializer;

    pub(crate) fn serialize<S: Serializer>(
        item: &ResponseItem,
        serializer: S,
    ) -> Result<S::Ok, S::Error> {
        let success = super::output(item).and_then(|payload| payload.success);
        let generated = item.id().filter(|id| id.allocation().is_some());
        (item, success, generated).serialize(serializer)
    }

    pub(crate) fn deserialize<'de, D: Deserializer<'de>>(
        deserializer: D,
    ) -> Result<ResponseItem, D::Error> {
        let (mut item, success, generated) =
            <(ResponseItem, Option<bool>, Option<ResponseItemId>)>::deserialize(deserializer)?;
        if let Some(id) = generated {
            item.set_id(Some(id));
        }
        if let ResponseItem::FunctionCallOutput { output, .. }
        | ResponseItem::CustomToolCallOutput { output, .. } = &mut item
        {
            output.success = success;
        }
        Ok(item)
    }
}

// IDs can repeat in different nodes. Local shell results are function outputs,
// while freeform (e.g. patch) calls and tool search each have their own pairs.
#[derive(Debug, Clone, Copy, Hash, PartialEq, Eq)]
enum Family {
    Function,
    Custom,
    Search,
}

type Key<'a> = (&'a str, Family, &'a str);

fn call_key<'a>(node: &'a str, item: &'a ResponseItem) -> Option<Key<'a>> {
    match item {
        ResponseItem::FunctionCall { call_id, .. }
        | ResponseItem::LocalShellCall {
            call_id: Some(call_id),
            ..
        } => Some((node, Family::Function, call_id)),
        ResponseItem::CustomToolCall { call_id, .. } => Some((node, Family::Custom, call_id)),
        ResponseItem::ToolSearchCall {
            call_id: Some(call_id),
            execution,
            ..
        } if execution != "server" => Some((node, Family::Search, call_id)),
        _ => None,
    }
}

fn result_key<'a>(node: &'a str, item: &'a ResponseItem) -> Option<Key<'a>> {
    match item {
        ResponseItem::FunctionCallOutput {
            call_id: Some(call_id),
            ..
        } => Some((node, Family::Function, call_id)),
        ResponseItem::CustomToolCallOutput { call_id, .. } => Some((node, Family::Custom, call_id)),
        ResponseItem::ToolSearchOutput {
            call_id: Some(call_id),
            execution,
            ..
        } if execution != "server" => Some((node, Family::Search, call_id)),
        _ => None,
    }
}

pub(super) struct Call<'a> {
    pub(super) name: &'a str,
    pub(super) arguments: Cow<'a, str>,
}

impl Call<'_> {
    pub(super) fn description(&self) -> Option<String> {
        if self.name == "local_shell" {
            return first_line(&self.arguments);
        }
        let args: serde_json::Value = serde_json::from_str(&self.arguments).ok()?;
        let command = ["cmd", "command", "description"]
            .into_iter()
            .find_map(|field| args.get(field)?.as_str())?;
        first_line(command)
    }
}

fn first_line(text: &str) -> Option<String> {
    let line = text.lines().next()?.trim();
    (!line.is_empty()).then(|| line.chars().take(120).collect())
}

pub(super) fn call(item: &ResponseItem) -> Option<Call<'_>> {
    let (name, arguments): (&str, Cow<'_, str>) = match item {
        ResponseItem::FunctionCall {
            name, arguments, ..
        } => (name, Cow::Borrowed(arguments)),
        ResponseItem::CustomToolCall { name, input, .. } => (name, Cow::Borrowed(input)),
        ResponseItem::LocalShellCall {
            action: LocalShellAction::Exec(exec),
            ..
        } => ("local_shell", Cow::Owned(exec.command.join(" "))),
        ResponseItem::ToolSearchCall { arguments, .. } => {
            ("tool_search", Cow::Owned(arguments.to_string()))
        }
        ResponseItem::WebSearchCall { action, .. } => (
            "web_search",
            Cow::Owned(serde_json::to_string(action).ok()?),
        ),
        ResponseItem::ImageGenerationCall { revised_prompt, .. } => (
            "image_generation",
            Cow::Borrowed(revised_prompt.as_deref().unwrap_or_default()),
        ),
        _ => return None,
    };
    Some(Call { name, arguments })
}

/// Per running node, in issue order. Match the same client-side tool
/// families as mounts, including freeform exec and local shell results.
#[derive(Debug, Default, Clone)]
pub(in crate::polyact) struct PendingTools {
    open: indexmap::IndexMap<(Family, String), (String, Option<i64>)>,
}

impl PendingTools {
    pub(in crate::polyact) fn observe(
        &mut self,
        node: &str,
        item: &ResponseItem,
        at_ms: Option<i64>,
    ) {
        if let Some((_, family, id)) = result_key(node, item) {
            self.open.shift_remove(&(family, id.to_owned()));
        } else if let Some((_, family, id)) = call_key(node, item)
            && let Some(tool) = call(item)
        {
            let name = tool
                .name
                .split_whitespace()
                .next()
                .unwrap_or("tool")
                .chars()
                .take(64)
                .collect();
            self.open.insert((family, id.to_owned()), (name, at_ms));
        }
    }

    pub(in crate::polyact) fn oldest(&self) -> Option<(&str, Option<i64>, usize)> {
        let (_, (name, at_ms)) = self.open.first()?;
        Some((name, *at_ms, self.open.len()))
    }
}

#[derive(Default)]
pub(super) struct Calls<'a> {
    opened: HashMap<Key<'a>, &'a ResponseItem>,
    returned: HashSet<Key<'a>>,
}

impl<'a> Calls<'a> {
    pub(super) fn of(items: &'a [ThreadItem]) -> Self {
        let mut calls = Self::default();
        for entry in items {
            if let ThreadItem::Message { node, item, .. } = entry {
                if let Some(key) = call_key(node, item) {
                    calls.opened.insert(key, item);
                } else if let Some(key) = result_key(node, item) {
                    calls.returned.insert(key);
                }
            }
        }
        calls
    }

    pub(super) fn pending(&self, node: &str, item: &ResponseItem) -> bool {
        call_key(node, item).is_some_and(|key| !self.returned.contains(&key))
    }

    pub(super) fn project(
        &self,
        node: &str,
        item: &ResponseItem,
        file: Option<&str>,
        thread: &str,
        lowered: bool,
    ) -> Option<ResponseItem> {
        // A crashed node may have left an unmatched call. Keep it in the
        // transcript, not in a future request that requires a matching result.
        if self.pending(node, item)
            || result_key(node, item).is_some_and(|key| !self.opened.contains_key(&key))
        {
            return None;
        }
        if lowered && let Some(replacement) = self.placeholder(node, item, file, thread) {
            let mut masked = item.clone();
            if let ResponseItem::FunctionCallOutput { output, .. }
            | ResponseItem::CustomToolCallOutput { output, .. } = &mut masked
            {
                output.body = FunctionCallOutputBody::Text(replacement);
            }
            return Some(masked);
        }
        Some(item.clone())
    }

    fn label<'b>(&'b self, node: &'b str, item: &'b ResponseItem) -> (&'b str, Option<String>) {
        if let Some(call) = result_key(node, item)
            .and_then(|id| self.opened.get(&id).copied())
            .and_then(call)
        {
            return (call.name, call.description());
        }
        let name = match item {
            ResponseItem::FunctionCallOutput { name, .. }
            | ResponseItem::CustomToolCallOutput { name, .. } => name.as_deref(),
            _ => None,
        };
        (name.unwrap_or("tool"), None)
    }

    fn placeholder(
        &self,
        node: &str,
        item: &ResponseItem,
        file: Option<&str>,
        thread: &str,
    ) -> Option<String> {
        let result = output(item)?;
        let (name, description) = self.label(node, item);
        let description = description.map_or_else(String::new, |text| format!(" ({text})"));
        let text = plain_text(result);
        let location = file
            .filter(|_| !text.is_empty())
            .map_or_else(String::new, |path| format!("; recorded text in {path}"));
        let chars = text.encode_utf16().count();
        let status = status(result);
        let media = has_non_text(result);
        let omitted = if media {
            "; non-text content omitted"
        } else {
            ""
        };
        let placeholder = format!(
            "[output of {name}{description} omitted: {chars} characters, {status}; node {node} of thread {thread}{omitted}{location}]"
        );
        (media || chars > 3 * placeholder.encode_utf16().count()).then_some(placeholder)
    }

    pub(super) fn output_line(
        &self,
        node: &str,
        item: &ResponseItem,
        file: Option<&str>,
        thread: &str,
        level: u8,
    ) -> Option<String> {
        if let Some((full, masked)) = search_output(node, item, file, thread) {
            return Some(if level == 2 {
                masked.unwrap_or(full)
            } else {
                full
            });
        }
        let result = output(item)?;
        if level == 2
            && let Some(text) = self.placeholder(node, item, file, thread)
        {
            return Some(text);
        }
        let (name, _) = self.label(node, item);
        let omitted = if has_non_text(result) {
            "\n[Non-text content omitted.]"
        } else {
            ""
        };
        Some(format!(
            "Output of {name} ({}):\n{}{omitted}",
            status(result),
            plain_text(result)
        ))
    }
}

/// A Responses search result must retain its tool declarations for inference.
/// Only a textual mount may substitute an existing, readable output reference.
pub(in crate::polyact) fn search_output(
    node: &str,
    item: &ResponseItem,
    file: Option<&str>,
    thread: &str,
) -> Option<(String, Option<String>)> {
    let ResponseItem::ToolSearchOutput { status, tools, .. } = item else {
        return None;
    };
    let body = serde_json::to_string(tools).ok()?;
    let masked = file.and_then(|path| {
        let chars = body.encode_utf16().count();
        let placeholder = format!(
            "[output of tool_search omitted: {chars} characters, {status}; node {node} of thread {thread}; recorded text in {path}]"
        );
        (chars > 3 * placeholder.encode_utf16().count()).then_some(placeholder)
    });
    Some((format!("Output of tool_search ({status}):\n{body}"), masked))
}

fn has_non_text(output: &FunctionCallOutputPayload) -> bool {
    output.content_items().is_some_and(|parts| {
        parts
            .iter()
            .any(|part| !matches!(part, FunctionCallOutputContentItem::InputText { .. }))
    })
}

fn status(output: &FunctionCallOutputPayload) -> &'static str {
    match output.success {
        Some(true) => "succeeded",
        Some(false) => "failed",
        None => "status unknown",
    }
}

fn plain_text(output: &FunctionCallOutputPayload) -> Cow<'_, str> {
    match &output.body {
        FunctionCallOutputBody::Text(text) => Cow::Borrowed(text),
        FunctionCallOutputBody::ContentItems(_) => {
            Cow::Owned(output.body.to_text().unwrap_or_default())
        }
    }
}
