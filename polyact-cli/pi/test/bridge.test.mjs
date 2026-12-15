import { test, before, after } from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { once } from "node:events";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { fileURLToPath } from "node:url";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { adapt } from "../adapter.mjs";

const seen = [];
const server = createServer(async (req, res) => {
  // Native model discovery can run at startup, before a Pi route is selected.
  if (req.method === "GET" && req.url.startsWith("/native/models")) {
    res.writeHead(200, { "Content-Type": "application/json" });
    return res.end(JSON.stringify({ models: [] }));
  }
  if (req.method !== "POST" || req.url.startsWith("/native")) {
    res.writeHead(404);
    return res.end();
  }
  let body = "";
  for await (const data of req) body += data;
  const json = JSON.parse(body);
  seen.push({ url: req.url, headers: req.headers, json });
  if (json.model === "slow") return;
  if (json.model === "bad") {
    res.writeHead(401);
    return res.end("secret-api-key");
  }
  res.writeHead(200, { "Content-Type": "text/event-stream" });
  const event = (data, type) =>
    res.write(
      (type ? "event: " + type + "\n" : "") +
        "data: " +
        JSON.stringify(data) +
        "\n\n",
    );
  const signed = body.includes("test-signed-call");
  const rustCall = body.includes("rust-pi-tool-probe");
  const probe = rustCall ? "text(101 * 109)" : "42";
  if (req.url.includes("/messages")) {
    const emit = (type, fields) => event({ type, ...fields }, type);
    emit("message_start", {
      message: {
        id: "msg_123",
        model: json.model,
        role: "assistant",
        content: [],
        usage: { input_tokens: 8, output_tokens: 0 },
      },
    });
    if (signed && !json.messages.some((m) => m.role === "assistant")) {
      emit("content_block_start", {
        index: 0,
        content_block: { type: "thinking", thinking: "" },
      });
      emit("content_block_delta", {
        index: 0,
        delta: { type: "thinking_delta", thinking: "reason" },
      });
      emit("content_block_delta", {
        index: 0,
        delta: { type: "signature_delta", signature: "sig" },
      });
      emit("content_block_stop", { index: 0 });
      emit("content_block_start", {
        index: 1,
        content_block: {
          type: "tool_use",
          id: "toolu_abc",
          name: "exec",
          input: {},
        },
      });
      emit("content_block_delta", {
        index: 1,
        delta: {
          type: "input_json_delta",
          partial_json: JSON.stringify({ code: probe }),
        },
      });
      emit("content_block_stop", { index: 1 });
      emit("message_delta", {
        delta: { stop_reason: "tool_use" },
        usage: { output_tokens: 2 },
      });
      emit("message_stop", {});
      return res.end();
    }
    emit("content_block_start", {
      index: 0,
      content_block: { type: "text", text: "" },
    });
    emit("content_block_delta", {
      index: 0,
      delta: { type: "text_delta", text: "hello" },
    });
    emit("content_block_stop", { index: 0 });
    emit("message_delta", {
      delta: { stop_reason: "end_turn" },
      usage: { output_tokens: 2 },
    });
    emit("message_stop", {});
  } else if (req.url.includes("streamGenerateContent")) {
    if (signed && !json.contents.some((m) => m.role === "model")) {
      event({
        candidates: [
          {
            content: {
              role: "model",
              parts: [
                {
                  functionCall: { name: "exec", args: { code: probe } },
                  thoughtSignature: "c2ln",
                },
              ],
            },
            finishReason: "STOP",
          },
        ],
      });
      return res.end();
    }
    event({
      candidates: [
        {
          content: { role: "model", parts: [{ text: "hello" }] },
          finishReason: "STOP",
        },
      ],
      usageMetadata: {
        promptTokenCount: 8,
        candidatesTokenCount: 2,
        totalTokenCount: 10,
      },
    });
  } else {
    const chunk = (delta, finish_reason, usage) =>
      event({
        id: "chatcmpl-abc",
        object: "chat.completion.chunk",
        model: json.model,
        choices: [{ index: 0, delta, finish_reason }],
        usage,
      });
    if (json.model === "resume-process") {
      const n = seen.filter((s) => s.json.model === json.model).length;
      chunk({ role: "assistant", content: `[to user u${n}] resumed-${n}` }, "stop");
    } else if (json.model === "process-test") {
      const step = seen.filter((s) => s.json.model === "process-test").length;
      if (step === 1) {
        chunk({ role: "assistant", content: "[intent] Inspecting fixture." });
        const args = {
          questions: [
            {
              to: "new",
              text: "Report fixture",
              title: "Inspect fixture",
              workspace: "main",
            },
          ],
        };
        chunk(
          {
            tool_calls: [
              {
                index: 0,
                type: "function",
                id: "dispatch",
                function: { name: "send", arguments: JSON.stringify(args) },
              },
            ],
          },
          "tool_calls",
        );
      } else {
        const content = [
          "",
          "",
          "[answer] Dispatched.",
          "Worker result.",
          "[judgement] Accepted.\n[to user] Completed.",
        ][step];
        chunk(
          {
            role: "assistant",
            content: content ?? "[to user] Unexpected request.",
          },
          "stop",
        );
      }
    } else if (json.model === "call") {
      chunk({
        role: "assistant",
        tool_calls: [
          {
            index: 0,
            type: "function",
            id: "call_1",
            function: { name: "exec", arguments: '{"code":' },
          },
        ],
      });
      chunk(
        { tool_calls: [{ index: 0, function: { arguments: '"42"}' } }] },
        "tool_calls",
      );
    } else {
      chunk({ role: "assistant", content: "hello" });
      chunk({}, "stop", {
        prompt_tokens: 8,
        completion_tokens: 2,
        total_tokens: 10,
      });
    }
    res.write("data: [DONE]\n\n");
  }
  res.end();
});

let bridge,
  baseUrl,
  seq = 0;
const pending = new Map();
before(async () => {
  server.listen(0, "127.0.0.1");
  await once(server, "listening");
  baseUrl = "http://127.0.0.1:" + server.address().port;
  bridge = spawn(
    process.execPath,
    [fileURLToPath(new URL("../bridge.mjs", import.meta.url))],
    {
      stdio: ["pipe", "pipe", "inherit"],
      env: { SystemRoot: process.env.SystemRoot },
    },
  );
  createInterface({ input: bridge.stdout }).on("line", (line) => {
    const event = JSON.parse(line);
    pending.get(event.id)(event);
  });
});
after(() => {
  bridge.kill();
  server.closeAllConnections();
  server.close();
});

const user = {
  type: "message",
  role: "user",
  content: [{ type: "input_text", text: "hi" }],
};
const tools = [{ type: "custom", name: "exec", description: "Run JavaScript" }];
function ask(provider, model, input = [user], options = {}) {
  const id = String(++seq);
  const events = [];
  const result = new Promise((resolve) =>
    pending.set(id, (event) => {
      events.push(event);
      if (event.type === "done" || event.type === "error") {
        pending.delete(id);
        resolve(events);
      }
    }),
  );
  bridge.stdin.write(
    JSON.stringify({
      id,
      provider,
      model,
      input,
      instructions: "test",
      tools,
      baseUrl,
      apiKey: "secret-api-key",
      ...options,
    }) + "\n",
  );
  return result;
}
for (const [provider, model] of [
  ["anthropic", "claude-sonnet-4-6"],
  ["google", "gemini-2.5-flash"],
  ["chat", "mock"],
]) {
  test(provider + " streams text and accounts usage", async () => {
    const events = await ask(provider, model);
    assert.deepEqual(
      events.map((e) => e.type),
      ["created", "added", "text_delta", "item", "done"],
      JSON.stringify(events),
    );
    assert.equal(events[2].delta, "hello");
    assert.equal(events.at(-1).usage.total_tokens, 10);
    assert.ok(JSON.stringify(seen.at(-1).headers).includes("secret-api-key"));
  });
}

for (const [provider, model] of [
  ["anthropic", "claude-sonnet-4-6"],
  ["google", "gemini-2.5-flash"],
]) {
  test(
    provider + " replays signed tool calls after serialization",
    async () => {
      const input = [{ ...user, content: "test-signed-call" }];
      const events = await ask(provider, model, input, { effort: "medium" });
      const items = events.filter((e) => e.type === "item").map((e) => e.item);
      assert.equal(items.at(-1)?.input, "42", JSON.stringify(events));
      if (provider === "anthropic")
        assert.ok(events.some((e) => e.type === "thinking_delta"));
      input.push(...items, {
        type: "custom_tool_call_output",
        call_id: items.at(-1).call_id,
        output: "answer",
      });
      const result = await ask(provider, model, input, { effort: "medium" });
      assert.equal(result.at(-1).type, "done", JSON.stringify(result));
      assert.match(
        JSON.stringify(seen.at(-1).json),
        provider === "anthropic"
          ? /"signature":"sig"/
          : /"thoughtSignature":"c2ln"/,
      );
    },
  );
}

test("idle timeout does not block independent requests", async () => {
  const slow = ask("chat", "slow", [user], { idleMs: 100 });
  const batch = await Promise.all(
    Array.from({ length: 8 }, () => ask("chat", "mock")),
  );
  assert.ok(batch.every((events) => events.at(-1).type === "done"));
  assert.equal((await slow).at(-1).reason, "idle timeout");
});

test("freeform calls and outputs round trip", async () => {
  const events = await ask("chat", "call");
  const item = events.find((e) => e.type === "item")?.item;
  assert.equal(item?.input, "42", JSON.stringify(events));
  await ask("chat", "mock", [
    user,
    item,
    {
      type: "custom_tool_call_output",
      call_id: item.call_id,
      output: "answer",
    },
  ]);
  const messages = seen.at(-1).json.messages;
  assert.equal(messages.at(-1).tool_call_id, "call_1");
  assert.equal(
    messages.at(-2).tool_calls[0].function.arguments,
    '{"code":"42"}',
  );
});

test("namespaces and signed history remain scoped to a model", () => {
  const model = { provider: "google", id: "a", baseUrl, input: ["text"] };
  const request = {
    input: [user],
    tools: [
      {
        type: "namespace",
        name: "files",
        tools: [
          {
            type: "function",
            name: "get",
            description: "get",
            parameters: { type: "object" },
          },
        ],
      },
    ],
  };
  const { context, call } = adapt(model, request);
  const item = call({
    name: context.messages[0].toolsAdded[0].name,
    id: "1",
    arguments: {},
    thoughtSignature: "opaque",
  });
  assert.equal(item.namespace, "files");
  request.input.push(item);
  const replay = (m) => adapt(m, request).context.messages.at(-1).content[0];
  assert.equal(replay(model).thoughtSignature, "opaque");
  assert.equal(replay({ ...model, id: "b" }).thoughtSignature, undefined);
  assert.throws(() => call({ name: "send", id: "2", arguments: {} }));
});

test("independent cancellation and redacted errors", async () => {
  const slow = ask("chat", "slow");
  const id = String(seq);
  assert.equal((await ask("chat", "mock")).at(-1).type, "done");
  bridge.stdin.write(JSON.stringify({ id, cancel: true }) + "\n");
  assert.equal((await slow).at(-1).reason, "cancelled");
  const failed = await ask("chat", "bad");
  assert.equal(failed.at(-1).type, "error");
  assert.ok(!JSON.stringify(failed).includes("secret-api-key"));
});

test("loopback latency sample", async (t) => {
  for (const size of [1024, 1024 * 1024]) {
    const request = [{ ...user, content: "x".repeat(size) }];
    const times = [];
    for (let i = 0; i < 10; i++) {
      const start = performance.now();
      assert.equal((await ask("chat", "mock", request)).at(-1).type, "done");
      times.push(performance.now() - start);
    }
    t.diagnostic(
      size +
        " bytes median " +
        times.sort((a, b) => a - b)[5].toFixed(1) +
        " ms",
    );
  }
});

test(
  "Rust exec dispatches a real worker via Pi",
  { skip: !process.env.POLYACT_PI_TEST_EXEC },
  async () => {
    const dir = await mkdtemp(join(tmpdir(), "polyact-pi-"));
    try {
      await writeFile(join(dir, "config.toml"), "scheduler = true\n[features]\nplugins = false\n");
      const child = spawn(
        process.env.POLYACT_PI_TEST_EXEC,
        [
          "--skip-git-repo-check",
          "--color",
          "never",
          "--model",
          "pi/chat/process-test",
          "-c",
          "features.hooks=false",
          "-c",
          "features.shell_snapshot=false",
          "-c",
          "features.code_mode=false",
          "-c",
          "features.code_mode_only=false",
          "-c",
          "openai_base_url=" + JSON.stringify(baseUrl + "/native"),
          "Inspect the test fixture",
        ],
        {
          cwd: dir,
          timeout: 60000,
          stdio: ["ignore", "pipe", "pipe"],
          env: {
            PATH: process.env.PATH,
            SystemRoot: process.env.SystemRoot,
            HOME: dir,
            POLYACT_HOME: dir,
            POLYACT_API_KEY: "native-fixture-key",
            POLYACT_PI_CHAT_API_KEY: "pi-fixture-key",
            POLYACT_PI_CHAT_BASE_URL: baseUrl,
            POLYACT_PI_NODE: process.execPath,
            POLYACT_PI_BRIDGE: fileURLToPath(
              new URL("../bridge.mjs", import.meta.url),
            ),
          },
        },
      );
      let output = "",
        errors = "";
      child.stdout.on("data", (data) => {
        output += data;
      });
      child.stderr.on("data", (data) => {
        errors += data;
      });
      const [code] = await once(child, "close");
      assert.equal(code, 0, errors);
      assert.equal(output.trim(), "Completed.", errors);
      const frames = seen.filter((s) => s.json.model === "process-test");
      assert.equal(frames.length, 4);
      assert.ok(
        frames.every(
          (f) => f.headers.authorization === "Bearer pi-fixture-key",
        ),
      );
      assert.ok(frames[0].json.tools.some((t) => t.function.name === "send"));
      assert.ok(!frames[2].json.tools.some((t) => t.function.name === "send"));
      assert.ok(JSON.stringify(frames[3].json).includes("Worker result."));
      assert.ok(!JSON.stringify(frames).includes("native-fixture-key"));
    } finally {
      await rm(dir, { recursive: true, force: true });
    }
  },
);

for (const [provider, model, key, endpoint] of [
  ["anthropic", "claude-sonnet-4-6", "ANTHROPIC_API_KEY", "/messages"],
  ["google", "gemini-2.5-flash", "GEMINI_API_KEY", "streamGenerateContent"],
  ["azure", "deepseek-v4-pro", "AZURE_OPENAI_API_KEY", "chat/completions"],
]) {
  test(
    "Rust exec uses only the " + provider + " key with no native login",
    { skip: !process.env.POLYACT_PI_TEST_EXEC },
    async () => {
      const dir = await mkdtemp(join(tmpdir(), "polyact-pi-"));
      try {
        await writeFile(join(dir, "config.toml"), "scheduler = false\n[features]\nplugins = false\n");
        const start = seen.length;
        const child = spawn(
          process.env.POLYACT_PI_TEST_EXEC,
          [
            "--skip-git-repo-check",
            "--color",
            "never",
            "--model",
            "pi/" + provider + "/" + model,
            "-c",
            "features.hooks=false",
            "-c",
            "features.shell_snapshot=false",
            "-c",
            "features.code_mode=true",
            "-c",
            "features.code_mode_only=true",
            "-c",
            'model_reasoning_effort="medium"',
            "test-signed-call rust-pi-tool-probe",
          ],
          {
            cwd: dir,
            timeout: 45000,
            stdio: ["ignore", "pipe", "pipe"],
            env: {
              PATH: process.env.PATH,
              SystemRoot: process.env.SystemRoot,
              HOME: dir,
              POLYACT_HOME: dir,
              [key]: "provider-fixture-key",
              ...(provider === "azure"
                ? {
                    AZURE_OPENAI_BASE_URL: baseUrl,
                    AZURE_OPENAI_DEPLOYMENT_NAME_MAP:
                      "deepseek-v4-pro=fixture-deployment",
                    GEMINI_API_KEY: "unrelated-secret",
                  }
                : {
                    ["POLYACT_PI_" + provider.toUpperCase() + "_BASE_URL"]:
                      baseUrl,
                  }),
              POLYACT_PI_NODE: process.execPath,
              POLYACT_PI_BRIDGE: fileURLToPath(
                new URL("../bridge.mjs", import.meta.url),
              ),
            },
          },
        );
        let output = "",
          errors = "";
        child.stdout.on("data", (data) => {
          output += data;
        });
        child.stderr.on("data", (data) => {
          errors += data;
        });
        const [code] = await once(child, "close");
        assert.equal(code, 0, errors);
        assert.equal(output.trim(), "hello", errors);
        const frames = seen.slice(start);
        if (provider === "azure") {
          assert.equal(frames.length, 1);
          assert.ok(frames[0].url.includes(endpoint));
          assert.equal(frames[0].json.model, "fixture-deployment");
          assert.ok(
            JSON.stringify(frames[0].headers).includes("provider-fixture-key"),
          );
          assert.ok(!JSON.stringify(frames).includes("unrelated-secret"));
          return;
        }
        assert.equal(frames.length, 2);
        const replay = JSON.stringify(frames[1].json);
        assert.match(
          replay,
          provider === "anthropic"
            ? /"signature":"sig"/
            : /"thoughtSignature":"c2ln"/,
        );
        assert.ok(replay.includes("11009"), replay.slice(-1500));
        assert.ok(frames[0].url.includes(endpoint));
        assert.ok(
          JSON.stringify(frames[0].headers).includes("provider-fixture-key"),
        );
      } finally {
        await rm(dir, { recursive: true, force: true });
      }
    },
  );
}

for (const scheduler of [true, false]) {
  test(
    `Rust exec resumes Pi without native login (scheduler=${scheduler})`,
    { skip: !process.env.POLYACT_PI_TEST_EXEC, timeout: 120000 },
    async () => {
      const dir = await mkdtemp(join(tmpdir(), "polyact-pi-resume-"));
      try {
        await writeFile(
          join(dir, "config.toml"),
          `scheduler = ${scheduler}\n[features]\nplugins = false\nhooks = false\nshell_snapshot = false\n`,
        );
        const model = scheduler ? "resume-process" : "resume-single";
        async function run(args, native = false) {
          const child = spawn(
            process.env.POLYACT_PI_TEST_EXEC,
            ["--skip-git-repo-check", "--json", ...args],
            {
              cwd: dir,
              timeout: 30000,
              stdio: ["ignore", "pipe", "pipe"],
              env: {
                PATH: process.env.PATH,
                SystemRoot: process.env.SystemRoot,
                HOME: dir,
                POLYACT_HOME: dir,
                POLYACT_PI_CHAT_API_KEY: "fixture-only",
                POLYACT_PI_CHAT_BASE_URL: baseUrl,
                POLYACT_PI_NODE: process.execPath,
                POLYACT_PI_BRIDGE: fileURLToPath(
                  new URL("../bridge.mjs", import.meta.url),
                ),
              },
            },
          );
          let stdout = "",
            stderr = "";
          child.stdout.on("data", (chunk) => (stdout += chunk));
          child.stderr.on("data", (chunk) => (stderr += chunk));
          const [code] = await once(child, "close");
          if (native) {
            assert.notEqual(code, 0);
            assert.match(stderr, /Not logged in/);
            return;
          }
          assert.equal(code, 0, stderr);
          const events = stdout.trim().split(/\r?\n/).map(JSON.parse);
          const id = events.find((e) => e.type === "thread.started").thread_id;
          assert.ok(id);
          return id;
        }
        const id = await run(["--model", "pi/chat/" + model, "first-probe"]);
        assert.equal(await run(["resume", "--last", "second-probe"]), id);
        assert.equal(await run(["resume", id, "third-probe"]), id);
        await run(["--model", "gpt-5", "resume", id, "native"], true);
        const frames = seen.filter((s) => s.json.model === model);
        assert.equal(frames.length, 3);
        assert.ok(JSON.stringify(frames[2].json).includes("third-probe"));
      } finally {
        await rm(dir, { recursive: true, force: true });
      }
    },
  );
}
