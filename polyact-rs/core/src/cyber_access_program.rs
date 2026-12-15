// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Forward explicit programs while leaving entitlement and model policy to the server.

use polyact_api::AccessPrograms;
use polyact_features::Feature;
use polyact_login::PolyActAuth;
use polyact_protocol::error::PolyActErr;
use polyact_protocol::error::Result;
use polyact_protocol::turn_input::CyberAccessProgram;
use std::sync::Arc;

pub use crate::session::turn_context::ContinuationCyberAccessProgram;
pub(crate) use crate::session::turn_context::record_prediction_source;

/// Host requirement for every model request issued by this thread.
///
/// Install in thread extension data before startup and reapply on cold resume.
/// Core snapshots it before extension callbacks; it is not inherited or persisted.
/// Every request must resolve to one listed program; backend authorization remains authoritative.
#[derive(Clone, Debug)]
pub struct RequiredCyberAccessPrograms {
    pub allowed: Vec<CyberAccessProgram>,
}

pub(crate) struct RequiredCyberAccessProgramsSnapshot(pub Arc<RequiredCyberAccessPrograms>);

impl RequiredCyberAccessPrograms {
    /// Read Core's startup snapshot, independent of later edits to the public attachment.
    pub fn for_thread(data: &polyact_extension_api::ExtensionData) -> Option<Arc<Self>> {
        data.get::<RequiredCyberAccessProgramsSnapshot>()
            .map(|snapshot| Arc::clone(&snapshot.0))
    }
}

/// Configured support for explicit Cyber programs on API-key requests.
#[derive(Clone, Copy, Debug)]
pub enum ApiKeyCyberAccessPrograms {
    UnsupportedProvider,
    Disabled,
    Enabled,
}

impl ApiKeyCyberAccessPrograms {
    /// Captures the same provider and feature policy used by ordinary model requests.
    pub fn from_config(config: &crate::config::Config) -> Self {
        Self::for_provider(
            &config.model_provider,
            &config.model_provider_id,
            &config.features,
        )
    }

    /// Resolves API-key policy for the provider that will receive the request.
    pub fn for_provider(
        provider: &polyact_model_provider_info::ModelProviderInfo,
        provider_id: &str,
        features: &polyact_features::Features,
    ) -> Self {
        if !provider.supports_cyber_access_programs(provider_id) {
            Self::UnsupportedProvider
        } else if features.enabled(Feature::ApiKeyCyberAccessPrograms) {
            Self::Enabled
        } else {
            Self::Disabled
        }
    }
}

pub(crate) fn for_provider(
    config: &crate::config::Config,
    program: Option<CyberAccessProgram>,
) -> Option<CyberAccessProgram> {
    program.filter(|_| {
        config
            .model_provider
            .supports_cyber_access_programs(&config.model_provider_id)
    })
}

/// Resolves an explicit program using the request's current authentication.
pub fn for_auth(
    auth: Option<&PolyActAuth>,
    program: Option<CyberAccessProgram>,
    policy: ApiKeyCyberAccessPrograms,
) -> Result<Option<AccessPrograms>> {
    let Some(program) = program else {
        return Ok(None);
    };
    let Some(auth) = auth else {
        return Ok(None);
    };
    if auth.is_chatgpt_auth() || matches!(auth, PolyActAuth::Headers(_)) {
        return Ok(Some(program.into()));
    }
    if !auth.is_api_key_auth() {
        return Ok(None);
    }
    match policy {
        ApiKeyCyberAccessPrograms::UnsupportedProvider => Ok(None),
        ApiKeyCyberAccessPrograms::Disabled => Err(PolyActErr::InvalidRequest(
            "Cyber access programs are disabled for this API-key session.".to_owned(),
        )),
        ApiKeyCyberAccessPrograms::Enabled => Ok(Some(program.into())),
    }
}
