//! Reuse native selection and environment-aware reads. The caller supplies
//! only the skill references forwarded in this node's question.

use crate::connectors;
use crate::context::ContextualUserFragment;
use crate::mentions::build_connector_slug_counts;
use crate::session::session::Session;
use crate::session::step_context::StepContext;
use polyact_connectors::AppToolPolicyEvaluator;
use polyact_extension_api::TurnInputContext;
use polyact_extension_api::TurnInputEnvironment;
use polyact_file_system::EnvironmentAccess;
use polyact_protocol::models::ResponseItem;
use polyact_protocol::user_input::UserInput;
use polyact_skills::collect_explicit_skill_mentions;
use polyact_skills::extract_tool_mentions;
use polyact_skills_extension::HostSkillsSnapshot;
use polyact_skills_extension::InjectedHostSkillPrompts;
use tokio::sync::OnceCell;

#[derive(Default)]
struct StepSkills(OnceCell<Vec<ResponseItem>>);

pub(super) async fn for_worker(
    sess: &Session,
    step: &StepContext,
    request: &str,
) -> Vec<ResponseItem> {
    // Share retries only within this access snapshot. A new step may have
    // different permissions, disabled paths, or filesystem bindings.
    let cache = step.extension_data.get_or_init(StepSkills::default);
    cache
        .0
        .get_or_init(|| load(sess, step, request))
        .await
        .clone()
}

fn references(request: &str) -> Vec<UserInput> {
    request
        .split_whitespace()
        .filter_map(|word| {
            let name = word.strip_prefix('$')?;
            if !extract_tool_mentions(word).contains_plain_name(name) {
                return None;
            }
            Some(UserInput::Text {
                text: word.to_owned(),
                text_elements: Vec::new(),
            })
        })
        .collect()
}

async fn load(sess: &Session, step: &StepContext, request: &str) -> Vec<ResponseItem> {
    let input = references(request);
    let turn = &step.turn;
    let access = step.environments();
    let context = TurnInputContext {
        step_store: &step.extension_data,
        turn_id: turn.sub_id.clone(),
        user_input: &input,
        environments: access
            .iter()
            .map(|(environment, fs)| TurnInputEnvironment {
                environment_id: environment.selection.environment_id.clone(),
                cwd: environment.cwd().clone(),
                fs,
            })
            .collect(),
    };

    // Some registries supply the catalog at turn input, others as a world
    // state section. Only the skills provider's typed output is eligible.
    let mut items = Vec::new();
    for contributor in sess.services.extensions.turn_input_contributors() {
        let fragments = contributor
            .contribute(
                context.clone(),
                None,
                &sess.services.session_extension_data,
                &sess.services.thread_extension_data,
                &turn.extension_data,
            )
            .await;
        for fragment in fragments {
            match fragment.content_kind().0.as_str() {
                "skills.catalog" | "skills.selected_skill_instructions" => {
                    items.push(fragment.into_boxed_response_item());
                }
                _ => {}
            }
        }
    }

    // The host can supply skills independently of the extension. Honor the
    // same disabled paths, ambiguous names and executor/cloud precedence as S.
    if input.is_empty() {
        return items;
    }
    let Some(snapshot) = HostSkillsSnapshot::for_step(&step.extension_data, &turn.extension_data)
    else {
        return items;
    };
    let connector_counts = if turn.apps_enabled() {
        let catalog = polyact_connectors::merge::merge_plugin_connectors_with_accessible(
            step.mcp
                .config()
                .connector_snapshot
                .connector_ids()
                .iter()
                .map(|id| id.0.clone()),
            connectors::accessible_connectors_from_mcp_tools(step.mcp.tools()),
        );
        let enabled = AppToolPolicyEvaluator::new(&turn.config.config_layer_stack)
            .apply_app_enabled_state(catalog);
        build_connector_slug_counts(&enabled)
    } else {
        Default::default()
    };
    let mut selected =
        collect_explicit_skill_mentions(&input, snapshot.outcome(), &connector_counts);
    if let Some(injected) = turn.extension_data.get::<InjectedHostSkillPrompts>() {
        selected.retain(|skill| {
            !injected.contains_path(&skill.path_to_skills_md.inferred_native_path_string())
        });
    }
    let accessors = access
        .iter()
        .map(|(_, fs)| fs as &dyn EnvironmentAccess)
        .collect::<Vec<_>>();
    let host = snapshot.load_skill_prompts(&selected, &accessors).await;
    items.extend(
        host.fragments
            .into_iter()
            .map(ContextualUserFragment::into_boxed_response_item),
    );
    items
}

#[cfg(test)]
mod tests {
    use super::references;
    use polyact_protocol::user_input::UserInput;
    use pretty_assertions::assert_eq;

    #[test]
    fn only_explicit_skill_references_reach_the_native_matcher() {
        let request = "secret ordinary words, file:///path $skill-name $../other $ $plugin:task";
        assert_eq!(
            references(request),
            ["$skill-name", "$plugin:task"].map(|name| UserInput::Text {
                text: name.to_owned(),
                text_elements: Vec::new()
            })
        );
    }
}
