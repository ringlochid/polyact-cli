//! Present native worker prompts one at a time on the process conversation.
//! A fresh, opaque ID identifies each presentation. The actual callback, any
//! access grant, and command/patch validation always belong to the worker.
//! Workers in the same permission context can share the native session cache.

mod cache;
pub(super) use cache::attach_cache;
pub(crate) use cache::worker_cache;

use crate::PolyActThread;
use crate::ReplyTo;
use crate::TurnContext;
use crate::session::session::Session;
use polyact_protocol::approvals::ElicitationRequest;
use polyact_protocol::mcp::RequestId;
use polyact_protocol::protocol::EventMsg;
use polyact_protocol::protocol::Op;
use polyact_protocol::protocol::ReviewDecision;
use polyact_protocol::protocol::SessionSource;
use polyact_protocol::request_permissions::RequestPermissionsResponse;
use polyact_protocol::request_user_input::RequestUserInputResponse;
use polyact_utils_path_uri::LegacyAppPathString;
use std::collections::VecDeque;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use uuid::Uuid;

#[cfg(test)]
mod tests;

const PREFIX: &str = "polyact-prompt-";

enum Origin {
    Command {
        id: String,
        turn: String,
        network: bool,
    },
    Patch {
        id: String,
        turn: String,
        has_changes: bool,
    },
    Mcp {
        server: String,
        id: RequestId,
    },
    Permission,
    Question,
}

// Only the original worker's ReplyTo knows how to validate permissions, revoke
// a prompt on abort, or reject a path that the client could not localize.
enum Callback {
    Operation(oneshot::Sender<Answer>),
    Permission(ReplyTo<RequestPermissionsResponse>),
    Question(ReplyTo<RequestUserInputResponse>),
}

enum Answer {
    Submit(Box<Op>),
    FailedCommand { id: String, turn: String },
}

struct Prompt {
    key: String,
    parent_turn: String,
    worker_id: polyact_protocol::ThreadId,
    origin: Origin,
    callback: Option<Callback>,
    ready: CancellationToken,
    cancelled: CancellationToken,
}

#[derive(Default)]
struct Bridge(Mutex<VecDeque<Prompt>>);

impl Bridge {
    fn lock(&self) -> MutexGuard<'_, VecDeque<Prompt>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    fn enqueue(self: &Arc<Self>, prompt: Prompt) -> Ticket {
        let ticket = Ticket {
            bridge: Arc::clone(self),
            key: prompt.key.clone(),
        };
        let mut queue = self.lock();
        if queue.is_empty() {
            prompt.ready.cancel();
        }
        queue.push_back(prompt);
        ticket
    }

    fn withdraw(&self, worker_id: polyact_protocol::ThreadId, event: &EventMsg) {
        let queue = self.lock();
        for request in queue.iter().filter(|r| r.worker_id == worker_id) {
            let matches = match (&request.origin, event) {
                (
                    Origin::Command {
                        id, network: true, ..
                    },
                    EventMsg::NetworkApprovalResolved { approval_id },
                ) => id == approval_id,
                (Origin::Mcp { server, id }, EventMsg::ElicitationAbandoned(event)) => {
                    *server == event.server_name && *id == event.id
                }
                _ => false,
            };
            if matches {
                request.cancelled.cancel();
                break;
            }
        }
    }

    fn claim(
        &self,
        key: &str,
        parent_turn: Option<&str>,
        reply: impl FnOnce(&Origin) -> Option<Answer>,
    ) -> bool {
        let mut queue = self.lock();
        let Some(prompt) = queue.front_mut() else {
            return false;
        };
        if prompt.key != key
            || parent_turn.is_some_and(|id| id != prompt.parent_turn)
            || prompt.cancelled.is_cancelled()
        {
            return false;
        }
        let Some(answer) = reply(&prompt.origin) else {
            return false;
        };
        if let Some(Callback::Operation(tx)) = prompt.callback.take() {
            let _ = tx.send(answer);
        }
        true
    }
}

struct Ticket {
    bridge: Arc<Bridge>,
    key: String,
}

impl Drop for Ticket {
    fn drop(&mut self) {
        let mut queue = self.bridge.lock();
        if let Some(index) = queue.iter().position(|request| request.key == self.key) {
            queue.remove(index);
            if index == 0
                && let Some(next) = queue.front()
            {
                next.ready.cancel();
            }
        }
    }
}

fn bridge(session: &Session) -> Option<Arc<Bridge>> {
    session.services.thread_extension_data.get::<Bridge>()
}

impl PolyActThread {
    /// Only operation-based approvals need a separate lifetime. Permission
    /// and question requests already expose their original ReplyTo::closed.
    /// Cancelling this child token cannot cancel a worker or its real prompt.
    pub fn polyact_approval_withdrawal(&self, event: &EventMsg) -> Option<CancellationToken> {
        let (id, turn) = match event {
            EventMsg::ExecApprovalRequest(request) => {
                (request.approval_id.as_deref()?, request.turn_id.as_str())
            }
            EventMsg::ApplyPatchApprovalRequest(request) => {
                (request.call_id.as_str(), request.turn_id.as_str())
            }
            EventMsg::ElicitationRequest(request) => {
                let RequestId::String(id) = &request.id else {
                    return None;
                };
                (id.as_str(), request.turn_id.as_deref()?)
            }
            _ => return None,
        };
        if !id.starts_with(PREFIX) {
            return None;
        }
        let bridge = bridge(&self.session)?;
        Some(bridge.withdrawal(id, turn))
    }
}

impl Bridge {
    fn withdrawal(&self, id: &str, turn: &str) -> CancellationToken {
        if let Some(prompt) = self.lock().front()
            && prompt.key == id
            && prompt.parent_turn == turn
        {
            return prompt.cancelled.child_token();
        }
        // A queued event can reach the server after the worker was stopped.
        // It must not be presented as a fresh native request.
        let stale = CancellationToken::new();
        stale.cancel();
        stale
    }
}

/// Called in the main conversation's native submission loop. Unrelated local
/// requests continue through the normal handlers. A late bridge reply cannot
/// address a native prompt, another worker, or a subsequent turn.
pub(crate) fn route(session: &Session, op: &Op) -> bool {
    let (key, parent_turn) = match op {
        Op::ExecApproval { id, turn_id, .. } => (id, turn_id.as_deref()),
        Op::PatchApproval { id, .. } => (id, None),
        Op::CancelPatchApproval { id, turn_id } => (id, Some(turn_id.as_str())),
        Op::ResolveElicitation {
            request_id: RequestId::String(id),
            ..
        } => (id, None),
        _ => return false,
    };
    if !key.starts_with(PREFIX) {
        return false;
    }
    let Some(bridge) = bridge(session) else {
        return false;
    };
    bridge.claim(key, parent_turn, |origin| translate(origin, op));
    true
}

fn translate(origin: &Origin, op: &Op) -> Option<Answer> {
    let action = match (origin, op) {
        (Origin::Command { id, turn, .. }, Op::ExecApproval { decision, .. }) => Op::ExecApproval {
            id: id.clone(),
            turn_id: Some(turn.clone()),
            decision: decision.clone(),
        },
        (
            Origin::Patch { id, turn, .. },
            Op::CancelPatchApproval { .. }
            | Op::PatchApproval {
                decision: ReviewDecision::Abort,
                ..
            },
        ) => Op::CancelPatchApproval {
            id: id.clone(),
            turn_id: turn.clone(),
        },
        (
            Origin::Patch {
                id,
                turn,
                has_changes,
            },
            Op::PatchApproval { decision, .. },
        ) => {
            // Both command and patch prompts use PendingApproval. The native
            // PatchApproval reply has no turn ID. Use the checked resolver so
            // a late decision cannot apply to a reused patch call ID.
            let decision = match decision {
                ReviewDecision::ApprovedForSession if !has_changes => {
                    ReviewDecision::denied("cannot approve files for the session without a preview")
                }
                ReviewDecision::Approved
                | ReviewDecision::ApprovedForSession
                | ReviewDecision::Denied { .. } => decision.clone(),
                _ => ReviewDecision::denied("invalid file change approval decision"),
            };
            Op::ExecApproval {
                id: id.clone(),
                turn_id: Some(turn.clone()),
                decision,
            }
        }
        (
            Origin::Mcp { server, id },
            Op::ResolveElicitation {
                server_name,
                decision,
                content,
                meta,
                ..
            },
        ) if server == server_name => Op::ResolveElicitation {
            server_name: server.clone(),
            request_id: id.clone(),
            decision: *decision,
            content: content.clone(),
            meta: meta.clone(),
        },
        _ => return None,
    };
    Some(Answer::Submit(Box::new(action)))
}

pub(crate) fn failed_command(session: &Session, key: &str, turn: &str) -> bool {
    if !key.starts_with(PREFIX) {
        return false;
    }
    let Some(bridge) = bridge(session) else {
        return false;
    };
    bridge.claim(key, Some(turn), |origin| match origin {
        Origin::Command { id, turn, .. } => Some(Answer::FailedCommand {
            id: id.clone(),
            turn: turn.clone(),
        }),
        _ => None,
    });
    true
}

fn take_callback(
    session: &Session,
    call: &str,
    turn: &str,
    id: Uuid,
    permission: bool,
) -> Option<Callback> {
    if call != format!("{PREFIX}{id}") {
        return None;
    }
    let bridge = bridge(session)?;
    let mut queue = bridge.lock();
    let prompt = queue.front_mut()?;
    if prompt.key != call || prompt.parent_turn != turn || prompt.cancelled.is_cancelled() {
        return None;
    }
    match (&prompt.origin, permission) {
        (Origin::Permission, true) | (Origin::Question, false) => prompt.callback.take(),
        _ => None,
    }
}

pub(crate) fn permissions_reply(
    session: &Session,
    call: &str,
    turn: &str,
    id: Uuid,
) -> Option<ReplyTo<RequestPermissionsResponse>> {
    match take_callback(session, call, turn, id, true)? {
        Callback::Permission(reply) => Some(reply),
        _ => None,
    }
}

pub(crate) fn question_reply(
    session: &Session,
    call: &str,
    turn: &str,
    id: Uuid,
) -> Option<ReplyTo<RequestUserInputResponse>> {
    match take_callback(session, call, turn, id, false)? {
        Callback::Question(reply) => Some(reply),
        _ => None,
    }
}

/// Called once per internal event by the worker's sole event reader. Returning
/// true consumes the event. Waiting happens off the event reader, so a network
/// withdrawal or an interrupt can still reach an outstanding request.
pub(crate) async fn forward(
    parent: &Arc<Session>,
    turn: &Arc<TurnContext>,
    worker: &Arc<PolyActThread>,
    label: &str,
    msg: &EventMsg,
    cancel: &CancellationToken,
) -> anyhow::Result<bool> {
    match msg {
        EventMsg::NetworkApprovalResolved { .. } | EventMsg::ElicitationAbandoned(_) => {
            if let Some(bridge) = bridge(parent) {
                bridge.withdraw(worker.session.thread_id, msg);
            }
            return Ok(true);
        }
        EventMsg::ExecApprovalRequest(_)
        | EventMsg::ApplyPatchApprovalRequest(_)
        | EventMsg::RequestPermissions(_)
        | EventMsg::RequestUserInput(_)
        | EventMsg::ElicitationRequest(_) => {}
        _ => return Ok(false),
    }
    if cancel.is_cancelled() {
        return Ok(true);
    }
    let token = Uuid::new_v4();
    let key = format!("{PREFIX}{token}");
    let snapshot = worker.config_snapshot().await;
    let cwd = LegacyAppPathString::from_abs_path(snapshot.cwd());
    let tag = format!("[{label} · {cwd}]");
    let cancelled = cancel.child_token();
    let mut event = msg.clone();
    let (origin, callback, wait): (_, _, futures::future::BoxFuture<'static, Option<Answer>>) =
        match &mut event {
            EventMsg::RequestPermissions(request) => {
                let Some(reply) = worker.permissions_reply(request).await else {
                    return Ok(true);
                };
                let wait = Box::pin(reply_closed(reply.closed()));
                request.reason = Some(reason(&tag, request.reason.as_deref()));
                request.cwd.get_or_insert(cwd);
                request.reply_id = Some(token);
                request.call_id.clone_from(&key);
                request.turn_id.clone_from(&turn.sub_id);
                (Origin::Permission, Callback::Permission(reply), wait)
            }
            EventMsg::RequestUserInput(request) => {
                let Some(reply) = worker.question_reply(request).await else {
                    return Ok(true);
                };
                let wait = Box::pin(reply_closed(reply.closed()));
                for question in &mut request.questions {
                    question.question = format!("{tag} {}", question.question);
                }
                request.reply_id = Some(token);
                request.call_id.clone_from(&key);
                request.turn_id.clone_from(&turn.sub_id);
                (Origin::Question, Callback::Question(reply), wait)
            }
            _ => {
                let (tx, rx) = oneshot::channel();
                (
                    prepare(&mut event, &turn.sub_id, &key, &tag),
                    Callback::Operation(tx),
                    Box::pin(async move { rx.await.ok() }),
                )
            }
        };

    // A non-interactive exec cannot provide a decision. Release the original
    // waiter without asking the scheduler or replaying a grant from elsewhere.
    if matches!(turn.session_source, SessionSource::Exec) {
        reject_unattended(worker, &origin).await?;
        return Ok(true);
    }

    let bridge = parent
        .services
        .thread_extension_data
        .get_or_init(Bridge::default);
    let ready = CancellationToken::new();
    let network = matches!(origin, Origin::Command { network: true, .. });
    let relay_guard = match &callback {
        Callback::Permission(reply) => Some(reply.relay_guard()),
        Callback::Question(reply) => Some(reply.relay_guard()),
        Callback::Operation(_) => None,
    };
    let ticket = bridge.enqueue(Prompt {
        key: key.clone(),
        parent_turn: turn.sub_id.clone(),
        worker_id: worker.session.thread_id,
        origin,
        callback: Some(callback),
        ready: ready.clone(),
        cancelled: cancelled.clone(),
    });
    let parent = Arc::clone(parent);
    let worker = Arc::clone(worker);
    let turn = Arc::clone(turn);
    tokio::spawn(async move {
        let _ticket = ticket;
        let _relay_guard = relay_guard;
        let mut wait = wait;
        tokio::select! {
            biased;
            _ = cancelled.cancelled() => return,
            _ = &mut wait => return,
            _ = ready.cancelled() => {}
        }
        parent.send_event(&turn, event).await;
        let response = tokio::select! {
            biased;
            _ = cancelled.cancelled() => None,
            answer = wait => answer,
        };
        if let Some(answer) = response {
            match answer {
                Answer::Submit(op) => {
                    if let Err(err) = worker.submit(*op).await {
                        tracing::warn!(%err,"failed to submit worker prompt response");
                    }
                }
                Answer::FailedCommand { id, turn } => {
                    worker.session.fail_exec_approval(&id, &turn).await;
                }
            }
        }
        if network {
            parent
                .send_event(
                    &turn,
                    EventMsg::NetworkApprovalResolved { approval_id: key },
                )
                .await;
        }
    });
    Ok(true)
}

async fn reply_closed(wait: impl Future<Output = ()>) -> Option<Answer> {
    wait.await;
    None
}

fn reason(tag: &str, text: Option<&str>) -> String {
    match text {
        Some(text) => format!("{tag} {text}"),
        None => tag.to_owned(),
    }
}

fn prepare(event: &mut EventMsg, parent_turn: &str, key: &str, tag: &str) -> Origin {
    match event {
        EventMsg::ExecApprovalRequest(request) => {
            let id = request
                .approval_id
                .replace(key.into())
                .unwrap_or_else(|| request.call_id.clone());
            let turn = std::mem::replace(&mut request.turn_id, parent_turn.into());
            request.reason = Some(reason(tag, request.reason.as_deref()));
            Origin::Command {
                id,
                turn,
                network: request.network_approval_context.is_some(),
            }
        }
        EventMsg::ApplyPatchApprovalRequest(request) => {
            let id = std::mem::replace(&mut request.call_id, key.into());
            let turn = std::mem::replace(&mut request.turn_id, parent_turn.into());
            // Keep a readable destination for inline approval prompts. The
            // original edits stay intact for the approver's full diff view.
            let mut paths: Vec<_> = request
                .changes
                .keys()
                .map(|path| path.display().to_string())
                .collect();
            paths.sort();
            let source = format!("{tag} {}", paths.join(", "));
            request.reason = Some(reason(&source, request.reason.as_deref()));
            Origin::Patch {
                id,
                turn,
                has_changes: !request.changes.is_empty(),
            }
        }
        EventMsg::ElicitationRequest(request) => {
            let id = std::mem::replace(&mut request.id, RequestId::String(key.into()));
            request.turn_id = Some(parent_turn.into());
            let text = match &mut request.request {
                ElicitationRequest::Form { message, .. }
                | ElicitationRequest::OpenAiForm { message, .. }
                | ElicitationRequest::OpenAiElicitationForm { message, .. }
                | ElicitationRequest::Url { message, .. } => message,
                ElicitationRequest::UserVerification { title, .. } => title,
            };
            *text = format!("{tag} {text}");
            Origin::Mcp {
                server: request.server_name.clone(),
                id,
            }
        }
        _ => unreachable!("only operation-based prompts are prepared here"),
    }
}

async fn reject_unattended(worker: &PolyActThread, origin: &Origin) -> anyhow::Result<()> {
    match origin {
        Origin::Command { id, turn, .. } => worker.session.fail_exec_approval(id, turn).await,
        Origin::Patch { id, turn, .. } => {
            worker
                .submit(Op::ExecApproval {
                    id: id.clone(),
                    turn_id: Some(turn.clone()),
                    decision: ReviewDecision::denied("file approval unavailable in exec"),
                })
                .await?;
        }
        Origin::Mcp { server, id } => {
            worker
                .submit(Op::ResolveElicitation {
                    server_name: server.clone(),
                    request_id: id.clone(),
                    decision: polyact_protocol::approvals::ElicitationAction::Cancel,
                    content: None,
                    meta: None,
                })
                .await?;
        }
        Origin::Permission | Origin::Question => {} // Dropping ReplyTo closes its native waiter.
    }
    Ok(())
}
