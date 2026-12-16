[项目首页](../../README.zh-CN.md) · [English](../en/README.md)

# PolyAct 文档

可以先[安装 PolyAct，连续提两个相关问题](getting-started.md)，
也可以先看看[新线程如何接手之前的工作](introduction.md)。

## 在项目中使用

| 指南 | 你可以做什么 |
| --- | --- |
| [快速上手](getting-started.md) | 使用 npm 安装或校验离线安装包，选择服务商、迁移、更新或回退。 |
| [日常操作](usage.md) | 选择模式、查看线程、调整目标、恢复会话。 |
| [脚本与自动化](automation.md) | 使用 `pa exec`、跟踪事件、保存最终答复。 |
| [配置 PolyAct](configuration.md) | 选择模型、限制并发、设置权限、管理记忆。 |
| [扩展能力](extensions.md) | 用 `AGENTS.md` 约定项目规则，使用 Skills，连接 MCP 服务，配置插件和 Hooks。 |

## 命令与配置参考

在终端运行 `pa --help` 查看命令行帮助。在 PolyAct 会话中输入 `/` 查看可用命令。

| 使用场景 | 快速查阅 |
| --- | --- |
| 在终端里 | [命令行与子命令](cli.md) · [选项](cli.md#选项) · [MCP](cli.md#mcp) · [插件](cli.md#插件) |
| 在会话中 | [斜杠命令](interactive.md#命令索引) · [输入语法](interactive.md#输入消息) · [快捷键](interactive.md#默认快捷键) |
| 配置项目 | [配置文件与优先级](config-reference.md) · [环境变量](config-reference.md#环境变量) |
| 编辑 `config.toml` | [全部顶层键](config-keys.md) · [嵌套设置](config-keys.md#嵌套设置) · [功能状态](config-keys.md#功能状态) |
| 遇到问题 | [故障排查](troubleshooting.md) · [诊断命令](cli.md#诊断) |

## 了解原理与参与开发

- [项目介绍](introduction.md)讲解调度器、线程和共享日志如何协作。
- [实验研究](research.md)介绍 pi 研究实现，提供会话回放、实验结果、成本分析和[论文引用](research.md#论文与引用)。
- [开发指南](development.md)介绍如何构建 Rust CLI、追踪一次请求、运行测试并提出改动。
