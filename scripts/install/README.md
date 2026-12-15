# Local PolyAct installation

For source builds, sign-in and a first session, see the getting started guide
([English](../../docs/en/getting-started.md) · [简体中文](../../docs/zh-CN/getting-started.md)).

These scripts install an existing PolyAct CLI package. They work offline and
leave shell profiles, system PATH, Codex installations and login files alone.
Keep the scripts together. Installation uses Python 3.9 or newer from the
local machine. The installed launchers do not require Python.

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
