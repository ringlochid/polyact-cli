import { test } from "node:test";
import assert from "node:assert/strict";
import { createHash } from "node:crypto";
import { mkdtemp, rm, readFile, writeFile } from "node:fs/promises";
import { tmpdir } from "node:os";
import { join } from "node:path";
import { adapt } from "../adapter.mjs";
import {
  directory,
  manifest,
  manifestPath,
  registry,
  backend,
  identity,
  resolveModel,
} from "../catalog.mjs";
import { command } from "../cli.mjs";

test("worker image projection follows model changes without altering history", () => {
  const image = { type: "input_image", image_url: "data:image/png;base64,YWJj" };
  const request = {
    tools: [],
    input: [
      {
        type: "message",
        role: "user",
        content: [{ type: "input_text", text: "Inspect u1-image-1" }, image],
      },
      { type: "function_call", name: "view", call_id: "1", arguments: "{}" },
      { type: "function_call_output", call_id: "1", output: [image] },
    ],
  };
  const project = (id) =>
    JSON.stringify(
      adapt(directory.get("deepseek").get(id), request).context,
      (key, value) => (key === "timestamp" ? undefined : value),
    );
  const before = project("deepseek-flash");
  assert.equal(before.match(/YWJj/g)?.length, 2);
  const textOnly = project("deepseek-v4-pro");
  assert.match(textOnly, /Inspect u1-image-1/);
  assert.doesNotMatch(textOnly, /YWJj/);
  assert.equal(textOnly.match(/Image unavailable/g)?.length, 2);
  assert.equal(project("deepseek-flash"), before);
});

test("Rust inventory matches installed provider registry exactly", async () => {
  assert.equal(
    (await readFile(manifestPath, "utf8")).replaceAll("\r\n", "\n"),
    await manifest(),
  );
  const output = [];
  await command(["list"], "", (line) => output.push(line));
  assert.equal(output.length, 1678);
  assert.equal(directory.size, 41);
  assert.equal(new Set(output.map((line) => line.split("\t")[1])).size, 9);
  for (const [provider, models] of directory) {
    for (const [id, model] of models) {
      assert.ok(model.contextWindow > 0);
      assert.equal(resolveModel({ provider, model: id }), model);
      assert.equal(model.provider, provider);
      assert.ok(!/\s/.test(id));
    }
  }
  for (const provider of [
    "google-ai-ultra",
    "openai-codex",
    "typesafe",
    "__proto__",
    "not-a-provider",
  ]) {
    assert.throws(() => resolveModel({ provider, model: "model" }));
    await assert.rejects(command(["login", provider]));
  }
});

test(
  "OAuth PKCE uses the loopback callback and isolated login file",
  { timeout: 10000 },
  async (t) => {
    const home = await mkdtemp(join(tmpdir(), "polyact-oauth-"));
    t.after(() => rm(home, { recursive: true, force: true }));
    const original = globalThis.fetch;
    let challenge, callback;
    t.mock.method(globalThis, "fetch", async (url, init) => {
      assert.equal(String(url), "https://openrouter.ai/api/v1/auth/keys");
      const body = JSON.parse(init.body);
      assert.equal(body.code, "fixture-code");
      assert.equal(
        createHash("sha256").update(body.code_verifier).digest("base64url"),
        challenge,
      );
      return Response.json({ key: "fixture-login-key" });
    });
    const lines = [];
    await command(["login", "openrouter"], home, (line) => {
      lines.push(line);
      if (!line.includes("https://")) return;
      const url = new URL(line.split("\n").at(-1));
      assert.equal(url.origin, "https://openrouter.ai");
      challenge = url.searchParams.get("code_challenge");
      const redirect = new URL(url.searchParams.get("callback_url"));
      assert.equal(redirect.hostname, "127.0.0.1");
      redirect.searchParams.set("code", "fixture-code");
      callback = original(redirect);
    });
    assert.ok((await callback).ok);
    const file = join(home, ".polyact-pi/openrouter.key");
    assert.equal(await readFile(file, "utf8"), "fixture-login-key");
    assert.ok(!lines.join("").includes("fixture-login-key"));
    await command(["logout", "openrouter"], home, () => {});
    await assert.rejects(readFile(file), { code: "ENOENT" });
  },
);

test("cloud identities resolve only with request-specific settings", async (t) => {
  const opts = {
    env: {
      AWS_REGION: "us-east-1",
      AWS_ACCESS_KEY_ID: "testid",
      AWS_SECRET_ACCESS_KEY: "testsecret",
    },
  };
  assert.ok(await registry.getAuth("amazon-bedrock", opts));
  assert.ok(
    await registry.getAuth("amazon-bedrock", { env: { AWS_PROFILE: "test" } }),
  );
  const home = await mkdtemp(join(tmpdir(), "polyact-adc-"));
  t.after(() => rm(home, { recursive: true, force: true }));
  const path = join(home, "adc.json");
  await writeFile(path, "{}");
  assert.ok(
    await registry.getAuth("google-vertex", {
      env: {
        GOOGLE_APPLICATION_CREDENTIALS: path,
        GOOGLE_CLOUD_PROJECT: "fixture",
        GOOGLE_CLOUD_LOCATION: "global",
      },
    }),
  );
  assert.equal(await registry.getAuth("google-vertex", opts), undefined);
  assert.equal(await registry.getAuth("amazon-bedrock"), undefined);
  assert.equal(await registry.getAuth("openrouter"), undefined);
});

function response(api) {
  const usage = {
    input: 5,
    output: 1,
    totalTokens: 6,
    cacheRead: 0,
    cacheWrite: 0,
  };
  const item = {
    id: "msg_test",
    role: "assistant",
    type: "message",
    content: [{ type: "output_text", text: "ok", annotations: [] }],
  };
  let events;
  switch (api) {
    case "openai-responses":
    case "azure-openai-responses":
      events = [
        { type: "response.created", response: { id: "resp_test" } },
        {
          type: "response.output_item.added",
          item: { ...item, content: [] },
          output_index: 0,
        },
        {
          type: "response.content_part.added",
          part: { type: "output_text", text: "", annotations: [] },
          content_index: 0,
          output_index: 0,
        },
        {
          type: "response.output_text.delta",
          delta: "ok",
          output_index: 0,
          content_index: 0,
        },
        { type: "response.output_item.done", item, output_index: 0 },
        {
          type: "response.completed",
          response: {
            status: "completed",
            output: [item],
            usage: { input_tokens: 5, output_tokens: 1, total_tokens: 6 },
          },
        },
      ];
      break;
    case "anthropic-messages":
      events = [
        {
          type: "message_start",
          message: {
            id: "msg_test",
            role: "assistant",
            content: [],
            usage: { input_tokens: 5, output_tokens: 0 },
          },
        },
        {
          type: "content_block_start",
          index: 0,
          content_block: { type: "text", text: "" },
        },
        {
          type: "content_block_delta",
          index: 0,
          delta: { type: "text_delta", text: "ok" },
        },
        { type: "content_block_stop", index: 0 },
        {
          type: "message_delta",
          delta: { stop_reason: "end_turn" },
          usage: { output_tokens: 1 },
        },
        { type: "message_stop" },
      ];
      break;
    case "google-vertex":
    case "google-generative-ai":
      events = [
        {
          candidates: [
            {
              content: { role: "model", parts: [{ text: "ok" }] },
              finishReason: "STOP",
            },
          ],
          usageMetadata: {
            promptTokenCount: 5,
            candidatesTokenCount: 1,
            totalTokenCount: 6,
          },
        },
      ];
      break;
    case "mistral-conversations":
    case "openai-completions":
      events = [
        {
          id: "mock",
          object: "chat.completion.chunk",
          model: "test",
          choices: [
            {
              index: 0,
              delta: { role: "assistant", content: "ok" },
              finish_reason: "stop",
            },
          ],
          usage: { prompt_tokens: 5, completion_tokens: 1, total_tokens: 6 },
        },
      ];
      break;
    case "pi-messages":
      events = [
        { type: "start" },
        { type: "text_start", contentIndex: 0 },
        { type: "text_delta", delta: "ok", contentIndex: 0 },
        { type: "text_end", contentIndex: 0, content: "ok" },
        { type: "done", reason: "stop", usage },
      ];
      break;
    default:
      throw new Error(api);
  }
  const sse = events
    .map(
      (e) =>
        (api === "anthropic-messages" ? "event: " + e.type + "\n" : "") +
        "data: " +
        JSON.stringify(e) +
        "\n\n",
    )
    .join("");
  return new Response(sse, {
    headers: { "content-type": "text/event-stream" },
  });
}

test("simulate every provider/protocol pair with the real Pi stream adapters", async (t) => {
  const { BedrockRuntimeClient } = await import(
    "@aws-sdk/client-bedrock-runtime"
  );
  t.mock.method(BedrockRuntimeClient.prototype, "send", async (command) => {
    assert.ok(command.input.messages.length);
    return {
      $metadata: { requestId: "mock" },
      stream: [
        { messageStart: { role: "assistant" } },
        { contentBlockDelta: { contentBlockIndex: 0, delta: { text: "ok" } } },
        { contentBlockStop: { contentBlockIndex: 0 } },
        { messageStop: { stopReason: "end_turn" } },
        {
          metadata: {
            usage: { inputTokens: 5, outputTokens: 1, totalTokens: 6 },
          },
        },
      ],
    };
  });
  let api;
  const seen = [];
  const fakeFetch = async (url, init) => {
    seen.push({
      url: String(url),
      headers: new Headers(init.headers),
      body: JSON.parse(init.body),
    });
    return response(api);
  };
  t.mock.method(globalThis, "fetch", fakeFetch);
  const pairs = new Set();
  let expectedRequests = 0;
  for (const [provider, models] of directory) {
    for (const entry of models.values()) {
      const pair =
        provider +
        "/" +
        entry.api +
        (process.env.POLYACT_PI_TEST_ALL_MODELS === "1" ? "/" + entry.id : "");
      if (pairs.has(pair)) continue;
      pairs.add(pair);
      if (provider !== "amazon-bedrock") expectedRequests++;
      await t.test(pair, async () => {
        const { model, streamSimple } = await backend({
          provider,
          model: entry.id,
        });
        api = model.api;
        const env = {};
        if (provider === "azure")
          Object.assign(env, {
            AZURE_OPENAI_BASE_URL: "https://example.openai.azure.com",
            AZURE_OPENAI_DEPLOYMENT_NAME_MAP: model.id + "=test-deployment",
          });
        if (provider.startsWith("cloudflare"))
          Object.assign(env, {
            CLOUDFLARE_ACCOUNT_ID: "test-account",
            CLOUDFLARE_GATEWAY_ID: "test-gateway",
          });
        if (provider === "amazon-bedrock") env.AWS_REGION = "us-east-1";
        const { context } = adapt(model, {
          instructions: "Fixture",
          tools: [{ type: "custom", name: "exec", description: "Example" }],
          input: [{ type: "message", role: "user", content: "Hi" }],
        });
        const options = {
          identity,
          apiKey: "test-fixture-key",
          env,
          signal: AbortSignal.timeout(4000),
          maxRetries: 0,
        };
        if (provider !== "amazon-bedrock") options.fetch = fakeFetch;
        const events = [];
        for await (const event of streamSimple(model, context, options))
          events.push(event);
        assert.equal(
          events.at(-1)?.type,
          "done",
          events.at(-1)?.error?.errorMessage,
        );
        assert.equal(
          events
            .filter((e) => e.type === "text_delta")
            .map((e) => e.delta)
            .join(""),
          "ok",
        );
        if (provider === "azure")
          assert.equal(seen.at(-1).body.model, "test-deployment");
        if (provider === "github-copilot") {
          const headers = seen.at(-1).headers;
          assert.equal(headers.has("copilot-integration-id"), false);
          assert.equal(headers.has("editor-version"), false);
          assert.match(headers.get("user-agent"), /PolyAct/);
        }
        if (provider.startsWith("cloudflare"))
          assert.ok(seen.at(-1).url.includes("test-account"));
      });
    }
  }
  assert.equal(seen.length, expectedRequests);
});
