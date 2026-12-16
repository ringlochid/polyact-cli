[Documentation](README.md) · [简体中文](../zh-CN/cli.md)

# Command-line reference

Run these commands in your shell. `pa` and `polyact` launch the same program. Inside a session, use [slash commands and shortcuts](interactive.md). Replace `<required>` and `[optional]` arguments without the brackets. Quote prompts and paths containing spaces.

[Sessions](#sessions) · [Options](#options) · [Scripts and reviews](#scripts-and-reviews) · [Login and features](#login-and-features) · [MCP](#mcp) · [Plugins](#plugins) · [Diagnostics](#diagnostics) · [Sandbox](#sandbox) · [Services](#services) · [Internal commands](#internal-commands)

```sh
pa --version
pa --help
pa help resume
pa exec --help
pa mcp add --help
```

## Sessions

| Command | Effect |
| --- | --- |
| `pa [PROMPT]` | Start an interactive session, optionally with a request. See [working in a session](usage.md). |
| `pa agents` | Browse and switch sessions in the command center. Supports `--cloud`, `--env`, `--remote`, `--remote-auth-token-env`, `--no-daemon` and `--no-alt-screen`. Here `-C`, `--cd <DIR>` sets the directory for new remote tasks. |
| `pa resume [ID] [PROMPT]` | Resume by UUID or exact name, or open the picker. Use `--include-non-interactive` to include script runs in the picker and `--last`. |
| `pa fork [UUID] [PROMPT]` | Branch a saved single conversation (S). Omit the UUID for a picker. For P, use `/fork` in the interactive session. |
| `pa queue --thread <ID> --message <TEXT>` | Queue by session UUID or exact name. Add `--resume` to try to resume on the daemon or selected server. A warning can mean the message was queued but resuming failed. Supports `--remote`, `--remote-auth-token-env`, `-p`, `--strict-config` and `-C`. |
| `pa archive <ID>` | Archive by UUID or session name, keeping history. |
| `pa unarchive <ID>` | Restore an archived session. |
| `pa delete <ID>` | Permanently delete by UUID or name, including the P journal and saved tool output. `--force` skips confirmation and requires a UUID. |

For `resume` and `fork`, `--last` selects the latest match and treats the next argument as a prompt. `--all` searches across directories. For example, `pa resume --all --include-non-interactive` also lists script runs from other projects.

## Options

Use session options after the command they apply to. Parsing a flag does not guarantee that the selected mode supports it. In particular, the global mode flags appear in nested help even where dispatch rejects them.

| Option | Effect |
| --- | --- |
| `pa help [COMMAND]…` · `-h, --help` | Show command help. Use `-h` for the short form. Nested groups also accept `help`, such as `pa plugin marketplace help add`. |
| `-V, --version` | Print the CLI version. |
| `--scheduler` · `--no-scheduler` | Mutually exclusive. Select P (default) or S for new local `pa` and `pa exec` sessions. Accepted on their local resume paths, which **keep the saved mode**. Omit both for all other commands, remote and cloud sessions. |
| `-c, --config <key=value>` | Deprecated, repeatable. Dotted keys accepted. Values parse as TOML, falling back to strings. Prefer [configuration files](configuration.md) or dedicated flags. |
| `--enable <FEATURE>` · `--disable <FEATURE>` | Repeat to override known feature switches for this launch. |
| `--strict-config` | Reject unknown config fields. Supported for sessions, queue, archive, unarchive, delete, exec, review, exec-server and the bare app server. For `agents` and `doctor` place it before the command. |

### Session and execution options

The following options apply to `pa`, `resume`, `fork` and `exec` subject to the restrictions shown. The archive, unarchive and delete parsers also accept shared execution options. For those operations use the session ID, profile, directory or server to locate the session.

| Option | Effect |
| --- | --- |
| `-i, --image <FILE>` | Attach images. Repeat or separate paths with commas. |
| `-m, --model <MODEL>` | Select a model. In remote `exec`, explicit model and reasoning-effort overrides persist on the remote thread. |
| `--oss` · `--local-provider <NAME>` | Use a local provider, `ollama` or `lmstudio`. With only `--oss`, use the configured default or select a provider. |
| `-p, --profile <NAME>` | Layer `$POLYACT_HOME/<name>.config.toml` over user settings. See [file priority](config-reference.md). |
| `-C, --cd <DIR>` | Set the working root. |
| `--worktree` | New managed Git worktree. Only for new local sessions, `pa fork <UUID>`, `pa exec` and `pa exec fork`. Resume and review reject it. In `exec` it conflicts with `--ignore-user-config` and `--ephemeral`. |
| `--add-dir <DIR>` | Request an additional writable directory. Repeat for more directories. |
| `-s, --sandbox <MODE>` | Restrict agent shell commands to `read-only` or `workspace-write`. `danger-full-access` removes sandbox isolation. |
| `--approve-for-me` | Use automatic review with a workspace-write sandbox. Conflicts with `--sandbox` and the full bypass. Interactive scope is the initial conversation, or the entire `pa agents` session if set before `agents`. Hidden alias `--not-so-yolo`. |
| `--dangerously-bypass-approvals-and-sandbox` | **Disables confirmations and sandboxing.** Only for externally isolated environments. Hidden alias `--yolo`. |
| `--dangerously-bypass-hook-trust` | Skip the saved trust requirement for enabled hooks for this run. Only for automation that already verifies hook sources. |
| `--remote <ADDR>` · `--remote-auth-token-env <VAR>` | Connect to an existing app server. Interactive addresses include `ws://host:port`, `wss://host:port`, `unix://` and `unix://PATH`. Pass the name of the WebSocket token variable. Also available on queue and archive operations, including delete. |
| `--cloud` · `--env <ID>` | Request a configured cloud session and optionally select a saved environment. Requires a compatible backend. Local scheduling is unavailable. |

### Interactive options

| Option | Effect |
| --- | --- |
| `-a, --ask-for-approval <POLICY>` | `on-request` lets the model request approval. `never` returns failures without prompting. Sandbox limits remain in effect. |
| `--search` | Enable live web search. |
| `--no-alt-screen` | Keep terminal scrollback in inline mode. |
| `--no-daemon` | Run without the shared background server. |

## Scripts and reviews

```sh
pa exec --sandbox read-only "Find the test entry points"
pa exec --json -o answer.md "Explain the failing test"
pa review --uncommitted
```

| Command | Effect |
| --- | --- |
| `pa exec [PROMPT]` | Alias `pa e`. Use `-` or omit the prompt to read stdin. With a prompt, piped data is appended in a `<stdin>` block. Check for sensitive input. |
| `pa exec resume [ID] [PROMPT]` | Continue by UUID or name, or use `--last` with optional `--all`. A missing match with `--last` can start a new session. |
| `pa exec fork <ID> [PROMPT]` | Fork an S conversation by UUID or name. Use `-` to supply the follow-up from stdin on fork or resume. |
| `pa review [PROMPT]` | Run a non-interactive review. Also accepts `--strict-config` and `--trust`. |
| `pa exec review [PROMPT]` | Review with script options such as `--json` and `-o`. |

For either review command choose one of `--uncommitted` (staged, unstaged and untracked changes), `--base <BRANCH>` (compare with a branch), `--commit <SHA>` (review one commit) or custom instructions (`-` reads stdin). Only `--commit` accepts `--title <TITLE>` for the summary.

Place shared options such as `-s`, `-C`, `-p` and `--color` before the nested command, for example `pa exec -s read-only review --base main`. See [automation](automation.md) for event handling and schema validation.

| Option | Effect |
| --- | --- |
| `--json` | Stream JSON Lines events to stdout. Hidden alias `--experimental-json`. |
| `-o, --output-last-message <FILE>` | Write the final reply to a file. |
| `--output-schema <FILE>` | Constrain the reply with JSON Schema. Use `pa --no-scheduler exec --output-schema <FILE> "Summarize the tests"`. P and review reject this flag. |
| `--color <WHEN>` | Color output `always`, `never` or `auto` (default). |
| `--thread-source <SOURCE>` | Label a new or forked thread, for example `user` or `subagent`. |
| `--cyber-access-program <PROGRAM>` | Experimental OpenAI-only access selection. Values are `standard`, `daybreak_blue` and `daybreak_red`. Defaults to the server setting. Review rejects it and fork requires a prompt. |
| `--skip-git-repo-check` | Allow execution outside a Git checkout. |
| `--trust` | Persist project trust, including MCP commands outside the sandbox, even with `--ephemeral`. Does not override explicit distrust. |
| `--ephemeral` | Skip a resumable session record. P can still use a temporary directory. |
| `--ignore-user-config` | Skip `$POLYACT_HOME/config.toml`. Authentication still uses `POLYACT_HOME`. |
| `--ignore-rules` | Skip user and project execution-policy `.rules` files. |

### Remote and cloud limits

- `pa exec --remote <ADDR>` and `pa exec --cloud` support new requests and `resume <UUID>`. Omit `--last`, `--all`, `fork` and `review`. Choose one backend.
- Remote scripts accept prompts, model and reasoning-effort overrides and output controls such as `--json` and `-o`. Configure permissions on the server. Image input and `--output-schema` are unavailable. The interactive client cannot combine `--remote` and `--no-daemon`.
- Cloud sessions use server-managed permissions. Omit local provider, profile, permission and worktree options. Cloud cannot fork. Cloud resume keeps the saved model and environment, so omit `--model` and `--env`. Cloud scripts also reject `--trust`, `--ephemeral`, `--ignore-rules`, `--thread-source`, `--cyber-access-program` and `--output-schema`.

## Login and features

| Command | Effect |
| --- | --- |
| `pa login` | Sign in with a browser, or choose a single method below. See [sign-in examples](getting-started.md). |
| `pa login --device-auth` | Enter a one-time code in a browser on another device. |
| `pa login --with-api-key` | Read an API key from stdin. |
| `pa login --with-access-token` | Read an access token from stdin. Keep secrets out of arguments and shell history. |
| `pa login status` | Check the native login. |
| `pa logout` | Remove saved native login credentials. |
| `pa features list` | Show known switches, stages and effective states. |
| `pa features enable <FEATURE>` | Save an enabled switch in `config.toml`. |
| `pa features disable <FEATURE>` | Save a disabled switch in `config.toml`. |
| `pa completion [SHELL]` | Print completions for `bash` (default), `elvish`, `fish`, `powershell` or `zsh`. |

### Pi commands

The [Pi-enabled npm launcher](getting-started.md#install-the-cli) handles these commands directly. Put `pi` immediately after `pa` or `polyact`. The native `--help` output omits them.

| Command | Effect |
| --- | --- |
| `pa pi list [filter]` | Show matching model IDs, protocols, context windows and key variable names offline. Try `pa pi list google`. |
| `pa pi login openrouter` | Open the printed link in a browser on this machine. The key is stored in plain text at `~/.polyact-pi/openrouter.key`. An explicit `OPENROUTER_API_KEY` takes precedence. |
| `pa pi logout openrouter` | Delete the local key file. To revoke the key, use your OpenRouter account. |

Start a session with `pa --model pi/<provider>/<model>`. See [provider settings](configuration.md#use-a-pi-model).

## MCP

Use `pa mcp` to manage server configurations. Verify the tools inside a session with `/mcp verbose` and a read-only request. See [extensions](extensions.md).

| Command | Effect |
| --- | --- |
| `pa mcp list [--json]` | List configured servers, optionally as JSON. |
| `pa mcp get <NAME> [--json]` | Inspect a server configuration. |
| `pa mcp add <NAME> --url <URL>` | Add a Streamable HTTP server. `--bearer-token-env-var <VAR>` names the environment variable containing its token. |
| `pa mcp add <NAME> -- <COMMAND>…` | Launch a local stdio server. Set repeatable `--env <KEY=VALUE>` before `--`. Arguments after `--` belong to the server. |
| `pa mcp login <NAME>` | Sign in via OAuth. `--scopes <A,B>` requests scopes. `--no-browser` prints the authorization URL and accepts the callback URL manually. |
| `pa mcp logout <NAME>` | Disconnect OAuth credentials. |
| `pa mcp remove <NAME>` | Remove the server configuration. |

For HTTP `add`, `--oauth-client-id <ID>` selects a pre-registered client. `--oauth-client-secret <SECRET>` requires the ID and can expose the secret in shell history. `--oauth-resource <RESOURCE>` sets the OAuth resource. For HTTP `add` and `login`, `--oauth-client-registration <MODE>` selects `auto`, `cimd` or `dcr` for this login only.

## Plugins

Every operation under `pa plugin` and `pa plugin marketplace` accepts `--json`. For add and remove, use `PLUGIN@MARKETPLACE` or `PLUGIN` with `-m`, `--marketplace <NAME>`.

OpenAI provides the default remote marketplace (`openai-curated-remote`). Sign in with ChatGPT to access it.

| Command | Effect |
| --- | --- |
| `pa plugin list` | List plugins. Filter by `-m`, `--marketplace <NAME>`. `--available --json` includes uninstalled plugins. |
| `pa plugin add <PLUGIN@MARKETPLACE>` | Install a plugin from a configured or remote marketplace. |
| `pa plugin remove <PLUGIN@MARKETPLACE>` | Uninstall a plugin and remove its local cache. |
| `pa plugin marketplace list` | Show considered marketplaces and their roots. |
| `pa plugin marketplace add <SOURCE>` | Use a local path, `owner/repo[@ref]`, HTTPS or SSH Git URL. For Git, `--ref <REF>` selects a revision and repeatable `--sparse <PATH>` selects checkout paths. |
| `pa plugin marketplace upgrade [NAME]` | Refresh a configured Git marketplace snapshot, or all Git marketplaces if omitted. |
| `pa plugin marketplace remove <NAME>` | Remove a configured source. |

## Diagnostics

| Command | Effect |
| --- | --- |
| `pa doctor` | Check installation, config, auth and runtime. `--network-only` limits checks to configuration and connectivity. `--json` emits a redacted report. Human output supports `--summary` for totals and groups, `--all` for full lists, `--no-color` and `--ascii`. See [troubleshooting](troubleshooting.md). |
| `pa debug models` | Print the model catalog as JSON. `--bundled` skips refresh and reads the built-in catalog. |
| `pa debug prompt-input [PROMPT]` | Show model input as JSON. Optionally attach `-i`, `--image <FILE>`. Output may contain private instructions or project content. |
| `pa debug app-server send-message-v2 <USER_MESSAGE>` | Send a test message through the v2 app-server protocol. This can invoke the model. |
| `pa migrate-rollouts` | Inspect legacy history for migration to paginated storage. `--apply` writes changes. Repeat `--thread <UUID>` to limit scope. `--max-mib-per-second <N>` caps total throughput with a positive integer. `--verbose` reports each record, `--json` prints the full report. |
| `pa migrate-nfs-db` | Experimental. **Replaces SQLite databases in place** using DELETE journal mode and retains WAL backups. Stop all clients on every host during migration. Requires cross-client POSIX locking. `--staging-dir <DIR>` selects local scratch space, defaulting to the system temp directory. |

## Sandbox

`pa sandbox [OPTIONS] -- <COMMAND>…` runs a command under the host sandbox. Choose a named permission profile or provide a sandbox state. See the [platform arguments](../../polyact-rs/cli/src/lib.rs).

| Option | Effect |
| --- | --- |
| `-P, --permission-profile <NAME>` | Select named permissions. Hidden alias `--permissions-profile`. Lowercase `-p`, `--profile <NAME>` loads a config profile. |
| `-C, --cd <DIR>` · `--include-managed-config` | Use a specific directory for resolution and execution, or include managed requirements. Both require `-P`. |
| `--sandbox-state-json <JSON>` | Apply state from `codex/sandbox-state` directly. Conflicts with `-P`, `-C` and `--include-managed-config`. |
| `--sandbox-state-readable-root <DIR>` · `--sandbox-state-disable-network` | Add readable roots (repeatable) or disable direct network access. Both require `--sandbox-state-json`. |
| `--transparent-tcp` | Linux only. Route outbound TCP through the managed SOCKS proxy. |
| `--allow-unix-socket <PATH>` · `--log-denials` | macOS backend only. Permit a Unix socket path (repeatable) or log sandbox denials. Availability depends on the build. |

| Command | Effect |
| --- | --- |
| `pa sandbox setup --elevated` | Windows only. Add `--current-user` or `--user <USER> --polyact-home <DIR>`. Provisions the sandbox and saves the elevated setting. |
| `pa sandbox uninstall` | Windows administrator operation. Stop legacy clients and provisioning first. Removes legacy machine-wide sandbox accounts and network rules. Preserves PolyAct home and filesystem permissions. |

## Services

These experimental commands are for integrations and managed deployments. A normal local session starts its own services as needed. Keep listening endpoints private and protect pairing codes and credentials.

### App server

| Command | Effect |
| --- | --- |
| `pa app-server` | Run the [application protocol server](../../polyact-rs/app-server/README.md). See startup options below. |
| `pa app-server proxy` | Relay stdio to the control socket. `--sock <PATH>` selects a Unix socket. |
| `pa app-server generate-ts --out <DIR>` | Write TypeScript bindings. `-o` abbreviates `--out`. `-p`, `--prettier <PATH>` selects a formatter. `--experimental` includes experimental protocol fields and methods. |
| `pa app-server generate-json-schema --out <DIR>` | Write the JSON Schema bundle. Accepts `-o` and `--experimental` as above. |

| Option | Effect |
| --- | --- |
| `--listen <URL>` · `--stdio` | Default `stdio://`. Other values are `unix://`, `unix://PATH`, `ws://IP:PORT` and `off`. `--stdio` selects stdio and conflicts with `--listen`. |
| `--print-startup-config` | Validate configuration and print requirements as JSON without launching the service. |
| `--startup-sign-out` · `--startup-oauth` | Sign out of managed auth before loading requirements, or handle startup OAuth requests over stdio. |
| `--startup-client-info <JSON>` | Set the client identity for config and auth requests. |
| `--cloud-skills-snapshot <PATH>` | Load a frozen skills snapshot from JSON. |
| `--code-mode-host <URL>` | Connect to a remote code-mode host. |
| `--analytics-default-enabled` | Enable analytics by default. Explicit config can opt out. |

### Daemon and remote control

| Command | Effect |
| --- | --- |
| `pa app-server daemon bootstrap` | Install persistent local service management for SSH use. `--remote-control` enables remote control at launch. |
| `pa app-server daemon start` | Start the local daemon if needed. |
| `pa app-server daemon restart` | Restart the daemon. |
| `pa app-server daemon stop` | Stop the daemon. |
| `pa app-server daemon version` | Print CLI and running service versions as JSON. |
| `pa app-server daemon update --from-cli` | Copy and pin the local CLI package for the daemon. `-y`, `--yes` skips replacement confirmation. Online updates are unavailable. |
| `pa app-server daemon enable-remote-control` | Enable remote control for the running managed daemon and future starts. |
| `pa app-server daemon disable-remote-control` | Disable it now and for future starts. |
| `pa remote-control` | Start remote control using a daemon when eligible. `--no-daemon` runs in the foreground until Ctrl+C and conflicts with subcommands. `--json` requests JSON and also selects foreground mode on the bare command. |
| `pa remote-control start` | Start the daemon with remote control enabled. This and the next two commands support `--json`. |
| `pa remote-control stop` | Stop the daemon itself. |
| `pa remote-control pair` | Print a short-lived pairing code. |

### Execution server

| Command | Effect |
| --- | --- |
| `pa exec-server` | Run a standalone execution service. `--listen <URL>` selects `ws://IP:PORT` (default transport), `stdio`, `stdio://` or `stdio-mux`. `--concurrent-requests <N>` limits requests per connection (default `1`). |
| `pa exec-server forward --remote <URL> --environment-id <ID> --connect <URL>` | Register an existing WebSocket execution service at the `--connect` URL. Forwarding requires Noise transport and excludes `--listen` and ChatGPT token input. |

| Option | Effect |
| --- | --- |
| `--remote <URL>` · `--environment-id <ID>` · `--name <NAME>` | Register at a remote base URL with a required environment ID and optional display name. A simultaneous listener requires Noise and `ws://IP:PORT`. |
| `--remote-transport <MODE>` | `noise` (default) or `direct`. Direct requires `--aws-sigv4` and vice versa. |
| `--use-agent-identity-auth` | Use Agent Identity via `POLYACT_ACCESS_TOKEN` for registration. Select only one registration credential source. |
| `--registration-bearer-stdin` · `--executor-credential-stdin` | Read a single registration token or rotating executor credentials from stdin. The rotating mode exits when the pipe closes. |
| `--chatgpt-token-stdin` · `--chatgpt-account-id <ID>` | Read a ChatGPT access token for HTTPS registration. An explicit account ID must agree with the token claim if present. |
| `--aws-sigv4` | Sign direct registration and handshake requests. `--aws-profile <NAME>` selects the profile, `--aws-region <REGION>` overrides SDK resolution, `--aws-service <NAME>` defaults to `execute-api`. |
| `--exit-on-stdin-close` | Exit remote registration when the parent closes stdin. |
| `--linux-sandbox-pid-namespace <MODE>` | `isolate` (default) or `inherit`. Inheritance permits signals to other processes of the same user. Use only in dedicated environments. |
| `--linux-sandbox-transparent-tcp` | Route managed Linux sandbox TCP via SOCKS. |
| `--tcp-upstream-proxy <HOST:PORT>` | Require an HTTP CONNECT proxy for raw TCP from the managed SOCKS listener. |
| `--proxy-private-ips-via-upstream` | Allow eligible private addresses via upstream. Direct fallback is possible. Loopback stays local. |

### WebSocket authentication

For incoming WebSocket connections on `pa app-server` and `pa exec-server`. Execution server registration (`--remote`) and `forward` reject listener authentication options.

| Option | Effect |
| --- | --- |
| `--ws-auth capability-token` | Choose one of `--ws-token-file <PATH>` (absolute path) or `--ws-token-sha256 <HEX>` (64 hexadecimal characters). |
| `--ws-auth signed-bearer-token` | Requires `--ws-shared-secret-file <PATH>` (absolute). For JWT validation set `--ws-issuer <ISSUER>`, `--ws-audience <AUDIENCE>` and `--ws-max-clock-skew-seconds <N>` as needed. |

## Internal commands

<details>
<summary>Hidden entry points and compatibility flags</summary>

The [CLI dispatcher](../../polyact-rs/cli/src/main.rs) reserves the following names. They can change without notice. Keep credentials, traces and proxy dumps private.

| Command | Effect |
| --- | --- |
| `pa update` | Reports that online updates are unavailable. Follow the [update instructions](getting-started.md#update-or-roll-back). |
| `pa git-credential <OPERATION>` | Git credential-helper interface for `get`, `store`, `erase` and `capability`. |
| `pa execpolicy check --rules <PATH> <COMMAND>…` | Evaluate execution rules. `-r` abbreviates repeatable `--rules`. `--pretty` formats JSON. `--resolve-host-executables` considers host executable definitions when matching absolute paths. |
| `pa debug trace-reduce <TRACE_BUNDLE>` | Reduce a trace to `state.json`. `-o`, `--output <FILE>` changes the destination. |
| `pa debug clear-memories` | **Resets local memory state.** This is destructive. |
| `pa app-server generate-internal-json-schema --out <DIR>` | Write internal schemas. Short form `-o`. |
| `pa app-server daemon pid-update-loop` | Background package manager loop. `--check-package-ownership` probes support and `--restore-release <ID>` selects a restoration. |
| `pa tcp-tunnel` | Internal connection helper. `--proxy-url` selects the gateway, `--environment-id` and `--port` identify the endpoint, `--transport` selects `auto`, `connect` or `websocket`. `--target` and `--token-file` are for legacy handoffs. |
| `pa responses-api-proxy` | Internal Responses proxy. `--port`, `--server-info` and `--http-shutdown` control listener, startup metadata and shutdown. `--upstream-url` selects the upstream and `--dump-dir` records sensitive request and reply data. |

Additional hidden options

| Option | Effect |
| --- | --- |
| `pa login` | `--api-key` is retired. `--experimental_issuer` and `--experimental_client-id` are OAuth issuer and client overrides. |
| `pa doctor` | `--probe-filesystem-path` isolates a filesystem probe. `--feedback` limits integrity scans for attachments. |
| `pa app-server` | `--remote-control` applies to one process. `--managed-daemon` saves loaded threads on shutdown. `--plugin-mcp-launch-cwd` and `--mcp-launch-cwd` carry working-directory mappings. |
| `pa responses-api-proxy` | `--github-oidc` selects workload identity. `--oidc-audience`, `--identity-provider-id` and `--service-account-id` identify its audience, provider and account. `--github-oidc-request-url` must come from the trusted runner. |

</details>
