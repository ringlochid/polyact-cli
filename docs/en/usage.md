[Documentation](README.md) · [简体中文](../zh-CN/usage.md)

# Working in a session

Run `pa` in your project. New local sessions start in Process mode (P) by default. Type `/` to see available commands.

| Task | In Process mode |
| --- | --- |
| Check progress | Open `/threads`, select a thread and press Enter. Press `q` to return while work continues. |
| Add a requirement | Send a message in the main conversation. Use `@A` to mention thread A. The scheduler receives the message and decides what to do next. |
| Interrupt all work | While work is running, press Esc or Ctrl+C in the main conversation. Choose **Interrupt all work** and confirm. The default is **Continue running**. |
| Stop one node | In thread details, press Esc when **Stop this node…** appears and confirm the node to stop. |
| Review edits | Open `/diff`. A `merged` answer has entered the shared log. Git changes may still be on another branch. |
| Resume work | Open `/resume` while idle or run `pa resume --last` in the same directory after exiting. |

Interrupting all work cancels queued nodes and pauses the active goal. Pressing Ctrl+C again dismisses the menu and keeps your draft.

<details>
<summary>Switch between P and S modes</summary>

| Start in the terminal | When to use it |
| --- | --- |
| `pa --scheduler` (P, default) | Keep related tasks together. The scheduler can open or reuse threads, review answers and ask follow-up questions. |
| `pa --no-scheduler` (S) | Work in a single conversation with controls such as `/plan` and `/compact`. |

To change modes, start a new session with the corresponding flag. Resuming keeps the saved mode. Set `scheduler = false` at the top of your user `config.toml` to make S the default.

</details>

## Save, resume or start over

| Goal | Action |
| --- | --- |
| Continue the original conversation | Open `/resume` while idle and select the saved session. |
| Try another approach | In an idle Process, use `/fork S22` to branch from scheduler decision S22. Use `/fork` alone for the latest committed decision. |
| Refer to another Process | Type `@` to search saved Processes, press Tab to complete the ID and type `/` to pick a node, such as `@<id>/#15`. |

**Both Processes share the working directory after a fork.** Edits to shared files remain visible in both. The new Process inherits history through the chosen decision. Goals start paused and running tasks do not carry over.

After an interruption, check `/threads`, `/goal` and `/diff`. A recovered question may be marked stopped. Ask PolyAct to verify the current state and rerun missing checks before continuing.

<details>
<summary>Resume by name or queue a follow-up from another terminal</summary>

Use `/rename config-upgrade` to name this session. Open `/resume` in the app or run one of these commands in the terminal.

| Command | Result |
| --- | --- |
| `pa resume` | Pick an interactive session for this directory. |
| `pa resume --last` | Continue the latest matching session. |
| `pa resume config-upgrade` | Open a session by name. You can also pass its UUID. |
| `pa resume --all --include-non-interactive` | Include other directories and [exec runs](automation.md). |

Use `pa agents` to switch between sessions. To queue a follow-up from another terminal, run `pa queue --thread config-upgrade --message "Check the timeout units too."` The target is the exact session name or UUID. Letters like A identify workers inside that session. Add `--resume` to try to resume the session after queuing. Check for warnings because queuing can succeed even when resuming fails.

</details>

<details>
<summary>New sessions, archiving, deletion and older versions</summary>

- `/new` starts a separate conversation. `/clear` also clears the terminal. For optional cross-session memory, open `/memories` and start a new session after saving. Memory defaults to off.
- `/archive` keeps the history. Select the session under **Archived** in the resume picker to restore it. `/delete` permanently removes the session, including its process journal and saved tool outputs.
- `/rollout` shows where the records live. Keep them private. When space runs low, PolyAct can shorten displayed history while preserving the journal. If a request still cannot fit, it stops with pending events retained.

Use a recent build to resume processes with background events. Older builds may fail to read the journal. New worktree branches use the full process ID. Older short names still work when ownership matches.

</details>

## Control cost and detail

Open `/status` to check settings and usage. In `/model`, choose **Scheduler** or **Threads**. Threads applies to all workers in this Process. Changes to the model, reasoning effort and context window apply to future nodes. Running nodes keep their settings. Resume restores saved role settings. A fork inherits the settings at the chosen decision.

While the Process is idle, open `/config` → **Sessions** and adjust **Scheduler follow-up** and **Response detail** independently for the next scheduler turn. For example, choose **Light** for a quick check, or keep **Thorough** and **Concise** for careful verification with a short answer.

By default, eight threads can run at once. Extra questions wait. [Configure parallelism and scheduler preferences](configuration.md) to change these defaults.

## Set a goal or change course

For work that should continue across turns, give a concrete finish condition in the conversation.

```text
/goal Restore support for both configuration formats. Finish when regression tests for both pass and report the commands used.
```

Use `/goal` to check progress, `/goal edit` to revise the objective, `/goal pause` and `/goal resume` to control continuation, or `/goal clear` to remove it.

Check `/ps` before using `/stop`. It stops background terminals across all threads.

<details>
<summary>Discard a completed result</summary>

Use `/abandon #3 The fixture used the wrong version`. The reason stays in the log and that thread closes to new questions. **File edits remain.**

</details>

## Check the evidence

- In the full-screen terminal, click a tool or focus it with F4 and press Enter. Open **Output** for large results. Esc returns from the output. Ctrl+T switches between the conversation and recorded details.
- A script can finish while a nested command fails or keeps running. Check the tool header for errors, missing status or truncation. Inspect the exit code and use `/ps` for background terminals. The reader can only display text the tool returned.
- The scheduler can combine findings, use a reviewed answer directly or attach it. Click **Attached answer** or open it with F4 and Enter. Choose a thread if prompted and press Esc to return. Text exports preserve explicit attachments. Issue numbers and image labels alone do not attach answers.

## Investigate a failure, then fix it

<details>
<summary>Example using an older configuration file</summary>

1. In P mode, describe the symptom and limit the first step. “After the upgrade, old configuration files fail to load. Trace the parser and find the relevant tests. Leave files unchanged.”
2. Watch for `scheduler S1` (the first scheduling decision) and entries such as `A #1` (thread A working on question #1). A later `A #3` reuses A's context. A new thread can read your original request and reviewed answers in the shared log, then look up details.
3. Open `/threads`, choose a thread and press Enter. Press **q** to leave the read-only view. To add information, send a message in the main conversation, such as `@A Check whether the old key is still accepted.` Use the actual thread letter. The scheduler receives the message and decides how to act.
4. Once the cause is clear, ask “Keep the new format, restore support for the old key and run regression tests for both. Tell me exactly what passed.” Review `/diff` and the test output before committing.

</details>

## Read the thread status

Each question and its answer form a node. A thread can handle several nodes over time. The status describes one node.

<details>
<summary>All node states</summary>

| Status | Meaning |
| --- | --- |
| `queued`, `running` | Waiting for a slot, or working on the question. |
| `inherited` | The process forked before this work was reviewed. Its recorded history is available. Work will only resume on a new request. |
| `uncommitted` | The answer is waiting for scheduler review. |
| `merged` | The result entered the shared log. Check the answer for unfinished work. |
| `cancelled`, `abandoned` | A queued question was withdrawn, or a result was set aside with a reason. |
| `stopped`, `failed` | Work was interrupted or encountered an error. Inspect the last step before retrying. |

</details>

**Where are the edits?** `merged` describes the log. Git changes may still be on another branch. Threads can share your checkout. In a repository with a commit, the scheduler can also assign a separate worktree starting from `HEAD`. It won't inherit pending edits. If the investigation needs your local changes, tell PolyAct to use the shared checkout.

Use `git worktree list` to locate a separate checkout and `git status --short` inside it to find pending edits. Ask PolyAct which commits reached your branch and review the combined diff before accepting the fix.

### After a squash merge

In `0.177.5`, the scheduler checks idle worktrees belonging to the current process. Commit the squash first. If every path changed by the worker matches the committed result, PolyAct can reclaim the clean checkout. It keeps the original commits on a local `polyact-archive/…` branch. Pending work, local edits, ignored files and unfinished Git operations block removal.

<details>
<summary>Confirm a rewritten squash merge manually</summary>

If you edited the result during integration, review the worker's entire change and the final commit. Only after confirming that all intended work was incorporated, you can record that decision locally from the shared repository. Replace the placeholders with the worker branch name (without `refs/heads/`), its full reviewed commit ID and the full integration commit ID.

```sh
git update-ref "refs/polyact/integrated/<worker-branch>/<worker-commit>" "<integration-commit>"
```

This permits reclamation on a subsequent scheduler check for that process. Resume the original process if needed. A new worker commit invalidates the confirmation. The integration commit must remain reachable from the shared checkout's `HEAD`. Keep these refs and archive branches local when publishing.

</details>

[Commands and shortcuts](interactive.md) · [Troubleshooting](troubleshooting.md)
