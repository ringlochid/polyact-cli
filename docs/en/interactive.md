[Documentation](README.md) · [简体中文](../zh-CN/interactive.md)

# Slash commands and shortcuts

Type `/` at the start of an empty prompt to browse commands, or `?` to see active shortcuts. Run [CLI commands](cli.md) such as `pa resume` in your shell.

[Sessions and navigation](#sessions-and-navigation) · [Tasks and progress](#tasks-and-progress) · [Models, permissions and tools](#models-permissions-and-tools) · [Appearance and diagnostics](#appearance-and-diagnostics) · [Inline options](#inline-options) · [Default shortcuts](#default-shortcuts)

**P** uses the scheduler. **S** is a single conversation. Start a new session with `pa --scheduler` or `pa --no-scheduler` to choose. P manages context automatically and cannot rewind. Send corrections in the main conversation.

In P, the main conversation contains delivered replies. Expanded scheduler nodes label notes as `Internal`, including older scheduler records marked `[answer]`. Worker nodes keep the `Answer` label. The scheduler confirms or rewrites an unmarked final draft even when other threads are active. This check requires no user action.

## Compose a message

| Input | Result |
| --- | --- |
| `@A Check the old configuration too` | Mention thread A in P. The scheduler receives the message. |
| `@#15`, `@S22` | Reference a worker node or a scheduler decision in the current process. |
| `@<id>`, `@<id>/A`, `@<id>/#15`, `@<id>/S22` | Reference another saved process, its thread or a specific node. |
| `@README.md` | Pick a file to reference. |
| `$` | Choose a skill or app and add your request. |
| `!git status` | Run a local shell command **outside the agent sandbox**, even in read-only mode. Check the command first. Unavailable in cloud conversations. |

In P, copy the full Process ID from the first row of `/status`. Type `@` to search local processes visible to your account. Press Tab to complete an ID, then type `/` to browse targets. References are plain text. The scheduler can ask a worker to look up saved processes with `list_processes`, browse their shared logs with `read_log`, or inspect nodes with `read_node`. Only workers receive these read-only tools.

## Command index

The tables cover 64 built-ins across both modes. **P/S** means both modes. **Idle** means wait for current work to finish. Items in brackets are optional. Replace placeholders such as `<reason>` with your own text. Platform, account and feature restrictions still apply.

### Sessions and navigation

| Command | Mode | Action |
| --- | --- | --- |
| `/new [name]` | P/S · Idle | Start a conversation. The argument names it. Choose a checkout if prompted. |
| `/clear [name]` | P/S · Idle | Clear the terminal and start a new conversation. Use Ctrl+L to clear only the display. |
| `/rename [name]` | P/S | Rename the current session. Example `/rename config-upgrade`. |
| `/resume [id-or-name]` | P/S · Idle | Browse saved sessions or open one directly. Wait for the current turn to finish. The saved mode stays in effect. |
| `/archive` | P/S | Stop active work and archive the session with its history. Restore it under **Archived** in the resume picker. |
| `/delete` | P/S · Idle | Permanently delete after confirmation. This includes the process journal and tool outputs in P, or subagents and saved side chats in S. |
| `/agents` | P/S | Open Command Center to browse and switch sessions. |
| `/fork` · `/fork S22` · `/fork #15` | P · Idle | Start an independent process at the latest scheduler commit, the specified commit, or the first decision that judged the specified worker node. |
| `/fork [name]` | S · Idle | Branch from this conversation. Optionally name the new session. |
| `/side [question]`, `/btw [question]` | S | Open a side conversation after the main session starts. Include a question to send it immediately. |
| `/subagents` | S | Switch to a native subagent or return to the parent conversation. |
| `/pwd`, `/cwd` | P/S | Show the working directory. |
| `/cd [dir]` | S · Idle | Change the working directory. With no path, go to your home directory. |
| `/worktree` | S · Idle | Start or continue in a new Git worktree when local worktree operations are available. |
| `/quit`, `/exit` | P/S | Exit PolyAct. |
| `/logout` | P/S · Idle | Sign out of the current account. |

In a saved process, `/fork` copies the history through a scheduler decision, including retained tool outputs. The new process has its own ID and stays available if you delete the original. Goals start paused. Pending work, terminal sessions and usage counters start fresh. The working directory stays the same, so edits to shared files remain visible to both processes.

Separate Git workspaces are local to each process. Reusing a thread assigned to `w1` creates a separate checkout from the shared directory's current HEAD on first use. Unmerged commits and local edits in the original `w1` stay there.

### Tasks and progress

| Command | Mode | Action |
| --- | --- | --- |
| `/threads` | P | Browse workers and questions in a read-only view. Press **q** to leave work running. |
| `/abandon #N <reason>` | P | Discard a completed result and close its thread to new questions. Example `/abandon #3 superseded`. **File edits remain.** |
| `/goal [objective]` | P/S | View the goal or set one, e.g. `/goal Fix the failing tests`. Use `/goal edit`, `/goal pause`, `/goal resume` or `/goal clear`. Requires goals to be enabled. |
| `/plan [request]` | S · Idle | Enter Plan mode if collaboration modes are enabled. Optionally send a request at the same time. |
| `/compact` | S · Idle | Summarize history to free context space. |
| `/recap` | S · Idle | Request a summary of this conversation. |
| `/ps` | P/S | List background terminals across all threads in P, or for this session in S. |
| `/stop`, `/clean` | P/S | Stop **all** background terminals in that scope. To interrupt one running node in P, see the Esc shortcuts below. |
| `/diff` | P/S | Show Git changes, including untracked files. |
| `/review [instructions]` | P/S · Idle | Choose a review target or supply custom instructions. Wait for queued follow-ups to finish first. |
| `/mention` | P/S | Insert `@` to reference a file or, in P, a thread. |
| `/copy` | P/S | Copy the latest reply or a selection from it. In P this is the scheduler’s reply. |
| `/export [path]` | P/S · Idle | Export Markdown. Example `/export session.md`. In P this covers the main conversation. |
| `/raw` | P/S | Toggle copy-friendly scrollback or explicitly use `/raw on` or `/raw off`. |

### Models, permissions and tools

| Command | Mode | Action |
| --- | --- | --- |
| `/model` | P/S | Choose model and reasoning effort. In P choose the scheduler or thread role and its window for future nodes. See inline options below. |
| `/config` | P/S · Idle | Edit preferences. In P use **Sessions** to set follow-up and response detail. |
| `/permissions` | P/S | Choose a permission profile. See inline options below. |
| `/approve` | P/S | Allow one retry after a recent automatic review denial. |
| `/setup-default-sandbox` | P/S · Idle | Set up the elevated Windows sandbox when allowed on a local server currently using restricted tokens. |
| `/experimental` | P/S · Idle | Inspect and toggle experimental features. |
| `/daybreak` | P/S | Toggle Daybreak when supported by the OpenAI account and model catalog. |
| `/presets` | P/S | Save or run reusable prompts and slash commands. |
| `/init` | P/S · Idle | Ask PolyAct to create project instructions in `AGENTS.md`. Review the result. |
| `/memories` | P/S · Idle | Configure long-term memory. Start a new session to apply saved changes. |
| `/skills` | P/S | List skills or enable and disable them. Press `$` in the prompt to pick one. |
| `/mcp` | P/S | List tools and authentication status. Use `/mcp verbose` for details or `/mcp login <name> [--environment <id>]` to sign in from an active session. |
| `/hooks` | P/S | View and manage lifecycle hooks. |
| `/plugins` | P/S | Browse plugins when enabled. |
| `/apps` | P/S | Type directly to view connected apps when connectors are enabled. Hidden from the menu. |
| `/ide` | P/S | Toggle IDE context, including selections and open files. Also accepts `on`, `off` or `status`. |
| `/import` | P/S · Idle | Import Claude Code settings, project data and recent chats. |
| `/voice` | P/S | Toggle voice where real-time conversations are supported. Use `/voice settings`, `/voice mute` or `/voice stop`. P cannot accept audio input. |

### Appearance and diagnostics

| Command | Mode | Action |
| --- | --- | --- |
| `/keymap [debug]` | P/S · Idle | Remap keys or use `/keymap debug` to inspect what the terminal sends. |
| `/vim` | P/S · Idle | Toggle Vim editing in the input box. |
| `/tui` | P/S · Idle | Choose the interface mode for the next launch. |
| `/theme` | P/S · Idle | Choose a syntax highlighting theme. |
| `/title` | P/S | Set terminal title items. See inline options below. |
| `/statusline` | P/S | Set status line items and colors. See inline options below. |
| `/pets [id]`, `/pet` | P/S · Idle | Choose a terminal pet if enabled. Hide it with `/pets off`. Also accepts `hide`, `hidden`, `disable`, `disabled` or `none`. |
| `/status` | P/S | See settings and token usage. P shows both roles, individual threads and process totals. |
| `/usage [view]` | P/S | With backend sign-in, view account usage. Choose `daily` (`day`), `weekly` (`week`) or `cumulative`. |
| `/daemon` | P/S | Manage the local background server. |
| `/rc`, `/remote` | P/S | Manage remote control. Choose **Disable** in the menu to turn it off. |
| `/warnings` | P/S | Inspect retained warnings and diagnostic details. |
| `/debug-config` | P/S | Type directly to inspect configuration layers and requirement sources. |
| `/rollout` | P/S | Show the local process directory in P or conversation file in S, if saved. |
| `/feedback` | P/S | Save a local feedback ZIP. Review it before sharing. |

### Inline options

Use the command alone for its picker. For named settings below, both `--name value` and `--name=value` work.

- **Model.** In P, `/model <name> [--reasoning=<level>]` opens the role picker. In S you can omit the model name and add `--speed=<tier>`. Use `/model --speed=standard` in S to return to standard speed. Choose levels and tiers supported by your model.
- **Permissions.** `/permissions <profile-id> [--approval-policy=<policy>] [--reviewer=<reviewer>]` selects a profile. The inline parser accepts `on-request`, `never`, `untrusted` or a granular policy, and reviewers `user` or `auto_review`. The active policy can restrict choices. See [configuration](configuration.md).
- **Title and status.** Try `/title model project-name` or `/statusline model project-name --colors`. Separate items with spaces. Use `--no-colors` to turn status colors off. Use `/title --clear` or `/statusline --clear` without item names. Inline changes apply to this session.

### If a command is missing

The S menu can include model-specific speed toggles such as `/fast`. Names come from the current model catalog. The four fixed aliases are in the tables. The parser also accepts repeated “o” in `/goal`, for example `/gooal`.

- In a side conversation, the allowed set is `/copy`, `/archive`, `/agents`, `/export`, `/raw`, `/diff`, `/mention`, `/status`, `/daemon`, `/rc`, `/warnings`, `/pwd`, `/usage`, `/ide`, `/rename`. Other restrictions still apply.
- When disconnected, local commands are limited to `/warnings`, `/config`, `/rc`, `/feedback`, `/quit`, `/exit`.
- **Five internal entries** in the [registry](../../polyact-rs/tui/src/slash_command.rs) are excluded from the tables. Desktop handoffs `/app` and `/dot` are hidden and unavailable. `/test-approval` is for debug builds. `/debug-m-drop` and `/debug-m-update` are hidden S stubs. Use `/memories` for memory settings.

## Default shortcuts

These are [default bindings](../../polyact-rs/tui/src/keymap.rs). Keys depend on focus, terminal support and overrides. Dots separate actions in the same order as the keys. Use `/keymap` to inspect or change bindings and `/keymap debug` to diagnose missing keys.

[Chat](#chat-and-input) · [Sidebar](#sidebar-and-panes) · [Transcript](#transcript-and-activity) · [Lists and approvals](#lists-command-center-and-approvals) · [Editing](#text-editing) · [Vim](#vim-mode)

### Chat and input

| Keys | Action |
| --- | --- |
| `Enter` · `Tab` | Send now · queue the message while work is running. With a menu open, follow its selection hints. |
| `Shift+← or Alt+↑` | Step through pending questions, then edit the last queued message. |
| `Shift+→ or Alt+↓` · `Ctrl+]` | Move back toward the input box · skip the focused question. |
| `Ctrl+J` · `Shift+Enter` · `Alt+Enter` | Insert a newline when your terminal sends a distinct key. Some terminals send Ctrl+M as Enter. |
| `Ctrl+G` · `Ctrl+V or Ctrl+Alt+V` | Open the draft in an external editor · paste an image where supported. |
| `Ctrl+R` · `Ctrl+S` | Search input history backward · move to the next match. |
| `Alt+←` · `Alt+→` | With an empty prompt, open threads in P or move between subagents in S. |
| `Alt+,` · `Alt+.` | Choose a role in P. In S decrease · increase reasoning effort. Shift+↓ and Shift+↑ can also work. |
| `Shift+Tab` · `Ctrl+/` | In S, cycle collaboration modes where available · switch between side and parent conversations. |
| `Esc twice` | In S with an empty, idle prompt, select a previous message to edit. Use ←/→ and Enter to confirm. |
| `Ctrl+O` · `Alt+R` · `Ctrl+L` | Copy the last response · toggle raw scrollback · clear the display when idle. |
| `F2` · `F8` · `F9` | Open warnings · toggle voice · toggle microphone mute when available. |
| `Esc` | In P, choose **Continue running** (default), stop a specific worker node, or confirm interrupting all work. Esc dismisses the menu. Interrupting all work cancels queued nodes and pauses the active goal. Pending follow-ups return to the composer if uncommitted. In S, interrupt active work. In running thread details, **Stop this node…** asks for confirmation. Enter or Esc keeps it running by default. Use **q** to leave it running. |
| `Ctrl+C` · `Ctrl+D` | From rc.2, Ctrl+C in the main prompt during a running P turn opens the same menu as Esc. Pressing Ctrl+C again dismisses it without stopping work. Your draft stays in place. Search and other dialogs keep their own shortcuts. At an empty idle prompt follow the quit hint if shown. |

### Sidebar and panes

Press **Ctrl+X**, release it, then press one key below. For example, **Ctrl+X**, then **t** opens the sidebar chooser in the full-screen workspace. The menu shows available actions.

| Keys | Action |
| --- | --- |
| `t` · `s` · `c` | Show **Open in sidebar** · focus, restore or hide sidebar content · focus main input. |
| `← or h` · `→ or l` | Focus the pane to the left · right. |
| `↑ or k or Shift+Tab` · `↓ or j or Tab` | Previous · next sidebar tab. |
| `w` · `-` · `z` | Close the active sidebar tab · hide the pane · zoom or restore the pane. |
| `r` · `Shift+H` · `Shift+L` | Resize with ←/→ and finish with Enter or Esc · move divider left · right. |
| `,` · `.` · `=` | Minimum · maximum · equal widths. |
| `a` · `p` · `[` | Command Center · presets · select transcript text. |
| `b` · `e` | Change host for a new conversation · choose a cloud environment where available. |

### Transcript and activity

| Keys | Action |
| --- | --- |
| `Ctrl+T` · `F3` | Open the transcript · search it. In thread details Ctrl+T switches between the conversation and recorded steps. |
| `F4 then Enter` | In full screen, focus an activity, then expand it or open a tool output or **Attached answer**. Esc returns from the output or answer. |
| `↑/↓ or k/j` · `Home/End` | In a pager scroll by line · jump to either end. |
| `PgUp/PgDn` · `Ctrl+B/F` · `Shift+Space/Space` | Page up or down. Ctrl+U and Ctrl+D move half a page. |
| `Ctrl+Home/End` · `Alt+< or Alt+>` | Jump to the beginning or latest part of the transcript. |
| `Ctrl+Space` · `m` | Start a selection · mark a Markdown block in selection mode. |
| `/ or F3` · `q or Ctrl+C` | Search in the pager · close the pager. |

### Lists, Command Center and approvals

| Keys | Action |
| --- | --- |
| `↑/↓` · `←/→` · `Enter` · `Esc` | In lists move vertically · horizontally · accept · cancel. Use PgUp/PgDn and Home/End for longer lists. |
| `Ctrl+P/K or k` · `Ctrl+N/J or j` | List up · down. Ctrl+H/L move left/right. Ctrl+B/F page up/down. Search fields may consume typed letters. |
| `Shift+↑/↓ or Shift+K/J` · `g` · `p` | In Command Center move between groups · change grouping · pin or unpin. |
| `/ or F3` · `o` · `n` · `w` | Search tasks · resume picker · new session · new worktree session. |
| `f` · `r` · `x` · `h` | Fork if allowed · rename · stop · hide the selected task. |
| `a` · `Backspace` | Archive · permanently delete the selected task. Check the target before confirming. |
| `Ctrl+A or Ctrl+Shift+A` · `o` | In approval prompts, open full details · open the source thread if offered. |
| `y` · `a` · `p` | Approve once · for this session · for the displayed command prefix or host in future. Read the exact scope first. |
| `d` · `n or Esc` · `c` | Choose the explicit deny option · decline and give guidance · cancel an MCP information request. In MCP requests Esc always cancels. Follow the labels in each dialog. |

### Text editing

| Keys | Action |
| --- | --- |
| `←/→` · `↑/↓` | Move the cursor. Ctrl+B/F and Ctrl+P/N are alternatives. |
| `Alt+B/F` · `Alt+←/→` · `Ctrl+←/→` | Move by word in text. |
| `Home/End` · `Ctrl+A/E` · `Super+←/→` | Move to the start or end of the line. |
| `Backspace` · `Delete` | Delete backward · forward. Also Shift+Backspace/Delete or Ctrl+H/D. |
| `Ctrl+W` · `Alt+D` | Delete the previous · next word. Also Ctrl or Alt with Backspace/Delete, Ctrl+Shift+Backspace/Delete or Ctrl+Alt+H for the previous word. |
| `Ctrl+U` · `Ctrl+K` · `Ctrl+Y` | Cut to line start · cut to line end · paste cut text. Super+Backspace also cuts to line start. |
| `F7` · `Shift+F7` | Undo · redo. Also Ctrl+Z on Windows or Alt+Z on Unix, adding Shift to redo. Ctrl+Z on Unix suspends the terminal app. |

### Vim mode

Enable `/vim` and press Esc in the editor. Uppercase letters use Shift.

| Keys | Action |
| --- | --- |
| `Esc` · `i or Insert` · `a` · `I/A` | Cancel or return to normal mode · insert · append · insert at first nonblank or end of line. |
| `o/O` · `R` · `r` · `s/S` | Open line below/above · overwrite · replace one character · substitute a character/line. |
| `h/j/k/l` · `w/b/e` · `0/$` · `gg/G` | Move by character or line · next word, previous word or word end · line ends · buffer ends. |
| `f/F` · `t/T` | Find a character forward/backward · stop just before it in the direction of travel. |
| `/ or ?` · `n/N` | Search forward or backward · repeat in the same or opposite direction. |
| `d/y/c` · `dd/yy` · `D/C/Y` | Delete, yank or change with a motion · delete/yank a line · delete or change to line end, or yank the line. |
| `i or a after d/y/c` | Select inner text or include delimiters. Try `ciw` or `di(`. Objects include words, WORDs, paired brackets and quotes. |
| `x/X` · `p/P` · `u` · `Ctrl+R` · `.` | Delete at/before cursor · paste after/before · undo · redo · repeat last edit. |
