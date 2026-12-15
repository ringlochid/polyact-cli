import { mkdir, open, rename, rm } from "node:fs/promises";
import { homedir } from "node:os";
import { join } from "node:path";
import { randomUUID } from "node:crypto";
import { pathToFileURL } from "node:url";
import { builtinModels } from "@earendil-works/pi-ai/providers/all";
import { directory, keysFor, identity } from "./catalog.mjs";

export async function loginOpenRouter(notify) {
  // Bind loopback only. A random callback path and PKCE are managed by pi-ai.
  process.env.PI_OAUTH_CALLBACK_HOST = "127.0.0.1";
  const credential = await builtinModels({ identity }).login(
    "openrouter",
    "oauth",
    {
      signal: AbortSignal.timeout(300000),
      notify: (event) => {
        if (event.type === "auth_url") notify(event.url);
      },
      prompt: ({ signal }) =>
        new Promise((resolve) =>
          signal.addEventListener("abort", () => resolve(""), { once: true }),
        ),
    },
  );
  if (!credential?.access) throw new Error("no key returned");
  return credential.access;
}

export async function command(
  [action, target, ...args],
  home = homedir(),
  notify = console.log,
) {
  if (action === "list") {
    const query = [target, ...args].filter(Boolean).join(" ").toLowerCase();
    for (const [provider, models] of directory) {
      const keys = await keysFor(provider);
      for (const model of models.values()) {
        const slug = "pi/" + provider + "/" + model.id;
        if (slug.toLowerCase().includes(query)) {
          notify(
            [slug, model.api, model.contextWindow, keys.join(" | ")].join("\t"),
          );
        }
      }
    }
    return;
  }
  if (
    target !== "openrouter" ||
    args.length ||
    !["login", "logout"].includes(action)
  ) {
    throw new Error(
      "Usage: pa pi list [filter] | pa pi login openrouter | pa pi logout openrouter",
    );
  }
  const dir = join(home, ".polyact-pi");
  const file = join(dir, "openrouter.key");
  if (action === "logout") {
    await rm(file, { force: true });
    notify(
      "Removed local OpenRouter login. Revoke the key in your OpenRouter account if needed.",
    );
    return;
  }
  const key = await loginOpenRouter((url) =>
    notify("Open this link in a browser on this machine:\n" + url),
  );
  await mkdir(dir, { recursive: true, mode: 0o700 });
  const tmp = join(dir, randomUUID());
  try {
    const handle = await open(tmp, "wx", 0o600);
    try {
      await handle.writeFile(key);
    } finally {
      await handle.close();
    }
    await rename(tmp, file);
  } finally {
    await rm(tmp, { force: true });
  }
  notify(
    "OpenRouter sign-in saved in ~/.polyact-pi/openrouter.key. OPENROUTER_API_KEY has priority.",
  );
}

if (
  process.argv[1] &&
  pathToFileURL(process.argv[1]).href === import.meta.url
) {
  try {
    await command(process.argv.slice(2));
  } catch {
    console.error(
      "Pi command failed. Use list [filter], login openrouter or logout openrouter.",
    );
    process.exitCode = 1;
  }
}
