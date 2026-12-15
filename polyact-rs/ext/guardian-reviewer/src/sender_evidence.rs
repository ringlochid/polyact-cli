// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Projects recent sender exchanges from host-authenticated retained context.
//! Only local user messages and preceding assistant context are selected.

use polyact_guardian_context::GuardianRootMessage;
use polyact_history::RetainedContext;
use polyact_history::RetainedContextEntry;
use polyact_history::RetainedContextOrder;

/// Recorded adjacency provides context, not a verified question/answer association.
pub struct GuardianSenderExchange {
    pub user: Option<String>,
    pub assistant: Option<String>,
}

pub fn guardian_sender_exchanges(context: &RetainedContext) -> Vec<GuardianSenderExchange> {
    let mut exchanges = Vec::new();
    let mut assistant = None;
    for (order, entry) in context.ordered_entries() {
        match (order, entry) {
            (RetainedContextOrder::Local(_), RetainedContextEntry::UserMessage(message)) => {
                exchanges.push((message, assistant.take()))
            }
            (RetainedContextOrder::Local(_), RetainedContextEntry::AssistantMessage(message)) => {
                assistant = Some(message)
            }
            (RetainedContextOrder::Inherited(_), _)
            | (_, RetainedContextEntry::VerifiedAnswer(_)) => {}
        }
    }
    exchanges
        .into_iter()
        .map(|(user, assistant)| GuardianSenderExchange {
            user: user
                .complete
                .then(|| GuardianRootMessage::User(user.text.clone()).render()),
            assistant: assistant.map(|message| {
                if message.complete {
                    GuardianRootMessage::Assistant(message.text.clone())
                } else {
                    GuardianRootMessage::IncompleteAssistantContext
                }
                .render()
            }),
        })
        .collect()
}
