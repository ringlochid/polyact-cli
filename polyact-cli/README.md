# PolyAct CLI

PolyAct is a terminal coding assistant. A scheduler coordinates agents with
separate contexts and a shared log. Start in a project directory, describe
a task, then follow the work or ask a follow-up in the same session.

[Source and guides](https://github.com/ringlochid/polyact-cli) · [Research](https://github.com/ringlochid/polyact-research)

## Install the release candidate

Use Node.js 22.19.0 or newer and npm. Keep optional dependencies enabled.
npm selects the native application for your machine and installs both
`pa` and `polyact`. The package includes ripgrep and the Pi model bridge.

```sh
npm install -g @polyact/cli@next
pa --version
pa
```

In rc.2, Ctrl+C or Esc during a running process opens a confirmation menu. The default keeps work running.

Sign in with ChatGPT when prompted. For other providers, run
`pa pi list` to see model IDs and supported API key environment variables.
Set the appropriate key locally and run `pa -m <model-id>`.
Keep credentials out of prompts and source control.

| Platform | Requirements |
| --- | --- |
| Windows x64 | MSVC runtime. This candidate is unsigned. |
| Linux x64 | glibc 2.39+, OpenSSL 3. The sandbox needs libcap.so.2 and unprivileged user namespaces. |

This build does not support macOS, ARM or musl Linux. If npm skipped the
native package, reinstall with `npm install -g --include=optional @polyact/cli@next`.
Use the same command to update. Remove with `npm uninstall -g @polyact/cli`.

## 简体中文

PolyAct 在终端中协调多个智能体。各智能体使用独立上下文，共享任务记录。
安装上方候选版后，在项目目录运行 `pa` 或 `polyact`，按提示登录 ChatGPT。
运行 `pa pi list` 可查看其他模型和所需的密钥环境变量。请在本机配置密钥。
本版支持 Windows x64 和使用 glibc 2.39 以上的 Linux x64，自带 `rg`。
请保留 npm 的可选依赖。

## License

PolyAct derives from OpenAI Codex and is distributed under Apache-2.0.
See LICENSE, NOTICE, pi/NOTICE and the platform package for third-party
licenses. Linux includes the corresponding bubblewrap source archive.
