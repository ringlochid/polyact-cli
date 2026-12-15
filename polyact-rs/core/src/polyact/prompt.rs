//! Stable role instructions and the scheduler's textual reply protocol.
//! Thread identity, workspace, log and current events belong in the rendered
//! context, never in the shared prefix. The model's phase is not a reply mark.

mod instructions;

use instructions::SCHEDULER;
use instructions::SHARED;
use instructions::THREAD;
pub(super) use instructions::scheduler_preferences;
use serde::Deserialize;
use serde::Serialize;

pub fn scheduler_prompt() -> String {
    format!(
        "You are the scheduler of PolyAct for this one wake. \
         One process has one scheduler and any number of threads. They share the log.\n\n\
         {SHARED}\n\n{SCHEDULER}"
    )
}

/// Only the scheduler addresses the user. The upstream CLI's tool and
/// progress instructions assume one agent is responsible for the whole task.
pub(super) fn scheduler_with_style(base: &str) -> String {
    let mut result = scheduler_prompt();
    if let Some((_, style)) = base.split_once("\n## Writing style\n")
        && let Some((style, _)) = style.split_once("\n## Intermediate commentary")
        && !style.trim().is_empty()
    {
        result.push_str("\n\nWriting to the user\n");
        result.push_str(style.trim());
    }
    result
}

/// Upgrade only the two protocol lines of a frozen scheduler prefix. Keep
/// role preferences, project instructions and the stored journal untouched.
pub(super) fn refresh_scheduler_protocol(text: &mut String) {
    if !text.starts_with("You are the scheduler of PolyAct") {
        return;
    }
    for start in [
        "- A thread at work needs nothing",
        "- Start each reply with",
    ] {
        let role = text
            .split_once("\n\nWriting to the user\n")
            .map_or(text.as_str(), |(role, _)| role);
        if let Some(old) = role
            .lines()
            .find(|line| line.starts_with(start) && line.contains("[answer]"))
            && let Some(new) = SCHEDULER.lines().find(|line| line.starts_with(start))
        {
            *text = text.replacen(old, new, 1);
        }
    }
}

// Limit the translation to known catalogue clauses. A custom base or project
// file may have similar section headings and must not be rewritten.
fn native_worker_instructions(base: &str) -> String {
    if !base.contains("## Intermediate commentary\n")
        || !base.contains("# Working with the user\n")
        || !base.contains("# When to ask for permission\n")
    {
        return base.to_string();
    }
    let mut result = String::new();
    let mut direct_communication = false;
    for line in base.split_inclusive('\n') {
        if line.starts_with('#') {
            direct_communication = matches!(
                line.trim(),
                "## Intermediate commentary" | "## Final answer" | "# Working with the user"
            );
        }
        if direct_communication {
            continue;
        }
        if line.starts_with(
            "The first time in a conversation that you decide to apply a skill, inform the user",
        ) {
            result.push_str("Mention any skill you use in a progress line for the scheduler.\n");
        } else if line.starts_with("As Codex, you are") {
            result.push_str(&line.replacen("As Codex,", "As PolyAct,", 1));
        } else if line.starts_with("You are Codex, an agent based on")
            || line.starts_with("You are PolyAct, an agent based on")
        {
            result.push_str("You are PolyAct. Your assignment is the question at the end of the shared context.\n");
        } else {
            result.push_str(line);
        }
    }
    result
}

pub fn thread_prompt(base: &str) -> String {
    let projected = native_worker_instructions(base);
    let base = projected.as_str();
    let mut text = String::new();
    // A remote model catalog can still supply the upstream self-introduction.
    // Never rewrite model names, examples, tool names or custom instructions.
    let introduction = base.trim_start();
    if let Some(rest) = introduction.strip_prefix("You are Codex")
        && (rest.is_empty() || rest.starts_with([',', '.', ' ', '\n', '\r']))
    {
        text.push_str(&base[..base.len() - introduction.len()]);
        text.push_str("You are PolyAct");
        text.push_str(rest);
    } else {
        text.push_str(base);
    }
    if !base.is_empty() {
        text.push_str("\n\n");
    }
    text.push_str(
        "You work inside PolyAct: one process with one scheduler and any number of threads. \
         They share the log. You are the thread addressed by the question. \
         Your row in the thread table is marked \"(you)\". \
         In this role your task is the scheduler's question, and your answer goes to the scheduler. \
         Completion and persistence apply within that question. The user's messages in the log provide context. \
         Permissions and approval requirements still apply. If you need a decision, tell the scheduler.\n\n",
    );
    text.push_str(SHARED);
    text.push_str("\n\n");
    text.push_str(THREAD);
    text
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ReplyMark {
    Judgement,
    Intent,
    ToUser,
    Answer,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Reply {
    pub mark: ReplyMark,
    pub text: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub answers: Vec<String>,
    /// Explicit worker IDs in the delivery mark. Prose is always literal.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub attachments: Vec<String>,
    /// The whole answer of this node is the primary reply. Only the
    /// scheduler's optional introduction is stored in `text`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub reuse: Option<String>,
}

impl Reply {
    fn new(mark: ReplyMark) -> Self {
        Self {
            mark,
            text: String::new(),
            answers: Vec::new(),
            attachments: Vec::new(),
            reuse: None,
        }
    }
}

/// Split at line-leading marks. The caller treats unmarked text as an intent
/// during the wake or as an answer in its last message.
#[cfg(test)]
pub fn parse_marked_replies(text: &str, unmarked: ReplyMark) -> Vec<Reply> {
    parse_scheduler_reply(text, unmarked).parts
}

#[derive(Default)]
pub(super) struct ParsedReply {
    pub parts: Vec<Reply>,
    pub marked: bool,
    pub public_mark: bool,
    pub unmarked_prefix: bool,
    pub misplaced_mark: bool,
}

// A misplaced internal delimiter must never become prose in a public
// message or in a confirmable draft. Fenced examples remain literal.
fn absolute_link(tail: &str) -> bool {
    tail.strip_prefix('(')
        .and_then(|dest| dest.split_once(')'))
        .is_some_and(|(dest, _)| {
            (dest.starts_with("https://") || dest.starts_with("http://"))
                && !dest.contains(char::is_whitespace)
        })
}

fn misplaced_mark(line: &str) -> bool {
    line.match_indices('[').any(|(at, _)| {
        // Only a short prefix can name a private delimiter. Avoid
        // quadratic scans of long Markdown lines with many brackets.
        let rest = &line[at + 1..];
        let rest = &rest[..rest.floor_char_boundary(rest.len().min(128))];
        let (label, tail) = rest.split_once(']').unwrap_or((rest, ""));
        if absolute_link(tail) || (line[..at].ends_with('`') && tail.starts_with('`')) {
            return false;
        }
        let label = label.trim_matches(mark_space).to_ascii_lowercase();
        let word = label
            .split(|c: char| !c.is_ascii_alphabetic())
            .next()
            .unwrap_or_default();
        matches!(
            word,
            "internal" | "answer" | "intent" | "judgment" | "judgement"
        ) || ["to user", "touser", "to_user", "to-user"]
            .iter()
            .any(|s| label.starts_with(s))
    })
}

pub(super) fn parse_scheduler_reply(text: &str, unmarked: ReplyMark) -> ParsedReply {
    let mut parsed = ParsedReply::default();
    let mut replies = Vec::new();
    let mut pending = Reply::new(unmarked);
    let mut start = 0;
    let mut offset = 0;
    let mut fence = None;
    let mut close = |mut reply: Reply, body: &str| {
        let body = body.trim_matches(mark_space);
        if !body.is_empty() || reply.reuse.is_some() {
            reply.text = body.to_owned();
            replies.push(reply);
        }
    };
    for line in text.split_inclusive('\n') {
        let visible = line.trim_start_matches('\u{feff}');
        // A list item ends at an outdented non-blank line, even if the
        // fenced example inside it had no explicit closing fence.
        if let Some((_, _, indent)) = fence
            && !visible.trim().is_empty()
            && visible.bytes().take_while(|b| *b == b' ').count() < indent
        {
            fence = None;
        }
        if let Some((delimiter, length, indent)) = fence {
            if let Some((ch, n, rest)) = visible.get(indent..).and_then(code_fence)
                && delimiter == ch
                && n >= length
                && rest.trim().is_empty()
            {
                fence = None;
            }
        } else if let Some((next, tail)) = marked_line(visible) {
            if !parsed.marked {
                parsed.unmarked_prefix = !text[..offset].trim_matches(mark_space).is_empty();
            }
            parsed.marked = true;
            parsed.public_mark |= next.mark == ReplyMark::ToUser;
            parsed.misplaced_mark |= misplaced_mark(tail);
            close(pending, &text[start..offset]);
            pending = next;
            start = offset + line.len() - tail.len();
            fence = opening_fence(tail.trim_start_matches([' ', '\t']));
        } else {
            parsed.misplaced_mark |= misplaced_mark(visible);
            fence = opening_fence(visible);
        }
        offset += line.len();
    }
    parsed.misplaced_mark |= fence.is_some();
    close(pending, &text[start..]);
    if !parsed.marked {
        parsed.unmarked_prefix = !replies.is_empty();
    }
    parsed.parts = replies;
    parsed
}

fn opening_fence(line: &str) -> Option<(u8, usize, usize)> {
    let mut rest = line;
    loop {
        if let Some((ch, n, _)) = code_fence(rest) {
            return Some((ch, n, line.len() - rest.len()));
        }
        let item = rest.trim_start_matches(' ');
        if rest.len() - item.len() > 3 {
            return None;
        }
        let marker = if let Some(tail) = item.strip_prefix(['-', '*', '+']) {
            tail
        } else {
            let digits = item.bytes().take_while(u8::is_ascii_digit).count();
            if !(1..=9).contains(&digits) {
                return None;
            }
            item[digits..].strip_prefix(['.', ')'])?
        };
        rest = marker.strip_prefix(' ')?;
    }
}

fn code_fence(line: &str) -> Option<(u8, usize, &str)> {
    let start = line.trim_start_matches(' ');
    let first = *start.as_bytes().first()?;
    if line.len() - start.len() > 3 || !matches!(first, b'`' | b'~') {
        return None;
    }
    let count = start.bytes().take_while(|&b| b == first).count();
    let rest = &start[count..];
    (count >= 3 && !(first == b'`' && rest.contains('`'))).then_some((first, count, rest))
}

/// Strip at most one leading control mark. Quoted examples inside a summary
/// are data, including any further apparent user-directed messages.
pub(super) fn summary_body(text: &str) -> &str {
    let text = text.trim_matches(mark_space);
    let first = text.split_inclusive('\n').next().unwrap_or_default();
    if let Some((_, tail)) = marked_line(first) {
        return text[first.len() - tail.len()..].trim_matches(mark_space);
    }
    text
}

// Match the whitespace accepted by the original JavaScript \s and trim().
fn mark_space(c: char) -> bool {
    c == '\u{feff}' || (c.is_whitespace() && c != '\u{85}')
}

fn marked_line(line: &str) -> Option<(Reply, &str)> {
    let unindented = line.trim_start_matches(' ');
    if line.len() - unindented.len() >= 4 || unindented.starts_with('\t') {
        return None;
    }
    let (label, tail) = line
        .trim_start_matches(mark_space)
        .strip_prefix('[')?
        .split_once(']')?;
    let label = label.trim_matches(mark_space).to_ascii_lowercase();
    if tail.starts_with('(') || tail.starts_with('[') {
        return None;
    }
    let reply = match label.as_str() {
        "judgement" | "judgment" => Reply::new(ReplyMark::Judgement),
        "intent" => Reply::new(ReplyMark::Intent),
        "internal" | "answer" => Reply::new(ReplyMark::Answer),
        other => {
            let mut reply = Reply::new(ReplyMark::ToUser);
            let word = other.strip_prefix("to")?;
            let word = word.strip_prefix([' ', '_', '-']).unwrap_or(word);
            let mut ids = word.strip_prefix("user")?;
            // Only a to-user mark can carry IDs. Any malformed suffix makes
            // the entire bracketed text part of the preceding reply.
            while !ids.is_empty() {
                let id = ids.trim_start_matches(|c| mark_space(c) || matches!(c, ',' | ':'));
                if id.len() == ids.len() {
                    return None;
                }
                // "use #N" is terminal and cannot be combined with
                // attachments. Nothing in the message body selects a node.
                if let Some(rest) = id.strip_prefix("use") {
                    let node = rest.trim_start_matches(mark_space);
                    let number = node.strip_prefix('#')?;
                    if rest.len() == node.len()
                        || number.is_empty()
                        || !number.bytes().all(|c| c.is_ascii_digit())
                        || !reply.attachments.is_empty()
                    {
                        return None;
                    }
                    reply.reuse = Some(node.to_owned());
                    break;
                }
                let digits = id.strip_prefix(['u', '#'])?;
                ids = digits.trim_start_matches(|c: char| c.is_ascii_digit());
                if ids.len() == digits.len() {
                    return None;
                }
                let item = id[..id.len() - ids.len()].to_owned();
                if item.starts_with('#') {
                    reply.attachments.push(item);
                } else {
                    reply.answers.push(item);
                }
            }
            reply
        }
    };
    Some((reply, tail))
}

#[cfg(test)]
mod tests;
