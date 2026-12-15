> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# polyact-client

Higher-level request policy layered on `polyact-http-client` without any PolyAct/OpenAI API awareness.

- Provides retry utilities (`RetryPolicy`, `RetryOn`, `run_with_retry`, `backoff`) that callers plug into for unary and streaming calls.
- Supplies the `sse_stream` helper to turn byte streams into raw SSE `data:` frames with idle timeouts and surfaced stream errors.
- Defines the request telemetry callback used by higher-level clients.
- Re-exports the low-level HTTP types temporarily so consumers can migrate to `polyact-http-client` incrementally.
