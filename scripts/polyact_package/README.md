> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# PolyAct package builder

This package contains the implementation behind `scripts/build_polyact_package.py`.
The top-level script is the stable executable entry point; these modules keep the
package-building logic split by responsibility.

Use Python 3.11 or newer for source builds. Run the builder from the repository
root with `python scripts/build_polyact_package.py` or through `just`.

```bash
just assemble-polyact-package --help
just assemble-polyact-package --variant polyact-app-server
just assemble-polyact-package --target x86_64-unknown-linux-gnu
```

The builder creates a canonical PolyAct package directory:

```text
.
├── polyact-package.json
├── LICENSE
├── NOTICE
├── bwrap-source.zip                         # Linux only
├── bin
│   ├── <entrypoint>[.exe]
│   ├── polyact-code-mode-host[.exe]
│   └── polyact-exec-server[.exe]
├── polyact-resources
│   ├── bwrap                               # Linux only
│   ├── polyact-command-runner.exe           # Windows only
│   └── polyact-windows-sandbox-setup.exe    # Windows only
└── polyact-path
    └── rg[.exe]
```

The package directory is the primary artifact. Archive formats such as
`.tar.gz`, `.tar.zst`, and `.zip` are serializations of that directory.
The `execServer` field in `polyact-package.json` advertises the packaged executor.
The local installer checks this field and requires the executor. Choose a
directory, `.tar.gz` or `.zip` for installation. The `.tar.zst` output is a
separate distribution format and requires `zstd` on PATH.

If `--target` is omitted, the builder uses the release target for the current
host platform. On Linux, that default is a musl target to match PolyAct release
artifacts; pass a GNU Linux target explicitly for native glibc local builds. If
`--package-dir` is omitted, the builder creates a new temporary directory and
prints its path after the package is built.

`--force` replaces an existing PolyAct package directory or archive. Use a
dedicated output directory, separate from every input executable. The builder
rejects linked destinations, nonempty directories without PolyAct package
metadata, and archive paths inside the package. It validates the package in a
temporary directory before replacing the previous build. Each archive is also
written to a temporary file before it replaces the previous archive.

The `--variant` flag selects `polyact` (default) or `polyact-app-server`.
Omit `--entrypoint-bin` to build the entrypoint from source. Prebuilt inputs
must use the variant's executable name with the target's extension. The archive
script also accepts that name with the exact target triple before the extension.
See the
[PolyAct installer](../install/README.md) for the package contract.
The `--package-version` flag sets the version in
`polyact-package.json`; it defaults to `[workspace.package].version` in
`polyact-rs/Cargo.toml`.

## Source-built artifacts

The builder groups binaries without prebuilt overrides into one Cargo build.
On Linux it first builds the vendored `bwrap` separately and sets
`POLYACT_BWRAP_SHA256` for the remaining build. It checks the staged helper
against that digest before replacing any existing package.

- all targets: the selected entrypoint, unless `--entrypoint-bin` is provided
- all targets: `polyact-code-mode-host`, unless `--code-mode-host-bin` is provided
- all targets: `polyact-exec-server`, unless `--exec-server-bin` is provided
- Linux targets: `bwrap`, unless `--bwrap-bin` is provided
- Windows targets: `polyact-command-runner` and `polyact-windows-sandbox-setup`,
  unless the corresponding prebuilt helper flags are provided

The default cargo profile is `dev-small` because local iteration should favor
fast, small builds. Release jobs should pass `--cargo-profile release` and an
explicit target. Release jobs that already built and signed/notarized the
entrypoint should pass `--entrypoint-bin` so the package contains that exact
binary instead of rebuilding it.

Release jobs should likewise pass `--code-mode-host-bin` and `--exec-server-bin`
so the package preserves the signed host and executor beside the entrypoint.

On Linux and macOS, the builder strips symbols from the **package copies** of
source-built release-profile entrypoint, code-mode host, and executor binaries. Cargo outputs
retain their symbols for debugging. The default `--strip auto` also preserves
development/profiling builds and prebuilt inputs
byte-for-byte, including signatures. Use `--strip all` to also strip prebuilt
first-party executable copies, or `--strip none` to keep symbols in every package copy.
Strip before production signing; `--strip all` is not appropriate for inputs
whose release signatures must be preserved. Windows MSVC symbols are separate
PDB files and are not included in the package.

macOS uses `xcrun strip -S -x`, matching the release pipeline and preserving
executable ad-hoc signatures. Linux uses `llvm-strip`, a target-prefixed GNU
strip, or native GNU strip when the host architecture matches. For cross builds,
install `llvm-strip` or pass `--strip-tool /path/to/target-strip`. Missing tools
or strip failures fail the build; use `--strip none` to deliberately opt out.
Third-party resources are copied unchanged. In particular, never strip `bwrap`
after its integrity digest has been embedded in PolyAct.

Release jobs that already built package resource binaries should also pass the
corresponding resource flags: `--bwrap-bin` for Linux packages, and
`--polyact-command-runner-bin` plus `--polyact-windows-sandbox-setup-bin` for
Windows packages. This keeps package archive creation as a pure staging step
after signing instead of rebuilding resources.

When building the entrypoint, code-mode host or executor, the builder uses the
V8 version in `polyact-rs/Cargo.lock` and the trusted manifest digests under
`third_party/v8/`. Upstream V8 releases come from `github.com/openai/codex`.
Windows uses the MSVC archive (`.lib.gz`), Linux and macOS the Unix archive
(`.a.gz`). Each must match its generated Rust bindings. To use an existing pair
set both `RUSTY_V8_ARCHIVE` and `RUSTY_V8_SRC_BINDING_PATH`. Set
`V8_FROM_SOURCE=1` to leave the build with the `v8` crate source-build path.

`rg` is not built from this repository, so the builder fetches it from the
DotSlash manifest at `scripts/polyact_package/rg`. Downloaded archives are cached
under `$TMPDIR/polyact-package/<target>-rg` and are reused only after the recorded
size and SHA-256 digest have been verified. Pass `--rg-bin` to use a local
ripgrep executable instead.

## Direct downloads

Use `--cargo-profile release` on each target host. The builder combines
`LICENSE`, the upstream attribution and PolyAct modification notice,
third-party texts, and the license files of crates reported by Cargo.
Review any `Review crates without packaged license files` output against
the source and inspect the resulting `NOTICE` before distributing.
The collector cannot identify every nested native dependency.

For prebuilt binaries, record the output of the matching Cargo command with
`--message-format=json-render-diagnostics` and pass one `--cargo-messages FILE`
per build on the same machine. Use trusted build logs only. Keep the Cargo
source caches until packaging ends. For prebuilt Linux inputs use the same
vendored helper sources and embed the helper hash at compile time. Staging
alone cannot add an integrity check to a prebuilt executable.

Linux archives include the helper source, Rust wrapper, build script,
lockfile, library license, and relinking instructions in `bwrap-source.zip`.
Test the extracted source following `BUILD.txt` and verify the packaged
helper runs on the target distribution with its system libcap. To install
the Linux package use the matching installer, which recognizes this archive.
Keep the installer separate from the runtime archive. From the repository
root create a companion download with

```sh
python -m zipfile -c dist/polyact-installer.zip scripts/install/install.sh scripts/install/install.ps1 scripts/install/polyact_installer.py LICENSE NOTICE
```

Unzip the installer into its own folder and keep its three scripts together.
Use the [local Pi tarball instructions](../../polyact-cli/scripts/README.md#pi-models)
on the same host to build the npm artifact from the verified native directory.
Include all release downloads in the SHA-256 list.
