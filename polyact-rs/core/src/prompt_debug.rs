// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use std::sync::Arc;

use polyact_exec_server::EnvironmentManager;
use polyact_exec_server::ExecServerRuntimeOptions;
use polyact_extension_api::ExtensionRegistry;
use polyact_extension_api::UserInstructionsProvider;
use polyact_login::AuthManager;
use polyact_models_manager::manager::ModelCatalogSettings;
use polyact_protocol::error::PolyActErr;
use polyact_protocol::error::Result as PolyActResult;
use polyact_protocol::models::ResponseItem;
use polyact_protocol::protocol::SessionSource;
use polyact_protocol::user_input::UserInput;
use polyact_user_input::ResolvedUserInput;
use tokio_util::sync::CancellationToken;

use crate::ThreadStoreBuilder;
use crate::config::Config;
use crate::resolve_installation_id;
use crate::session::session::Session;
use crate::session::turn::build_prompt;
use crate::state_db_bridge::StateDbHandle;
use crate::thread_manager::StartThreadOptions;
use crate::thread_manager::ThreadManager;

/// Build the model-visible `input` list for a single debug turn.
#[doc(hidden)]
pub async fn build_prompt_input(
    mut config: Config,
    input: Vec<UserInput>,
    state_db: Option<StateDbHandle>,
    extensions: Arc<ExtensionRegistry<Config>>,
    user_instructions_provider: Arc<dyn UserInstructionsProvider>,
) -> PolyActResult<Vec<ResponseItem>> {
    let input = crate::polyact_thread::resolve_client_inputs(input).await?;
    config.ephemeral = true;

    let auth_manager =
        AuthManager::shared_from_config(&config, /*enable_polyact_api_key_env*/ false)
            .await
            .map_err(|err| PolyActErr::Fatal(err.to_string()))?;

    let local_runtime_paths = ExecServerRuntimeOptions::from_optional_paths(
        config.polyact_self_exe.clone(),
        config.polyact_linux_sandbox_exe.clone(),
    )?;

    let thread_store = ThreadStoreBuilder::from_config(&config, state_db.clone()).build();
    let installation_id = resolve_installation_id(&config.polyact_home).await?;
    let startup = crate::build_startup_models(
        &config,
        Arc::clone(&auth_manager),
        installation_id,
        Arc::new(ModelCatalogSettings::disk(config.polyact_home.to_path_buf())),
    );
    let thread_manager = ThreadManager::new(
        &config,
        startup,
        crate::PolyActAppsToolsCache::default(),
        SessionSource::Exec,
        Arc::new(
            EnvironmentManager::from_polyact_home(
                config.polyact_home.clone(),
                Some(local_runtime_paths),
                config.http_client_factory(),
            )
            .await
            .map_err(|err| PolyActErr::Fatal(err.to_string()))?,
        ),
        extensions,
        user_instructions_provider,
        /*analytics_events_client*/ None,
        crate::thread_manager::passthrough_image_store(),
        thread_store,
        crate::local_agent_graph_store_from_state_db(state_db.as_ref()),
        /*attestation_provider*/ None,
        /*external_time_provider*/ None,
    );
    let thread = thread_manager
        .start_thread(StartThreadOptions::new(config))
        .await?;

    let output = build_prompt_input_from_session(&thread.thread.session, input).await;
    let shutdown = thread.thread.shutdown_and_wait().await;
    let _removed = thread_manager.remove_thread(&thread.thread_id).await;

    shutdown?;
    output
}

async fn build_prompt_input_from_session(
    sess: &Arc<Session>,
    input: Vec<ResolvedUserInput>,
) -> PolyActResult<Vec<ResponseItem>> {
    let turn_context = sess.new_default_turn().await;
    // Prompt debugging builds a standalone request without entering run_turn.
    turn_context
        .turn_timing_state
        .mark_turn_started(std::time::Instant::now())
        .await;
    let step_context = sess
        .capture_step_context(Arc::clone(&turn_context), &CancellationToken::new())
        .await?;
    sess.record_context_updates_and_set_reference_context_item(step_context.as_ref())
        .await?;

    if !input.is_empty() {
        let response_item = sess.response_item_from_user_input(&input);
        sess.record_conversation_items(
            turn_context.as_ref(),
            &step_context.settings.model_info,
            std::slice::from_ref(&response_item),
        )
        .await;
    }

    sess.record_step_world_state_if_changed(step_context.as_ref())
        .await?;
    let prompt_input = sess
        .clone_history()
        .await
        .for_prompt(
            &step_context.settings.model_info.input_modalities,
            sess.services.image_store.as_ref(),
        )
        .await;
    let base_instructions = sess.get_base_instructions().await;
    let prompt = build_prompt(
        prompt_input,
        step_context.as_ref(),
        base_instructions,
        sess.current_window_uses_incremental_tools(&step_context)
            .await,
    );

    Ok(prompt.input)
}
