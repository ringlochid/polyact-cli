#!/usr/bin/env bash
# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

set -euo pipefail

repo_root="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
cd "${repo_root}"

# Keep this list focused on first-party Rust targets whose compile surface can
# differ when `cfg(not(debug_assertions))` becomes active.
#
# Exclude the experimental `v8-poc` target because it pulls in expensive V8
# build machinery that is unrelated to the release-only Rust regression this
# workflow is meant to catch.
# The normal test job covers the Wine smoke test; omit its downloaded runtime
# and cross-compile from this build-only release sweep.
printf '%s\n' \
  "//polyact-rs/..." \
  "-//polyact-rs/core/tests/remote_env_windows:smoke-test" \
  "-//polyact-rs/v8-poc:all"
