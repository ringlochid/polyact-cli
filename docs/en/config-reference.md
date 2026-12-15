[Documentation](README.md) · [简体中文](../zh-CN/config-reference.md)

# Configuration reference

Start with the [key index](config-keys.md) for all 110 top-level keys, nested settings and feature stages. See [configuration examples](configuration.md), [extensions](extensions.md) and the [schema](../../polyact-rs/core/config.schema.json) for validation rules. Run `pa --strict-config` to launch an interactive session with unknown-field checks. Some subcommands, including `features`, reject this flag.

## Files and priority

PolyAct home defaults to `~/.polyact`. If both `settings.json` and `models-store.json` from the earlier experiment exist there, the CLI uses `~/.polyact-cli` and leaves the old files alone. To select another home, set `POLYACT_HOME` to an existing directory. Keep it private. It may contain credentials, history, command output and process journals.

Common settings in descending priority are listed below.

1. Session flags such as `--model` and `--sandbox`. The generic `-c key=value` override is deprecated.
2. Trusted project files `.polyact/config.toml` from the project root to the working directory. The closest file wins.
3. `NAME.config.toml` in PolyAct home, selected with `pa --profile NAME`.
4. `config.toml` in PolyAct home.
5. Cloud-managed defaults, system configuration and built-in defaults.

Legacy managed configuration can override session flags. Organization requirements can constrain the result. See the [loader](../../polyact-rs/config/src/loader/README.md) for details.

## Common keys

| Key or table | Effect |
| --- | --- |
| `scheduler` | `true` for new local CLI sessions. `false` selects single mode. |
| `polyact_parallelism` | Positive integer, default `8`. |
| `scheduler_follow_up` | `light`, `balanced` or `thorough` (default). |
| `scheduler_response_detail` | `concise` (default), `balanced` or `detailed`. |
| `model`, `model_provider`, `[model_providers.ID]` | Model ID, provider ID and matching provider definition. |
| `model_reasoning_effort`, `model_context_window` | Model-specific effort and window in tokens. |
| `sandbox_mode` | `read-only`, `workspace-write` or `danger-full-access`. The last disables sandbox isolation. |
| `approval_policy` | Use `on-request` to allow prompts or `never` to suppress them. |
| `default_permissions`, `[permissions]` | Select a built-in or named permission profile and define custom profiles. |
| `web_search` | `disabled`, `cached`, `indexed` or `live`. |
| `project_root_markers`, `project_doc_max_bytes` | Default marker `.git` and project instruction budget `32768` bytes. |
| `[features]` | Feature switches. Use `pa features list` to inspect available names and states. |
| `features.memories` | Cross-session memory, default `false`. Under `[memories]` use `use_memories` and `generate_memories` to control reading and generation. |
| `[mcp_servers.NAME]` | HTTP `url` or local `command` and `args`. |
| `[skills]`, `[plugins]`, `[hooks]` | Skill settings, plugin settings and lifecycle handlers. |
| `[history]`, `log_dir`, `sqlite_home` | Input history settings, log directory and state database directory. Disabling input history alone leaves session records in place. |

## Environment variables

Set these in the shell that launches PolyAct. The scope here is local CLI, terminal, authentication and diagnostics. It excludes build and test switches, internal service overrides and the full environment of third-party tools. For remote credentials, `--remote-auth-token-env` names a variable of your choice.

| Variable | Purpose |
| --- | --- |
| `POLYACT_HOME` | Override the home directory above. |
| `POLYACT_SQLITE_HOME` | State database directory when `sqlite_home` is unset. Defaults to PolyAct home. |
| `POLYACT_API_KEY` | API key for local `pa exec`. For interactive login, `pa login --with-api-key` reads a key from standard input. |
| `POLYACT_PI_BRIDGE`, `POLYACT_PI_NODE` | Absolute paths to the bridge script and Node executable, set automatically by the Pi-enabled npm launcher. A [manual native setup](../../polyact-cli/scripts/README.md#pi-models) defaults to Node on PATH. |
| `GEMINI_API_KEY`, `ANTHROPIC_API_KEY`, `OPENROUTER_API_KEY` | Pi credentials for Google, Anthropic and OpenRouter respectively. See `pa pi list` and [cloud provider settings](configuration.md#use-a-pi-model) for more. |
| `POLYACT_PI_OPENAI_API_KEY` | Key for Pi's OpenAI API route only, separate from native login. |
| `POLYACT_PI_CHAT_BASE_URL`, `POLYACT_PI_CHAT_API_KEY` | Chat Completions API base URL and key for `pi/chat/<model>`. |
| `POLYACT_PI_GOOGLE_BASE_URL`, `POLYACT_PI_ANTHROPIC_BASE_URL` | Override the respective provider endpoint. Use trusted HTTPS endpoints, with HTTP allowed for loopback tests. |
| `POLYACT_CA_CERTIFICATE` | Path to a PEM certificate bundle for the shared HTTP client. Takes priority over `SSL_CERT_FILE`. |
| Names selected by `env_key` or `bearer_token_env_var` | Supply a custom provider key or MCP bearer token. Put only the variable name in TOML. |
| `POLYACT_ACCESS_TOKEN` | Access token when permitted by login policy. `pa login --with-access-token` takes its input from stdin. |
| `OPENAI_API_KEY` | Can prefill the onboarding key field. For local `exec` automation use `POLYACT_API_KEY`. |
| `OPENAI_ORGANIZATION`, `OPENAI_PROJECT` | Organization and project headers for the built-in OpenAI provider. |
| `POLYACT_OSS_BASE_URL`, `POLYACT_OSS_PORT` | Experimental `--oss` endpoint. The full URL overrides the port-based `http://localhost:PORT/v1`. |
| `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` | Proxy settings and bypass list, also checked in lowercase by `pa doctor`. Client and sandbox policies apply. |
| `VISUAL`, `EDITOR` | External editor in preference order. Use a command that waits until editing finishes. |
| `POLYACT_POWERSHELL_PATH` | PowerShell executable for shell detection. |
| `TERM`, `COLORTERM`, `NO_COLOR` | Terminal capabilities and color hints. `NO_COLOR` suppresses color in supported commands. |
| `POLYACT_TUI_DISABLE_KEYBOARD_ENHANCEMENT` | Try `1` if enhanced keyboard reporting breaks input. |
| `RUST_LOG` | Log filter, e.g. `warn` for `exec` diagnostics. |
| `POLYACT_TUI_RECORD_SESSION`, `POLYACT_TUI_SESSION_LOG_PATH` | Set the first to `1` to record TUI events as JSONL. The second overrides the output path under the log directory. |
| `POLYACT_ROLLOUT_TRACE_ROOT` | Root directory for local rollout tracing. Diagnostic files can include sensitive inputs and outputs. |

For managed workload identity, see the [identity variables](../../polyact-rs/protocol/src/shell_environment.rs) including `OPENAI_FEDERATION_RULE_ID` and `OPENAI_IDENTITY_TOKEN_FILE`. Child processes may also receive `POLYACT_SESSION_ID`, `POLYACT_THREAD_ID` or `POLYACT_TOOL_CALL_ID` for attribution. Let PolyAct supply these IDs.
