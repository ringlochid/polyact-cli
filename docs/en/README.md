[Project home](../../README.md) · [简体中文](../zh-CN/README.md)

# PolyAct documentation

[Install PolyAct and try two related requests](getting-started.md), or
[see how a new thread picks up earlier work](introduction.md).

## Work in a project

| Guide | What you can do |
| --- | --- |
| [Get started](getting-started.md) | Install from npm or verify an offline package, choose a provider, migrate, update or roll back. |
| [Work in a session](usage.md) | Choose a mode, inspect a thread, change a goal or resume work. |
| [Run a script](automation.md) | Use `pa exec`, follow events and save the final answer. |
| [Configure PolyAct](configuration.md) | Choose models, limit parallel work, set permissions and manage memory. |
| [Extend PolyAct](extensions.md) | Set project rules in `AGENTS.md`, use Skills, connect MCP servers and configure plugins and hooks. |

## Command and configuration reference

In a terminal, run `pa --help`. Inside PolyAct, type `/` to see available commands.

| Where you are | What to look up |
| --- | --- |
| Terminal | [CLI commands and subcommands](cli.md) · [Options](cli.md#options) · [MCP](cli.md#mcp) · [Plugins](cli.md#plugins) |
| In a session | [Slash commands](interactive.md#command-index) · [Message syntax](interactive.md#compose-a-message) · [Keyboard shortcuts](interactive.md#default-shortcuts) |
| Setting up a project | [Files and priority](config-reference.md) · [Environment variables](config-reference.md#environment-variables) |
| Editing `config.toml` | [All top-level keys](config-keys.md) · [Nested settings](config-keys.md#nested-settings) · [Feature stages](config-keys.md#feature-stages) |
| Something went wrong | [Troubleshooting](troubleshooting.md) · [Diagnostic commands](cli.md#diagnostics) |

## Understand or contribute

- [Introduction](introduction.md) explains how the scheduler, threads and shared log work together.
- [Research](research.md) covers the pi research implementation, a session walkthrough, results, costs and the [paper citation](research.md#paper-and-sources).
- [Development](development.md) shows how to build the Rust CLI, trace a request, run tests and propose a change.
