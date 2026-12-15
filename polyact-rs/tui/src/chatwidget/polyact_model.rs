//! The native catalog and effort picker sit between two process-only choices.
//! No role setting reaches the ordinary session/default model update path.

use super::model_popups::MODEL_OPTIONS_VIEW_ID;
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Role {
    Scheduler,
    Threads,
}

impl Role {
    pub(crate) fn label(self) -> &'static str {
        match self {
            Self::Scheduler => "Scheduler",
            Self::Threads => "Threads",
        }
    }

    pub(crate) fn wire(self) -> &'static str {
        match self {
            Self::Scheduler => "scheduler",
            Self::Threads => "thread",
        }
    }
}

#[derive(Debug, Clone)]
pub(crate) struct Choice {
    pub(crate) role: Role,
    pub(crate) model: String,
    pub(crate) effort: Option<ReasoningEffortConfig>,
}

impl Choice {
    pub(crate) fn label(&self) -> String {
        let effort = self
            .effort
            .as_ref()
            .map_or("default", ReasoningEffortConfig::as_str);
        format!("{} · {} · {effort}", self.role.label(), self.model)
    }
}

#[derive(Debug, Clone)]
pub(crate) enum Action {
    Status(Option<crate::backend_id::BackendId>),
    StatusReady(
        crate::backend_id::BackendId,
        std::result::Result<polyact_app_server_protocol::PolyActStatusReadResponse, String>,
    ),
    Pick(Role),
    Window(Choice),
    Custom(Choice),
    Save(Choice, Option<u64>),
    InvalidWindow(Choice),
}

fn window_action(choice: Choice, value: &str) -> Action {
    match value.trim().parse::<u64>() {
        Ok(n) if n > 0 && i64::try_from(n).is_ok() => Action::Save(choice, Some(n)),
        _ => Action::InvalidWindow(choice),
    }
}

impl ChatWidget {
    pub(super) fn request_polyact_status(&mut self) {
        let Some(thread_id) = self.thread_id() else {
            self.show_polyact_status(Err("Process is still starting.".into()));
            return;
        };
        // This is an owner-scoped read. A pending provider choice must not
        // prevent the user from inspecting current usage.
        self.app_event_tx.send(AppEvent::PolyActModel {
            thread_id,
            action: Box::new(Action::Status(self.model_catalog.backend)),
        });
    }

    pub(crate) fn show_polyact_status(
        &mut self,
        snapshot: std::result::Result<
            polyact_app_server_protocol::PolyActStatusReadResponse,
            String,
        >,
    ) {
        let quota_request = self.should_prefetch_rate_limits().then(uuid::Uuid::new_v4);
        self.show_status_with_process(quota_request, Some(snapshot));
        if let Some(request_id) = quota_request {
            self.app_event_tx.send(AppEvent::RefreshRateLimits {
                origin: RateLimitRefreshOrigin::StatusCommand { request_id },
            });
        }
    }

    pub(crate) fn finish_polyact_model_picker(&mut self) {
        if self.no_modal_or_popup_active() {
            self.polyact_model_role = None;
        }
    }

    pub(super) fn open_polyact_model_roles(
        &mut self,
        inline: Option<(String, ReasoningEffortConfig)>,
    ) {
        if self.thread_id().is_none() {
            self.add_info_message(
                "The process is still starting. Try /model again shortly.".into(),
                None,
            );
            return;
        }
        self.polyact_model_role = None;
        let items = [Role::Scheduler, Role::Threads]
            .into_iter()
            .map(|role| {
                let action = match &inline {
                    Some((model, effort)) => {
                        self.polyact_window_action(role, model.clone(), Some(effort.clone()))
                    }
                    None => self.polyact_model_action(Action::Pick(role)),
                };
                SelectionItem {
                    name: role.label().to_owned(),
                    description: Some(
                        match role {
                            Role::Scheduler => "Coordinate work and reply to you.",
                            Role::Threads => "Work on the questions the scheduler sends.",
                        }
                        .to_owned(),
                    ),
                    actions: vec![action],
                    dismiss_parent_on_child_accept: true,
                    ..Default::default()
                }
            })
            .collect();
        self.bottom_pane.show_selection_view(SelectionViewParams {
            view_id: Some(MODEL_OPTIONS_VIEW_ID),
            title: Some("Choose a role".into()),
            subtitle: Some("Changes apply from the next node in this process.".into()),
            items,
            ..SelectionViewParams::picker()
        });
    }

    fn polyact_model_action(&self, action: Action) -> SelectionAction {
        let scoped = self.scope_model_picker_event();
        let owner = self.thread_id();
        Box::new(move |tx| {
            if let Some(thread_id) = owner {
                tx.send(scoped(AppEvent::PolyActModel {
                    thread_id,
                    action: Box::new(action.clone()),
                }));
            }
        })
    }

    pub(super) fn polyact_window_action(
        &self,
        role: Role,
        model: String,
        effort: Option<ReasoningEffortConfig>,
    ) -> SelectionAction {
        self.polyact_model_action(Action::Window(Choice {
            role,
            model,
            effort,
        }))
    }

    pub(crate) fn open_polyact_role_models(&mut self, role: Role) {
        self.polyact_model_role = Some(role);
        self.open_model_preset_picker();
    }

    pub(crate) fn open_polyact_window(&mut self, choice: Choice) {
        let label = choice.label();
        let default = self.polyact_model_action(Action::Save(choice.clone(), None));
        let custom = self.polyact_model_action(Action::Custom(choice));
        self.bottom_pane.show_selection_view(SelectionViewParams {
            view_id: Some(MODEL_OPTIONS_VIEW_ID),
            title: Some("Choose a context window".into()),
            subtitle: Some(format!(
                "{label} · The process uses the smaller of the two limits."
            )),
            items: vec![
                SelectionItem {
                    name: "Model default".into(),
                    description: Some("Use the model’s available context window.".into()),
                    actions: vec![default],
                    dismiss_on_select: true,
                    ..Default::default()
                },
                SelectionItem {
                    name: "Custom limit…".into(),
                    description: Some("Set a smaller window in tokens.".into()),
                    actions: vec![custom],
                    dismiss_parent_on_child_accept: true,
                    ..Default::default()
                },
            ],
            ..SelectionViewParams::picker()
        });
    }

    pub(crate) fn open_polyact_custom_window(&mut self, thread_id: ThreadId, choice: Choice) {
        let tx = self.app_event_tx.clone();
        let scoped = self.scope_model_picker_event();
        self.bottom_pane.show_text_prompt(
            CustomPromptView::new(
                "Context window in tokens".into(),
                "Enter a positive whole number, e.g. 64000".into(),
                String::new(),
                Some(choice.label()),
                Box::new(move |value| {
                    tx.send(scoped(AppEvent::PolyActModel {
                        thread_id,
                        action: Box::new(window_action(choice.clone(), &value)),
                    }));
                }),
            )
            .with_view_id(MODEL_OPTIONS_VIEW_ID),
        );
    }
}
