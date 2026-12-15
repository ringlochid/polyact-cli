[Documentation](README.md) · [简体中文](../zh-CN/extensions.md)

# Extend PolyAct

Suppose your team triages issues. Put the standing rule in `AGENTS.md`, the triage procedure in a skill and the connection to your tracker in MCP. You can test the first two with pasted issue text before connecting a service.

## Set a project rule

Run `/init` to draft instructions or add a line to the repository's `AGENTS.md`.

> When summarizing an issue, label unverified claims and never post a comment without approval.

In a trusted repository, PolyAct reads project instructions from the root down to the working directory. Each directory contributes at most one file, preferring `AGENTS.override.md` over `AGENTS.md`, then configured fallback names. By default it looks for `.git` to find the root. Without a marker it checks just the working directory. The project budget is 32 KiB by default.

For personal guidance, use `AGENTS.md` in your [PolyAct home](config-reference.md). Start a fresh session in the relevant directory and ask which rules apply to issue summaries. Use permissions to control actual access.

## Make a reusable skill

Create `.agents/skills/issue-brief/SKILL.md` in the repository, or `~/.agents/skills/issue-brief/SKILL.md` for personal use.

```markdown
---
name: issue-brief
description: Prepare a short triage note from an issue report.
---

List observed behavior, expected behavior and missing evidence.
End with one question for the reporter. Leave the note in chat.
```

Open `/skills` to check that the skill is enabled. Type `$` to select it, then try the following in the conversation.

> $issue-brief The app closes when I import an empty CSV.

Look for the missing evidence and a follow-up question in the reply. If the skill is missing, check the filename, front matter and working directory, then restart. Use a unique name. In scheduler mode, a thread can load the skill when the scheduler includes the reference in its question.

For explicit use only, add `agents/openai.yaml` inside the skill directory with this policy.

```yaml
policy:
  allow_implicit_invocation: false
```

Use `[[skills.config]]` in your user `config.toml` to turn a skill off without deleting its files. Set exactly one selector, either `name` or an absolute `path` to `SKILL.md`. A later matching rule can re-enable it. For example, after testing the issue workflow, disable it with the following block. To restore it, remove the block and restart.

```toml
[[skills.config]]
name = "issue-brief"
enabled = false
```

## Connect the issue tracker with MCP

MCP (Model Context Protocol) exposes tools to PolyAct. For a Streamable HTTP server, replace the example URL and set `ISSUES_TOKEN` in the launching environment. In a terminal, run the following.

```sh
pa mcp add issues --url https://issues.example.com/mcp --bearer-token-env-var ISSUES_TOKEN
pa mcp list
pa mcp get issues
```

For OAuth, omit `--bearer-token-env-var ISSUES_TOKEN` and follow the sign-in prompt or run `pa mcp login issues`. For a trusted local stdio server, use `pa mcp add issues -- python /path/to/server.py` instead. Choose one transport per name.

Start a new session and open `/mcp verbose`. A configured server should expose the expected tools. Try `$issue-brief Read issue 42 using issues. Summarize it here without posting.` Check the tool result against the issue. If no tools appear, check authentication and the URL or executable. To disconnect an OAuth account, use `pa mcp logout issues`. Remove the configuration with `pa mcp remove issues`.

### Limit tools and diagnose startup

To expose just one tool, edit the existing `[mcp_servers.issues]` entry in `config.toml`. Keep the URL and token variable. Replace `get_issue` with the raw tool name from the server. Avoid duplicating an existing table heading.

```toml
[mcp_servers.issues]
url = "https://issues.example.com/mcp"
bearer_token_env_var = "ISSUES_TOKEN"
enabled_tools = ["get_issue"]
startup_timeout_sec = 15
tool_timeout_sec = 45

[mcp_servers.issues.tools.get_issue]
approval_mode = "prompt"
```

- `enabled_tools` sets the allowlist. `disabled_tools` then removes entries, even if allowed above. Set `enabled = false` on the server to pause the whole connection.
- Startup timeout covers initialization and tool listing. Tool timeout covers each invocation. For scripts that must stop when initial connection fails, set `required = true` and `startup_readiness = "connection"` on the server. With `"catalog"` a cached listing can satisfy startup, so verify with a live read.
- For HTTP headers read from the environment, use `env_http_headers`. For local stdio servers, `env_vars` forwards named variables and `cwd` selects the working directory. For OAuth scopes use `pa mcp login issues --scopes SCOPE1,SCOPE2` with the provider’s actual scope names.

## Install a plugin

Plugins can bundle skills, MCP tools and hooks. Browse `/plugins` or run `pa plugin list`. Check the publisher and permissions, then replace the selector in `pa plugin add PLUGIN@MARKETPLACE`. Restart and check the relevant skill or tool list. Some tools need separate sign-in. Use `pa plugin remove PLUGIN@MARKETPLACE` to uninstall.

For a team marketplace, replace `OWNER/REPO` and `NAME` with a trusted Git repository and the marketplace name shown by `list`. A local directory also works as the source. Use `upgrade` to refresh the Git snapshot. To disconnect the source later, run `pa plugin marketplace remove NAME`.

```sh
pa plugin marketplace add OWNER/REPO --ref main
pa plugin marketplace list
pa plugin marketplace upgrade NAME
pa plugin list
```

To disable an installed plugin temporarily, set `enabled = false` under `[plugins."PLUGIN@MARKETPLACE"]`. Keep the quotes around the full ID. For app connectors, use `[apps.APP_ID]` and `[apps.APP_ID.tools.TOOL]` to control the app and individual tools.

## Run a hook

Hooks run commands at specific events. Review the command and its source before trusting it. To try a startup note, add this to your user `config.toml`.

```toml
[[hooks.SessionStart]]
[[hooks.SessionStart.hooks]]
type = "command"
command = "echo Review checklist version 3"
```

Open `/hooks` to inspect the entry and approve it if prompted. Start a fresh single conversation with `pa --no-scheduler` and ask which checklist version was supplied. Plain text from this hook enters the model context. Keep secrets out of it. Remove the example block after testing.

### Choose an event

Use the exact event name after `hooks.` in both headers. Events depend on the active mode and the operation performed.

| When | Events |
| --- | --- |
| Session opens or ends | `SessionStart`, `SessionEnd` |
| User submits or interrupts | `UserPromptSubmit`, `Interrupt` |
| Model request starts or returns | `PreModelRequest`, `PostModelRequest` |
| Tool runs or requests approval | `PreToolUse`, `PermissionRequest`, `PostToolUse` |
| History compaction | `PreCompact`, `PostCompact` |
| Native subagent lifecycle | `SubagentStart`, `SubagentStop` |
| Agent stops responding for the turn | `Stop` |

The outer group can have a `matcher`. Each inner command has a `command` and optional `commandWindows` and `timeout` in seconds. MCP handlers use `type = "mcp_tool"` with `server`, `tool` and optional `input`. `SessionEnd` skips MCP handlers. The [hook loader](../../polyact-rs/hooks/src/engine/discovery.rs) also skips `prompt` and `agent` handlers even though the schema lists them.

See the [key index](config-keys.md) for extension fields and the [CLI reference](cli.md) for command options.
