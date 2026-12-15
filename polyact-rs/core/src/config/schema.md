> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# Config JSON Schema

We generate a JSON Schema for `~/.polyact/config.toml` from the `ConfigToml` type
and commit it at `polyact-rs/core/config.schema.json` for editor integration.

When you change any fields included in `ConfigToml` (or nested config types),
regenerate the schema:

```
just write-config-schema
```
