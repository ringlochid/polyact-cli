//! Summary requests are snapshots. Quotes and replaced IDs are fixed when the
//! event is queued, not when the scheduler eventually receives it.

use super::super::state::Event;
use super::super::state::Quote;
use super::super::state::View;
use super::Transcript;
use super::size;
use super::tokens;

const SECTIONS: &str = "Write it for a reader who has seen none of what it replaces, under these headings, each kept short:
Goal: what the user wants, in the user's terms.
Requirements: every requirement, constraint and preference of the user that still holds, in the user's words where the wording matters.
Done: each finished part, the node that holds its result, and how it was checked.
In progress: what each running node is about and why it was sent.
Open: what is left to do; what failed or was abandoned, and why.
Decisions: what was decided and why, by the user or by you.
Told to the user: use only [to user] deliveries and recorded previous deliveries. Internal notes, drafts and worker answers alone are not deliveries. Include open questions asked of the user.
Keep: exact file paths, names, commands and error texts that later work needs.
Write only what the log, the nodes in progress and the state table say. Leave out the plan, which is kept beside the log, and the user's messages quoted below, which stay with this node word for word.";

pub(super) fn event(view: &View, window: usize) -> Option<Event> {
    let start = view.summary.unwrap_or_default();
    if window == 0 || (view.summary.is_some() && view.log.len().saturating_sub(start) < 2) {
        return None;
    }
    let transcript = Transcript::new(view);
    let count = tokens(&transcript.log(view, 0, None));
    if count <= window / 3 {
        return None;
    }
    Some(Event::LogFull {
        tokens: count,
        window,
        nodes: view.log[start..].to_vec(),
        earlier: view.summary.map(|at| view.log[at].clone()),
        said: last_said(view, &transcript, window.saturating_mul(4) / 5),
    })
}

fn last_said(view: &View, transcript: &Transcript<'_>, mut left: usize) -> Vec<Quote> {
    let mut said = Vec::new();
    if left == 0 {
        return said;
    }
    // Keep the original one-fifth window for verbatim text. Many very short
    // messages can otherwise fill the entire next window with source labels
    // alone. Bound the labelled lines by the log's one-third threshold too.
    let mut labelled = left.saturating_mul(5) / 3;
    let mut take = |node: &str, id: Option<&str>, thread: Option<&str>, text: &str| {
        let length = text.len();
        let overhead = location(node, id, thread).len() + 5; // brackets, space, two newlines
        let cost = overhead.saturating_add(length.min(left));
        if !said.is_empty() && cost > labelled {
            return false;
        }
        labelled = labelled.saturating_sub(cost);
        let cut = length > left;
        let text = if cut {
            &text[..text.floor_char_boundary(left)]
        } else {
            text
        };
        said.push(Quote {
            node: node.to_owned(),
            id: id.map(str::to_owned),
            thread: thread.map(str::to_owned),
            text: text.to_owned(),
            cut,
        });
        left = left.saturating_sub(length);
        left > 0
    };
    // Include original messages even before the last summary. Summary quotes
    // are not new messages and must never be counted twice.
    'nodes: for id in view.log.iter().rev() {
        if let Some(wake) = view.wakes.get(id) {
            for event in wake.events.iter().rev() {
                if let Event::User { id: user, text } = event
                    && !take(id, Some(user), None, text)
                {
                    break 'nodes;
                }
            }
        } else if let Some(node) = view.nodes.get(id)
            && let Some(facts) = transcript.facts(id)
        {
            for text in facts.quotes().rev() {
                if !take(id, None, Some(&node.thread), text) {
                    break 'nodes;
                }
            }
        }
    }
    said.reverse();
    said
}

fn location(node: &str, id: Option<&str>, thread: Option<&str>) -> String {
    let mut label = match id {
        Some(id) => format!("{id}, {node}"),
        None => node.to_owned(),
    };
    if let Some(thread) = thread {
        label.push_str(&format!(", said to thread {thread}"));
    }
    label
}

pub(super) fn ranges(ids: &[String]) -> String {
    let mut ranges = Vec::new();
    for prefix in ['#', 'S'] {
        let mut numbers: Vec<_> = ids
            .iter()
            .filter_map(|id| id.strip_prefix(prefix)?.parse::<usize>().ok())
            .collect();
        numbers.sort_unstable();
        let mut numbers = numbers.into_iter().peekable();
        while let Some(first) = numbers.next() {
            let mut last = first;
            while numbers
                .next_if(|&n| last.checked_add(1) == Some(n))
                .is_some()
            {
                last += 1;
            }
            ranges.push(if first == last {
                format!("{prefix}{first}")
            } else {
                format!("{prefix}{first} to {prefix}{last}")
            });
        }
    }
    ranges.join(", ")
}

pub(super) fn text(event: &Event, question: bool) -> String {
    let Event::LogFull {
        tokens,
        window,
        nodes,
        earlier,
        said,
    } = event
    else {
        unreachable!("summary text requires LogFull")
    };
    let size = size(*tokens, *window);
    let ranges = ranges(nodes);
    let mut lines = Vec::new();
    if question {
        lines.push(format!("The log is full: it holds {size}, and every context starts with it. This wake does one thing: it writes the summary that takes the log's place. send, mark and update_plan are refused in it; whatever else is waiting comes with your next wake."));
        lines.push(format!("Your last message is the summary. Mark it [internal] and say nothing to the user. From now on every context starts with this node in place of {ranges}: your own wakes, new threads, and a thread that is asked again. Those nodes stay in the state table as rows marked compacted and can be mounted at any level, so point to them by id instead of copying them."));
        if let Some(earlier) = earlier {
            lines.push(format!("{earlier} is an earlier summary: carry over what still holds of it and bring it up to date."));
        }
        lines.push(SECTIONS.into());
    } else {
        lines.push(format!("The log had grown to {size}. This node's internal note is a summary that stands for {ranges} from here on; those nodes are rows marked compacted in the state table, and mount reads them."));
    }
    if !said.is_empty() {
        lines.push("The user's last messages, word for word, oldest first:".into());
    }
    for quote in said {
        let location = location(&quote.node, quote.id.as_deref(), quote.thread.as_deref());
        let mut line = format!("[{location}] {}", quote.text);
        if quote.cut {
            line.push_str(&format!(
                " [cut here; mount {} for the whole message]",
                quote.node
            ));
        }
        lines.push(line);
    }
    lines.join(if question { "\n\n" } else { "\n" })
}
