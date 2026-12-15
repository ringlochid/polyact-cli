//! The owner transcript is authoritative. A reply can be shortened for display
//! only when both the scheduler's original and every appended answer agree
//! byte-for-byte with the snapshots for this process.

use super::PolyActNodeCell;
use std::collections::HashMap;
use std::ops::Range;

#[cfg(test)]
#[path = "replies_tests.rs"]
mod tests;

#[derive(Debug)]
pub(crate) struct Attachment {
    pub(crate) label: String,
    pub(crate) range: Range<usize>,
}

#[derive(Debug)]
pub(crate) struct Attachments {
    pub(crate) key: String,
    pub(crate) body: Box<crate::history_cell::AgentMarkdownCell>,
    pub(crate) answers: Vec<Attachment>,
}

pub(crate) fn candidate(source: &str) -> bool {
    source.match_indices("\n\n#").any(|(index, _)| {
        source
            .as_bytes()
            .get(index + 3)
            .is_some_and(u8::is_ascii_digit)
    })
}

fn to_user(label: &str) -> bool {
    let mut words = label
        .split(|c: char| c.is_ascii_whitespace() || matches!(c, ',' | ':'))
        .filter(|s| !s.is_empty());
    words.next().is_some_and(|s| s.eq_ignore_ascii_case("to"))
        && words.next().is_some_and(|s| s.eq_ignore_ascii_case("user"))
        && words.all(|s| {
            s.strip_prefix(['u', 'U', '#']).is_some_and(|digits| {
                !digits.is_empty() && digits.bytes().all(|b| b.is_ascii_digit())
            })
        })
}

// Use only an assistant reply in the scheduler trace. A mention in its input,
// a quoted tool result, or a prefix of a longer message is insufficient.
fn said(
    detail: &str,
    node: &str,
    original: &str,
    attached: &[&str],
    workers: &HashMap<&str, (&str, &str)>,
) -> bool {
    let mut reply = false;
    let mut fence = None;
    let mut offset = 0;
    for raw in detail.split_inclusive('\n') {
        offset += raw.len();
        let mut line = raw;
        if let Some(text) = raw.strip_prefix("Reply: ") {
            reply = true;
            fence = None;
            line = text;
        } else if raw.starts_with("Call ")
            || raw.starts_with("Output of ")
            || raw.starts_with("Steer from ")
        {
            reply = false;
        }
        if !reply {
            continue;
        }
        let trimmed = line.trim_start_matches(' ');
        if let Some(delimiter) = ["~~~", "```"].into_iter().find(|s| trimmed.starts_with(s)) {
            fence = match fence {
                Some(current) if current == delimiter => None,
                Some(current) => Some(current),
                None => Some(delimiter),
            };
            continue;
        }
        if fence.is_some() || line.len() - trimmed.len() > 3 {
            continue;
        }
        let Some((label, tail)) = trimmed.strip_prefix('[').and_then(|s| s.split_once(']')) else {
            continue;
        };
        if !to_user(label) {
            continue;
        }
        let body = detail[offset - tail.len()..].trim_start();
        if let Some(rest) = body.strip_prefix(original) {
            let tail = rest.trim_end();
            if tail.is_empty()
                || tail == format!("\n{node} is still running.")
                || [
                    "\n[internal]",
                    "\n[answer]",
                    "\n[judgement]",
                    "\n[intent]",
                    "\nCall ",
                    "\nReply: ",
                ]
                .iter()
                .any(|mark| tail.starts_with(mark))
            {
                // Old rolls named workers in prose. Current marks select the
                // attachments independently, even when the body quotes other IDs.
                let source = if label.contains('#') { label } else { original };
                let mut seen = std::collections::HashSet::new();
                if references(source)
                    .filter(|id| workers.contains_key(id) && seen.insert(*id))
                    .eq(attached.iter().copied())
                {
                    return true;
                }
            }
        }
    }
    false
}

fn references(text: &str) -> impl Iterator<Item = &str> {
    text.match_indices('#').filter_map(|(i, _)| {
        let digits = text[i + 1..].bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0).then(|| &text[i..i + digits + 1])
    })
}

pub(crate) fn identify<'a>(
    source: &str,
    rows: impl Iterator<Item = &'a PolyActNodeCell>,
) -> Option<(usize, Vec<Attachment>)> {
    let mut workers = HashMap::new();
    let mut schedulers = Vec::new();
    for row in rows {
        let node = &row.0.node;
        if let Some(worker) = node.thread.as_deref() {
            if let Some(answer) = node.answer.as_deref()
                && !answer.is_empty()
                && !worker.is_empty()
                && worker.bytes().all(|byte| byte.is_ascii_uppercase())
                && workers.insert(node.id.as_str(), (worker, answer)).is_some()
            {
                return None;
            }
        } else {
            schedulers.push(node);
        }
    }
    if workers.is_empty() || schedulers.is_empty() {
        return None;
    }
    // Anchor each candidate at a real answer boundary. Leave a bare "#1:\n..."
    // visible: collapsing the only text would leave no useful reply.
    for (end, _) in source.match_indices("\n\n#") {
        let body = &source[..end];
        let mut remaining = end;
        let mut answers = Vec::new();
        let mut attached = Vec::new();
        while let Some((id, tail)) = source[remaining..]
            .strip_prefix("\n\n")
            .and_then(|rest| rest.split_once(":\n"))
        {
            let Some(&(worker, answer)) = workers.get(id) else {
                break;
            };
            if !tail.starts_with(answer) {
                break;
            }
            attached.push(id);
            let start = source.len() - tail.len();
            remaining = start + answer.len();
            answers.push(Attachment {
                label: format!("{worker} {id}"),
                range: start..remaining,
            });
        }
        if remaining == source.len()
            && !answers.is_empty()
            && !body.trim().is_empty()
            && schedulers
                .iter()
                .rev()
                .any(|s| said(&s.detail, &s.id, body, &attached, &workers))
        {
            return Some((end, answers));
        }
    }
    None
}
