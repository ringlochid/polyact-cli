[文档首页](README.md) · [English](../en/config-reference.md)

# 配置参考

[配置键索引](config-keys.md)列出全部 110 个顶层键、嵌套设置与功能状态。用法见[配置示例](configuration.md)与[扩展指南](extensions.md)，校验规则见 [schema](../../polyact-rs/core/config.schema.json)。用 `pa --strict-config` 启动交互会话时会检查未知字段。部分子命令（如 `features`）不接受这个参数。

## 文件与优先级

PolyAct 主目录默认为 `~/.polyact`。若其中同时存在早期实验留下的 `settings.json` 和 `models-store.json`，CLI 改用 `~/.polyact-cli`，保留旧文件。可将 `POLYACT_HOME` 设为已存在的目录来指定其他位置。这里可能包含凭据、历史、命令输出和进程日志，请限制访问。

常见配置来源按优先级从高到低排列。

1. `--model`、`--sandbox` 等会话参数。通用覆盖参数 `-c key=value` 已弃用。
2. 受信任项目中从根目录到工作目录的 `.polyact/config.toml`，离工作目录越近优先级越高。
3. PolyAct 主目录下的 `NAME.config.toml`，通过 `pa --profile NAME` 选择。
4. PolyAct 主目录下的 `config.toml`。
5. 云端托管默认值、系统配置、内置默认值。

旧式托管配置可覆盖会话参数，组织策略也可能限制最终取值。详见[配置加载说明](../../polyact-rs/config/src/loader/README.md)。

## 常用配置项

| 键或表 | 作用 |
| --- | --- |
| `scheduler` | 新建本地 CLI 会话默认 `true`。设为 `false` 使用单会话模式。 |
| `polyact_parallelism` | 并发上限，正整数，默认 `8`。 |
| `scheduler_follow_up` | 追查程度为 `light`、`balanced` 或 `thorough`（默认）。 |
| `scheduler_response_detail` | 回答详略为 `concise`（默认）、`balanced` 或 `detailed`。 |
| `model`、`model_provider`、`[model_providers.ID]` | 模型 ID、服务商 ID 和对应的服务商定义。 |
| `model_reasoning_effort`、`model_context_window` | 模型支持的推理强度和窗口大小，窗口以 token 计。 |
| `sandbox_mode` | `read-only`、`workspace-write` 或 `danger-full-access`。最后一项会关闭沙箱隔离。 |
| `approval_policy` | `on-request` 允许请求审批，`never` 关闭审批提示。 |
| `default_permissions`、`[permissions]` | 选择内置或具名权限方案，定义自有方案。 |
| `web_search` | `disabled`、`cached`、`indexed` 或 `live`。 |
| `project_root_markers`、`project_doc_max_bytes` | 默认项目根标记为 `.git`，项目指令默认上限为 `32768` 字节。 |
| `[features]` | 功能开关，用 `pa features list` 查看名称和状态。 |
| `features.memories` | 跨会话记忆默认 `false`。在 `[memories]` 下用 `use_memories` 和 `generate_memories` 控制读取和生成。 |
| `[mcp_servers.NAME]` | HTTP 服务填 `url`，本地进程填 `command` 和 `args`。 |
| `[skills]`、`[plugins]`、`[hooks]` | 技能配置、插件配置和生命周期钩子。 |
| `[history]`、`log_dir`、`sqlite_home` | 输入历史设置、日志目录和状态数据库目录。单独关闭输入历史仍会保留会话记录。 |

## 环境变量

以下变量在启动 PolyAct 的终端中设置，范围为本地 CLI、终端、认证和诊断。不列构建和测试开关、服务内部覆盖参数或第三方工具的全部变量。远程连接可用 `--remote-auth-token-env` 指定自选的令牌变量名。

| 变量 | 作用 |
| --- | --- |
| `POLYACT_HOME` | 覆盖上述主目录。 |
| `POLYACT_SQLITE_HOME` | 未设置 `sqlite_home` 时指定状态数据库目录，默认使用 PolyAct 主目录。 |
| `POLYACT_API_KEY` | 本地 `pa exec` 的 API 密钥。交互登录时，`pa login --with-api-key` 从标准输入读取密钥。 |
| `POLYACT_PI_BRIDGE`, `POLYACT_PI_NODE` | 带 Pi 的 npm 启动器自动设置桥接脚本和 Node 可执行文件的绝对路径。用原生程序[自行配置桥接](../../polyact-cli/scripts/README.md#pi-models)时，Node 默认从 PATH 查找。 |
| `GEMINI_API_KEY`, `ANTHROPIC_API_KEY`, `OPENROUTER_API_KEY` | 分别用于 Pi 的 Google、Anthropic、OpenRouter 接口。其他变量见 `pa pi list` 和[云服务配置](configuration.md#使用-pi-模型)。 |
| `POLYACT_PI_OPENAI_API_KEY` | 仅用于 Pi 的 OpenAI API 接口，与原生登录分开。 |
| `POLYACT_PI_CHAT_BASE_URL`, `POLYACT_PI_CHAT_API_KEY` | `pi/chat/<model>` 使用的 Chat Completions API 根地址和密钥。 |
| `POLYACT_PI_GOOGLE_BASE_URL`, `POLYACT_PI_ANTHROPIC_BASE_URL` | 覆盖对应服务地址。只使用可信的 HTTPS 地址，回环测试可用 HTTP。 |
| `POLYACT_CA_CERTIFICATE` | 共享 HTTP 客户端使用的 PEM 证书包路径，优先于 `SSL_CERT_FILE`。 |
| `env_key` 或 `bearer_token_env_var` 指定的变量 | 提供自定义服务商密钥或 MCP 令牌，TOML 中仅填写变量名。 |
| `POLYACT_ACCESS_TOKEN` | 登录策略允许时使用的访问令牌。`pa login --with-access-token` 从标准输入读取。 |
| `OPENAI_API_KEY` | 可预填首次登录的密钥输入框。本地 `exec` 自动化请用 `POLYACT_API_KEY`。 |
| `OPENAI_ORGANIZATION`, `OPENAI_PROJECT` | 内置 OpenAI 服务商的组织和项目请求头。 |
| `POLYACT_OSS_BASE_URL`, `POLYACT_OSS_PORT` | 实验性 `--oss` 地址。完整 URL 优先于用端口拼出的 `http://localhost:PORT/v1`。 |
| `HTTP_PROXY`, `HTTPS_PROXY`, `ALL_PROXY`, `NO_PROXY` | 代理地址和例外列表，`pa doctor` 也检查小写名称。受客户端和沙箱策略约束。 |
| `VISUAL`, `EDITOR` | 外部编辑器，依次查找。使用会等待编辑结束的命令。 |
| `POLYACT_POWERSHELL_PATH` | 指定探测 PowerShell 时所用的可执行文件。 |
| `TERM`, `COLORTERM`, `NO_COLOR` | 终端能力和颜色提示。`NO_COLOR` 让支持该变量的命令关闭彩色输出。 |
| `POLYACT_TUI_DISABLE_KEYBOARD_ENHANCEMENT` | 增强键盘协议导致输入异常时试设为 `1`。 |
| `RUST_LOG` | 日志过滤级别，例如用 `warn` 排查 `exec` 问题。 |
| `POLYACT_TUI_RECORD_SESSION`, `POLYACT_TUI_SESSION_LOG_PATH` | 前者设为 `1` 时用 JSONL 记录终端事件，后者覆盖日志目录下的默认输出路径。 |
| `POLYACT_ROLLOUT_TRACE_ROOT` | 本地执行跟踪目录。诊断文件可能包含敏感输入与输出。 |

托管工作负载身份使用 `OPENAI_FEDERATION_RULE_ID`、`OPENAI_IDENTITY_TOKEN_FILE` 等[身份变量](../../polyact-rs/protocol/src/shell_environment.rs)。子进程还可能收到 `POLYACT_SESSION_ID`、`POLYACT_THREAD_ID` 或 `POLYACT_TOOL_CALL_ID` 以标识来源，这些 ID 由 PolyAct 提供。
