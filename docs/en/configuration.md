[Documentation](README.md) · [简体中文](../zh-CN/configuration.md)

# Configure PolyAct

In an idle Process (P), open `/config` → **Sessions**. By default, the scheduler
checks uncertainties that could change the answer and keeps the reply brief.
You can adjust these preferences independently.

| Setting | Default | What it changes |
| --- | --- | --- |
| Scheduler follow-up | **Thorough** | How much time and how many tokens to spend checking open questions. Light favours speed and cost. Balanced weighs the importance of a question against the cost of checking it. |
| Response detail | **Concise** | How much explanation to include. Balanced adds reasons and trade-offs. Detailed adds alternatives, examples and edge cases. |

Changes apply on the next scheduler turn and to later sessions using the same configuration.
Your current request takes priority. Concise under **Reasoning summary** controls only the model’s reasoning summary.

`/config` saves to the connected service’s user configuration. The local default is
`~/.polyact/config.toml`. Starting with `pa --profile review` selects `review.config.toml`
in the same directory. If you see `Saved · overridden by config or launch setting`,
type `/debug-config` to see which settings take precedence.

## Choose how much work to run

New local sessions use the scheduler. `pa --no-scheduler` starts a single conversation. Resuming keeps the saved mode. To limit concurrent work, set `polyact_parallelism` to a positive integer (default **8**). Extra questions wait in a queue. The scheduler sees the available capacity and uses no slot itself. Native subagents have a separate limit.

<details>
<summary>Set scheduler preferences in a file</summary>

Put these defaults before any table headings.

```toml
scheduler_follow_up = "thorough"
scheduler_response_detail = "concise"
```

</details>

## Choose a model and provider

Open `/model` and choose **Scheduler** or **Threads**. Threads applies to all workers in this Process. The model, reasoning effort and context window change for future nodes. Running nodes keep their settings. Resume restores saved choices. A fork inherits the choices at the selected decision. Check `/status` to confirm. For one launch use `pa --model MODEL_ID`.

Open `/permissions` to check access. See [sandbox and approval settings](#control-access).

<details>
<summary>Use a local model or a custom Responses API endpoint</summary>

For a running local provider, try `pa --oss --local-provider ollama` or replace `ollama` with `lmstudio`. For a custom Responses API endpoint, create `team.config.toml` and replace the example model and URL. Supply the key through the `TEAM_API_KEY` environment variable in the launching shell.

```toml
model = "your-model-id"
model_provider = "team"

[model_providers.team]
name = "Team"
base_url = "https://api.example.com/v1"
env_key = "TEAM_API_KEY"
wire_api = "responses"
```

Run `pa --profile team`. Confirm the model, then ask a short question to test connectivity. The endpoint needs Responses API support. A Chat Completions endpoint alone will fail. Choose a provider you trust with prompts and tool results.

</details>

### Use a Pi model

Run `pa pi list` in the terminal to find model IDs and key names. The offline catalog cannot check your account access. Use the [Pi-enabled npm package](getting-started.md#install-the-cli) and set the provider’s environment variables in the shell that starts PolyAct.

Enter `/model pi/<provider>/<model>` in the session. Keep slashes within the model ID, select the role and confirm the context window. You can also launch with `pa --model` and the same ID.

Providers may receive project instructions, conversation history and tool results. Choose a trusted provider and keep keys out of prompts and configuration files.

<details>
<summary>Model commands and key names</summary>

| Example command | Environment variables |
|---|---|
| `/model pi/anthropic/claude-sonnet-4-6 --reasoning=medium` | `ANTHROPIC_API_KEY` |
| `/model pi/google/gemini-2.5-flash` | `GEMINI_API_KEY` |
| `/model pi/deepseek/deepseek-flash` | `DEEPSEEK_API_KEY` |
| `/model pi/openrouter/deepseek/deepseek-chat` | `OPENROUTER_API_KEY` or OpenRouter login |
| `/model pi/azure/deepseek-v4-pro` | `AZURE_OPENAI_API_KEY` and `AZURE_OPENAI_RESOURCE_NAME` or `AZURE_OPENAI_BASE_URL` |
| `/model pi/chat/vendor/model` | `POLYACT_PI_CHAT_BASE_URL`, `POLYACT_PI_CHAT_API_KEY` |

For a Chat Completions provider set its API base URL, such as `https://example.org/v1`. Use HTTPS except for loopback testing. Requests include conversation history, project instructions and tool results. Only select a provider you trust with that data. Keep keys out of prompts and config files.

</details>

<details>
<summary>OpenRouter login and plain-text key storage</summary>

Use `pa pi login openrouter` and open the printed link on the same machine. OpenRouter exchanges the login for a key, stored locally as plain text in `~/.polyact-pi/openrouter.key`. An explicit environment key takes priority. `pa pi logout openrouter` removes the local file. Revoke the key in OpenRouter to disable it there. Other Pi subscriptions, including Google AI Ultra, have no login route here. Codex stays on the native login path. The optional Pi OpenAI API route reads only `POLYACT_PI_OPENAI_API_KEY`.

</details>

<details>
<summary>Azure, Bedrock, Vertex and Cloudflare</summary>

- Azure supports `AZURE_OPENAI_DEPLOYMENT_NAME_MAP`, for example `deepseek-v4-pro=team-deployment`.
- For Bedrock set `AWS_REGION` and one of `AWS_BEARER_TOKEN_BEDROCK`, `AWS_PROFILE` or `AWS_ACCESS_KEY_ID` with `AWS_SECRET_ACCESS_KEY` and optional `AWS_SESSION_TOKEN`.
- Vertex supports `GOOGLE_CLOUD_API_KEY` or application default credentials. For the latter set `GOOGLE_CLOUD_PROJECT`, `GOOGLE_CLOUD_LOCATION` and point `GOOGLE_APPLICATION_CREDENTIALS` to an absolute credentials file if outside `~/.config/gcloud/application_default_credentials.json`.
- Cloudflare requires `CLOUDFLARE_API_KEY` and `CLOUDFLARE_ACCOUNT_ID`. AI Gateway also requires `CLOUDFLARE_GATEWAY_ID`.

</details>

<details>
<summary>Context windows, tools and image support</summary>

Each Rust process starts a shared Node.js helper on the first Pi request. PolyAct uses the catalog window or a 128,000-token estimate for custom models. Adjust the window if your deployment has a lower limit. Reasoning options depend on Pi's model catalog. Hosted Responses tools, encrypted review and strict output schemas are unavailable on Pi routes.

The smaller of the Scheduler and Threads windows governs new nodes. Catalog models cap overrides at the advertised limit. If a long conversation cannot fit after switching models, pending events stay queued. Increase the smaller window or select a larger model and retry.

A text-only Scheduler can pass image references to a vision-capable Thread. Text-only Pi workers receive a notice in place of each image. The Process keeps the original attachments.

</details>

## Control access

The sandbox limits shell commands run by the agent. Commands you type with [`!`](interactive.md) run outside it. Review third-party tools and hooks separately.

Approval policy specifies when PolyAct can ask you for more access. For local editing, try `pa --sandbox workspace-write --ask-for-approval on-request`. Use `--add-dir PATH` only for additional directories you want writable. With `--ask-for-approval never`, blocked commands can fail without a prompt. The sandbox still applies.

<details>
<summary>Configure a named permission policy</summary>

To reuse a named permission policy, try this in a separate `audit.config.toml` without `sandbox_mode`. Launch with `pa --profile audit` and check `/permissions`. Here `audit` selects a file and `inspect` selects the policy inside it.

```toml
default_permissions = "inspect"
approval_policy = "on-request"

[permissions.inspect]
extends = ":read-only"
```

</details>

<details>
<summary>Restrict shell environment variables</summary>

To limit variables passed to shell tools, set `inherit = "core"` under `[shell_environment_policy]`. This can hide build tools’ credentials. To filter individual variables use `[shell_environment_policy.filters]` with patterns mapped to `"include"` or `"exclude"`. Avoid combining `filters` with legacy `include_only` or `exclude` arrays.

By default, shell commands do not inherit Pi provider keys, AWS access keys and session tokens, or `GOOGLE_APPLICATION_CREDENTIALS`. If a development tool needs a specific variable, use its exact name as an `"include"` filter alongside `"*" = "include"` to preserve other inherited variables. A wildcard alone does not grant access. Values in `[shell_environment_policy.set]` still override inherited values. Shell startup files and credential files on disk can supply credentials independently.

</details>

## Edit configuration files

For one investigation, start with `pa --sandbox read-only --ask-for-approval on-request`. To reuse those settings and limit parallel work, save the following as `review.config.toml` in your [PolyAct home](config-reference.md) (usually `~/.polyact`). Run `pa --profile review`.

```toml
sandbox_mode = "read-only"
approval_policy = "on-request"
polyact_parallelism = 4
```

Open `/status` to check the session. Use `/permissions` to review access before allowing edits. A trusted project's configuration can override a profile. For personal defaults across projects, edit `config.toml` in the same directory. Put top-level keys **before** any `[table]` headings.

<details>
<summary>Migrate legacy profiles</summary>

To migrate an old `[profiles.review]` table, move its contents into `review.config.toml` without the table heading. Remove the old table and any `profile = "review"` selector. Keep the file next to your user `config.toml`. Launch with `pa --profile review --strict-config` to catch unknown keys.

</details>

## Adapt the terminal

For a narrower terminal, try the following in your user configuration. Restart and open `/threads` in a window wide enough for the docked sidebar. The sidebar defaults to one third of the terminal.

```toml
[tui]
animations = false
sidebar_width_percent = 28

[tui.keymap.composer]
undo = "alt-z"
```

Use a single shortcut string, an array of alternatives or `[]` to unbind an action in that context. Remove the override to inherit the default again. Check [shortcut behavior](interactive.md) and search the [key index](config-keys.md) for `tui.keymap` to find each context and action.

## Remember preferences across sessions

The shared log works within a process even with long-term memory off (the default). Open `/memories` to enable memory and choose reading and generation separately. Start a new session after saving. For one launch use `pa --enable memories` or `pa --disable memories`.

With reading enabled, the scheduler and threads can consult the same store. With generation enabled in a persistent process, only the scheduler can append a note on explicit request. Background generation uses the main conversation. Disabling memory leaves earlier messages and records intact. Keep team rules in [AGENTS.md](extensions.md).

See the [configuration reference](config-reference.md) for file locations, precedence and environment variables.

## Check feature availability

Run `pa features list` for the current stage and effective value. `pa features enable memories` and `pa features disable memories` write a persistent choice. Recheck after restarting. For the full list, see [feature stages](config-keys.md#feature-stages).
