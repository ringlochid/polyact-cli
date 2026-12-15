//! P has one user-visible lifecycle. Child sessions retain their native
//! tool, permission and model hooks but never submit the scheduler's work
//! as user input or close the owning session.
use super::HookRuntimeOutcome;
use super::drain_async_hook_results;
use super::run_legacy_after_agent_hook;
use super::run_turn_stop_hooks;
use crate::polyact::Role;
use crate::polyact::goals::is_owner;
use crate::session::TurnInput;
use crate::session::session::Session;
use crate::session::turn_context::TurnContext;
use polyact_hooks::HookContext;
use polyact_hooks::HookContextPayload;
use polyact_hooks::StopOutcome;
use polyact_protocol::items::build_hook_prompt_message;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::ResponseItem;
use polyact_user_input::ResolvedUserInput;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::PoisonError;

pub(super) fn is_role(session: &Session) -> bool {
    session
        .services
        .thread_extension_data
        .get::<Role>()
        .is_some()
}

/// The native hook pipeline returns a single refusal flag for an entire batch.
/// Preserve per-entry decisions until the driver takes this batch *after* its
/// native persistence barrier. Cloned attachments retain their captured bytes.
#[derive(Default)]
struct Delivery {
    inputs: Vec<TurnInput>,
    notices: Vec<String>,
    notify_messages: Vec<String>,
}

fn with_delivery<T>(turn: &TurnContext, f: impl FnOnce(&mut Delivery) -> T) -> T {
    let delivery = turn.extension_data.get_or_init(Mutex::<Delivery>::default);
    let mut guard = delivery.lock().unwrap_or_else(PoisonError::into_inner);
    f(&mut guard)
}

pub(super) fn accept(
    session: &Session,
    turn: &TurnContext,
    input: Option<&TurnInput>,
    outcome: &HookRuntimeOutcome,
) {
    if outcome.should_stop || !is_owner(session) {
        return;
    }
    let source = if let Some(input) = input {
        with_delivery(turn, |delivery| {
            if let TurnInput::UserInput { content, .. } = input {
                delivery.notify_messages.push(
                    content
                        .iter()
                        .filter_map(ResolvedUserInput::as_text)
                        .collect(),
                );
            }
            delivery.inputs.push(input.clone());
        });
        "UserPromptSubmit"
    } else {
        "SessionStart"
    };
    append_contexts(turn, source, &outcome.additional_contexts);
}

pub(super) fn accept_contexts(session: &Session, turn: &TurnContext, contexts: &[HookContext]) {
    if is_owner(session) {
        append_contexts(turn, "Async", contexts);
    }
}

fn append_contexts(turn: &TurnContext, source: &str, contexts: &[HookContext]) {
    for context in contexts {
        // Encrypted tool output needs its native tool identity and metadata.
        // Never turn ciphertext into plaintext or a scheduler instruction.
        if let HookContextPayload::Text(text) = &context.payload
            && !text.trim().is_empty()
        {
            with_delivery(turn, |delivery| {
                delivery
                    .notices
                    .push(format!("{source} hook context\n{text}"));
            });
        }
    }
}

pub(crate) fn take_process_inputs(turn: &TurnContext) -> Vec<TurnInput> {
    with_delivery(turn, |delivery| std::mem::take(&mut delivery.inputs))
}

pub(crate) fn take_process_notices(turn: &TurnContext) -> Vec<String> {
    with_delivery(turn, |delivery| std::mem::take(&mut delivery.notices))
}

/// Called once per idle transition by the owner, with no process lock held.
/// A block becomes one journal event. Only the scheduler decides what to run.
pub(crate) async fn run_process_stop_hooks(
    session: &Arc<Session>,
    turn: &Arc<TurnContext>,
    stop_hook_active: bool,
    last_assistant_message: Option<String>,
) -> Option<String> {
    if !is_owner(session) || is_role(session) {
        return None;
    }
    // Reuse the executing owner's captured environment, model metadata and
    // executor hooks. A detached or replaced turn no longer owns this stop.
    let (state, cancellation) = {
        let active = session.active_turn.lock().await;
        let active = active.as_ref()?;
        let task = active.task.as_ref()?;
        if !Arc::ptr_eq(&task.turn_context, turn) {
            return None;
        }
        (
            Arc::clone(&active.turn_state),
            task.cancellation_token.clone(),
        )
    };
    let step = state.lock().await.last_known_step_context.clone()?;
    if cancellation.is_cancelled() || step.turn.sub_id != turn.sub_id {
        return None;
    }
    let outcome = run_turn_stop_hooks(
        session,
        &step,
        stop_hook_active,
        last_assistant_message.clone(),
    )
    .await;
    if cancellation.is_cancelled() || outcome.should_stop {
        return None;
    }
    // This owner does not enter the native sampling loop. Pick up finished
    // async hooks at the idle boundary instead of waiting for a new user turn.
    drain_async_hook_results(session, turn, /*before_user_prompt*/ true).await;
    let mut notices = take_process_notices(turn);
    notices.extend(stop_notice(&outcome));
    if !notices.is_empty() {
        return Some(notices.join("\n\n"));
    }
    let messages = with_delivery(turn, |delivery| {
        std::mem::take(&mut delivery.notify_messages)
    });
    run_legacy_after_agent_hook(session, turn, messages, last_assistant_message).await;
    None
}

fn stop_notice(outcome: &StopOutcome) -> Option<String> {
    if outcome.should_stop {
        return None;
    }
    // Use the same escaped hook-run fragments as native turns. In particular
    // these may refer to a spilled result rather than the raw block reason.
    if let Some(ResponseItem::Message { content, .. }) =
        build_hook_prompt_message(&outcome.continuation_fragments)
    {
        let fragments = content
            .into_iter()
            .filter_map(|part| match part {
                ContentItem::InputText { text } => Some(text),
                _ => None,
            })
            .collect::<Vec<_>>();
        return Some(format!("Stop hook feedback\n{}", fragments.join("\n")));
    }
    outcome.should_block.then(|| {
        let reason = outcome
            .block_reason
            .as_deref()
            .filter(|s| !s.trim().is_empty())
            .unwrap_or("The hook requested continuation without a reason.");
        format!("Stop hook feedback\n{reason}")
    })
}

#[cfg(test)]
mod tests;
