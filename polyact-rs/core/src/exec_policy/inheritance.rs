// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Validate a trusted host's policy snapshot against the destination's managed requirements.

use super::ExecPolicyManager;
use super::policy_files;
use polyact_config::ConfigLayerStack;
use polyact_execpolicy::Policy;
use polyact_execpolicy::RequirementsExecPolicy;
use polyact_protocol::error::PolyActErr;
use polyact_protocol::error::Result as PolyActResult;
use std::sync::Arc;

/// Point-in-time session policy and the managed requirements it was loaded with.
/// A trusted host transports these together and reapplies them on cold resume.
pub(crate) struct InheritedExecPolicy {
    pub(crate) policy: Arc<Policy>,
    pub(crate) source_requirements: Option<Arc<RequirementsExecPolicy>>,
}

impl ExecPolicyManager {
    pub(crate) async fn from_inherited(
        snapshot: &InheritedExecPolicy,
        stack: &ConfigLayerStack,
    ) -> PolyActResult<Self> {
        if !stack.ignore_user_and_project_exec_policy_rules()
            || !policy_files(stack)
                .await
                .map_err(|err| PolyActErr::Fatal(format!("failed to load rules: {err}")))?
                .is_empty()
        {
            return Err(PolyActErr::InvalidRequest(
                "inherited execution policy requires a managed-only destination".to_string(),
            ));
        }
        let destination = stack.requirements().exec_policy.as_deref();
        let compatible = match (snapshot.source_requirements.as_deref(), destination) {
            (None, None) => true,
            (Some(source), Some(target)) => {
                source == target
                    && source.as_ref().network_rules() == target.as_ref().network_rules()
                    && source.as_ref().host_executables() == target.as_ref().host_executables()
            }
            _ => false,
        };
        if !compatible {
            return Err(PolyActErr::InvalidRequest(
                "inherited execution policy requirements differ from the destination".to_string(),
            ));
        }
        if let Some(requirements) = destination
            && !snapshot.policy.preserves_managed_requirements(requirements)
        {
            return Err(PolyActErr::InvalidRequest(
                "inherited execution policy does not preserve destination requirements".to_string(),
            ));
        }
        Ok(Self::from_snapshot(
            Arc::clone(&snapshot.policy),
            snapshot.source_requirements.clone(),
        ))
    }
}
