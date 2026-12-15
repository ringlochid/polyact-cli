#!/bin/bash
# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# Set "chatgpt.cliExecutable": "/Users/<USERNAME>/code/polyact/scripts/debug-polyact.sh" in VSCode settings to always get the 
# latest polyact-rs binary when debugging PolyAct Extension.


set -euo pipefail

POLYACT_RS_DIR=$(realpath "$(dirname "$0")/../polyact-rs")
(cd "$POLYACT_RS_DIR" && cargo run --quiet --bin polyact -- "$@")