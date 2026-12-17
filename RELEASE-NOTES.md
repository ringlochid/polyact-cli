# PolyAct CLI 0.177.6

PolyAct CLI now runs on Intel and Apple silicon Macs, Windows x64 and ARM64,
and Linux x64 and ARM64. The Linux binaries use static musl builds for both
glibc and musl distributions. The Linux sandbox requires unprivileged user
namespaces.

## Install or upgrade

Use native Node.js 22.19.0 or newer with npm and optional dependencies enabled.
The launcher selects the package for the OS and Node.js architecture.

```sh
npm install -g @polyact/cli@0.177.6
pa --version
```

Both `pa` and `polyact` start the same CLI. The npm installation includes
the Pi provider bridge and ripgrep 16.0.0.

## Native downloads

Choose a ZIP for Windows or a tar.gz archive for macOS or Linux. Match
`x86_64` to x64 and `aarch64` to ARM64. Verify the archive against
`SHA256SUMS` before extracting. Keep the directory structure intact and
run `bin/polyact` or `bin/polyact.exe`. These standalone bundles include
ripgrep and the native helpers. Use npm for Pi support.

The Windows binaries are unsigned. The macOS binaries are not notarized.
Your system or organization may restrict execution.

[Documentation](https://polyact.ringlochid.me/docs/getting-started/) ·
[Source and third-party notices](https://github.com/ringlochid/polyact-cli/blob/v0.177.6/UPSTREAM.md)
