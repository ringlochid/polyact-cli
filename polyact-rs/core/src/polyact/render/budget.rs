//! Keep the native byte estimate alongside a conservative admission check
//! that covers serialized tools, instructions and volatile inputs.
//! Tables are punctuation-heavy, so charge their separators explicitly.

use super::super::context::ThreadContext;
use super::super::context::ThreadItem;
use super::super::context::user_text;
use crate::client_common::Prompt;
use polyact_protocol::models::ResponseItem;
use serde::Serialize;
use std::collections::VecDeque;
use std::io;

pub(super) fn estimate(bytes: &[u8]) -> usize {
    bytes
        .len()
        .div_ceil(3)
        .saturating_add(bytes.iter().filter(|&&b| b == b'|').count())
}

#[derive(Clone, Copy, Default)]
struct Cost {
    conservative: usize,
    native: usize,
}

impl Cost {
    fn serialized<T: Serialize + ?Sized>(value: &T) -> io::Result<Self> {
        let json = serde_json::to_string(value).map_err(io::Error::other)?;
        Ok(Self {
            conservative: estimate(json.as_bytes()),
            native: super::tokens(&json),
        })
    }

    fn plus(self, other: Cost) -> Self {
        Self {
            conservative: self.conservative.saturating_add(other.conservative),
            native: self.native.saturating_add(other.native),
        }
    }
}

fn request_tokens(prompt: &Prompt) -> io::Result<Cost> {
    // Count the actual projected items after native dynamic instruction
    // insertion. Serialization includes message framing, IDs and escaping.
    Cost::serialized(&(
        &prompt.base_instructions.text,
        &prompt.tools,
        &prompt.output_schema,
        &prompt.input,
    ))
}

pub(in crate::polyact) struct SchedulerBudget {
    limit: usize,
    window: usize,
    // A byte boundary recorded during rendering, never a search for a
    // delimiter in user, tool, or model text.
    state_bytes: usize,
    smaller: VecDeque<String>,
    observed: usize,
    // Within this wake only. The boundary includes the full model reply,
    // including tool calls but not their subsequently delivered outputs.
    reported: Option<(usize, usize)>,
    overhead: Cost,
    attachments: Cost,
    pub(in crate::polyact) masked_before: usize,
}

impl SchedulerBudget {
    pub(super) fn new(window: usize, state_bytes: usize) -> Self {
        Self {
            limit: window.saturating_sub((window / 20).min(256)),
            window,
            state_bytes,
            smaller: VecDeque::new(),
            observed: 0,
            reported: None,
            overhead: Cost::default(),
            attachments: Cost::default(),
            masked_before: 0,
        }
    }

    /// Count the same visual estimate as native history, not the encoded
    /// bytes of the transfer. These parts are added after fitting the text.
    pub(in crate::polyact) fn set_attachments(
        &mut self,
        parts: &[polyact_protocol::models::ContentItem],
    ) -> io::Result<()> {
        use polyact_protocol::models::ContentItem;
        self.attachments = Cost::default();
        for part in parts {
            let cost = if let ContentItem::InputImage { image, detail } = part {
                let bytes = crate::context_manager::estimate_image_reference_bytes(image, *detail);
                let tokens =
                    polyact_utils_output_truncation::approx_tokens_from_byte_count_i64(bytes);
                let cost = usize::try_from(tokens)
                    .unwrap_or(usize::MAX)
                    .saturating_add(16);
                Cost {
                    conservative: cost,
                    native: cost,
                }
            } else {
                Cost::serialized(part)?
            };
            self.attachments = self.attachments.plus(cost);
        }
        Ok(())
    }

    pub(super) fn offer(&mut self, text: String) {
        if text.len() < self.smaller.back().map_or(self.state_bytes, String::len) {
            self.smaller.push_back(text);
        }
    }

    fn shorten(&mut self, question: &mut String) -> bool {
        let Some(text) = self.smaller.pop_front() else {
            return false;
        };
        question.replace_range(..self.state_bytes, &text);
        self.state_bytes = text.len();
        true
    }

    pub(super) fn fit_initial(&mut self, state: &mut String, fixed_bytes: usize) {
        if self.limit == 0 {
            return;
        }
        while estimate(state.as_bytes()).saturating_add(fixed_bytes.div_ceil(3)) > self.limit {
            if !self.shorten(state) {
                break;
            }
        }
    }

    pub(in crate::polyact) fn record_usage(
        &mut self,
        context: &ThreadContext,
        total: usize,
        includes_reasoning: bool,
    ) {
        self.reported = Some((
            context.items().len(),
            context.reported_size(total, includes_reasoning, self.masked_before),
        ));
    }

    /// Mount runs between requests. Reuse the latest system, tool and dynamic
    /// cost while accounting for tool replies added since that request.
    fn usage(&self, context: &ThreadContext) -> Cost {
        if let Some((boundary, total)) = self.reported
            && let Some(tail) = context.items().get(boundary..)
        {
            let native = tail
                .iter()
                .map(ThreadItem::added_tokens)
                .fold(total, usize::saturating_add);
            return Cost {
                conservative: native,
                native,
            };
        }
        let items = context.budget_projection(self.masked_before);
        let log = usize::from(matches!(
            context.items().first(),
            Some(ThreadItem::Log { .. })
        ));
        let body = Cost::serialized(&items[log..]).unwrap_or(Cost {
            conservative: usize::MAX,
            native: usize::MAX,
        });
        self.overhead.plus(body)
    }

    #[cfg(test)]
    pub(in crate::polyact) fn used(&self, context: &ThreadContext) -> usize {
        self.usage(context).conservative
    }

    pub(in crate::polyact) fn limit_mount(
        &self,
        context: &ThreadContext,
        text: String,
    ) -> (String, bool) {
        self.limit_tool_result(context, "mount", text)
    }

    pub(in crate::polyact) fn limit_read(&self, context: &ThreadContext, text: String) -> String {
        self.limit_tool_result(context, "read", text).0
    }

    fn limit_tool_result(
        &self,
        context: &ThreadContext,
        tool: &str,
        text: String,
    ) -> (String, bool) {
        let call_id = context.items().iter().rev().find_map(|item| match item {
            ThreadItem::Message {
                item: ResponseItem::FunctionCall { name, call_id, .. },
                ..
            } if name == tool => Some(call_id.as_str()),
            _ => None,
        });
        // usage() counts the call itself. Its ID appears again on the result,
        // together with the JSON wrapper and native metadata.
        let frame = Cost::serialized(&call_id).unwrap_or_default();
        let used = self.usage(context).plus(frame);
        const RESULT_FRAMING: usize = 96;
        let room = self.limit.saturating_sub(RESULT_FRAMING);
        let available = room.saturating_sub(used.conservative);
        // A table or a literal block of pipes may already exceed the byte
        // heuristic. In that case use the same fallback as request admission.
        let fallback = available < 8 && room.saturating_sub(used.native) > available;
        let remaining = if fallback {
            room.saturating_sub(used.native)
        } else {
            available
        };
        let (units, tokens, notice) = if tool == "mount" {
            (
                self.window.saturating_mul(8) / 5,
                remaining.min(self.window.saturating_mul(2) / 5),
                ThreadContext::MOUNT_CUT,
            )
        } else {
            (
                usize::MAX,
                remaining,
                "\n[cut here: read fewer lines or change the offset.]",
            )
        };
        ThreadContext::fit_tool_text(text, units, notice, |value| {
            Cost::serialized(value).is_ok_and(|cost| {
                if fallback {
                    cost.native <= tokens
                } else {
                    cost.conservative <= tokens
                }
            })
        })
    }
}

/// A wake only moves to shorter projections. The project/log prefix, the
/// original event batch, and every tool call ID remain stable across retries.
pub(in crate::polyact) fn fit_scheduler(
    prompt: &mut Prompt,
    context: &mut ThreadContext,
    budget: &mut SchedulerBudget,
    question_at: usize,
    auto_compact_limit: usize,
) -> io::Result<()> {
    // The next projected request may have new tools, dynamic instructions,
    // shortened history, or changed attachments. Re-admit the actual projection.
    budget.reported = None;
    let mut used = request_tokens(prompt)?.plus(budget.attachments);
    // A model's compaction setting is a signal to reduce optional context,
    // never a reason to reject an otherwise valid user message.
    let soft_limit = if auto_compact_limit > 1 {
        budget.limit.min(auto_compact_limit)
    } else {
        budget.limit
    };
    while used.conservative > soft_limit {
        let question = context
            .scheduler_question()
            .ok_or_else(|| io::Error::other("missing scheduler event message"))?;
        if budget.shorten(question) {
            *prompt
                .input
                .get_mut(question_at)
                .ok_or_else(|| io::Error::other("missing scheduler question slot"))? =
                user_text(question.clone());
        } else if budget.observed > budget.masked_before && budget.observed < context.items().len()
        {
            // Lower only earlier batches after seeing their results. Never hide
            // the fresh result that triggered this continuation.
            budget.masked_before = budget.observed;
            let log_end = usize::from(matches!(
                context.items().first(),
                Some(ThreadItem::Log { .. })
            ));
            let projection = context.scheduler_projection(budget.masked_before);
            prompt.input.truncate(question_at);
            prompt.input.extend(projection.into_iter().skip(log_end));
        } else {
            if used.conservative <= budget.limit || used.native <= budget.limit {
                break;
            }
            // Sending an incomplete event batch could commit invisible effects.
            // Refuse before sampling and let the existing journal retain it.
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                format!(
                    "Scheduler input still needs about {} tokens after shortening; {} available. Pending events were retained. Increase the smaller context window of the scheduler and worker roles before retrying.",
                    used.native, budget.limit
                ),
            ));
        }
        used = request_tokens(prompt)?.plus(budget.attachments);
    }
    // Input consists of native prefix + optional log + dynamic items + the
    // scheduler question and replies. The prefix, log and dynamic items stay
    // fixed between this request and the next mount.
    let input = prompt
        .input
        .get(question_at..)
        .ok_or_else(|| io::Error::other("missing scheduler question slot"))?;
    let suffix = Cost::serialized(input)?;
    budget.overhead = Cost {
        conservative: used.conservative.saturating_sub(suffix.conservative),
        native: used.native.saturating_sub(suffix.native),
    };
    budget.observed = context.items().len();
    Ok(())
}
