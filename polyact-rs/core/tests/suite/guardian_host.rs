// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Shared hosted worker and root evidence provider for Guardian integration tests.
use polyact_core::AgentExecutionGuard;
use polyact_core::AgentGuardianContext;
use polyact_core::AgentRuntimeOwnership;
use polyact_core::AgentTurnAdmission;
use polyact_core::AgentTurnAdmissionRequest;
use polyact_core::GuardianRootEvidence;
use polyact_core::GuardianRootSnapshot;
use polyact_core::InheritedSessionId;
use polyact_core::StartThreadOptions;
use polyact_protocol::AgentPath;
use polyact_protocol::error::PolyActErr;
use polyact_protocol::error::Result as PolyActResult;
use polyact_protocol::protocol::SessionSource;
use futures::future::BoxFuture;
use std::sync::Arc;
use std::sync::Mutex;
#[cfg(not(target_os = "windows"))]
use tokio::sync::Notify;

#[derive(Clone, Copy)]
pub(super) enum HostRead {
    Current,
    Unavailable,
    #[cfg(not(target_os = "windows"))]
    Reloaded,
    #[cfg(not(target_os = "windows"))]
    Stalled,
}

pub(super) struct HostGuardianContext {
    evidence: GuardianRootEvidence,
    worker_path: AgentPath,
    pub(super) read: Mutex<HostRead>,
    #[cfg(not(target_os = "windows"))]
    pub(super) stalled: Notify,
}

impl AgentGuardianContext for HostGuardianContext {
    fn root_snapshot(&self) -> BoxFuture<'_, PolyActResult<GuardianRootSnapshot>> {
        Box::pin(async move {
            let snapshot = self.evidence.project(&self.worker_path)?;
            let read = *self.read.lock().expect("host read mode");
            match read {
                HostRead::Current => {}
                HostRead::Unavailable => {
                    return Err(PolyActErr::Fatal("root context unavailable".into()));
                }
                // Keep every counter unchanged across a root reload.
                #[cfg(not(target_os = "windows"))]
                HostRead::Reloaded => {
                    let mut snapshot = snapshot;
                    snapshot.authorization_version.root_runtime_id = Some([1; 16]);
                    return Ok(snapshot);
                }
                #[cfg(not(target_os = "windows"))]
                HostRead::Stalled => {
                    // A concurrent startup prewarm must not release the review gate.
                    if polyact_guardian_reviewer::root_evidence_limits().is_some() {
                        self.stalled.notify_one();
                        std::future::pending::<()>().await;
                    }
                }
            }
            Ok(snapshot)
        })
    }
}

struct AllowAdmission;

impl AgentTurnAdmission for AllowAdmission {
    fn admit_turn(
        &self,
        _request: AgentTurnAdmissionRequest,
    ) -> BoxFuture<'_, PolyActResult<AgentExecutionGuard>> {
        Box::pin(async { Ok(AgentExecutionGuard::new(())) })
    }
}

impl HostGuardianContext {
    pub(super) fn install(
        options: &mut StartThreadOptions,
        evidence: GuardianRootEvidence,
    ) -> Arc<Self> {
        let context = Arc::new(HostGuardianContext {
            evidence,
            worker_path: AgentPath::try_from("/root/worker").expect("worker path"),
            read: Mutex::new(HostRead::Current),
            #[cfg(not(target_os = "windows"))]
            stalled: Notify::new(),
        });
        let admission: Arc<dyn AgentTurnAdmission> = Arc::new(AllowAdmission);
        options.session_source = Some(SessionSource::Custom("host".into()));
        options
            .thread_extension_init
            .insert(InheritedSessionId(context.evidence.root_thread_id.into()));
        options
            .thread_extension_init
            .insert(AgentRuntimeOwnership::Host);
        options.thread_extension_init.insert(admission);
        options
            .thread_extension_init
            .insert(context.clone() as Arc<dyn AgentGuardianContext>);
        context
    }
}
