// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use super::ContextualUserFragment;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::ContentItemKind;
use polyact_protocol::models::input_text;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct GuardianFollowupReviewReminder {
    pub(crate) deny_threshold_basis_points: Option<u16>,
}

impl ContextualUserFragment for GuardianFollowupReviewReminder {
    fn content_kind(&self) -> ContentItemKind {
        ContentItemKind("guardian.followup_review_reminder".to_string())
    }

    fn role(&self) -> &'static str {
        "developer"
    }

    fn markers(&self) -> (&'static str, &'static str) {
        Self::type_markers()
    }

    fn type_markers() -> (&'static str, &'static str) {
        ("", "")
    }

    fn body(&self) -> ContentItem {
        input_text(polyact_guardian_reviewer::guardian_followup_review_reminder(
            self.deny_threshold_basis_points,
        ))
    }
}
