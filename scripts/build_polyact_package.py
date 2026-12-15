#!/usr/bin/env python3
# Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
"""Build a canonical PolyAct package directory and optional archive."""

from pathlib import Path
import sys


# Some developer environments set PYTHONSAFEPATH=1, which prevents Python from
# adding the script directory to sys.path. Add it explicitly so the local helper
# package remains importable when this executable is launched from any cwd.
sys.path.insert(0, str(Path(__file__).resolve().parent))

from polyact_package.cli import main

if __name__ == "__main__":
    raise SystemExit(main())
