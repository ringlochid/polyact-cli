import { test } from "node:test";
import assert from "node:assert/strict";
import { createServer } from "node:http";
import { once } from "node:events";
import { spawn } from "node:child_process";
import { createInterface } from "node:readline";
import { mkdtemp, rm, writeFile } from "node:fs/promises";
import { fileURLToPath } from "node:url";
import { tmpdir } from "node:os";
import { join } from "node:path";

test(
  "native scheduler delegates to a Pi worker with isolated credentials",
  { skip: !process.env.POLYACT_PI_TEST_CLI, timeout: 60000 },
  async () => {
    const home = await mkdtemp(join(tmpdir(), "polyact-mixed-"));
    const messages = [];
    let native = 0;
    const server = createServer(async (req, res) => {
      if (req.method === "GET") {
        res.writeHead(200, { "Content-Type": "application/json" });
        return res.end(JSON.stringify({ models: [] }));
      }
      let body = "";
      for await (const chunk of req) body += chunk;
      messages.push({ path: req.url, key: req.headers.authorization, body });
      res.writeHead(200, { "Content-Type": "text/event-stream" });
      const emit = (data) =>
        res.write("data: " + JSON.stringify(data) + "\n\n");
      if (req.url === "/pi/chat/completions") {
        emit({
          id: "chatcmpl-pi",
          object: "chat.completion.chunk",
          model: "worker-test",
          choices: [
            {
              index: 0,
              delta: { role: "assistant", content: "Worker evidence." },
              finish_reason: "stop",
            },
          ],
        });
        return res.end("data: [DONE]\n\n");
      }
      const id = "resp_" + ++native;
      const text =
        [
          "[intent] Inspecting.",
          "[internal] Waiting.",
          "[judgement] Accepted.\n[to user] Finished.",
        ][native - 1] ?? "[to user] Unexpected request.";
      emit({ type: "response.created", response: { id } });
      emit({
        type: "response.output_item.done",
        item: {
          type: "message",
          id: "msg_" + native,
          role: "assistant",
          content: [{ type: "output_text", text }],
        },
      });
      if (native === 1) {
        emit({
          type: "response.output_item.done",
          item: {
            type: "function_call",
            call_id: "dispatch",
            name: "send",
            arguments: JSON.stringify({
              questions: [
                {
                  to: "new",
                  text: "Inspect the fixture",
                  title: "Inspect",
                  workspace: "main",
                },
              ],
            }),
          },
        });
      }
      emit({
        type: "response.completed",
        response: {
          id,
          usage: { input_tokens: 10, output_tokens: 5, total_tokens: 15 },
        },
      });
      res.end();
    });
    server.listen(0, "127.0.0.1");
    await once(server, "listening");
    const base = "http://127.0.0.1:" + server.address().port;
    await writeFile(
      join(home, "config.toml"),
      'scheduler = true\nopenai_base_url = "' +
        base +
        '/native"\n[features]\nplugins = false\nhooks = false\nshell_snapshot = false\n',
    );
    await writeFile(
      join(home, "auth.json"),
      JSON.stringify({ OPENAI_API_KEY: "native-fixture" }),
    );
    const proc = spawn(process.env.POLYACT_PI_TEST_CLI, ["app-server"], {
      cwd: home,
      timeout: 50000,
      env: {
        PATH: process.env.PATH,
        SystemRoot: process.env.SystemRoot,
        HOME: home,
        POLYACT_HOME: home,
        POLYACT_PI_CHAT_BASE_URL: base + "/pi",
        POLYACT_PI_CHAT_API_KEY: "pi-fixture",
        POLYACT_PI_NODE: process.execPath,
        POLYACT_PI_BRIDGE: fileURLToPath(
          new URL("../bridge.mjs", import.meta.url),
        ),
      },
    });
    let errors = "";
    proc.stderr.on("data", (data) => {
      errors += data;
    });
    const lines = createInterface({ input: proc.stdout })[
      Symbol.asyncIterator
    ]();
    async function receive(filter) {
      for (;;) {
        const { value, done } = await lines.next();
        assert.ok(!done, errors.slice(-2000));
        const message = JSON.parse(value);
        if (message.method === "error")
          throw new Error(JSON.stringify(message.params));
        if (filter(message)) return message;
      }
    }
    let seq = 0;
    async function request(method, params) {
      const id = ++seq;
      proc.stdin.write(JSON.stringify({ id, method, params }) + "\n");
      const response = await receive((m) => m.id === id);
      assert.ok(!response.error, JSON.stringify(response.error));
      return response.result;
    }
    try {
      await request("initialize", {
        clientInfo: { name: "polyact-pi-test", version: "1" },
        capabilities: { experimentalApi: true },
      });
      proc.stdin.write('{"method":"initialized"}\n');
      const start = await request("thread/start", {
        model: "gpt-5.5",
        cwd: home,
      });
      const threadId = start.thread.id;
      await request("polyact/settings/set", {
        threadId,
        role: "thread",
        model: "pi/chat/worker-test",
      });
      await request("turn/start", {
        threadId,
        input: [{ type: "text", text: "Inspect this fixture" }],
      });
      await receive((m) => m.method === "turn/completed");
      assert.deepEqual(
        messages.map((m) => m.path),
        [
          "/native/responses",
          "/native/responses",
          "/pi/chat/completions",
          "/native/responses",
        ],
      );
      assert.deepEqual(
        messages.map((m) => m.key),
        [
          "Bearer native-fixture",
          "Bearer native-fixture",
          "Bearer pi-fixture",
          "Bearer native-fixture",
        ],
      );
      assert.ok(messages[3].body.includes("Worker evidence."));
      assert.ok(
        !messages.some(
          (m) =>
            m.body.includes("native-fixture") || m.body.includes("pi-fixture"),
        ),
      );
    } finally {
      proc.stdin.end();
      if (proc.exitCode === null && proc.signalCode === null)
        await once(proc, "close");
      server.closeAllConnections();
      server.close();
      await rm(home, { recursive: true, force: true });
    }
  },
);
