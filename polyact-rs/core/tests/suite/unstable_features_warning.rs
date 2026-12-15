// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
#![allow(clippy::unwrap_used)]

use polyact_config::CONFIG_TOML_FILE;
use polyact_core::NewThread;
use polyact_features::Feature;
use polyact_history::InitialHistory;
use polyact_login::PolyActAuth;
use polyact_protocol::mcp::ClientMcpExtensions;
use polyact_protocol::protocol::EventMsg;
use polyact_protocol::protocol::WarningEvent;
use polyact_utils_absolute_path::AbsolutePathBuf;
use core::time::Duration;
use core_test_support::load_default_config_for_test;
use core_test_support::wait_for_event;
use tempfile::TempDir;
use tokio::time::timeout;
use toml::toml;

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn emits_warning_when_unstable_features_enabled_via_config() {
    let home = TempDir::new().expect("tempdir");
    let mut config = load_default_config_for_test(&home).await;
    config
        .features
        .enable(Feature::ApplyPatchStreamingEvents)
        .expect("test config should allow feature update");
    let user_config_path =
        AbsolutePathBuf::from_absolute_path(config.polyact_home.join(CONFIG_TOML_FILE))
            .expect("absolute user config path");
    config.config_layer_stack = config
        .config_layer_stack
        .with_user_config(
            &user_config_path,
            toml! { features = { apply_patch_streaming_events = true } }.into(),
        )
        .expect("feature user config should be valid");

    let thread_manager = polyact_core::test_support::thread_manager_with_models_provider(
        PolyActAuth::from_api_key("test"),
        config.model_provider.clone(),
    );
    let auth_manager =
        polyact_core::test_support::auth_manager_from_auth(PolyActAuth::from_api_key("test"));

    let NewThread {
        thread: conversation,
        ..
    } = thread_manager
        .resume_thread_with_history(
            config.clone(),
            InitialHistory::New,
            auth_manager,
            /*parent_trace*/ None,
            ClientMcpExtensions::default(),
        )
        .await
        .expect("spawn conversation");

    let warning = wait_for_event(&conversation, |ev| matches!(ev, EventMsg::Warning(_))).await;
    let EventMsg::Warning(WarningEvent { message }) = warning else {
        panic!("expected warning event");
    };
    assert!(message.contains("apply_patch_streaming_events"));
    assert!(message.contains("Under-development features enabled"));
    assert!(message.contains("suppress_unstable_features_warning = true"));
}

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn suppresses_warning_when_configured() {
    let home = TempDir::new().expect("tempdir");
    let mut config = load_default_config_for_test(&home).await;
    config
        .features
        .enable(Feature::ApplyPatchStreamingEvents)
        .expect("test config should allow feature update");
    config.suppress_unstable_features_warning = true;
    let user_config_path =
        AbsolutePathBuf::from_absolute_path(config.polyact_home.join(CONFIG_TOML_FILE))
            .expect("absolute user config path");
    config.config_layer_stack = config
        .config_layer_stack
        .with_user_config(
            &user_config_path,
            toml! { features = { apply_patch_streaming_events = true } }.into(),
        )
        .expect("feature user config should be valid");

    let thread_manager = polyact_core::test_support::thread_manager_with_models_provider(
        PolyActAuth::from_api_key("test"),
        config.model_provider.clone(),
    );
    let auth_manager =
        polyact_core::test_support::auth_manager_from_auth(PolyActAuth::from_api_key("test"));

    let NewThread {
        thread: conversation,
        ..
    } = thread_manager
        .resume_thread_with_history(
            config.clone(),
            InitialHistory::New,
            auth_manager,
            /*parent_trace*/ None,
            ClientMcpExtensions::default(),
        )
        .await
        .expect("spawn conversation");

    let warning = timeout(
        Duration::from_millis(150),
        wait_for_event(&conversation, |ev| matches!(ev, EventMsg::Warning(_))),
    )
    .await;
    assert!(warning.is_err());
}
