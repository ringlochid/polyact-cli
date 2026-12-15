[文档首页](README.md) · [English](../en/configuration.md)

# 配置 PolyAct

只想做一次只读排查，可以运行 `pa --sandbox read-only --ask-for-approval on-request`。要复用这些设置并限制并发，将以下内容保存到 [PolyAct 主目录](config-reference.md)（通常为 `~/.polyact`）下的 `review.config.toml`，以后运行 `pa --profile review` 即可。

```toml
sandbox_mode = "read-only"
approval_policy = "on-request"
polyact_parallelism = 4
```

打开 `/status` 查看会话状态，允许修改前用 `/permissions` 核对权限。受信任项目的配置可以覆盖这份预设。若要设置跨项目的个人默认值，编辑同目录的 `config.toml`。顶层键写在所有 `[表名]` **之前**。

若旧配置有 `[profiles.review]`，把表内配置移到 `review.config.toml`，去掉这层表头。删除旧表和原来的 `profile = "review"` 选择项。将新文件放在用户 `config.toml` 同一目录，用 `pa --profile review --strict-config` 启动以检查未知键。

## 控制并发和检查深度

新建本地会话默认启用调度器。`pa --no-scheduler` 启动单会话，恢复会话时沿用保存的模式。`polyact_parallelism` 接受正整数，默认最多同时运行 **8** 个线程节点。多余的问题排队等候。调度器能看到可用名额，自身不占名额。原生子 Agent 的并发上限单独计算。

在调度模式下打开 **/config → Sessions**，可以分别调整两项偏好，从调度器下一轮开始生效。以下是配置文件里的顶层默认值。

```toml
scheduler_follow_up = "thorough"
scheduler_response_detail = "concise"
```

| 偏好 | 可选值 |
| --- | --- |
| 追查程度 | `light` 优先考虑速度和成本，`balanced` 权衡疑点的重要性与核查成本，`thorough` 倾向于核实影响结论的疑点。 |
| 回答详略 | `concise` 保留要点，`balanced` 补充原因与取舍，`detailed` 加入替代方案、示例和边界情况。 |

希望仔细核查、简短回答，保留默认值即可。深入检查可能花费更多时间和 token。显式选择优先于默认值，你当前的要求优先于偏好。所有档位都要求调度器指出未完成的工作。模型推理强度和并发数单独设置。

## 选择模型与服务商

单次启动可用 `pa --model MODEL_ID`。在调度模式下，`/model` 可以分别设置调度器与线程的模型、推理强度和上下文窗口，从下一个节点起生效。若未收到保存确认，用 `/status` 核对。

已有本地服务时，可运行 `pa --oss --local-provider ollama`，也可将 `ollama` 换成 `lmstudio`。要接入自定义 Responses API 服务，创建 `team.config.toml`，替换示例中的模型和地址。在启动终端里通过环境变量 `TEAM_API_KEY` 提供密钥。

```toml
model = "your-model-id"
model_provider = "team"

[model_providers.team]
name = "Team"
base_url = "https://api.example.com/v1"
env_key = "TEAM_API_KEY"
wire_api = "responses"
```

运行 `pa --profile team`，确认模型后提一个简单问题测试连接。服务必须支持 Responses API，仅支持 Chat Completions 的接口无法使用。请确认服务商可以接收你的提示词和工具结果。

### 使用 Pi 模型

安装[带 Pi 的 npm 包](getting-started.md#安装命令行工具)，准备 Node.js 22.19 或更高版本。在启动 PolyAct 的终端里设置对应的环境变量，使用账号可用的模型 ID。在 Process 中输入命令后，选择 **Scheduler** 或 **Threads** 并确认上下文窗口。启动时也可用 `pa --model` 指定同样的 ID。例如，设置好 Gemini API Key 后，使用 `pa --model pi/google/gemini-2.5-flash` 即可启动本地会话，无需先登录 OpenAI。

在终端使用 `pa pi list` 或 `pa pi list deepseek`，查看随包提供的对话模型 ID、协议、上下文窗口和密钥变量名。目录离线读取，不检查账号权限。输入 `/model pi/<provider>/<model>` 时，保留模型 ID 内部的斜杠。

| 示例命令 | 认证设置 |
|---|---|
| `/model pi/anthropic/claude-sonnet-4-6 --reasoning=medium` | `ANTHROPIC_API_KEY` |
| `/model pi/google/gemini-2.5-flash` | `GEMINI_API_KEY` |
| `/model pi/deepseek/deepseek-flash` | `DEEPSEEK_API_KEY` |
| `/model pi/openrouter/deepseek/deepseek-chat` | `OPENROUTER_API_KEY` 或 OpenRouter 登录 |
| `/model pi/azure/deepseek-v4-pro` | `AZURE_OPENAI_API_KEY`，另设 `AZURE_OPENAI_RESOURCE_NAME` 或 `AZURE_OPENAI_BASE_URL` |
| `/model pi/chat/vendor/model` | `POLYACT_PI_CHAT_BASE_URL`、`POLYACT_PI_CHAT_API_KEY` |

运行 `pa pi login openrouter`，用本机浏览器打开链接。OpenRouter 登录成功后换取的密钥会明文保存在 `~/.polyact-pi/openrouter.key`，显式环境变量优先。`pa pi logout openrouter` 清除本地文件。如需撤销密钥，请在 OpenRouter 账户中操作。Google AI Ultra 等其他 Pi 订阅登录未开放。Codex 仍使用原生登录。单独选择 Pi 的 OpenAI API 路径时只读取 `POLYACT_PI_OPENAI_API_KEY`。

- Azure 可设 `AZURE_OPENAI_DEPLOYMENT_NAME_MAP`，例如 `deepseek-v4-pro=team-deployment`。
- Bedrock 设置 `AWS_REGION`，凭据可选 `AWS_BEARER_TOKEN_BEDROCK`、`AWS_PROFILE`，或组合使用 `AWS_ACCESS_KEY_ID`、`AWS_SECRET_ACCESS_KEY` 和可选的 `AWS_SESSION_TOKEN`。
- Vertex 支持 `GOOGLE_CLOUD_API_KEY` 或应用默认凭据。使用后者时设置 `GOOGLE_CLOUD_PROJECT` 和 `GOOGLE_CLOUD_LOCATION`。凭据文件默认在 `~/.config/gcloud/application_default_credentials.json`，其他位置请用 `GOOGLE_APPLICATION_CREDENTIALS` 指定绝对路径。
- Cloudflare 需要 `CLOUDFLARE_API_KEY` 和 `CLOUDFLARE_ACCOUNT_ID`，AI Gateway 还需要 `CLOUDFLARE_GATEWAY_ID`。

Chat Completions 服务的地址填 API 根路径，例如 `https://example.org/v1`，仅本机回环测试允许 HTTP。所选服务商会收到对话历史、项目指令和工具结果，请确认可以向其发送这些数据。不要把密钥写进提示词或配置文件。

每个 Rust 进程首次请求 Pi 时启动一个共享的 Node.js 进程。默认使用目录中的上下文窗口，自定义模型按 128,000 个 token 估算。部署上限较小时请调低窗口。推理强度取决于 Pi 的模型目录。Pi 路径不支持 Responses 托管工具、加密审查或严格输出结构。

新节点使用 Scheduler 和 Threads 两者中较小的窗口。目录中的模型以其公布的窗口为上限。长会话切换模型后若仍然超窗，待处理事件会保留。请调大较小的窗口或选择窗口更大的模型后重试。

纯文本 Scheduler 可以将图片引用转交给支持视觉的 Thread。纯文本 Pi 工作线程会在图片位置收到缺图提示，原图保留在 Process 中。

## 控制权限

沙箱限制 Agent 执行的 shell 命令。你用 [`!`](interactive.md) 直接运行的命令不受该沙箱限制。第三方工具和钩子需要单独审查。

审批策略决定 PolyAct 何时可以申请更多权限。在本地编辑可用 `pa --sandbox workspace-write --ask-for-approval on-request`。需要额外的可写目录时再用 `--add-dir PATH`。设置 `--ask-for-approval never` 后，受限命令可能直接失败，沙箱仍然生效。

要复用具名权限方案，可单独创建 `audit.config.toml`，其中不设置 `sandbox_mode`。用 `pa --profile audit` 启动并打开 `/permissions` 核对。这里 `audit` 选择文件，`inspect` 选择文件中的权限方案。

```toml
default_permissions = "inspect"
approval_policy = "on-request"

[permissions.inspect]
extends = ":read-only"
```

要限制传递给 shell 工具的环境变量，在 `[shell_environment_policy]` 下设 `inherit = "core"`。这可能使构建工具拿不到凭据。若只需筛选特定变量，在 `[shell_environment_policy.filters]` 中把匹配模式映射到 `"include"` 或 `"exclude"`。`filters` 不能和旧数组 `include_only` 或 `exclude` 同用。

默认情况下，shell 命令不会继承 Pi 厂商密钥、AWS 访问密钥和会话令牌，也不会继承 `GOOGLE_APPLICATION_CREDENTIALS`。若开发工具需要某个变量，在 `[shell_environment_policy.filters]` 中用完整变量名指定 `"include"`，同时设置 `"*" = "include"` 保留其他继承变量。单用通配符不会开放这些凭据。`[shell_environment_policy.set]` 显式设置的值仍优先。shell 启动脚本和磁盘上的凭据文件也可能单独提供凭据。

## 调整终端界面

窗口较窄时，可在用户配置中试用以下设置。重启后，在能容纳停靠侧栏的窗口里打开 `/threads` 查看效果。侧栏默认占终端宽度的三分之一。

```toml
[tui]
animations = false
sidebar_width_percent = 28

[tui.keymap.composer]
undo = "alt-z"
```

快捷键可写成一个字符串或一组备选按键。`[]` 取消该场景中的绑定，删掉覆盖项则恢复继承。参阅[交互操作](interactive.md)，并在[配置键索引](config-keys.md)搜索 `tui.keymap` 查找每个场景及动作。

## 跨会话记住偏好

长期记忆默认关闭，同一进程内的共享日志仍可使用。打开 `/memories` 启用记忆，分别设置读取和生成，保存后新开会话。单次启动可用 `pa --enable memories` 或 `pa --disable memories`。

允许读取后，调度器和线程可以查阅同一份记忆。持久化进程启用生成后，只有调度器能按用户的明确要求追加笔记。后台生成使用主对话。关闭记忆会保留已有消息与记录。团队规则建议写入 [AGENTS.md](extensions.md)。

文件位置、优先级和环境变量见[配置参考](config-reference.md)。

## 确认功能是否可用

用 `pa features list` 查看各功能的阶段和生效值。`pa features enable memories` 和 `pa features disable memories` 会持久保存选择。重启后再次检查。完整清单见[功能状态](config-keys.md#功能状态)。
