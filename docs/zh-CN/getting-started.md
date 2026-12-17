[文档首页](README.md) · [English](../en/getting-started.md)

# 上手 PolyAct

## 安装命令行工具

使用 Node.js 22.19+ 和 npm 安装 [@polyact/cli](https://www.npmjs.com/package/@polyact/cli)。保留可选依赖，npm 会自动选择适合本机的程序。

| 支持的平台 | 本版要求 |
| --- | --- |
| Windows x64 / ARM64 | MSVC 构建，程序尚未签名。 |
| macOS Intel / Apple 芯片 | 使用与处理器架构匹配的 Node.js。原生程序未经 Apple 公证。 |
| Linux x64 / ARM64 | 静态 musl 构建。沙箱需要非特权用户命名空间。沙箱启动失败时请核对主机策略。 |

```sh
npm install -g @polyact/cli
pa --version
```

`pa` 和 `polyact` 都能启动应用。其他服务商可直接看[使用 Pi 模型](#使用-pi-模型)。

<details>
<summary>PowerShell 限制、旧版本与命令路径</summary>

请确认全局安装目录可写，命令目录在 PATH 中。PowerShell 限制执行脚本时，改用 `npm.cmd` 和 `pa.cmd`。如果曾经安装过其他版本，先[检查实际运行的命令](troubleshooting.md#启动和配置)。

</details>

## 原生登录

在信任的项目目录中执行第一条命令，在浏览器里登录 ChatGPT 后再启动 `pa`。

```sh
pa login
pa
```

<details>
<summary>无浏览器登录、API 密钥和登录状态</summary>

用 `pa login status` 查看状态。浏览器登录成功后会显示 `Logged in using ChatGPT`。本机没有浏览器时，可用 `pa login --device-auth` 在另一台设备上登录。如果想改用 API 密钥，可从已有的环境变量经标准输入传入。

- Bash — `printenv OPENAI_API_KEY | pa login --with-api-key`
- PowerShell — `$env:OPENAI_API_KEY | pa login --with-api-key`

如果使用访问令牌，在 Bash 运行 `printenv POLYACT_ACCESS_TOKEN | pa login --with-access-token`，在 PowerShell 运行 `$env:POLYACT_ACCESS_TOKEN | pa login --with-access-token`。用 `pa login status` 确认当前登录方式。

这里的 `OPENAI_API_KEY` 只是管道输入的来源。无人值守时，[`pa exec`](automation.md) 可直接读取 `POLYACT_API_KEY`。如果看到 `Not logged in`，先检查两次执行时的 `POLYACT_HOME` 是否一致。退出登录用 `pa logout`。

</details>

## 连着问两个问题

检查项目信任和权限提示，再在主对话中提出只读请求。

> 找到这个项目解析命令行参数的位置。遇到未知选项时，程序会怎么处理？请给出文件路径，保持代码不变。

回答应指出解析参数的位置和遇到未知选项时的行为。若调度器分派了任务，输入 `/threads`，选中线程后按 Enter 查看，按 **q** 返回主对话。可以接着问。

> 哪个现有测试覆盖了这种情况？如果没有，参照已有风格给个测试方案。不要修改文件。

用 `/exit` 退出，在同一目录运行 `pa resume --last` 继续。详见[日常使用](usage.md)。

## 使用 Pi 模型

在终端运行 `pa pi list` 查看模型 ID 和密钥变量名。请先确认服务商可以接收项目指令、对话历史和工具结果。托管模型可能产生费用。

在启动终端通过密钥管理工具设置服务商要求的变量，例如 `GEMINI_API_KEY`。进入信任的项目目录，用账号有权访问的模型启动。

```sh
pa --model pi/google/gemini-2.5-flash
```

Gemini API 无需原生登录。启动后可[直接提问](#连着问两个问题)。其他模型和 OpenRouter 登录见[模型配置](configuration.md#使用-pi-模型)。

## 更新与回滚

通过 npm 仓库安装时，用 `npm install -g @polyact/cli@latest` 更新，或指定已发布的完整版本号回退。再用 `pa --version` 核实。运行 `npm uninstall -g @polyact/cli` 卸载全局命令，个人配置和会话仍保存在 PolyAct 主目录中。

固定到本版可用 `npm install -g @polyact/cli@0.177.6`。

<details>
<summary>离线包升级与回滚</summary>

使用带 Pi 的本地 npm 包时，保留上一版安装包。升级或回退时，用目标版本重新校验并运行同一条 npm 安装命令，保持 `--prefix` 不变，再检查 `pa --version` 和 `pa pi list`。

使用原生包时，用新压缩包再次执行安装命令，保持安装目录一致。要切回上一个包，Linux 或 macOS 执行 `sh scripts/install/install.sh --rollback`，PowerShell 执行 `.\scripts\install\install.ps1 -Rollback`。旧版本可能无法读取新版会话记录。自定义路径和校验压缩包的方法见[安装器说明](../../scripts/install/README.md)。

</details>

## 从 Codex 或 pi 实验版迁移

<details>
<summary>迁移设置与选择主目录</summary>

- **Codex** — 可以保留原有安装。单独登录 PolyAct，再从 `~/.codex/config.toml` 中挑选需要的设置迁入 `~/.polyact/config.toml`。想先用熟悉的单会话模式（**S**），运行 `pa --no-scheduler`。恢复 PolyAct 会话时会沿用原来的模式。
- **pi 实验版** — 如果 `~/.polyact` 同时含有 `settings.json` 和 `models-store.json`，PolyAct 默认改用 `~/.polyact-cli`。旧的 `auth.json` 不兼容，请重新登录。
- **自定义位置** — 登录前将 `POLYACT_HOME` 指向已有的私有目录，可以覆盖上述两种默认位置。这里可能保存凭据、对话和命令输出。

</details>

## 离线安装

从 [GitHub Release](https://github.com/ringlochid/polyact-cli/releases/latest) 下载对应的原生包。x64 对应 `x86_64`，ARM64 对应 `aarch64`。Linux 选 `linux-musl`，macOS 选 `apple-darwin`，Windows 选 `windows-msvc`。下文使用示例文件名，请换成实际路径。只有源码时，先[构建原生包](development.md)，需要 Pi 时继续[制作带 Pi 的包](../../polyact-cli/scripts/README.md#pi-models)。

| 选择 | 适用场景 | 安装要求 |
| --- | --- | --- |
| [原生包](#原生包) | 使用 ChatGPT、OpenAI API 或其他原生服务商 | Linux 和 macOS 用 `.tar.gz`，Windows 用 `.zip`。安装脚本需要 Python 3.9+，可离线运行 |
| [带 Pi 的本地 npm 包](#带-pi-的本地-npm-包) | 保留原生功能，同时可选 Claude、Gemini 等模型 | 自行制作的带 Pi 完整 `.tgz`、Node.js 22.19+、npm 和已下载的安装包 |

安装前核对来源。对收到的压缩包，从可信渠道取得对应文件的 SHA-256。若校验不一致，请停止安装。两种包都提供 `pa` 和 `polyact`，只需选择一种。下文的 PATH 设置只影响当前终端，新终端需在用户 PATH 中添加对应目录。

### 原生包

从仓库根目录运行，保留 `scripts/install` 下的配套文件。将 `HEX` 换成可信的 64 位十六进制校验值。自己从源码构建时，可省略校验参数。

**Linux / macOS**

```sh
sh scripts/install/install.sh ./dist/polyact.tar.gz --sha256 HEX
export PATH="$HOME/.local/share/polyact/bin:$PATH"
pa --version
```

**Windows PowerShell**

```powershell
.\scripts\install\install.ps1 -Package .\dist\polyact.zip -Sha256 HEX
$env:Path = "$env:LOCALAPPDATA\Programs\PolyAct\bin;$env:Path"
pa --version
```

没有 Python 时，可参考下节用 `sha256sum`、`shasum -a 256` 或 `Get-FileHash` 校验原生包，完整解压后从包根目录运行 `./bin/polyact` 或 `.\bin\polyact.exe`。保留辅助程序和清单的位置。在项目目录中使用时，将后文的 `pa` 换成程序的完整路径。

确认版本号后，继续[原生登录](#原生登录)。如需自定义安装位置、直接使用已解压的包或回退版本，请看[安装器说明](../../scripts/install/README.md)。

### 带 Pi 的本地 npm 包

在保存安装包的目录运行。先核对下面命令输出的 SHA-256，匹配后再执行安装。这里使用本地文件，避免误装同名的 npm 包。

| 系统 | 核对校验值 |
| --- | --- |
| Linux | `sha256sum ./polyact-pi.tgz` |
| macOS | `shasum -a 256 ./polyact-pi.tgz` |
| Windows PowerShell | `Get-FileHash -Algorithm SHA256 .\polyact-pi.tgz` |

**Linux / macOS**

```sh
npm install --offline --no-audit --ignore-scripts --prefix "$HOME/.local/share/polyact-npm" ./polyact-pi.tgz
export PATH="$HOME/.local/share/polyact-npm/node_modules/.bin:$PATH"
pa --version
pa pi list google
```

**Windows PowerShell**

```powershell
npm.cmd install --offline --no-audit --ignore-scripts --prefix "$env:LOCALAPPDATA\Programs\PolyAct-npm" .\polyact-pi.tgz
$env:Path = "$env:LOCALAPPDATA\Programs\PolyAct-npm\node_modules\.bin;$env:Path"
pa.cmd --version
pa.cmd pi list google
```

如果 PowerShell 阻止运行 npm 生成的脚本，后续命令也可用 `pa.cmd`。目录查询离线执行，显示模型 ID、协议、上下文窗口及密钥变量名。实际使用托管模型需要联网，并可能产生费用。
