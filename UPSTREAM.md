# Source history and third-party notices

PolyAct is an independent derivative of [OpenAI Codex CLI, rust-v0.177.4](https://github.com/openai/codex/tree/50c90d2e9294930c2a5ee77eb106498f1e2a096e).

The PolyAct contributors changed the command line, scheduling and process history, workspace management, terminal controls, provider integrations and distribution tooling. PolyAct's own code is released under the [Apache License 2.0](LICENSE). Third-party copyrights, licence terms and notices remain in effect.

[Source notices](SOURCE-NOTICES.tsv) records the logical path, upstream path, physical file in this distribution, notice format and SHA-256 digests for each changed file identified by name-normalised comparison. The upstream Git tree is `bfa3392f43b5b6cc4ccec17303bf4f75d3798107`. Path matching maps PolyAct to Codex, ignoring case. This list excludes unchanged content, deleted paths and additions without a matching path. [Modified files](MODIFIED-FILES.tsv) is the shorter two-column index.

## Source preparation

Run these commands at the repository root before building, testing or opening a language workspace. Only Python 3.11 or newer is needed. On Windows, use `python` if `python3` is unavailable.

```sh
python3 prepare_source.py
python3 prepare_source.py --check
```

Some generators compare files byte for byte. Some formats reject comments. 114 inputs use an annotated source representation to preserve the exact build data. Each [source input](source-inputs/manifest.tsv) carries its own change notice and target path, followed by UTF-8 content or base64 for binary data. The script checks paths and hashes, creates missing files and refuses to overwrite edits. It works offline. Build copies are ignored by Git. If an input changes during development, review the new output and refresh the matching annotated version before committing. Run the check again. Keep the annotated files, LICENSE, NOTICE and other attribution materials when redistributing source. Use a clean archive of the reviewed commit to avoid accidentally exporting local build copies.

## Changes since the npm candidate

The published npm release `0.177.5-rc.1` predates this snapshot.

In the main prompt during a running scheduler turn in `0.177.5`, Ctrl+C and Esc open the same confirmation menu. Changes also include the
[worktree cleanup checks](docs/en/usage.md#after-a-squash-merge), local
branch archives after squash merges, and response limits for legacy MCP
HTTP clients. Standard JSON responses are limited to 16 MiB and diagnostics
to 64 KiB where the protocol has no configured limit. This standalone snapshot excludes private Git history.

The workspace pins [rmcp and rmcp-macros 3.9.0](https://github.com/modelcontextprotocol/rust-sdk/tree/5596a8a0bba2a1ec5519cc855cdadf23e4dcecdc),
[aws-config 1.8.18](https://crates.io/crates/aws-config/1.8.18) and
[aws-smithy-json 0.62.7](https://crates.io/crates/aws-smithy-json/0.62.7).
See [Cargo.lock](polyact-rs/Cargo.lock) for the resolved dependency graph.
The source notices refer to version `0.177.6`.

## Redistribution materials

- [LICENSE](LICENSE) and [NOTICE](NOTICE) contain the project licence, attribution and modification notice.
- [Additional notices](NOTICE.addendum.txt) identify sources for native dependencies and include further MIT attributions. These notices are included verbatim in the root NOTICE and the distributed packages.
- The optional Pi model bridge uses [Pi](https://github.com/earendil-works/pi). See its [notices](polyact-cli/pi/NOTICE), [pinned dependency graph](polyact-cli/pi/package-lock.json) and the licence files included with bundled modules.
- Native packages include their own assembled NOTICE and the ripgrep binary from the [release manifest](scripts/polyact_package/rg). Linux packages include `bwrap-source.zip` with the bubblewrap sources, wrapper and rebuild instructions.
- The study uses a [separate pi research implementation](https://github.com/ringlochid/polyact-research). Its experiments measure that implementation. The CLI in this repository uses Rust and the Codex codebase.
