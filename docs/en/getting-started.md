[Documentation](README.md) · [简体中文](../zh-CN/getting-started.md)

# Get started with PolyAct

## Install the CLI

Install [@polyact/cli](https://www.npmjs.com/package/@polyact/cli) with Node.js 22.19+ and npm.
Keep optional dependencies enabled so npm can select the native package for your platform.

| Supported host | Requirements for this release |
| --- | --- |
| Windows x64 / ARM64 | MSVC build. The Windows executables are unsigned. |
| macOS Intel / Apple silicon | Use a native Node.js build for your processor. The CLI is not notarized by Apple. |
| Linux x64 / ARM64 | Static musl build. The sandbox needs unprivileged user namespaces. Check your host policy if sandbox startup fails. |

```sh
npm install -g @polyact/cli
pa --version
```

Both `pa` and `polyact` start the app. For another provider, [start with a Pi model](#start-with-a-pi-model).

<details>
<summary>PowerShell restrictions, older versions and PATH</summary>

Choose a writable global prefix with its command directory on PATH. If PowerShell restricts scripts, use `npm.cmd` and `pa.cmd`. If you installed another version, [check which command the shell runs](troubleshooting.md#startup-and-configuration).

</details>

## Native sign-in

From a project you trust, sign in with ChatGPT in the browser before running `pa`.

```sh
pa login
pa
```

<details>
<summary>Device login, API keys and sign-in status</summary>

Check the result with `pa login status`. Expect `Logged in using ChatGPT` for a browser login. If there is no local browser, use `pa login --device-auth` to sign in on another device. To use an API key instead, pass an existing secret through standard input.

- Bash — `printenv OPENAI_API_KEY | pa login --with-api-key`
- PowerShell — `$env:OPENAI_API_KEY | pa login --with-api-key`

For access token login, use `printenv POLYACT_ACCESS_TOKEN | pa login --with-access-token` in Bash or `$env:POLYACT_ACCESS_TOKEN | pa login --with-access-token` in PowerShell. Run `pa login status` to confirm which method is active.

Here `OPENAI_API_KEY` is just the source for the pipe. For unattended runs, [`pa exec`](automation.md) reads `POLYACT_API_KEY` directly. If the status says `Not logged in`, check that both commands use the same `POLYACT_HOME`. Use `pa logout` to sign out.

</details>

## Ask two connected questions

Review the trust and permission prompts. Try a read-only request in the main conversation.

> Find where this project parses command-line arguments. Show how it handles an unknown option. Cite the files and leave the code unchanged.

Look for the parser file and its handling of unknown options. If the scheduler assigns work, open `/threads`, select a thread and press Enter. Press **q** to return and ask a follow-up.

> Which existing test covers that case? If there is none, propose a test in the same style. Don't edit files.

Type `/exit` to quit. Run `pa resume --last` in the same directory to continue. See [Working in a session](usage.md).

## Start with a Pi model

Run `pa pi list` for model IDs and key names. Check that you can share project instructions, conversation history and tool results with the provider. Hosted models may incur charges.

Use a secret manager to set the provider variable, such as `GEMINI_API_KEY`, in the launching shell. In a trusted project directory, start with a model your account can use.

```sh
pa --model pi/google/gemini-2.5-flash
```

For the Gemini API, skip native sign-in and [ask a question](#ask-two-connected-questions). See [model configuration](configuration.md#use-a-pi-model) for more providers and OpenRouter login.

## Update or roll back

For a registry installation, run `npm install -g @polyact/cli@latest` to update or specify the exact published version to roll back. Confirm with `pa --version`. Run `npm uninstall -g @polyact/cli` to remove the global commands. The profile and session files in your PolyAct home are separate.

To pin this release, use `npm install -g @polyact/cli@0.177.6`.

<details>
<summary>Update or roll back an offline package</summary>

For the local npm package, keep the previous tarball. To upgrade or roll back, verify the desired version and rerun the npm install command with that file and the same `--prefix`. Check `pa --version` and `pa pi list`.

For native archives, run the installer again with a new archive and the same installation directory. To switch back to the previous package, run `sh scripts/install/install.sh --rollback` on Linux or macOS, or `.\scripts\install\install.ps1 -Rollback` in PowerShell. Older builds may be unable to read newer session records. See the [installer guide](../../scripts/install/README.md) for custom paths and checksum verification.

</details>

## Coming from Codex or the pi experiment

<details>
<summary>Migrate settings and choose a home directory</summary>

- **Codex** — Keep your existing installation. Sign in separately and bring over settings selectively from `~/.codex/config.toml` to `~/.polyact/config.toml`. Start with `pa --no-scheduler` for a single conversation (**S**). Resuming a PolyAct session keeps its saved mode.
- **pi** — If `~/.polyact` contains both `settings.json` and `models-store.json`, PolyAct defaults to `~/.polyact-cli`. The old `auth.json` is incompatible. Sign in again.
- **Custom location** — Set `POLYACT_HOME` to an existing private directory before login to override either default. It can hold credentials, conversations and command output.

</details>

## Offline alternatives

Download a native archive from the [GitHub release](https://github.com/ringlochid/polyact-cli/releases/latest). Choose `x86_64` for x64 or `aarch64` for ARM64, then `linux-musl`, `apple-darwin` or `windows-msvc` for your system. Replace the example filenames with your actual paths. If you have only the source, [build the native package](development.md) first, then optionally [pack it with Pi](../../polyact-cli/scripts/README.md#pi-models).

| Choose one | Use it for | Requirements |
| --- | --- | --- |
| [Native archive](#native-archive) | ChatGPT, OpenAI API or other native providers | Linux or macOS `.tar.gz` or Windows `.zip`. The offline installer uses Python 3.9+ |
| [Local npm package with Pi](#local-npm-package-with-pi) | Native features plus providers such as Claude and Gemini | Locally built all-in-one Pi `.tgz`, Node.js 22.19+, npm and the downloaded tarball |

For an archive you receive, get the SHA-256 digest for that exact file from a trusted source. Stop if it differs. Both packages provide `pa` and `polyact`. The PATH examples apply to the current shell. Add the same directory to your user PATH for future shells.

### Native archive

Run from the repository root with the files in `scripts/install` together. Replace `HEX` with the trusted 64-digit hexadecimal digest. For your own build you can omit the digest option.

**Linux / macOS**

```sh
sh scripts/install/install.sh ./dist/polyact.tar.gz --sha256 HEX
export PATH="$HOME/.local/share/polyact/bin:$PATH"
pa --version
```

**Windows PowerShell**

```powershell
.\scripts\install\install.ps1 -Package .\dist\polyact.zip -Sha256 HEX
$env:Path = "$env:LOCALAPPDATA\Programs\PolyAct\bin;$env:Path"
pa --version
```

Without Python, verify the digest with `sha256sum`, `shasum -a 256` or `Get-FileHash` as shown below, unpack the entire archive and run `./bin/polyact` or `.\bin\polyact.exe` from its root. Keep the helpers and manifest in place. Use the full executable path in place of `pa` when working in another directory.

Check the version and proceed to [native sign-in](#native-sign-in). See the [installer guide](../../scripts/install/README.md) for custom locations, unpacked directories and rollback.

### Local npm package with Pi

In the directory containing your package, compare the SHA-256 output below with the expected digest before running the install commands. Use the local file path to avoid installing an unrelated registry package.

| Platform | Check the digest |
| --- | --- |
| Linux | `sha256sum ./polyact-pi.tgz` |
| macOS | `shasum -a 256 ./polyact-pi.tgz` |
| Windows PowerShell | `Get-FileHash -Algorithm SHA256 .\polyact-pi.tgz` |

**Linux / macOS**

```sh
npm install --offline --no-audit --ignore-scripts --prefix "$HOME/.local/share/polyact-npm" ./polyact-pi.tgz
export PATH="$HOME/.local/share/polyact-npm/node_modules/.bin:$PATH"
pa --version
pa pi list google
```

**Windows PowerShell**

```powershell
npm.cmd install --offline --no-audit --ignore-scripts --prefix "$env:LOCALAPPDATA\Programs\PolyAct-npm" .\polyact-pi.tgz
$env:Path = "$env:LOCALAPPDATA\Programs\PolyAct-npm\node_modules\.bin;$env:Path"
pa.cmd --version
pa.cmd pi list google
```

If PowerShell blocks npm's script launcher, use `pa.cmd` for subsequent commands too. The offline catalog shows model IDs, protocols, context windows and key variable names. Hosted model calls need network access and may incur charges.
