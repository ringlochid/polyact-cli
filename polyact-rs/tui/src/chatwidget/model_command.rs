// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Validate inline choices before selecting a session model or a process role.

use super::ChatWidget;
use super::session_model_selection::AstraModelPickerAction;
use super::slash_command_args;
use crate::app_event::AppEvent;
use crate::history_cell;
use polyact_protocol::config_types::SERVICE_TIER_DEFAULT_REQUEST_VALUE;
use polyact_protocol::openai_models::ModelPreset;
use polyact_protocol::openai_models::ReasoningEffort;

#[derive(Default)]
struct ModelCommandArgs {
    model: Option<String>,
    effort: Option<String>,
    speed: Option<String>,
}

struct ModelCommand {
    model: String,
    effort: ReasoningEffort,
    service_tier: Option<String>,
}

fn parse_model_command_args(args: &str, process: bool) -> Result<ModelCommandArgs, String> {
    let parsed =
        slash_command_args::parse_settings(args, crate::slash_command::SlashCommand::Model)?;
    if let Some(unexpected) = parsed.positionals.get(1) {
        if process {
            return Err(format!(
                "Unexpected argument '{unexpected}'. Use /model <name> [--reasoning=<level>]."
            ));
        }
        return Err(format!(
            "Unexpected argument '{unexpected}'. Use '--reasoning=<level>' or '--speed=<tier>'."
        ));
    }
    Ok(ModelCommandArgs {
        model: parsed.positionals.first().cloned(),
        effort: parsed.value("--reasoning").map(str::to_owned),
        speed: parsed.value("--speed").map(str::to_owned),
    })
}

fn resolve_reasoning_effort(
    chat: &ChatWidget,
    args: &ModelCommandArgs,
    model: &ModelPreset,
) -> Result<ReasoningEffort, String> {
    let Some(effort) = args.effort.as_deref() else {
        return Ok(if args.model.is_none() {
            chat.current_reasoning_effort()
                .unwrap_or_else(|| model.default_reasoning_effort.clone())
        } else {
            model.default_reasoning_effort.clone()
        });
    };
    let supported = if model.supported_reasoning_efforts.is_empty() {
        (model.default_reasoning_effort.as_str() == effort)
            .then_some(&model.default_reasoning_effort)
    } else {
        model
            .supported_reasoning_efforts
            .iter()
            .find(|option| option.effort.as_str() == effort)
            .map(|option| &option.effort)
    };
    supported.cloned().ok_or_else(|| {
        let available = if model.supported_reasoning_efforts.is_empty() {
            model.default_reasoning_effort.to_string()
        } else {
            model
                .supported_reasoning_efforts
                .iter()
                .map(|option| option.effort.to_string())
                .collect::<Vec<_>>()
                .join(", ")
        };
        format!(
            "Reasoning level '{effort}' is unavailable for {}. Available: {available}.",
            model.model
        )
    })
}

fn resolve_service_tier(
    chat: &ChatWidget,
    speed: Option<&str>,
    model: &ModelPreset,
) -> Result<Option<String>, String> {
    let Some(speed) = speed else {
        return Ok(None);
    };
    if speed == "standard" {
        return Ok(Some(SERVICE_TIER_DEFAULT_REQUEST_VALUE.to_string()));
    }
    if chat.allows_unadvertised_speed(speed) {
        return Ok(Some(speed.to_owned()));
    }
    let tier = chat
        .model_speed_tiers(model)
        .find(|tier| tier.id == speed || tier.name.eq_ignore_ascii_case(speed));
    tier.map(|tier| Some(tier.id.clone())).ok_or_else(|| {
        let available = std::iter::once("standard".to_string())
            .chain(chat.model_speed_tiers(model).map(|tier| tier.id.clone()))
            .collect::<Vec<_>>()
            .join(", ");
        format!(
            "Speed '{speed}' is unavailable for {}. Available: {available}.",
            model.model
        )
    })
}

fn resolve_model_command(chat: &ChatWidget, args: &str) -> Result<ModelCommand, String> {
    let args = parse_model_command_args(args, chat.is_polyact())?;
    if chat.thread_id().is_none() {
        return Err("Session is still starting; try /model again in a moment.".into());
    }
    if chat.restrict_model_picker_to_luna_reserve() {
        return Err(
            "Model arguments are unavailable while using Reserve. Use /model to adjust effort."
                .into(),
        );
    }
    if let Some(message) = chat.model_picker_unavailable() {
        return Err(message);
    }
    if chat.is_polyact() && (args.model.is_none() || args.speed.is_some()) {
        return Err(
            "Use /model or /model <name> [--reasoning=<level>] to configure a process role.".into(),
        );
    }
    let model_name = args
        .model
        .clone()
        .unwrap_or_else(|| chat.selected_model_and_effort().0);
    // Provider-qualified Pi models are resolved locally, outside the Responses catalog.
    if model_name.starts_with("pi/") {
        if polyact_models_manager::pi::route(&model_name).is_none() {
            return Err("Unknown Pi model. Run `pa pi list` to see available model IDs.".into());
        }
        if args.speed.is_some() {
            return Err("Specify a Pi model ID without a speed tier.".into());
        }
        let effort = args.effort.as_deref().unwrap_or("none");
        if !matches!(
            effort,
            "none" | "minimal" | "low" | "medium" | "high" | "xhigh" | "max"
        ) {
            return Err(format!("Unknown Pi reasoning effort '{effort}'."));
        }
        return Ok(ModelCommand {
            model: model_name,
            effort: effort.parse()?,
            service_tier: None,
        });
    }
    let Some(model) =
        chat.model_catalog.models().iter().find(|model| {
            model.model == model_name && (args.model.is_none() || model.show_in_picker)
        })
    else {
        return Err(format!(
            "Model '{model_name}' is unavailable. Use /model to see available models."
        ));
    };
    Ok(ModelCommand {
        model: model.model.clone(),
        effort: resolve_reasoning_effort(chat, &args, model)?,
        service_tier: resolve_service_tier(chat, args.speed.as_deref(), model)?,
    })
}

impl ChatWidget {
    pub(super) fn handle_model_command_args(&mut self, args: &str) {
        let command = match resolve_model_command(self, args) {
            Ok(command) => command,
            Err(error) => {
                self.add_error_message(error);
                return;
            }
        };
        let ModelCommand {
            model,
            effort,
            service_tier,
        } = command;
        if self.is_polyact() {
            self.open_polyact_model_roles(Some((model, effort)));
            self.defer_input_until_settings_applied();
            return;
        }
        let warning = self.ultra_reasoning_concurrency_warning(&effort);
        let thread_id = self.sparkle_thread_for_picker_action(&model);
        self.set_queue_autosend_suppressed(/*suppressed*/ true);
        let scoped = self.scope_model_picker_event();
        self.app_event_tx.send(scoped(
            AstraModelPickerAction::SelectSessionModel {
                effort: Some(effort),
                service_tier,
            }
            .into_picker_event(thread_id, model),
        ));
        if let Some(warning) = warning {
            self.app_event_tx
                .send(scoped(AppEvent::InsertHistoryCell(Box::new(
                    history_cell::new_warning_event(warning),
                ))));
        }
    }
}
