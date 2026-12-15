[Documentation](README.md) · [简体中文](../zh-CN/configuration.md)

# Configure PolyAct

For one investigation, start with `pa --sandbox read-only --ask-for-approval on-request`. To reuse those settings and limit parallel work, save the following as `review.config.toml` in your [PolyAct home](config-reference.md) (usually `~/.polyact`). Run `pa --profile review`.

```toml
sandbox_mode = "read-only"
approval_policy = "on-request"
polyact_parallelism = 4
```

Open `/status` to check the session. Use `/permissions` to review access before allowing edits. A trusted project's configuration can override a profile. For personal defaults across projects, edit `config.toml` in the same directory. Put top-level keys **before** any `[table]` headings.

To migrate an old `[profiles.review]` table, move its contents into `review.config.toml` without the table heading. Remove the old table and any `profile = "review"` selector. Keep the file next to your user `config.toml`. Launch with `pa --profile review --strict-config` to catch unknown keys.

## Choose how much work to run

New local sessions use the scheduler. `pa --no-scheduler` starts a single conversation. Resuming keeps the saved mode. To limit concurrent work, set `polyact_parallelism` to a positive integer (default **8**). Extra questions wait in a queue. The scheduler sees the available capacity and uses no slot itself. Native subagents have a separate limit.

In scheduler mode, open **/config → Sessions** to adjust two preferences for the next scheduler turn. To set defaults in the file, use these top-level keys.

```toml
scheduler_follow_up = "thorough"
scheduler_response_detail = "concise"
```

| Preference | Choices |
| --- | --- |
| Follow-up | `light` favors speed and cost, `balanced` weighs the importance of a gap against cost, `thorough` favors checking material uncertainties. |
| Response detail | `concise` keeps essentials, `balanced` adds reasons and trade-offs, `detailed` adds alternatives, examples and edge cases. |

For a short answer after careful verification, keep both defaults. Deeper checks can take more time and tokens. Explicit selections override defaults and your current request takes priority. All levels ask the scheduler to flag unfinished work. Model effort and concurrency stay independent.

## Choose a model and provider

Use `pa --model MODEL_ID` for one launch. In scheduler mode, `/model` lets you set the model, reasoning effort and context window separately for the scheduler and threads. Changes apply from the next node. Check `/status` if a save is unconfirmed.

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

### Use a Pi model

With the [Pi-enabled npm package](getting-started.md#install-the-cli), set the indicated environment variables in the shell that launches PolyAct. Use Node.js 22.19 or newer. Enter the command with a model ID available to your account. In a Process, select **Scheduler** or **Threads** and confirm the context window. You can also pass the same ID to `pa --model`. For example, `pa --model pi/google/gemini-2.5-flash` starts a local session with your Gemini API key even if you have never logged in to OpenAI.

Run `pa pi list` or `pa pi list deepseek` in the terminal to see the bundled chat model IDs, protocols, context windows and API key variable names. The list is offline and does not check your account. Use `/model pi/<provider>/<model>` and keep any slashes within the ID.

| Example command | Environment variables |
|---|---|
| `/model pi/anthropic/claude-sonnet-4-6 --reasoning=medium` | `ANTHROPIC_API_KEY` |
| `/model pi/google/gemini-2.5-flash` | `GEMINI_API_KEY` |
| `/model pi/deepseek/deepseek-flash` | `DEEPSEEK_API_KEY` |
| `/model pi/openrouter/deepseek/deepseek-chat` | `OPENROUTER_API_KEY` or OpenRouter login |
| `/model pi/azure/deepseek-v4-pro` | `AZURE_OPENAI_API_KEY` and `AZURE_OPENAI_RESOURCE_NAME` or `AZURE_OPENAI_BASE_URL` |
| `/model pi/chat/vendor/model` | `POLYACT_PI_CHAT_BASE_URL`, `POLYACT_PI_CHAT_API_KEY` |

Use `pa pi login openrouter` and open the printed link on the same machine. OpenRouter exchanges the login for a key, stored locally as plain text in `~/.polyact-pi/openrouter.key`. An explicit environment key takes priority. `pa pi logout openrouter` removes the local file. Revoke the key in OpenRouter to disable it there. Other Pi subscriptions, including Google AI Ultra, have no login route here. Codex stays on the native login path. The optional Pi OpenAI API route reads only `POLYACT_PI_OPENAI_API_KEY`.

- Azure supports `AZURE_OPENAI_DEPLOYMENT_NAME_MAP`, for example `deepseek-v4-pro=team-deployment`.
- For Bedrock set `AWS_REGION` and one of `AWS_BEARER_TOKEN_BEDROCK`, `AWS_PROFILE` or `AWS_ACCESS_KEY_ID` with `AWS_SECRET_ACCESS_KEY` and optional `AWS_SESSION_TOKEN`.
- Vertex supports `GOOGLE_CLOUD_API_KEY` or application default credentials. For the latter set `GOOGLE_CLOUD_PROJECT`, `GOOGLE_CLOUD_LOCATION` and point `GOOGLE_APPLICATION_CREDENTIALS` to an absolute credentials file if outside `~/.config/gcloud/application_default_credentials.json`.
- Cloudflare requires `CLOUDFLARE_API_KEY` and `CLOUDFLARE_ACCOUNT_ID`. AI Gateway also requires `CLOUDFLARE_GATEWAY_ID`.

For a Chat Completions provider set its API base URL, such as `https://example.org/v1`. Use HTTPS except for loopback testing. Requests include conversation history, project instructions and tool results. Only select a provider you trust with that data. Keep keys out of prompts and config files.

Each Rust process starts a shared Node.js helper on the first Pi request. PolyAct uses the catalog window or a 128,000-token estimate for custom models. Adjust the window if your deployment has a lower limit. Reasoning options depend on Pi's model catalog. Hosted Responses tools, encrypted review and strict output schemas are unavailable on Pi routes.

The smaller of the Scheduler and Threads windows governs new nodes. Catalog models cap overrides at the advertised limit. If a long conversation cannot fit after switching models, pending events stay queued. Increase the smaller window or select a larger model and retry.

A text-only Scheduler can pass image references to a vision-capable Thread. Text-only Pi workers receive a notice in place of each image. The Process keeps the original attachments.

## Control access

The sandbox limits shell commands run by the agent. Commands you type with [`!`](interactive.md) run outside it. Review third-party tools and hooks separately.

Approval policy specifies when PolyAct can ask you for more access. For local editing, try `pa --sandbox workspace-write --ask-for-approval on-request`. Use `--add-dir PATH` only for additional directories you want writable. With `--ask-for-approval never`, blocked commands can fail without a prompt. The sandbox still applies.

To reuse a named permission policy, try this in a separate `audit.config.toml` without `sandbox_mode`. Launch with `pa --profile audit` and check `/permissions`. Here `audit` selects a file and `inspect` selects the policy inside it.

```toml
default_permissions = "inspect"
approval_policy = "on-request"

[permissions.inspect]
extends = ":read-only"
```

To limit variables passed to shell tools, set `inherit = "core"` under `[shell_environment_policy]`. This can hide build tools’ credentials. To filter individual variables use `[shell_environment_policy.filters]` with patterns mapped to `"include"` or `"exclude"`. Avoid combining `filters` with legacy `include_only` or `exclude` arrays.

By default, shell commands do not inherit Pi provider keys, AWS access keys and session tokens, or `GOOGLE_APPLICATION_CREDENTIALS`. If a development tool needs a specific variable, use its exact name as an `"include"` filter alongside `"*" = "include"` to preserve other inherited variables. A wildcard alone does not grant access. Values in `[shell_environment_policy.set]` still override inherited values. Shell startup files and credential files on disk can supply credentials independently.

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
