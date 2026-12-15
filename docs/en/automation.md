[Documentation](README.md) · [简体中文](../zh-CN/automation.md)

# Run PolyAct from a script

Use `pa exec` to send a request from the terminal without opening the interactive interface. Start in a Git checkout. For native login, check `pa login status` locally. For [Pi models](configuration.md#use-a-pi-model), supply the provider credentials and select a model with `pa exec --model pi/<provider>/<model>`. For an unattended run with the built-in provider, you can supply `POLYACT_API_KEY` through your CI secret store.

## Collect a report

```sh
pa exec -s read-only -o report.md "Find the configuration parser. List the tests that cover old configuration keys and identify missing cases."
```

Read `report.md` for the final reply. The read-only sandbox applies to agent shell commands. The CLI itself writes the requested report. Choose a fresh output path for each run.

- To send the entire prompt via standard input, pipe it into `pa exec -s read-only -`.
- To supply data alongside a prompt, run `git diff --stat | pa exec -s read-only "Summarize the scope of these changes."` PolyAct appends piped text in a `<stdin>` block.
- To review staged, unstaged and untracked changes, run `pa exec -s read-only review --uncommitted`. Use `--base main` instead to compare against a local `main` branch.

If the task needs edits, choose `-s workspace-write` and review the diff. Local `exec` rejects requests that require human approval. Use an [interactive session](usage.md) to review them. Check project configuration and MCP servers before granting `--trust`, which persists even with `--ephemeral`.

## Track progress and resume

For delivered replies in scheduler mode, read completed `agent_message` items or the last reply saved by `-o`. Keep `polyact.node.updated` events separate. They include internal coordination, drafts and worker answers for inspection. Avoid forwarding them to recipients as replies.

```sh
pa --scheduler exec -s read-only --json -o summary.md "Map old configuration keys to their replacements." > events.jsonl
```

`--json` sends one JSON event per line to stdout. Keep diagnostics on stderr separate. The final answer goes to `summary.md`.

| Event | What to do |
| --- | --- |
| `thread.started` | Save `thread_id`, the root session ID for resuming. |
| `turn.started` | A new turn has begun. Keep collecting events. |
| `item.started`, `item.updated`, `item.completed` | Track individual items by `item.id`. Some items appear only at completion. Check `item.status` and `item.exit_code` for commands. |
| `polyact.node.updated` | In scheduler mode, replace the previous snapshot for `node.id` in this session. `node.thread` names the worker, or is null for a scheduler turn. A worker can finish while other work continues. |
| `turn.completed` | Read token counts from `usage`. Wait for the CLI to exit before opening the output file. |
| `turn.failed` | Read `error.message`. Discard any stale report. |
| `error` | Record the top-level `message` and check the turn outcome and process exit code. |

The [event definitions](../../polyact-rs/exec/src/exec_events.rs) distinguish
an `item.type` of `error` (which can be a warning) from a top-level `error`.
If the stream ends without `turn.completed`, treat the run as incomplete.
To extract the session ID from the example above, use either command.

- Bash with Python 3 — `python3 -c 'import json, sys; print(next(e["thread_id"] for e in map(json.loads, sys.stdin) if e["type"] == "thread.started"))' < events.jsonl`
- PowerShell — `Get-Content -Encoding UTF8 events.jsonl | ConvertFrom-Json | Where-Object type -eq 'thread.started' | Select-Object -ExpandProperty thread_id`

For a follow-up, replace `SESSION_ID` with the saved UUID.

```sh
pa exec -s read-only resume SESSION_ID "Which mappings still need regression tests?"
```

Resuming preserves the saved mode. `pa exec resume --last` looks for the latest matching session in the directory and can start a new one if none matches. Use an explicit ID when jobs overlap. To inspect a run interactively, use `pa resume --include-non-interactive`.

To try an alternative from a saved **S-mode** session, use `pa exec -s read-only fork SESSION_ID "Propose a different test strategy."` This creates a separate conversation. For a saved scheduler session, use `/fork` interactively.

Use `--ephemeral` for a run you won't resume. Scheduler mode still uses a temporary directory. Protect reports and event logs, which may contain project data and intermediate answers.

## Require a JSON answer

If the next step expects specific fields, save this JSON Schema as `schema.json`.

```json
{
  "type": "object",
  "properties": {
    "summary": { "type": "string" },
    "tests": { "type": "array", "items": { "type": "string" } }
  },
  "required": ["summary", "tests"],
  "additionalProperties": false
}
```

Run a new single conversation. Scheduler mode and `exec review` do not support `--output-schema`.

```sh
pa --no-scheduler exec -s read-only --output-schema schema.json -o result.json "Summarize legacy configuration support and list relevant test names."
```

**Before consuming the result**, check the exit code, confirm a fresh file exists and validate its contents. A failed turn can leave an old file untouched. A successful turn can still report missing tests or ask for clarification. Run required tests separately in CI.

[CLI reference](cli.md) · [Troubleshooting](troubleshooting.md)
