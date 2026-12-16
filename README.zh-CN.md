<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/polyact-wordmark-dark.svg">
    <img src="docs/assets/polyact-wordmark-light.svg" alt="PolyAct" width="300">
  </picture>
</h1>
<p align="center"><strong>同一场对话，每个 Agent 有独立的上下文，所有 Agent 共享一份工作日志。</strong></p>

<p align="center">
  <a href="README.md">English</a> ·
  <a href="docs/zh-CN/getting-started.md">快速上手</a> ·
  <a href="docs/zh-CN/README.md">文档</a> ·
  <a href="https://ringlochid.github.io/polyact-research/polyact_stepper.html">交互回放</a> ·
  <a href="https://ringlochid.github.io/polyact-research/blog/">博客</a> ·
  <a href="https://doi.org/10.5281/zenodo.25140842">论文</a>
</p>

**PolyAct 是一款终端编程助手。** 你可以让它配置 CI，同时审查两个 PR。工作还在进行，你追问「CI 里真要启动浏览器吗？」
负责审查的线程已经发现，单元测试漏掉了两个在 Chrome 里才暴露的问题。
**你可以在原对话里用上这条发现，省去切换窗口、复制日志的麻烦。**

```sh
npm install -g @polyact/cli
```

![PolyAct 将 CI 分给线程 A，两个 PR 分别交给 B 和 C。用户追问是否需要浏览器测试，调度器结合 PR 8 的审查结果作答。](docs/assets/polyact-parallel-zh-CN.png)

*同一场会话中的三个线程。根据真实终端记录重新排版，已隐去身份信息。*

## 快速上手

[npm 包](https://www.npmjs.com/package/@polyact/cli)包含原生 CLI、ripgrep 和 Pi 模型桥接程序。
需要 Node.js 22.19+ 和 npm，支持 **Windows x64** 和 **Linux x64**（glibc 2.39+、OpenSSL 3）。
查看 [0.177.5 发行说明](RELEASE-NOTES.md)。沙箱要求、离线安装和升级方法见[安装指南](docs/zh-CN/getting-started.md)。

从源码构建或测试前，请在仓库根目录用 Python 3.11+ 运行一次 `python prepare_source.py`。详见[源码准备说明](UPSTREAM.md#source-preparation)。

0.177.5 增加 squash 合并后的工作树回收、MCP 响应大小限制和运行时 Ctrl+C 确认。
安装后可用 `pa --version` 确认是否已更新，详见[版本差异](UPSTREAM.md#changes-since-the-npm-candidate)。

安装后进入你信任的项目目录。使用 ChatGPT 时，在终端执行以下命令。

```sh
pa --version
pa login
pa
```

`pa` 和 `polyact` 启动同一个程序。使用其他服务商时，先用 `pa pi list` 查看模型 ID 和密钥变量名，再[选择模型](docs/zh-CN/configuration.md#使用-pi-模型)。
请检查操作权限，并确认哪些项目资料可以发给服务商。

可以先请它查一个熟悉的仓库。

> 找出这个项目在哪里解析配置，检查示例里的字段和代码是否一致。列出文件位置，先别改代码。

输入 `/threads` 查看线程工作，按 `q` 返回。工作还在进行时也能追问。

> 如果移除旧字段，哪些测试会失败？先给我看依据，暂时不修改。

用 `/diff` 查看文件改动。退出后，在同一目录执行 `pa resume --last` 继续上次的工作。
简单问题也可以用 `pa --no-scheduler` 开启单会话模式，减少协调开销。

## 多个线程如何接力？

一次会话可以包含多个**线程**。每个线程独立运行 Agent 循环，读取代码、调用工具、检查结果。
**调度器**专注于分派工作和审阅回答。互不依赖的任务可以并行，需要前一步结果的任务可以等它完成。

![论文图 2。用户消息唤醒调度器，线程从共享日志读取背景并回答问题，调度器审阅后决定下一步。](docs/assets/overview.png)

*论文图 2 展示了研究原型中的一次派工。顺着编号 1 到 6，可以看到一条消息如何变成答复。*

**共享日志**保留用户消息和经过审阅的问答。新线程可以先读结论，再按需展开某一步的执行记录。
例如，负责 CI 的线程可以回查 PR 审查中失败的浏览器测试，无须把整份审查记录放进上下文。
[对比三种上下文组织方式](docs/zh-CN/introduction.md)

## 实验中，哪些任务受益？

下面的数据来自**基于 pi 的研究原型**，当前 Rust CLI 的表现需另行测量。
每组对比使用相同的模型、工具和 60k token 上下文窗口，每题每种结构各跑一次。
表中列出做对的题数。最后两列是 PolyAct 相对单个 Agent 的成本和总耗时，成本按 API 标价估算。

| 任务与投递方式 | 单个 Agent | 加子 Agent 工具 | PolyAct | 成本 | 耗时 |
| --- | ---: | ---: | ---: | ---: | ---: |
| SWE-bench Pro，每次给 10 题 | 78/240 | 89/240 | **206/240** | 6.57× | 2.38× |
| SWE-bench Pro，每隔 30 秒给一题，每场 40 题 | 196/240 | 200/240 | **206/240** | 2.07× | 0.21× |
| 作者设计的 7 场有依赖任务 | 22/70 | 38/70 | **49/70** | 1.30× | 0.67× |
| SWE-Atlas QnA，共 7 场，每场一次给出全部题目 | 13/66 | 29/66 | **34/66** | 2.65× | 0.54× |

前两行用的是同一批题。一次给出多题时，PolyAct 做对了更多题，也花了更多时间和费用。
逐题发来时，解题数差距变小，耗时明显缩短。
在 SWE-Atlas QnA 上，PolyAct 比单个 Agent 多做对 21 题，耗时为其 54%，成本为其 2.65 倍。

<details>
<summary>只在开头说一次的要求，后面还会遵守吗？</summary>

在另一组 SWE-Atlas QnA 实验中，用户只在第一条消息里规定了开头、结尾和标题格式。
逐题发来时，PolyAct 的 67 个回答都满足了三项要求。
单个 Agent 分别有 35、29、54 个回答满足对应要求。一次发完所有题时，两者都全部遵守。

![论文图 4。上排比较任务数量和窗口大小的影响，下排比较会话前后半段遵循三项要求的比例。](docs/assets/long_sessions.png)

</details>

[查看实验方法、模型、置信区间与局限](docs/zh-CN/research.md) · [论文引用](docs/zh-CN/research.md#论文与引用)

[实验代码](https://github.com/ringlochid/polyact-research) · [数据集](https://huggingface.co/datasets/ringlochid/polyact-run-metrics) · [HF Space](https://huggingface.co/spaces/ringlochid/polyact)

## 文档导航

| 我想做什么 | 从这里开始 |
| --- | --- |
| 管理会话、跟踪线程、调整目标 | [日常使用](docs/zh-CN/usage.md) · [会话命令与快捷键](docs/zh-CN/interactive.md) |
| 在脚本里运行任务，保存结果 | [自动化](docs/zh-CN/automation.md) · [CLI 命令与选项](docs/zh-CN/cli.md) |
| 选择模型、设置权限和并发数 | [配置指南](docs/zh-CN/configuration.md) · [环境变量](docs/zh-CN/config-reference.md#环境变量) · [配置键索引](docs/zh-CN/config-keys.md) |
| 添加项目规则、Skills 和 MCP 工具 | [扩展 PolyAct](docs/zh-CN/extensions.md) |
| 排查故障或参与开发 | [故障排查](docs/zh-CN/troubleshooting.md) · [开发指南](docs/zh-CN/development.md) |

## 上游与许可

PolyAct 基于 [OpenAI Codex CLI](https://github.com/openai/codex) 开发。
[文件声明清单](SOURCE-NOTICES.tsv)列出了修改过的文件及对应的上游路径。
npm 启动器通过 [Pi](https://github.com/earendil-works/pi) 提供更多模型选择。
详见 [Apache 2.0 许可证](LICENSE)、[NOTICE](NOTICE) 和[上游修改清单与组件声明](UPSTREAM.md)。
PolyAct 是独立项目，与 OpenAI 无隶属关系，也未获其背书。
