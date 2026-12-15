[文档首页](README.md) · [English](../en/automation.md)

# 在脚本中运行 PolyAct

用 `pa exec` 可以在终端直接提交请求，无需打开交互界面。在 Git 仓库中运行，原生登录可用 `pa login status` 检查。使用 [Pi 模型](configuration.md#使用-pi-模型)时，提供对应服务商的凭据，通过 `pa exec --model pi/<provider>/<model>` 选择模型。使用内置服务商执行无人值守任务时，可以通过 CI 的密钥管理功能注入 `POLYACT_API_KEY`。

## 生成报告

```sh
pa exec -s read-only -o report.md "找到配置解析逻辑，列出覆盖旧配置键的测试，并指出缺少哪些用例。"
```

在 `report.md` 中查看最终答复。只读沙箱限制的是 Agent 执行的 shell 命令。CLI 本身会写入指定的报告文件。建议每次运行使用新的输出路径。

- 要从标准输入读取整条提示，将文本通过管道传给 `pa exec -s read-only -`。
- 要同时传入提示和数据，运行 `git diff --stat | pa exec -s read-only "概括这些改动的范围。"`。PolyAct 会把管道输入放在 `<stdin>` 块中，附在提示之后。
- 要审阅已暂存、未暂存和未跟踪的改动，运行 `pa exec -s read-only review --uncommitted`。要和本地 `main` 分支比较，把最后的参数换成 `--base main`。

任务需要改文件时，可选择 `-s workspace-write`，完成后检查差异。本地 `exec` 会拒绝需要人工审批的请求。需要亲自审批时，使用[交互会话](usage.md)。使用 `--trust` 前先查看项目配置和 MCP 服务。即使同时使用 `--ephemeral`，信任设置也会保留。

## 跟踪进度并继续任务

在调度模式下，读取已完成的 `agent_message` 或用 `-o` 保存的最后一条回复。单独处理 `polyact.node.updated` 事件，其中包含供检查的内部协调记录、草稿和工作线程回答，避免把这些事件作为正式答复转发。

```sh
pa --scheduler exec -s read-only --json -o summary.md "列出旧配置键及对应的新键。" > events.jsonl
```

`--json` 将事件写入标准输出，每行一个 JSON 对象。请将标准错误中的诊断信息单独保留。最终答复写入 `summary.md`。

| 事件 | 处理方式 |
| --- | --- |
| `thread.started` | 保存 `thread_id`。这是恢复主会话用的 ID。 |
| `turn.started` | 新一轮已经开始，继续收集事件。 |
| `item.started`、`item.updated`、`item.completed` | 按 `item.id` 跟踪每一项。有些项目只在结束时出现。命令执行结果请检查 `item.status` 和 `item.exit_code`。 |
| `polyact.node.updated` | 调度模式下，按 `node.id` 替换会话中该节点的旧记录。`node.thread` 是工作线程名，调度器回合中该字段为 null。某个线程回答时，其他工作可能还在继续。 |
| `turn.completed` | 从 `usage` 读取 token 用量。等 CLI 退出后再打开输出文件。 |
| `turn.failed` | 读取 `error.message`。不要使用上次留下的报告。 |
| `error` | 记录顶层的 `message`，检查本轮结果和进程退出码。 |

[事件定义](../../polyact-rs/exec/src/exec_events.rs)区分了 `item.type` 为 `error` 的条目（可能只是警告）和顶层的 `error` 事件。
如果事件流结束时仍然没有收到 `turn.completed`，按未完成处理。可用以下任一命令从示例输出中提取会话 ID。

- Bash 配合 Python 3 — `python3 -c 'import json, sys; print(next(e["thread_id"] for e in map(json.loads, sys.stdin) if e["type"] == "thread.started"))' < events.jsonl`
- PowerShell — `Get-Content -Encoding UTF8 events.jsonl | ConvertFrom-Json | Where-Object type -eq 'thread.started' | Select-Object -ExpandProperty thread_id`

要接着提问，把 `SESSION_ID` 替换为保存的 UUID。

```sh
pa exec -s read-only resume SESSION_ID "哪些配置键的映射还缺回归测试？"
```

恢复时会沿用原模式。`pa exec resume --last` 查找当前目录最近一个匹配的会话，找不到时可能开启新会话。多个任务同时运行时，请指定 ID。要在交互界面查看运行记录，可用 `pa resume --include-non-interactive`。

基于保存的 **S 模式**会话尝试另一种方案时，用 `pa exec -s read-only fork SESSION_ID "提出另一种测试策略。"` 新开分支会话。已保存的调度模式会话可在交互界面中使用 `/fork`。

不需要恢复时可以加 `--ephemeral`。调度模式仍会使用临时目录。报告和事件日志可能包含项目数据和中间回答，请妥善保管。

## 要求最终答复符合 JSON 格式

如果下一步脚本需要读取固定字段，把下面的 JSON Schema 保存为 `schema.json`。

```json
{
  "type": "object",
  "properties": {
    "summary": { "type": "string" },
    "tests": { "type": "array", "items": { "type": "string" } }
  },
  "required": ["summary", "tests"],
  "additionalProperties": false
}
```

用单会话模式启动新任务。调度模式和 `exec review` 均不支持 `--output-schema`。

```sh
pa --no-scheduler exec -s read-only --output-schema schema.json -o result.json "概述旧配置的兼容情况，列出相关测试名。"
```

**读取结果前**，先检查退出码，确认本次生成了新文件，再验证内容。运行失败时，旧文件可能原样保留。即使本轮运行成功，答复也可能指出测试缺失，或要求补充信息。请在 CI 中单独运行必需的测试。

[命令行参考](cli.md) · [故障排查](troubleshooting.md)
