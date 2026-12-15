> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# polyact-protocol

This crate defines the "types" for the protocol used by PolyAct CLI, which includes both "internal types" for communication between `polyact-core` and `polyact-tui`, as well as "external types" used with `polyact app-server`.

This crate should have minimal dependencies.

Ideally, we should avoid "material business logic" in this crate, as we can always introduce `Ext`-style traits to add functionality to types in other crates.
