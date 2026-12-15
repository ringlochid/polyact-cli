#!/usr/bin/env node
// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
// Unified entry point for the PolyAct CLI.

import { spawn } from "node:child_process";
import { existsSync, readFileSync, realpathSync } from "fs";
import { createRequire } from "node:module";
import { constants } from "node:os";
import path from "path";
import { fileURLToPath } from "url";

// __dirname equivalent in ESM
const __filename = fileURLToPath(import.meta.url);
const __dirname = path.dirname(__filename);
const require = createRequire(import.meta.url);
const polyactPackageRoot = realpathSync(path.join(__dirname, ".."));

if (
  process.argv[2] === "pi" &&
  existsSync(path.join(polyactPackageRoot, "pi", "cli.mjs"))
) {
  try {
    const { command } = await import("../pi/cli.mjs");
    await command(process.argv.slice(3));
  } catch {
    console.error(
      "Pi command failed. Use pa pi list [filter], pa pi login openrouter or pa pi logout openrouter.",
    );
    process.exitCode = 1;
  }
  // Allow pending output to drain without starting the native client.
  await new Promise((resolve) => process.stdout.write("", resolve));
  process.exit(process.exitCode ?? 0);
}

const PLATFORM_PACKAGE_BY_TARGET = {
  "x86_64-unknown-linux-musl": "@polyact/cli-linux-x64",
  "aarch64-unknown-linux-musl": "@polyact/cli-linux-arm64",
  "x86_64-apple-darwin": "@polyact/cli-darwin-x64",
  "aarch64-apple-darwin": "@polyact/cli-darwin-arm64",
  "x86_64-pc-windows-msvc": "@polyact/cli-win32-x64",
  "aarch64-pc-windows-msvc": "@polyact/cli-win32-arm64",
};

const { platform, arch } = process;

let targetTriple = null;
switch (platform) {
  case "linux":
  case "android":
    switch (arch) {
      case "x64":
        targetTriple = "x86_64-unknown-linux-musl";
        break;
      case "arm64":
        targetTriple = "aarch64-unknown-linux-musl";
        break;
      default:
        break;
    }
    break;
  case "darwin":
    switch (arch) {
      case "x64":
        targetTriple = "x86_64-apple-darwin";
        break;
      case "arm64":
        targetTriple = "aarch64-apple-darwin";
        break;
      default:
        break;
    }
    break;
  case "win32":
    switch (arch) {
      case "x64":
        targetTriple = "x86_64-pc-windows-msvc";
        break;
      case "arm64":
        targetTriple = "aarch64-pc-windows-msvc";
        break;
      default:
        break;
    }
    break;
  default:
    break;
}

if (!targetTriple) {
  throw new Error(`Unsupported platform: ${platform} (${arch})`);
}

const platformPackage = PLATFORM_PACKAGE_BY_TARGET[targetTriple];
if (!platformPackage) {
  throw new Error(`Unsupported target triple: ${targetTriple}`);
}

function findPolyActExecutable() {
  const executable = platform === "win32" ? "polyact.exe" : "polyact";
  const targets =
    platform === "linux"
      ? [targetTriple, targetTriple.replace(/-musl$/, "-gnu")]
      : [targetTriple];
  // A self-contained local tarball owns its runtime. It must never resolve a
  // platform package from a different installation higher in node_modules.
  let vendor = path.join(polyactPackageRoot, "vendor");
  const expected = require("../package.json").optionalDependencies?.[platformPackage];
  if (!existsSync(vendor) && expected) {
    const manifest = `${platformPackage}/package.json`;
    try {
      const resolved = require.resolve(manifest);
      const runtime = require(resolved);
      // Private development bundles use npm aliases. Registry releases pin
      // the real platform package so a stale ancestor cannot supply the CLI.
      if (!expected.startsWith("npm:") &&
          (runtime.name !== platformPackage || runtime.version !== expected)) {
        throw new Error(`Expected ${platformPackage}@${expected}`);
      }
      vendor = path.join(path.dirname(resolved), "vendor");
    } catch (error) {
      if (error.code !== "MODULE_NOT_FOUND") throw error;
    }
  }
  for (const target of targets) {
    const entry = path.join(vendor, target, "bin", executable);
    if (existsSync(entry)) {
      return entry;
    }
  }
  throw new Error(
    `Missing PolyAct runtime for ${platform}/${arch}. ` +
      (expected
        ? `Reinstall @polyact/cli@${require("../package.json").version} with --include=optional.`
        : "Install a local PolyAct package for this platform."),
  );
}

const binaryPath = findPolyActExecutable();

function isPnpmOwnedPolyActInstall(nodeModulesDir) {
  if (!existsSync(path.join(nodeModulesDir, ".modules.yaml"))) {
    return false;
  }

  try {
    return (
      realpathSync(path.join(nodeModulesDir, "@polyact", "cli")) ===
      polyactPackageRoot
    );
  } catch {
    return false;
  }
}

function isVitePlusOwnedPolyActInstall(packagesDir) {
  if (path.basename(packagesDir) !== "packages") {
    return false;
  }

  try {
    const metadata = JSON.parse(
      readFileSync(path.join(packagesDir, "@polyact", "cli.json"), "utf8"),
    );
    if (metadata.name !== "@polyact/cli") {
      return false;
    }

    // Vite+ records the active global installation in packages/@polyact/cli.json.
    // Older installs have no ID or append a #-prefixed ID to the package name;
    // newer installs put the ID in a subdirectory of the package prefix.
    const installId = metadata.installId || "";
    const installDir = installId.startsWith("#")
      ? path.join(packagesDir, `@polyact/cli${installId}`)
      : path.join(packagesDir, "@polyact/cli", installId);
    for (const nodeModulesDir of [
      path.join(installDir, "lib", "node_modules"),
      path.join(installDir, "node_modules"),
    ]) {
      const packageRoot = path.join(nodeModulesDir, "@polyact", "cli");
      if (
        existsSync(packageRoot) &&
        realpathSync(packageRoot) === polyactPackageRoot
      ) {
        return true;
      }
    }
  } catch {
    // Missing or unreadable ownership metadata must not prevent PolyAct starting.
  }
  return false;
}

/**
 * Use heuristics to detect the package manager that was used to install PolyAct
 * in order to give the user a hint about how to update it.
 */
function detectPackageManager() {
  // Package-manager ownership metadata can be several parents above the package.
  // Search ancestors of both the canonical package root and lexical entrypoint
  // because the package manager may link either path.
  const entrypointDir = path.dirname(path.resolve(process.argv[1]));
  for (const startDir of new Set([polyactPackageRoot, entrypointDir])) {
    const filesystemRoot = path.parse(startDir).root;
    for (
      let currentDir = startDir;
      currentDir !== filesystemRoot;
      currentDir = path.dirname(currentDir)
    ) {
      if (isVitePlusOwnedPolyActInstall(currentDir)) {
        return "vite-plus";
      }
      if (isPnpmOwnedPolyActInstall(path.join(currentDir, "node_modules"))) {
        return "pnpm";
      }
    }

    if (isPnpmOwnedPolyActInstall(path.join(filesystemRoot, "node_modules"))) {
      return "pnpm";
    }
  }

  const userAgent = process.env.npm_config_user_agent || "";
  if (/\bbun\//.test(userAgent)) {
    return "bun";
  }

  const execPath = process.env.npm_execpath || "";
  if (execPath.includes("bun")) {
    return "bun";
  }

  if (
    __dirname.includes(".bun/install/global") ||
    __dirname.includes(".bun\\install\\global")
  ) {
    return "bun";
  }

  return userAgent ? "npm" : null;
}

const packageManager = detectPackageManager();
const packageManagerEnvVar =
  packageManager === "bun"
    ? "POLYACT_MANAGED_BY_BUN"
    : packageManager === "pnpm"
      ? "POLYACT_MANAGED_BY_PNPM"
      : packageManager === "vite-plus"
        ? "POLYACT_MANAGED_BY_VITE_PLUS"
        : "POLYACT_MANAGED_BY_NPM";
const env = {
  ...process.env,
  POLYACT_MANAGED_PACKAGE_ROOT: polyactPackageRoot,
  POLYACT_PI_NODE: process.execPath,
  POLYACT_PI_BRIDGE: path.join(__dirname, "..", "pi", "bridge.mjs"),
};
delete env.POLYACT_MANAGED_BY_NPM;
delete env.POLYACT_MANAGED_BY_BUN;
delete env.POLYACT_MANAGED_BY_PNPM;
delete env.POLYACT_MANAGED_BY_VITE_PLUS;
env[packageManagerEnvVar] = "1";

// Replace Node so the native binary receives signals and exits directly.
// Node exposes execve on Windows too, but calling it there is unsupported.
if (process.platform !== "win32" && typeof process.execve === "function") {
  // Node ignores SIGXFSZ, and ignored signals survive execve. Installing a
  // handler lets execve restore the default disposition in the native binary.
  process.on("SIGXFSZ", () => {});
  process.execve(binaryPath, [binaryPath, ...process.argv.slice(2)], env);
}

// Older Node versions and Windows need a child process. Spawn asynchronously
// so Node can forward signals while the native binary is executing.
// Node keeps its initial environment here. Only hand off pane credentials with execve.
delete env.OSC7577_TOKEN;
delete env.PROGRAM_RESUME_TOKEN;
const child = spawn(binaryPath, process.argv.slice(2), {
  stdio: "inherit",
  env,
});

child.on("error", (err) => {
  // Typically triggered when the binary is missing or not executable.
  // Re-throwing here will terminate the parent with a non-zero exit code
  // while still printing a helpful stack trace.
  // eslint-disable-next-line no-console
  console.error(err);
  process.exit(1);
});

// Keep forwarding signals until the child exits so a second signal can
// interrupt a graceful shutdown.
const forwardSignal = (signal) => {
  // Windows sends console Ctrl+C to the child too. child.kill("SIGINT")
  // would force-terminate it even if it handles the console event.
  if (process.platform === "win32" && signal === "SIGINT") {
    return;
  }
  try {
    child.kill(signal);
  } catch {
    /* ignore */
  }
};

["SIGINT", "SIGTERM", "SIGHUP"].forEach((sig) => {
  process.on(sig, () => forwardSignal(sig));
});

// When the child exits, mirror its termination reason in the parent so that
// shell scripts and other tooling observe the correct exit status.
// Wrap the lifetime of the child process in a Promise so that we can await
// its termination in a structured way. The Promise resolves with an object
// describing how the child exited: either via exit code or due to a signal.
const childResult = await new Promise((resolve) => {
  child.on("exit", (code, signal) => {
    if (signal) {
      resolve({ type: "signal", signal });
    } else {
      resolve({ type: "code", exitCode: code ?? 1 });
    }
  });
});

if (childResult.type === "signal") {
  // Preserve a failure exit code even if Node ignores the re-emitted signal.
  process.exitCode = 128 + constants.signals[childResult.signal];
  process.removeAllListeners(childResult.signal);
  process.kill(process.pid, childResult.signal);
} else {
  process.exit(childResult.exitCode);
}
