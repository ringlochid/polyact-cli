// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! `thread/delete` request handling.

use super::thread_processor::unsupported_thread_store_operation;
use super::*;
use polyact_protocol::protocol::ThreadSource;

/// A failed process cleanup cannot undo a committed native deletion.
struct CommittedDelete {
    ids: Vec<ThreadId>,
    cleanup: std::io::Result<()>,
}

impl CommittedDelete {
    async fn publish(
        self,
        outgoing: &OutgoingMessageSender,
        request_id: ConnectionRequestId,
    ) -> Result<Option<ClientResponsePayload>, JSONRPCErrorError> {
        if self.cleanup.is_ok() {
            outgoing
                .send_response(request_id, ThreadDeleteResponse {})
                .await;
        }
        for id in self.ids {
            outgoing
                .send_server_notification(ServerNotification::ThreadDeleted(
                    ThreadDeletedNotification {
                        thread_id: id.to_string(),
                    },
                ))
                .await;
        }
        self.cleanup.map_err(|err| {
            internal_error(format!("owner deleted but process cleanup failed: {err}"))
        })?;
        Ok(None)
    }
}

impl ThreadRequestProcessor {
    pub(crate) async fn thread_delete(
        &self,
        request_id: ConnectionRequestId,
        params: ThreadDeleteParams,
    ) -> Result<Option<ClientResponsePayload>, JSONRPCErrorError> {
        let committed = {
            let _thread_list_state_permit = self.acquire_thread_list_state_permit().await?;
            self.thread_delete_response(params).await?
        };
        committed.publish(&self.outgoing, request_id).await
    }

    async fn thread_delete_response(
        &self,
        params: ThreadDeleteParams,
    ) -> Result<CommittedDelete, JSONRPCErrorError> {
        let thread_id = ThreadId::from_string(&params.thread_id)
            .map_err(|err| invalid_request(format!("invalid thread id: {err}")))?;

        let mut thread_ids = self.state_db_spawn_subtree_thread_ids(thread_id).await?;

        self.validate_root_thread_delete(thread_id, thread_ids.len() > 1)
            .await?;
        let local_store = self
            .thread_store
            .as_any()
            .downcast_ref::<LocalThreadStore>();
        let includes_saved_side_chats = params
            .saved_side_chat_ids
            .as_ref()
            .is_some_and(|children| !children.is_empty());
        for child in params.saved_side_chat_ids.into_iter().flatten() {
            if local_store.is_none() {
                return Err(invalid_request(
                    "saved side chat deletion requires a local thread store",
                ));
            }
            let child = ThreadId::from_string(&child)
                .map_err(|err| invalid_request(format!("invalid saved side chat id: {err}")))?;
            let saved = self
                .thread_store
                .read_thread(StoreReadThreadParams {
                    thread_id: child,
                    include_archived: true,
                    include_history: false,
                })
                .await
                .map_err(thread_store_delete_error)?;
            if saved.attached_to_thread_id != Some(thread_id)
                || saved.forked_from_id != Some(thread_id)
                || !matches!(
                    saved.thread_source.as_ref(),
                    Some(ThreadSource::Feature(source)) if source == ThreadSource::TUI_SIDE_CHAT
                )
            {
                return Err(invalid_request(format!(
                    "Thread {child} is an attachment outside the TUI sidebar for {thread_id}. Remove it before deleting the conversation."
                )));
            }
            for id in self.state_db_spawn_subtree_thread_ids(child).await? {
                if !thread_ids.contains(&id) {
                    thread_ids.push(id);
                }
            }
        }
        if let Some(store) = local_store {
            store
                .preflight_delete_threads(&thread_ids, includes_saved_side_chats)
                .await
                .map_err(thread_store_delete_error)?;
        }
        for thread_id_to_delete in thread_ids.iter().copied() {
            self.prepare_thread_for_delete(thread_id_to_delete).await?;
        }
        // Only a confirmed delete of the owner may remove a process. Archive,
        // fork, and incidental deletion of a descendant never use this path.
        let process = if local_store.is_some() {
            polyact_core::polyact::history::DeleteProcess::prepare(
                self.config.polyact_home.as_path(),
                thread_id,
            )
            .await
            .map_err(|err| internal_error(format!("cannot prepare process deletion: {err}")))?
        } else {
            None
        };

        let mut delete_order: Vec<_> = thread_ids.iter().skip(1).rev().copied().collect();
        delete_order.push(thread_id);

        self.thread_store
            .delete_threads(StoreDeleteThreadsParams {
                thread_ids: delete_order.clone(),
            })
            .await
            .map_err(thread_store_delete_error)?;
        let cleanup = match process {
            Some(process) => process.finish().await,
            None => Ok(()),
        };
        Ok(CommittedDelete {
            ids: delete_order,
            cleanup,
        })
    }

    async fn validate_root_thread_delete(
        &self,
        thread_id: ThreadId,
        has_descendants: bool,
    ) -> Result<(), JSONRPCErrorError> {
        if let Ok(thread) = self.thread_manager.get_thread(thread_id).await {
            if !thread.config_snapshot().await.ephemeral {
                return Ok(());
            }
            return Err(invalid_request(format!(
                "thread is not persisted and cannot be deleted: {thread_id}"
            )));
        }
        match self
            .thread_store
            .read_thread(StoreReadThreadParams {
                thread_id,
                include_archived: true,
                include_history: false,
            })
            .await
        {
            Ok(_) => Ok(()),
            Err(ThreadStoreError::ThreadNotFound { .. }) => {
                if has_descendants {
                    return Ok(());
                }
                let Some(state_db) = self.state_db.as_ref() else {
                    return Err(thread_store_delete_error(
                        ThreadStoreError::ThreadNotFound { thread_id },
                    ));
                };
                if state_db
                    .get_thread(thread_id)
                    .await
                    .map_err(|err| {
                        internal_error(format!(
                            "failed to read app-server state for {thread_id}: {err}"
                        ))
                    })?
                    .is_some()
                {
                    Ok(())
                } else {
                    Err(thread_store_delete_error(
                        ThreadStoreError::ThreadNotFound { thread_id },
                    ))
                }
            }
            Err(err) => Err(thread_store_delete_error(err)),
        }
    }

    async fn prepare_thread_for_delete(
        &self,
        thread_id: ThreadId,
    ) -> Result<(), JSONRPCErrorError> {
        self.prepare_thread_for_removal(thread_id, "delete").await?;
        if let Some(log_db) = self.log_db.as_ref() {
            log_db.flush().await;
        }
        Ok(())
    }
}

fn thread_store_delete_error(err: ThreadStoreError) -> JSONRPCErrorError {
    match err {
        ThreadStoreError::ThreadNotFound { thread_id } => {
            invalid_request(format!("thread not found: {thread_id}"))
        }
        ThreadStoreError::InvalidRequest { message } | ThreadStoreError::Conflict { message } => {
            invalid_request(message)
        }
        ThreadStoreError::Unsupported { operation } => {
            unsupported_thread_store_operation(operation)
        }
        err => internal_error(format!("failed to delete thread: {err}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::outgoing_message::OutgoingEnvelope;
    use crate::outgoing_message::OutgoingMessage;
    use polyact_analytics::AnalyticsEventsClient;
    use polyact_app_server_protocol::RequestId;

    #[tokio::test]
    async fn process_cleanup_failure_still_broadcasts_committed_deletes() {
        let (sender, mut receiver) = tokio::sync::mpsc::channel(4);
        let outgoing = OutgoingMessageSender::new(sender, AnalyticsEventsClient::disabled());
        let ids = [ThreadId::new(), ThreadId::new()];
        let result = CommittedDelete {
            ids: ids.to_vec(),
            cleanup: Err(std::io::Error::other("sync failed")),
        }
        .publish(
            &outgoing,
            ConnectionRequestId {
                connection_id: ConnectionId(1),
                request_id: RequestId::Integer(1),
            },
        )
        .await;
        assert!(matches!(result, Err(err) if err.message.contains("owner deleted")));
        for id in ids {
            let Ok(OutgoingEnvelope::Broadcast {
                message: OutgoingMessage::AppServerNotification(notification),
            }) = receiver.try_recv()
            else {
                panic!("expected a deletion broadcast");
            };
            assert!(
                matches!(notification.notification, ServerNotification::ThreadDeleted(event)
                if event.thread_id == id.to_string())
            );
        }
        assert!(receiver.try_recv().is_err());
    }
}
