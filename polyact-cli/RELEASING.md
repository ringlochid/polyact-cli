# PolyAct npm release

Before building or testing from source, run `python prepare_source.py` once at the repository root with Python 3.11+. See [source preparation](../UPSTREAM.md#source-preparation).

The paths below illustrate the older npm release. For a new release, use a fresh version directory
and matching native builds. Regenerate dependency notices from the builds
and review [the additional notices](../NOTICE.addendum.txt) before distribution.

Run from the repository root using Python 3.11+, Node 22.19+ and npm.
Set the CLI package version to match the native builds. The source manifest
stays private. The registry builder takes the two tested offline Pi tarballs
and their trusted SHA256SUMS in the version directory. Keep the inputs and the
separate source archive out of the registry upload.

```sh
python polyact-cli/scripts/build_registry.py dist/0.177.5-rc.1
python polyact-cli/tests/registry_smoke.py dist/0.177.5-rc.1/npm
python polyact-cli/scripts/publish_registry.py dist/0.177.5-rc.1/npm
```

The smoke test uses a loopback registry and fresh home, prefix and npm cache.
Run it on Windows x64 and Linux x64. It checks platform selection, both CLI
aliases, Pi models, a real rg search without system rg, an upgrade from a
synthetic earlier version, and removal. The last command performs an offline
npm publish dry run. Inspect all three archives and their checksums before
distribution. The launcher ships JavaScript and bundled Pi dependencies. The
Linux runtime ships the bubblewrap source, its small Rust wrapper and build
files alongside the native CLI. When upgrading ripgrep, update the extracted
binary checksums in build_registry.py after checking the pinned release
archives in scripts/polyact_package/rg.

## Public upload

Use a maintainer account with publish access to the polyact organization,
and complete npm authentication locally. Adding `--publish` to the last
command makes all three packages public. It publishes the two platform
packages before the launcher and compares registry SHA-512 integrity after
each upload. Rerunning it skips identical versions and rejects conflicting
ones. Prereleases use the next tag. Stable versions use latest.

For a local release using a short-lived npm granular token, run this in an
interactive terminal at the repository root. This command publishes publicly.

```powershell
python -B polyact-cli/scripts/publish_registry.py dist/0.177.5-rc.1/npm --publish-with-token
```

Enter the token at the hidden prompt. Use a token scoped to @polyact with
direct publishing and Bypass 2FA enabled where permitted. The script passes
the token to npm in memory, disables interactive retries and prints the
registry tags after verification. npm can assign latest to a first prerelease.
This command leaves any such tags in place.

After publication, run the smoke test with `--online` on both platforms.
It checks the registry tags and SHA-512 integrity of all three packages
against the release before installing in a fresh prefix from npmjs.org.
The registry may take time to propagate changes.
