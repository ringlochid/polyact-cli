//! A small display projection, derived from the original items for live and
//! resumed nodes alike. The level-1 text remains available in the transcript.

use super::call;
use super::call_key;
use super::output;
use super::plain_text;
use super::reply_text;
use super::result_key;
use crate::polyact::context::ThreadContext;
use crate::polyact::context::ThreadItem;
use polyact_protocol::models::ResponseItem;
use polyact_protocol::protocol::PolyActActivity as Step;
use std::collections::HashMap;

impl ThreadContext {
    pub(in crate::polyact) fn display_activity(
        &self,
        id: &str,
        answer: Option<&str>,
    ) -> (String, Vec<Step>) {
        self.display_snapshot(id, answer, false)
    }

    pub(in crate::polyact) fn display_snapshot(
        &self,
        id: &str,
        answer: Option<&str>,
        finished: bool,
    ) -> (String, Vec<Step>) {
        let mut ranges = HashMap::new();
        let (detail, _) = self.render_process(id, 1, None, finished, |index, offset, line| {
            if let (Ok(start), Ok(end)) =
                (u32::try_from(offset), u32::try_from(offset + line.len()))
            {
                ranges.insert(index, [start, end]);
            }
        });
        let mut steps = Vec::new();
        let mut opened = HashMap::new();
        for (position, entry) in self.items.iter().enumerate() {
            if entry.node() != Some(id) {
                continue;
            }
            match entry {
                ThreadItem::Steer { source, text, .. } => steps.push(Step::Steer {
                    source: source.label().into(),
                    text: text.clone(),
                }),
                ThreadItem::Message {
                    item, diagnostics, ..
                } => {
                    if let Some(text) = reply_text(item) {
                        steps.push(Step::Message { text });
                    } else if let Some(tool) = call(item) {
                        if let Some(key) = call_key(id, item) {
                            opened.insert(key, steps.len());
                        }
                        let command = match tool.name {
                            "exec" => script_preview(&tool.arguments),
                            "exec_command" | "shell" | "local_shell" | "shell_command" => {
                                tool.description()
                            }
                            _ => None,
                        };
                        steps.push(Step::Tool {
                            name: tool.name.into(),
                            command,
                            success: None,
                            output: String::new(),
                            input_range: ranges.get(&position).copied(),
                            result_range: None,
                        });
                    } else if let Some(key) = result_key(id, item)
                        && let Some(index) = opened.remove(&key)
                        && let Some(Step::Tool {
                            name,
                            success,
                            output: preview,
                            result_range,
                            ..
                        }) = steps.get_mut(index)
                    {
                        *result_range = ranges.get(&position).copied();
                        if let Some(result) = output(item) {
                            *success = result.success;
                            *preview = output_preview(&plain_text(result));
                            if preview.starts_with("Tool diagnostics: ")
                                || preview.starts_with("Shell stderr: ")
                            {
                                preview.insert_str(0, "│ ");
                            }
                            let info = super::diagnostics(result, diagnostics.as_deref());
                            if info.mcp > 0 || info.errors > 0 || info.truncated {
                                preview.insert_str(
                                    0,
                                    &format!(
                                        "Tool diagnostics: {} {} {} {}\n",
                                        info.mcp,
                                        info.errors,
                                        info.unspecified,
                                        u8::from(info.truncated)
                                    ),
                                );
                            }
                            if let Some(line) =
                                crate::unified_exec::output::ShellStderr::header(name, result)
                            {
                                preview.insert_str(0, &format!("{line}\n"));
                            }
                        } else if let ResponseItem::ToolSearchOutput { status, .. } = item {
                            *success = match status.as_str() {
                                "completed" => Some(true),
                                "failed" => Some(false),
                                _ => None,
                            };
                        }
                    }
                }
                _ => {}
            }
        }
        if matches!(steps.last(), Some(Step::Message { text }) if Some(text.as_str()) == answer) {
            steps.pop();
        }
        (detail, steps)
    }
}

// Only preview a literal first command in the usual single-command wrapper.
// This is a display hint, never a command to execute or a source of exit status.
fn script_preview(script: &str) -> Option<String> {
    let prefix = script
        .trim_start()
        .strip_prefix("text(await tools.exec_command(")?;
    let args = prefix.trim_start().strip_prefix('{')?.trim_start();
    let value = args
        .strip_prefix("cmd")
        .or_else(|| args.strip_prefix("\"cmd\""))?
        .trim_start()
        .strip_prefix(':')?
        .trim_start();
    let quote = value.chars().next()?;
    if !matches!(quote, '"' | '\'' | '\u{60}') {
        return None;
    }
    let raw = &value[1..];
    let mut escaped = false;
    let mut command = String::new();
    for c in raw.chars().take(512) {
        if escaped {
            if c == 'n' || c == 'r' {
                break;
            }
            if c != quote && c != '\\' {
                command.push('\\');
            }
            command.push(c);
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote || c == '\n' || c == '\r' {
            break;
        } else {
            command.push(c);
        }
    }
    let command = command.trim();
    (!command.is_empty()).then(|| command.to_owned())
}

fn output_preview(text: &str) -> String {
    let body = if text.starts_with("Script failed\n") || text.starts_with("Script completed\n") {
        text.split_once("\nOutput:\n")
            .map_or(text, |(_, body)| body)
    } else {
        text
    };
    let body = body.trim();
    let body = body.strip_prefix("Script error:\n").unwrap_or(body);
    let mut preview = body
        .lines()
        .rev()
        .take(3)
        .map(|line| line.chars().take(384).collect::<String>())
        .collect::<Vec<_>>();
    preview.reverse();
    preview.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[test]
    fn host_diagnostics_are_distinct_from_script_text() {
        use polyact_protocol::models::FunctionCallOutputBody;
        use polyact_protocol::models::FunctionCallOutputContentItem;
        use polyact_protocol::models::FunctionCallOutputPayload;
        let result = FunctionCallOutputPayload {
            body: FunctionCallOutputBody::ContentItems(vec![
                FunctionCallOutputContentItem::InputText { text: "Script completed · MCP 4 calls, 1 failed, 2 without explicit status\nWall time 0.3 seconds\nOutput:\n".into() },
                FunctionCallOutputContentItem::InputText { text: "Warning: truncated output (original token count: 101)\nScript completed · MCP 9 calls, 9 failed".into() }
            ]),
            success: Some(true),
        };
        let info = super::super::diagnostics(&result, None);
        assert_eq!((info.mcp, info.errors, info.unspecified), (4, 1, 2));
        assert!(info.truncated);
    }

    #[test]
    fn preview_distinguishes_native_stderr_from_a_script_printing_the_same_words() {
        use crate::unified_exec::output::ShellStderr;
        use polyact_protocol::models::FunctionCallOutputBody;
        use polyact_protocol::models::FunctionCallOutputPayload;
        use polyact_protocol::models::ResponseInputItem;
        for observed in [false, true] {
            let mut context = ThreadContext::new("A".into());
            let call: ResponseItem = serde_json::from_value(serde_json::json!({
                "type":"function_call","name":"exec_command","arguments":"{}","call_id":"capture"
            }))
            .unwrap();
            let mut response = ResponseInputItem::FunctionCallOutput {
                call_id: "capture".into(),
                output: FunctionCallOutputPayload {
                    body: FunctionCallOutputBody::Text(
                        "Output:\nShell stderr: 123 bytes\nnormal\nend".into(),
                    ),
                    success: Some(true),
                },
            };
            if observed {
                response = ShellStderr { bytes: 9 }.annotate(response, Some(0));
            }
            for item in [call, response.into()] {
                context.append(ThreadItem::Message {
                    node: "#1".into(),
                    item,
                    output_file: None,
                    diagnostics: None,
                });
            }
            let (_, steps) = context.display_activity("#1", None);
            let [
                Step::Tool {
                    output, success, ..
                },
            ] = steps.as_slice()
            else {
                panic!("tool result expected")
            };
            assert_eq!(*success, Some(true));
            assert_eq!(output.starts_with("Shell stderr: 9 bytes\n"), observed);
            assert!(!output.starts_with("Shell stderr: 123 bytes"));
        }
    }

    #[test]
    fn literal_preview_never_executes_or_exposes_the_wrapper() {
        assert_eq!(
            script_preview("text(await tools.exec_command({cmd:'Get-PSDrive -PSProvider FileSystem',login:false}))").as_deref(),
            Some("Get-PSDrive -PSProvider FileSystem")
        );
        assert_eq!(script_preview("text(ALL_TOOLS.filter(t=>true))"), None);
        assert_eq!(
            script_preview("text(await tools.exec_command({cmd:computed}))"),
            None
        );
        assert_eq!(
            output_preview(
                "Script failed\nWall time: 0.2 seconds\nOutput:\n\nScript error:\nblocked"
            ),
            "blocked"
        );
    }
}
