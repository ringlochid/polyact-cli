use super::*;
use crate::chatwidget::polyact_model::Action;
use crate::chatwidget::polyact_model::Role;

fn next_picker_event(events: &mut tokio::sync::mpsc::UnboundedReceiver<AppEvent>) -> AppEvent {
    loop {
        match events.try_recv().expect("picker action") {
            AppEvent::SettingsSelectionClosed | AppEvent::FetchModels { .. } => {}
            AppEvent::ScopedModelPicker { event, .. } => return *event,
            event => return event,
        }
    }
}

fn next_action(
    events: &mut tokio::sync::mpsc::UnboundedReceiver<AppEvent>,
    owner: ThreadId,
) -> Action {
    let AppEvent::PolyActModel { thread_id, action } = next_picker_event(events) else {
        panic!("P must not select a session model or change global defaults");
    };
    assert_eq!(thread_id, owner);
    *action
}

#[tokio::test]
async fn process_shortcuts_do_not_write_host_mode_or_effort() {
    for code in [KeyCode::Char(','), KeyCode::Char('.')] {
        let (mut chat, mut events, mut ops) = make_chatwidget_manual(Some("gpt-5.4")).await;
        let owner = ThreadId::new();
        chat.thread_id = Some(owner);
        chat.bind_process_mode(owner, true);
        let before = chat.effective_collaboration_mode();
        while events.try_recv().is_ok() {}
        chat.handle_key_event(KeyEvent::new(KeyCode::BackTab, KeyModifiers::SHIFT));
        assert!(!chat.collaboration_modes_enabled());
        assert_eq!(chat.effective_collaboration_mode(), before);
        chat.handle_key_event(KeyEvent::new(code, KeyModifiers::ALT));
        let picker = render_bottom_popup(&chat, 96);
        assert!(
            picker.contains("Scheduler") && picker.contains("Threads"),
            "{picker}"
        );
        assert_eq!(chat.effective_collaboration_mode(), before);
        assert!(ops.try_recv().is_err());
        assert!(
            !std::iter::from_fn(|| events.try_recv().ok()).any(|event| matches!(
                event,
                AppEvent::UpdateReasoningEffort(_)
                    | AppEvent::UpdatePlanModeReasoningEffort(_)
                    | AppEvent::SelectSessionModel { .. }
                    | AppEvent::UpdateModel(_)
            ))
        );
    }
}

#[tokio::test]
async fn process_presets_and_speed_commands_match_role_settings() {
    let (mut chat, mut events, _ops) = make_chatwidget_manual(Some("gpt-5.4")).await;
    let owner = ThreadId::new();
    chat.thread_id = Some(owner);
    set_fast_mode_test_catalog(&mut chat);
    chat.bind_process_mode(owner, true);
    let dial = chat.current_model_quick_dial().unwrap();
    assert!(dial.input.starts_with("/model gpt-5.4"));
    assert!(!dial.input.contains("--speed"));
    assert!(!chat.can_toggle_fast_mode_from_keybinding());
    assert!(chat.current_model_service_tier_commands().is_empty());
    chat.handle_model_command_args(dial.input.strip_prefix("/model ").unwrap());
    let picker = render_bottom_popup(&chat, 96);
    assert!(
        picker.contains("Scheduler") && picker.contains("Threads"),
        "{picker}"
    );
    chat.handle_key_event(KeyCode::Esc.into());
    chat.bind_process_mode(owner, false);
    assert!(
        chat.current_model_quick_dial()
            .unwrap()
            .input
            .contains("--speed=")
    );
    assert!(chat.collaboration_modes_enabled());
    assert!(
        !std::iter::from_fn(|| events.try_recv().ok())
            .any(|event| matches!(event, AppEvent::SelectSessionModel { .. }))
    );
}

#[tokio::test]
async fn process_delete_warns_about_process_files() {
    let (mut chat, mut events, _ops) = make_chatwidget_manual(None).await;
    let owner = ThreadId::new();
    chat.thread_id = Some(owner);
    chat.bind_process_mode(owner, true);
    while events.try_recv().is_ok() {}
    chat.dispatch_command(SlashCommand::Delete);
    let popup = render_bottom_popup(&chat, 120);
    let popup = popup.split_whitespace().collect::<Vec<_>>().join(" ");
    for expected in [
        "Delete this process?",
        "journal",
        "saved tool outputs",
        "Cannot be undone",
    ] {
        assert!(popup.contains(expected), "{expected} missing from {popup}");
    }
    assert!(!popup.contains("subagents"));
    assert!(!popup.contains("side chats"));
    chat.handle_key_event(KeyCode::Enter.into());
    assert!(
        !std::iter::from_fn(|| events.try_recv().ok())
            .any(|event| matches!(event, AppEvent::DeleteCurrentThread))
    );
}

#[tokio::test]
async fn process_status_keeps_quota_updates_and_omits_host_model_and_context() {
    use crate::status::StatusFieldId;
    use polyact_app_server_protocol::PolyActRoleSettings;
    use polyact_app_server_protocol::PolyActStatusReadResponse;
    use polyact_app_server_protocol::PolyActThreadUsage;

    let (mut chat, mut events, _ops) = make_chatwidget_manual(Some("gpt-5.5")).await;
    let owner = ThreadId::new();
    chat.thread_id = Some(owner);
    chat.bind_process_mode(owner, true);
    set_chatgpt_auth(&mut chat);
    chat.status_account_display = Some(crate::status::StatusAccountDisplay::ChatGpt {
        email: Some("example@example.org".into()),
        plan: Some("Plus".into()),
        workspace: None,
    });
    while events.try_recv().is_ok() {}
    chat.dispatch_command(SlashCommand::Status);
    assert_matches!(next_action(&mut events, owner), Action::Status(_));
    chat.show_polyact_status(Ok(PolyActStatusReadResponse {
        scheduler: PolyActRoleSettings {
            model: "coordinator".into(),
            effort: Some("high".into()),
            window: 1024,
        },
        worker: PolyActRoleSettings {
            model: "reader".into(),
            effort: None,
            window: 600,
        },
        threads: ["A", "B"]
            .into_iter()
            .map(|name| PolyActThreadUsage {
                thread: name.into(),
                context_tokens: 7,
                context_window: 600,
                input_tokens: 30,
                cached_tokens: 12,
                output_tokens: 5,
            })
            .collect(),
        total_tokens: 90,
        cached_tokens: 31,
    }));
    let AppEvent::RefreshRateLimits {
        origin: RateLimitRefreshOrigin::StatusCommand { request_id },
    } = events.try_recv().unwrap()
    else {
        panic!("missing account quota refresh");
    };
    chat.finish_status_rate_limit_refresh(request_id, vec![snapshot(92.0)]);
    let report = chat.active_status.upgrade().unwrap();
    let text = report.copy_text();
    for expected in [
        "coordinator",
        "reader",
        "high",
        "Thread A",
        "Thread B",
        "7/600",
        "35 total",
        "90 total",
        "31 cached",
        "8% left",
        "example@example.org",
    ] {
        assert!(text.contains(expected), "{expected} missing from {text}");
    }
    assert!(!text.contains("gpt-5.5"));
    assert!(!text.contains("Context window"));
    let [overview, _, _] = report.tabs(46);
    let (_, first) = overview.fields.first().unwrap();
    assert_eq!(first.id, StatusFieldId::Named("Process ID"));
    assert_eq!(first.value, owner.to_string());
    for name in ["A", "B"] {
        assert!(
            overview
                .fields
                .iter()
                .any(|(_, field)| field.id == StatusFieldId::PolyActThread(name.into()))
        );
    }
    assert!(render_bottom_popup(&chat, 80).contains("Process status"));
}

#[tokio::test]
async fn unavailable_process_status_does_not_show_a_single_host_context() {
    let (mut chat, _events, _ops) = make_chatwidget_manual(Some("gpt-5.5")).await;
    chat.show_polyact_status(Err("Process status unavailable".into()));
    let text = chat.active_status.upgrade().unwrap().copy_text();
    assert!(text.contains("Process status unavailable"));
    assert!(!text.contains("gpt-5.5"));
    assert!(!text.contains("Token usage"));
    assert!(!text.contains("Context window"));
}

#[tokio::test]
async fn process_picker_uses_native_model_and_effort_then_confirms_a_role_window() {
    let (mut chat, mut events, _ops) = make_chatwidget_manual(Some("gpt-5.5")).await;
    let owner = ThreadId::new();
    chat.thread_id = Some(owner);
    chat.bind_process_mode(owner, true);
    let mut preset = get_available_model(&chat, "gpt-5.5");
    preset.show_in_picker = true;
    preset.default_reasoning_effort = ReasoningEffortConfig::High;
    preset.supported_reasoning_efforts = [ReasoningEffortConfig::Low, ReasoningEffortConfig::High]
        .into_iter()
        .map(|effort| ReasoningEffortPreset {
            effort,
            description: String::new(),
        })
        .collect();
    set_test_model_catalog(&mut chat, vec![preset]);
    while events.try_recv().is_ok() {}
    chat.open_model_popup();
    let roles = render_bottom_popup(&chat, 96);
    assert!(
        roles.contains("Scheduler") && roles.contains("Threads"),
        "{roles}"
    );
    chat.handle_key_event(KeyEvent::from(KeyCode::Down));
    chat.handle_key_event(KeyEvent::from(KeyCode::Enter));
    assert_matches!(next_action(&mut events, owner), Action::Pick(Role::Threads));

    chat.open_polyact_role_models(Role::Threads);
    let models = render_bottom_popup(&chat, 96);
    assert!(
        models.contains("Threads") && !models.contains("session"),
        "{models}"
    );
    chat.handle_key_event(KeyEvent::from(KeyCode::Enter));
    let AppEvent::OpenReasoningPopup { model } = next_picker_event(&mut events) else {
        panic!("expected native effort picker");
    };
    chat.open_reasoning_popup(model);
    let efforts = render_bottom_popup(&chat, 96);
    assert!(
        efforts.contains("High (default)") && !efforts.contains("session"),
        "{efforts}"
    );
    chat.handle_key_event(KeyEvent::from(KeyCode::Enter));
    let Action::Window(choice) = next_action(&mut events, owner) else {
        panic!("effort choice must not change a setting");
    };
    chat.open_polyact_window(choice);
    chat.handle_key_event(KeyEvent::from(KeyCode::Enter));
    let Action::Save(choice, window) = next_action(&mut events, owner) else {
        panic!("expected the final role setting");
    };
    assert_eq!(choice.role.wire(), "thread");
    assert_eq!(choice.model, "gpt-5.5");
    assert_eq!(choice.effort, Some(ReasoningEffortConfig::High));
    assert_eq!(window, None);
    assert!(chat.no_modal_or_popup_active());
    chat.finish_polyact_model_picker();
    assert_eq!(chat.polyact_model_role, None);
}

#[tokio::test]
async fn pi_model_outside_native_catalog_can_be_selected_for_threads() {
    let (mut chat, mut events, _ops) = make_chatwidget_manual(Some("gpt-5.5")).await;
    let owner = ThreadId::new();
    chat.bind_process_mode(owner, true);
    chat.thread_id = Some(owner);
    while events.try_recv().is_ok() {}
    chat.handle_model_command_args("pi/anthropic/claude-sonnet-4-5 --reasoning=high");
    chat.handle_key_event(KeyEvent::from(KeyCode::Down));
    chat.handle_key_event(KeyEvent::from(KeyCode::Enter));
    let Action::Window(choice) = next_action(&mut events, owner) else {
        panic!("expected a role selection");
    };
    assert_eq!(choice.role, Role::Threads);
    assert_eq!(choice.model, "pi/anthropic/claude-sonnet-4-5");
    assert_eq!(choice.effort.unwrap().as_str(), "high");
}

#[tokio::test]
async fn inline_process_model_still_asks_for_role_and_validates_custom_tokens() {
    for (value, valid) in [
        ("64000", true),
        ("0", false),
        ("-1", false),
        ("9223372036854775808", false),
    ] {
        let (mut chat, mut events, _ops) = make_chatwidget_manual(Some("gpt-5.5")).await;
        let owner = ThreadId::new();
        chat.bind_process_mode(owner, true);
        chat.thread_id = Some(owner);
        let mut preset = get_available_model(&chat, "gpt-5.5");
        preset.show_in_picker = true;
        set_test_model_catalog(&mut chat, vec![preset]);
        while events.try_recv().is_ok() {}
        chat.handle_model_command_args("gpt-5.5 --reasoning=high");
        chat.handle_key_event(KeyEvent::from(KeyCode::Enter));
        let Action::Window(choice) = next_action(&mut events, owner) else {
            panic!("expected a role selection");
        };
        chat.open_polyact_window(choice);
        chat.handle_key_event(KeyEvent::from(KeyCode::Down));
        chat.handle_key_event(KeyEvent::from(KeyCode::Enter));
        let Action::Custom(choice) = next_action(&mut events, owner) else {
            panic!("expected a custom context limit");
        };
        chat.open_polyact_custom_window(owner, choice);
        chat.handle_paste(value.into());
        chat.handle_key_event(KeyEvent::from(KeyCode::Enter));
        let action = next_action(&mut events, owner);
        if valid {
            assert_matches!(action, Action::Save(choice, Some(64_000)) if choice.role.wire() == "scheduler");
        } else {
            assert_matches!(action, Action::InvalidWindow(_));
        }
    }
}

#[tokio::test]
async fn stale_picker_closes_custom_input_without_saving() {
    let (mut chat, mut events, _ops) = make_chatwidget_manual(Some("gpt-5.5")).await;
    let owner = ThreadId::new();
    chat.bind_process_mode(owner, true);
    chat.thread_id = Some(owner);
    chat.open_model_popup();
    chat.open_polyact_custom_window(
        owner,
        crate::chatwidget::polyact_model::Choice {
            role: Role::Threads,
            model: "example".into(),
            effort: None,
        },
    );
    chat.dismiss_stale_model_picker();
    assert!(chat.no_modal_or_popup_active());
    assert!(
        !std::iter::from_fn(|| events.try_recv().ok()).any(|event| matches!(
            event,
            AppEvent::PolyActModel { .. }
                | AppEvent::ApplyModelSelection { .. }
                | AppEvent::SelectSessionModel { .. }
        ))
    );
}
