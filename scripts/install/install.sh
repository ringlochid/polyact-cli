#!/bin/sh
# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
# Local PolyAct installer for Linux and macOS.
set -eu
installer_dir=$(CDPATH= cd -P "$(dirname "$0")" && pwd)
if ! command -v python3 >/dev/null 2>&1; then
    echo "Installing PolyAct requires Python 3.9 or newer." >&2
    exit 1
fi
exec python3 -I -B "$installer_dir/polyact_installer.py" "$@"
