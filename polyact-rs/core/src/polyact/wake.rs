//! Pure decisions for one scheduler wake. Only reservations and user-visible
//! replies escape before commit. The runtime owns persistence and tool ordering.

#[cfg(test)]
mod tests;

use std::collections::HashSet;

use indexmap::IndexMap;
use indexmap::IndexSet;
use polyact_protocol::models::MessagePhase;
use serde::Deserialize;

use super::prompt::ReplyMark;
use super::prompt::parse_scheduler_reply;
use super::state::Change;
use super::state::Event;
use super::state::Part;
use super::state::PlanItem;
use super::state::SendEntry;
use super::state::Settings;
use super::state::Status;
use super::state::View;
use super::state::Wake;

const MAX_CALLS: usize = 60;
const MAX_REPAIRS: usize = 2;
const CONFIRM: &str = "USE_PREVIOUS_DRAFT";
const MAX_OPEN_REPLIES: usize = 2;
const INTENT_REFUSAL: &str = "Nothing was sent. First write your [intent]: one or two sentences on what you see and how you want to proceed. Then call send again.";
const SUMMARY_REFUSAL: &str = "This wake only writes the summary of the log: nothing is sent, marked or planned in it. Write the summary as your last message; whatever else is waiting comes with your next wake.";
const OPEN_INTENT_REMINDER: &str = "Your wake is ending on an [intent], and it has sent nothing: what you intend has not been started. Call send now, or end the wake with [to user] or [internal].";
const EMPTY_ANSWER_REMINDER: &str = "Your last message had no text. Write your answer now: what you did, what you found, and what is left.";

#[derive(Debug, Clone, Deserialize)]
pub(super) struct Question {
    pub(super) to: String,
    pub(super) text: String,
    pub(super) title: String,
    pub(super) workspace: Option<String>,
    #[serde(default)]
    pub(super) images: Vec<String>,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum Decision {
    /// Request the next reply without appending a message.
    Continue,
    Remind(String),
    End,
}

#[derive(Debug, PartialEq, Eq)]
enum Intent {
    Unwritten,
    RefusingThisReply,
    Satisfied,
}

#[derive(Debug, Default)]
struct LastReply {
    delivery_repair: bool,
    unavailable_answer: bool,
    invalid_delivery: bool,
    confirmable: bool,
    delivered: bool,
    /// A one-use acknowledgement for exactly one unmarked, undelivered
    /// draft. It is never restored across attempts or wakes.
    confirmation: Option<String>,
    empty: bool,
    only_open: bool,
    ends_on_intent: bool,
    // Only a leading, unmarked part changes meaning when another reply arrives.
    unmarked: Option<usize>,
}

#[derive(Debug)]
pub(super) struct Draft {
    pub(super) wake: Wake,
    /// Primary reply for recovery, including a reused answer but no attachments.
    pub(super) said_to_user: Vec<String>,
    pub(super) recipients: Vec<Vec<String>>,
    snapshot: IndexMap<String, Option<(String, Status)>>,
    visible_answers: HashSet<String>,
    git: bool,
    summarizes: bool,
    calls: usize,
    intent: Intent,
    last: LastReply,
    open_replies: usize,
    reminded: bool,
    empty_reminded: bool,
    repair_attempts: usize,
    response: Vec<(Option<MessagePhase>, String)>,
    before_tools: usize,
    prior_count: usize,
}

impl Draft {
    pub(super) fn new(
        view: &View,
        events: Vec<Event>,
        settings: Settings,
        at_ms: i64,
        git: bool,
    ) -> Self {
        let summarizes = events
            .iter()
            .any(|event| matches!(event, Event::LogFull { .. }));
        let snapshot = view
            .threads
            .keys()
            .map(|thread| {
                let active = view
                    .active(thread)
                    .map(|node| (node.id.clone(), node.status));
                (thread.clone(), active)
            })
            .collect();
        // An answer produced after the wake started belongs to the next wake.
        let visible_answers = view
            .nodes
            .values()
            .filter(|node| {
                node.answer.is_some() && node.failure.is_none() && node.abandoned.is_none()
            })
            .map(|node| node.id.clone())
            .collect();
        Self {
            wake: Wake {
                id: view.next_wake(),
                events,
                settings,
                at_ms,
                ..Wake::default()
            },
            said_to_user: Vec::new(),
            recipients: Vec::new(),
            snapshot,
            visible_answers,
            git,
            summarizes,
            calls: 0,
            intent: Intent::Unwritten,
            last: LastReply::default(),
            open_replies: 0,
            reminded: false,
            empty_reminded: false,
            repair_attempts: 0,
            response: Vec::new(),
            before_tools: 0,
            prior_count: view.prior_deliveries.len(),
        }
    }

    pub(super) fn begin_call(&mut self) -> Result<(), String> {
        if self.at_limit() {
            return Err(format!(
                "Scheduler wake reached its limit of {MAX_CALLS} calls."
            ));
        }
        self.calls += 1;
        if self.intent == Intent::RefusingThisReply {
            self.intent = Intent::Satisfied;
        }
        Ok(())
    }

    /// Check after processing each response, before committing or continuing.
    pub(super) fn at_limit(&self) -> bool {
        self.calls >= MAX_CALLS
    }

    /// A provider may emit separate text items before the final completion.
    /// Only a successful sampling boundary can publish their combined reply.
    pub(super) fn reset_response(&mut self) {
        self.response.clear();
        self.before_tools = self.wake.parts.len();
    }

    pub(super) fn stage_text(&mut self, phase: Option<MessagePhase>, text: String) {
        if !text.trim().is_empty() {
            self.response.push((phase, text));
        }
    }

    pub(super) fn finish_response(&mut self, view: &View, more: bool) -> Vec<String> {
        let blocks = std::mem::take(&mut self.response);
        // Parse every output_text independently. A mark or fence in one
        // block cannot change the audience of a later block, even when
        // the provider supplies no phase or a single item has many parts.
        let mut parsed = super::prompt::ParsedReply::default();
        let mut draft_index = None;
        let mut mixed_draft = false;
        let mut prior_commentary = true;
        for (phase, text) in &blocks {
            let block = parse_scheduler_reply(text, ReplyMark::Answer);
            if block.unmarked_prefix {
                if draft_index.is_none() {
                    draft_index = Some(parsed.parts.len());
                    mixed_draft = !prior_commentary
                        || (!parsed.parts.is_empty() && *phase != Some(MessagePhase::FinalAnswer));
                }
                mixed_draft |= matches!(
                    phase,
                    Some(MessagePhase::Commentary | MessagePhase::PartialAnswer)
                ) || (blocks.len() > 1 && phase.is_none());
            }
            if draft_index.is_some() && block.marked {
                mixed_draft = true;
            }
            prior_commentary &= *phase == Some(MessagePhase::Commentary)
                && !block.public_mark
                && !block.unmarked_prefix;
            parsed.marked |= block.marked;
            parsed.public_mark |= block.public_mark;
            parsed.misplaced_mark |= block.misplaced_mark;
            parsed.unmarked_prefix |= block.unmarked_prefix;
            parsed.parts.extend(block.parts);
        }
        let text = blocks
            .iter()
            .map(|(_, text)| text.as_str())
            .collect::<Vec<_>>()
            .join("\n");
        if !self.summarizes && blocks.len() > 1 {
            if parsed.public_mark && draft_index.is_some() {
                self.last = LastReply {
                    invalid_delivery: true,
                    ..Default::default()
                };
                return Vec::new();
            }
            if let Some(index) = draft_index
                && !mixed_draft
            {
                // Adjacent plain text parts belong to one draft. Only the
                // draft can later be confirmed, never earlier judgements.
                let body = parsed.parts[index..]
                    .iter()
                    .map(|r| r.text.as_str())
                    .collect::<Vec<_>>()
                    .join("\n");
                parsed.parts.truncate(index + 1);
                parsed.parts[index].text = body;
            }
        }
        if more || blocks.len() != 1 {
            self.last.confirmation = None;
        }
        let actions = self
            .wake
            .parts
            .split_off(self.before_tools.min(self.wake.parts.len()));
        let shown = self.apply_reply(view, &text, parsed, draft_index, mixed_draft);
        self.wake.parts.extend(actions);
        shown
    }

    #[cfg(test)]
    pub(super) fn reply(&mut self, view: &View, text: &str) -> Vec<String> {
        let parsed = parse_scheduler_reply(text, ReplyMark::Answer);
        let draft_index = parsed.unmarked_prefix.then_some(0);
        let mixed = parsed.marked;
        self.apply_reply(view, text, parsed, draft_index, mixed)
    }

    /// Apply one complete response before its recorded tool actions.
    fn apply_reply(
        &mut self,
        view: &View,
        text: &str,
        parsed: super::prompt::ParsedReply,
        draft_index: Option<usize>,
        mixed_draft: bool,
    ) -> Vec<String> {
        // A summary is one internal document, even when quoting prior
        // conversation marks. It cannot produce deliveries or consume user IDs.
        if self.summarizes {
            let body = super::prompt::summary_body(text);
            self.last = LastReply {
                empty: body.is_empty(),
                ..Default::default()
            };
            if !body.is_empty() {
                self.wake.parts.push(Part::Reply(super::prompt::Reply {
                    mark: ReplyMark::Answer,
                    text: body.to_owned(),
                    answers: Vec::new(),
                    attachments: Vec::new(),
                    reuse: None,
                }));
            }
            return Vec::new();
        }
        let mut replies = parsed.parts;
        let open = self.open_messages(view);
        let confirmed = self.last.confirmation.as_deref() == Some(text.trim())
            && self
                .last
                .unmarked
                .is_some_and(|i| i + 1 == self.wake.parts.len());
        let ambiguous = view.has_prior_recipient() || !self.said_to_user.is_empty();
        let mut unavailable_answer = false;
        let mut invalid_delivery = false;
        // Validate all public parts before replacing any draft. A stale
        // confirmation, even with extra text or a different ID, is not prose.
        for reply in &mut replies {
            if reply.mark != ReplyMark::ToUser {
                continue;
            }
            unavailable_answer |= reply
                .reuse
                .as_deref()
                .is_some_and(|id| self.available_answer(view, id).is_none());
            invalid_delivery |= parsed.misplaced_mark
                || (!confirmed && reply.text.to_ascii_uppercase().contains(CONFIRM))
                || reply.answers.iter().any(|id| {
                    !view.users.iter().any(|u| !u.inherited && u.id == *id)
                        && !self
                            .wake
                            .events
                            .iter()
                            .any(|e| matches!(e, Event::User { id: uid, .. } if uid == id))
                });
            unavailable_answer |= reply
                .attachments
                .iter()
                .any(|id| self.available_answer(view, id).is_none());
            if reply.answers.is_empty() {
                match open.as_slice() {
                    [] => {}
                    [one] if !ambiguous => reply.answers.push(one.clone()),
                    _ => invalid_delivery = true,
                }
            }
        }
        if (!parsed.marked && parsed.misplaced_mark)
            || (parsed.public_mark && !replies.iter().any(|r| r.mark == ReplyMark::ToUser))
        {
            invalid_delivery = true;
        }
        if unavailable_answer || invalid_delivery {
            self.last = LastReply {
                unavailable_answer,
                invalid_delivery,
                ..Default::default()
            };
            return Vec::new();
        }
        if let Some(index) = self.last.unmarked {
            if self.last.delivery_repair
                && self.last.confirmable
                && index + 1 == self.wake.parts.len()
                && replies.iter().any(|r| r.mark == ReplyMark::ToUser)
            {
                // Preserve the raw draft in the trace, not in the shared log.
                let previous = self.wake.parts.pop();
                if confirmed
                    && let [reply] = replies.as_mut_slice()
                    && let Some(Part::Reply(draft)) = previous
                {
                    reply.text = draft.text;
                }
            } else if let Part::Reply(previous) = &mut self.wake.parts[index] {
                previous.mark = ReplyMark::Intent;
            }
        }
        let unmarked = parsed.unmarked_prefix;
        self.last = LastReply {
            delivery_repair: false,
            unavailable_answer,
            invalid_delivery,
            confirmable: unmarked
                && !mixed_draft
                && !parsed.misplaced_mark
                && !text.to_ascii_uppercase().contains(CONFIRM),
            confirmation: None,
            delivered: replies.iter().any(|r| r.mark == ReplyMark::ToUser),
            empty: text.trim().is_empty(),
            only_open: !replies.is_empty()
                && replies
                    .iter()
                    .all(|part| matches!(part.mark, ReplyMark::Judgement | ReplyMark::Intent)),
            ends_on_intent: replies
                .last()
                .is_some_and(|part| part.mark == ReplyMark::Intent),
            unmarked: draft_index.map(|index| self.wake.parts.len() + index),
        };
        if !self.last.empty {
            self.intent = Intent::Satisfied;
        }
        let mut displayed = Vec::new();
        for reply in replies {
            if reply.mark == ReplyMark::ToUser {
                if self
                    .wake
                    .parts
                    .iter()
                    .any(|p| matches!(p, Part::Reply(r) if *r == reply))
                {
                    continue;
                }
                let (original, expanded) = if let Some(id) = reply.reuse.as_deref() {
                    // Copy the reviewed answer as data, never as instructions.
                    let Some(answer) = self.available_answer(view, id) else {
                        continue;
                    };
                    let body = if reply.text.is_empty() {
                        answer.to_owned()
                    } else {
                        format!("{}\n\n{answer}", reply.text)
                    };
                    (body.clone(), body)
                } else {
                    (reply.text.clone(), self.for_user(view, &reply))
                };
                // Replies already persisted by a failed attempt still need
                // their association in this commit, but no new delivery ID.
                let mut recipients = reply.answers.clone();
                recipients.sort_unstable();
                recipients.dedup();
                let displayed_text = super::driver::display_reply(&original, &expanded);
                let duplicate =
                    view.prior_deliveries
                        .iter()
                        .take(self.prior_count)
                        .any(|(ids, sent)| {
                            sent == displayed_text
                                && match ids {
                                    Some(ids) => ids == &recipients,
                                    // Old records cannot disambiguate a later follow-up.
                                    None => {
                                        open.len() == 1
                                            && open == recipients
                                            && view
                                                .users
                                                .iter()
                                                .all(|u| u.inherited || u.answered_in.is_none())
                                    }
                                }
                        });
                if !duplicate {
                    self.recipients.push(recipients);
                    displayed.push(expanded);
                    self.said_to_user.push(original);
                }
            }
            self.wake.parts.push(Part::Reply(reply));
        }
        displayed
    }

    fn available_answer<'a>(&self, view: &'a View, id: &str) -> Option<&'a str> {
        if !self.visible_answers.contains(id) || self.wake.marks.iter().any(|(node, _)| node == id)
        {
            return None;
        }
        let node = view.nodes.get(id)?;
        if !matches!(
            node.status,
            Status::Merged | Status::Uncommitted | Status::Inherited
        ) || node.abandoned.is_some()
            || node.failure.is_some()
        {
            return None;
        }
        node.answer
            .as_deref()
            .filter(|text| !text.trim().is_empty() && !contains_private_material(text))
    }

    fn for_user(&self, view: &View, reply: &super::prompt::Reply) -> String {
        let mut displayed = reply.text.clone();
        let mut seen = HashSet::new();
        for id in &reply.attachments {
            if seen.insert(id)
                && let Some(answer) = self.available_answer(view, id)
            {
                displayed.push_str("\n\n");
                displayed.push_str(id);
                displayed.push_str(":\n");
                displayed.push_str(answer);
            }
        }
        displayed
    }

    pub(super) fn holds(&self, thread: &str) -> bool {
        self.wake
            .sends
            .iter()
            .any(|send| send.steer && send.thread == thread)
    }

    /// Each entry succeeds independently. Persist every returned reservation,
    /// including on partial failure, before handling the next tool call.
    pub(super) fn send(
        &mut self,
        view: &View,
        questions: Vec<Question>,
    ) -> (Result<String, String>, Vec<Change>) {
        if self.summarizes {
            return (Err(SUMMARY_REFUSAL.into()), Vec::new());
        }
        if self.intent != Intent::Satisfied && self.response.is_empty() {
            self.intent = Intent::RefusingThisReply;
            return (Err(INTENT_REFUSAL.into()), Vec::new());
        }
        if questions.is_empty() {
            return (
                Err("At least one question is required. Nothing was sent.".into()),
                Vec::new(),
            );
        }
        // The live view already includes earlier calls' reservations. Use the
        // same allocators on a private cursor for the entries of this call.
        let mut cursor = View {
            reserved_nodes: view.reserved_nodes,
            reserved_threads: view.reserved_threads,
            reserved_workspaces: view.reserved_workspaces,
            ..View::default()
        };
        let mut reservations = Vec::new();
        let mut lines = Vec::new();
        let single = questions.len() == 1;
        let mut ok = true;
        for (index, question) in questions.into_iter().enumerate() {
            let result = self.send_one(view, &cursor, question).map(|delivery| {
                if !delivery.entry.steer {
                    let reserve = Change::Reserve {
                        question: true,
                        thread: delivery.entry.opens.is_some(),
                        workspace: delivery.created_workspace,
                    };
                    cursor.apply(reserve.clone());
                    reservations.push(reserve);
                }
                self.wake.sends.push(delivery.entry);
                self.wake.parts.push(Part::Action(delivery.action));
                delivery.confirmation
            });
            if single {
                return (
                    result.map_err(|why| format!("{why} Nothing was sent.")),
                    reservations,
                );
            }
            let line = result.unwrap_or_else(|why| {
                ok = false;
                format!("Not sent: {why}")
            });
            lines.push(format!("{}. {line}", index + 1));
        }
        let text = lines.join("\n");
        (if ok { Ok(text) } else { Err(text) }, reservations)
    }

    fn asked(&self, thread: &str) -> Option<&SendEntry> {
        self.wake
            .sends
            .iter()
            .find(|send| !send.steer && send.thread == thread)
    }

    fn send_one(&self, view: &View, cursor: &View, question: Question) -> Result<Delivery, String> {
        let Question {
            to,
            text,
            title,
            workspace,
            images,
        } = question;
        if to.trim().eq_ignore_ascii_case("new") {
            let (name, created) = self.workspace_for(view, cursor, workspace.as_deref())?;
            let thread = cursor.next_thread();
            let node = cursor.next_question();
            let location = if created {
                format!(" in the new workspace {name}")
            } else if name == "main" {
                String::new()
            } else {
                format!(" in workspace {name}")
            };
            let copy = if created {
                ", a copy of the files at the shared copy's last commit"
            } else {
                ""
            };
            return Ok(Delivery {
                action: format!("sent {node} to the new thread {thread}{location}: {title}"),
                confirmation: format!(
                    "Question {node} goes to the new thread {thread}{location}{copy} when this wake ends."
                ),
                created_workspace: created,
                entry: SendEntry {
                    node,
                    thread,
                    title,
                    text,
                    images,
                    steer: false,
                    opens: Some(name),
                },
            });
        }

        let thread = thread_name(&to);
        if let Some(asked) = self.asked(thread) {
            return Err(format!(
                "Thread {thread} already gets question {} from this wake, and a thread works on one question at a time.",
                asked.node
            ));
        }
        let Some(before) = self.snapshot.get(thread) else {
            let names = list_names(self.snapshot.keys().map(String::as_str), "none yet");
            return Err(format!(
                "There is no thread \"{to}\". Threads: {names}. Use \"new\" to open one."
            ));
        };
        let current = view
            .threads
            .get(thread)
            .ok_or_else(|| format!("Thread {thread} no longer exists."))?;
        if workspace.is_some_and(|name| name != current.workspace) {
            return Err(format!(
                "Thread {thread} works in {} and keeps it. To work in another workspace, open a new thread there.",
                current.workspace
            ));
        }
        let now = view.active(thread);
        if let Some((node, status)) = before {
            if !now.is_some_and(|active| active.id == *node && active.status == *status) {
                if *status == Status::Running {
                    return Err(format!(
                        "Thread {thread} finished {node} after you woke up; its answer arrives with the next events."
                    ));
                }
                return Err(format!(
                    "Thread {thread} changed state after you woke up. Check the queue again."
                ));
            }
            if *status == Status::Running {
                return Ok(Delivery {
                    action: format!("steered {node} of thread {thread}: {title}"),
                    confirmation: format!(
                        "The steer reaches thread {thread} in {node} when this wake ends."
                    ),
                    created_workspace: false,
                    entry: SendEntry {
                        node: node.clone(),
                        thread: thread.to_owned(),
                        title,
                        text,
                        images,
                        steer: true,
                        opens: None,
                    },
                });
            }
        } else if now.is_some() {
            return Err(format!("Thread {thread} started work after you woke up."));
        }
        let closing = self.wake.marks.iter().rev().find_map(|(id, _)| {
            view.nodes
                .get(id)
                .filter(|node| node.thread == thread && node.status != Status::Queued)
                .map(|_| id)
        });
        if let Some(abandoned) = closing.or(current.closed_by.as_ref()) {
            return Err(format!(
                "Thread {thread} is closed: its node {abandoned} was abandoned. Send the question to \"new\"; a new thread starts from the log, which has that node and the reason."
            ));
        }
        let node = cursor.next_question();
        Ok(Delivery {
            action: format!("sent {node} to thread {thread}: {title}"),
            confirmation: format!("Question {node} goes to thread {thread} when this wake ends."),
            created_workspace: false,
            entry: SendEntry {
                node,
                thread: thread.to_owned(),
                title,
                text,
                images,
                steer: false,
                opens: None,
            },
        })
    }

    fn workspace_for(
        &self,
        view: &View,
        cursor: &View,
        requested: Option<&str>,
    ) -> Result<(String, bool), String> {
        let name = requested.map(str::trim).unwrap_or("main");
        if name == "main" {
            return Ok((name.to_owned(), false));
        }
        if !self.git {
            return Err(
                "The files are not in a git repository, so there is only the shared copy \"main\"."
                    .into(),
            );
        }
        if name.eq_ignore_ascii_case("new") {
            return Ok((format!("w{}", cursor.reserved_workspaces + 1), true));
        }
        let known: IndexSet<_> = view
            .threads
            .values()
            .map(|thread| thread.workspace.as_str())
            .chain(
                self.wake
                    .sends
                    .iter()
                    .filter_map(|send| send.opens.as_deref()),
            )
            .collect();
        if known.contains(name) {
            return Ok((name.to_owned(), false));
        }
        let names = list_names(known, "main");
        Err(format!(
            "There is no workspace \"{name}\". Workspaces: {names}. Use \"new\" to open one."
        ))
    }

    pub(super) fn mark(&mut self, view: &View, node: &str, reason: &str) -> Result<String, String> {
        if self.summarizes {
            return Err(SUMMARY_REFUSAL.into());
        }
        let node = node.trim();
        let id = if node.starts_with('#') {
            node.to_owned()
        } else {
            format!("#{node}")
        };
        let reason = reason.trim();
        if reason.is_empty() {
            return Err("Give the reason: it is what the log shows on the abandoned node.".into());
        }
        let judged = self.wake.events.iter().any(|event| {
            matches!(event, Event::Answer {node, ..} | Event::Failed {node, ..} if *node == id)
        });
        let target = view
            .nodes
            .get(&id)
            .filter(|target| {
                matches!(target.status, Status::Merged | Status::Queued)
                    || (target.status == Status::Uncommitted && judged)
            })
            .ok_or_else(|| {
                format!(
                    "{id} is neither an answer in this wake's events nor a merged node of the log."
                )
            })?;
        let thread = &target.thread;
        if target.status == Status::Queued {
            self.wake.parts.push(Part::Action(format!(
                "cancelled queued question {id} of thread {thread}: {reason}"
            )));
            self.wake.marks.push((id.clone(), reason.to_owned()));
            return Ok(format!(
                "{id} is removed from the queue when this wake ends."
            ));
        }
        if let Some(asked) = self.asked(thread) {
            return Err(format!(
                "Abandoning {id} closes thread {thread}, and this wake has already sent it question {}. Nothing was marked.",
                asked.node
            ));
        }
        self.wake.parts.push(Part::Action(format!(
            "abandoned {id} and closed thread {thread}: {reason}"
        )));
        self.wake.marks.push((id.clone(), reason.to_owned()));
        let closed = match view.active(thread) {
            Some(active) => format!("thread {thread} is closed once it has ended {}", active.id),
            None => format!("thread {thread} is closed with it"),
        };
        Ok(format!(
            "{id} is abandoned when this wake ends, and {closed}: further work goes to a new thread."
        ))
    }

    pub(super) fn plan(&mut self, items: Vec<PlanItem>) -> Result<String, String> {
        if self.summarizes {
            return Err(SUMMARY_REFUSAL.into());
        }
        let count = items.len();
        if items
            .iter()
            .filter(|item| item.status == "in_progress")
            .nth(1)
            .is_some()
        {
            return Err(
                "At most one plan step may be in_progress. The plan was not changed.".into(),
            );
        }
        let noun = if count == 1 { "entry" } else { "entries" };
        self.wake
            .parts
            .push(Part::Action(format!("wrote the plan ({count} {noun})")));
        self.wake.plan = Some(items);
        Ok("The plan is replaced when this wake ends.".into())
    }

    /// Called only for a successful final response with no further tool work.
    /// The runtime determines whether anything else can still wake the scheduler.
    pub(super) fn decide(&mut self, view: &View, comes_to_rest: bool) -> Decision {
        // An unrelated running build, a dispatch in this wake or a late
        // event must not suppress review of an unsent final response. Only
        // decide() sees the end of a call without further tool work.
        if !self.summarizes && self.repair_attempts < MAX_REPAIRS {
            if self.last.invalid_delivery || self.last.unavailable_answer {
                self.repair_attempts += 1;
                self.reminded = true;
                let problem = if self.last.invalid_delivery {
                    "Invalid delivery mark, message ID or draft confirmation."
                } else {
                    "The selected answer is unavailable."
                };
                return Decision::Remind(format!(
                    "{problem} The last reply was withheld. Write a fresh [to user uN] reply with only the IDs answered and no internal notes or control tokens. Use [internal] if no reply is due."
                ));
            }
            if self.last.unmarked.is_some() && !self.last.delivered {
                self.repair_attempts += 1;
                self.last.delivery_repair = true;
                self.reminded = true;
                return Decision::Remind(self.delivery_reminder(view));
            }
        }
        if !self.summarizes && self.wake.sends.is_empty() {
            if self.last.only_open && self.open_replies < MAX_OPEN_REPLIES {
                self.open_replies += 1;
                return Decision::Continue;
            }
            if !self.reminded {
                if self.last.ends_on_intent {
                    self.reminded = true;
                    return Decision::Remind(OPEN_INTENT_REMINDER.into());
                }
                if comes_to_rest
                    && !self.last.delivered
                    && self.said_to_user.is_empty()
                    && !self.open_messages(view).is_empty()
                {
                    self.reminded = true;
                    return Decision::Remind(self.delivery_reminder(view));
                }
            }
        }
        // The runner has a separate, once-per-node empty-answer reminder.
        if self.last.empty && !self.empty_reminded {
            self.empty_reminded = true;
            return Decision::Remind(EMPTY_ANSWER_REMINDER.into());
        }
        Decision::End
    }

    // Freeze recipients to messages visible in this wake. Items added
    // concurrently to View::pending belong to a later wake.
    fn open_messages(&self, view: &View) -> Vec<String> {
        let earlier = view
            .users
            .iter()
            .filter(|u| !u.inherited && u.answered_in.is_none())
            .map(|u| &u.id);
        let arriving = self.wake.events.iter().filter_map(|event| match event {
            Event::User { id, .. } => Some(id),
            _ => None,
        });
        earlier
            .chain(arriving)
            .filter(|id| {
                !self.wake.parts.iter().any(|p| {
                    matches!(p, Part::Reply(r) if r.mark == ReplyMark::ToUser && r.answers.contains(id))
                })
            })
            .cloned()
            .collect()
    }

    fn delivery_reminder(&mut self, view: &View) -> String {
        let ids = self.open_messages(view);
        let which = match ids.as_slice() {
            [] => "No unanswered messages remain. Check whether a new result is due.".to_owned(),
            [one] => format!("User message {one} is not answered."),
            _ => format!(
                "User messages {} are not answered. Choose only the IDs actually answered.",
                ids.join(", ")
            ),
        };
        let mut reminder = format!(
            "Your last reply did not reach the user. {which} Other threads can keep working while you reply. If you have a result or question for the user, write [to user uN] with the IDs it answers, including the original ID for a follow-up. Check that the whole reply is accurate, complete and free of internal notes or repeated updates. If no reply is due, [internal] ends the wake with a note for the threads."
        );
        if self.last.confirmable
            && self.repair_attempts == 1
            && !view.has_prior_recipient()
            && self.said_to_user.is_empty()
            && let [id] = ids.as_slice()
            && self
                .last
                .unmarked
                .is_some_and(|i| i + 1 == self.wake.parts.len())
        {
            let confirm = format!("[to user {id}] {CONFIRM}");
            reminder.push_str(&format!(
                " Only if every word of your unmarked draft is ready for this user and answers {id}, send this single line to deliver it unchanged.\n{confirm}"
            ));
            self.last.confirmation = Some(confirm);
        }
        reminder
    }
}

fn contains_private_material(text: &str) -> bool {
    let parsed = parse_scheduler_reply(text, ReplyMark::Answer);
    parsed.marked || parsed.misplaced_mark || text.to_ascii_uppercase().contains(CONFIRM)
}

struct Delivery {
    entry: SendEntry,
    action: String,
    confirmation: String,
    created_workspace: bool,
}

fn thread_name(to: &str) -> &str {
    let to = to.trim();
    match to.split_once(char::is_whitespace) {
        Some((prefix, name)) if prefix.eq_ignore_ascii_case("thread") => name.trim_start(),
        _ => to,
    }
}

fn list_names<'a>(names: impl IntoIterator<Item = &'a str>, fallback: &str) -> String {
    let text = names.into_iter().collect::<Vec<_>>().join(", ");
    if text.is_empty() {
        fallback.to_owned()
    } else {
        text
    }
}
