// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Embedded startup preserves caller configuration and bootstrap access across authentication.

use super::EmbeddedNetworkPolicy;
use super::configure;
use crate::config_manager::ConfigManager;
use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use polyact_arg0::Arg0DispatchPaths;
use polyact_config::CloudConfigBundleLoader;
use polyact_config::LoaderOverrides;
use polyact_config::NoopThreadConfigLoader;
use polyact_core::config::ConfigBuilder;
use polyact_core::config::ConfigOverrides;
use polyact_core::config::set_project_trust_level;
use polyact_http_client::DestinationPolicy;
use polyact_http_client::HttpClientFactory;
use polyact_http_client::NetworkPermit;
use polyact_http_client::NetworkPolicyDenied;
use polyact_login::AuthCredentialsStoreMode;
use polyact_login::AuthKeyringBackendKind;
use polyact_login::AuthManager;
use polyact_login::PolyActAuth;
use polyact_login::ExternalAuth;
use polyact_login::ExternalAuthFuture;
use polyact_login::ExternalAuthRefreshContext;
use polyact_model_provider::DEFAULT_CHATGPT_BASE_URL;
use polyact_protocol::config_types::TrustLevel;
use pretty_assertions::assert_eq;
use std::sync::Arc;

struct BootstrapExternalAuth(PolyActAuth);

impl ExternalAuth for BootstrapExternalAuth {
    fn resolve(&self) -> ExternalAuthFuture<'_, PolyActAuth> {
        Box::pin(async { Ok(self.0.clone()) })
    }

    fn refresh(&self, _context: ExternalAuthRefreshContext) -> ExternalAuthFuture<'_, PolyActAuth> {
        self.resolve()
    }
}

#[tokio::test]
async fn bootstrap_discovery_survives_identity_installation_but_account_access_is_revoked()
-> anyhow::Result<()> {
    let home = tempfile::tempdir()?;
    let overrides = LoaderOverrides::without_managed_config_for_tests();
    let config = ConfigBuilder::default()
        .polyact_home(home.path().to_path_buf())
        .loader_overrides(overrides.clone())
        .build()
        .await?;
    let policy = EmbeddedNetworkPolicy::load(&overrides).await;
    let auth_config = policy.bind_bootstrap_auth(config.auth_config());
    let bootstrap = auth_config.auth_route_config.http_client_factory().clone();
    let bundle_url =
        polyact_backend_client::Client::new(config.chatgpt_base_url.clone(), bootstrap.clone())
            .config_bundle_url()
            .parse()?;
    let content_url = "https://chatgpt.com/backend-api/codex/responses".parse()?;
    let manager = AuthManager::new(
        home.path().to_path_buf(),
        /*enable_polyact_api_key_env*/ false,
        AuthCredentialsStoreMode::Ephemeral,
        /*forced_chatgpt_workspace_id*/ None,
        Some(config.chatgpt_base_url.clone()),
        AuthKeyringBackendKind::default(),
        auth_config.auth_route_config,
    )
    .await;
    assert!(manager.auth_cached().is_none());

    bootstrap.network_policy().acquire(&bundle_url)?;
    let mut previous_access: Option<(HttpClientFactory, NetworkPermit)> = None;
    for identity in ["bootstrap-account-one", "bootstrap-account-two"] {
        let token = format!(
            "e30.{}.signature",
            URL_SAFE_NO_PAD.encode(serde_json::to_vec(&serde_json::json!({
                "sub": "bootstrap-user",
                "https://api.openai.com/auth": {
                    "chatgpt_user_id": "bootstrap-user",
                    "chatgpt_account_id": identity,
                },
            }))?),
        );
        let auth = PolyActAuth::from_external_chatgpt_tokens(&token, identity, Some("enterprise"))?;
        manager
            .set_external_auth(Arc::new(BootstrapExternalAuth(auth)))
            .await?;

        if let Some((client, permit)) = previous_access.take() {
            assert_eq!(permit.check(), Err(NetworkPolicyDenied::Revoked));
            assert_eq!(
                client.network_policy().acquire(&content_url).err(),
                Some(NetworkPolicyDenied::Revoked)
            );
        }

        // Discovery must remain possible after both initial login and a workspace change.
        bootstrap.network_policy().acquire(&bundle_url)?;
        assert_eq!(
            bootstrap.network_policy().acquire(&content_url).err(),
            Some(NetworkPolicyDenied::Destination)
        );
        assert_eq!(
            manager
                .application_network_policy()
                .acquire(&content_url)
                .err(),
            Some(NetworkPolicyDenied::Unavailable)
        );

        assert!(policy.effective.publish(
            policy.effective.policy().revision(),
            DestinationPolicy::Unrestricted,
        ));
        let client = manager.http_client_factory();
        let permit = client.network_policy().acquire(&content_url)?;
        previous_access = Some((client, permit));
    }

    let (client, permit) = previous_access.expect("the last identity has active account access");
    manager.clear_external_auth();
    assert_eq!(permit.check(), Err(NetworkPolicyDenied::Revoked));
    assert_eq!(
        client.network_policy().acquire(&content_url).err(),
        Some(NetworkPolicyDenied::Revoked)
    );
    assert_eq!(
        manager
            .application_network_policy()
            .acquire(&content_url)
            .err(),
        Some(NetworkPolicyDenied::Unavailable)
    );
    bootstrap.network_policy().acquire(&bundle_url)?;

    // Losing local requirements must still close the bootstrap route.
    policy.local.unavailable(policy.local.policy().revision());
    assert_eq!(
        bootstrap.network_policy().acquire(&bundle_url).err(),
        Some(NetworkPolicyDenied::Unavailable)
    );
    Ok(())
}

#[tokio::test]
async fn startup_reloads_the_callers_selected_project() -> anyhow::Result<()> {
    let temp = tempfile::tempdir()?;
    let root = temp.path().canonicalize()?;
    let home = root.join("home");
    let selected = root.join("selected");
    std::fs::create_dir(&home)?;
    std::fs::create_dir_all(selected.join(".polyact"))?;
    std::fs::create_dir(selected.join(".git"))?;
    set_project_trust_level(&home, &selected, TrustLevel::Trusted)?;
    let selected_url = "https://selected.example/backend-api/";
    let user_config = home.join("config.toml");
    let trust = std::fs::read_to_string(&user_config)?;
    std::fs::write(
        &user_config,
        format!("chatgpt_base_url = '{selected_url}'\n{trust}"),
    )?;
    let project_config = selected.join(".polyact/config.toml");
    std::fs::write(&project_config, "model = 'selected-model'")?;
    let loader_overrides = LoaderOverrides::without_managed_config_for_tests();
    let mut config = Arc::new(
        ConfigBuilder::default()
            .polyact_home(home.clone())
            .harness_overrides(ConfigOverrides {
                cwd: Some(selected.clone()),
                ..Default::default()
            })
            .loader_overrides(loader_overrides.clone())
            .build()
            .await?,
    );
    assert_eq!(config.chatgpt_base_url, selected_url);
    assert_eq!(config.model.as_deref(), Some("selected-model"));
    let manager = ConfigManager::new(
        home,
        Vec::new(),
        loader_overrides,
        /*strict_config*/ true,
        CloudConfigBundleLoader::default(),
        Arg0DispatchPaths::default(),
        Arc::new(NoopThreadConfigLoader),
    );
    let _auth = configure(
        &manager,
        &mut config,
        /*enable_polyact_api_key_env*/ false,
    )
    .await?;
    assert_eq!(
        config.cwd.as_path().canonicalize()?,
        selected.canonicalize()?
    );
    assert_eq!(config.chatgpt_base_url, selected_url);

    let marked = PolyActAuth::from_api_key("sk-proj-fedramp-test-key");
    for (configured_url, expected_url) in [
        (None, "https://gov.chatgpt.com/backend-api/"),
        (Some(DEFAULT_CHATGPT_BASE_URL), DEFAULT_CHATGPT_BASE_URL),
    ] {
        let setting = configured_url
            .map(|url| format!("chatgpt_base_url = '{url}'\n"))
            .unwrap_or_default();
        std::fs::write(&user_config, format!("{setting}{trust}"))?;
        let _auth = configure(
            &manager,
            &mut config,
            /*enable_polyact_api_key_env*/ false,
        )
        .await?;
        assert_eq!(config.chatgpt_backend_url().resolve(&marked), expected_url);
    }

    std::fs::write(&project_config, "[malformed")?;
    let error = configure(
        &manager,
        &mut config,
        /*enable_polyact_api_key_env*/ false,
    )
    .await
    .err()
    .ok_or_else(|| anyhow::anyhow!("embedded startup ignored the selected project"))?;
    assert!(
        error
            .to_string()
            .contains("Error parsing project config file")
    );
    Ok(())
}
