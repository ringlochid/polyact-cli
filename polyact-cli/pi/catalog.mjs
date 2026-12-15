import { builtinModels } from "@earendil-works/pi-ai/providers/all";
import { PI_AI_VERSION } from "@earendil-works/pi-ai";
import { access, writeFile } from "node:fs/promises";
import { isAbsolute } from "node:path";
import { pathToFileURL } from "node:url";

export const identity = {
  userAgent: { custom: "PolyAct (pi-ai/" + PI_AI_VERSION + ")" },
};
export const registry = builtinModels({
  identity,
  authContext: {
    env: async () => undefined,
    fileExists: async (path) =>
      isAbsolute(path) &&
      (await access(path).then(
        () => true,
        () => false,
      )),
  },
});
registry.deleteProvider("openai-codex");
registry.deleteProvider("google-ai-ultra");

export const directory = new Map(
  registry
    .getProviders()
    .filter((p) => p.auth.apiKey && p.getModels().length)
    .map((p) => [
      p.id,
      // The SDK bundles VS Code extension identity headers on Copilot
      // models. Use only the caller's explicit token and PolyAct identity.
      new Map(
        p
          .getModels()
          .map((model) => [
            model.id,
            p.id === "github-copilot"
              ? { ...model, headers: undefined }
              : model,
          ]),
      ),
    ]),
);

const keyNames = {
  "anthropic": ["ANTHROPIC_API_KEY"],
  "amazon-bedrock": ["AWS_BEARER_TOKEN_BEDROCK"],
  "google-vertex": ["GOOGLE_CLOUD_API_KEY"],
  "openai": ["POLYACT_PI_OPENAI_API_KEY"],
  "cloudflare-ai-gateway": ["CLOUDFLARE_API_KEY"],
  "cloudflare-workers-ai": ["CLOUDFLARE_API_KEY"],
};

// Probe only with an empty fake auth context. No filesystem access, env reads,
// credential refresh, model discovery requests or caller-provided env names.
export async function keysFor(provider) {
  if (Object.hasOwn(keyNames, provider)) return keyNames[provider];
  const keys = [];
  await registry.getProvider(provider).auth.apiKey.resolve({
    signal: new AbortController().signal,
    ctx: {
      env: async (key) => {
        keys.push(key);
      },
      fileExists: async () => false,
    },
  });
  if (
    !keys.length ||
    keys.some(
      (key) =>
        !/^([A-Z0-9_]+_API_KEY|HF_TOKEN|COPILOT_GITHUB_TOKEN)$/.test(key),
    )
  ) {
    throw new Error("Review credential requirements for " + provider);
  }
  return keys;
}

export async function manifest() {
  const entries = {};
  for (const [provider, models] of directory) {
    const windows = Object.fromEntries(
      [...models.values()].map((m) => [m.id, m.contextWindow]),
    );
    const textOnly = [...models.values()]
      .filter((m) => !m.input.includes("image"))
      .map((m) => m.id);
    entries[provider] = { keys: await keysFor(provider), windows, textOnly };
  }
  // Stable per-provider formatting, including model IDs that contain slashes.
  return (
    "{\n" +
    Object.entries(entries)
      .map(
        ([name, data]) =>
          "  " + JSON.stringify(name) + ": " + JSON.stringify(data),
      )
      .join(",\n") +
    "\n}\n"
  );
}

export const manifestPath = new URL(
  "../../polyact-rs/models-manager/pi-models.json",
  import.meta.url,
);
if (
  process.argv[1] &&
  pathToFileURL(process.argv[1]).href === import.meta.url
) {
  await writeFile(manifestPath, await manifest());
}

export function resolveModel({ provider, model: id, baseUrl }) {
  if (!id || /\s/.test(id)) throw new Error("invalid model");
  const model = directory.get(provider)?.get(id);
  if (model) return baseUrl ? { ...model, baseUrl } : model;
  // Preserve custom Chat deployments and explicit model ids for the two
  // existing single-protocol routes, including versions outside Pi's snapshot.
  const api = new Map([
    ["anthropic", "anthropic-messages"],
    ["google", "google-generative-ai"],
    ["chat", "openai-completions"],
  ]).get(provider);
  if (!api || (provider === "chat" && !baseUrl))
    throw new Error("unknown provider or model");
  return {
    id,
    provider,
    api,
    name: id,
    baseUrl: baseUrl || registry.getProvider(provider).baseUrl,
    input: ["text", "image"],
    reasoning: false,
    contextWindow: 128000,
    maxTokens: 8192,
    cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0 },
  };
}

export async function backend(request) {
  const model = resolveModel(request);
  if (model.provider === "chat") {
    const { streamSimple } = await import(
      "@earendil-works/pi-ai/api/openai-completions"
    );
    return { model, streamSimple };
  }
  return { model, streamSimple: registry.streamSimple.bind(registry) };
}
