[文档首页](README.md) · [English](../en/development.md)

# 开发 PolyAct

从源码构建或测试前，请在仓库根目录用 Python 3.11+ 运行一次 `python prepare_source.py`。详见[源码准备说明](../../UPSTREAM.md#source-preparation)。

## 构建本地命令行安装包

准备好 Git、Python 3.11 或更高版本、rustup 和本机 C/C++ 工具链，在仓库根目录运行命令。[Rust 工作区](../../polyact-rs/rust-toolchain.toml)固定使用 Rust 1.99.1。首次构建需要联网获取依赖、版本匹配的 V8 二进制文件和绑定，以及 ripgrep。

**使用 glibc 的 Linux** — 为[编译 bubblewrap](../../polyact-rs/bwrap/build.rs) 安装 `pkg-config` 和 libcap 开发文件（Debian/Ubuntu 上为 `libcap-dev`）。构建脚本在 Linux 上默认选择 musl，请显式指定本机的 GNU 目标。ARM64 机器将 `x86_64-unknown-linux-gnu` 换成 `aarch64-unknown-linux-gnu`。

```sh
python3 scripts/build_polyact_package.py --target x86_64-unknown-linux-gnu --package-dir ./dist/polyact --archive-output ./dist/polyact.tar.gz
```

**Windows PowerShell** — 使用 MSVC 版 Rust 工具链、Visual Studio C++ 生成工具和 Windows SDK。

```powershell
python scripts/build_polyact_package.py --package-dir .\dist\polyact --archive-output .\dist\polyact.zip
```

检查是否生成了 `dist/polyact/polyact-package.json`，以及与 `polyact` 目录同级的压缩包。接着[安装压缩包并试用](getting-started.md#原生包)。保留清单、可执行文件和辅助程序的相对位置。再次构建时可换用新的输出路径，确认要替换已有构建产物时才加 `--force`。使用预编译文件见[打包脚本说明](../../scripts/polyact_package/README.md)，通过 npm 本地安装见[可选的私有 npm 包](../../polyact-cli/scripts/README.md)。

要在不替换现有安装的情况下试用构建产物，Linux 运行 `./dist/polyact/bin/polyact --version`，PowerShell 运行 `.\dist\polyact\bin\polyact.exe --version`。将参数改成 `--help` 即可查看命令。需要隔离配置和历史记录时，先在当前终端将 `POLYACT_HOME` 指向已有的私有空目录，再登录。

## 跟踪一次请求

| 想弄清的问题 | 代码入口 |
| --- | --- |
| 如何选择模式？ | [命令行入口](../../polyact-rs/cli/src/main.rs)处理交互式会话和[非交互式任务](../../polyact-rs/exec/src/lib.rs)的分发。 |
| 谁来推进任务？ | [driver](../../polyact-rs/core/src/polyact/driver.rs) 运行调度器和工作线程，[engine](../../polyact-rs/core/src/polyact/engine.rs) 协调状态变更。 |
| 如何派发问题？ | [wake](../../polyact-rs/core/src/polyact/wake.rs) 校验派工和决策，[state](../../polyact-rs/core/src/polyact/state.rs) 在调度器回合提交时应用它们。 |
| 线程能看到什么？ | [context](../../polyact-rs/core/src/polyact/context.rs) 保留线程历史，[mounts](../../polyact-rs/core/src/polyact/mounts.rs) 记录每位读取者已读到哪里。 |
| 如何缩短历史？ | [render](../../polyact-rs/core/src/polyact/render.rs) 准备模型输入，[日志摘要](../../polyact-rs/core/src/polyact/render/summary.rs)会在摘要旁保留近期用户原话。 |
| 重启后能恢复什么？ | [store](../../polyact-rs/core/src/polyact/store.rs) 将已处理的事件和产生的结果一同写入[日志](../../polyact-rs/core/src/polyact/journal.rs)。 |
| 改动写到哪里？ | [workspace](../../polyact-rs/core/src/polyact/workspace.rs) 管理 Git 工作树，[相关测试](../../polyact-rs/core/src/polyact/workspace/tests.rs)覆盖分支复用和被忽略的文件。 |
| 终端如何展示？ | 从[应用服务器](../../polyact-rs/app-server/README.md)继续追踪到[终端界面](../../polyact-rs/tui/src/)。 |

如果线程的新工作树需要某个被 Git 忽略的测试文件，在仓库根目录的 `.worktreeinclude`
里写入相对于仓库根目录的具体路径，每行一个文件。
[复制时](../../polyact-rs/core/src/polyact/workspace/include.rs)会检查文件是否被 Git 忽略。
不要写入密钥文件、通配符或符号链接。

## 验证改动

在仓库根目录运行 `just` 命令。Windows 上需要 PowerShell 7（`pwsh`）。按改动范围选择检查项。

| 改动范围 | 检查方法 |
| --- | --- |
| 调度或历史记录 | `just test -p polyact-core` 使用 cargo-nextest。缺少时用 `cargo install --locked cargo-nextest` 安装。 |
| 命令行或终端界面 | 运行 `just test -p polyact-cli` 或 `just test -p polyact-tui`，再用本地安装包试用受影响的模式。 |
| 配置结构 | 运行 `just write-config-schema`，对照新的默认值检查[配置定义](../../polyact-rs/core/config.schema.json)的变化。 |
| 打包或安装 | `python -m unittest discover -s scripts/install` 使用临时文件测试。Linux 上用 `python3`，可选的 npm 包测试需要安装 npm。 |
| 格式 | `just fmt-check` 通过 rustfmt、Just、DotSlash 和 uv 检查源码。另行核对 Markdown 链接和示例。 |

## 提交改动

说明用户遇到的问题和最短复现步骤，尽量补上回归测试。涉及调度的改动还应检查追问和恢复会话后的行为。同步更新中英文指南，注明验证平台、运行过的命令和跳过的检查。分享示例和日志前移除凭据和私有会话数据。
