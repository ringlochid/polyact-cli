> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# Local PolyAct npm package

For a ready-to-use installation, see the [registry quickstart](../../docs/en/getting-started.md#install-the-cli).
Maintainers building the public launcher and its two platform dependencies
should follow [the npm release guide](../RELEASING.md). The instructions
below build self-contained offline packages.

Start with a [native CLI package directory](../../scripts/polyact_package/README.md)
for the current host. Run these commands from the repository root. Skip the
first command if you already built `dist/polyact`. On glibc Linux, add the
matching GNU target to the first command as in the
[source build guide](../../docs/en/development.md).

```sh
python scripts/build_polyact_package.py --package-dir dist/polyact
python polyact-cli/scripts/build_npm_package.py --local-package dist/polyact --pack-output dist/polyact.tgz
npm install --offline --no-audit --ignore-scripts --prefix dist/local ./dist/polyact.tgz
```

Add `dist/local/node_modules/.bin` to the current shell's PATH to use `polyact`
and `pa`. The private tarball includes the selected runtime, tools and platform
helpers. Its version comes from `polyact-package.json`. It has no registry
dependencies. Packing and installation can run offline once the native package
and npm are available. No publishing step is needed.

The separate `--package polyact-<platform>` mode stages split platform archives
from a prepared `--vendor-src` tree. Those archives omit the standalone
`polyact-exec-server` copy and retain `polyact exec-server` through the CLI.
Use `--local-package` for a self-contained installation.

For multi-platform staging, `scripts/stage_npm_packages.py` reads a local
`--artifacts-dir`. Only an explicit PolyAct Actions run URL supplied through
`--workflow-url` enables remote artifact downloads.

## Pi models

The split npm launcher includes the Pi adapter and pins its package from
[`pi/package.json`](../pi/package.json). To include it in a local tarball, use
Node.js 22.19 or newer and run the following after building the native package.
The builder uses `npm ci --ignore-scripts` with the npm registry or a populated cache. The resulting local tarball bundles the locked dependencies for offline installation.
The local Pi tarball includes an `npm-shrinkwrap.json` derived from
`pi/package-lock.json` to pin transitive versions and integrity hashes.
It carries the native package's license and notices, including the Linux
helper source archive in the Linux vendor directory. Dependencies downloaded
by npm retain their own license files.

```sh
python polyact-cli/scripts/build_npm_package.py --local-package dist/polyact --with-pi --pack-output dist/polyact-pi.tgz
npm install --offline --no-audit --ignore-scripts --prefix dist/local ./dist/polyact-pi.tgz
```

For a source build, run `npm ci --ignore-scripts` in `polyact-cli/pi`.
Set `POLYACT_PI_BRIDGE` to the absolute path of `bridge.mjs` there.
The native binary uses Node.js from PATH or the absolute `POLYACT_PI_NODE`
path. The npm launcher supplies both paths. See the
[model commands](../../docs/en/configuration.md#use-a-pi-model).

Run `npm test` in the same directory for local HTTP fixtures with dummy
credentials. Set `POLYACT_PI_TEST_EXEC` to the absolute path of a freshly
built `polyact-exec` to include a scheduler and worker round trip. Build
`polyact-code-mode-host` next to it for the Claude and Gemini tests, which
execute a local calculation and verify the returned tool result and signature.
Set `POLYACT_PI_TEST_CLI` to the full path of the `polyact` binary for a
mixed-provider test with a native Responses scheduler and a Pi worker.
Fixtures use loopback HTTP, mocked fetch responses and a mocked AWS SDK
transport. By default the SDK tests sample each provider and protocol pair.
Set `POLYACT_PI_TEST_ALL_MODELS=1` for every model in the snapshot.
`node cli.mjs list [filter]` lists bundled model IDs offline.
After updating the pinned SDK, run `node catalog.mjs` in `polyact-cli/pi`
and review the generated `polyact-rs/models-manager/pi-models.json`, especially
the provider credential names. Run the catalog tests before shipping.
