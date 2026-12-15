[文档首页](README.md) · [English](../en/config-keys.md)

# 配置键索引

按键名搜索，或跳至[嵌套设置](#嵌套设置)和[功能状态](#功能状态)。文件位置、环境变量和操作示例见[参考页](config-reference.md)与[配置指南](configuration.md)。

索引覆盖仓库内 [config.toml schema](../../polyact-rs/core/config.schema.json) 的全部 110 个顶层键，包括兼容字段、客户端状态与实验选项。可用性取决于版本、功能开关、服务商和策略。取值范围、必填字段和互斥格式见 schema。

## 顶层键

| 配置键 | 用途 |
| --- | --- |
| `scheduler` (布尔值)<br>`polyact_parallelism` (整数) | 调度器与线程节点并发上限，默认开启、上限为 8。 |
| `scheduler_follow_up` (`light` / `balanced` / `thorough`)<br>`scheduler_response_detail` (`concise` / `balanced` / `detailed`) | 追查程度与最终答复详略。 |
| `agents` (表) | 原生子 Agent 的限制与角色定义。独立于调度并发上限。 |
| `goals` (表) | 目标预算。 |
| `model` (文本)<br>`review_model` (文本) | 主模型和审查专用模型。 |
| `model_provider` (文本)<br>`model_providers` (表)<br>`oss_provider` (文本) | 当前服务商、自定义服务商和本地服务偏好。 |
| `openai_base_url` (文本)<br>`chatgpt_base_url` (文本) | 分别指定 OpenAI API 和 ChatGPT 服务地址。 |
| `model_catalog_json` (文本)<br>`model_instructions_file` (文本) | 启动时加载模型目录或替换模型内置指令，先审查文件内容。 |
| `model_context_window` (整数)<br>`model_auto_compact_token_limit` (整数)<br>`model_auto_compact_token_limit_scope` (`total` / `body_after_prefix`)<br>`model_post_turn_compact_threshold_percent` (整数) | 窗口大小、自动压缩的 token 阈值、计数范围和回合结束时的百分比阈值。百分比为零时关闭最后一项触发条件。 |
| `model_reasoning_effort` (文本)<br>`plan_mode_reasoning_effort` (文本)<br>`model_reasoning_summary` (`auto` / `concise` / `detailed` / `none`)<br>`model_verbosity` (`low` / `medium` / `high`) | 推理强度、计划模式单独设置、推理摘要与模型输出详略，取决于模型支持。 |
| `service_tier` (文本)<br>`responses` (表)<br>`responses_api_metadata` (表) | 服务层级、响应处理和产品管理的请求元数据。 |
| `compact_prompt` (文本)<br>`experimental_compact_prompt_file` (文本) | 压缩提示词和实验性提示文件。 |
| `instructions` (文本)<br>`developer_instructions` (文本) | 指令字段。项目规范推荐使用 AGENTS.md。 |
| `include_apps_instructions` (布尔值)<br>`include_collaboration_mode_instructions` (布尔值)<br>`include_permissions_instructions` (布尔值)<br>`include_environment_context` (布尔值)<br>`include_environment_context_time` (布尔值) | 控制应用、协作、权限、环境和时间信息是否加入上下文。 |
| `project_doc_fallback_filenames` (数组元素为文本)<br>`project_doc_max_bytes` (整数)<br>`project_root_markers` (数组元素为文本)<br>`projects` (表) | 项目说明备用文件、字节上限、根标记和各项目的信任设置。 |
| `approval_policy` (`on-request` / 表 / `never`)<br>`approvals_reviewer` (`user` / `auto_review` / `guardian_subagent`)<br>`auto_review` (表) | 审批流程、审批人和自动审查设置。 |
| `sandbox_mode` (`read-only` / `workspace-write` / `danger-full-access`)<br>`sandbox_workspace_write` (表)<br>`default_permissions` (文本)<br>`permissions` (表) | 沙箱模式或具名权限方案，选择一种方式配置。 |
| `allow_login_shell` (布尔值)<br>`shell_environment_policy` (表) | 登录 shell 和子进程环境。 |
| `allow_symlinked_polyact_home` (布尔值)<br>`windows` (表) | macOS 沙箱下的符号链接处理和 Windows 沙箱设置。 |
| `cli_auth_credentials_store` (`file` / `keyring` / `auto` / `ephemeral`)<br>`forced_login_method` (`chatgpt` / `api`)<br>`forced_chatgpt_workspace_id` (文本 / 数组元素为文本) | 凭据存储和登录限制。 |
| `features` (表)<br>`suppress_unstable_features_warning` (布尔值) | 功能设置及不稳定功能提示。 |
| `skills` (表)<br>`plugins` (表)<br>`marketplaces` (表)<br>`hooks` (表) | 技能发现、插件启用、市场来源和事件处理。 |
| `mcp_servers` (表)<br>`mcp_optional_startup_grace_ms` (整数) | 服务定义和可选服务启动等待时间，默认 1000 毫秒。 |
| `mcp_oauth_callback_port` (整数)<br>`mcp_oauth_callback_url` (文本)<br>`mcp_oauth_credentials_store` (`auto` / `file` / `keyring` / `disabled`)<br>`mcp_enterprise_managed_auth` (表) | OAuth 回调、凭据存储和企业身份服务。 |
| `apps` (表)<br>`apps_mcp_product_sku` (文本) | 应用权限和宿主管理的请求所用产品标识。 |
| `tools` (表)<br>`web_search` (`disabled` / `cached` / `indexed` / `live`)<br>`tool_suggest` (表) | 工具设置、网页搜索模式和安装建议。 |
| `tool_output_token_limit` (整数)<br>`background_terminal_max_timeout` (整数) | 工具输出 token 预算和后台终端单次轮询上限（毫秒）。 |
| `browser_use` (表)<br>`computer_use` (表)<br>`code_mode` (表) | 浏览器和桌面工具的访问规则，以及可用时的代码模式设置。 |
| `memories` (表)<br>`history` (表)<br>`log_dir` (文本)<br>`sqlite_home` (文本) | 跨会话记忆、输入历史、日志及数据库存放位置。 |
| `rollout_trace` (表)<br>`otel` (表)<br>`analytics` (表)<br>`feedback` (表) | 跟踪大小限制、OpenTelemetry、分析和反馈。检查哪些数据会离开本机。 |
| `tui` (表)<br>`file_opener` (`vscode` / `vscode-insiders` / `windsurf` / `cursor` / `none`)<br>`notify` (数组元素为文本) | 终端显示和按键、文件链接和外部通知命令。 |
| `hide_agent_reasoning` (布尔值)<br>`show_raw_agent_reasoning` (布尔值) | 是否显示服务商提供的推理事件。 |
| `notice` (表)<br>`check_for_update_on_startup` (布尔值) | 已记录的提示和启动更新检查。本地包需要手动更新。 |
| `thread_unload_delay_secs` (整数) | 应用服务器卸载空闲线程的延迟秒数。 |
| `cloud` (表)<br>`orchestrator` (表)<br>`desktop` (表)<br>`daybreak` (布尔值) | 特定宿主的设置和 Daybreak 偏好。 |
| `audio` (表)<br>`realtime` (表)<br>`experimental_realtime_start_instructions` (文本)<br>`experimental_realtime_webrtc_call_base_url` (文本)<br>`experimental_realtime_ws_backend_prompt` (文本)<br>`experimental_realtime_ws_base_url` (文本)<br>`experimental_realtime_ws_model` (文本)<br>`experimental_realtime_ws_startup_context` (文本) | 音频设备及实验性实时会话参数。 |
| `experimental_thread_store` (表)<br>`experimental_use_unified_exec_tool` (布尔值) | 实验性存储和执行设置。 |
| `profile` (文本)<br>`profiles` (表) | 旧式预设可能导致启动失败，迁移到 `NAME.config.toml`。 |
| `ghost_snapshot` (表)<br>`personality` (`none` / `friendly` / `pragmatic`)<br>`disable_paste_burst` (布尔值) | 兼容字段。请用 `tui.disable_paste_burst` 控制粘贴行为。 |

## 嵌套设置

将左列路径与右列的直接子键组合，例如 `tui` 与 `animations` 组成 `tui.animations`。将 `*` 换成名称或映射键。`[]` 表示数组中的元素，例如 `skills.config[]` 对应 `[[skills.config]]`。斜线分隔备选类型或取值。不同格式的字段可能互斥。

具名[权限方案](../../polyact-rs/config/src/permissions_toml.rs)包含动态路径和域名键。14 个钩子事件共用处理器格式，下文以 `EVENT` 代表事件名。旧式 `profiles.*` 见 schema 的 `ConfigProfile` 定义。新预设文件使用上述顶层键。

### agents – computer_use

| 路径 | 按类型或可选值归类的子键 |
| --- | --- |
| `agents` | 文本 → `default_subagent_model`, `default_subagent_reasoning_effort`<br>布尔值 → `enabled`, `interrupt_message`<br>整数 → `max_concurrent_threads_per_session`, `max_depth`<br>表 → `*` |
| `agents.*` | 文本 → `config_file`, `description`<br>数组元素为文本 → `nickname_candidates` |
| `analytics` | 布尔值 → `enabled` |
| `approval_policy` | 表 → `granular` |
| `approval_policy.granular` | 布尔值 → `mcp_elicitations`, `request_permissions`, `rules`, `sandbox_approval`, `skill_approval` |
| `apps` | 表 → `_default`, `*` |
| `apps.*` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>布尔值 → `default_tools_enabled`, `destructive_enabled`, `enabled`, `open_world_enabled`<br>表 → `links`, `tools`<br>数组元素为`code_mode` / `deferred` / `direct` → `omit_tools_from` |
| `apps.*.links` | 表 → `*` |
| `apps.*.links.*` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode` |
| `apps.*.tools` | 表 → `*` |
| `apps.*.tools.*` | `auto` / `prompt` / `writes` / `approve` → `approval_mode`<br>`user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>布尔值 → `enabled` |
| `apps._default` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>布尔值 → `destructive_enabled`, `enabled`, `open_world_enabled` |
| `audio` | 文本 → `microphone`, `speaker`<br>整数 / 数组元素为整数 → `microphone_channel` |
| `auto_review` | `default` / `strict` → `circuit_break_action`<br>整数 → `conversation_history_max_output_tokens`, `timeout_ms`<br>文本 → `experimental_conversation_history_prompt`, `policy` |
| `browser_use` | 布尔值 → `allow_history_access`<br>表 → `default_origin_policy`, `origins` |
| `browser_use.default_origin_policy` | `allow` / `deny` → `access`, `downloads`, `full_cdp_access`, `uploads` |
| `browser_use.origins` | 表 → `*` |
| `browser_use.origins.*` | `allow` / `deny` → `access`, `downloads`, `full_cdp_access`, `uploads` |
| `cloud` | 表 → `skills` |
| `cloud.skills` | 布尔值 → `enabled` |
| `code_mode` | 整数 → `heartbeat_interval_s` |
| `computer_use` | `allow` / `deny` → `default_app_access`<br>表 → `macos`, `windows` |
| `computer_use.macos` | 表 → `bundle_ids` |
| `computer_use.macos.bundle_ids` | `allow` / `deny` → `*` |
| `computer_use.windows` | 表 → `aumids`<br>数组元素为表 → `exes` |
| `computer_use.windows.aumids` | `allow` / `deny` → `*` |
| `computer_use.windows.exes[]` | `allow` / `deny` → `access`<br>文本 → `binary_name`, `product_name`, `publisher_name` |
| `experimental_thread_store` | `local` → `type` |

### features

| 路径 | 按类型或可选值归类的子键 |
| --- | --- |
| `features.apps_mcp_path_override` | 布尔值 → `enabled`<br>文本 → `path` |
| `features.async_compaction` | 布尔值 → `enabled`<br>整数 → `model_async_compact_threshold_percent` |
| `features.code_mode` | 整数 → `default_exec_yield_time_ms`, `tool_input_schema_max_bytes`<br>数组元素为文本 → `direct_only_tool_namespaces`, `excluded_tool_namespaces`<br>布尔值 → `enabled`, `experimental_show_cell_overhead` |
| `features.code_mode_host` | 布尔值 → `disable_in_process_fallback`, `enabled` |
| `features.context_management` | 布尔值 → `experimental_mode` |
| `features.current_time_reminder` | `system` / `external` → `clock_source`<br>`any_inference` / `after_user_or_tool_output` → `delivery_mode`<br>布尔值 → `enabled`, `sleep_tool`<br>整数 → `reminder_interval_seconds` |
| `features.guardianv2` | 整数 → `async_classifier_conversation_token_limit`, `max_action_tokens`, `max_classifier_instruction_tokens`, `max_parent_compaction_tokens`, `max_tool_call_lag`<br>`snapshot` / `conversation` → `async_classifier_mode`<br>布尔值 → `async_elastic_budgeting`, `enabled`, `free_guardian`, `persist_scores`, `reuse_parent_compaction`, `sync_elastic_budgeting`, `thread_context`<br>表 → `async_elastic_sections`, `review_scope`, `sync_elastic_sections`, `transcript`<br>文本 → `classifier_instructions`, `reasoning_effort`<br>数值 → `review_threshold`<br>`line` / `json` → `transcript_mode` |
| `features.guardianv2.async_elastic_sections` | 表 → `*` |
| `features.guardianv2.async_elastic_sections.*` | 整数 → `max_section_entry_tokens`, `max_total_section_tokens`, `min_total_section_tokens`<br>数组元素为文本 → `nested_tool_names` |
| `features.guardianv2.review_scope` | 布尔值 → `computer_use_only`, `sandboxed_exec_commands` |
| `features.guardianv2.sync_elastic_sections` | 表 → `*` |
| `features.guardianv2.sync_elastic_sections.*` | 整数 → `max_section_entry_tokens`, `max_total_section_tokens`, `min_total_section_tokens`<br>数组元素为文本 → `nested_tool_names` |
| `features.guardianv2.transcript` | 布尔值 → `include_images`<br>整数 → `max_message_entry_tokens`, `max_message_transcript_tokens`, `max_recent_non_user_entries`, `max_tool_entry_tokens`, `max_tool_transcript_tokens`<br>数组元素为`tool_calls` / `tool_outputs` / `reasoning` → `sources` |
| `features.guardianv3` | 布尔值 → `enabled`, `message_board_in_memory`, `shadow_enabled`<br>表 → `housekeeper`, `reviewer`<br>整数 → `max_instruction_tokens`, `shadow_board_limit_mib` |
| `features.guardianv3.housekeeper` | 表 → `batch_limit`<br>整数 → `batch_timeout_ms`<br>文本 → `routing_instructions` |
| `features.guardianv3.housekeeper.batch_limit` | 整数 → `limit`<br>`messages` / `tokens` → `mode` |
| `features.guardianv3.reviewer` | 文本 → `retrieval_instructions` |
| `features.multi_agent_v2` | 整数 → `default_wait_timeout_ms`, `max_concurrent_threads_per_session`, `max_wait_timeout_ms`, `min_wait_timeout_ms`<br>布尔值 → `disable_direct_message`, `disable_native_tools`, `enabled`, `expose_spawn_agent_environment_ids`, `expose_spawn_agent_model_overrides`, `expose_spawn_agent_service_tier`, `hide_spawn_agent_metadata`, `interrupt_at_item_boundary`, `message_board_in_memory`, `non_code_mode_only`, `preserve_fork_prefix`, `usage_hint_enabled`, `wait_agent_enabled`<br>表 → `message_board_remote`<br>文本 → `multi_agent_mode_hint_text`, `root_agent_usage_hint_text`, `subagent_developer_instructions`, `subagent_usage_hint_text`, `tool_namespace`, `usage_hint_text` |
| `features.multi_agent_v2.message_board_remote` | 文本 → `bearer_token`, `bearer_token_env_var`, `url` |
| `features.network_proxy` | 布尔值 → `allow_local_binding`, `allow_upstream_proxy`, `credential_broker`, `dangerously_allow_all_unix_sockets`, `dangerously_allow_non_loopback_proxy`, `enable_socks5`, `enable_socks5_udp`, `enabled`, `transparent_tcp`<br>表 → `credentials`, `domains`, `unix_sockets`<br>`limited` / `full` → `mode`<br>文本 → `proxy_url`, `socks_url` |
| `features.network_proxy.credentials` | 表 → `*` |
| `features.network_proxy.credentials.*` | 数组元素为`bearer` / `token` / `basic` / `header` → `auth`<br>数组元素为文本 → `env`, `patterns`, `url_prefixes`<br>文本 → `header`, `prefix`, `url_prefix_from_env` |
| `features.network_proxy.domains` | `allow` / `deny` → `*` |
| `features.network_proxy.unix_sockets` | `allow` / `deny` → `*` |
| `features.non_prefixed_mcp_tool_names` | 布尔值 → `enabled`<br>数组元素为文本 → `server_names` |
| `features.rollout_budget` | 布尔值 → `enabled`, `enforce_limit`, `reminder_at_context_start`<br>数值 → `limit_budget`, `prefill_token_weight`, `sampling_token_weight`<br>整数 → `limit_tokens`<br>数组元素为整数 → `reminder_at_remaining_tokens` |
| `features.runtime_agent_instances` | 布尔值 → `enabled`<br>`dual_header` / `assertion_only` → `mode` |
| `features.send_message_to_user_async` | 布尔值 → `direct_only`, `root_agent`, `subagents` |
| `features.sleep_tool` | 布尔值 → `enabled`<br>`model_driven` / `always_on` → `mode` |
| `features.token_budget` | 整数 → `auto_compact_fallback_buffer_tokens`, `reminder_threshold_tokens`<br>文本 → `auto_compact_fallback_prompt`, `guidance_message`, `reminder_message_template`<br>布尔值 → `context_window_as_tool_output`, `enabled`, `use_history_notes_extension` |
| `features.tool_registry` | 布尔值 → `error_on_tool_collisions`, `turn_metadata_includes_tool_info` |

### feedback – memories

| 路径 | 按类型或可选值归类的子键 |
| --- | --- |
| `feedback` | 布尔值 → `enabled` |
| `ghost_snapshot` | 布尔值 → `disable_warnings`<br>整数 → `ignore_large_untracked_dirs`, `ignore_large_untracked_files` |
| `goals` | 整数 → `max_goal_token_budget` |
| `history` | 整数 → `max_bytes`<br>`save-all` / `none` → `persistence` |
| `hooks` | 数组元素为表 → `Interrupt`, `PermissionRequest`, `PostCompact`, `PostModelRequest`, `PostToolUse`, `PreCompact`, `PreModelRequest`, `PreToolUse`, `SessionEnd`, `SessionStart`, `Stop`, `SubagentStart`, `SubagentStop`, `UserPromptSubmit`<br>表 → `state` |
| `hooks.EVENT[]` | 数组元素为表 → `hooks`<br>文本 → `matcher` |
| `hooks.EVENT[].hooks[]` | 整数 → `additionalContextLimit`, `timeout`<br>布尔值 → `async`<br>文本 → `command`, `commandWindows`, `statusMessage`, `server`, `tool`<br>`continue` / `block` → `onFailure`<br>`agent` / `command` / `mcp_tool` / `prompt` → `type`<br>表 → `input` |
| `hooks.state` | 表 → `*` |
| `hooks.state.*` | 布尔值 → `enabled`<br>文本 → `trusted_content_hash`, `trusted_hash` |
| `marketplaces` | 表 → `*` |
| `marketplaces.*` | 布尔值 → `auto_update`<br>文本 → `last_revision`, `last_updated`, `ref`, `source`<br>`git` / `local` → `source_type`<br>数组元素为文本 → `sparse_paths` |
| `mcp_enterprise_managed_auth` | 表 → `idp` |
| `mcp_enterprise_managed_auth.idp` | 文本 → `client_id`, `client_secret`, `issuer`<br>`client_secret_basic` / `client_secret_post` → `token_endpoint_auth_method` |
| `mcp_servers` | 表 → `*` |
| `mcp_servers.*` | 数组元素为文本 → `args`, `disabled_tools`, `enabled_tools`, `http_headers_helper_env_vars`, `scopes`<br>`oauth` / `chatgpt` / `ema_auth` → `auth`<br>文本 → `bearer_token_env_var`, `command`, `cwd`, `environment_id`, `http_headers_helper`, `name`, `oauth_resource`, `url`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>布尔值 → `enabled`, `required`, `supports_parallel_tool_calls`<br>表 → `env`, `env_http_headers`, `http_headers`, `oauth`, `tools`<br>数组元素为文本或表 → `env_vars`<br>数组元素为`code_mode` / `deferred` / `direct` → `omit_tools_from`<br>`connection` / `catalog` → `startup_readiness`<br>整数 → `startup_timeout_ms`, `tool_input_schema_max_bytes`<br>数值 → `startup_timeout_sec`, `tool_timeout_sec` |
| `mcp_servers.*.env` | 文本 → `*` |
| `mcp_servers.*.env_http_headers` | 文本 → `*` |
| `mcp_servers.*.env_vars[]` | 文本 → `name`, `source` |
| `mcp_servers.*.http_headers` | 文本 → `*` |
| `mcp_servers.*.oauth` | 文本 → `authorization_server_issuer`, `callback_url`, `client_id`, `client_secret`<br>整数 → `callback_port`<br>`client_secret_basic` / `client_secret_post` → `token_endpoint_auth_method` |
| `mcp_servers.*.tools` | 表 → `*` |
| `mcp_servers.*.tools.*` | `auto` / `prompt` / `writes` / `approve` → `approval_mode`<br>整数 → `output_token_limit` |
| `memories` | 文本 → `consolidation_model`, `consolidation_service_tier`, `extract_model`<br>布尔值 → `dedicated_tools`, `disable_on_external_context`, `dual_write`, `generate_memories`, `use_memories`<br>整数 → `max_raw_memories_for_consolidation`, `max_rollout_age_days`, `max_rollouts_per_startup`, `max_unused_days`, `min_rate_limit_remaining_percent`, `min_rollout_idle_hours`<br>`v1` / `v2` → `version` |

### model_providers – tools

| 路径 | 按类型或可选值归类的子键 |
| --- | --- |
| `model_providers` | 表 → `*` |
| `model_providers.*` | 表 → `auth`, `aws`, `capabilities`, `env_http_headers`, `gateway_oauth`, `http_headers`, `query_params`<br>文本 → `base_url`, `credential_file`, `env_key`, `env_key_instructions`, `experimental_bearer_token`, `location`, `model_catalog_url`, `name`, `project_id`, `usage_url`<br>整数 → `request_max_retries`, `stream_idle_timeout_ms`, `stream_max_retries`, `websocket_connect_timeout_ms`<br>布尔值 → `requires_openai_auth`, `supports_standalone_web_search`, `supports_websockets`<br>`responses` → `wire_api` |
| `model_providers.*.auth` | 数组元素为文本 → `args`<br>文本 → `command`, `cwd`<br>整数 → `refresh_interval_ms`, `timeout_ms` |
| `model_providers.*.aws` | 表 → `auth_refresh`, `credential_export`<br>文本 → `profile`, `region` |
| `model_providers.*.aws.auth_refresh` | 数组元素为文本 → `args`<br>文本 → `command`<br>整数 → `timeout_ms` |
| `model_providers.*.aws.credential_export` | 数组元素为文本 → `args`<br>文本 → `command`<br>整数 → `timeout_ms` |
| `model_providers.*.capabilities` | 布尔值 → `cyber_access_programs`, `external_web_access`<br>`unsupported` / `v2` → `remote_compaction` |
| `model_providers.*.env_http_headers` | 文本 → `*` |
| `model_providers.*.gateway_oauth` | 文本 → `authorization_url`, `client_id`, `device_authorization_url`, `resource`, `token_url`<br>`keyring` / `file` → `credentials_store`<br>表 → `delivery`, `credential_export`<br>整数 → `redirect_port`<br>数组元素为文本 → `scopes` |
| `model_providers.*.gateway_oauth.credential_export` | 数组元素为文本 → `args`<br>文本 → `command`<br>整数 → `timeout_ms` |
| `model_providers.*.gateway_oauth.delivery` | `cookie` / `header` → `kind`<br>文本 → `name`, `scheme` |
| `model_providers.*.http_headers` | 文本 → `*` |
| `model_providers.*.query_params` | 文本 → `*` |
| `notice` | 表 → `external_config_migration_prompts`, `model_migrations`<br>布尔值 → `fast_default_opt_out`, `hide_full_access_warning`, `hide_gov_cloud_guidance`, `hide_gpt-5.1-polyact-max_migration_prompt`, `hide_gpt5_1_migration_prompt`, `hide_rate_limit_model_nudge`, `hide_world_writable_warning` |
| `notice.external_config_migration_prompts` | 布尔值 → `home`<br>整数 → `home_last_prompted_at`<br>表 → `project_last_prompted_at`, `projects` |
| `notice.external_config_migration_prompts.project_last_prompted_at` | 整数 → `*` |
| `notice.external_config_migration_prompts.projects` | 布尔值 → `*` |
| `notice.model_migrations` | 文本 → `*` |
| `orchestrator` | 表 → `mcp`, `skills` |
| `orchestrator.mcp` | 布尔值 → `enabled` |
| `orchestrator.skills` | 布尔值 → `enabled` |
| `otel` | 文本 → `environment`, `headers_helper`<br>`none` / `statsig` / `gateway` / 表 → `exporter`, `metrics_exporter`, `trace_exporter`<br>整数 → `headers_helper_refresh_interval_ms`<br>布尔值 → `log_agent_responses`, `log_guardian_assessments`, `log_sse_deltas`, `log_user_prompt`<br>表 → `span_attributes`, `tool_result`, `tracestate` |
| `otel.exporter` | 表 → `otlp-http`, `otlp-grpc` |
| `otel.exporter.otlp-grpc` | 文本 → `endpoint`<br>表 → `headers`, `tls` |
| `otel.exporter.otlp-grpc.headers` | 文本 → `*` |
| `otel.exporter.otlp-grpc.tls` | 文本 → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.exporter.otlp-http` | 文本 → `endpoint`<br>表 → `headers`, `tls`<br>`binary` / `json` → `protocol` |
| `otel.exporter.otlp-http.headers` | 文本 → `*` |
| `otel.exporter.otlp-http.tls` | 文本 → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.metrics_exporter` | 表 → `otlp-http`, `otlp-grpc` |
| `otel.metrics_exporter.otlp-grpc` | 文本 → `endpoint`<br>表 → `headers`, `tls` |
| `otel.metrics_exporter.otlp-grpc.headers` | 文本 → `*` |
| `otel.metrics_exporter.otlp-grpc.tls` | 文本 → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.metrics_exporter.otlp-http` | 文本 → `endpoint`<br>表 → `headers`, `tls`<br>`binary` / `json` → `protocol` |
| `otel.metrics_exporter.otlp-http.headers` | 文本 → `*` |
| `otel.metrics_exporter.otlp-http.tls` | 文本 → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.span_attributes` | 文本 → `*` |
| `otel.tool_result` | 整数 → `max_bytes` |
| `otel.trace_exporter` | 表 → `otlp-http`, `otlp-grpc` |
| `otel.trace_exporter.otlp-grpc` | 文本 → `endpoint`<br>表 → `headers`, `tls` |
| `otel.trace_exporter.otlp-grpc.headers` | 文本 → `*` |
| `otel.trace_exporter.otlp-grpc.tls` | 文本 → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.trace_exporter.otlp-http` | 文本 → `endpoint`<br>表 → `headers`, `tls`<br>`binary` / `json` → `protocol` |
| `otel.trace_exporter.otlp-http.headers` | 文本 → `*` |
| `otel.trace_exporter.otlp-http.tls` | 文本 → `ca-certificate`, `client-certificate`, `client-private-key` |
| `otel.tracestate` | 表 → `*` |
| `otel.tracestate.*` | 文本 → `*` |
| `permissions` | 表 → `*` |
| `permissions.*` | 表 → `credentials`, `filesystem`, `network`, `workspace_roots`<br>文本 → `description`, `extends` |
| `permissions.*.filesystem` | 整数 → `glob_scan_max_depth`<br>`read` / `write` / `deny` / 表 → `*` |
| `permissions.*.network` | 布尔值 → `allow_local_binding`, `allow_upstream_proxy`, `dangerously_allow_all_unix_sockets`, `dangerously_allow_non_loopback_proxy`, `enable_socks5`, `enable_socks5_udp`, `enabled`, `transparent_tcp`<br>表 → `domains`, `mitm`, `unix_sockets`<br>`limited` / `full` → `mode`<br>文本 → `proxy_url`, `socks_url` |
| `permissions.*.network.domains` | `allow`, `deny` → `*` |
| `permissions.*.network.mitm` | 表 → `actions`, `hooks`<br>整数 → `version` |
| `permissions.*.network.mitm.actions` | 表 → `*` |
| `permissions.*.network.mitm.actions.*` | 表 → `aws_sigv4`, `body_secret_substitution`<br>数组元素为表 → `inject_request_headers`<br>数组元素为文本 → `strip_request_headers` |
| `permissions.*.network.mitm.actions.*.aws_sigv4` | 表 → `access_key_id`, `secret_access_key`, `session_token`<br>整数 → `max_body_bytes`, `port`<br>文本 → `placeholder_access_key_id`, `region`, `service` |
| `permissions.*.network.mitm.actions.*.aws_sigv4.access_key_id` | 文本 → `env_var`, `file` |
| `permissions.*.network.mitm.actions.*.aws_sigv4.secret_access_key` | 文本 → `env_var`, `file` |
| `permissions.*.network.mitm.actions.*.aws_sigv4.session_token` | 文本 → `env_var`, `file` |
| `permissions.*.network.mitm.actions.*.body_secret_substitution` | 整数 → `max_body_bytes`, `port`<br>数组元素为表 → `replacements` |
| `permissions.*.network.mitm.actions.*.body_secret_substitution.replacements[]` | 文本 → `placeholder`<br>表 → `secret` |
| `permissions.*.network.mitm.actions.*.body_secret_substitution.replacements[].secret` | 文本 → `env_var`, `file` |
| `permissions.*.network.mitm.actions.*.inject_request_headers[]` | 文本 → `name`, `placeholder`, `prefix`, `secret_env_var`, `secret_file` |
| `permissions.*.network.mitm.hooks` | 表 → `*` |
| `permissions.*.network.mitm.hooks.*` | 数组元素为文本 → `action`, `methods`, `path_prefixes`, `schemes`<br>任意值 → `body`<br>表 → `headers`, `query`<br>文本 → `host`<br>数组元素为整数 → `ports` |
| `permissions.*.network.mitm.hooks.*.headers` | 数组元素为文本 → `*` |
| `permissions.*.network.mitm.hooks.*.query` | 数组元素为文本 → `*` |
| `permissions.*.network.unix_sockets` | `allow`, `deny` → `*` |
| `permissions.*.workspace_roots` | 布尔值 → `*` |
| `plugins` | 表 → `_default`, `*` |
| `plugins.*` | 表 → `apps`, `mcp_servers`<br>布尔值 → `auto_provision`, `enabled`<br>文本 → `release_id`, `remote_plugin_id` |
| `plugins.*.apps` | 表 → `*` |
| `plugins.*.apps.*` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>布尔值 → `default_tools_enabled`, `destructive_enabled`, `enabled`, `open_world_enabled`<br>表 → `links`, `tools`<br>数组元素为`code_mode` / `deferred` / `direct` → `omit_tools_from` |
| `plugins.*.apps.*.links` | 表 → `*` |
| `plugins.*.apps.*.links.*` | `user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>`auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode` |
| `plugins.*.apps.*.tools` | 表 → `*` |
| `plugins.*.apps.*.tools.*` | `auto` / `prompt` / `writes` / `approve` → `approval_mode`<br>`user` / `auto_review` / `guardian_subagent` → `approvals_reviewer`<br>布尔值 → `enabled` |
| `plugins.*.mcp_servers` | 表 → `*` |
| `plugins.*.mcp_servers.*` | `auto` / `prompt` / `writes` / `approve` → `default_tools_approval_mode`<br>数组元素为文本 → `disabled_tools`, `enabled_tools`<br>布尔值 → `enabled`<br>表 → `tools` |
| `plugins.*.mcp_servers.*.tools` | 表 → `*` |
| `plugins.*.mcp_servers.*.tools.*` | `auto` / `prompt` / `writes` / `approve` → `approval_mode`<br>整数 → `output_token_limit` |
| `plugins._default` | 布尔值 → `enabled` |
| `projects` | 表 → `*` |
| `projects.*` | `trusted` / `untrusted` → `trust_level` |
| `realtime` | `webrtc` / `websocket` → `transport`<br>`conversational` / `transcription` → `type`<br>`v1` / `v2` / `v3` → `version` |
| `responses` | `streaming` / `after_complete_response` → `process_mode` |
| `responses_api_metadata` | 文本 → `*` |
| `rollout_trace` | 整数 → `max_bytes`, `max_payload_bytes` |
| `sandbox_workspace_write` | 布尔值 → `exclude_slash_tmp`, `exclude_tmpdir_env_var`, `network_access`<br>数组元素为文本 → `writable_roots` |
| `shell_environment_policy` | 数组元素为文本 → `exclude`, `include_only`<br>布尔值 → `experimental_use_profile`, `ignore_default_excludes`<br>表 → `filters`, `set`<br>`core` / `all` / `none` → `inherit` |
| `shell_environment_policy.filters` | `include` / `exclude` → `*` |
| `shell_environment_policy.set` | 文本 → `*` |
| `skills` | 表 → `bundled`<br>数组元素为表 → `config`<br>布尔值 → `include_instructions`<br>整数 → `max_context_tokens` |
| `skills.bundled` | 布尔值 → `enabled` |
| `skills.config[]` | 布尔值 → `enabled`<br>文本 → `name`, `path` |
| `tool_suggest` | 数组元素为表 → `disabled_tools`, `discoverables` |
| `tool_suggest.disabled_tools[]` | 文本 → `id`<br>`connector` / `plugin` → `type` |
| `tool_suggest.discoverables[]` | 文本 → `id`<br>`connector` / `plugin` → `type` |
| `tools` | 表 → `experimental_request_user_input`, `update_plan`, `web_search` |
| `tools.experimental_request_user_input` | 布尔值 → `enabled` |
| `tools.update_plan` | 布尔值 → `enabled` |
| `tools.web_search` | 数组元素为文本 → `allowed_domains`<br>`low` / `medium` / `high` → `context_size`<br>表 → `location` |
| `tools.web_search.location` | 文本 → `city`, `country`, `region`, `timezone` |

### tui – windows

| 路径 | 按类型或可选值归类的子键 |
| --- | --- |
| `tui` | `project` / `status` / `model` → `agents_overview_grouping`<br>`auto` / `always` / `never` → `alternate_screen`, `copy_on_select`<br>布尔值 → `animations`, `auto_recap`, `collapse_turn_details`, `copy_on_select_clear_selection`, `disable_paste_burst`, `fullscreen_transcript`, `question_esc_back`, `raw_output_mode`, `screen_reader_detection_done`, `show_server_version_notice`, `show_tooltips`, `status_line_use_colors`, `vim_mode_default`<br>表 → `default_cloud_environments`, `default_hosts`, `effects`, `keymap`, `model_availability_nux`, `presets`, `rendering`<br>整数 → `max_conversation_width`, `sidebar_width_percent`, `terminal_resize_reflow_max_rows`<br>数值 → `mouse_scroll_speed`<br>`unfocused` / `always` → `notification_condition`<br>`auto` / `osc9` / `osc777` / `bel` → `notification_method`<br>布尔值 / 数组元素为文本 → `notifications`<br>文本 → `pet`, `theme`<br>`composer` / `screen-bottom` → `pet_anchor`<br>`current` / `session` → `resume_cwd`<br>`auto` / `on` / `off` → `right_click_paste`<br>`comfortable` / `dense` → `session_picker_view`<br>数组元素为文本 → `status_line`, `terminal_title`<br>`default` / 表 → `status_line_provider` |
| `tui.default_cloud_environments` | 表 → `*` |
| `tui.default_cloud_environments.*` | 文本 → `*` |
| `tui.default_hosts` | 表 → `*` |
| `tui.default_hosts.*` | 文本 → `*` |
| `tui.effects` | 布尔值 → `effort`, `progress`, `shimmer`, `starfield`, `title`, `welcome` |
| `tui.keymap` | 表 → `agents`, `approval`, `chat`, `composer`, `editor`, `global`, `list`, `pager`, `vim_normal`, `vim_operator`, `vim_search`, `vim_text_object` |
| `tui.keymap.agents` | 文本 / 数组元素为文本 → `archive`, `delete`, `fork`, `hide`, `new_task`, `new_worktree`, `next_group`, `previous_group`, `rename`, `resume`, `search`, `stop`, `toggle_grouping`, `toggle_pin` |
| `tui.keymap.approval` | 文本 / 数组元素为文本 → `approve`, `approve_for_prefix`, `approve_for_session`, `cancel`, `decline`, `deny`, `open_fullscreen`, `open_thread` |
| `tui.keymap.chat` | 文本 / 数组元素为文本 → `decrease_reasoning_effort`, `edit_queued_message`, `increase_reasoning_effort`, `interrupt_turn`, `next_permission_mode`, `open_presets`, `previous_permission_mode`, `prompt_stack_back`, `scroll_down`, `scroll_up`, `skip_question`, `toggle_voice`, `toggle_voice_mute` |
| `tui.keymap.composer` | 文本 / 数组元素为文本 → `history_search_next`, `history_search_previous`, `queue`, `redo`, `submit`, `toggle_shortcuts`, `undo` |
| `tui.keymap.editor` | 文本 / 数组元素为文本 → `delete_backward`, `delete_backward_word`, `delete_forward`, `delete_forward_word`, `insert_newline`, `kill_line_end`, `kill_line_start`, `kill_whole_line`, `move_down`, `move_left`, `move_line_end`, `move_line_start`, `move_right`, `move_up`, `move_word_left`, `move_word_right`, `yank` |
| `tui.keymap.global` | 文本 / 数组元素为文本 → `change_host`, `choose_cloud_environment`, `clear_terminal`, `close_sidebar_tab`, `copy`, `equalize_pane_widths`, `find_transcript`, `focus_activity`, `focus_main_composer`, `focus_pane_left`, `focus_pane_right`, `focus_sidebar_content`, `focus_sidebar_tabs`, `hide_pane`, `leader`, `maximize_pane_width`, `minimize_pane_width`, `move_divider_left`, `move_divider_right`, `open_agents`, `open_external_editor`, `open_transcript`, `queue`, `resize_panes`, `select_transcript`, `sidebar_down`, `sidebar_up`, `submit`, `toggle_fast_mode`, `toggle_pane_zoom`, `toggle_raw_output`, `toggle_shortcuts`, `toggle_side_conversation`, `toggle_vim_mode` |
| `tui.keymap.list` | 文本 / 数组元素为文本 → `accept`, `cancel`, `jump_bottom`, `jump_top`, `move_down`, `move_left`, `move_right`, `move_up`, `page_down`, `page_up` |
| `tui.keymap.pager` | 文本 / 数组元素为文本 → `close`, `close_transcript`, `find`, `half_page_down`, `half_page_up`, `jump_bottom`, `jump_top`, `mark_markdown`, `page_down`, `page_up`, `scroll_down`, `scroll_up` |
| `tui.keymap.vim_normal` | 文本 / 数组元素为文本 → `append_after_cursor`, `append_line_end`, `cancel_operator`, `change_to_line_end`, `delete_char`, `delete_char_backward`, `delete_to_line_end`, `enter_insert`, `enter_replace_mode`, `find_backward`, `find_forward`, `insert_line_start`, `jump_bottom`, `jump_top`, `move_down`, `move_left`, `move_line_end`, `move_line_start`, `move_right`, `move_up`, `move_word_backward`, `move_word_end`, `move_word_forward`, `open_line_above`, `open_line_below`, `paste_after`, `paste_before`, `redo`, `repeat_last_change`, `replace_char`, `start_change_operator`, `start_delete_operator`, `start_yank_operator`, `substitute_char`, `substitute_line`, `till_backward`, `till_forward`, `undo`, `yank_line` |
| `tui.keymap.vim_operator` | 文本 / 数组元素为文本 → `cancel`, `delete_line`, `motion_down`, `motion_find_backward`, `motion_find_forward`, `motion_jump_bottom`, `motion_jump_top`, `motion_left`, `motion_line_end`, `motion_line_start`, `motion_right`, `motion_till_backward`, `motion_till_forward`, `motion_up`, `motion_word_backward`, `motion_word_end`, `motion_word_forward`, `select_around_text_object`, `select_inner_text_object`, `yank_line` |
| `tui.keymap.vim_search` | 文本 / 数组元素为文本 → `backward`, `forward`, `next`, `previous` |
| `tui.keymap.vim_text_object` | 文本 / 数组元素为文本 → `backtick`, `big_word`, `braces`, `brackets`, `cancel`, `double_quote`, `parentheses`, `single_quote`, `word` |
| `tui.model_availability_nux` | 整数 → `*` |
| `tui.presets` | 表 → `*` |
| `tui.presets.*` | 文本 → `input`, `label` |
| `tui.rendering` | 布尔值 → `lists`, `math`, `mermaid`, `tables` |
| `tui.status_line_provider` | 文本 → `server`, `tool` |
| `windows` | 布尔值 → `allow_mxc`<br>`elevated` / `unelevated` / `mxc` → `sandbox` |

## 功能状态

以下合并了 `[features]` 的全部 257 个直接子键和 0.177.4 版 `pa features list` 列出的[功能注册项](../../polyact-rs/features/src/lib.rs)。在本机运行命令可查看实际生效的值。已移除的条目不再受支持。仅在注册表中出现的名称未必可写入 TOML。

大多数开关接受布尔值。下列开关还有嵌套配置，修改前请查看对应格式。

`apps_mcp_path_override`, `async_compaction`, `code_mode`, `code_mode_host`, `context_management`, `current_time_reminder`, `guardianv2`, `guardianv3`, `multi_agent_v2`, `network_proxy`, `non_prefixed_mcp_tool_names`, `rollout_budget`, `runtime_agent_instances`, `send_message_to_user_async`, `sleep_tool`, `token_budget`, `tool_registry`

### 稳定

- `api_key_cyber_access_programs`, `api_key_model_discovery`, `apps`, `auth_elicitation`, `bedrock_setup_wizard`, `browser_annotation_api`, `browser_use`, `browser_use_external`, `browser_use_full_cdp_access`, `cli_daybreak`, `code_mode_host`, `code_mode_host_output_truncation`
- `code_mode_interrupt`, `command_sessions_world_state`, `compaction_image_budget`, `computer_use`, `concurrent_reasoning_summaries`, `content_item_kinds`, `daemon_auto_start`, `daemon_updates`, `defer_async_user_messaging`, `defer_goal_tools`, `deferred_tool_world_state`, `enable_request_compression`
- `fast_mode`, `gateway_setup_wizard`, `gcp_setup_wizard`, `goals`, `guardian_approval`, `guardian_include_additional_context`, `guardian_reuse_parent_compaction`, `hide_model_catalog_in_context`, `hooks`, `image_generation`, `in_app_browser`, `in_app_chat`
- `in_app_dictation`, `in_app_local_automation`, `in_app_updates`, `in_app_voice`, `incremental_tools`, `incremental_tools_legacy`, `incremental_tools_legacy_gcp`, `mcp_connection_sharing`, `mcp_lazy_stdio_startup`, `mcp_oauth_refresh_coordination`, `mcp_shared_repl_cwd`, `memories`
- `mentions_v2`, `model_catalog_in_context`, `model_catalog_lookup`, `multi_agent_v2`, `omit_skill_descriptions`, `pets`, `pets_creation`, `plugin_sharing`, `plugins`, `prediction_preserve_parent_tools`, `reasoning_effort_override`, `recommended_plugins`
- `remote_plugin`, `retain_client_tool_outputs`, `secret_auth_storage`, `shell_snapshot`, `shell_tool`, `skill_mcp_dependency_install`, `sleep_tool`, `suppress_model_change_announcements`, `system_proxy_fallback`, `tool_call_mcp_elicitation`, `tool_suggest`, `tui_workspace`
- `ultrafast_mode`, `unbounded_connection_retries`, `unified_exec`, `unified_exec_tty`, `unified_image_budget`, `untrusted_as_tool_output`, `view_image`, `web_search_indexed_default`, `workspace_dependencies`, `write_stdin_approval`

### 实验

- `analytics_plan_history`, `login_shell_package_path`, `network_proxy`, `prevent_idle_sleep`, `respect_system_proxy`, `tui_extensions_statusline`, `tui_multi_backend`

### 开发中

- `agent_message_board`, `agent_message_board_mcp`, `app_server_websocket_compression`, `apply_patch_streaming_events`, `apps_early_resource_discovery`, `artifact`, `async_compaction`, `async_compaction_root_only`, `background_paginated_rollout_migration`, `catalog_apps_instructions`, `chronicle`, `cli_resume_account_check`
- `code_mode`, `code_mode_all_tools_schema`, `code_mode_mcp_result_dedup`, `code_mode_only`, `code_mode_only_strict_3p_tools`, `code_mode_prewarm`, `code_mode_schema_composition`, `code_mode_tool_search`, `compact_filesystem_context`, `compress_skill_paths`, `config_tools`, `connector_tool_result_passthrough`
- `context_management`, `credential_masking`, `critical_path_timing`, `current_time_reminder`, `cwd_relative_turn_diffs`, `daybreak_program_propagation`, `default_mode_request_user_input`, `defer_current_time_tool`, `defer_environment_context`, `defer_image_generation`, `defer_mailbox_preemption`, `deferred_executor`
- `enable_mcp_apps`, `exec_permission_approvals`, `executed_tool_call_metadata`, `executor_capability_discovery`, `executor_capability_discovery_v2`, `external_agent_memory_import`, `file_backed_tool_audio`, `guardian_audio_transcription`, `guardian_conversation_history_tools`, `guardian_denial_reconsideration`, `guardian_enhanced_node_repl_transcripts`, `guardian_native_multi_agent_history`
- `guardian_nested_approval_context`, `guardian_node_repl_transcript_images`, `guardian_recorded_items`, `guardian_root_handoff_context`, `guardian_trust_orchestrator_connectors`, `guardianv2`, `guardianv2_decisions_comparison`, `guardianv3`, `guardianv3.shadow_enabled`, `image_generation_animation`, `image_resize_notice`, `incremental_exec_tools`
- `instant_interrupt`, `interrupt_on_cancel`, `local_thread_store_compression`, `mcp_2026_07_28`, `mcp_refresh_reason_telemetry`, `mcp_tool_list_changed`, `multi_agent_v2_dynamic_tools`, `multi_env_copy_file`, `multi_environment_mcp`, `non_prefixed_mcp_tool_names`, `nonfatal_clock_read_errors`, `omit_app_server_notification_media`
- `omit_tool_namespace_descriptions`, `output_token_replay`, `per_environment_context`, `polyact_apps_mcp_2026_07_28`, `powershell_shell_version`, `prefer_mxc`, `psp`, `realtime_frames_local`, `request_permissions_tool`, `restored_history_prewarm`, `retain_client_developer_messages`, `rollout_budget`
- `runtime_agent_instances`, `runtime_metrics`, `safe_image_decoder`, `send_message_to_user_async`, `shell_snapshot_v2`, `simplified_selection_hints`, `skill_catalog_deltas`, `skip_host_skill_discovery`, `standalone_web_search`, `statsig_gates`, `step_model_switching`, `subagent_default_context_limits`
- `subagent_thread_environments`, `terminal_visualization_instructions`, `token_budget`, `tui_dots`, `use_agent_identity`, `use_xaa`, `utc_environment_date`, `wake_on_agent_messages`, `windows_sandbox_service`

### 已弃用

- `multi_agent`, `use_legacy_landlock`, `web_search_cached`, `web_search_request`

### 已移除

- `apply_patch_freeform`, `apply_patch_preserve_line_endings`, `apps_mcp_path_override`, `code_mode_buffered_exec`, `code_mode_host_grpc`, `code_mode_tool_description_first`, `collaboration_modes`, `elevated_windows_sandbox`, `enable_fanout`, `experimental_windows_sandbox`, `external_migration`, `guardian_ext`
- `guardian_native_action_framing`, `guardianv2.thread_context`, `image_detail_original`, `item_ids`, `js_repl`, `js_repl_tools_only`, `local_thread_store_shared_compression`, `multi_agent_mode`, `personality`, `plugin_discovery_prefetch`, `plugin_hooks`, `polyact_git_commit`
- `realtime_conversation`, `remote_compaction_v2`, `remote_control`, `remote_models`, `request_rule`, `resize_all_images`, `responses_websockets`, `responses_websockets_v2`, `search_tool`, `send_async_message`, `shell_zsh_fork`, `skill_env_var_dependency_prompt`
- `skill_search`, `sqlite`, `stable_environment_tools`, `steer`, `terminal_resize_reflow`, `tool_search`, `tool_search_always_defer_mcp_tools`, `transcript_v2`, `tui_app_server`, `unavailable_dummy_tools`, `undo`, `unified_exec_zsh_fork`
- `use_linux_sandbox_bwrap`, `workspace_owner_usage_nudge`, `worktrees`

### 仅在 schema 中单独列出

- `collab`, `connectors`, `enable_experimental_windows_sandbox`, `experimental_use_unified_exec_tool`, `imagegenext`, `memory_tool`, `polyact_hooks`, `request_permissions`, `telepathy`, `tool_registry`, `web_search`
