//! Ordinary replies use the owner's existing transcript and item events. A
//! stable message ID bridges that transcript and the separate process journal.
//! No model-facing receipt, synthetic user input or extra wake is involved.
use super::driver::display_reply;
use super::engine::Engine;
use super::state::Change;
use super::state::PendingReply;
use super::store::Store;
use crate::session::session::Session;
use crate::session::turn_context::TurnContext;
use polyact_history::RolloutItem;
use polyact_protocol::ResponseItemId;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::MessagePhase;
use polyact_protocol::models::ResponseItem;
use polyact_thread_store::LoadThreadHistoryParams;
use polyact_thread_store::PersistContext;
use polyact_thread_store::ThreadStoreError;
use std::collections::HashMap;
use std::collections::HashSet;
use std::io;
use std::sync::Arc;
use tokio::sync::Mutex;
use uuid::Uuid;

/// Record all public parts of one completed response together. Retain
/// recipient IDs for exact de-duplication across retries and cold replay.
pub(super) fn queue(
    store: &mut Store,
    originals: &[String],
    recipients: &[Vec<String>],
    displayed: Vec<String>,
) -> io::Result<()> {
    if originals.len() != displayed.len() || originals.len() != recipients.len() {
        return Err(io::Error::other("mismatched scheduler reply parts"));
    }
    if originals.is_empty() {
        return Ok(());
    }
    let replies = originals
        .iter()
        .zip(displayed)
        .zip(recipients)
        .map(|((original, text), ids)| PendingReply {
            id: Uuid::now_v7(),
            recipients: Some(ids.clone()),
            original: original.clone(),
            expanded: display_reply(original, &text).to_owned(),
        })
        .collect();
    store.record(Change::QueueReplies { replies })
}

impl PendingReply {
    fn message_id(&self) -> ResponseItemId {
        ResponseItemId::with_suffix("msg", self.id.simple())
    }

    pub(super) fn message(&self) -> ResponseItem {
        ResponseItem::Message {
            id: Some(self.message_id()),
            role: "assistant".into(),
            status: None,
            encrypted_content: None,
            phase: Some(MessagePhase::FinalAnswer),
            content: vec![ContentItem::OutputText {
                text: self.expanded.clone(),
                annotations: None,
                logprobs: None,
            }],
            internal_chat_message_metadata_passthrough: None,
        }
    }
}

fn matched<'a>(
    replies: &[PendingReply],
    items: impl Iterator<Item = &'a ResponseItem>,
) -> io::Result<HashSet<Uuid>> {
    let pending: HashMap<_, _> = replies.iter().map(|r| (r.message_id(), r)).collect();
    let mut found = HashSet::new();
    for item in items {
        let Some(reply) = item.id().and_then(|id| pending.get(id)) else {
            continue;
        };
        if !matches!(item, ResponseItem::Message { role, content, .. }
            if role == "assistant" && matches!(content.as_slice(), [ContentItem::OutputText { text, .. }] if text == &reply.expanded))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidData,
                "owner reply ID collision",
            ));
        }
        found.insert(reply.id);
    }
    Ok(found)
}

async fn recorded(session: &Session, replies: &[PendingReply]) -> io::Result<HashSet<Uuid>> {
    let Some(live) = session.live_thread() else {
        // Ephemeral processes and their native owner share one lifetime.
        return matched(replies, session.clone_history().await.raw_items());
    };
    session
        .try_ensure_rollout_materialized(PersistContext::Standard)
        .await?;
    session.flush_rollout().await?;
    // Native append is normally best effort. Verify the durable response
    // items, not the in-memory history that was updated before that append.
    // P has no native compaction, so this also covers paginated owner history.
    let history = match session
        .services
        .thread_store
        .load_latest_model_context(LoadThreadHistoryParams {
            thread_id: session.thread_id(),
            include_archived: true,
        })
        .await
    {
        Ok(context) => context.items,
        Err(ThreadStoreError::Unsupported { .. }) => {
            live.load_history(true)
                .await
                .map_err(io::Error::other)?
                .items
        }
        Err(err) => return Err(io::Error::other(err)),
    };
    matched(
        replies,
        history.iter().filter_map(|entry| match entry {
            RolloutItem::ResponseItem(envelope) => Some(&envelope.item),
            _ => None,
        }),
    )
}

/// A single driver owns delivery. Keep the process lock out of all native
/// history I/O and event sends; workers can continue appending a later batch.
pub(super) async fn flush(
    engine: &Arc<Mutex<Engine>>,
    session: &Arc<Session>,
    turn: &Arc<TurnContext>,
) -> io::Result<Option<String>> {
    let (batch, reconcile) = {
        let mut engine = engine.lock().await;
        let store = &mut engine.store;
        if store.view.outbox.is_empty() {
            return Ok(None);
        }
        let reconcile = std::mem::replace(&mut store.reconcile_outbox, true);
        (
            store.view.outbox.iter().cloned().collect::<Vec<_>>(),
            reconcile,
        )
    };
    let last = publish(session, turn, &batch, reconcile).await?;
    let mut engine = engine.lock().await;
    engine.store.record(Change::DeliveredReplies {
        ids: batch.iter().map(|reply| reply.id).collect(),
    })?;
    engine.store.reconcile_outbox = false;
    Ok(last)
}

async fn publish(
    session: &Session,
    turn: &TurnContext,
    batch: &[PendingReply],
    reconcile: bool,
) -> io::Result<Option<String>> {
    let previous = if reconcile {
        recorded(session, batch).await?
    } else {
        HashSet::new()
    };
    let missing: Vec<_> = batch
        .iter()
        .filter(|reply| !previous.contains(&reply.id))
        .collect();
    let Some(last) = missing.last() else {
        // The owner persisted this batch before the previous writer stopped.
        // Do not surface it a second time as the answer to the new turn.
        return Ok(None);
    };
    let messages: Vec<_> = missing.iter().map(|r| r.message()).collect();
    session
        .record_conversation_items(turn, &turn.capture_current_model_info(), &messages)
        .await;
    if recorded(session, batch).await?.len() != batch.len() {
        return Err(io::Error::other(
            "the owner transcript has not persisted all pending replies",
        ));
    }
    for message in messages {
        let item = crate::parse_turn_item(&message)
            .ok_or_else(|| io::Error::other("unsupported owner reply"))?;
        session.emit_turn_item_started(turn, &item).await;
        session.emit_turn_item_completed(turn, item).await;
    }
    Ok(Some(last.expanded.clone()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::session::tests::attach_thread_persistence;
    use crate::session::tests::make_session_and_context;
    use crate::session::tests::make_session_and_context_with_rx;
    use polyact_protocol::protocol::EventMsg;
    use pretty_assertions::assert_eq;

    fn reply(text: &str) -> PendingReply {
        PendingReply {
            id: Uuid::now_v7(),
            recipients: None,
            original: text.to_owned(),
            expanded: text.to_owned(),
        }
    }

    #[tokio::test]
    async fn replay_reads_the_owner_store_and_only_publishes_missing_ids() {
        let (mut session, turn) = make_session_and_context().await;
        let _rollout = attach_thread_persistence(&mut session).await;
        let batch = [reply("same words"), reply("same words")];
        // Simulate a crash after the first native append. Leave the session's
        // in-memory transcript empty to catch accidental reliance on that cache.
        assert!(
            session
                .persist_rollout_items(&[RolloutItem::ResponseItem(batch[0].message().into())])
                .await
        );
        assert_eq!(
            recorded(&session, &batch).await.unwrap(),
            HashSet::from([batch[0].id])
        );
        assert_eq!(
            publish(&session, &turn, &batch, true).await.unwrap(),
            Some("same words".to_owned())
        );
        assert_eq!(publish(&session, &turn, &batch, true).await.unwrap(), None);
        let items = session.clone_history().await;
        let ids = items
            .raw_items()
            .filter_map(ResponseItem::id)
            .cloned()
            .collect::<Vec<_>>();
        assert!(!ids.contains(&batch[0].message_id()));
        assert_eq!(
            ids.iter()
                .filter(|id| **id == batch[1].message_id())
                .count(),
            1
        );
        assert_eq!(recorded(&session, &batch).await.unwrap().len(), 2);
    }

    #[tokio::test]
    async fn ephemeral_recovery_preserves_ids_and_emits_no_extra_items() {
        let (session, turn, rx) = make_session_and_context_with_rx().await;
        let batch = [reply("recovered")];
        assert_eq!(
            publish(&session, &turn, &batch, true).await.unwrap(),
            Some("recovered".to_owned())
        );
        let completed = || {
            std::iter::from_fn(|| rx.try_recv().ok())
                .filter(|event| {
                    matches!(&event.msg, EventMsg::ItemCompleted(item)
                    if item.item.id() == batch[0].message_id().as_str())
                })
                .count()
        };
        assert_eq!(completed(), 1);
        assert_eq!(publish(&session, &turn, &batch, true).await.unwrap(), None);
        assert_eq!(completed(), 0);
        assert_eq!(
            session
                .clone_history()
                .await
                .raw_items()
                .filter(|item| item.id() == Some(&batch[0].message_id()))
                .count(),
            1
        );
    }

    #[test]
    fn conflicting_native_content_is_never_treated_as_delivery() {
        let pending = reply("original");
        let mut different = pending.clone();
        different.expanded = "different".to_owned();
        assert!(matched(&[pending], std::iter::once(&different.message())).is_err());
    }
}
