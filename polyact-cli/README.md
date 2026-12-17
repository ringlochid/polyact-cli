# PolyAct CLI

PolyAct is a terminal coding assistant. A scheduler coordinates agents with
separate contexts and a shared log. Start in a project directory, describe
a task, then follow the work or ask a follow-up in the same session.

[Quickstart](https://polyact.ringlochid.me/docs/getting-started/) · [Source](https://github.com/ringlochid/polyact-cli) · [Research](https://github.com/ringlochid/polyact-research)

## Install PolyAct

Use Node.js 22.19.0 or newer and npm. Keep optional dependencies enabled.
npm selects the native application for your machine and installs both
`pa` and `polyact`. The package includes ripgrep and the Pi model bridge.

```sh
npm install -g @polyact/cli
pa --version
pa
```

In the main prompt, pressing Ctrl+C or Esc during a running scheduler turn opens a confirmation menu. The default keeps work running.

Sign in with ChatGPT when prompted. For other providers, run
`pa pi list` to see model IDs and supported API key environment variables.
Set the appropriate key locally and run `pa -m <model-id>`.
Keep credentials out of prompts and source control.

| Platform | Requirements |
| --- | --- |
| Windows x64 / ARM64 | Native MSVC build. The Windows executables are unsigned. |
| macOS Intel / Apple silicon | Use a native Node.js installation for your Mac. |
| Linux x64 / ARM64 | Static musl build. The sandbox needs unprivileged user namespaces. |

If npm skipped the
native package, reinstall with `npm install -g --include=optional @polyact/cli`.
Use the same command to update. Remove with `npm uninstall -g @polyact/cli`.

## 简体中文

PolyAct 在终端中协调多个智能体。各智能体使用独立上下文，共享任务记录。
按上方说明安装后，在项目目录运行 `pa` 或 `polyact`，按提示登录 ChatGPT。
运行 `pa pi list` 可查看其他模型和所需的密钥环境变量。请在本机配置密钥。
本版支持 Windows、macOS 和 Linux 的 x64 与 ARM64 架构，自带 `rg`。
请保留 npm 的可选依赖。

## License

PolyAct derives from OpenAI Codex and is distributed under Apache-2.0.
See LICENSE, NOTICE, pi/NOTICE and the platform package for third-party
licenses. Linux includes the corresponding bubblewrap source archive.
