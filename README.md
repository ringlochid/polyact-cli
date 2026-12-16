<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/polyact-wordmark-dark.svg">
    <img src="docs/assets/polyact-wordmark-light.svg" alt="PolyAct" width="300">
  </picture>
</h1>

<p align="center">A coding agent that works on multiple tasks in parallel.</p>

<p align="center">
  <a href="https://www.npmjs.com/package/@polyact/cli"><img src="https://img.shields.io/npm/v/@polyact/cli/latest?style=flat-square&amp;label=npm&amp;color=1677bd&amp;logo=npm&amp;logoColor=white" alt="npm @polyact/cli"></a>
  <a href="https://github.com/ringlochid/polyact-cli/releases/tag/v0.177.5"><img src="https://img.shields.io/badge/release-v0.177.5-18805c?style=flat-square&amp;logo=github&amp;logoColor=white" alt="GitHub Release v0.177.5"></a>
</p>

<p align="center">
  <a href="https://ringlochid.me/posts/how-should-agents-share-context/"><img src="https://img.shields.io/badge/Blog-0F766E?style=flat-square&amp;logo=rss&amp;logoColor=white" alt="Blog"></a>
  <a href="https://huggingface.co/spaces/ringlochid/polyact"><img src="https://img.shields.io/badge/HF%20Space-39465D?style=flat-square&amp;logo=huggingface&amp;logoColor=FFD21E" alt="HF Space"></a>
  <a href="https://huggingface.co/datasets/ringlochid/polyact-run-metrics"><img src="https://img.shields.io/badge/HF%20Dataset-334155?style=flat-square&amp;logo=huggingface&amp;logoColor=FFD21E" alt="HF Dataset"></a>
  <a href="https://doi.org/10.5281/zenodo.25140842"><img src="https://img.shields.io/badge/Paper-345B9A?style=flat-square&amp;logo=zenodo&amp;logoColor=white" alt="Paper"></a>
  <a href="https://github.com/ringlochid/polyact-research"><img src="https://img.shields.io/badge/Research%20repository-24292F?style=flat-square&amp;logo=github&amp;logoColor=white" alt="Research repository"></a>
</p>

<p align="center">
  <strong>English</strong> | <a href="README.zh-CN.md">简体中文</a>
</p>

<p align="center">
  <img src="docs/assets/polyact-parallel-en.png" alt="PolyAct assigns CI to thread A and pull requests to B and C. A follow-up about browser tests draws on the review of PR 8.">
</p>

## Quickstart

**Linux x64**

```sh
curl -fsSL https://raw.githubusercontent.com/ringlochid/polyact-cli/main/install.sh | sh
```

**Windows x64 · PowerShell**

```powershell
irm https://raw.githubusercontent.com/ringlochid/polyact-cli/main/install.ps1 | iex
```

**npm**

```sh
npm install -g @polyact/cli
```

**Sign in and start**

```sh
pa login
pa
```

## Documentation

| I want to… | Start here |
| --- | --- |
| Manage sessions, follow threads and adjust goals | [Daily use](docs/en/usage.md) · [Session commands and shortcuts](docs/en/interactive.md) |
| Run tasks in scripts and save results | [Automation](docs/en/automation.md) · [CLI commands and options](docs/en/cli.md) |
| Choose models, permissions and concurrency | [Configuration](docs/en/configuration.md) · [Environment variables](docs/en/config-reference.md#environment-variables) · [Key index](docs/en/config-keys.md) |
| Add project rules, Skills and MCP tools | [Extensions](docs/en/extensions.md) |
| Diagnose problems or contribute code | [Troubleshooting](docs/en/troubleshooting.md) · [Development](docs/en/development.md) |

## How do threads pick up each other’s work?

Threads share a log and read details on demand. The scheduler assigns work and reviews results.

![Figure 2. A user message wakes the scheduler. A thread starts from the shared log and answers a question. The scheduler reviews the answer and decides what to do next.](docs/assets/overview.png)

[Paper](https://doi.org/10.5281/zenodo.25140842) · [Stepper](https://ringlochid.me/polyact-research/polyact_stepper.html)

## Where did it help in experiments?

| Tasks and delivery | Single | +Subagent | PolyAct | Cost | Time |
| --- | ---: | ---: | ---: | ---: | ---: |
| SWE-bench Pro, 10 tasks, together | 78/240 | 89/240 | **206/240** | 6.57× | 2.38× |
| SWE-bench Pro, 40 tasks, one-by-one | 196/240 | 200/240 | **206/240** | 2.07× | 0.21× |
| 7 sessions with dependencies, together | 22/70 | 38/70 | **49/70** | 1.30× | 0.67× |
| SWE-Atlas Codebase QnA, 7 sessions, together | 13/66 | 29/66 | **34/66** | 2.65× | 0.54× |

## Upstream and licence

> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

PolyAct builds on [OpenAI Codex CLI](https://github.com/openai/codex).
The [source inventory](SOURCE-NOTICES.tsv) identifies modified files and their upstream paths.
The npm launcher also uses [Pi](https://github.com/earendil-works/pi) for additional model providers.
See the [Apache 2.0 licence](LICENSE), [NOTICE](NOTICE) and [upstream changes and component notices](UPSTREAM.md).
PolyAct is not affiliated with or endorsed by OpenAI.
