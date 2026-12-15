//! Share only the existing command/patch session decision cache. No permission
//! grants, approval responses, MCP state or network grants cross sessions.
use crate::session::session::Session;
use crate::state::SessionServices;
use crate::tools::ApprovalContext;
use crate::tools::sandboxing::ApprovalStore;
use crate::tools::sandboxing::ExecApprovalRequirement;
use polyact_execpolicy::Policy;
use polyact_execpolicy::RequirementsExecPolicy;
use polyact_extension_api::ExtensionDataInit;
use polyact_file_system::FileSystemSandboxContext;
use polyact_protocol::config_types::ApprovalsReviewer;
use polyact_protocol::protocol::AskForApproval;
use polyact_protocol::protocol::TurnEnvironmentSelection;
use polyact_utils_absolute_path::AbsolutePathBuf;
use std::sync::Arc;
use std::sync::Mutex;
use tokio::sync::Mutex as AsyncMutex;

type SharedStore = Arc<AsyncMutex<ApprovalStore>>;

#[derive(Default)]
struct ProcessCaches(Mutex<Vec<(Scope, SharedStore)>>);

/// A distinct attachment type prevents a root session or unrelated tool from
/// using the worker cache merely because it owns the process.
struct WorkerCaches(Arc<ProcessCaches>);

pub(in crate::polyact) fn attach_cache(parent: &Session, init: &mut ExtensionDataInit) {
    let caches = parent
        .services
        .thread_extension_data
        .get_or_init(ProcessCaches::default);
    init.insert(WorkerCaches(caches));
}

// Environment settings may contain private shell values. Keep them in memory
// for exact equality only, never serialized in a key or written to a journal.
#[derive(PartialEq)]
struct Scope {
    tool: String,
    workspace: AbsolutePathBuf,
    environment: TurnEnvironmentSelection,
    sandbox: FileSystemSandboxContext,
    approval_policy: AskForApproval,
    requirement: Option<ExecApprovalRequirement>,
    current_policy: CurrentPolicy,
    managed_policy: Option<Arc<RequirementsExecPolicy>>,
}

struct CurrentPolicy(Arc<Policy>);

impl PartialEq for CurrentPolicy {
    fn eq(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.0, &other.0)
            || (self.0.host_executables() == other.0.host_executables()
                && self.0.network_rules() == other.0.network_rules()
                && RequirementsExecPolicy::new((*self.0).clone())
                    == RequirementsExecPolicy::new((*other.0).clone()))
    }
}

impl ProcessCaches {
    fn store(&self, scope: Scope) -> Option<SharedStore> {
        let mut stores = self.0.lock().ok()?;
        if let Some((_, store)) = stores.iter().find(|(old, _)| *old == scope) {
            return Some(Arc::clone(store));
        }
        let store = SharedStore::default();
        stores.push((scope, Arc::clone(&store)));
        Some(store)
    }
}

/// The native caller still checks each original key and caches only an explicit
/// ApprovedForSession. An ambiguous or transient context remains worker-local.
pub(crate) fn worker_cache(
    services: &SessionServices,
    context: &ApprovalContext,
    environment_id: &str,
    tool: &str,
) -> Option<SharedStore> {
    let worker = services.thread_extension_data.get::<WorkerCaches>()?;
    let review = &context.review_context;
    let turn = review.turn();
    if !matches!(tool, "unified_exec" | "apply_patch")
        || environment_id != polyact_exec_server::LOCAL_ENVIRONMENT_ID
        || review.approvals_reviewer != ApprovalsReviewer::User
        || review.approval_policy == AskForApproval::Never
        || review.encrypted_mcp_call.is_some()
        || review.enclosing_invocation_id.is_some()
        || context.network_approval_context.is_some()
        || context.retry_reason.is_some()
        || context.strict_auto_review
        || turn.strict_auto_review_enabled()
        || turn.granted_permissions(environment_id).is_some()
        || matches!(
            context.exec_requirement,
            Some(
                ExecApprovalRequirement::NeedsHumanApproval { .. }
                    | ExecApprovalRequirement::Forbidden { .. }
            )
        )
    {
        return None;
    }
    let environment = review.environments().single_local_environment()?;
    if environment.selection.environment_id != environment_id {
        return None;
    }
    let (policy, managed_policy) = services.exec_policy.snapshot();
    worker.0.store(Scope {
        tool: tool.to_owned(),
        workspace: turn.config.cwd.clone(),
        environment: environment.selection.clone(),
        sandbox: environment.sandbox_context(None),
        approval_policy: review.approval_policy,
        requirement: context.exec_requirement.clone(),
        current_policy: CurrentPolicy(policy),
        managed_policy,
    })
}

#[cfg(test)]
mod tests;
