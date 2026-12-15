[文档首页](README.md) · [English](../en/getting-started.md)

# 上手 PolyAct

选一个熟悉的项目，先请 PolyAct 查清一段代码的行为，再追问怎么测试。第二次提问时，可以直接接着上次的结论往下问。

## 安装命令行工具

推荐使用 Node.js 22.19+ 和 npm 安装 [@polyact/cli](https://www.npmjs.com/package/@polyact/cli)。请确保全局安装目录可写、命令目录在 PATH 中。保留可选依赖，npm 会自动选择对应的原生程序。

| 支持的平台 | 本版要求 |
| --- | --- |
| Windows x64 | MSVC 构建，程序尚未签名。 |
| Linux x64 | glibc 2.39+、OpenSSL 3。沙箱需要 `libcap.so.2` 和非特权用户命名空间。沙箱启动失败时请核对主机策略。 |

```sh
npm install -g @polyact/cli
pa --version
pa pi list google
```

`pa` 和 `polyact` 都能启动应用。若要复现本文示例，可运行 `npm install -g @polyact/cli@0.177.5-rc.2` 固定到这个候选版。PowerShell 限制执行脚本时，可改用 `npm.cmd` 和 `pa.cmd`。如果曾经安装过其他版本，先[检查实际运行的命令](troubleshooting.md#启动和配置)。

**下一步** — [使用 ChatGPT 或 OpenAI API 密钥登录](#原生登录)，也可[选用其他服务商](#使用-pi-模型)。登录后[试试只读任务](#连着问两个问题)。

## 离线安装

选择 Linux x64（glibc）或 Windows x64 对应的本地包。下文使用示例文件名，请换成实际路径。只有源码时，先[构建原生包](development.md)，需要 Pi 时继续[制作带 Pi 的包](../../polyact-cli/scripts/README.md#pi-models)。

| 选择 | 适用场景 | 安装要求 |
| --- | --- | --- |
| [原生包](#原生包) | 使用 ChatGPT、OpenAI API 或其他原生服务商 | Linux 用 `.tar.gz`，Windows 用 `.zip`。安装脚本需要 Python 3.9+，可离线运行 |
| [带 Pi 的本地 npm 包](#带-pi-的本地-npm-包) | 保留原生功能，同时可选 Claude、Gemini 等模型 | 对应平台的 `.tgz`、Node.js 22.19+、npm 和已下载的安装包 |

安装前核对来源。对收到的压缩包，从可信渠道取得对应文件的 SHA-256。若校验不一致，请停止安装。两种包都提供 `pa` 和 `polyact`，只需选择一种。下文的 PATH 设置只影响当前终端，新终端需在用户 PATH 中添加对应目录。

### 原生包

从仓库根目录运行，保留 `scripts/install` 下的配套文件。将 `HEX` 换成可信的 64 位十六进制校验值。自己从源码构建时，可省略校验参数。

**Linux**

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

没有 Python 时，可参考下节用 `sha256sum` 或 `Get-FileHash` 校验原生包，完整解压后从包根目录运行 `./bin/polyact` 或 `.\bin\polyact.exe`。保留辅助程序和清单的位置。在项目目录中使用时，将后文的 `pa` 换成程序的完整路径。

确认版本号后，继续[原生登录](#原生登录)。如需自定义安装位置、直接使用已解压的包或回退版本，请看[安装器说明](../../scripts/install/README.md)。

### 带 Pi 的本地 npm 包

在保存安装包的目录运行。先核对下面命令输出的 SHA-256，匹配后再执行安装。这里使用本地文件，避免误装同名的 npm 包。

| 系统 | 核对校验值 |
| --- | --- |
| Linux | `sha256sum ./polyact-pi.tgz` |
| Windows PowerShell | `Get-FileHash -Algorithm SHA256 .\polyact-pi.tgz` |

**Linux**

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

## 使用 Pi 模型

在启动终端通过密钥管理工具设置服务商要求的变量，例如 `GEMINI_API_KEY`。进入信任的项目目录，用账号有权访问的模型启动。

```sh
pa --model pi/google/gemini-2.5-flash
```

仅用 Gemini API 时可跳过原生登录，直接[试着提问](#连着问两个问题)。服务商可能收到项目指令、对话历史和工具结果。请先确认可以共享这些资料。其他模型、OpenRouter 登录和自定义接口见[模型配置](configuration.md#使用-pi-模型)。

## 原生登录

在自己的项目目录打开终端，执行第一条命令，在浏览器中完成登录后再检查状态。

```sh
pa login
pa login status
```

浏览器登录成功后会显示 `Logged in using ChatGPT`。本机没有浏览器时，可用 `pa login --device-auth` 在另一台设备上登录。如果想改用 API 密钥，可从已有的环境变量经标准输入传入。

- Bash — `printenv OPENAI_API_KEY | pa login --with-api-key`
- PowerShell — `$env:OPENAI_API_KEY | pa login --with-api-key`

如果使用访问令牌，在 Bash 运行 `printenv POLYACT_ACCESS_TOKEN | pa login --with-access-token`，在 PowerShell 运行 `$env:POLYACT_ACCESS_TOKEN | pa login --with-access-token`。用 `pa login status` 确认当前登录方式。

这里的 `OPENAI_API_KEY` 只是管道输入的来源。无人值守时，[`pa exec`](automation.md) 可直接读取 `POLYACT_API_KEY`。如果看到 `Not logged in`，先检查两次执行时的 `POLYACT_HOME` 是否一致。退出登录用 `pa logout`。

## 连着问两个问题

如果选择了原生登录，在信任的仓库中运行 `pa`。进入会话后，按提示确认项目信任和操作权限。在会话中输入第一个问题。

> 找到这个项目解析命令行参数的位置。遇到未知选项时，程序会怎么处理？请给出文件路径，保持代码不变。

默认的 **P** 模式下，`S1` 表示调度器第一次处理任务。如果它分派了工作，你可能会看到 `A #1`，表示第 1 个问题交给了线程 A。输入 `/threads`，选中线程后按 Enter 查看进度。按 **q** 回到主对话，线程会继续运行。等拿到答案后继续问。

> 哪个现有测试覆盖了这种情况？如果没有，参照已有风格给个测试方案。不要修改文件。

对照参数解析代码，看看它给出的测试或建议的断言是否合适。调度器可以让原线程继续，也可以新开线程查阅之前的结论。输入 `/exit` 退出，再在同一目录的终端执行 `pa resume --last`，就能重新看到这次对话。

## 从 Codex 或 pi 实验版迁移

- **Codex** — 可以保留原有安装。单独登录 PolyAct，再从 `~/.codex/config.toml` 中挑选需要的设置迁入 `~/.polyact/config.toml`。想先用熟悉的单会话模式（**S**），运行 `pa --no-scheduler`。恢复 PolyAct 会话时会沿用原来的模式。
- **pi 实验版** — 如果 `~/.polyact` 同时含有 `settings.json` 和 `models-store.json`，PolyAct 默认改用 `~/.polyact-cli`。旧的 `auth.json` 不兼容，请重新登录。
- **自定义位置** — 登录前将 `POLYACT_HOME` 指向已有的私有目录，可以覆盖上述两种默认位置。这里可能保存凭据、对话和命令输出。

## 更新与回滚

通过 npm 仓库安装时，用 `npm install -g @polyact/cli@latest` 更新，或指定已发布的完整版本号回退。再用 `pa --version` 核实。运行 `npm uninstall -g @polyact/cli` 卸载全局命令，个人配置和会话仍保存在 PolyAct 主目录中。

使用带 Pi 的本地 npm 包时，保留上一版安装包。升级或回退时，用目标版本重新校验并运行同一条 npm 安装命令，保持 `--prefix` 不变，再检查 `pa --version` 和 `pa pi list`。

使用原生包时，用新压缩包再次执行安装命令，保持安装目录一致。要切回上一个包，Linux 执行 `sh scripts/install/install.sh --rollback`，PowerShell 执行 `.\scripts\install\install.ps1 -Rollback`。旧版本可能无法读取新版会话记录。自定义路径和校验压缩包的方法见[安装器说明](../../scripts/install/README.md)。
