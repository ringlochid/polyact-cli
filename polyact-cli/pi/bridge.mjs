import { createInterface } from "node:readline";
import { once } from "node:events";
import { backend, identity } from "./catalog.mjs";
import { adapt, signature } from "./adapter.mjs";

const [major, minor] = process.versions.node.split(".").map(Number);
if (major < 22 || (major === 22 && minor < 19)) process.exit(1);

// stdout carries only protocol frames. Never echo exceptions, API credentials,
// raw provider responses or diagnostic messages over the protocol.
const requests = new Map();
const input = createInterface({ input: process.stdin, crlfDelay: Infinity });
let drain;
function send(id, event) {
  if (!process.stdout.write(JSON.stringify({ id, ...event }) + "\n")) {
    drain ??= once(process.stdout, "drain").finally(() => {
      drain = undefined;
    });
  }
  return drain;
}

function blockItem(model, block, id, done) {
  if (block.type === "text") {
    return {
      type: "message",
      id: "msg_" + id,
      role: "assistant",
      content: done ? [{ type: "output_text", text: block.text }] : [],
    };
  }
  return {
    type: "reasoning",
    id: "rs_" + id,
    summary:
      done && !block.redacted
        ? [{ type: "summary_text", text: block.thinking }]
        : [],
    encrypted_content: done ? signature(model, block) : undefined,
  };
}

async function run(request, signal, resetIdle) {
  const { id, apiKey, effort } = request;
  const { model, streamSimple } = await backend(request);
  if (signal.aborted) return;
  const { context, call } = adapt(model, request);
  const reasoning =
    model.reasoning && effort && effort !== "none" ? effort : undefined;
  const events = streamSimple(model, context, {
    apiKey: apiKey || undefined,
    identity,
    env: request.env,
    signal,
    reasoning,
    maxRetries: 0,
  });
  await send(id, { type: "created" });
  for await (const event of events) {
    if (signal.aborted) return;
    resetIdle();
    const index = event.contentIndex;
    const itemId = id + "_" + index;
    switch (event.type) {
      case "text_start":
      case "thinking_start":
      case "text_end":
      case "thinking_end": {
        const done = event.type.endsWith("_end");
        const item = blockItem(
          model,
          event.partial.content[index],
          itemId,
          done,
        );
        await send(id, { type: done ? "item" : "added", item });
        break;
      }
      case "text_delta":
      case "thinking_delta":
        await send(id, { type: event.type, delta: event.delta });
        break;
      case "error": {
        const status = /\b(400|401|403|404|413|429|5\d\d)\b/.exec(
          event.error.errorMessage,
        )?.[0];
        return {
          type: "error",
          reason: signal.aborted
            ? "cancelled"
            : status
              ? "HTTP " + status
              : "provider failed",
        };
      }
      case "done": {
        if (!["stop", "toolUse"].includes(event.reason))
          return { type: "error", reason: event.reason };
        // Validate the entire batch before emitting any executable tool call.
        const tools = event.message.content
          .filter((b) => b.type === "toolCall")
          .map(call);
        for (const [i, item] of tools.entries()) {
          item.id =
            (item.type === "function_call" ? "fc_" : "ctc_") + id + "_" + i;
          await send(id, {
            type: "added",
            item: {
              ...item,
              ...(item.type === "function_call"
                ? { arguments: "" }
                : { input: "" }),
            },
          });
          await send(id, { type: "item", item });
        }
        const { input, output, cacheRead, cacheWrite, reasoning, totalTokens } =
          event.message.usage;
        return {
          type: "done",
          usage: {
            input_tokens: input + cacheRead + cacheWrite,
            output_tokens: output,
            cached_input_tokens: cacheRead,
            cache_write_input_tokens: cacheWrite,
            reasoning_output_tokens: reasoning ?? 0,
            total_tokens: totalTokens,
          },
        };
      }
    }
  }
}

input.on("line", (line) => {
  const request = JSON.parse(line);
  const { id } = request;
  if (request.cancel) {
    requests.get(id)?.abort();
    return;
  }
  const controller = new AbortController();
  requests.set(id, controller);
  const timer = setTimeout(
    () => controller.abort("idle timeout"),
    Math.min(request.idleMs || 300000, 2147483647),
  );
  run(request, controller.signal, () => timer.refresh())
    .catch(() => ({
      type: "error",
      reason: "invalid request or bridge failure",
    }))
    .then((result) => {
      clearTimeout(timer);
      requests.delete(id);
      const reason =
        controller.signal.reason === "idle timeout"
          ? "idle timeout"
          : "cancelled";
      send(
        id,
        controller.signal.aborted
          ? { type: "error", reason }
          : (result ?? { type: "error", reason: "incomplete stream" }),
      );
    });
});
input.on("close", () => {
  for (const controller of requests.values()) controller.abort();
  process.exit(0);
});
