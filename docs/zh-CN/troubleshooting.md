[文档首页](README.md) · [English](../en/troubleshooting.md)

# 故障排查

先回到出问题时使用的终端和目录，运行以下命令。

```sh
pa --version
pa doctor --summary
```

`pa doctor` 会检查安装、配置、身份验证和运行环境，包括网络探测。检查失败时返回非零退出码。去掉 `--summary` 可查看修复建议。会话中用 `/warnings` 查看最近的警告和错误，`/status` 查看当前设置。

## 启动和配置

| 现象 | 检查方法 |
| --- | --- |
| 找不到 `pa` 或启动了错误版本 | 在 PowerShell 运行 `Get-Command pa -All`，在 Bash 运行 `type -a pa`。通过 npm 全局安装时，Windows 将 `npm prefix -g` 输出的目录加入 PATH，Linux 将它的 `bin` 子目录加入 PATH。[原生安装](../../scripts/install/README.md)则使用安装器的 bin 目录。 |
| npm 安装后缺少原生程序 | 核对[系统要求](getting-started.md#安装命令行工具)，运行 `npm install -g --include=optional @polyact/cli` 重新安装。 |
| 安装器提示 `Wrong platform` 或缺少文件 | 核对操作系统和处理器架构。安装包根目录需要包含 `polyact-package.json`，包内还应有 CLI 及配套程序。使用[完整的本机安装包](development.md)。 |
| 安装器提示 `Package SHA-256 mismatch` | 确认校验值与该压缩包对应，从可信来源重新获取安装包。 |
| 原生登录失败或请求超时 | 运行 `pa login status`。未登录时尝试 `pa login` 或 `pa login --device-auth`。用 `pa doctor --network-only` 检查服务商的 HTTP 和 WebSocket 连接及代理设置。 |
| 配置或历史记录消失 | 检查 `POLYACT_HOME`，显式指定时必须指向已有目录。默认使用 `~/.polyact`。如果该目录同时包含早期实验的 `settings.json` 与 `models-store.json`，则改用 `~/.polyact-cli`。 |
| 修改配置后没有生效 | 输入 `/debug-config` 查看配置来源。核对所选配置文件和项目信任状态，只有受信任项目的配置才会生效。用 `pa --strict-config` 在启动时检查未知字段。 |
| 修改被拦截 | 对照 `/pwd`、`/permissions` 和目标路径，检查命令是否需要写入工作区外部。只授予任务所需的权限。 |

## Pi 模型

`pa login status` 只检查原生登录。`pa doctor` 的网络探测无法确认 Pi 模型权限。若需要验证实际调用，可在空的测试仓库中用 `pa --model` 加完整模型 ID 启动，输入“只回复 42，不使用工具”。这会向所选服务商发送请求，可能产生费用。

| 现象 | 检查方法 |
| --- | --- |
| `pa pi list` 没有列出模型 | 这个命令需要[带 Pi 的 npm 启动器](getting-started.md#安装命令行工具)。用 `Get-Command pa -All` 或 `type -a pa` 核对路径，让所需的启动器在 PATH 中排在前面。 |
| 缺少 `POLYACT_PI_BRIDGE` 或桥接进程停止 | 检查 `node --version` 是否达到 22.19，确认安装了带 Pi 的 npm 包。原生程序需[另配桥接脚本和依赖](../../polyact-cli/scripts/README.md#pi-models)。 |
| 目录中有模型，但调用被拒绝 | 目录离线读取。核对完整 ID、账号的模型权限与额度，以及启动进程能否取得[对应密钥或云凭据](configuration.md#使用-pi-模型)。恢复或混用模型时分别核对 Scheduler 和 Threads。请勿打印密钥。 |

## 会话和命令

- **找不到会话**　用 `pa resume --all --include-non-interactive` 查找。已归档的会话先用 `pa unarchive <id>` 恢复。临时会话无法恢复。如果日志已被另一个实例占用，回到原实例，或正常关闭它后再试。
- **模式不对**　恢复会话会沿用原模式。[核对命令表](interactive.md)，必要时用 `pa --scheduler` 或 `pa --no-scheduler` 新建会话。如果命令在任务运行时禁用，请等任务结束后重试。
- **任务没有进展**　在 P 中用 `/status` 查看线程占用、`/threads` 检查执行情况、`/ps` 查看后台命令。留意是否有待批准的请求。中断后先用 `/diff` 检查已有改动，避免重复操作。若目标已暂停，用 `/goal resume` 恢复。
- **目标无法继续**　用 `/goal` 查看状态。`stalled` 需要先解决阻塞问题，`usage limited` 需要等额度恢复，然后用 `/goal resume` 继续。`complete` 或 `limited by budget` 状态下可以用 `/goal edit` 或 `/goal clear`。
- **线程看不到本地改动**　[独立工作树](usage.md)从最近一次提交开始。用 `git worktree list` 核对目录。检查依赖未提交的改动时，请调度器安排线程在共享工作区执行。
- **工具输出不完整**　按 F4 再按 Enter 打开 **Output**。若工具本身截断了内容，请缩小查询范围。外层脚本结束后，仍需检查内部命令的退出码和未结束的后台会话。
- **回滚版本后无法读取记录**　新版过程日志可能含有旧版本无法识别的事件。保留原目录，使用写入日志的版本或兼容的新版本重新打开。

## 工具和脚本

| 现象 | 下一步 |
| --- | --- |
| 找不到技能 | 打开 `/skills` 确认已启用，检查项目的 `.agents/skills/<name>/SKILL.md` 及其中的名称、描述。重新打开项目并输入 `$`。 |
| MCP 服务已列出，但调用失败 | 对比终端的 `pa mcp list` 和会话中的 `/mcp verbose`。使用 OAuth 时执行 `/mcp login <name>`。尝试只读请求并检查工具结果。 |
| `exec` 提示 “Not inside a trusted directory” | 进入目标 Git 仓库运行。确实要在 Git 外执行时，先核实目录内容，再使用 `--skip-git-repo-check`。即便加了 `--ephemeral`，`--trust` 也会保存项目信任设置。 |
| 脚本收到多个 JSON 对象 | `--json` 输出事件流。用 `-o <file>` 获取最终答复。要约束格式，用 `pa --no-scheduler exec --output-schema <file>` 启动。 |

## 提交可复现的问题

提供操作系统、终端、版本、模式、最少复现步骤和完整错误信息。`pa doctor --json` 生成脱敏报告，`/feedback` 保存本地 ZIP。分享前请检查内容。`/rollout` 可定位过程目录或会话文件。公开报告中请移除凭据、提示词、私有代码及原始日志。
