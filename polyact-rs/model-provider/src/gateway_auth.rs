// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Resolves credentials for a gateway, using its configured exporter or OAuth session.

use std::sync::Arc;

use crate::ProviderUnauthorizedRecovery;
use crate::gateway_export::GatewayExport;
use polyact_login::AuthManager;
use polyact_login::AuthRuntimeConfig;
use polyact_login::GatewayAuthError;
use polyact_login::OAuthSessionManager;
use polyact_model_provider_info::GatewayOAuthConfig;
use polyact_model_provider_info::GatewayOAuthSettings;
use polyact_model_provider_info::ModelProviderInfo;
use polyact_protocol::error::PolyActErr;
use polyact_protocol::error::PolyActErrorDetails;
use polyact_protocol::error::Result;

/// Resolves gateway request credentials and exposes the optional interactive OAuth session.
#[derive(Debug)]
pub struct GatewayAuthManager(GatewayCredentialSource);

#[derive(Debug)]
enum GatewayCredentialSource {
    Export(Arc<GatewayExport>),
    OAuth(Arc<OAuthSessionManager>),
}

impl GatewayAuthManager {
    /// Share the inference session and credential store with another gateway client.
    pub fn shared_oauth_session(
        settings: &GatewayOAuthSettings,
        runtime: &AuthRuntimeConfig,
    ) -> std::io::Result<Arc<OAuthSessionManager>> {
        crate::shared_state::process_shared_state().gateway_oauth_session(settings, runtime)
    }

    pub(crate) fn new(
        provider: &ModelProviderInfo,
        config: &GatewayOAuthConfig,
        owner: &Arc<AuthManager>,
    ) -> std::result::Result<Self, String> {
        let state = crate::shared_state::process_shared_state();
        let source = match config {
            GatewayOAuthConfig::Export {
                credential_export, ..
            } => GatewayCredentialSource::Export(state.gateway_export(
                provider,
                credential_export,
                owner,
            )),
            GatewayOAuthConfig::OAuth(settings) => GatewayCredentialSource::OAuth(
                state
                    .gateway_oauth_session(settings, &owner.runtime_config())
                    .map_err(|_| "failed to create provider OAuth HTTP client".to_string())?,
            ),
        };
        Ok(Self(source))
    }

    pub(crate) async fn prepare_retry(&self) -> ProviderUnauthorizedRecovery {
        match &self.0 {
            GatewayCredentialSource::Export(export) => {
                export.invalidate().await;
                ProviderUnauthorizedRecovery::Recovered
            }
            GatewayCredentialSource::OAuth(_) => ProviderUnauthorizedRecovery::NotConfigured,
        }
    }

    /// The session used for explicit sign-in and OAuth status, when configured.
    pub fn oauth_session(&self) -> Option<Arc<OAuthSessionManager>> {
        match &self.0 {
            GatewayCredentialSource::OAuth(session) => Some(Arc::clone(session)),
            GatewayCredentialSource::Export(_) => None,
        }
    }

    pub(crate) fn without_interactive_login(self: &Arc<Self>) -> Arc<Self> {
        let GatewayCredentialSource::OAuth(session) = &self.0 else {
            return Arc::clone(self);
        };
        Arc::new(Self(GatewayCredentialSource::OAuth(Arc::new(
            session.as_ref().clone().without_interactive_login(),
        ))))
    }

    pub async fn resolve_access_token(&self) -> Result<Arc<str>> {
        match &self.0 {
            GatewayCredentialSource::Export(export) => export.token().await,
            GatewayCredentialSource::OAuth(session) => session
                .resolve_access_token()
                .await
                .map(Arc::from)
                .map_err(gateway_auth_error),
        }
    }
}

fn gateway_auth_error(error: std::io::Error) -> PolyActErr {
    if let Some(login_error) = error
        .get_ref()
        .and_then(|source| source.downcast_ref::<GatewayAuthError>())
    {
        return match login_error {
            GatewayAuthError::LoginRequired => {
                PolyActErrorDetails::GatewayLoginRequired(login_error.to_string()).into()
            }
            GatewayAuthError::LoginInProgress => PolyActErr::InvalidRequest(login_error.to_string()),
        };
    }
    // Issuer errors may echo arbitrary credentials from configured URLs. Keep the
    // diagnostic safe and bounded, preserving retries for transient failures.
    PolyActErr::Io(std::io::Error::new(
        error.kind(),
        "Gateway OAuth authentication failed; check the gateway configuration and credential store.",
    ))
}
