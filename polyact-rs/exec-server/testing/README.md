> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# Windows exec-server fixture

This directory contains the small Windows exec-server binary used by
foreign-OS tests. It links only `polyact-exec-server` because the full PolyAct
Windows graph does not yet cross-build with Bazel.
