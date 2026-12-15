> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# polyact-app-server-daemon

> `polyact-app-server-daemon` is experimental and its lifecycle contract may
> change while the remote-management flow is still being developed.

`polyact-app-server-daemon` backs the machine-readable `polyact app-server`
lifecycle commands used by remote clients such as the desktop and mobile apps.
It is intended for PolyAct instances launched over SSH, including fresh developer
machines that should expose app-server with `remote_control` enabled.

## Platform support

The daemon supports Linux, macOS, and Windows using platform-specific process
and file-locking primitives. Windows startup requires a non-elevated terminal
whose host permits detached child processes.

Windows automatic attachment requires the canonical socket address to fit the
108-byte AF_UNIX limit (including its terminator). A short junction alias whose
resolved address exceeds that limit falls back to the embedded server. Use a
shorter `POLYACT_HOME` to share the daemon; discovery does not trust a mutable alias.

Shared clients use the environment inherited when the daemon started. Opening a
new terminal or clearing variables there does not clear the running daemon's
environment; per-client environment isolation is not provided.
An invocation that sets `POLYACT_EXEC_SERVER_URL` skips implicit daemon attachment
so its executor selection is preserved. If an implicitly discovered daemon cannot
initialize the connection, the TUI starts an embedded server instead. Explicit
`--remote` endpoints remain authoritative and report connection failures.

## Commands

```sh
polyact app-server daemon start
polyact app-server daemon restart
polyact app-server daemon update --from-cli
polyact app-server daemon enable-remote-control
polyact app-server daemon disable-remote-control
polyact app-server daemon stop
polyact app-server daemon version
polyact app-server daemon bootstrap --remote-control
```

On success, every command writes exactly one JSON object to stdout. Consumers
should parse that JSON rather than relying on human-readable text. Lifecycle
responses report the resolved backend, socket path, local CLI version, and
running app-server version when applicable.

## Local packages

An ordinary local terminal session uses an embedded server. An explicit remote
endpoint, cloud session or agents overview keeps its own connection policy.

PolyAct does not run a detached online updater. Bootstrap accepts a complete
local CLI package. To replace the daemon package, use
`polyact app-server daemon update --from-cli` and review the confirmation.
The command copies the package from the launching CLI. This can restart the
daemon and interrupt active work. Managed policy can disable this operation.

## Lifecycle semantics

`start` is idempotent and returns after app-server is ready to answer the normal
JSON-RPC initialize handshake on the Unix control socket.

`restart` stops any managed daemon and starts it again.

`enable-remote-control` and `disable-remote-control` persist the launch setting
for future starts. If a managed app-server is already running, they restart it
so the new setting takes effect immediately.

Top-level `polyact remote-control start` enables and persists remote control for
the managed daemon, overriding a saved disabled value. It starts or bootstraps
the daemon as needed. Plain `polyact remote-control` uses the managed daemon when
eligible; `polyact remote-control --no-daemon` runs a separate foreground server.
`polyact remote-control stop` stops the managed daemon without clearing its saved
remote-control preference.
`daemon start` and `daemon restart` use that saved preference. `daemon bootstrap`
sets it according to `--remote-control` (disabled when omitted).

`stop` sends a graceful termination request first, then force-terminates the
process after the configured grace window if it is still alive.

All mutating lifecycle commands are serialized per `POLYACT_HOME`, so a concurrent
`start`, `restart`, `enable-remote-control`, `disable-remote-control`, `stop`,
or `bootstrap` does not race another in-flight lifecycle operation.

## State

The daemon stores its local state under `POLYACT_HOME/app-server-daemon/`:

- `settings.json` for remote-control launch settings and shutdown preferences
- `app-server.pid` for the app-server process record
- `daemon.lock` for daemon-wide lifecycle serialization
