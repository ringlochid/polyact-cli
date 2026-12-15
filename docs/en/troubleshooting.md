[Documentation](README.md) · [简体中文](../zh-CN/troubleshooting.md)

# Troubleshooting

Start in the same shell and directory where the problem occurred.

```sh
pa --version
pa doctor --summary
```

`pa doctor` checks installation, configuration, authentication and runtime health, including network probes. It reports failures with a nonzero exit code. Run it without `--summary` to see suggested fixes. In a session, use `/warnings` for recent errors and `/status` for active settings.

## Startup and configuration

| Symptom | What to check |
| --- | --- |
| `pa` is missing or launches the wrong version | Run `Get-Command pa -All` in PowerShell or `type -a pa` in Bash. For a global npm install, add the directory reported by `npm prefix -g` on Windows or its `bin` subdirectory on Linux to PATH. For a [native installation](../../scripts/install/README.md), use the installer's bin directory. |
| Missing runtime after npm install | Check [OS and runtime requirements](getting-started.md#install-the-cli). Reinstall with `npm install -g --include=optional @polyact/cli`. |
| Installer reports `Wrong platform` or a missing file | Check the OS and CPU target. The package needs `polyact-package.json` at its root and the helpers alongside the CLI. Use a [complete native package](development.md). |
| Installer reports `Package SHA-256 mismatch` | Verify the expected digest for that exact archive and obtain a fresh copy from a trusted source. |
| Native sign-in fails or requests time out | Run `pa login status`. If signed out, try `pa login` or `pa login --device-auth`. Use `pa doctor --network-only` to check provider HTTP, WebSocket connectivity and proxy settings. |
| Settings or history disappeared | Check `POLYACT_HOME`. An explicit override must point to an existing directory. The default is `~/.polyact`, or `~/.polyact-cli` if the former contains both `settings.json` and `models-store.json` from the earlier experiment. |
| An option has no effect | Type `/debug-config` to inspect config layers. Check the selected profile and project trust. Only trusted project settings should apply. Run `pa --strict-config` to catch unknown fields during startup. |
| A change is blocked | Compare `/pwd`, `/permissions` and the requested path. Check whether the command needs writes outside the workspace. Grant only the access the task needs. |

## Pi models

`pa login status` checks native login only. The network probes in `pa doctor` cannot confirm access to a Pi model. To test a live request, start in an empty test repository with `pa --model` and the full model ID. Ask “Reply only with 42. Use no tools.” This sends a request to the provider and may incur charges.

| Symptom | What to check |
| --- | --- |
| `pa pi list` fails to list models | Use the [Pi-enabled npm launcher](getting-started.md#install-the-cli). Check `Get-Command pa -All` or `type -a pa` and prioritise the launcher from the intended installation. |
| Missing `POLYACT_PI_BRIDGE` or the bridge stops | Check `node --version` for 22.19+ and confirm you installed the Pi-enabled npm package. The native binary needs [separate bridge setup](../../polyact-cli/scripts/README.md#pi-models). |
| A listed model rejects requests | The list is offline. Check the full ID, access, quota and [provider or cloud credentials](configuration.md#use-a-pi-model) available to the launching process. For mixed or resumed sessions check Scheduler and Threads separately. Keep secrets out of diagnostic output. |

## Sessions and commands

- **Can't find a session?** Use `pa resume --all --include-non-interactive`. For archived sessions, run `pa unarchive <id>` first. Temporary sessions cannot be resumed. If another instance holds the journal, return to that instance or close it normally before retrying.
- **Wrong mode?** Resume preserves the original mode. [Check the command table](interactive.md) and start a new `pa --scheduler` or `pa --no-scheduler` session if necessary. If a command is disabled during a task, wait until it finishes.
- **No visible progress?** In P, check `/status` for thread capacity, `/threads` for work in progress and `/ps` for background commands. Check for approval prompts. After an interruption, inspect `/diff` before repeating edits. Use `/goal resume` if the goal is paused.
- **Goal won't resume?** Check `/goal`. For `stalled`, resolve the blocker. For `usage limited`, wait for usage to become available. Then use `/goal resume`. A goal marked `complete` or `limited by budget` offers `/goal edit` or `/goal clear`.
- **A worker can't see local edits?** A [separate worktree](usage.md) starts at the last commit. Check `git worktree list` and ask the scheduler to run the check in the shared checkout if it needs uncommitted changes.
- **Tool output incomplete?** Open **Output** with F4 and Enter. If the tool itself truncated the text, ask for a narrower query. Check the inner command's exit code and any pending background session even when the outer script finished.
- **History won't open after rollback?** A newer process journal may contain events that older builds cannot read. Preserve the original directory and reopen with the build that wrote it or a compatible newer build.

## Tools and scripts

| Symptom | Next step |
| --- | --- |
| A skill is missing | Open `/skills`, check that it is enabled and verify the project's `.agents/skills/<name>/SKILL.md`. Check its name and description, then reopen the project and type `$`. |
| An MCP server is listed but tools fail | Compare `pa mcp list` in the shell with `/mcp verbose` in the session. For OAuth use `/mcp login <name>`. Try a read-only request and check the tool result. |
| `exec` reports “Not inside a trusted directory” | Run from the intended Git checkout. For a deliberate run outside Git, review the directory before using `--skip-git-repo-check`. `--trust` saves project trust even with `--ephemeral`. |
| The script receives many JSON objects | `--json` streams events. Use `-o <file>` for the last answer. For a schema, start with `pa --no-scheduler exec --output-schema <file>`. |

## Report a reproducible issue

Include your OS, terminal, version, mode, minimal steps and the exact error. `pa doctor --json` emits a redacted report. `/feedback` saves a local ZIP. Review both before sharing. `/rollout` locates the process directory or conversation file. Keep credentials, prompts, private code and raw journals out of public reports.
