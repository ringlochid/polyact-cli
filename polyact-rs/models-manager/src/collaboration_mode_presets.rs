// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use polyact_prompts::ResolvedModelMessages;
use polyact_protocol::config_types::CollaborationModeMask;
use polyact_protocol::config_types::ModeKind;
use polyact_protocol::openai_models::ReasoningEffort;

pub fn builtin_collaboration_mode_presets() -> Vec<CollaborationModeMask> {
    let messages = ResolvedModelMessages::bundled().collaboration_modes();
    vec![
        CollaborationModeMask {
            name: ModeKind::Plan.display_name().to_string(),
            mode: Some(ModeKind::Plan),
            model: None,
            reasoning_effort: Some(Some(ReasoningEffort::Medium)),
            developer_instructions: Some(Some(messages.plan.text().to_string())),
        },
        CollaborationModeMask {
            name: ModeKind::Default.display_name().to_string(),
            mode: Some(ModeKind::Default),
            model: None,
            reasoning_effort: None,
            developer_instructions: Some(Some(messages.default.text().to_string())),
        },
    ]
}

#[cfg(test)]
#[path = "collaboration_mode_presets_tests.rs"]
mod tests;
