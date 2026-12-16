> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

<h1 align="center">
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="docs/assets/polyact-wordmark-dark.svg">
    <img src="docs/assets/polyact-wordmark-light.svg" alt="PolyAct" width="300">
  </picture>
</h1>
<p align="center"><strong>One conversation. Each agent has its own context. All share a log.</strong></p>

<p align="center">
  <a href="README.zh-CN.md">简体中文</a> ·
  <a href="docs/en/getting-started.md">Quickstart</a> ·
  <a href="docs/en/README.md">Docs</a> ·
  <a href="https://ringlochid.github.io/polyact-research/polyact_stepper.html">Replay</a> ·
  <a href="https://ringlochid.github.io/polyact-research/blog/">Blog</a> ·
  <a href="https://doi.org/10.5281/zenodo.25140842">Paper</a>
</p>

**PolyAct is a terminal coding assistant.** Ask it to set up CI and review two pull requests. While work continues,
ask whether CI really needs a browser. The thread reviewing one PR has
already found two regressions that only showed up in Chrome.
**You can use that finding without switching chats or copying logs.**

```sh
npm install -g @polyact/cli
```

![PolyAct assigns CI to thread A and pull requests to B and C. A follow-up about browser tests draws on the review of PR 8.](docs/assets/polyact-parallel-en.png)

*One session, three threads. Translated and reformatted from a recorded terminal session. Identifying details have been removed.*

## Quickstart

The [npm package](https://www.npmjs.com/package/@polyact/cli) includes the native
CLI, ripgrep and the Pi model bridge. Use Node.js 22.19+ and npm on **Windows x64**
or **Linux x64** with glibc 2.39+ and OpenSSL 3. Read the [0.177.5 release notes](RELEASE-NOTES.md) or the
[installation guide](docs/en/getting-started.md) for sandbox requirements,
offline packages and updates.

Before building or testing from source, run `python prepare_source.py` once at the repository root with Python 3.11+. See [source preparation](UPSTREAM.md#source-preparation).

The [changes in 0.177.5](UPSTREAM.md#changes-since-the-npm-candidate)
include squash-aware cleanup, MCP response limits and confirmation for Ctrl+C during a running process.
Run `pa --version` after installing to check which build your shell starts.

After installing, open a trusted project directory. Run these commands to sign in with ChatGPT and start a session.

```sh
pa --version
pa login
pa
```

`pa` and `polyact` launch the same app. To use a different provider, run
`pa pi list` for model IDs and key names, then [choose a model](docs/en/configuration.md#use-a-pi-model).
Review the permission prompts and check what you can share with the provider.

Try an investigation in a repository you know.

> Find where this project parses configuration. Compare the examples with
> the accepted fields. Cite the files and leave the code unchanged.

Open `/threads` to inspect a worker and press `q` to return. You can follow up
while work continues.

> Which tests would fail if we removed the old field? Show the evidence
> before changing anything.

Use `/diff` to review edits. After you exit, run `pa resume --last` in the same
directory to continue. For small tasks, `pa --no-scheduler` starts a single
conversation with less coordination overhead.

## How do threads pick up each other’s work?

A session can have several **threads**. Each runs its own agent loop, reading
code, calling tools and checking results. The **scheduler** assigns work and
reviews answers. Independent checks can run in parallel. A task that needs
another task’s result can wait for it.

![Figure 2. A user message wakes the scheduler. A thread starts from the shared log and answers a question. The scheduler reviews the answer and decides what to do next.](docs/assets/overview.png)

*Figure 2 from the paper. Follow steps 1–6 to trace a message through the research prototype.*

The **shared log** holds user messages and reviewed questions and answers.
A new thread can start with the findings and look up specific steps later.
For example, the CI thread can inspect the browser test that failed during
the PR review without loading the entire review transcript.
[Compare three ways to organise context](docs/en/introduction.md).

## Where did it help in experiments?

These results come from the **pi research prototype**. Performance of the
current Rust CLI needs separate measurement. Each comparison used the same
model, tools and 60k-token window per context, with one run per task per setup.
The table shows tasks solved. Cost at API list prices and elapsed time are
PolyAct’s as multiples of the single agent’s.

| Tasks and delivery | Single agent | With subagent tool | PolyAct | Cost | Time |
| --- | ---: | ---: | ---: | ---: | ---: |
| SWE-bench Pro, 10 tasks per message | 78/240 | 89/240 | **206/240** | 6.57× | 2.38× |
| SWE-bench Pro, 40 per session, 30 seconds apart | 196/240 | 200/240 | **206/240** | 2.07× | 0.21× |
| Seven hand-written sessions with dependencies | 22/70 | 38/70 | **49/70** | 1.30× | 0.67× |
| SWE-Atlas QnA, 7 sessions, all tasks per session in one message | 13/66 | 29/66 | **34/66** | 2.65× | 0.54× |

The first two rows use the same tasks. With ten at once, PolyAct solved more
and spent more time and money. With tasks arriving one by one, the gap in
tasks solved narrowed and elapsed time fell. On SWE-Atlas QnA, PolyAct
solved 21 more tasks than the single agent in 54% of the time at 2.65 times the cost.

<details>
<summary>Did instructions given only at the start still hold later?</summary>

In a separate SWE-Atlas QnA experiment, the first message set three rules for
the opening line, closing line and headings. With tasks arriving one by one,
PolyAct followed all three in all 67 answers. The single agent followed them
in 35, 29 and 54 answers respectively. With tasks delivered together, both
followed all three every time.

![Figure 4. The top row compares task counts and context windows. The bottom row shows adherence to the three instructions in each half of a session.](docs/assets/long_sessions.png)

</details>

[Methods, models, confidence intervals and limitations](docs/en/research.md) · [Paper citation](docs/en/research.md#paper-and-sources)

[Experiment code](https://github.com/ringlochid/polyact-research) · [Dataset](https://huggingface.co/datasets/ringlochid/polyact-run-metrics) · [HF Space](https://huggingface.co/spaces/ringlochid/polyact)

## Documentation

| I want to… | Start here |
| --- | --- |
| Manage sessions, follow threads and adjust goals | [Daily use](docs/en/usage.md) · [Session commands and shortcuts](docs/en/interactive.md) |
| Run tasks in scripts and save results | [Automation](docs/en/automation.md) · [CLI commands and options](docs/en/cli.md) |
| Choose models, permissions and concurrency | [Configuration](docs/en/configuration.md) · [Environment variables](docs/en/config-reference.md#environment-variables) · [Key index](docs/en/config-keys.md) |
| Add project rules, Skills and MCP tools | [Extensions](docs/en/extensions.md) |
| Diagnose problems or contribute code | [Troubleshooting](docs/en/troubleshooting.md) · [Development](docs/en/development.md) |

## Upstream and licence

PolyAct builds on [OpenAI Codex CLI](https://github.com/openai/codex).
The [source inventory](SOURCE-NOTICES.tsv) identifies modified files and their upstream paths.
The npm launcher also uses [Pi](https://github.com/earendil-works/pi) for additional model providers.
See the [Apache 2.0 licence](LICENSE), [NOTICE](NOTICE) and [upstream changes and component notices](UPSTREAM.md).
PolyAct is not affiliated with or endorsed by OpenAI.
