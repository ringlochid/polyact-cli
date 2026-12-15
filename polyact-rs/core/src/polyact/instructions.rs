//! Native context carried into P prompts. History, base instructions and the
//! tool declarations (including the full Code Mode catalog) have separate
//! owners. In particular, history is never a source of trusted instructions.

mod skills;

use crate::context::ContextualUserFragment;
use crate::context::DeveloperInstructions;
use crate::context::UserInstructions;
use crate::session::session::Session;
use crate::session::step_context::StepContext;
use polyact_protocol::error::Result;
use polyact_protocol::models::ContentItem;
use polyact_protocol::models::ResponseItem;
use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::sync::Arc;

/// Only project, date and role may be frozen by the process. Rebuild the
/// remaining facts on every step, including after an approval policy change.
pub(crate) struct NativeInstructions {
    pub(crate) accepts_images: bool,
    pub(crate) project: String,
    pub(crate) date: String,
    pub(crate) role: String,
    pub(crate) dynamic: Vec<ResponseItem>,
}

const ENVIRONMENT: &[&str] = &[
    "permissions",
    "approved_command_prefixes",
    "managed_developer_instructions",
    "environments",
];

const WORKER_CAPABILITIES: &[&str] = &[
    "tools",
    "apps_instructions",
    "plugins_instructions",
    "environments_instructions",
];

pub(crate) async fn capture(
    sess: &Arc<Session>,
    step: &StepContext,
    scheduler: bool,
    request: &str,
) -> Result<NativeInstructions> {
    let world = sess.build_world_state_for_step(step, true).await?;
    let (mut dynamic, date) = world.render_sections_without_roster(ENVIRONMENT);
    if let Some(memory) = sess
        .services
        .thread_extension_data
        .get::<super::MemoryTools>()
        && let Some(access) = sess
            .services
            .thread_extension_data
            .get::<super::MemoryAccess>()
        && !memory.executors.is_empty()
    {
        let mut facts = String::from(
            "Long-term memory is shared across sessions. The process log covers this session.",
        );
        if access.read {
            facts.push_str(" The memories tools can list, search and read historical records. They may be stale. Current evidence and the user's latest instructions take precedence.");
        }
        if access.append {
            facts.push_str(" Only the scheduler can add a note, for an explicit user request to remember, correct or forget something. Consolidation applies notes later.");
        } else {
            facts.push_str(" Your memory access is read-only. Do not change memory files.");
        }
        dynamic.push(DeveloperInstructions::new(facts).render_fragment().into());
        if let Some(summary) = &memory.summary {
            dynamic.push(super::context::user_text(format!(
                "<historical_memory>\n{summary}\n</historical_memory>\n"
            )));
        }
    }
    let project = step
        .loaded_agents_md
        .as_ref()
        .map(|md| md.text())
        .unwrap_or_default();
    let mut role = Vec::new();
    if let Some(instructions) = &step.turn.developer_instructions
        && !instructions.trim().is_empty()
    {
        role.push(instructions.clone());
    }
    if scheduler {
        // This can change between turns, including when resuming a saved role prefix.
        let preference = super::prompt::scheduler_preferences(
            step.turn.config.scheduler_follow_up,
            step.turn.config.scheduler_response_detail,
        );
        dynamic.push(
            DeveloperInstructions::new(preference)
                .render_fragment()
                .into(),
        );
        if let Some(summary) = mcp_summary(step.mcp.tools()) {
            role.push(summary);
        }
    } else {
        if step.turn.config.include_environment_context
            && step
                .turn
                .config
                .features
                .enabled(polyact_features::Feature::DeferEnvironmentContext)
        {
            // Deferred native environment context lists IDs only. The worker
            // still needs to know its actual worktree before its first tool.
            for environment in step.environments.turn_environments() {
                let cwd = environment.cwd().inferred_native_path_string();
                let id = &environment.selection.environment_id;
                dynamic.push(
                    DeveloperInstructions::new(format!("Working directory in {id:?}: {cwd:?}"))
                        .render_fragment()
                        .into(),
                );
            }
        }
        let (capabilities, _) = world.render_sections_without_roster(WORKER_CAPABILITIES);
        for item in capabilities {
            if let ResponseItem::Message {
                role: source,
                content,
                ..
            } = item
                && source == "developer"
            {
                for part in content {
                    if let ContentItem::InputText { text } = part {
                        role.push(text);
                    }
                }
            }
        }
        // Skill paths and available roots can differ across working trees.
        let (worker, _) = world.render_sections_without_roster(&[
            "command_sessions",
            "host_skills",
            "skills",
            "cloud_skills",
        ]);
        dynamic.extend(worker);
        dynamic.extend(skills::for_worker(sess, step, request).await);
    }
    Ok(NativeInstructions {
        accepts_images: step
            .settings
            .model_info
            .input_modalities
            .contains(&polyact_protocol::openai_models::InputModality::Image),
        project,
        date: date.unwrap_or_default(),
        role: role.join("\n\n"),
        dynamic,
    })
}

/// Resolve only attachments belonging to user events taken at wake start.
/// Neither quoted log text nor an image ID typed in a message grants access
/// to the pixels of a different message. Preserve event and attachment order.
pub(super) fn wake_images(
    view: &super::state::View,
    events: &[super::state::Event],
    accepts_images: bool,
) -> Vec<ContentItem> {
    let mut parts = Vec::new();
    for event in events {
        let super::state::Event::User { id, .. } = event else {
            continue;
        };
        for index in 1.. {
            let key = format!("{id}-image-{index}");
            let Some(image @ ContentItem::InputImage { .. }) = view.images.get(&key) else {
                break;
            };
            if !accepts_images {
                return vec![ContentItem::InputText {
                    text: "This scheduler model accepts text only. User images are available by reference through send.images.".into(),
                }];
            }
            parts.push(ContentItem::InputText {
                text: format!("Attachment {key} from {id}:"),
            });
            parts.push(image.clone());
        }
    }
    parts
}

/// Only names already advertised to the model are suitable for summarizing a
/// service. No command, transport, raw schema, free-form server text or config.
fn mcp_summary(tools: &[polyact_mcp::ToolInfo]) -> Option<String> {
    let mut services = BTreeMap::<&str, BTreeSet<&str>>::new();
    for tool in tools {
        if polyact_mcp::tool_is_model_visible(tool) {
            services
                .entry(&tool.callable_namespace)
                .or_default()
                .insert(&tool.callable_name);
        }
    }
    if services.is_empty() {
        return None;
    }
    let mut lines = vec!["MCP services available to threads:".to_owned()];
    for (name, tools) in services {
        let examples = tools.into_iter().take(3).collect::<Vec<_>>().join(", ");
        lines.push(format!("- {name} provides {examples}."));
    }
    Some(lines.join("\n"))
}

/// Insert after the shared log, before any question or reply. A resumed or
/// compacted context may have no log, in which case log_end is zero.
pub(crate) fn apply(
    input: &mut Vec<ResponseItem>,
    project: &str,
    role: &str,
    dynamic: Vec<ResponseItem>,
    log_end: usize,
) {
    let mut prefix = Vec::<ResponseItem>::new();
    if !project.trim().is_empty() {
        prefix.push(
            UserInstructions {
                directory: None,
                text: project.to_owned(),
            }
            .render_fragment()
            .into(),
        );
    }
    if !role.trim().is_empty() {
        prefix.push(DeveloperInstructions::new(role).render_fragment().into());
    }
    let at = log_end.min(input.len());
    input.splice(at..at, dynamic);
    input.splice(..0, prefix);
}

/// Keep the changing end of the scheduler log in the same final user
/// message as the state snapshot. Neither the growing log nor the snapshot
/// can change role. Only move content out of synthetic, unlabelled user
/// messages. Native developer items and subsequent replies stay untouched.
pub(super) fn pack_scheduler_tail(
    input: &mut Vec<ResponseItem>,
    question_at: usize,
    dynamic_len: usize,
    log_items: usize,
) {
    let Some(dynamic_at) = question_at.checked_sub(dynamic_len) else {
        return;
    };
    if dynamic_at < log_items || question_at >= input.len() {
        return;
    }
    let mut at = question_at;
    if log_items == 2 {
        let tail = dynamic_at - 1;
        let (prefix, rest) = input.split_at_mut(question_at);
        let ResponseItem::Message { content, role, .. } = &mut rest[0] else {
            return;
        };
        if role != "user" {
            return;
        }
        let ResponseItem::Message {
            content: block,
            role,
            ..
        } = &mut prefix[tail]
        else {
            return;
        };
        if role != "user" {
            return;
        }
        content.splice(0..0, block.drain(..));
        input.remove(tail);
        at -= 1;
    }
    if dynamic_len != 0 {
        let (prefix, rest) = input.split_at_mut(at);
        if let ResponseItem::Message {
            id: None,
            status: None,
            phase: None,
            encrypted_content: None,
            internal_chat_message_metadata_passthrough: None,
            role,
            content,
        } = &mut prefix[at - 1]
            && role == "user"
            && let ResponseItem::Message {
                content: question, ..
            } = &mut rest[0]
        {
            question.splice(0..0, content.drain(..));
            input.remove(at - 1);
        }
    }
}

#[cfg(test)]
mod tests;
