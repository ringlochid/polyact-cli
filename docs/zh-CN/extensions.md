[文档首页](README.md) · [English](../en/extensions.md)

# 扩展 PolyAct

假设团队经常整理工单。把长期规则写进 `AGENTS.md`，把整理步骤做成 Skill，再用 MCP 连接工单系统。接入服务前，先粘贴一段工单内容就能试用前两项。

## 约定项目规则

用 `/init` 起草项目说明，或在仓库的 `AGENTS.md` 添加一条规则。

> 整理工单时标出未经核实的说法，未经批准不得发表评论。

PolyAct 在受信任的仓库中从项目根目录读到工作目录。每层最多选一个文件，依次查找 `AGENTS.override.md`、`AGENTS.md` 和配置的备用文件名。默认按 `.git` 定位根目录，找不到标记时只检查工作目录。项目指令的默认总上限为 32 KiB。

个人规则可以写入 [PolyAct 主目录](config-reference.md)下的 `AGENTS.md`。在目标目录新开会话，询问整理工单要遵守哪些规则。实际访问范围通过权限设置控制。

## 把流程做成 Skill

在仓库中创建 `.agents/skills/issue-brief/SKILL.md`。个人使用可放在 `~/.agents/skills/issue-brief/SKILL.md`。

```markdown
---
name: issue-brief
description: 根据工单内容起草简短的初步分析。
---

列出实际表现、预期表现和缺失的证据。结尾给出一个需要向报告人确认的问题。只在对话中展示草稿。
```

用 `/skills` 检查技能是否启用。在会话中输入 `$` 选择技能，试着发送下面的消息。

> $issue-brief 导入空 CSV 文件时，应用直接退出。

看回复是否指出缺失的证据并给出追问。如果找不到技能，检查文件名、开头的元数据和工作目录，然后重新启动。尽量使用唯一的技能名。在调度模式下，调度器把技能引用写入派发的问题后，接手的线程可以加载它。

如果只想在点名时使用，在技能目录里创建 `agents/openai.yaml` 并写入以下策略。

```yaml
policy:
  allow_implicit_invocation: false
```

在用户 `config.toml` 里用 `[[skills.config]]` 停用技能并保留文件。选择器二选一，填 `name` 或指向 `SKILL.md` 的绝对路径 `path`。后面的匹配规则可以重新启用技能。试完工单流程后，可用下面的配置停用它。删除此段并重启即可恢复原设置。

```toml
[[skills.config]]
name = "issue-brief"
enabled = false
```

## 用 MCP 连接工单系统

MCP（模型上下文协议）让 PolyAct 调用外部工具。如果服务支持 Streamable HTTP，替换示例地址并在启动环境里设置 `ISSUES_TOKEN`，然后在终端运行以下命令。

```sh
pa mcp add issues --url https://issues.example.com/mcp --bearer-token-env-var ISSUES_TOKEN
pa mcp list
pa mcp get issues
```

若使用 OAuth，省略 `--bearer-token-env-var ISSUES_TOKEN`，按提示登录或运行 `pa mcp login issues`。若使用可信的本地 stdio 服务，改用 `pa mcp add issues -- python /path/to/server.py`。同一个名称只选一种连接方式。

新开会话，输入 `/mcp verbose`，检查是否列出预期工具。试着发送 `$issue-brief 用 issues 读取第 42 号工单，在这里总结，不要发布。` 将工具返回结果与工单对照。如果没有工具，检查认证、地址或可执行文件。用 `pa mcp logout issues` 退出 OAuth 登录，用 `pa mcp remove issues` 删除配置。

### 限制工具和排查启动问题

若只需一个工具，在 `config.toml` 中修改已有的 `[mcp_servers.issues]`，保留网址和令牌变量。将 `get_issue` 换成服务端原始工具名。已有的表头不要重复添加。

```toml
[mcp_servers.issues]
url = "https://issues.example.com/mcp"
bearer_token_env_var = "ISSUES_TOKEN"
enabled_tools = ["get_issue"]
startup_timeout_sec = 15
tool_timeout_sec = 45

[mcp_servers.issues.tools.get_issue]
approval_mode = "prompt"
```

- `enabled_tools` 指定允许列表，`disabled_tools` 再从中移除禁用项。在服务表中设置 `enabled = false` 可暂停整个连接。
- 启动超时覆盖初始化和列出工具，调用超时针对每次调用。如果脚本要求首次连接失败时 `pa exec` 就退出，在服务表中设置 `required = true` 和 `startup_readiness = "connection"`。选 `"catalog"` 时，缓存列表就可能满足启动条件，仍要实际读取一次来验证。
- HTTP 请求头可用 `env_http_headers` 从环境读取。本地 stdio 服务可用 `env_vars` 转发指定变量，`cwd` 选择工作目录。用 `pa mcp login issues --scopes SCOPE1,SCOPE2` 指定 OAuth 范围，替换为服务商提供的名称。

## 安装插件

插件可以打包技能、MCP 工具和钩子。用 `/plugins` 浏览，或运行 `pa plugin list`。检查发布者和权限后，将 `pa plugin add PLUGIN@MARKETPLACE` 中的占位符换成实际名称。重启后检查相应技能或工具列表。部分工具还需单独登录。卸载用 `pa plugin remove PLUGIN@MARKETPLACE`。

接入团队插件市场时，将 `OWNER/REPO` 和 `NAME` 换成可信 Git 仓库和 `list` 显示的市场名。来源也可以是本地目录。`upgrade` 刷新 Git 快照。日后移除来源可运行 `pa plugin marketplace remove NAME`。

```sh
pa plugin marketplace add OWNER/REPO --ref main
pa plugin marketplace list
pa plugin marketplace upgrade NAME
pa plugin list
```

临时停用已安装的插件时，在 `[plugins."PLUGIN@MARKETPLACE"]` 下设 `enabled = false`，完整 ID 保留引号。应用连接器可在 `[apps.APP_ID]` 和 `[apps.APP_ID.tools.TOOL]` 中分别控制整个应用和单个工具。

## 运行钩子

钩子在特定事件发生时执行命令。信任前先检查命令和来源。要试用启动提示，将以下内容加入个人 `config.toml`。

```toml
[[hooks.SessionStart]]
[[hooks.SessionStart.hooks]]
type = "command"
command = "echo Review checklist version 3"
```

打开 `/hooks` 核对条目，如有提示则确认是否信任。用 `pa --no-scheduler` 新开单会话，询问启动时提供的检查清单版本。这个钩子输出的纯文本会进入模型上下文，避免包含密钥。试用后删掉示例配置块。

### 选择事件

两层表头的 `hooks.` 后面都使用准确的事件名。实际触发取决于会话模式和执行的操作。

| 时机 | 事件 |
| --- | --- |
| 会话开始或结束 | `SessionStart`、`SessionEnd` |
| 用户提交或中断 | `UserPromptSubmit`、`Interrupt` |
| 请求模型前后 | `PreModelRequest`、`PostModelRequest` |
| 调用工具或请求审批 | `PreToolUse`、`PermissionRequest`、`PostToolUse` |
| 压缩历史前后 | `PreCompact`、`PostCompact` |
| 原生子 Agent 启停 | `SubagentStart`、`SubagentStop` |
| Agent 结束本轮回答 | `Stop` |

外层分组可以带 `matcher`。内层命令填写 `command`，可选 `commandWindows` 和以秒为单位的 `timeout`。MCP 处理器使用 `type = "mcp_tool"`，填写 `server`、`tool`，可选 `input`。`SessionEnd` 会跳过 MCP 处理器。尽管 schema 列出了 `prompt` 和 `agent`，[钩子加载器](../../polyact-rs/hooks/src/engine/discovery.rs)也会跳过这两类处理器。

扩展字段见[配置键索引](config-keys.md)，命令选项见 [CLI 参考](cli.md)。
