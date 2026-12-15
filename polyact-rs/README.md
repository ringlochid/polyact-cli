> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# PolyAct Rust workspace

Before building or testing from source, run `python prepare_source.py` once at the repository root with Python 3.11+. See [source preparation](../UPSTREAM.md#source-preparation).

See the [project overview](../README.md) for the current build status and upstream revision.

The CLI entry point is in [cli](cli/src/main.rs). The [core](core/src/) runs the agent loop.
The [terminal UI](tui/src/) connects through the [app server](app-server/README.md).
Start with `polyact-cli`, `polyact-core` and `polyact-tui`. See the development
guide for package builds, a request walkthrough and test commands
([English](../docs/en/development.md) · [简体中文](../docs/zh-CN/development.md)).
