// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Binds async and serving assessments to their captured authorization and model policy.
//! A serving assessment lives with its invocation or code cell, without a separate cache.

use crate::PolyActThread;
use crate::GuardianAuthorizationVersion;
use crate::context::GuardianReviewEvidence;
use polyact_protocol::error::Result;

/// Authorization and policy captured for a score; consumers must revalidate before approval.
#[derive(Clone, Debug, PartialEq)]
pub struct ScoreAuthorization {
    pub permissions: polyact_guardian_context::PermissionContext,
    pub settings: polyact_protocol::protocol::ThreadSettingsSnapshot,
    pub environments: Vec<polyact_protocol::protocol::TurnEnvironmentSelection>,
    pub local: GuardianAuthorizationVersion,
    pub review_context_revision: u64,
    pub root: Option<GuardianAuthorizationVersion>,
    pub root_review_context_revision: Option<u64>,
    pub model: Option<std::sync::Arc<polyact_protocol::openai_models::ModelInfo>>,
}

impl ScoreAuthorization {
    /// Checks the captured authorization against the live thread.
    pub async fn is_current(&self, thread: &PolyActThread) -> Result<bool> {
        Self::current(thread, &self.permissions)
            .await
            .map(|current| self == &current)
    }

    /// Captures the thread authorization and policy for the supplied permission evidence.
    pub async fn current(
        thread: &PolyActThread,
        permissions: &polyact_guardian_context::PermissionContext,
    ) -> Result<Self> {
        Self::for_session(&thread.session, permissions).await
    }

    pub(crate) async fn for_session(
        session: &crate::session::session::Session,
        permissions: &polyact_guardian_context::PermissionContext,
    ) -> Result<Self> {
        let root = session.guardian_root_snapshot().await?;
        let history = session.conversation_history_snapshot().await;
        let local = session
            .services
            .thread_extension_data
            .get_or_init(GuardianReviewEvidence::default)
            .authorization_version(history.as_ref());
        Ok(Self {
            permissions: permissions.clone(),
            settings: session.thread_settings_snapshot().await,
            environments: session
                .thread_config_snapshot()
                .await
                .environment_selections()
                .to_vec(),
            local,
            review_context_revision: history.guardian_review_context_revision(),
            root: root.as_ref().map(|snapshot| snapshot.authorization_version),
            root_review_context_revision: root.map(|snapshot| snapshot.review_context_revision),
            model: session
                .services
                .thread_extension_data
                .get::<polyact_protocol::openai_models::ModelInfo>(),
        })
    }
}

/// One final serving value, retained by the issuing tool and any live code cell.
#[derive(Clone)]
pub(crate) struct ServingAssessment {
    pub(crate) requires_review: bool,
    pub(crate) authorization: ScoreAuthorization,
}
