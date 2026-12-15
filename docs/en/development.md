[Documentation](README.md) · [简体中文](../zh-CN/development.md)

# Develop PolyAct

Before building or testing from source, run `python prepare_source.py` once at the repository root with Python 3.11+. See [source preparation](../../UPSTREAM.md#source-preparation).

## Build a local CLI package

Run from the repository root with Git, Python 3.11+, rustup and a native C/C++ toolchain. The [Rust workspace](../../polyact-rs/rust-toolchain.toml) pins Rust 1.99.1. Allow network access for dependencies, matching V8 binaries and bindings, and ripgrep on a fresh build.

**Linux with glibc** — Install `pkg-config` and the libcap development files (`libcap-dev` on Debian/Ubuntu) for the [bubblewrap build](../../polyact-rs/bwrap/build.rs). The builder defaults to musl on Linux. Select the native GNU target explicitly. For ARM64 replace `x86_64-unknown-linux-gnu` with `aarch64-unknown-linux-gnu`.

```sh
python3 scripts/build_polyact_package.py --target x86_64-unknown-linux-gnu --package-dir ./dist/polyact --archive-output ./dist/polyact.tar.gz
```

**Windows PowerShell** — Use the MSVC Rust toolchain, Visual Studio C++ Build Tools and a Windows SDK.

```powershell
python scripts/build_polyact_package.py --package-dir .\dist\polyact --archive-output .\dist\polyact.zip
```

Check for `dist/polyact/polyact-package.json` and the archive beside the `polyact` directory. [Install the archive and try a session](getting-started.md#native-archive). Keep the manifest, executables and helpers together. For another build, choose fresh output paths or use `--force` only to replace known build outputs. See the [builder](../../scripts/polyact_package/README.md) for prebuilt inputs and the [optional private npm package](../../polyact-cli/scripts/README.md) for local npm installation.

To test a build without replacing your installation, run `./dist/polyact/bin/polyact --version` on Linux or `.\dist\polyact\bin\polyact.exe --version` in PowerShell. Use the same path with `--help` to inspect the commands. For a separate profile and history, set `POLYACT_HOME` to an existing empty private directory in that shell before signing in.

## Trace a request

| Question | Where to look |
| --- | --- |
| How does the CLI choose a mode? | [CLI dispatch](../../polyact-rs/cli/src/main.rs) routes interactive sessions and [non-interactive runs](../../polyact-rs/exec/src/lib.rs). |
| Who runs a process? | The [driver](../../polyact-rs/core/src/polyact/driver.rs) runs scheduler turns and workers. The [engine](../../polyact-rs/core/src/polyact/engine.rs) coordinates state changes. |
| How are questions assigned? | [Wake](../../polyact-rs/core/src/polyact/wake.rs) validates sends and decisions. [State](../../polyact-rs/core/src/polyact/state.rs) applies them when the scheduler turn commits. |
| What can a thread see? | [Context](../../polyact-rs/core/src/polyact/context.rs) keeps thread history. [Mounts](../../polyact-rs/core/src/polyact/mounts.rs) track how much each reader has retrieved. |
| How is history shortened? | [Rendering](../../polyact-rs/core/src/polyact/render.rs) prepares the input. [Log summaries](../../polyact-rs/core/src/polyact/render/summary.rs) preserve recent user quotes alongside the summary. |
| What survives a restart? | The [store](../../polyact-rs/core/src/polyact/store.rs) records consumed events and effects together in the [journal](../../polyact-rs/core/src/polyact/journal.rs). |
| Where do edits land? | [Workspaces](../../polyact-rs/core/src/polyact/workspace.rs) manage Git worktrees. [Tests](../../polyact-rs/core/src/polyact/workspace/tests.rs) cover branch reuse and ignored files. |
| How does the terminal display it? | Follow the [app server](../../polyact-rs/app-server/README.md) into the [terminal UI](../../polyact-rs/tui/src/). |

For projects that need a Git-ignored fixture in a worker's new worktree, list
its exact repository-relative path in `.worktreeinclude` at the root, one file
per line. [The copy step](../../polyact-rs/core/src/polyact/workspace/include.rs)
checks that each file is ignored. Avoid secrets, globs and symlinks.

## Test a change

Run `just` recipes from the root. Windows recipes need PowerShell 7 (`pwsh`). Choose checks that cover the files you changed.

| Change | Check |
| --- | --- |
| Scheduling or history | `just test -p polyact-core` uses cargo-nextest. Install it with `cargo install --locked cargo-nextest` if needed. |
| CLI or terminal | `just test -p polyact-cli` or `just test -p polyact-tui`. Exercise the affected mode in a local package. |
| Configuration schema | Run `just write-config-schema` and review changes to the [schema](../../polyact-rs/core/config.schema.json) alongside the new defaults. |
| Packaging or installation | `python -m unittest discover -s scripts/install` uses temporary fixtures. Use `python3` on Linux. Install npm for the optional tarball test. |
| Formatting | `just fmt-check` checks sources with rustfmt, Just, DotSlash and uv. Check Markdown links and examples separately. |

## Propose a change

Describe the user-visible problem and the smallest way to reproduce it. Include a regression test where practical. For scheduler changes, check what happens after a follow-up and a resume. Update the English and Chinese guides together. Report your platform, commands run and any skipped checks. Remove credentials and private session data from examples and logs.
