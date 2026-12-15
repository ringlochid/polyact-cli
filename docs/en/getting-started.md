[Documentation](README.md) · [简体中文](../zh-CN/getting-started.md)

# Get started with PolyAct

Try two related questions in a project you know. You can follow the investigation, then ask for a test without repeating what PolyAct found.

## Install the CLI

Install [@polyact/cli](https://www.npmjs.com/package/@polyact/cli) with Node.js 22.19+ and npm. Choose a writable global prefix with its command directory on PATH. Keep optional dependencies enabled so npm can select the matching native runtime.

| Supported host | Requirements for this release |
| --- | --- |
| Windows x64 | MSVC build. The Windows executables are unsigned. |
| Linux x64 | glibc 2.39+ and OpenSSL 3. The sandbox needs `libcap.so.2` and unprivileged user namespaces. Check your host policy if sandbox startup fails. |

```sh
npm install -g @polyact/cli
pa --version
pa pi list google
```

Both `pa` and `polyact` launch the same application. Pin this candidate with `npm install -g @polyact/cli@0.177.5-rc.2` to reproduce the examples. On PowerShell, use `npm.cmd` and `pa.cmd` if script execution is restricted. If you have an earlier installation, [check which command the shell runs](troubleshooting.md#startup-and-configuration).

**Next step** — [Sign in with ChatGPT or an OpenAI API key](#native-sign-in), or [start with another provider](#start-with-a-pi-model). After sign-in, [try a read-only task](#ask-two-connected-questions).

## Offline alternatives

Choose a local package for Linux x64 (glibc) or Windows x64. Replace the example filenames with your actual paths. If you have only the source, [build the native package](development.md) first, then optionally [pack it with Pi](../../polyact-cli/scripts/README.md#pi-models).

| Choose one | Use it for | Requirements |
| --- | --- | --- |
| [Native archive](#native-archive) | ChatGPT, OpenAI API or other native providers | Linux `.tar.gz` or Windows `.zip`. The offline installer uses Python 3.9+ |
| [Local npm package with Pi](#local-npm-package-with-pi) | Native features plus providers such as Claude and Gemini | Platform-specific `.tgz`, Node.js 22.19+, npm and the downloaded tarball |

For an archive you receive, get the SHA-256 digest for that exact file from a trusted source. Stop if it differs. Both packages provide `pa` and `polyact`. The PATH examples apply to the current shell. Add the same directory to your user PATH for future shells.

### Native archive

Run from the repository root with the files in `scripts/install` together. Replace `HEX` with the trusted 64-digit hexadecimal digest. For your own build you can omit the digest option.

**Linux**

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

Without Python, verify the digest with `sha256sum` or `Get-FileHash` as shown below, unpack the entire archive and run `./bin/polyact` or `.\bin\polyact.exe` from its root. Keep the helpers and manifest in place. Use the full executable path in place of `pa` when working in another directory.

Check the version and proceed to [native sign-in](#native-sign-in). See the [installer guide](../../scripts/install/README.md) for custom locations, unpacked directories and rollback.

### Local npm package with Pi

In the directory containing your package, compare the SHA-256 output below with the expected digest before running the install commands. Use the local file path to avoid installing an unrelated registry package.

| Platform | Check the digest |
| --- | --- |
| Linux | `sha256sum ./polyact-pi.tgz` |
| Windows PowerShell | `Get-FileHash -Algorithm SHA256 .\polyact-pi.tgz` |

**Linux**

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

## Start with a Pi model

Use a secret manager to set the provider variable, such as `GEMINI_API_KEY`, in the launching shell. In a trusted project directory, start with a model your account can use.

```sh
pa --model pi/google/gemini-2.5-flash
```

For a Gemini API session, skip native sign-in and [try a request](#ask-two-connected-questions). Check that you can share project instructions, history and tool results with the selected provider. See [model configuration](configuration.md#use-a-pi-model) for other models, OpenRouter login and custom endpoints.

## Native sign-in

From your project directory, run these commands in the terminal. Complete the browser sign-in before checking the result.

```sh
pa login
pa login status
```

Expect `Logged in using ChatGPT` for a browser login. If there is no local browser, use `pa login --device-auth` to sign in on another device. To use an API key instead, pass an existing secret through standard input.

- Bash — `printenv OPENAI_API_KEY | pa login --with-api-key`
- PowerShell — `$env:OPENAI_API_KEY | pa login --with-api-key`

For access token login, use `printenv POLYACT_ACCESS_TOKEN | pa login --with-access-token` in Bash or `$env:POLYACT_ACCESS_TOKEN | pa login --with-access-token` in PowerShell. Run `pa login status` to confirm which method is active.

Here `OPENAI_API_KEY` is just the source for the pipe. For unattended runs, [`pa exec`](automation.md) reads `POLYACT_API_KEY` directly. If the status says `Not logged in`, check that both commands use the same `POLYACT_HOME`. Use `pa logout` to sign out.

## Ask two connected questions

If you haven't started a session yet, run `pa` in a repository you trust after native sign-in. Review any trust and permission prompts. Enter the first request in the conversation.

> Find where this project parses command-line arguments. Show how it handles an unknown option. Cite the files and leave the code unchanged.

In the default **P** mode, `S1` marks the scheduler's first turn. If it delegates work, you might see `A #1`, the first question assigned to thread A. Open `/threads`, select a thread and press Enter. Press **q** to leave the thread running and return to the main conversation. Once you have the answer, ask a follow-up.

> Which existing test covers that case? If there is none, propose a test in the same style. Don't edit files.

Check the cited test or proposed assertion against the parser. The scheduler can reuse a thread or start a new one with access to earlier findings. Type `/exit`, then run `pa resume --last` in the same directory to see the conversation again.

## Coming from Codex or the pi experiment

- **Codex** — Keep your existing installation. Sign in separately and bring over settings selectively from `~/.codex/config.toml` to `~/.polyact/config.toml`. Start with `pa --no-scheduler` for a single conversation (**S**). Resuming a PolyAct session keeps its saved mode.
- **pi** — If `~/.polyact` contains both `settings.json` and `models-store.json`, PolyAct defaults to `~/.polyact-cli`. The old `auth.json` is incompatible. Sign in again.
- **Custom location** — Set `POLYACT_HOME` to an existing private directory before login to override either default. It can hold credentials, conversations and command output.

## Update or roll back

For a registry installation, run `npm install -g @polyact/cli@latest` to update or specify the exact published version to roll back. Confirm with `pa --version`. Run `npm uninstall -g @polyact/cli` to remove the global commands. The profile and session files in your PolyAct home are separate.

For the local npm package, keep the previous tarball. To upgrade or roll back, verify the desired version and rerun the npm install command with that file and the same `--prefix`. Check `pa --version` and `pa pi list`.

For native archives, run the installer again with a new archive and the same installation directory. To switch back to the previous package, run `sh scripts/install/install.sh --rollback` on Linux or `.\scripts\install\install.ps1 -Rollback` in PowerShell. Older builds may be unable to read newer session records. See the [installer guide](../../scripts/install/README.md) for custom paths and checksum verification.
