// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Text retained for one unified exec output stream and the bytes omitted by its collection cap.

use polyact_protocol::models::FunctionCallOutputBody;
use polyact_protocol::models::FunctionCallOutputContentItem;
use polyact_protocol::models::FunctionCallOutputPayload;
use polyact_protocol::models::ResponseInputItem;
use polyact_utils_head_tail_buffer::HeadTailBuffer;
use polyact_utils_head_tail_buffer::format_output_omission_marker;
use polyact_utils_output_truncation::TruncationPolicy;
use polyact_utils_output_truncation::approx_token_count;
use polyact_utils_output_truncation::formatted_truncate_text;
use polyact_utils_output_truncation::truncate_text;

/// Cumulative count from a separate stderr pipe. A terminal's
/// merged stream and text printed on stdout never populate this field.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct ShellStderr {
    pub(crate) bytes: usize,
}

impl ShellStderr {
    /// Keep the diagnostic in a dedicated host item, outside script output.
    /// Neither the raw command bytes nor the success/exit code are rewritten.
    pub(crate) fn annotate(
        &self,
        mut item: ResponseInputItem,
        exit: Option<i64>,
    ) -> ResponseInputItem {
        let output = match &mut item {
            ResponseInputItem::FunctionCallOutput { output, .. }
            | ResponseInputItem::CustomToolCallOutput { output, .. } => output,
            _ => return item,
        };
        let outcome = match exit {
            Some(code) => format!(
                "Outer shell exit {code}. This does not establish the status of each command."
            ),
            None => "No final shell exit code yet.".into(),
        };
        let text = format!(
            "Shell stderr: {} bytes\n{outcome} Stderr may include progress or warnings.",
            self.bytes
        );
        let mut body = match std::mem::replace(
            &mut output.body,
            FunctionCallOutputBody::Text(String::new()),
        ) {
            FunctionCallOutputBody::Text(text) => {
                vec![FunctionCallOutputContentItem::InputText { text }]
            }
            FunctionCallOutputBody::ContentItems(items) => items,
        };
        body.insert(0, FunctionCallOutputContentItem::InputText { text });
        output.body = FunctionCallOutputBody::ContentItems(body);
        item
    }

    /// Only inspect the separate header reserved by the native tool. Script
    /// text and stdout are subsequent content items and cannot supply a status.
    pub(crate) fn header<'a>(name: &str, output: &'a FunctionCallOutputPayload) -> Option<&'a str> {
        if !matches!(name, "exec" | "wait" | "exec_command" | "write_stdin") {
            return None;
        }
        let FunctionCallOutputBody::ContentItems(items) = &output.body else {
            return None;
        };
        let [FunctionCallOutputContentItem::InputText { text }, _, ..] = items.as_slice() else {
            return None;
        };
        let (line, _) = text.split_once('\n')?;
        let bytes = line
            .strip_prefix("Shell stderr: ")?
            .strip_suffix(" bytes")?
            .parse::<usize>()
            .ok()?;
        (bytes > 0).then_some(line)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CapturedStream {
    pub(crate) text: String,
    pub(crate) omitted_bytes: usize,
    pub(crate) stderr: Option<ShellStderr>,
}

impl From<&str> for CapturedStream {
    fn from(text: &str) -> Self {
        Self {
            text: text.to_string(),
            omitted_bytes: 0,
            stderr: None,
        }
    }
}

impl<const N: usize> From<&HeadTailBuffer<N>> for CapturedStream {
    fn from(buffer: &HeadTailBuffer<N>) -> Self {
        Self {
            text: String::from_utf8_lossy(&buffer.to_bytes_with_omission_marker()).into_owned(),
            omitted_bytes: buffer.omitted_bytes(),
            stderr: None,
        }
    }
}

impl CapturedStream {
    pub(crate) fn render(
        &self,
        policy: Option<TruncationPolicy>,
        original_tokens: Option<usize>,
    ) -> String {
        let truncated = match policy {
            Some(policy) if self.omitted_bytes == 0 => {
                return formatted_truncate_text(&self.text, policy);
            }
            Some(policy) => truncate_text(&self.text, policy),
            None if self.omitted_bytes == 0 => return self.text.clone(),
            None => self.text.clone(),
        };
        let marker = format_output_omission_marker(self.omitted_bytes);
        let notice = if truncated.contains(&marker) {
            String::new()
        } else {
            format!("{marker}\n")
        };
        if policy.is_none_or(|policy| self.text.len() <= policy.byte_budget()) {
            if notice.is_empty() {
                return truncated;
            }
            return format!("{notice}{truncated}");
        }
        let tokens = original_tokens.unwrap_or_else(|| approx_token_count(&self.text));
        format!("Warning: truncated output (original token count: {tokens})\n{notice}\n{truncated}")
    }
}
