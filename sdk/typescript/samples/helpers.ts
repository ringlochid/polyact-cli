// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
import path from "node:path";

export function polyactPathOverride() {
  return (
    process.env.POLYACT_EXECUTABLE ??
    path.join(process.cwd(), "..", "..", "polyact-rs", "target", "debug", "polyact")
  );
}
