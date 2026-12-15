// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Acknowledge worker interruption before a caller can reuse its execution slot.

use super::Session;
use super::SessionIo;
use super::Submission;
use super::SubmissionOp;
use super::new_submission_id;
use crate::agent::host::AgentRuntimeServices;
use polyact_protocol::SessionId;
use polyact_protocol::error::PolyActErr;
use polyact_protocol::error::Result as PolyActResult;
use polyact_protocol::protocol::MultiAgentVersion;
use polyact_protocol::protocol::SessionSource;
use polyact_protocol::protocol::SubAgentSource;
use std::sync::Arc;
use tokio::sync::oneshot;
use tokio_util::sync::CancellationToken;
use tokio_util::sync::DropGuard;

/// Task registration and interruption snapshot these under the active-turn lock.
/// A task taken out of the active turn for abort can still hold its slot.
#[derive(Default)]
pub(crate) struct WorkerSlots(Vec<CancellationToken>);

impl SessionIo {
    /// P workers are regular native sessions. Sending Op::Interrupt alone
    /// only acknowledges queueing. The new node must not become active until
    /// the old turn can no longer write to its shared thread context.
    pub(crate) async fn interrupt_process_worker(&self) {
        let interrupt = async {
            let (reply, drained) = oneshot::channel();
            self.submit_with_id(Box::new(Submission {
                id: new_submission_id(),
                op: SubmissionOp::InterruptProcessWorker(reply),
                trace: None,
                turn_extension_init: None,
                parent_turn_id: None,
                root_turn_id: None,
                residency_guard: None,
                message_delivery: None,
            }))
            .await
            .ok()?;
            drained.await.ok()
        };
        // A shutdown may leave the submission's reply sender queued. If it
        // drops without acknowledging, wait for termination before returning.
        tokio::select! {
            Some(()) = interrupt => {}
            () = self.session_loop_termination.clone() => {}
        }
    }

    pub(crate) async fn stop_worker(&self) -> PolyActResult<()> {
        let (tx, rx) = oneshot::channel();
        self.submit_with_id(Box::new(Submission {
            id: new_submission_id(),
            op: SubmissionOp::StopWorker(tx),
            trace: None,
            turn_extension_init: None,
            parent_turn_id: None,
            root_turn_id: None,
            residency_guard: None,
            message_delivery: None,
        }))
        .await?;
        // A stop queued behind shutdown can keep its reply sender alive after the loop exits.
        let slots = tokio::select! {
            biased;
            slots = rx => slots.map_err(|_| PolyActErr::InternalAgentDied)?,
            () = self.session_loop_termination.clone() => return Err(PolyActErr::InternalAgentDied),
        };
        for slot in &slots.0 {
            slot.cancelled().await;
        }
        Ok(())
    }
}

impl Session {
    pub(crate) fn is_hosted_worker(&self) -> bool {
        matches!(self.agent_runtime, AgentRuntimeServices::Host(_))
            && self.session_id() != SessionId::from(self.thread_id)
    }

    pub(crate) fn ensure_stoppable_worker(&self, source: &SessionSource) -> PolyActResult<()> {
        if self.multi_agent_version() == Some(MultiAgentVersion::V3)
            && (matches!(
                source,
                SessionSource::SubAgent(SubAgentSource::ThreadSpawn { .. })
            ) || self.is_hosted_worker())
        {
            Ok(())
        } else {
            Err(PolyActErr::UnsupportedOperation(
                "stop_agent requires a V3 worker".into(),
            ))
        }
    }

    pub(crate) fn track_worker_slot(&self) -> Option<DropGuard> {
        if self.multi_agent_version() != Some(MultiAgentVersion::V3) {
            return None;
        }
        let mut slots = self.worker_slots().0.clone();
        slots.retain(|slot| !slot.is_cancelled());
        let released = CancellationToken::new();
        slots.push(released.clone());
        self.services
            .thread_extension_data
            .insert(WorkerSlots(slots));
        Some(released.drop_guard())
    }

    pub(super) fn worker_slots(&self) -> Arc<WorkerSlots> {
        self.services
            .thread_extension_data
            .get_or_init(WorkerSlots::default)
    }
}
