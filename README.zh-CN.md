<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/polyact-wordmark-dark.svg">
    <img src="docs/assets/polyact-wordmark-light.svg" alt="PolyAct" width="300">
  </picture>
</h1>

<p align="center">一个能并行处理多项任务的编程智能体。</p>

<p align="center">
  <a href="https://www.npmjs.com/package/@polyact/cli"><img src="https://img.shields.io/npm/v/@polyact/cli/latest?style=flat-square&amp;label=npm&amp;color=1677bd&amp;logo=npm&amp;logoColor=white" alt="npm @polyact/cli"></a>
  <a href="https://github.com/ringlochid/polyact-cli/releases/tag/v0.177.6"><img src="https://img.shields.io/badge/release-v0.177.6-18805c?style=flat-square&amp;logo=github&amp;logoColor=white" alt="GitHub Release v0.177.6"></a>
</p>

<p align="center">
  <a href="https://ringlochid.me/posts/how-should-agents-share-context/"><img src="https://img.shields.io/badge/Blog-0F766E?style=flat-square&amp;logo=rss&amp;logoColor=white" alt="博客"></a>
  <a href="https://huggingface.co/spaces/ringlochid/polyact"><img src="https://img.shields.io/badge/HF%20Space-39465D?style=flat-square&amp;logo=huggingface&amp;logoColor=FFD21E" alt="HF Space"></a>
  <a href="https://huggingface.co/datasets/ringlochid/polyact-run-metrics"><img src="https://img.shields.io/badge/HF%20Dataset-334155?style=flat-square&amp;logo=huggingface&amp;logoColor=FFD21E" alt="HF Dataset"></a>
  <a href="https://doi.org/10.5281/zenodo.25140842"><img src="https://img.shields.io/badge/Paper-345B9A?style=flat-square&amp;logo=zenodo&amp;logoColor=white" alt="论文"></a>
  <a href="https://github.com/ringlochid/polyact-research"><img src="https://img.shields.io/badge/Research%20repository-24292F?style=flat-square&amp;logo=github&amp;logoColor=white" alt="实验仓库"></a>
</p>

<p align="center">
  <a href="README.md">English</a> | <strong>简体中文</strong>
</p>

<p align="center">
  <img src="docs/assets/polyact-parallel-zh-CN.png" alt="PolyAct 将 CI 分给线程 A，两个 PR 分别交给 B 和 C。用户追问是否需要浏览器测试，调度器结合 PR 8 的审查结果作答。">
</p>

## 快速上手

**Linux / macOS**

```sh
curl -fsSL https://raw.githubusercontent.com/ringlochid/polyact-cli/main/install.sh | sh
```

**Windows · PowerShell**

```powershell
irm https://raw.githubusercontent.com/ringlochid/polyact-cli/main/install.ps1 | iex
```

**npm**

```sh
npm install -g @polyact/cli
```

**登录并启动**

```sh
pa login
pa
```

## 文档导航

| 我想做什么 | 从这里开始 |
| --- | --- |
| 管理会话、跟踪线程、调整目标 | [日常使用](docs/zh-CN/usage.md) · [会话命令与快捷键](docs/zh-CN/interactive.md) |
| 在脚本里运行任务，保存结果 | [自动化](docs/zh-CN/automation.md) · [CLI 命令与选项](docs/zh-CN/cli.md) |
| 选择模型、设置权限和并发数 | [配置指南](docs/zh-CN/configuration.md) · [环境变量](docs/zh-CN/config-reference.md#环境变量) · [配置键索引](docs/zh-CN/config-keys.md) |
| 添加项目规则、Skills 和 MCP 工具 | [扩展 PolyAct](docs/zh-CN/extensions.md) |
| 排查故障或参与开发 | [故障排查](docs/zh-CN/troubleshooting.md) · [开发指南](docs/zh-CN/development.md) |

## 多个线程如何接力？

线程共享一份日志，按需查阅细节。调度器负责任务分配和结果审核。

![论文图 2。用户消息唤醒调度器，线程从共享日志读取背景并回答问题，调度器审阅后决定下一步。](docs/assets/overview.png)

[Paper](https://doi.org/10.5281/zenodo.25140842) · [Stepper](https://ringlochid.me/polyact-research/polyact_stepper.html)

## 实验中，哪些任务受益？

| 任务与发送方式 | Single | +Subagent | PolyAct | 成本 | 耗时 |
| --- | ---: | ---: | ---: | ---: | ---: |
| SWE-bench Pro，10 题，整组发 | 78/240 | 89/240 | **206/240** | 6.57× | 2.38× |
| SWE-bench Pro，40 题，逐题发 | 196/240 | 200/240 | **206/240** | 2.07× | 0.21× |
| 7 场有依赖关系的会话，整组发 | 22/70 | 38/70 | **49/70** | 1.30× | 0.67× |
| SWE-Atlas Codebase QnA，7 场会话，整组发 | 13/66 | 29/66 | **34/66** | 2.65× | 0.54× |

## 上游与许可

PolyAct 基于 [OpenAI Codex CLI](https://github.com/openai/codex) 开发。
[文件声明清单](SOURCE-NOTICES.tsv)列出了修改过的文件及对应的上游路径。
npm 启动器通过 [Pi](https://github.com/earendil-works/pi) 提供更多模型选择。
详见 [Apache 2.0 许可证](LICENSE)、[NOTICE](NOTICE) 和[上游修改清单与组件声明](UPSTREAM.md)。
PolyAct 是独立项目，与 OpenAI 无隶属关系，也未获其背书。
