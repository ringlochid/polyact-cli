[文档首页](README.md) · [English](../en/cli.md)

# 命令行参考

以下命令在系统终端中执行。`pa` 和 `polyact` 启动同一程序。会话内请用[斜杠命令与快捷键](interactive.md)。`<必填>` 和 `[可选]` 参数都要去掉括号再填写。提示词和路径含空格时请加引号。

[会话](#会话) · [选项](#选项) · [脚本和代码审阅](#脚本和代码审阅) · [登录和功能开关](#登录和功能开关) · [MCP](#mcp) · [插件](#插件) · [诊断](#诊断) · [沙箱](#沙箱) · [服务](#服务) · [内部命令](#内部命令)

```sh
pa --version
pa --help
pa help resume
pa exec --help
pa mcp add --help
```

## 会话

| 命令 | 作用 |
| --- | --- |
| `pa [PROMPT]` | 启动交互会话，可直接附上第一条消息。见[日常使用](usage.md)。 |
| `pa agents` | 在控制中心浏览和切换会话。支持 `--cloud`、`--env`、`--remote`、`--remote-auth-token-env`、`--no-daemon` 和 `--no-alt-screen`。这里的 `-C`、`--cd <DIR>` 指定新远程任务的目录。 |
| `pa resume [ID] [PROMPT]` | 按 UUID 或完整名称恢复，省略时打开选择器。`--include-non-interactive` 让列表和 `--last` 包含非交互任务。 |
| `pa fork [UUID] [PROMPT]` | 从已保存的单会话（S）分叉，省略 UUID 时打开选择器。调度模式（P）请在交互界面中使用 `/fork`。 |
| `pa queue --thread <ID> --message <TEXT>` | 按会话 UUID 或完整名称将消息入队。加 `--resume` 尝试在后台服务或指定服务器上恢复。命令成功但出现警告时，可能已入队却未恢复。支持 `--remote`、`--remote-auth-token-env`、`-p`、`--strict-config` 和 `-C`。 |
| `pa archive <ID>` | 按 UUID 或会话名归档，保留历史。 |
| `pa unarchive <ID>` | 按 UUID 或会话名取消归档。 |
| `pa delete <ID>` | 按 UUID 或会话名永久删除，P 模式下还会删除过程日志与已保存的工具输出。`--force` 跳过确认，必须指定 UUID。 |

`resume` 和 `fork` 的 `--last` 选择最近匹配的会话，并将下一个参数视作提示词。`--all` 取消目录限制。例如 `pa resume --all --include-non-interactive` 跨目录列出交互和非交互会话。

## 选项

会话选项放在对应命令之后。帮助中可见的选项仍受运行模式限制，尤其是全局模式开关，部分子命令虽然显示它们，执行时仍会拒绝。

| 选项 | 作用 |
| --- | --- |
| `pa help [COMMAND]…` · `-h, --help` | 显示命令帮助。`-h` 显示简版。各级命令组也支持 `help`，如 `pa plugin marketplace help add`。 |
| `-V, --version` | 输出版本。 |
| `--scheduler` · `--no-scheduler` | 互斥。为本地新建的 `pa` 和 `pa exec` 会话选择 P（默认）或 S。两者的本地恢复入口也接受这些选项，但**沿用已保存的模式**。其他命令、远程和云端会话均应省略。 |
| `-c, --config <key=value>` | 已弃用，可重复。键可用点号分层，值优先按 TOML 解析，失败时视为字符串。建议使用[配置文件](configuration.md)或专用参数。 |
| `--enable <FEATURE>` · `--disable <FEATURE>` | 临时覆盖已知功能开关，可重复。 |
| `--strict-config` | 遇到未知配置字段时报错。适用于会话、队列、归档、取消归档、删除、exec、review、exec-server 和不带子命令的 app-server。用于 `agents` 和 `doctor` 时放在命令之前。 |

### 会话与执行选项

以下选项适用于 `pa`、`resume`、`fork` 和 `exec`，具体限制见表。归档、取消归档和删除也能解析共享执行选项。执行这些管理操作时，通过会话 ID、配置文件、目录或服务器定位会话。

| 选项 | 作用 |
| --- | --- |
| `-i, --image <FILE>` | 附加图片，可重复或用逗号分隔路径。 |
| `-m, --model <MODEL>` | 指定模型。远程 `exec` 显式覆盖的模型和推理强度会保留在远程线程中。 |
| `--oss` · `--local-provider <NAME>` | 选择本地服务商 `ollama` 或 `lmstudio`。只给 `--oss` 时使用配置默认值或选择服务商。 |
| `-p, --profile <NAME>` | 在用户配置上叠加 `$POLYACT_HOME/<name>.config.toml`，见[文件优先级](config-reference.md)。 |
| `-C, --cd <DIR>` | 指定工作根目录。 |
| `--worktree` | 创建托管的 Git 工作树。仅适用于本地新会话、`pa fork <UUID>`、`pa exec` 和 `pa exec fork`。恢复和审阅时不可用。`exec` 中不能与 `--ignore-user-config` 或 `--ephemeral` 同用。 |
| `--add-dir <DIR>` | 请求额外的可写目录，可重复。 |
| `-s, --sandbox <MODE>` | 限制 Agent 的 shell 命令，可选 `read-only` 或 `workspace-write`。`danger-full-access` 关闭沙箱隔离。 |
| `--approve-for-me` | 在工作区可写沙箱下启用自动审批。与 `--sandbox` 和完全绕过选项互斥。交互模式下只影响初始会话，放在 `agents` 前时作用于整个控制中心会话。隐藏别名 `--not-so-yolo`。 |
| `--dangerously-bypass-approvals-and-sandbox` | **跳过确认并关闭沙箱。** 仅适合另有外部隔离的环境。隐藏别名 `--yolo`。 |
| `--dangerously-bypass-hook-trust` | 本次允许已启用的钩子跳过已保存的信任检查。仅适合已核验钩子来源的自动化环境。 |
| `--remote <ADDR>` · `--remote-auth-token-env <VAR>` | 连接已有应用服务器。交互地址支持 `ws://host:port`、`wss://host:port`、`unix://`、`unix://PATH`。传入存放 WebSocket 令牌的环境变量名。队列、归档、取消归档和删除也支持。 |
| `--cloud` · `--env <ID>` | 通过已配置的云端后端打开会话，可指定已保存的环境。需要兼容的后端，无法使用本地调度。 |

### 交互专用选项

| 选项 | 作用 |
| --- | --- |
| `-a, --ask-for-approval <POLICY>` | `on-request` 允许模型申请审批，`never` 不询问，直接返回失败信息。沙箱限制仍然有效。 |
| `--search` | 启用实时网络搜索。 |
| `--no-alt-screen` | 使用内联模式保留终端滚动历史。 |
| `--no-daemon` | 不使用共享后台服务。 |

## 脚本和代码审阅

```sh
pa exec --sandbox read-only "Find the test entry points"
pa exec --json -o answer.md "Explain the failing test"
pa review --uncommitted
```

| 命令 | 作用 |
| --- | --- |
| `pa exec [PROMPT]` | 简写 `pa e`。传入 `-` 或省略提示词时读取标准输入。已有提示词时把管道内容附在 `<stdin>` 块内。先检查是否包含敏感信息。 |
| `pa exec resume [ID] [PROMPT]` | 按 UUID 或名称恢复，也可用 `--last`，可加 `--all` 跨目录查找。`--last` 未匹配到会话时可能新开会话。 |
| `pa exec fork <ID> [PROMPT]` | 按 UUID 或名称从 S 会话分叉。分叉和恢复都可用 `-` 从标准输入读取后续要求。 |
| `pa review [PROMPT]` | 运行非交互式审阅。另支持 `--strict-config` 和 `--trust`。 |
| `pa exec review [PROMPT]` | 审阅时可用 `--json` 和 `-o` 等脚本选项。 |

两个审阅命令的目标均为四选一。`--uncommitted` 审阅已暂存、未暂存和未跟踪的改动，`--base <BRANCH>` 与指定分支比较，`--commit <SHA>` 审阅某次提交，或直接给自定义要求（`-` 从标准输入读取）。仅 `--commit` 可加 `--title <TITLE>` 指定摘要标题。

`-s`、`-C`、`-p` 和 `--color` 等选项要放在嵌套命令之前，如 `pa exec -s read-only review --base main`。事件处理和格式校验见[自动化指南](automation.md)。

| 选项 | 作用 |
| --- | --- |
| `--json` | 按 JSON Lines 格式将事件写入标准输出。隐藏别名 `--experimental-json`。 |
| `-o, --output-last-message <FILE>` | 把最终答复写入文件。 |
| `--output-schema <FILE>` | 用 JSON Schema 约束答复。示例 `pa --no-scheduler exec --output-schema <FILE> "总结测试情况"`。P 模式和审阅均不支持。 |
| `--color <WHEN>` | 彩色输出可选 `always`、`never` 或 `auto`（默认）。 |
| `--thread-source <SOURCE>` | 标注新建或分叉线程的来源，如 `user` 或 `subagent`。 |
| `--cyber-access-program <PROGRAM>` | 仅适用于 OpenAI 的实验性访问选项。可选 `standard`、`daybreak_blue`、`daybreak_red`。默认沿用服务器设置，审阅不可用，分叉时需要提示词。 |
| `--skip-git-repo-check` | 允许在 Git 仓库之外运行。 |
| `--trust` | 持久信任项目，包括沙箱外的 MCP 命令。即使用 `--ephemeral` 也会保存，无法覆盖明确的不信任设置。 |
| `--ephemeral` | 不保留可恢复的会话记录，P 仍可能使用临时目录。 |
| `--ignore-user-config` | 忽略 `$POLYACT_HOME/config.toml`。认证仍使用 `POLYACT_HOME`。 |
| `--ignore-rules` | 跳过用户和项目的执行策略 `.rules` 文件。 |

### 远程和云端限制

- `pa exec --remote <ADDR>` 和 `pa exec --cloud` 支持新请求及 `resume <UUID>`。不能使用 `--last`、`--all`、`fork` 和 `review`。两种后端只能选一个。
- 远程脚本支持提示词、模型和推理强度覆盖以及 `--json`、`-o` 等输出选项。权限在服务器上配置。不支持图片输入和 `--output-schema`。交互客户端不能同时使用 `--remote` 和 `--no-daemon`。
- 云端会话由服务器管理权限，请省略本地服务商、配置文件、权限和工作树选项。云端不支持分叉。恢复时沿用已保存的模型和环境，请省略 `--model` 和 `--env`。云端脚本还会拒绝 `--trust`、`--ephemeral`、`--ignore-rules`、`--thread-source`、`--cyber-access-program` 和 `--output-schema`。

## 登录和功能开关

| 命令 | 作用 |
| --- | --- |
| `pa login` | 浏览器登录，或选择下列一种方式。见[登录示例](getting-started.md)。 |
| `pa login --device-auth` | 在另一台设备的浏览器中输入一次性代码。 |
| `pa login --with-api-key` | 从标准输入读取 API 密钥。 |
| `pa login --with-access-token` | 从标准输入读取访问令牌。避免将密钥写入命令参数或历史。 |
| `pa login status` | 查看原生登录状态。 |
| `pa logout` | 移除保存的原生登录凭据。 |
| `pa features list` | 列出功能开关、开发阶段和生效状态。 |
| `pa features enable <FEATURE>` | 在 `config.toml` 中启用功能。 |
| `pa features disable <FEATURE>` | 在 `config.toml` 中关闭功能。 |
| `pa completion [SHELL]` | 输出补全脚本，支持 `bash`（默认）、`elvish`、`fish`、`powershell` 或 `zsh`。 |

### Pi 命令

[带 Pi 的 npm 包](getting-started.md#安装命令行工具)的启动器直接处理以下命令。将 `pi` 紧跟在 `pa` 或 `polyact` 后。原生程序的 `--help` 不列出这些命令。

| 命令 | 作用 |
| --- | --- |
| `pa pi list [筛选词]` | 离线列出匹配的模型 ID、协议、上下文窗口和密钥变量名。示例为 `pa pi list google`。 |
| `pa pi login openrouter` | 在本机浏览器打开给出的链接。换取的密钥明文保存在 `~/.polyact-pi/openrouter.key`，优先使用环境中的 `OPENROUTER_API_KEY`。 |
| `pa pi logout openrouter` | 删除本机保存的密钥。如需撤销，请在 OpenRouter 账号中操作。 |

使用 `pa --model pi/<provider>/<model>` 启动会话。见[服务商配置](configuration.md#使用-pi-模型)。

## MCP

用 `pa mcp` 管理服务配置。在会话中输入 `/mcp verbose`，再发一次只读请求确认工具可用。见[扩展指南](extensions.md)。

| 命令 | 作用 |
| --- | --- |
| `pa mcp list [--json]` | 列出已配置的服务，可选 JSON 输出。 |
| `pa mcp get <NAME> [--json]` | 查看一项服务配置。 |
| `pa mcp add <NAME> --url <URL>` | 添加 Streamable HTTP 服务。`--bearer-token-env-var <VAR>` 指定保存令牌的环境变量名。 |
| `pa mcp add <NAME> -- <COMMAND>…` | 启动本地 stdio 服务。在 `--` 前可重复指定 `--env <KEY=VALUE>`。`--` 后的参数传给服务。 |
| `pa mcp login <NAME>` | 通过 OAuth 登录。`--scopes <A,B>` 指定授权范围。`--no-browser` 输出授权网址，由用户手动提供回调网址。 |
| `pa mcp logout <NAME>` | 退出 OAuth 登录。 |
| `pa mcp remove <NAME>` | 删除服务配置。 |

HTTP 的 `add` 可用 `--oauth-client-id <ID>` 指定预注册客户端。`--oauth-client-secret <SECRET>` 需要同时指定 ID，注意密钥可能出现在命令历史中。`--oauth-resource <RESOURCE>` 指定 OAuth 资源。HTTP 的 `add` 和 `login` 都可用 `--oauth-client-registration <MODE>` 为本次登录选择 `auto`、`cimd` 或 `dcr`。

## 插件

`pa plugin` 和 `pa plugin marketplace` 下的每项操作均可加 `--json`。安装和卸载插件时，用 `PLUGIN@MARKETPLACE`，或传入 `PLUGIN` 并用 `-m`、`--marketplace <NAME>` 指定市场。

默认远程插件市场（`openai-curated-remote`）由 OpenAI 提供，需要使用 ChatGPT 登录才能访问。

| 命令 | 作用 |
| --- | --- |
| `pa plugin list` | 列出插件，用 `-m`、`--marketplace <NAME>` 筛选市场。`--available --json` 同时显示未安装的插件。 |
| `pa plugin add <PLUGIN@MARKETPLACE>` | 从已配置的市场或远程市场安装插件。 |
| `pa plugin remove <PLUGIN@MARKETPLACE>` | 卸载插件并移除本地缓存。 |
| `pa plugin marketplace list` | 列出当前识别的市场及其根目录。 |
| `pa plugin marketplace add <SOURCE>` | 支持本地路径、`owner/repo[@ref]`、HTTPS 或 SSH Git 地址。Git 来源可用 `--ref <REF>` 选择版本，重复 `--sparse <PATH>` 指定检出路径。 |
| `pa plugin marketplace upgrade [NAME]` | 更新指定 Git 市场快照，省略名称则更新所有 Git 市场。 |
| `pa plugin marketplace remove <NAME>` | 删除已配置的市场来源。 |

## 诊断

| 命令 | 作用 |
| --- | --- |
| `pa doctor` | 检查安装、配置、认证和运行环境。`--network-only` 仅查配置和连接，`--json` 输出脱敏报告。普通输出支持 `--summary` 分组汇总、`--all` 展开长列表、`--no-color` 关闭颜色、`--ascii` 使用 ASCII。见[故障排查](troubleshooting.md)。 |
| `pa debug models` | 以 JSON 输出模型目录。`--bundled` 仅读取内置目录，跳过刷新。 |
| `pa debug prompt-input [PROMPT]` | 以 JSON 展示模型输入。可用 `-i`、`--image <FILE>` 附加图片。输出可能包含私有指令或项目内容。 |
| `pa debug app-server send-message-v2 <USER_MESSAGE>` | 通过应用服务器 v2 协议发送测试消息，可能调用模型。 |
| `pa migrate-rollouts` | 检查旧会话能否迁至分页存储。`--apply` 写入变更。可重复 `--thread <UUID>` 限定范围。`--max-mib-per-second <N>` 用正整数限制总吞吐量。`--verbose` 逐条报告，`--json` 输出完整报告。 |
| `pa migrate-nfs-db` | 实验性。**原地替换 SQLite 数据库**，改用 DELETE 日志模式，保留 WAL 备份。迁移期间需停止所有主机的客户端，并确保支持跨客户端 POSIX 锁。`--staging-dir <DIR>` 选择本地中转目录，默认用系统临时目录。 |

## 沙箱

`pa sandbox [OPTIONS] -- <COMMAND>…` 在主机沙箱中运行命令。可选择具名权限方案或传入沙箱状态。见[各平台参数](../../polyact-rs/cli/src/lib.rs)。

| 选项 | 作用 |
| --- | --- |
| `-P, --permission-profile <NAME>` | 选择具名权限方案。隐藏别名 `--permissions-profile`。小写 `-p`、`--profile <NAME>` 用于加载配置文件。 |
| `-C, --cd <DIR>` · `--include-managed-config` | 指定解析和执行目录，或纳入托管要求。两者均要求 `-P`。 |
| `--sandbox-state-json <JSON>` | 直接应用 `codex/sandbox-state` 返回的状态。与 `-P`、`-C` 和 `--include-managed-config` 互斥。 |
| `--sandbox-state-readable-root <DIR>` · `--sandbox-state-disable-network` | 增加可读根目录（可重复），或禁用直接联网。均须搭配 `--sandbox-state-json`。 |
| `--transparent-tcp` | 仅 Linux。通过托管 SOCKS 代理转发出站 TCP。 |
| `--allow-unix-socket <PATH>` · `--log-denials` | 仅 macOS 后端。允许 Unix 套接字路径（可重复），或记录沙箱拒绝。以实际构建为准。 |

| 命令 | 作用 |
| --- | --- |
| `pa sandbox setup --elevated` | 仅 Windows。还需选择 `--current-user` 或 `--user <USER> --polyact-home <DIR>`。配置沙箱并保存提升权限模式设置。 |
| `pa sandbox uninstall` | Windows 管理员操作。先停止旧沙箱客户端和预配服务。删除旧沙箱的系统级账户与网络规则，保留 PolyAct 主目录和文件系统权限。 |

## 服务

这些实验性命令用于集成和托管部署。普通本地会话会按需启动服务。请限制监听端点的访问范围并保护配对码和凭据。

### 应用服务器

| 命令 | 作用 |
| --- | --- |
| `pa app-server` | 运行[应用协议服务器](../../polyact-rs/app-server/README.md)，启动选项见下表。 |
| `pa app-server proxy` | 在标准输入输出与控制套接字之间转发数据。`--sock <PATH>` 选择 Unix 套接字。 |
| `pa app-server generate-ts --out <DIR>` | 写入 TypeScript 绑定。`--out` 简写 `-o`。`-p`、`--prettier <PATH>` 选择格式化程序，`--experimental` 包含实验性协议字段与方法。 |
| `pa app-server generate-json-schema --out <DIR>` | 写入 JSON Schema 集合，同样支持 `-o` 和 `--experimental`。 |

| 选项 | 作用 |
| --- | --- |
| `--listen <URL>` · `--stdio` | 默认 `stdio://`。其他值有 `unix://`、`unix://PATH`、`ws://IP:PORT` 和 `off`。`--stdio` 选择标准输入输出，与 `--listen` 互斥。 |
| `--print-startup-config` | 校验配置并以 JSON 输出要求，不启动服务。 |
| `--startup-sign-out` · `--startup-oauth` | 加载启动要求前退出托管认证，或通过标准输入输出处理启动 OAuth 请求。 |
| `--startup-client-info <JSON>` | 为配置和认证请求指定客户端身份。 |
| `--cloud-skills-snapshot <PATH>` | 从 JSON 加载固定的技能快照。 |
| `--code-mode-host <URL>` | 连接远程代码模式主机。 |
| `--analytics-default-enabled` | 默认启用分析，可通过配置明确关闭。 |

### 后台服务和远程控制

| 命令 | 作用 |
| --- | --- |
| `pa app-server daemon bootstrap` | 为 SSH 使用场景安装持久的本地服务管理。`--remote-control` 在启动时开启远程控制。 |
| `pa app-server daemon start` | 按需启动本地后台服务。 |
| `pa app-server daemon restart` | 重启后台服务。 |
| `pa app-server daemon stop` | 停止后台服务。 |
| `pa app-server daemon version` | 以 JSON 输出 CLI 和运行中的服务版本。 |
| `pa app-server daemon update --from-cli` | 复制本地 CLI 包并固定为后台服务版本。`-y`、`--yes` 跳过替换确认。当前不支持在线更新。 |
| `pa app-server daemon enable-remote-control` | 为运行中的托管服务和后续启动启用远程控制。 |
| `pa app-server daemon disable-remote-control` | 为当前服务和后续启动关闭远程控制。 |
| `pa remote-control` | 启动远程控制，条件允许时使用后台服务。`--no-daemon` 在前台运行至 Ctrl+C，不能配合子命令。`--json` 输出 JSON，不带子命令时还会选择前台运行。 |
| `pa remote-control start` | 启动后台服务并开启远程控制。此命令和下面两条命令均支持 `--json`。 |
| `pa remote-control stop` | 停止后台服务本身。 |
| `pa remote-control pair` | 输出短期有效的配对码。 |

### 执行服务器

| 命令 | 作用 |
| --- | --- |
| `pa exec-server` | 运行独立执行服务。`--listen <URL>` 选择 `ws://IP:PORT`（默认传输方式）、`stdio`、`stdio://` 或 `stdio-mux`。`--concurrent-requests <N>` 限制每个连接的并发请求数（默认 `1`）。 |
| `pa exec-server forward --remote <URL> --environment-id <ID> --connect <URL>` | 注册 `--connect` 指向的现有 WebSocket 执行服务。转发要求 Noise 传输，不能同时使用 `--listen` 或 ChatGPT 令牌输入。 |

| 选项 | 作用 |
| --- | --- |
| `--remote <URL>` · `--environment-id <ID>` · `--name <NAME>` | 向远程基础地址注册，必填环境 ID，可指定显示名称。同时监听时要求 Noise 和 `ws://IP:PORT`。 |
| `--remote-transport <MODE>` | 可选 `noise`（默认）或 `direct`。后者和 `--aws-sigv4` 必须搭配。 |
| `--use-agent-identity-auth` | 通过 `POLYACT_ACCESS_TOKEN` 使用 Agent Identity 注册。注册凭据来源只能选一种。 |
| `--registration-bearer-stdin` · `--executor-credential-stdin` | 从标准输入读取单个注册令牌或轮换的执行器凭据。轮换模式在管道关闭时退出。 |
| `--chatgpt-token-stdin` · `--chatgpt-account-id <ID>` | 从标准输入读取用于 HTTPS 注册的 ChatGPT 访问令牌。若令牌包含账户声明，指定的账户 ID 必须匹配。 |
| `--aws-sigv4` | 为直连注册和握手请求签名。`--aws-profile <NAME>` 选择配置，`--aws-region <REGION>` 覆盖 SDK 解析的区域，`--aws-service <NAME>` 默认 `execute-api`。 |
| `--exit-on-stdin-close` | 父进程关闭标准输入时退出远程注册进程。 |
| `--linux-sandbox-pid-namespace <MODE>` | 可选 `isolate`（默认）或 `inherit`。继承允许给同用户的其他进程发信号，仅适合独立环境。 |
| `--linux-sandbox-transparent-tcp` | 通过 SOCKS 转发托管 Linux 沙箱的 TCP 连接。 |
| `--tcp-upstream-proxy <HOST:PORT>` | 为托管 SOCKS 监听器的原始 TCP 流量指定必需的 HTTP CONNECT 代理。 |
| `--proxy-private-ips-via-upstream` | 允许符合条件的私有地址经上游代理访问，可能回退到直连。回环地址仍走本机。 |

### WebSocket 认证

适用于 `pa app-server` 和 `pa exec-server` 的入站 WebSocket 连接。执行服务器的远程注册（`--remote`）和 `forward` 不接受监听认证选项。

| 选项 | 作用 |
| --- | --- |
| `--ws-auth capability-token` | 必须二选一，`--ws-token-file <PATH>` 指定绝对路径，`--ws-token-sha256 <HEX>` 指定 64 位十六进制摘要。 |
| `--ws-auth signed-bearer-token` | 必须用 `--ws-shared-secret-file <PATH>` 指定绝对路径。校验 JWT 时可按需设置 `--ws-issuer <ISSUER>`、`--ws-audience <AUDIENCE>` 和 `--ws-max-clock-skew-seconds <N>`。 |

## 内部命令

<details>
<summary>隐藏入口和兼容选项</summary>

[CLI 分发代码](../../polyact-rs/cli/src/main.rs)保留以下名称。这些接口可能随时改变。请勿公开凭据、追踪记录或代理转储。

| 命令 | 作用 |
| --- | --- |
| `pa update` | 提示在线更新不可用。请按[更新说明](getting-started.md#更新与回滚)操作。 |
| `pa git-credential <OPERATION>` | Git 凭据助手接口，识别 `get`、`store`、`erase`、`capability`。 |
| `pa execpolicy check --rules <PATH> <COMMAND>…` | 检查命令的执行策略。`--rules` 简写 `-r`，可重复。`--pretty` 美化 JSON。`--resolve-host-executables` 匹配绝对路径时考虑主机可执行文件定义。 |
| `pa debug trace-reduce <TRACE_BUNDLE>` | 将追踪记录归约成 `state.json`，`-o`、`--output <FILE>` 更改输出位置。 |
| `pa debug clear-memories` | **重置本地记忆状态**，会删除数据。 |
| `pa app-server generate-internal-json-schema --out <DIR>` | 输出内部 schema，参数简写 `-o`。 |
| `pa app-server daemon pid-update-loop` | 后台软件包管理循环。`--check-package-ownership` 检查是否支持包管理，`--restore-release <ID>` 指定恢复版本。 |
| `pa tcp-tunnel` | 内部连接助手。`--proxy-url` 指定网关，`--environment-id` 和 `--port` 标识端点，`--transport` 选择 `auto`、`connect` 或 `websocket`。`--target` 和 `--token-file` 用于旧式交接。 |
| `pa responses-api-proxy` | 内部 Responses 代理。`--port`、`--server-info` 和 `--http-shutdown` 控制监听端口、启动信息和关闭入口。`--upstream-url` 指定上游，`--dump-dir` 记录可能含敏感信息的请求和答复。 |

其他隐藏选项

| 选项 | 作用 |
| --- | --- |
| `pa login` | `--api-key` 已停用。`--experimental_issuer` 和 `--experimental_client-id` 覆盖 OAuth 签发方和客户端。 |
| `pa doctor` | `--probe-filesystem-path` 单独探测文件系统，`--feedback` 限制反馈附件的完整性扫描范围。 |
| `pa app-server` | `--remote-control` 仅作用于当前进程。`--managed-daemon` 关闭时保存已加载的线程。`--plugin-mcp-launch-cwd` 和 `--mcp-launch-cwd` 传递工作目录映射。 |
| `pa responses-api-proxy` | `--github-oidc` 选择工作负载身份。`--oidc-audience`、`--identity-provider-id`、`--service-account-id` 标识受众、身份提供者和服务账户。`--github-oidc-request-url` 必须来自可信运行器。 |

</details>
