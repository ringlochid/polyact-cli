// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Persists config-panel preferences, applies live-safe values, and handles notification previews.

use super::*;
use crate::config_panel::ConfigPreference;
use crate::config_panel::ConfigToggle;
use crate::config_panel::SchedulerPreference;
use crate::config_panel::SchedulerPreferences;
use crate::config_update::format_config_error;
use crate::legacy_core::config::load_config_toml_with_layer_stack;
use crate::local_settings::LocalSettings;
use polyact_app_server_protocol::RequestId;
use polyact_config::config_toml::SchedulerFollowUp;
use polyact_config::config_toml::SchedulerResponseDetail;
use polyact_protocol::config_types::ReasoningSummary;
use serde::de::IgnoredAny;

#[derive(Clone, Copy)]
pub(super) enum ServerPreference {
    Reasoning(ReasoningSummary),
    Scheduler(SchedulerPreference),
}

impl App {
    pub(super) async fn update_reasoning_summary(
        &mut self,
        server: &AppServerSession,
        requested: Option<polyact_protocol::config_types::ReasoningSummary>,
    ) {
        self.update_server_preferences(server, requested.map(ServerPreference::Reasoning))
            .await;
    }

    pub(super) async fn update_server_preferences(
        &mut self,
        server: &AppServerSession,
        requested: Option<ServerPreference>,
    ) {
        let result = tokio::time::timeout(std::time::Duration::from_secs(5), async {
            if self.reconnect.offline {
                color_eyre::eyre::bail!(
                    "Reconnect to the app server to change session preferences"
                );
            }
            let handle = server.request_handle();
            if let Some(preference) = requested {
                let (key, value) = match preference {
                    ServerPreference::Reasoning(summary) => {
                        ("model_reasoning_summary", serde_json::json!(summary))
                    }
                    ServerPreference::Scheduler(SchedulerPreference::FollowUp(level)) => {
                        ("scheduler_follow_up", serde_json::json!(level))
                    }
                    ServerPreference::Scheduler(SchedulerPreference::ResponseDetail(level)) => {
                        ("scheduler_response_detail", serde_json::json!(level))
                    }
                };
                handle
                    .request_typed::<IgnoredAny>(ClientRequest::ConfigBatchWrite {
                        request_id: RequestId::String(Uuid::new_v4().to_string()),
                        params: ConfigBatchWriteParams {
                            edits: vec![crate::config_update::replace_config_value(key, value)],
                            file_path: None,
                            expected_version: None,
                            reload_user_config: matches!(
                                preference,
                                ServerPreference::Scheduler(_)
                            ),
                        },
                    })
                    .await?;
            }
            let cwd = super::startup::startup_config_cwd(
                self.chat_widget.config_ref(),
                server,
                &self.app_server_target,
                /*resumed_cwd*/ None,
            );
            let effective = crate::config_update::read_effective_config_if_supported(handle, cwd)
                .await?
                .ok_or_else(|| {
                    color_eyre::eyre::eyre!(
                        "Update the connected app server to change session preferences"
                    )
                })?;
            let mut summary = effective.config.model_reasoning_summary;
            let setting = |key: &str| {
                effective
                    .config
                    .additional
                    .get(key)
                    .filter(|value| !value.is_null())
                    .cloned()
            };
            let scheduler = SchedulerPreferences {
                follow_up: setting("scheduler_follow_up")
                    .map(serde_json::from_value::<SchedulerFollowUp>)
                    .transpose()?
                    .unwrap_or_default(),
                response_detail: setting("scheduler_response_detail")
                    .map(serde_json::from_value::<SchedulerResponseDetail>)
                    .transpose()?
                    .unwrap_or_default(),
            };
            if matches!(
                &self.app_server_target,
                crate::AppServerTarget::Remote { .. } | crate::AppServerTarget::LocalDaemon { .. }
            ) {
                let config = self
                    .rebuild_config_for_cwd(self.chat_widget.config_ref().cwd.to_path_buf())
                    .await
                    .unwrap_or_else(|_| self.config.clone());
                if super::new_session::has_launch_setting(
                    &config,
                    &self.cli_kv_overrides,
                    "model_reasoning_summary",
                ) {
                    summary = config.model_reasoning_summary;
                }
            }
            Ok::<_, color_eyre::Report>((summary, scheduler))
        })
        .await
        .map_err(|_| color_eyre::eyre::eyre!("server timed out"))
        .and_then(std::convert::identity);
        match result {
            Ok((effective, scheduler)) => {
                self.chat_widget.config_panel_reasoning_summary =
                    Some((server.backend_id(), effective));
                self.chat_widget.config_panel_scheduler = Some((server.backend_id(), scheduler));
                let notice = requested.map(|choice| match choice {
                    ServerPreference::Reasoning(summary) if effective == Some(summary) => {
                        "Saved · applies to new chats".into()
                    }
                    ServerPreference::Scheduler(preference) if scheduler.is_current(preference) => {
                        "Saved · applies from the next scheduler turn".into()
                    }
                    _ => "Saved · overridden by config or launch setting".into(),
                });
                self.chat_widget.refresh_config_panel(notice);
            }
            Err(error) => {
                let error = format!(
                    "Could not confirm session preferences: {}",
                    format_config_error(&error)
                );
                self.chat_widget.config_panel_reasoning_summary = None;
                self.chat_widget.config_panel_scheduler = None;
                let updated = self
                    .chat_widget
                    .refresh_config_panel(requested.map(|_| error.clone()));
                if requested.is_some() && !updated {
                    self.chat_widget.add_error_message(error);
                }
            }
        }
    }

    pub(super) async fn save_config_preference(
        &mut self,
        tui: &mut tui::Tui,
        preference: ConfigPreference,
    ) {
        let result =
            ConfigEditsBuilder::for_config_path(self.local_settings.user_config_path.as_path())
                .with_edits([preference.edit()])
                .apply()
                .await;
        if let Err(error) = result {
            self.chat_widget
                .refresh_config_panel(/*notice*/ Some(format!(
                    "Could not save: {}",
                    format_config_error(&error)
                )));
            return;
        }

        // TUI preferences are local, so remote sessions reload them from the launch directory.
        let config_cwd = if crate::uses_remote_workspace_or_environment(
            &self.app_server_target,
            &self.environment_manager,
        ) {
            self.launch_cwd.clone()
        } else {
            self.chat_widget.config_ref().cwd.to_path_buf()
        };
        let resolved = match async {
            let cwd = AbsolutePathBuf::relative_to_current_dir(&config_cwd)?;
            let bootstrap = load_config_toml_with_layer_stack(
                self.local_settings.polyact_home.as_path(),
                Some(&cwd),
                self.cli_kv_overrides.clone(),
                polyact_config::ConfigLoadOptions {
                    loader_overrides: self.loader_overrides.clone(),
                    cloud_config_bundle: self.cloud_config_bundle.clone(),
                    ..Default::default()
                },
            )
            .await?;
            LocalSettings::from_bootstrap(&bootstrap, self.local_settings.polyact_home.clone())
                .map_err(std::io::Error::other)
        }
        .await
        .wrap_err_with(|| format!("Failed to rebuild config for cwd {}", config_cwd.display()))
        {
            Ok(settings) => settings,
            Err(error) => {
                self.chat_widget
                    .refresh_config_panel(
                        /*notice*/ Some(format!("Saved, but could not reload: {error}")),
                    );
                return;
            }
        };

        preference.adopt(&mut self.local_settings.tui, &resolved.tui);
        self.chat_widget
            .apply_config_preference(preference, &resolved.tui);
        if matches!(
            preference,
            ConfigPreference::Toggle {
                setting: ConfigToggle::Notifications,
                ..
            }
        ) && !ConfigToggle::Notifications.enabled(&resolved.tui)
        {
            self.chat_widget.pending_notification = None;
            self.config_notification_test_pending = None;
        }
        self.local_settings.custom_notification_filters = resolved.custom_notification_filters;
        self.chat_widget.local_settings.custom_notification_filters =
            resolved.custom_notification_filters;
        preference.adopt(&mut self.chat_widget.config_panel_tui, &resolved.tui);
        if matches!(
            preference,
            ConfigPreference::Toggle {
                setting: ConfigToggle::StatusLineColors,
                ..
            }
        ) {
            self.refresh_status_line();
        }
        if matches!(preference, ConfigPreference::NotificationCondition(_)) {
            tui.set_notification_condition(self.local_settings.tui.notification_settings.condition);
        }
        let effective = match preference {
            ConfigPreference::Toggle { setting, enabled } => {
                setting.enabled(&resolved.tui) == enabled
            }
            ConfigPreference::CopyOnSelect(mode) => resolved.tui.copy_on_select == mode,
            ConfigPreference::MouseScrollSpeed(speed) => {
                resolved.tui.mouse_scroll_speed == Some(speed)
            }
            ConfigPreference::NotificationCondition(condition) => {
                resolved.tui.notification_settings.condition == condition
            }
            ConfigPreference::RightClickPaste(mode) => resolved.tui.right_click_paste == mode,
            ConfigPreference::SessionPickerLayout(mode) => {
                resolved.tui.session_picker_view.unwrap_or_default() == mode
            }
            ConfigPreference::ResumeDirectory(mode) => resolved.tui.resume_cwd == mode,
        };
        let notice = if !effective {
            Some("Saved · overridden by config or system setting")
        } else if matches!(
            preference,
            ConfigPreference::Toggle {
                setting: ConfigToggle::StartInVimMode,
                ..
            }
        ) {
            Some("Saved · applies to new composers")
        } else {
            None
        };
        let notice = notice.map(str::to_string);
        if effective {
            self.chat_widget
                .refresh_config_panel_after_effective_save(notice, preference);
        } else {
            self.chat_widget.refresh_config_panel(notice);
        }
        tui.frame_requester().schedule_frame();
    }
}

impl App {
    pub(super) fn schedule_config_notification_test(&mut self) {
        if self.config_notification_test_pending.is_some() {
            self.chat_widget.refresh_config_panel(/*notice*/ Some(
                "Test already scheduled · switch apps".into(),
            ));
            return;
        }
        self.config_notification_test_generation = self
            .config_notification_test_generation
            .wrapping_add(/*rhs*/ 1);
        let generation = self.config_notification_test_generation;
        self.config_notification_test_pending = Some(generation);
        self.chat_widget.refresh_config_panel(
            /*notice*/ Some("Test scheduled in 5s · switch apps".into()),
        );
        let tx = self.app_event_tx.clone();
        tokio::spawn(async move {
            tokio::time::sleep(std::time::Duration::from_secs(/*secs*/ 5)).await;
            tx.send(AppEvent::SendConfigTestNotification { generation });
        });
    }

    pub(super) fn send_config_notification_test(&mut self, tui: &mut tui::Tui, generation: u64) {
        if self.config_notification_test_pending != Some(generation) {
            return;
        }
        self.config_notification_test_pending = None;
        let notice = if !tui.notify_test("PolyAct notification test") {
            "Could not send test · check terminal connection"
        } else if tui.is_terminal_focused()
            && let Some(notice) =
                crate::terminal_capabilities::NotificationCapabilities::detect().focused_notice
        {
            notice
        } else {
            "Test sent · check terminal/system settings"
        };
        if !self
            .chat_widget
            .refresh_config_panel(/*notice*/ Some(notice.into()))
        {
            self.chat_widget
                .add_info_message(notice.into(), /*hint*/ None);
        }
        tui.frame_requester().schedule_frame();
    }
}

#[cfg(test)]
#[path = "config_panel_tests.rs"]
mod tests;
