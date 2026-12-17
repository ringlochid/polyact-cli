# PolyAct CI

Use the **PolyAct checks** job as the required status after the first successful
run. A pull request runs the package and Pi checks, a focused formatting
check and the x64 GNU worktree, Git, scheduler and TUI regressions. Product pushes to main and manual **full** runs use the full matrix.
Tags are attached to the reviewed commit without starting another build.
A manual run on a tag checks its name against both Cargo and npm. The workflow never creates a release, signs artifacts or publishes
packages. It needs read-only repository access and no secrets.

| Hosted runner | Rust tests | Optimized CLI and helpers |
| --- | --- | --- |
| ubuntu-24.04 | x86_64-unknown-linux-gnu | x86_64-unknown-linux-musl |
| ubuntu-24.04-arm | aarch64-unknown-linux-gnu | aarch64-unknown-linux-musl |
| macos-15-intel | x86_64-apple-darwin | x86_64-apple-darwin |
| macos-15 | aarch64-apple-darwin | aarch64-apple-darwin |
| windows-2025 | x86_64-pc-windows-msvc | x86_64-pc-windows-msvc |
| windows-11-arm | aarch64-pc-windows-msvc | aarch64-pc-windows-msvc |

The workflow restores and checks annotated source inputs before using them.
On disposable runners, rust.py selects the native Rust host and appends an
ephemeral Cargo source replacement to polyact-rs/.cargo/config.toml. The
exact locked V8 commit is checked out without Chromium submodules and uses
the pinned prebuilt library and bindings. Use a fresh checkout for each job.

Tests use the local Pi model fixtures. The product suite covers Git,
worktrees, scheduler, interruptions, MCP and AWS auth. Linux runs real
Rust tests with glibc. Both Linux release jobs use the musl toolchain,
static ripgrep 16.0.0 and the self-contained bwrap source package. ARM64
uses [the upstream musl build](https://github.com/BurntSushi/ripgrep/releases/tag/16.0.0)
with its archive hash in stage.py. New ripgrep versions need the ARM64
override and the other target pins updated together.

## Verifying a candidate

Each native job builds its own target and exercises the launcher and Pi.
It checks executable headers, exact helper lists, notices, bwrap source
and the bytes in the portable archive. Linux rejects executables with an
ELF interpreter. Windows uses ZIP and Unix uses tar.gz.

The installer jobs consume the same seven npm archives, then verify their
digests and manifests. Each job installs the entry package from a temporary
loopback registry, confirms that npm fetched only the matching runtime,
runs both commands, lists the Pi catalog and searches without system rg.
Each tests an upgrade from a fixture and uninstalls it. Linux repeats the
installation in Alpine. The original two-platform smoke test remains the
default without the --six-platforms flag.

After a complete green run, download npm-cli and the six npm platform
artifacts to ci-out in a fresh checkout, preserving their files side by side.
Use Python 3.11+ with assertions enabled and native Node 22.19.0 or later.

~~~sh
python prepare_source.py
python prepare_source.py --check
python .github/ci/stage.py verify
python polyact-cli/tests/registry_smoke.py ci-out --six-platforms
~~~

Compare ci-out/SHA256SUMS to the candidate-checksums artifact and retain
the run ID and commit. The runtime artifacts also contain individual
checksums. Staging artifacts expire after three days. Any failure in
**PolyAct checks** invalidates the entire candidate, including artifacts
created before the failure. Separately review third-party notices before
redistribution. Existing npm versions are immutable. A new platform
matrix needs a fresh version for the entry package and runtime packages.

The [upstream CI](https://github.com/openai/codex/blob/rust-v0.178.0/.github/workflows/rust-ci-full.yml)
and [release matrix](https://github.com/openai/codex/blob/rust-v0.178.0/.github/workflows/rust-release.yml)
informed this setup. The job list describes test targets. Announce support
only after successful hosted execution and installation on each target.

## Publishing a new version

Ordinary product pushes also test both public x64 installers and the current
npm version. The expected version comes from the checked-in shell installer.
Bump the workspace, local Cargo.lock entries and polyact-cli/package.json in
the release commit. Keep the installer pins at the previous version until
the new archives are public.

When regression checks already cover the runtime sources, use a release
commit with `[skip ci]` and manually dispatch `scope=release` on that commit.
This mode packages and tests all six targets, without repeating the separate
Rust regression jobs or checking the previous public installers. Require
successful regression evidence and successful candidate checks before
publishing. Use a full run if the runtime sources have changed.

After publishing the release and all seven npm packages, update both public
installers, documentation and the website. If using `[skip ci]` again,
dispatch Pages separately. On the updated main branch, run PolyAct CI with
`scope=online` and `release_run` set to the successful candidate run ID
before the artifacts expire. This compares the release commit with the
lightweight tag, verifies the registry against the original packages, tests
npm on all targets (including Alpine on Linux), and runs each native
installer twice to check initial and repeat installation. No Rust build runs.
