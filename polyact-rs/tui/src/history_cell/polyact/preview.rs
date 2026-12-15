//! The conversation view shows what happened in this node. Ctrl+T keeps the
//! original source, including the scheduler input, metrics and long outputs.
use super::PolyActNodeCell;
use super::sanitize_user_text;
use super::single_line;
use crate::history_cell::activity_preview::clipped_line;
use crate::markdown::render_markdown_for_viewport;
use polyact_protocol::protocol::PolyActActivity as Step;
use ratatui::style::Stylize;
use ratatui::text::Line;
use std::borrow::Cow;
use std::collections::HashSet;
use unicode_segmentation::UnicodeSegmentation;

const INPUT_PREVIEW_CHARS: usize = 120;

/// Clip only the label. The raw input stays in the journal for disclosure.
fn input_preview(text: &str) -> String {
    let mut preview = single_line(text);
    if let Some((end, _)) = preview.grapheme_indices(true).nth(INPUT_PREVIEW_CHARS) {
        preview.truncate(end);
        preview.push('…');
    }
    preview
}

struct ToolText<'a> {
    text: &'a str,
    preview: bool,
}

fn output_text<'a>(step: &'a Step, detail: &'a str) -> Option<ToolText<'a>> {
    let Step::Tool {
        result_range,
        output,
        ..
    } = step
    else {
        return None;
    };
    let body = result_range
        .and_then(|[start, end]| detail.get(start as usize..end as usize))
        .and_then(|text| text.split_once('\n'))
        .and_then(|(header, body)| {
            (header.starts_with("Output of ") && header.ends_with("):")).then_some(body)
        });
    let text = body.unwrap_or_else(|| {
        if tool_diagnostics(step).is_some() {
            // Reserved counters are rendered in the title, never in the
            // fallback output body when source ranges are unavailable.
            let preview = output
                .strip_prefix("Shell stderr: ")
                .and_then(|s| s.split_once('\n'))
                .map_or(output.as_str(), |(_, tail)| tail);
            preview.split_once('\n').map_or("", |(_, tail)| tail)
        } else {
            output
        }
    });
    (!text.trim().is_empty()).then_some(ToolText {
        text,
        preview: body.is_none(),
    })
}

fn output_title(output: &ToolText<'_>) -> String {
    let text = output.text;
    let count = text.lines().count();
    let noun = if count == 1 { "line" } else { "lines" };
    let warning = if text.lines().take(8).any(|s| {
        s.trim_start()
            .starts_with("Warning: truncated output (original token count:")
    }) {
        " · truncated at source"
    } else {
        ""
    };
    let kind = if output.preview { "Preview" } else { "Output" };
    format!("{kind} · {count} {noun}{warning}")
}

#[derive(Clone)]
pub(crate) struct NodeTools {
    pub id: String,
    pub depth: usize,
    pub label: String,
    pub after_lines: usize,
    pub output_step: Option<usize>,
}

#[derive(Default)]
pub(crate) struct Preview {
    pub lines: Vec<Line<'static>>,
    pub tools: Vec<NodeTools>,
}

impl Preview {
    fn question(&mut self, text: &str, width: u16) {
        self.lines.push(Line::default());
        self.lines
            .push(Line::from(vec!["› ".cyan(), "scheduler".bold().cyan()]));
        let line = Line::from(single_line(text));
        for row in
            crate::wrapping::word_wrap_line(&line, usize::from(width.saturating_sub(2).max(1)))
        {
            self.lines.push(Line::from(format!("  {row}")).cyan());
        }
    }

    // A control owns a path. Children retain their own open state when
    // a parent is collapsed, without a fixed number of disclosure levels.
    fn fold(&mut self, id: &str, depth: usize, title: String, expanded: &HashSet<String>) -> bool {
        let open = expanded.contains(id);
        let arrow = if open { "▾" } else { "▸" };
        self.tools.push(NodeTools {
            id: id.into(),
            depth,
            label: format!("{arrow} {title}"),
            after_lines: self.lines.len(),
            output_step: None,
        });
        open
    }

    fn tool(
        &mut self,
        step: &Step,
        detail: &str,
        id: &str,
        depth: usize,
        width: u16,
        expanded: &HashSet<String>,
        index: usize,
    ) {
        let Step::Tool {
            input_range,
            output,
            success,
            ..
        } = step
        else {
            return;
        };
        let input = input_range
            .and_then(|[start, end]| detail.get(start as usize..end as usize))
            .map(|raw| raw.splitn(3, ' ').nth(2).unwrap_or(raw))
            .filter(|raw| !raw.trim().is_empty());
        let mut title = tool_label(step);
        if matches!(step, Step::Tool { name, command: None, .. } if name == "exec")
            && !expanded.contains(id)
            && let Some(raw) = input
        {
            title.push_str(" · ");
            title.push_str(&input_preview(raw));
        }
        let open = self.fold(id, depth, title, expanded);
        let indent = " ".repeat((6 + 2 * depth).min(usize::from(width / 3)));
        if !open {
            if *success == Some(false)
                && let Some(error) = output.lines().find(|s| {
                    !s.trim().is_empty()
                        && !s.starts_with("Tool diagnostics: ")
                        && !s.starts_with("Shell stderr: ")
                })
            {
                let line = Line::from(format!("{indent}└ {}", single_line(error))).yellow();
                self.lines.push(clipped_line(line, width).line);
            }
            return;
        }
        if let Some(input) = input {
            let input_id = format!("{id}:in");
            let label = if expanded.contains(&input_id) {
                "Input".to_owned()
            } else {
                format!("Input · {}", input_preview(input))
            };
            if self.fold(&input_id, depth + 1, label, expanded) {
                let size = usize::from(width).saturating_sub(indent.len() + 2).max(1);
                for line in sanitize_user_text(Cow::Borrowed(input)).lines() {
                    let line = Line::from(line);
                    for row in crate::wrapping::word_wrap_line(&line, size) {
                        self.lines
                            .push(Line::from(format!("{indent}  {row}")).dim());
                    }
                }
            }
        }
        if let Some(text) = output_text(step, detail) {
            self.tools.push(NodeTools {
                id: format!("{id}:out"),
                depth: depth + 1,
                label: format!("↗ {}", output_title(&text)),
                after_lines: self.lines.len(),
                output_step: Some(index),
            });
        }
    }

    fn message(&mut self, text: &str, width: u16, answer_from: Option<&str>) {
        if text.trim().is_empty() {
            return;
        }
        self.lines.push(Line::default());
        if let Some(owner) = answer_from {
            let owner = single_line(owner);
            self.lines.push(if owner == "scheduler" {
                Line::from("• scheduler · Internal").dim()
            } else {
                Line::from(vec![
                    "• ".green(),
                    format!("{owner} · Answer").green().bold(),
                ])
            });
        }
        let clean = sanitize_user_text(Cow::Borrowed(text));
        for (index, line) in render_markdown_for_viewport(&clean, width.saturating_sub(2))
            .into_iter()
            .enumerate()
        {
            let mut row = line.line;
            let bullet = if index == 0 && answer_from.is_none() {
                "• "
            } else {
                "  "
            };
            row.spans.insert(0, bullet.dim());
            self.lines.push(row);
        }
    }

    fn note(&mut self, prefix: &str, text: &str, width: u16) {
        let line = Line::from(single_line(text));
        let available = usize::from(width)
            .saturating_sub(prefix.chars().count())
            .max(1);
        for (i, row) in crate::wrapping::word_wrap_line(&line, available)
            .into_iter()
            .enumerate()
        {
            let indent = if i == 0 {
                prefix.to_owned()
            } else {
                " ".repeat(prefix.chars().count())
            };
            self.lines.push(Line::from(format!("{indent}{row}")).dim());
        }
    }
}

fn tool_diagnostics(step: &Step) -> Option<[usize; 4]> {
    let Step::Tool { output, .. } = step else {
        return None;
    };
    let mut lines = output.lines();
    let first = lines.next()?;
    let header = if first.starts_with("Shell stderr: ") {
        lines.next()?
    } else {
        first
    };
    let mut values = header
        .strip_prefix("Tool diagnostics: ")?
        .split_whitespace();
    let fields = [
        values.next()?.parse().ok()?,
        values.next()?.parse().ok()?,
        values.next()?.parse().ok()?,
        values.next()?.parse().ok()?,
    ];
    values.next().is_none().then_some(fields)
}

// Only the runtime owns these steers. Matching other sources by text could
// hide a user's correction or a worker explaining a command failure.
fn harness_preview(text: &str) -> Option<&str> {
    if text == "Write your answer to the question now." {
        return None;
    }
    if text
        .starts_with("Your context window is almost full. Stop working and write your answer now,")
    {
        return Some("Context nearly full · wrapping up");
    }
    if text.starts_with("Background command ")
        && let Some((outcome, instruction)) = text.rsplit_once(". Use write_stdin in thread ")
        && instruction.ends_with(" to collect its output.")
    {
        let success = outcome.ends_with(" exited with code 0") && !outcome.contains(" failed: ");
        return (!success).then_some(outcome);
    }
    Some(text)
}

fn tool_group_label(calls: &[Step], count: usize) -> String {
    let mut failed = 0;
    let mut nested_errors = 0usize;
    let mut truncated = false;
    for step in calls {
        if matches!(
            step,
            Step::Tool {
                success: Some(false),
                ..
            }
        ) {
            failed += 1;
        }
        if let Some([_, errors, _, clipped]) = tool_diagnostics(step) {
            nested_errors = nested_errors.saturating_add(errors);
            truncated |= clipped > 0;
        }
    }
    let mut label = format!("{count} tool calls");
    if failed > 0 {
        label.push_str(&format!(" · {failed} failed"));
    }
    if nested_errors > 0 {
        let noun = if nested_errors == 1 {
            "error"
        } else {
            "errors"
        };
        label.push_str(&format!(" · {nested_errors} nested {noun}"));
    }
    if truncated {
        label.push_str(" · truncated");
    }
    label
}

fn tool_label(step: &Step) -> String {
    let Step::Tool {
        name,
        command,
        success,
        output,
        ..
    } = step
    else {
        return String::new();
    };
    let name = single_line(name);
    let target = match (name.as_str(), command.as_deref()) {
        (_, Some(cmd)) => input_preview(cmd),
        ("exec", None) => "script".into(),
        ("wait", _) => "background task".into(),
        ("web_search", _) => "web search".into(),
        ("apply_patch", _) => "patch".into(),
        _ => name.replace('_', " "),
    };
    let mut label = match success {
        Some(false) => format!("Failed · {target}"),
        None => target,
        Some(true) if command.is_some() || name == "exec" => format!("Ran {target}"),
        Some(true) if name == "web_search" => "Searched the web".into(),
        Some(true) if name == "apply_patch" => "Applied patch".into(),
        Some(true) if name == "wait" => "Waited for background work".into(),
        Some(true) => format!("Called {target}"),
    };
    // The host reserves this first preview line, escaping identical lines
    // from command output. A nonempty stderr does not imply a failing exit.
    if matches!(
        name.as_str(),
        "exec" | "wait" | "exec_command" | "write_stdin"
    ) && let Some(bytes) = output
        .lines()
        .next()
        .and_then(|line| line.strip_prefix("Shell stderr: "))
        .and_then(|value| value.strip_suffix(" bytes"))
        .filter(|value| value.bytes().all(|byte| byte.is_ascii_digit()))
        .and_then(|value| value.parse::<u64>().ok())
        .filter(|bytes| *bytes != 0)
    {
        label.push_str(&format!(" · stderr ({bytes} B)"));
    }
    if let Some([calls, errors, unspecified, clipped]) = tool_diagnostics(step) {
        if calls > 0 {
            label.push_str(&format!(
                " · {calls} MCP {}",
                if calls == 1 { "call" } else { "calls" }
            ));
        }
        if errors > 0 {
            label.push_str(&format!(
                " · {errors} {} failed",
                if errors == 1 { "request" } else { "requests" }
            ));
        }
        if unspecified > 0 {
            label.push_str(&format!(" · {unspecified} without status"));
        }
        if clipped > 0 {
            label.push_str(" · truncated");
        }
    }
    label
}

impl PolyActNodeCell {
    /// Resolve the index against the exact displayed node revision. Only pay
    /// for sanitizing and copying a large output when the reader opens it.
    pub(crate) fn tool_output(&self, index: usize) -> Option<(String, String)> {
        let node = &self.0.node;
        let step = node.activity.as_ref()?.get(index)?;
        let text = output_text(step, &node.detail)?;
        let owner = single_line(node.thread.as_deref().unwrap_or("scheduler"));
        let title = format!(
            "{owner} {} · {} · {}",
            single_line(&node.id),
            output_title(&text),
            tool_label(step)
        );
        Some((
            title,
            sanitize_user_text(Cow::Borrowed(text.text)).into_owned(),
        ))
    }

    pub(crate) fn preview(&self, width: u16, expanded: &HashSet<String>) -> Preview {
        let node = &self.0.node;
        let mut view = Preview::default();
        let steps = node.activity.as_deref().unwrap_or_default();
        if node.thread.is_some() && !node.question.trim().is_empty() {
            view.question(&node.question, width);
        }
        let mut i = 0;
        let mut plan = false;
        while i < steps.len() {
            match &steps[i] {
                Step::Message { text } => view.message(text, width, None),
                Step::Steer { source, text } if source == "harness" => {
                    if let Some(note) = harness_preview(text) {
                        view.note("    ↳ ", note, width);
                    }
                }
                Step::Steer { source, text } => {
                    view.lines.push(Line::default());
                    view.note(&format!("› {} · ", single_line(source)), text, width);
                }
                Step::Action { text } => {
                    if view.lines.is_empty() {
                        view.lines.push(Line::default());
                    }
                    view.note("    ↳ ", text, width);
                }
                Step::Plan { text, status } => {
                    if !plan {
                        view.lines.push(Line::default());
                        view.lines.push(Line::from(vec!["• ".dim(), "Plan".bold()]));
                        plan = true;
                    }
                    let marker = match status.as_str() {
                        "done" | "completed" => "  ✓ ",
                        "in_progress" => "  › ",
                        _ => "  ○ ",
                    };
                    view.note(marker, text, width);
                }
                Step::Tool { .. } => {
                    let start = i;
                    // An internal reminder doesn't split a group or count as a
                    // call. Keep original indices for disclosure and output.
                    let mut count = 0;
                    while let Some(step) = steps.get(i) {
                        match step {
                            Step::Tool { .. } => count += 1,
                            Step::Steer { source, text }
                                if source == "harness" && harness_preview(text).is_none() => {}
                            _ => break,
                        }
                        i += 1;
                    }
                    let calls = &steps[start..i];
                    let id = format!("polyact-tools:{}:{}:{start}", self.0.thread_id, node.id);
                    if view.lines.is_empty() {
                        view.lines.push(Line::default());
                    }
                    let grouped = count > 1;
                    if grouped && !view.fold(&id, 0, tool_group_label(calls, count), expanded) {
                        continue;
                    }
                    for (j, step) in calls.iter().enumerate() {
                        view.tool(
                            step,
                            &node.detail,
                            &format!("{id}:{j}"),
                            usize::from(grouped),
                            width,
                            expanded,
                            start + j,
                        );
                    }
                    continue;
                }
            }
            i += 1;
        }
        if node.activity.is_none() && node.thread.is_some() {
            // Servers predating structured previews still send arbitrary plain text.
            for line in node.detail.lines().take(3) {
                view.lines.push(
                    clipped_line(
                        Line::from(format!("    {}", single_line(line))).dim(),
                        width,
                    )
                    .line,
                );
            }
        }
        if let Some(answer) = &node.answer {
            view.message(
                answer,
                width,
                Some(node.thread.as_deref().unwrap_or("scheduler")),
            );
        }
        if let Some(reason) = &node.reason {
            view.note("  └ ", reason, width);
        }
        if view.lines.is_empty() && !node.question.trim().is_empty() {
            view.lines.push(Line::default());
            view.note("› ", &node.question, width);
        }
        view
    }
}
