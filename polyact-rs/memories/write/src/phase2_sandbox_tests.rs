// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use super::agent;
use polyact_config::Constrained;
use polyact_core::config::Permissions;
use polyact_model_provider::create_model_provider;
use polyact_protocol::models::ManagedFileSystemPermissions;
use polyact_protocol::models::PermissionProfile;
use polyact_protocol::permissions::FileSystemPolicyProjection;
use polyact_protocol::permissions::FileSystemSandboxPolicy;
use polyact_protocol::permissions::NetworkSandboxPolicy;
use polyact_protocol::protocol::AskForApproval;
use core_test_support::responses::start_mock_server;
use core_test_support::test_polyact::test_polyact;
use pretty_assertions::assert_eq;
use std::sync::Arc;
use tempfile::TempDir;

#[tokio::test]
async fn consolidation_uses_canonical_parent_enforcement() -> anyhow::Result<()> {
    let server = start_mock_server().await;
    let home = Arc::new(TempDir::new()?);
    let test = test_polyact()
        .with_home(home)
        .build_with_auto_env(&server)
        .await?;
    let provider = create_model_provider(
        test.config.model_provider.clone(),
        Some(test.thread_manager.auth_manager()),
    );

    let root = crate::memory_root(&test.config.polyact_home);
    let managed_worker_profile = PermissionProfile::from_runtime_permissions(
        &FileSystemSandboxPolicy::workspace_write(
            std::slice::from_ref(&root),
            /*exclude_tmpdir_env_var*/ true,
            /*exclude_slash_tmp*/ true,
        ),
        NetworkSandboxPolicy::Restricted,
    );

    for (parent_permission_profile, expected_permission_profile) in [
        (PermissionProfile::Disabled, PermissionProfile::Disabled),
        (
            PermissionProfile::External {
                network: NetworkSandboxPolicy::Restricted,
            },
            PermissionProfile::External {
                network: NetworkSandboxPolicy::Restricted,
            },
        ),
        (
            PermissionProfile::External {
                network: NetworkSandboxPolicy::Enabled,
            },
            PermissionProfile::External {
                network: NetworkSandboxPolicy::Enabled,
            },
        ),
        (
            PermissionProfile::Managed {
                file_system: ManagedFileSystemPermissions::Unrestricted,
                network: NetworkSandboxPolicy::Enabled,
            },
            managed_worker_profile,
        ),
    ] {
        let agent_config =
            agent::get_config(&test.config, parent_permission_profile, provider.as_ref())
                .expect("agent config should be created");

        assert_eq!(
            (
                agent_config.permissions.permission_profile().enforcement(),
                agent_config.permissions.network_sandbox_policy(),
                agent_config.permissions.approval_policy.value(),
            ),
            (
                expected_permission_profile.enforcement(),
                expected_permission_profile.network_sandbox_policy(),
                AskForApproval::Never,
            ),
        );
        assert_eq!(
            agent_config
                .permissions
                .effective_permission_profile()
                .file_system_sandbox_policy()
                .resolve_for_enforcement(root.as_path(), FileSystemPolicyProjection::Native)?,
            expected_permission_profile
                .file_system_sandbox_policy()
                .resolve_for_enforcement(root.as_path(), FileSystemPolicyProjection::Native)?,
        );
    }

    let mut constrained_config = test.config.clone();
    constrained_config.permissions = Permissions::from_approval_and_profile(
        Constrained::allow_only(AskForApproval::Never),
        Constrained::allow_only(PermissionProfile::read_only()),
    )?;
    assert!(
        agent::get_config(
            &constrained_config,
            PermissionProfile::workspace_write(),
            provider.as_ref(),
        )
        .is_none()
    );

    test.polyact.shutdown_and_wait().await?;
    Ok(())
}
