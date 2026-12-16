[文档首页](README.md) · [English](../en/configuration.md)

# 配置 PolyAct

在 Process（P 模式）空闲时，打开 `/config` → **Sessions**。默认情况下，调度器会追查可能影响结论的疑点，并简短回答。两项偏好可以独立调整。

| 设置 | 默认值 | 作用 |
| --- | --- | --- |
| Scheduler follow-up | **Thorough** | 决定要不要花更多时间和 token 追查疑点。Light 优先考虑速度和成本，Balanced 权衡疑点的重要性与核查成本。 |
| Response detail | **Concise** | 控制回答详略。Balanced 补充原因与取舍，Detailed 加入其他方案、示例和边界情况。 |

保存后从调度器下一轮开始生效。后续使用同一配置的会话也会沿用。你在当前请求里提出的要求优先。**Reasoning summary** 中的 Concise 只控制模型推理摘要。

`/config` 写入所连接服务的用户配置。本地默认是 `~/.polyact/config.toml`。用 `pa --profile review` 启动时写入同目录的 `review.config.toml`。看到 `Saved · overridden by config or launch setting` 时，输入 `/debug-config` 检查覆盖来源。

## 控制并发和检查深度

新建本地会话默认启用调度器。`pa --no-scheduler` 启动单会话，恢复会话时沿用保存的模式。`polyact_parallelism` 接受正整数，默认最多同时运行 **8** 个线程节点。多余的问题排队等候。调度器能看到可用名额，自身不占名额。原生子 Agent 的并发上限单独计算。

<details>
<summary>在配置文件中设置调度偏好</summary>

将以下默认值写在所有表头之前。

```toml
scheduler_follow_up = "thorough"
scheduler_response_detail = "concise"
```

</details>

## 选择模型与服务商

在 `/model` 中选择 **Scheduler** 或 **Threads**，分别设置调度器或当前 Process 的全部工作线程。模型、推理强度和上下文窗口从下个节点起生效。运行中的节点保留原设置。恢复 Process 时沿用保存的设置，分叉时继承分叉点的设置。用 `/status` 核对。单次启动可用 `pa --model MODEL_ID`。

打开 `/permissions` 核对当前权限。查看[沙箱与审批设置](#控制权限)。

<details>
<summary>使用本地模型或自定义 Responses API</summary>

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

</details>

### 使用 Pi 模型

在终端运行 `pa pi list` 查看模型 ID 和密钥变量名。离线目录不检查账号权限。使用[带 Pi 的 npm 包](getting-started.md#安装命令行工具)，在启动终端设置服务商要求的环境变量。

在会话中输入 `/model pi/<provider>/<model>`，保留模型 ID 中的斜杠。选择角色并确认上下文窗口。也可用 `pa --model` 加同一模型 ID 启动。

服务商可能收到项目指令、对话历史和工具结果。只使用可信服务商，密钥不要写入提示词或配置文件。

<details>
<summary>模型命令示例与密钥变量</summary>

| 示例命令 | 认证设置 |
|---|---|
| `/model pi/anthropic/claude-sonnet-4-6 --reasoning=medium` | `ANTHROPIC_API_KEY` |
| `/model pi/google/gemini-2.5-flash` | `GEMINI_API_KEY` |
| `/model pi/deepseek/deepseek-flash` | `DEEPSEEK_API_KEY` |
| `/model pi/openrouter/deepseek/deepseek-chat` | `OPENROUTER_API_KEY` 或 OpenRouter 登录 |
| `/model pi/azure/deepseek-v4-pro` | `AZURE_OPENAI_API_KEY`，另设 `AZURE_OPENAI_RESOURCE_NAME` 或 `AZURE_OPENAI_BASE_URL` |
| `/model pi/chat/vendor/model` | `POLYACT_PI_CHAT_BASE_URL`、`POLYACT_PI_CHAT_API_KEY` |

Chat Completions 服务的地址填 API 根路径，例如 `https://example.org/v1`，仅本机回环测试允许 HTTP。所选服务商会收到对话历史、项目指令和工具结果，请确认可以向其发送这些数据。不要把密钥写进提示词或配置文件。

</details>

<details>
<summary>OpenRouter 登录与明文密钥存储</summary>

运行 `pa pi login openrouter`，用本机浏览器打开链接。OpenRouter 登录成功后换取的密钥会明文保存在 `~/.polyact-pi/openrouter.key`，显式环境变量优先。`pa pi logout openrouter` 清除本地文件。如需撤销密钥，请在 OpenRouter 账户中操作。Google AI Ultra 等其他 Pi 订阅登录未开放。Codex 仍使用原生登录。单独选择 Pi 的 OpenAI API 路径时只读取 `POLYACT_PI_OPENAI_API_KEY`。

</details>

<details>
<summary>Azure、Bedrock、Vertex 和 Cloudflare</summary>

- Azure 可设 `AZURE_OPENAI_DEPLOYMENT_NAME_MAP`，例如 `deepseek-v4-pro=team-deployment`。
- Bedrock 设置 `AWS_REGION`，凭据可选 `AWS_BEARER_TOKEN_BEDROCK`、`AWS_PROFILE`，或组合使用 `AWS_ACCESS_KEY_ID`、`AWS_SECRET_ACCESS_KEY` 和可选的 `AWS_SESSION_TOKEN`。
- Vertex 支持 `GOOGLE_CLOUD_API_KEY` 或应用默认凭据。使用后者时设置 `GOOGLE_CLOUD_PROJECT` 和 `GOOGLE_CLOUD_LOCATION`。凭据文件默认在 `~/.config/gcloud/application_default_credentials.json`，其他位置请用 `GOOGLE_APPLICATION_CREDENTIALS` 指定绝对路径。
- Cloudflare 需要 `CLOUDFLARE_API_KEY` 和 `CLOUDFLARE_ACCOUNT_ID`，AI Gateway 还需要 `CLOUDFLARE_GATEWAY_ID`。

</details>

<details>
<summary>上下文窗口、工具和图片限制</summary>

每个 Rust 进程首次请求 Pi 时启动一个共享的 Node.js 进程。默认使用目录中的上下文窗口，自定义模型按 128,000 个 token 估算。部署上限较小时请调低窗口。推理强度取决于 Pi 的模型目录。Pi 路径不支持 Responses 托管工具、加密审查或严格输出结构。

新节点使用 Scheduler 和 Threads 两者中较小的窗口。目录中的模型以其公布的窗口为上限。长会话切换模型后若仍然超窗，待处理事件会保留。请调大较小的窗口或选择窗口更大的模型后重试。

纯文本 Scheduler 可以将图片引用转交给支持视觉的 Thread。纯文本 Pi 工作线程会在图片位置收到缺图提示，原图保留在 Process 中。

</details>

## 控制权限

沙箱限制 Agent 执行的 shell 命令。你用 [`!`](interactive.md) 直接运行的命令不受该沙箱限制。第三方工具和钩子需要单独审查。

审批策略决定 PolyAct 何时可以申请更多权限。在本地编辑可用 `pa --sandbox workspace-write --ask-for-approval on-request`。需要额外的可写目录时再用 `--add-dir PATH`。设置 `--ask-for-approval never` 后，受限命令可能直接失败，沙箱仍然生效。

<details>
<summary>配置具名权限方案</summary>

要复用具名权限方案，可单独创建 `audit.config.toml`，其中不设置 `sandbox_mode`。用 `pa --profile audit` 启动并打开 `/permissions` 核对。这里 `audit` 选择文件，`inspect` 选择文件中的权限方案。

```toml
default_permissions = "inspect"
approval_policy = "on-request"

[permissions.inspect]
extends = ":read-only"
```

</details>

<details>
<summary>限制 shell 环境变量</summary>

要限制传递给 shell 工具的环境变量，在 `[shell_environment_policy]` 下设 `inherit = "core"`。这可能使构建工具拿不到凭据。若只需筛选特定变量，在 `[shell_environment_policy.filters]` 中把匹配模式映射到 `"include"` 或 `"exclude"`。`filters` 不能和旧数组 `include_only` 或 `exclude` 同用。

默认情况下，shell 命令不会继承 Pi 厂商密钥、AWS 访问密钥和会话令牌，也不会继承 `GOOGLE_APPLICATION_CREDENTIALS`。若开发工具需要某个变量，在 `[shell_environment_policy.filters]` 中用完整变量名指定 `"include"`，同时设置 `"*" = "include"` 保留其他继承变量。单用通配符不会开放这些凭据。`[shell_environment_policy.set]` 显式设置的值仍优先。shell 启动脚本和磁盘上的凭据文件也可能单独提供凭据。

</details>

## 手动编辑配置文件

只想做一次只读排查，可以运行 `pa --sandbox read-only --ask-for-approval on-request`。要复用这些设置并限制并发，将以下内容保存到 [PolyAct 主目录](config-reference.md)（通常为 `~/.polyact`）下的 `review.config.toml`，以后运行 `pa --profile review` 即可。

```toml
sandbox_mode = "read-only"
approval_policy = "on-request"
polyact_parallelism = 4
```

打开 `/status` 查看会话状态，允许修改前用 `/permissions` 核对权限。受信任项目的配置可以覆盖这份预设。若要设置跨项目的个人默认值，编辑同目录的 `config.toml`。顶层键写在所有 `[表名]` **之前**。

<details>
<summary>迁移旧的 profiles 配置</summary>

若旧配置有 `[profiles.review]`，把表内配置移到 `review.config.toml`，去掉这层表头。删除旧表和原来的 `profile = "review"` 选择项。将新文件放在用户 `config.toml` 同一目录，用 `pa --profile review --strict-config` 启动以检查未知键。

</details>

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
