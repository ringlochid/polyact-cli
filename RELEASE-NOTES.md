# PolyAct 0.177.5

PolyAct coordinates coding tasks across threads in a terminal. You can keep
asking questions while work runs and inspect the evidence behind a result.

## Changes since 0.177.5-rc.1

- **Interrupt deliberately.** During a running scheduler turn, pressing
  Ctrl+C or Esc in the main prompt opens a confirmation menu. Keep the
  default selection to continue working. Search and other dialogs retain
  their own shortcuts.
- **Reuse workspaces after a squash.** Once the squash is committed, PolyAct
  checks that the worker's changed paths match the committed result before
  reclaiming an idle, clean worktree. It preserves the original commits on
  a local archive branch. See [cleanup and explicit confirmation](docs/en/usage.md#after-a-squash-merge)
  for changes rewritten during integration.
- **Bound legacy MCP HTTP responses.** This version also updates the MCP
  and AWS dependencies. Only enable trusted MCP services and authorization
  providers. Review outbound access on the local host, remote executor and
  any forwarding proxy.
- The [source and license guide](UPSTREAM.md) lists the additional native
  notices and explains how to prepare the source tree offline before building.

## Installation

Use Node.js 22.19.0 or newer and npm with optional dependencies enabled.
The two targets for this version are Windows x64 with the MSVC runtime
and Linux x64 with glibc 2.39 or newer and OpenSSL 3. Windows executables
are unsigned. The Linux sandbox requires libcap.so.2 and unprivileged user
namespaces. See the [installation guide](docs/en/getting-started.md).

After the npm packages for this version are published, install or upgrade with

```sh
npm install -g @polyact/cli@0.177.5
pa --version
```

Check that the output includes `0.177.5` with no prerelease suffix. Both
`pa` and `polyact` launch the same application. The package includes ripgrep
and the Pi provider bridge. Provider authentication and usage charges depend
on the selected model.
