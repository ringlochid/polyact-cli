//! Keep the final settings request ahead of the queued user input that follows
//! a picker. Only report acceptance after this process confirms the change.

use super::App;
use crate::app_event::AppEvent;
use crate::app_server_session::AppServerSession;
use crate::chatwidget::polyact_model::Action;
use polyact_app_server_protocol::ClientRequest;
use polyact_app_server_protocol::PolyActSettingsSetParams;
use polyact_app_server_protocol::PolyActSettingsSetResponse;
use polyact_app_server_protocol::PolyActStatusReadParams;
use polyact_app_server_protocol::PolyActStatusReadResponse;
use polyact_protocol::ThreadId;
use std::time::Duration;
use tokio::time::timeout;

const SETTINGS_TIMEOUT: Duration = Duration::from_secs(5);

impl App {
    pub(super) async fn handle_polyact_model(
        &mut self,
        server: &mut AppServerSession,
        thread_id: ThreadId,
        action: Action,
    ) {
        if self.chat_widget.thread_id() != Some(thread_id) || !self.chat_widget.is_polyact() {
            return;
        }
        if !matches!(action, Action::Status(_) | Action::StatusReady(..))
            && let Some(error) = self.chat_widget.model_picker_unavailable()
        {
            self.chat_widget.add_error_message(error);
            return;
        }
        match action {
            Action::Status(backend) => {
                if backend.is_some_and(|id| id != server.backend_id()) {
                    return;
                }
                let request = ClientRequest::PolyActStatusRead {
                    request_id: server.next_request_id(),
                    params: PolyActStatusReadParams {
                        thread_id: thread_id.to_string(),
                    },
                };
                let source = server.backend_id();
                let client = server.request_handle();
                let tx = self.app_event_tx.clone();
                tokio::spawn(async move {
                    let snapshot = match timeout(
                        SETTINGS_TIMEOUT,
                        client.request_typed::<PolyActStatusReadResponse>(request),
                    )
                    .await
                    {
                        Ok(result) => result
                            .map_err(|error| format!("Could not read process usage ({error})")),
                        Err(_) => Err("Process status timed out. Retry /status.".into()),
                    };
                    tx.send(AppEvent::PolyActModel {
                        thread_id,
                        action: Box::new(Action::StatusReady(source, snapshot)),
                    });
                });
            }
            Action::StatusReady(source, snapshot) => {
                if source == server.backend_id() && self.chat_widget.no_modal_or_popup_active() {
                    self.chat_widget.show_polyact_status(snapshot);
                }
            }
            Action::Pick(role) => self.chat_widget.open_polyact_role_models(role),
            Action::Window(choice) => self.chat_widget.open_polyact_window(choice),
            Action::Custom(choice) => self
                .chat_widget
                .open_polyact_custom_window(thread_id, choice),
            Action::InvalidWindow(choice) => {
                self.chat_widget.add_error_message(
                    "Enter a positive whole number of tokens. No settings changed.".into(),
                );
                self.chat_widget
                    .open_polyact_custom_window(thread_id, choice);
            }
            Action::Save(choice, window) => {
                let label = choice.label();
                let request = ClientRequest::PolyActSettingsSet {
                    request_id: server.next_request_id(),
                    params: PolyActSettingsSetParams {
                        thread_id: thread_id.to_string(),
                        role: choice.role.wire().to_owned(),
                        model: choice.model,
                        effort: choice.effort.map(|effort| effort.to_string()),
                        window,
                    },
                };
                // Preserve submission order: input immediately after a picker
                // should not overtake the model selection. Bound a stalled RPC.
                match timeout(
                    SETTINGS_TIMEOUT,
                    server
                        .request_handle()
                        .request_typed::<PolyActSettingsSetResponse>(request),
                )
                .await
                {
                    Ok(Ok(_)) => {
                        let limit = window.map_or_else(
                            || "model default window".to_owned(),
                            |n| format!("up to {n} tokens"),
                        );
                        self.chat_widget.add_info_message(
                            format!("{label} · {limit}. Applies from the next node."),
                            None,
                        );
                    }
                    Ok(Err(error)) => self.chat_widget.add_error_message(format!(
                        "Could not save the model settings for this process: {error}"
                    )),
                    Err(_) => self.chat_widget.add_error_message(
                        "Model change not confirmed. Check /status before sending more work."
                            .into(),
                    ),
                }
            }
        }
    }
}
