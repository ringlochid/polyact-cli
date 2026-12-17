# Install PolyAct

For source builds, sign-in and a first session, see the getting started guide
([English](../../docs/en/getting-started.md) · [简体中文](../../docs/zh-CN/getting-started.md)).

## Standalone install

The [Linux and macOS](../../install.sh) and [Windows](../../install.ps1) scripts at the
repository root fetch the v0.177.6 GitHub Release over HTTPS and check the
archive against the SHA-256 pinned in each script. They extract only the
native runtime, ripgrep, sandbox helpers and licence materials. For Pi use npm.
These URLs require a public repository and public release assets.

- Linux and macOS (x64 and ARM64) require curl, tar and sha256sum or shasum.
  The installer uses `~/.local/share/polyact-native/0.177.6/bin` and updates
  your shell startup file. Open a new terminal or run the printed PATH command.
- Windows x64 and ARM64 require 64-bit PowerShell and Windows tar.exe. The installer uses
  `%LOCALAPPDATA%\Programs\PolyActNative\0.177.6\bin`, updates the user PATH
  and activates the commands in the current PowerShell session. Sign out and
  back in if another terminal still uses the previous PATH.

Set `POLYACT_NO_MODIFY_PATH=1` to manage PATH yourself. To uninstall, remove
the corresponding PATH entry and the version directory after exiting PolyAct.
See the [platform requirements](../../docs/en/getting-started.md#install-the-cli)
for Linux sandbox requirements and Windows signing status.

## Local installer and authenticated downloads

Local packages install offline. Both local and release installations
leave shell profiles, system PATH, Codex installations and login files alone.
Keep the scripts together. Installation uses Python 3.9 or newer from the
local machine. The installed launchers do not require Python.

### Download with GitHub CLI

From the repository root, run `sh scripts/install/install.sh --release` on Linux or macOS
or `.\scripts\install\install.ps1 -Release` in Windows PowerShell.

Use Python 3.9+ and GitHub CLI (`gh`) with access to this repository.
The installer downloads the matching v0.177.6 archive, verifies its pinned
SHA-256 and installs only the native runtime, including ripgrep and sandbox
helpers. For Pi models use [npm](../../README.md#quickstart).
The [platform requirements](../../docs/en/getting-started.md#install-the-cli)
still apply. Add the printed bin directory to PATH in future shells.
The rollback commands below apply to this Python installer only.

## Install or upgrade

Run from the repository root with a trusted local package directory, ZIP or
`.tar.gz` archive. To build first, use the commands below with Python 3.11 or
newer and the repository's Rust toolchain. Omit the build step for a local archive.

### Linux and macOS

This build example targets x86-64 Linux with glibc. For ARM64 Linux with glibc
use `--target aarch64-unknown-linux-gnu`. For native macOS or musl Linux,
omit the target flag and its value.

```sh
python3 scripts/build_polyact_package.py --target x86_64-unknown-linux-gnu --package-dir ./dist/polyact --archive-output ./dist/polyact.tar.gz
sh scripts/install/install.sh ./dist/polyact.tar.gz
export PATH="$HOME/.local/share/polyact/bin:$PATH"
polyact --version
pa --help
```

### Windows PowerShell

```powershell
python scripts/build_polyact_package.py --package-dir .\dist\polyact --archive-output .\dist\polyact.zip
.\scripts\install\install.ps1 -Package .\dist\polyact.zip
$env:Path = "$env:LOCALAPPDATA\Programs\PolyAct\bin;$env:Path"
polyact --version
pa --help
```

The PATH examples affect only the current shell. Use `--prefix` or `-Prefix`
to choose a dedicated installation directory, then put its `bin` directory on
PATH. To verify an archive against a trusted SHA-256 digest, supply
`--sha256 HEX` or `-Sha256 HEX`. A manifest check alone cannot establish provenance.

Run the same command with a new package to upgrade. Both commands use the same
active release. If validation or activation fails, the previous selection stays
in place. To switch back, use `sh scripts/install/install.sh --rollback` or
`.\scripts\install\install.ps1 -Rollback` with the same prefix. Older releases
remain under `releases/`. Reinstalling the active package preserves its rollback target.

## Package contract

The [package builder](../polyact_package/README.md) builds the CLI and helpers
from source by default. To supply a prebuilt CLI use `--entrypoint-bin` with `polyact` or
`polyact.exe`. Local installation needs neither a registry nor a global npm
install. A [private npm tarball](../../polyact-cli/scripts/README.md) is optional.

The Rust runtime locates resources through `polyact-package.json`. Keep that
internal filename, the existing helper names and the builder's directory
layout. The installer checks the PolyAct variant, target, entrypoint, version,
tool host, execution server, ripgrep and platform helpers. Use the standard
CLI layout without optional add-ons. Package contents go at the archive root.

The installer preserves the package's `LICENSE` and `NOTICE`. Linux packages
also include `bwrap-source.zip` with the helper sources and build instructions.
Use the matching installer for these packages. Older installations without
these materials can still be upgraded or selected for rollback.

Run `python -m unittest discover -s scripts/install` using Python 3.11 or newer
to exercise the builder and installer with temporary local fixtures.
