[Documentation](README.md) · [简体中文](../zh-CN/usage.md)

# Working in a session

Start `pa` in your project. In the conversation, type `/` to see available commands. You can give PolyAct a task and add constraints as you learn more.

| Start in the terminal | When to use it |
| --- | --- |
| `pa --scheduler` (P, default) | Keep related tasks together. The scheduler can open or reuse threads, review answers and ask follow-up questions. |
| `pa --no-scheduler` (S) | Work in a single conversation with controls such as `/plan`, `/compact` and `/fork`. |

To change modes, start a new session with the corresponding flag. Resuming keeps the saved mode. Set `scheduler = false` at the top of your user `config.toml` to make S the default.

## Investigate a failure, then fix it

1. In P mode, describe the symptom and limit the first step. “After the upgrade, old configuration files fail to load. Trace the parser and find the relevant tests. Leave files unchanged.”
2. Watch for `scheduler S1` (the first scheduling decision) and entries such as `A #1` (thread A working on question #1). A later `A #3` reuses A's context. A new thread can read your original request and reviewed answers in the shared log, then look up details.
3. Open `/threads`, choose a thread and press Enter. Press **q** to leave the read-only view. To add information, send a message in the main conversation, such as `@A Check whether the old key is still accepted.` Use the actual thread letter. The scheduler receives the message and decides how to act.
4. Once the cause is clear, ask “Keep the new format, restore support for the old key and run regression tests for both. Tell me exactly what passed.” Review `/diff` and the test output before committing.

## Read the thread status

Each question and its answer form a node. A thread can handle several nodes over time. The status describes one node.

| Status | Meaning |
| --- | --- |
| `queued`, `running` | Waiting for a slot, or working on the question. |
| `inherited` | The process forked before this work was reviewed. Its recorded history is available. Work will only resume on a new request. |
| `uncommitted` | The answer is waiting for scheduler review. |
| `merged` | The result entered the shared log. Check the answer for unfinished work. |
| `cancelled`, `abandoned` | A queued question was withdrawn, or a result was set aside with a reason. |
| `stopped`, `failed` | Work was interrupted or encountered an error. Inspect the last step before retrying. |

**Where are the edits?** `merged` describes the log. Git changes may still be on another branch. Threads can share your checkout. In a repository with a commit, the scheduler can also assign a separate worktree starting from `HEAD`. It won't inherit pending edits. If the investigation needs your local changes, tell PolyAct to use the shared checkout.

Use `git worktree list` to locate a separate checkout and `git status --short` inside it to find pending edits. Ask PolyAct which commits reached your branch and review the combined diff before accepting the fix.

### After a squash merge

**From rc.2.** The npm release `0.177.5-rc.1` can leave the checkout in place after a squash. In the newer source build the scheduler checks idle worktrees belonging to the current process. Commit the squash first. If every path changed by the worker matches the committed result, PolyAct can reclaim the clean checkout. It keeps the original commits on a local `polyact-archive/…` branch. Pending work, local edits, ignored files and unfinished Git operations block removal.

If you edited the result during integration, review the worker's entire change and the final commit. Only after confirming that all intended work was incorporated, you can record that decision locally from the shared repository. Replace the placeholders with the worker branch name (without `refs/heads/`), its full reviewed commit ID and the full integration commit ID.

```sh
git update-ref "refs/polyact/integrated/<worker-branch>/<worker-commit>" "<integration-commit>"
```

This permits reclamation on a subsequent scheduler check for that process. Resume the original process if needed. A new worker commit invalidates the confirmation. The integration commit must remain reachable from the shared checkout's `HEAD`. Keep these refs and archive branches local when publishing.

## Check the evidence

- In the full-screen terminal, click a tool or focus it with F4 and press Enter. Open **Output** for large results. Esc returns from the output. Ctrl+T switches between the conversation and recorded details.
- A script can finish while a nested command fails or keeps running. Check the tool header for errors, missing status or truncation. Inspect the exit code and use `/ps` for background terminals. The reader can only display text the tool returned.
- The scheduler can combine findings, use a reviewed answer directly or attach it. Click **Attached answer** or open it with F4 and Enter. Choose a thread if prompted and press Esc to return. Text exports preserve explicit attachments. Issue numbers and image labels alone do not attach answers.

## Set a goal or change course

For work that should continue across turns, give a concrete finish condition in the conversation.

```text
/goal Restore support for both configuration formats. Finish when regression tests for both pass and report the commands used.
```

Use `/goal` to check progress, `/goal edit` to revise the objective, `/goal pause` and `/goal resume` to control continuation, or `/goal clear` to remove it.

| I want to… | Action in P mode |
| --- | --- |
| Interrupt one running question | In that thread's detail view, use Esc when **Stop this node** is shown. |
| Interrupt the process | Press Esc or Ctrl+C (rc.2+) in the main conversation. Choose **Interrupt all work** and confirm to pause the goal and stop the process. |
| Stop all background terminals | Check `/ps`, then use `/stop`. This affects every thread. |
| Discard a completed result | Use `/abandon #3 The fixture used the wrong version`. The reason stays in the log and that thread closes to new questions. **File edits remain.** |

## Control cost and detail

Check `/status` for role settings, thread usage and process totals. `/model` changes the model, reasoning effort and context window for future scheduler decisions or thread questions. Running work keeps its settings.

In `/config` → **Sessions**, adjust **Scheduler follow-up** and **Response detail** independently for the next scheduler turn. For example, choose **Light** for a quick check, or keep **Thorough** and **Concise** for careful verification with a short answer.

By default, eight threads can run at once. Extra questions wait. [Configure parallelism and scheduler preferences](configuration.md) to change these defaults.

## Save, resume or start over

Use `/rename config-upgrade` to name this session. Open `/resume` in the app or run one of these commands in the terminal.

| Command | Result |
| --- | --- |
| `pa resume` | Pick an interactive session for this directory. |
| `pa resume --last` | Continue the latest matching session. |
| `pa resume config-upgrade` | Open a session by name. You can also pass its UUID. |
| `pa resume --all --include-non-interactive` | Include other directories and [exec runs](automation.md). |

Use `pa agents` to switch between sessions. To queue a follow-up from another terminal, run `pa queue --thread config-upgrade --message "Check the timeout units too."` The target is the exact session name or UUID. Letters like A identify workers inside that session. Add `--resume` to try to resume the session after queuing. Check for warnings because queuing can succeed even when resuming fails.

After an interruption, check `/threads`, `/goal` and `/diff`. A recovered question may be marked stopped. Ask PolyAct to verify the current state and rerun missing checks before continuing.

- `/new` starts a separate conversation. `/clear` also clears the terminal. For optional cross-session memory, open `/memories` and start a new session after saving. Memory defaults to off.
- `/archive` keeps the history. Select the session under **Archived** in the resume picker to restore it. `/delete` permanently removes the session, including its process journal and saved tool outputs.
- `/rollout` shows where the records live. Keep them private. When space runs low, PolyAct can shorten displayed history while preserving the journal. If a request still cannot fit, it stops with pending events retained.

Use a recent build to resume processes with background events. Older builds may fail to read the journal. New worktree branches use the full process ID. Older short names still work when ownership matches.

[Commands and shortcuts](interactive.md) · [Troubleshooting](troubleshooting.md)
