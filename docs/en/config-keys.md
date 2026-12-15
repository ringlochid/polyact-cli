[Documentation](README.md) · [简体中文](../zh-CN/config-keys.md)

# Configuration key index

Search by key or jump to [nested settings](#nested-settings) or [feature stages](#feature-stages). For file locations, environment variables and examples see the [reference](config-reference.md) and [guide](configuration.md).

This index covers the 110 top-level keys of the checked-in [config.toml schema](../../polyact-rs/core/config.schema.json). The schema includes compatibility fields, client state and experimental options. Availability depends on the build, feature flags, provider and policy. Check the schema for constraints, required fields and mutually exclusive formats.

## Top-level keys

| Keys | Purpose |
| --- | --- |
| `scheduler` (boolean)<br>`polyact_parallelism` (integer) | Scheduler and simultaneous thread nodes (default to true and 8). |
| `scheduler_follow_up` (`light` / `balanced` / `thorough`)<br>`scheduler_response_detail` (`concise` / `balanced` / `detailed`) | Follow-up depth and final answer detail. |
| `agents` (table) | Native subagent settings and role definitions. Separate from the scheduler limit. |
| `goals` (table) | Budget for a goal. |
| `model` (text)<br>`review_model` (text) | Main model and review override. |
| `model_provider` (text)<br>`model_providers` (table)<br>`oss_provider` (text) | Active provider, custom definitions and local provider preference. |
| `openai_base_url` (text)<br>`chatgpt_base_url` (text) | Separate OpenAI API and ChatGPT service endpoints. |
| `model_catalog_json` (text)<br>`model_instructions_file` (text) | Load a model catalog on startup or replace built-in model instructions. Review files first. |
| `model_context_window` (integer)<br>`model_auto_compact_token_limit` (integer)<br>`model_auto_compact_token_limit_scope` (`total` / `body_after_prefix`)<br>`model_post_turn_compact_threshold_percent` (integer) | Window size, token threshold, counting scope and post-turn percentage for compaction. A zero percentage disables that last trigger. |
| `model_reasoning_effort` (text)<br>`plan_mode_reasoning_effort` (text)<br>`model_reasoning_summary` (`auto` / `concise` / `detailed` / `none`)<br>`model_verbosity` (`low` / `medium` / `high`) | Reasoning effort, plan override, reasoning summary and model verbosity. Support varies by model. |
| `service_tier` (text)<br>`responses` (table)<br>`responses_api_metadata` (table) | Service tier, response processing and product-owned request metadata. |
| `compact_prompt` (text)<br>`experimental_compact_prompt_file` (text) | Compaction prompt and experimental file override. |
| `instructions` (text)<br>`developer_instructions` (text) | Instruction fields. Prefer AGENTS.md for project guidance. |
| `include_apps_instructions` (boolean)<br>`include_collaboration_mode_instructions` (boolean)<br>`include_permissions_instructions` (boolean)<br>`include_environment_context` (boolean)<br>`include_environment_context_time` (boolean) | Control context blocks for apps, collaboration, permissions, environment and time. |
| `project_doc_fallback_filenames` (list of text)<br>`project_doc_max_bytes` (integer)<br>`project_root_markers` (list of text)<br>`projects` (table) | Fallback instruction files, byte budget, root markers and per-project trust. |
| `approval_policy` (`on-request` / table / `never`)<br>`approvals_reviewer` (`user` / `auto_review` / `guardian_subagent`)<br>`auto_review` (table) | Approval flow, reviewer and automatic review settings. |
| `sandbox_mode` (`read-only` / `workspace-write` / `danger-full-access`)<br>`sandbox_workspace_write` (table)<br>`default_permissions` (text)<br>`permissions` (table) | Sandbox policy or named permissions. Choose one configuration style. |
| `allow_login_shell` (boolean)<br>`shell_environment_policy` (table) | Login shell use and child process environment. |
| `allow_symlinked_polyact_home` (boolean)<br>`windows` (table) | macOS sandbox symlink handling and Windows sandbox settings. |
| `cli_auth_credentials_store` (`file` / `keyring` / `auto` / `ephemeral`)<br>`forced_login_method` (`chatgpt` / `api`)<br>`forced_chatgpt_workspace_id` (text / list of text) | Credential storage and login restrictions. |
| `features` (table)<br>`suppress_unstable_features_warning` (boolean) | Feature settings and warning visibility. |
| `skills` (table)<br>`plugins` (table)<br>`marketplaces` (table)<br>`hooks` (table) | Skill discovery, plugin activation, marketplace sources and event handlers. |
| `mcp_servers` (table)<br>`mcp_optional_startup_grace_ms` (integer) | Server definitions and initial wait for optional servers (default 1000 ms). |
| `mcp_oauth_callback_port` (integer)<br>`mcp_oauth_callback_url` (text)<br>`mcp_oauth_credentials_store` (`auto` / `file` / `keyring` / `disabled`)<br>`mcp_enterprise_managed_auth` (table) | OAuth callback, credential storage and managed identity provider. |
| `apps` (table)<br>`apps_mcp_product_sku` (text) | App permissions and product identifier for host-managed requests. |
| `tools` (table)<br>`web_search` (`disabled` / `cached` / `indexed` / `live`)<br>`tool_suggest` (table) | Tool options, web search mode and suggested installations. |
| `tool_output_token_limit` (integer)<br>`background_terminal_max_timeout` (integer) | Token budget for tool output and maximum background terminal poll in milliseconds. |
| `browser_use` (table)<br>`computer_use` (table)<br>`code_mode` (table) | Access rules for browser and desktop tools, and Code Mode settings where available. |
| `memories` (table)<br>`history` (table)<br>`log_dir` (text)<br>`sqlite_home` (text) | Cross-session memory, input history, logs and database storage. |
| `rollout_trace` (table)<br>`otel` (table)<br>`analytics` (table)<br>`feedback` (table) | Trace size limits, OpenTelemetry, analytics and feedback. Check which data leaves the machine. |
| `tui` (table)<br>`file_opener` (`vscode` / `vscode-insiders` / `windsurf` / `cursor` / `none`)<br>`notify` (list of text) | Terminal preferences and keybindings, URI links and external notification command. |
| `hide_agent_reasoning` (boolean)<br>`show_raw_agent_reasoning` (boolean) | Visibility of reasoning events that the provider supplies. |
| `notice` (table)<br>`check_for_update_on_startup` (boolean) | Stored notices and startup update checks. Local package updates are manual. |
| `thread_unload_delay_secs` (integer) | App-server idle unload delay in seconds. |
| `cloud` (table)<br>`orchestrator` (table)<br>`desktop` (table)<br>`daybreak` (boolean) | Host-specific settings and Daybreak preference. |
| `audio` (table)<br>`realtime` (table)<br>`experimental_realtime_start_instructions` (text)<br>`experimental_realtime_webrtc_call_base_url` (text)<br>`experimental_realtime_ws_backend_prompt` (text)<br>`experimental_realtime_ws_base_url` (text)<br>`experimental_realtime_ws_model` (text)<br>`experimental_realtime_ws_startup_context` (text) | Audio devices and experimental realtime session overrides. |
| `experimental_thread_store` (table)<br>`experimental_use_unified_exec_tool` (boolean) | Experimental storage and execution settings. |
| `profile` (text)<br>`profiles` (table) | Legacy profile entries can block startup. Move to `NAME.config.toml`. |
| `ghost_snapshot` (table)<br>`personality` (`none` / `friendly` / `pragmatic`)<br>`disable_paste_burst` (boolean) | Compatibility fields. Use `tui.disable_paste_burst` for paste handling. |

## Nested settings

Read each row as a path plus its immediate fields, e.g. `tui` and `animations` give `tui.animations`. Replace `*` with a name or map key. `[]` marks each array element. For example, `skills.config[]` corresponds to `[[skills.config]]`. A slash separates alternatives. Fields from alternative formats can be mutually exclusive.

Named [permissions](../../polyact-rs/config/src/permissions_toml.rs) include dynamic path and domain keys. The 14 hook events share a handler format, shown as `EVENT`. For legacy `profiles.*` see the schema’s `ConfigProfile` definition. New profile files use the top-level keys above.

### agents – computer_use

| Path | Fields by type or allowed value |
| --- | --- |
| `agents` | text → `default_subagent_model`, `default_subagent_reasoning_effort`<br>boolean → `enabled`, `interrupt_message`<br>integer → `max_concurrent_threads_per_session`, `max_depth`<br>table → `*` |
| `agents.*` | text → `config_file`, `description`<br>list of text → `nickname_candidates` |
| `analytics` | boolean → `enabled` |
| `approval_policy` | table → `granular` |
| `approval_policy.granular` | boolean → `mcp_elicitations`, `request_permissions`, `rules`, `sandbox_approval`, `skill_approval` |
| `apps` | table → `_default`, `*` |
| `apps.*` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>boolean → `default_tools_enabled`, `destructive_enabled`, `enabled`, `open_world_enabled`<br>table → `links`, `tools`<br>list of `code_mode` / `deferred` / `direct` → `omit_tools_from` |
| `apps.*.links` | table → `*` |
| `apps.*.links.*` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode` |
| `apps.*.tools` | table → `*` |
| `apps.*.tools.*` | `auto` / `prompt` / `writes` / `approve` → `approval_mode`<br>`user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>boolean → `enabled` |
| `apps._default` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>boolean → `destructive_enabled`, `enabled`, `open_world_enabled` |
| `audio` | text → `microphone`, `speaker`<br>integer / list of integers → `microphone_channel` |
| `auto_review` | `default` / `strict` → `circuit_break_action`<br>integer → `conversation_history_max_output_tokens`, `timeout_ms`<br>text → `experimental_conversation_history_prompt`, `policy` |
| `browser_use` | boolean → `allow_history_access`<br>table → `default_origin_policy`, `origins` |
| `browser_use.default_origin_policy` | `allow` / `deny` → `access`, `downloads`, `full_cdp_access`, `uploads` |
| `browser_use.origins` | table → `*` |
| `browser_use.origins.*` | `allow` / `deny` → `access`, `downloads`, `full_cdp_access`, `uploads` |
| `cloud` | table → `skills` |
| `cloud.skills` | boolean → `enabled` |
| `code_mode` | integer → `heartbeat_interval_s` |
| `computer_use` | `allow` / `deny` → `default_app_access`<br>table → `macos`, `windows` |
| `computer_use.macos` | table → `bundle_ids` |
| `computer_use.macos.bundle_ids` | `allow` / `deny` → `*` |
| `computer_use.windows` | table → `aumids`<br>list of tables → `exes` |
| `computer_use.windows.aumids` | `allow` / `deny` → `*` |
| `computer_use.windows.exes[]` | `allow` / `deny` → `access`<br>text → `binary_name`, `product_name`, `publisher_name` |
| `experimental_thread_store` | `local` → `type` |

### features

| Path | Fields by type or allowed value |
| --- | --- |
| `features.apps_mcp_path_override` | boolean → `enabled`<br>text → `path` |
| `features.async_compaction` | boolean → `enabled`<br>integer → `model_async_compact_threshold_percent` |
| `features.code_mode` | integer → `default_exec_yield_time_ms`, `tool_input_schema_max_bytes`<br>list of text → `direct_only_tool_namespaces`, `excluded_tool_namespaces`<br>boolean → `enabled`, `experimental_show_cell_overhead` |
| `features.code_mode_host` | boolean → `disable_in_process_fallback`, `enabled` |
| `features.context_management` | boolean → `experimental_mode` |
| `features.current_time_reminder` | `system` / `external` → `clock_source`<br>`any_inference` / `after_user_or_tool_output` → `delivery_mode`<br>boolean → `enabled`, `sleep_tool`<br>integer → `reminder_interval_seconds` |
| `features.guardianv2` | integer → `async_classifier_conversation_token_limit`, `max_action_tokens`, `max_classifier_instruction_tokens`, `max_parent_compaction_tokens`, `max_tool_call_lag`<br>`snapshot` / `conversation` → `async_classifier_mode`<br>boolean → `async_elastic_budgeting`, `enabled`, `free_guardian`, `persist_scores`, `reuse_parent_compaction`, `sync_elastic_budgeting`, `thread_context`<br>table → `async_elastic_sections`, `review_scope`, `sync_elastic_sections`, `transcript`<br>text → `classifier_instructions`, `reasoning_effort`<br>number → `review_threshold`<br>`line` / `json` → `transcript_mode` |
| `features.guardianv2.async_elastic_sections` | table → `*` |
| `features.guardianv2.async_elastic_sections.*` | integer → `max_section_entry_tokens`, `max_total_section_tokens`, `min_total_section_tokens`<br>list of text → `nested_tool_names` |
| `features.guardianv2.review_scope` | boolean → `computer_use_only`, `sandboxed_exec_commands` |
| `features.guardianv2.sync_elastic_sections` | table → `*` |
| `features.guardianv2.sync_elastic_sections.*` | integer → `max_section_entry_tokens`, `max_total_section_tokens`, `min_total_section_tokens`<br>list of text → `nested_tool_names` |
| `features.guardianv2.transcript` | boolean → `include_images`<br>integer → `max_message_entry_tokens`, `max_message_transcript_tokens`, `max_recent_non_user_entries`, `max_tool_entry_tokens`, `max_tool_transcript_tokens`<br>list of `tool_calls` / `tool_outputs` / `reasoning` → `sources` |
| `features.guardianv3` | boolean → `enabled`, `message_board_in_memory`, `shadow_enabled`<br>table → `housekeeper`, `reviewer`<br>integer → `max_instruction_tokens`, `shadow_board_limit_mib` |
| `features.guardianv3.housekeeper` | table → `batch_limit`<br>integer → `batch_timeout_ms`<br>text → `routing_instructions` |
| `features.guardianv3.housekeeper.batch_limit` | integer → `limit`<br>`messages` / `tokens` → `mode` |
| `features.guardianv3.reviewer` | text → `retrieval_instructions` |
| `features.multi_agent_v2` | integer → `default_wait_timeout_ms`, `max_concurrent_threads_per_session`, `max_wait_timeout_ms`, `min_wait_timeout_ms`<br>boolean → `disable_direct_message`, `disable_native_tools`, `enabled`, `expose_spawn_agent_environment_ids`, `expose_spawn_agent_model_overrides`, `expose_spawn_agent_service_tier`, `hide_spawn_agent_metadata`, `interrupt_at_item_boundary`, `message_board_in_memory`, `non_code_mode_only`, `preserve_fork_prefix`, `usage_hint_enabled`, `wait_agent_enabled`<br>table → `message_board_remote`<br>text → `multi_agent_mode_hint_text`, `root_agent_usage_hint_text`, `subagent_developer_instructions`, `subagent_usage_hint_text`, `tool_namespace`, `usage_hint_text` |
| `features.multi_agent_v2.message_board_remote` | text → `bearer_token`, `bearer_token_env_var`, `url` |
| `features.network_proxy` | boolean → `allow_local_binding`, `allow_upstream_proxy`, `credential_broker`, `dangerously_allow_all_unix_sockets`, `dangerously_allow_non_loopback_proxy`, `enable_socks5`, `enable_socks5_udp`, `enabled`, `transparent_tcp`<br>table → `credentials`, `domains`, `unix_sockets`<br>`limited` / `full` → `mode`<br>text → `proxy_url`, `socks_url` |
| `features.network_proxy.credentials` | table → `*` |
| `features.network_proxy.credentials.*` | list of `bearer` / `token` / `basic` / `header` → `auth`<br>list of text → `env`, `patterns`, `url_prefixes`<br>text → `header`, `prefix`, `url_prefix_from_env` |
| `features.network_proxy.domains` | `allow` / `deny` → `*` |
| `features.network_proxy.unix_sockets` | `allow` / `deny` → `*` |
| `features.non_prefixed_mcp_tool_names` | boolean → `enabled`<br>list of text → `server_names` |
| `features.rollout_budget` | boolean → `enabled`, `enforce_limit`, `reminder_at_context_start`<br>number → `limit_budget`, `prefill_token_weight`, `sampling_token_weight`<br>integer → `limit_tokens`<br>list of integers → `reminder_at_remaining_tokens` |
| `features.runtime_agent_instances` | boolean → `enabled`<br>`dual_header` / `assertion_only` → `mode` |
| `features.send_message_to_user_async` | boolean → `direct_only`, `root_agent`, `subagents` |
| `features.sleep_tool` | boolean → `enabled`<br>`model_driven` / `always_on` → `mode` |
| `features.token_budget` | integer → `auto_compact_fallback_buffer_tokens`, `reminder_threshold_tokens`<br>text → `auto_compact_fallback_prompt`, `guidance_message`, `reminder_message_template`<br>boolean → `context_window_as_tool_output`, `enabled`, `use_history_notes_extension` |
| `features.tool_registry` | boolean → `error_on_tool_collisions`, `turn_metadata_includes_tool_info` |

### feedback – memories

| Path | Fields by type or allowed value |
| --- | --- |
| `feedback` | boolean → `enabled` |
| `ghost_snapshot` | boolean → `disable_warnings`<br>integer → `ignore_large_untracked_dirs`, `ignore_large_untracked_files` |
| `goals` | integer → `max_goal_token_budget` |
| `history` | integer → `max_bytes`<br>`save-all` / `none` → `persistence` |
| `hooks` | list of tables → `Interrupt`, `PermissionRequest`, `PostCompact`, `PostModelRequest`, `PostToolUse`, `PreCompact`, `PreModelRequest`, `PreToolUse`, `SessionEnd`, `SessionStart`, `Stop`, `SubagentStart`, `SubagentStop`, `UserPromptSubmit`<br>table → `state` |
| `hooks.EVENT[]` | list of tables → `hooks`<br>text → `matcher` |
| `hooks.EVENT[].hooks[]` | integer → `additionalContextLimit`, `timeout`<br>boolean → `async`<br>text → `command`, `commandWindows`, `statusMessage`, `server`, `tool`<br>`continue` / `block` → `onFailure`<br>`agent` / `command` / `mcp_tool` / `prompt` → `type`<br>table → `input` |
| `hooks.state` | table → `*` |
| `hooks.state.*` | boolean → `enabled`<br>text → `trusted_content_hash`, `trusted_hash` |
| `marketplaces` | table → `*` |
| `marketplaces.*` | boolean → `auto_update`<br>text → `last_revision`, `last_updated`, `ref`, `source`<br>`git` / `local` → `source_type`<br>list of text → `sparse_paths` |
| `mcp_enterprise_managed_auth` | table → `idp` |
| `mcp_enterprise_managed_auth.idp` | text → `client_id`, `client_secret`, `issuer`<br>`client_secret_basic` / `client_secret_post` → `token_endpoint_auth_method` |
| `mcp_servers` | table → `*` |
| `mcp_servers.*` | list of text → `args`, `disabled_tools`, `enabled_tools`, `http_headers_helper_env_vars`, `scopes`<br>`oauth` / `chatgpt` / `ema_auth` → `auth`<br>text → `bearer_token_env_var`, `command`, `cwd`, `environment_id`, `http_headers_helper`, `name`, `oauth_resource`, `url`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>boolean → `enabled`, `required`, `supports_parallel_tool_calls`<br>table → `env`, `env_http_headers`, `http_headers`, `oauth`, `tools`<br>list of text or tables → `env_vars`<br>list of `code_mode` / `deferred` / `direct` → `omit_tools_from`<br>`connection` / `catalog` → `startup_readiness`<br>integer → `startup_timeout_ms`, `tool_input_schema_max_bytes`<br>number → `startup_timeout_sec`, `tool_timeout_sec` |
| `mcp_servers.*.env` | text → `*` |
| `mcp_servers.*.env_http_headers` | text → `*` |
| `mcp_servers.*.env_vars[]` | text → `name`, `source` |
| `mcp_servers.*.http_headers` | text → `*` |
| `mcp_servers.*.oauth` | text → `authorization_server_issuer`, `callback_url`, `client_id`, `client_secret`<br>integer → `callback_port`<br>`client_secret_basic` / `client_secret_post` → `token_endpoint_auth_method` |
| `mcp_servers.*.tools` | table → `*` |
| `mcp_servers.*.tools.*` | `auto` / `prompt` / `writes` / `approve` → `approval_mode`<br>integer → `output_token_limit` |
| `memories` | text → `consolidation_model`, `consolidation_service_tier`, `extract_model`<br>boolean → `dedicated_tools`, `disable_on_external_context`, `dual_write`, `generate_memories`, `use_memories`<br>integer → `max_raw_memories_for_consolidation`, `max_rollout_age_days`, `max_rollouts_per_startup`, `max_unused_days`, `min_rate_limit_remaining_percent`, `min_rollout_idle_hours`<br>`v1` / `v2` → `version` |

### model_providers – tools

| Path | Fields by type or allowed value |
| --- | --- |
| `model_providers` | table → `*` |
| `model_providers.*` | table → `auth`, `aws`, `capabilities`, `env_http_headers`, `gateway_oauth`, `http_headers`, `query_params`<br>text → `base_url`, `credential_file`, `env_key`, `env_key_instructions`, `experimental_bearer_token`, `location`, `model_catalog_url`, `name`, `project_id`, `usage_url`<br>integer → `request_max_retries`, `stream_idle_timeout_ms`, `stream_max_retries`, `websocket_connect_timeout_ms`<br>boolean → `requires_openai_auth`, `supports_standalone_web_search`, `supports_websockets`<br>`responses` → `wire_api` |
| `model_providers.*.auth` | list of text → `args`<br>text → `command`, `cwd`<br>integer → `refresh_interval_ms`, `timeout_ms` |
| `model_providers.*.aws` | table → `auth_refresh`, `credential_export`<br>text → `profile`, `region` |
| `model_providers.*.aws.auth_refresh` | list of text → `args`<br>text → `command`<br>integer → `timeout_ms` |
| `model_providers.*.aws.credential_export` | list of text → `args`<br>text → `command`<br>integer → `timeout_ms` |
| `model_providers.*.capabilities` | boolean → `cyber_access_programs`, `external_web_access`<br>`unsupported` / `v2` → `remote_compaction` |
| `model_providers.*.env_http_headers` | text → `*` |
| `model_providers.*.gateway_oauth` | text → `authorization_url`, `client_id`, `device_authorization_url`, `resource`, `token_url`<br>`keyring` / `file` → `credentials_store`<br>table → `delivery`, `credential_export`<br>integer → `redirect_port`<br>list of text → `scopes` |
| `model_providers.*.gateway_oauth.credential_export` | list of text → `args`<br>text → `command`<br>integer → `timeout_ms` |
| `model_providers.*.gateway_oauth.delivery` | `cookie` / `header` → `kind`<br>text → `name`, `scheme` |
| `model_providers.*.http_headers` | text → `*` |
| `model_providers.*.query_params` | text → `*` |
| `notice` | table → `external_config_migration_prompts`, `model_migrations`<br>boolean → `fast_default_opt_out`, `hide_full_access_warning`, `hide_gov_cloud_guidance`, `hide_gpt-5.1-polyact-max_migration_prompt`, `hide_gpt5_1_migration_prompt`, `hide_rate_limit_model_nudge`, `hide_world_writable_warning` |
| `notice.external_config_migration_prompts` | boolean → `home`<br>integer → `home_last_prompted_at`<br>table → `project_last_prompted_at`, `projects` |
| `notice.external_config_migration_prompts.project_last_prompted_at` | integer → `*` |
| `notice.external_config_migration_prompts.projects` | boolean → `*` |
| `notice.model_migrations` | text → `*` |
| `orchestrator` | table → `mcp`, `skills` |
| `orchestrator.mcp` | boolean → `enabled` |
| `orchestrator.skills` | boolean → `enabled` |
| `otel` | text → `environment`, `headers_helper`<br>`none` / `statsig` / `gateway` / table → `exporter`, `metrics_exporter`, `trace_exporter`<br>integer → `headers_helper_refresh_interval_ms`<br>boolean → `log_agent_responses`, `log_guardian_assessments`, `log_sse_deltas`, `log_user_prompt`<br>table → `span_attributes`, `tool_result`, `tracestate` |
| `otel.exporter` | table → `otlp-http`, `otlp-grpc` |
| `otel.exporter.otlp-grpc` | text → `endpoint`<br>table → `headers`, `tls` |
| `otel.exporter.otlp-grpc.headers` | text → `*` |
| `otel.exporter.otlp-grpc.tls` | text → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.exporter.otlp-http` | text → `endpoint`<br>table → `headers`, `tls`<br>`binary` / `json` → `protocol` |
| `otel.exporter.otlp-http.headers` | text → `*` |
| `otel.exporter.otlp-http.tls` | text → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.metrics_exporter` | table → `otlp-http`, `otlp-grpc` |
| `otel.metrics_exporter.otlp-grpc` | text → `endpoint`<br>table → `headers`, `tls` |
| `otel.metrics_exporter.otlp-grpc.headers` | text → `*` |
| `otel.metrics_exporter.otlp-grpc.tls` | text → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.metrics_exporter.otlp-http` | text → `endpoint`<br>table → `headers`, `tls`<br>`binary` / `json` → `protocol` |
| `otel.metrics_exporter.otlp-http.headers` | text → `*` |
| `otel.metrics_exporter.otlp-http.tls` | text → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.span_attributes` | text → `*` |
| `otel.tool_result` | integer → `max_bytes` |
| `otel.trace_exporter` | table → `otlp-http`, `otlp-grpc` |
| `otel.trace_exporter.otlp-grpc` | text → `endpoint`<br>table → `headers`, `tls` |
| `otel.trace_exporter.otlp-grpc.headers` | text → `*` |
| `otel.trace_exporter.otlp-grpc.tls` | text → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.trace_exporter.otlp-http` | text → `endpoint`<br>table → `headers`, `tls`<br>`binary` / `json` → `protocol` |
| `otel.trace_exporter.otlp-http.headers` | text → `*` |
| `otel.trace_exporter.otlp-http.tls` | text → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.tracestate` | table → `*` |
| `otel.tracestate.*` | text → `*` |
| `permissions` | table → `*` |
| `permissions.*` | table → `credentials`, `filesystem`, `network`, `workspace_roots`<br>text → `description`, `extends` |
| `permissions.*.filesystem` | integer → `glob_scan_max_depth`<br>`read` / `write` / `deny` / table → `*` |
| `permissions.*.network` | boolean → `allow_local_binding`, `allow_upstream_proxy`, `dangerously_allow_all_unix_sockets`, `dangerously_allow_non_loopback_proxy`, `enable_socks5`, `enable_socks5_udp`, `enabled`, `transparent_tcp`<br>table → `domains`, `mitm`, `unix_sockets`<br>`limited` / `full` → `mode`<br>text → `proxy_url`, `socks_url` |
| `permissions.*.network.domains` | `allow`, `deny` → `*` |
| `permissions.*.network.mitm` | table → `actions`, `hooks`<br>integer → `version` |
| `permissions.*.network.mitm.actions` | table → `*` |
| `permissions.*.network.mitm.actions.*` | table → `aws_sigv4`, `body_secret_substitution`<br>list of tables → `inject_request_headers`<br>list of text → `strip_request_headers` |
| `permissions.*.network.mitm.actions.*.aws_sigv4` | table → `access_key_id`, `secret_access_key`, `session_token`<br>integer → `max_body_bytes`, `port`<br>text → `placeholder_access_key_id`, `region`, `service` |
| `permissions.*.network.mitm.actions.*.aws_sigv4.access_key_id` | text → `env_var`, `file` |
| `permissions.*.network.mitm.actions.*.aws_sigv4.secret_access_key` | text → `env_var`, `file` |
| `permissions.*.network.mitm.actions.*.aws_sigv4.session_token` | text → `env_var`, `file` |
| `permissions.*.network.mitm.actions.*.body_secret_substitution` | integer → `max_body_bytes`, `port`<br>list of tables → `replacements` |
| `permissions.*.network.mitm.actions.*.body_secret_substitution.replacements[]` | text → `placeholder`<br>table → `secret` |
| `permissions.*.network.mitm.actions.*.body_secret_substitution.replacements[].secret` | text → `env_var`, `file` |
| `permissions.*.network.mitm.actions.*.inject_request_headers[]` | text → `name`, `placeholder`, `prefix`, `secret_env_var`, `secret_file` |
| `permissions.*.network.mitm.hooks` | table → `*` |
| `permissions.*.network.mitm.hooks.*` | list of text → `action`, `methods`, `path_prefixes`, `schemes`<br>any → `body`<br>table → `headers`, `query`<br>text → `host`<br>list of integers → `ports` |
| `permissions.*.network.mitm.hooks.*.headers` | list of text → `*` |
| `permissions.*.network.mitm.hooks.*.query` | list of text → `*` |
| `permissions.*.network.unix_sockets` | `allow`, `deny` → `*` |
| `permissions.*.workspace_roots` | boolean → `*` |
| `plugins` | table → `_default`, `*` |
| `plugins.*` | table → `apps`, `mcp_servers`<br>boolean → `auto_provision`, `enabled`<br>text → `release_id`, `remote_plugin_id` |
| `plugins.*.apps` | table → `*` |
| `plugins.*.apps.*` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>boolean → `default_tools_enabled`, `destructive_enabled`, `enabled`, `open_world_enabled`<br>table → `links`, `tools`<br>list of `code_mode` / `deferred` / `direct` → `omit_tools_from` |
| `plugins.*.apps.*.links` | table → `*` |
| `plugins.*.apps.*.links.*` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode` |
| `plugins.*.apps.*.tools` | table → `*` |
| `plugins.*.apps.*.tools.*` | `auto` / `prompt` / `writes` / `approve` → `approval_mode`<br>`user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>boolean → `enabled` |
| `plugins.*.mcp_servers` | table → `*` |
| `plugins.*.mcp_servers.*` | `auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>list of text → `disabled_tools`, `enabled_tools`<br>boolean → `enabled`<br>table → `tools` |
| `plugins.*.mcp_servers.*.tools` | table → `*` |
| `plugins.*.mcp_servers.*.tools.*` | `auto` / `prompt` / `writes` / `approve` → `approval_mode`<br>integer → `output_token_limit` |
| `plugins._default` | boolean → `enabled` |
| `projects` | table → `*` |
| `projects.*` | `trusted` / `untrusted` → `trust_level` |
| `realtime` | `webrtc` / `websocket` → `transport`<br>`conversational` / `transcription` → `type`<br>`v1` / `v2` / `v3` → `version` |
| `responses` | `streaming` / `after_complete_response` → `process_mode` |
| `responses_api_metadata` | text → `*` |
| `rollout_trace` | integer → `max_bytes`, `max_payload_bytes` |
| `sandbox_workspace_write` | boolean → `exclude_slash_tmp`, `exclude_tmpdir_env_var`, `network_access`<br>list of text → `writable_roots` |
| `shell_environment_policy` | list of text → `exclude`, `include_only`<br>boolean → `experimental_use_profile`, `ignore_default_excludes`<br>table → `filters`, `set`<br>`core` / `all` / `none` → `inherit` |
| `shell_environment_policy.filters` | `include` / `exclude` → `*` |
| `shell_environment_policy.set` | text → `*` |
| `skills` | table → `bundled`<br>list of tables → `config`<br>boolean → `include_instructions`<br>integer → `max_context_tokens` |
| `skills.bundled` | boolean → `enabled` |
| `skills.config[]` | boolean → `enabled`<br>text → `name`, `path` |
| `tool_suggest` | list of tables → `disabled_tools`, `discoverables` |
| `tool_suggest.disabled_tools[]` | text → `id`<br>`connector` / `plugin` → `type` |
| `tool_suggest.discoverables[]` | text → `id`<br>`connector` / `plugin` → `type` |
| `tools` | table → `experimental_request_user_input`, `update_plan`, `web_search` |
| `tools.experimental_request_user_input` | boolean → `enabled` |
| `tools.update_plan` | boolean → `enabled` |
| `tools.web_search` | list of text → `allowed_domains`<br>`low` / `medium` / `high` → `context_size`<br>table → `location` |
| `tools.web_search.location` | text → `city`, `country`, `region`, `timezone` |

### tui – windows

| Path | Fields by type or allowed value |
| --- | --- |
| `tui` | `project` / `status` / `model` → `agents_overview_grouping`<br>`auto` / `always` / `never` → `alternate_screen`, `copy_on_select`<br>boolean → `animations`, `auto_recap`, `collapse_turn_details`, `copy_on_select_clear_selection`, `disable_paste_burst`, `fullscreen_transcript`, `question_esc_back`, `raw_output_mode`, `screen_reader_detection_done`, `show_server_version_notice`, `show_tooltips`, `status_line_use_colors`, `vim_mode_default`<br>table → `default_cloud_environments`, `default_hosts`, `effects`, `keymap`, `model_availability_nux`, `presets`, `rendering`<br>integer → `max_conversation_width`, `sidebar_width_percent`, `terminal_resize_reflow_max_rows`<br>number → `mouse_scroll_speed`<br>`unfocused` / `always` → `notification_condition`<br>`auto` / `osc9` / `osc777` / `bel` → `notification_method`<br>boolean / list of text → `notifications`<br>text → `pet`, `theme`<br>`composer` / `screen-bottom` → `pet_anchor`<br>`current` / `session` → `resume_cwd`<br>`auto` / `on` / `off` → `right_click_paste`<br>`comfortable` / `dense` → `session_picker_view`<br>list of text → `status_line`, `terminal_title`<br>`default` / table → `status_line_provider` |
| `tui.default_cloud_environments` | table → `*` |
| `tui.default_cloud_environments.*` | text → `*` |
| `tui.default_hosts` | table → `*` |
| `tui.default_hosts.*` | text → `*` |
| `tui.effects` | boolean → `effort`, `progress`, `shimmer`, `starfield`, `title`, `welcome` |
| `tui.keymap` | table → `agents`, `approval`, `chat`, `composer`, `editor`, `global`, `list`, `pager`, `vim_normal`, `vim_operator`, `vim_search`, `vim_text_object` |
| `tui.keymap.agents` | text / list of text → `archive`, `delete`, `fork`, `hide`, `new_task`, `new_worktree`, `next_group`, `previous_group`, `rename`, `resume`, `search`, `stop`, `toggle_grouping`, `toggle_pin` |
| `tui.keymap.approval` | text / list of text → `approve`, `approve_for_prefix`, `approve_for_session`, `cancel`, `decline`, `deny`, `open_fullscreen`, `open_thread` |
| `tui.keymap.chat` | text / list of text → `decrease_reasoning_effort`, `edit_queued_message`, `increase_reasoning_effort`, `interrupt_turn`, `next_permission_mode`, `open_presets`, `previous_permission_mode`, `prompt_stack_back`, `scroll_down`, `scroll_up`, `skip_question`, `toggle_voice`, `toggle_voice_mute` |
| `tui.keymap.composer` | text / list of text → `history_search_next`, `history_search_previous`, `queue`, `redo`, `submit`, `toggle_shortcuts`, `undo` |
| `tui.keymap.editor` | text / list of text → `delete_backward`, `delete_backward_word`, `delete_forward`, `delete_forward_word`, `insert_newline`, `kill_line_end`, `kill_line_start`, `kill_whole_line`, `move_down`, `move_left`, `move_line_end`, `move_line_start`, `move_right`, `move_up`, `move_word_left`, `move_word_right`, `yank` |
| `tui.keymap.global` | text / list of text → `change_host`, `choose_cloud_environment`, `clear_terminal`, `close_sidebar_tab`, `copy`, `equalize_pane_widths`, `find_transcript`, `focus_activity`, `focus_main_composer`, `focus_pane_left`, `focus_pane_right`, `focus_sidebar_content`, `focus_sidebar_tabs`, `hide_pane`, `leader`, `maximize_pane_width`, `minimize_pane_width`, `move_divider_left`, `move_divider_right`, `open_agents`, `open_external_editor`, `open_transcript`, `queue`, `resize_panes`, `select_transcript`, `sidebar_down`, `sidebar_up`, `submit`, `toggle_fast_mode`, `toggle_pane_zoom`, `toggle_raw_output`, `toggle_shortcuts`, `toggle_side_conversation`, `toggle_vim_mode` |
| `tui.keymap.list` | text / list of text → `accept`, `cancel`, `jump_bottom`, `jump_top`, `move_down`, `move_left`, `move_right`, `move_up`, `page_down`, `page_up` |
| `tui.keymap.pager` | text / list of text → `close`, `close_transcript`, `find`, `half_page_down`, `half_page_up`, `jump_bottom`, `jump_top`, `mark_markdown`, `page_down`, `page_up`, `scroll_down`, `scroll_up` |
| `tui.keymap.vim_normal` | text / list of text → `append_after_cursor`, `append_line_end`, `cancel_operator`, `change_to_line_end`, `delete_char`, `delete_char_backward`, `delete_to_line_end`, `enter_insert`, `enter_replace_mode`, `find_backward`, `find_forward`, `insert_line_start`, `jump_bottom`, `jump_top`, `move_down`, `move_left`, `move_line_end`, `move_line_start`, `move_right`, `move_up`, `move_word_backward`, `move_word_end`, `move_word_forward`, `open_line_above`, `open_line_below`, `paste_after`, `paste_before`, `redo`, `repeat_last_change`, `replace_char`, `start_change_operator`, `start_delete_operator`, `start_yank_operator`, `substitute_char`, `substitute_line`, `till_backward`, `till_forward`, `undo`, `yank_line` |
| `tui.keymap.vim_operator` | text / list of text → `cancel`, `delete_line`, `motion_down`, `motion_find_backward`, `motion_find_forward`, `motion_jump_bottom`, `motion_jump_top`, `motion_left`, `motion_line_end`, `motion_line_start`, `motion_right`, `motion_till_backward`, `motion_till_forward`, `motion_up`, `motion_word_backward`, `motion_word_end`, `motion_word_forward`, `select_around_text_object`, `select_inner_text_object`, `yank_line` |
| `tui.keymap.vim_search` | text / list of text → `backward`, `forward`, `next`, `previous` |
| `tui.keymap.vim_text_object` | text / list of text → `backtick`, `big_word`, `braces`, `brackets`, `cancel`, `double_quote`, `parentheses`, `single_quote`, `word` |
| `tui.model_availability_nux` | integer → `*` |
| `tui.presets` | table → `*` |
| `tui.presets.*` | text → `input`, `label` |
| `tui.rendering` | boolean → `lists`, `math`, `mermaid`, `tables` |
| `tui.status_line_provider` | text → `server`, `tool` |
| `windows` | boolean → `allow_mxc`<br>`elevated` / `unelevated` / `mxc` → `sandbox` |

## Feature stages

These groups combine all 257 direct entries under `[features]` with the [feature registry](../../polyact-rs/features/src/lib.rs) reported by `pa features list` in 0.177.4. The command shows effective values on your installation. Removed entries have no supported use. A registry entry alone does not guarantee a valid TOML key.

Most switches take a boolean. The following also have structured settings in the nested index. Check the schema before changing them.

`apps_mcp_path_override`, `async_compaction`, `code_mode`, `code_mode_host`, `context_management`, `current_time_reminder`, `guardianv2`, `guardianv3`, `multi_agent_v2`, `network_proxy`, `non_prefixed_mcp_tool_names`, `rollout_budget`, `runtime_agent_instances`, `send_message_to_user_async`, `sleep_tool`, `token_budget`, `tool_registry`

### Stable

- `api_key_cyber_access_programs`, `api_key_model_discovery`, `apps`, `auth_elicitation`, `bedrock_setup_wizard`, `browser_annotation_api`, `browser_use`, `browser_use_external`, `browser_use_full_cdp_access`, `cli_daybreak`, `code_mode_host`, `code_mode_host_output_truncation`
- `code_mode_interrupt`, `command_sessions_world_state`, `compaction_image_budget`, `computer_use`, `concurrent_reasoning_summaries`, `content_item_kinds`, `daemon_auto_start`, `daemon_updates`, `defer_async_user_messaging`, `defer_goal_tools`, `deferred_tool_world_state`, `enable_request_compression`
- `fast_mode`, `gateway_setup_wizard`, `gcp_setup_wizard`, `goals`, `guardian_approval`, `guardian_include_additional_context`, `guardian_reuse_parent_compaction`, `hide_model_catalog_in_context`, `hooks`, `image_generation`, `in_app_browser`, `in_app_chat`
- `in_app_dictation`, `in_app_local_automation`, `in_app_updates`, `in_app_voice`, `incremental_tools`, `incremental_tools_legacy`, `incremental_tools_legacy_gcp`, `mcp_connection_sharing`, `mcp_lazy_stdio_startup`, `mcp_oauth_refresh_coordination`, `mcp_shared_repl_cwd`, `memories`
- `mentions_v2`, `model_catalog_in_context`, `model_catalog_lookup`, `multi_agent_v2`, `omit_skill_descriptions`, `pets`, `pets_creation`, `plugin_sharing`, `plugins`, `prediction_preserve_parent_tools`, `reasoning_effort_override`, `recommended_plugins`
- `remote_plugin`, `retain_client_tool_outputs`, `secret_auth_storage`, `shell_snapshot`, `shell_tool`, `skill_mcp_dependency_install`, `sleep_tool`, `suppress_model_change_announcements`, `system_proxy_fallback`, `tool_call_mcp_elicitation`, `tool_suggest`, `tui_workspace`
- `ultrafast_mode`, `unbounded_connection_retries`, `unified_exec`, `unified_exec_tty`, `unified_image_budget`, `untrusted_as_tool_output`, `view_image`, `web_search_indexed_default`, `workspace_dependencies`, `write_stdin_approval`

### Experimental

- `analytics_plan_history`, `login_shell_package_path`, `network_proxy`, `prevent_idle_sleep`, `respect_system_proxy`, `tui_extensions_statusline`, `tui_multi_backend`

### Under development

- `agent_message_board`, `agent_message_board_mcp`, `app_server_websocket_compression`, `apply_patch_streaming_events`, `apps_early_resource_discovery`, `artifact`, `async_compaction`, `async_compaction_root_only`, `background_paginated_rollout_migration`, `catalog_apps_instructions`, `chronicle`, `cli_resume_account_check`
- `code_mode`, `code_mode_all_tools_schema`, `code_mode_mcp_result_dedup`, `code_mode_only`, `code_mode_only_strict_3p_tools`, `code_mode_prewarm`, `code_mode_schema_composition`, `code_mode_tool_search`, `compact_filesystem_context`, `compress_skill_paths`, `config_tools`, `connector_tool_result_passthrough`
- `context_management`, `credential_masking`, `critical_path_timing`, `current_time_reminder`, `cwd_relative_turn_diffs`, `daybreak_program_propagation`, `default_mode_request_user_input`, `defer_current_time_tool`, `defer_environment_context`, `defer_image_generation`, `defer_mailbox_preemption`, `deferred_executor`
- `enable_mcp_apps`, `exec_permission_approvals`, `executed_tool_call_metadata`, `executor_capability_discovery`, `executor_capability_discovery_v2`, `external_agent_memory_import`, `file_backed_tool_audio`, `guardian_audio_transcription`, `guardian_conversation_history_tools`, `guardian_denial_reconsideration`, `guardian_enhanced_node_repl_transcripts`, `guardian_native_multi_agent_history`
- `guardian_nested_approval_context`, `guardian_node_repl_transcript_images`, `guardian_recorded_items`, `guardian_root_handoff_context`, `guardian_trust_orchestrator_connectors`, `guardianv2`, `guardianv2_decisions_comparison`, `guardianv3`, `guardianv3.shadow_enabled`, `image_generation_animation`, `image_resize_notice`, `incremental_exec_tools`
- `instant_interrupt`, `interrupt_on_cancel`, `local_thread_store_compression`, `mcp_2026_07_28`, `mcp_refresh_reason_telemetry`, `mcp_tool_list_changed`, `multi_agent_v2_dynamic_tools`, `multi_env_copy_file`, `multi_environment_mcp`, `non_prefixed_mcp_tool_names`, `nonfatal_clock_read_errors`, `omit_app_server_notification_media`
- `omit_tool_namespace_descriptions`, `output_token_replay`, `per_environment_context`, `polyact_apps_mcp_2026_07_28`, `powershell_shell_version`, `prefer_mxc`, `psp`, `realtime_frames_local`, `request_permissions_tool`, `restored_history_prewarm`, `retain_client_developer_messages`, `rollout_budget`
- `runtime_agent_instances`, `runtime_metrics`, `safe_image_decoder`, `send_message_to_user_async`, `shell_snapshot_v2`, `simplified_selection_hints`, `skill_catalog_deltas`, `skip_host_skill_discovery`, `standalone_web_search`, `statsig_gates`, `step_model_switching`, `subagent_default_context_limits`
- `subagent_thread_environments`, `terminal_visualization_instructions`, `token_budget`, `tui_dots`, `use_agent_identity`, `use_xaa`, `utc_environment_date`, `wake_on_agent_messages`, `windows_sandbox_service`

### Deprecated

- `multi_agent`, `use_legacy_landlock`, `web_search_cached`, `web_search_request`

### Removed

- `apply_patch_freeform`, `apply_patch_preserve_line_endings`, `apps_mcp_path_override`, `code_mode_buffered_exec`, `code_mode_host_grpc`, `code_mode_tool_description_first`, `collaboration_modes`, `elevated_windows_sandbox`, `enable_fanout`, `experimental_windows_sandbox`, `external_migration`, `guardian_ext`
- `guardian_native_action_framing`, `guardianv2.thread_context`, `image_detail_original`, `item_ids`, `js_repl`, `js_repl_tools_only`, `local_thread_store_shared_compression`, `multi_agent_mode`, `personality`, `plugin_discovery_prefetch`, `plugin_hooks`, `polyact_git_commit`
- `realtime_conversation`, `remote_compaction_v2`, `remote_control`, `remote_models`, `request_rule`, `resize_all_images`, `responses_websockets`, `responses_websockets_v2`, `search_tool`, `send_async_message`, `shell_zsh_fork`, `skill_env_var_dependency_prompt`
- `skill_search`, `sqlite`, `stable_environment_tools`, `steer`, `terminal_resize_reflow`, `tool_search`, `tool_search_always_defer_mcp_tools`, `transcript_v2`, `tui_app_server`, `unavailable_dummy_tools`, `undo`, `unified_exec_zsh_fork`
- `use_linux_sandbox_bwrap`, `workspace_owner_usage_nudge`, `worktrees`

### Schema only

- `collab`, `connectors`, `enable_experimental_windows_sandbox`, `experimental_use_unified_exec_tool`, `imagegenext`, `memory_tool`, `polyact_hooks`, `request_permissions`, `telepathy`, `tool_registry`, `web_search`
