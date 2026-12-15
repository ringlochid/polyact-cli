// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
import * as child_process from "node:child_process";
import { EventEmitter } from "node:events";
import { mkdirSync, mkdtempSync, rmSync, writeFileSync } from "node:fs";
import { tmpdir } from "node:os";
import path from "node:path";
import { PassThrough } from "node:stream";

import { describe, expect, it } from "@jest/globals";

import type { PolyActConfigObject } from "../src/polyactOptions";
import type { ThreadEvent } from "../src";

jest.mock("node:child_process", () => {
  const actual = jest.requireActual<typeof import("node:child_process")>("node:child_process");
  return { ...actual, spawn: jest.fn() };
});

const _actualChildProcess =
  jest.requireActual<typeof import("node:child_process")>("node:child_process");
const spawnMock = child_process.spawn as jest.MockedFunction<typeof _actualChildProcess.spawn>;

class FakeChildProcess extends EventEmitter {
  stdin = new PassThrough();
  stdout = new PassThrough();
  stderr = new PassThrough();
  killed = false;

  kill(): boolean {
    this.killed = true;
    return true;
  }
}

function createEarlyExitChild(exitCode = 2): FakeChildProcess {
  const child = new FakeChildProcess();
  setImmediate(() => {
    child.stderr.write("boom");
    child.emit("exit", exitCode, null);
    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
    });
  });
  return child;
}

const delay = (ms: number) => new Promise((resolve) => setTimeout(resolve, ms));

describe("PolyActExec", () => {
  it("streams node snapshots separately from collaboration items", async () => {
    const { PolyActExec } = await import("../src/exec");
    const { Thread } = await import("../src/thread");
    const events: ThreadEvent[] = [
      {
        type: "polyact.node.updated",
        thread_id: "owner",
        turn_id: "turn",
        node: {
          id: "S1",
          thread: null,
          title: "Scheduler",
          status: "running",
          question: "",
          detail: "read",
          activity: [{ type: "action", text: "read" }],
          reason: null,
          workspace: null,
          answer: null,
        },
      },
      {
        type: "item.completed",
        item: {
          id: "1",
          type: "collab_tool_call",
          tool: "wait",
          sender_thread_id: "owner",
          receiver_thread_ids: ["child"],
          prompt: null,
          agents_states: { child: { status: "completed", message: null } },
          status: "completed",
        },
      },
    ];
    const exec = new PolyActExec("polyact");
    exec.run = async function* () {
      for (const event of events) yield JSON.stringify(event);
    };
    const thread = new Thread(exec, {}, {});
    const streamed = await thread.runStreamed("hi");
    const received: ThreadEvent[] = [];
    for await (const event of streamed.events) received.push(event);
    expect(received).toEqual(events);
    expect((await thread.run("hi")).items).toEqual([expect.objectContaining({ id: "1" })]);
  });

  it("uses only the bundled vendor when present, including GNU and Windows builds", async () => {
    const { resolveCliPackage } = await import("../src/exec");
    const root = mkdtempSync(path.join(tmpdir(), "polyact-sdk-local-"));
    try {
      const manifest = path.join(root, "package.json");
      writeFileSync(manifest, "{}");
      const musl = "x86_64-unknown-linux-musl";
      const gnu = "x86_64-unknown-linux-gnu";
      const win = "x86_64-pc-windows-msvc";
      expect(resolveCliPackage(manifest, musl)).toBeNull();
      const targets = [
        [gnu, "polyact"],
        [win, "polyact.exe"],
        [musl, "polyact"],
      ] as const;
      for (const [target, binary] of targets) {
        const pkg = path.join(root, "vendor", target);
        mkdirSync(path.join(pkg, "bin"), { recursive: true });
        writeFileSync(path.join(pkg, "polyact-package.json"), "{}");
        const executablePath = path.join(pkg, "bin", binary);
        writeFileSync(executablePath, "");
        expect(resolveCliPackage(manifest, target === gnu ? musl : target)).toEqual({
          executablePath,
          pathDirs: [],
        });
      }
      expect(resolveCliPackage(manifest, "aarch64-pc-windows-msvc")).toBeNull();
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("uses declared platform dependencies only when there is no bundled vendor", async () => {
    const { resolveCliPackage } = await import("../src/exec");
    const root = mkdtempSync(path.join(tmpdir(), "polyact-sdk-split-"));
    try {
      const target = "x86_64-unknown-linux-musl";
      const manifest = path.join(root, "package.json");
      const dependency = "@polyact/cli-linux-x64";
      const platform = path.join(root, "node_modules", dependency);
      const pkg = path.join(platform, "vendor", target);
      mkdirSync(path.join(pkg, "bin"), { recursive: true });
      writeFileSync(path.join(platform, "package.json"), "{}");
      writeFileSync(path.join(pkg, "polyact-package.json"), "{}");
      const executablePath = path.join(pkg, "bin", "polyact");
      writeFileSync(executablePath, "");
      writeFileSync(manifest, JSON.stringify({ optionalDependencies: { [dependency]: "1" } }));
      expect(resolveCliPackage(manifest, target)).toEqual({ executablePath, pathDirs: [] });
      mkdirSync(path.join(root, "vendor"));
      expect(resolveCliPackage(manifest, target)).toBeNull();
    } finally {
      rmSync(root, { recursive: true, force: true });
    }
  });

  it("rejects when exit happens before stdout closes", async () => {
    const { PolyActExec } = await import("../src/exec");
    const child = createEarlyExitChild();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    const exec = new PolyActExec("polyact");
    const runPromise = (async () => {
      for await (const _ of exec.run({ input: "hi" })) {
        // no-op
      }
    })().then(
      () => ({ status: "resolved" as const }),
      (error) => ({ status: "rejected" as const, error }),
    );

    const result = await Promise.race([
      runPromise,
      delay(500).then(() => ({ status: "timeout" as const })),
    ]);

    expect(result.status).toBe("rejected");
    if (result.status === "rejected") {
      expect(result.error).toBeInstanceOf(Error);
      expect(result.error.message).toMatch(/PolyAct Exec exited/);
    }
  });

  it("places resume args before image args", async () => {
    const { PolyActExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    const exec = new PolyActExec("polyact");
    for await (const _ of exec.run({ input: "hi", images: ["img.png"], threadId: "thread-id" })) {
      // no-op
    }

    const commandArgs = spawnMock.mock.calls[0]?.[1] as string[] | undefined;
    expect(commandArgs).toBeDefined();
    const resumeIndex = commandArgs!.indexOf("resume");
    const imageIndex = commandArgs!.indexOf("--image");
    expect(resumeIndex).toBeGreaterThan(-1);
    expect(imageIndex).toBeGreaterThan(-1);
    expect(resumeIndex).toBeLessThan(imageIndex);
  });

  const configOverrideCases: {
    name: string;
    config?: PolyActConfigObject;
    configOverrides?: string[];
    expectedOverrides: string[];
  }[] = [
    {
      name: "ordinary and dotted structured keys without changing their meaning",
      config: {
        model_providers: { "mock.name": "Mock provider" },
        "features.shell_snapshot": false,
        features: { plugins: false },
        sandbox_workspace_write: { network_access: true },
      },
      expectedOverrides: [
        'model_providers.mock.name="Mock provider"',
        "features.shell_snapshot=false",
        "features.plugins=false",
        "sandbox_workspace_write.network_access=true",
      ],
    },
    {
      name: "raw inline filesystem permissions without altering literal map keys",
      configOverrides: [
        'permissions.worker.filesystem={glob_scan_max_depth=4,":root"="read",":workspace_roots"="read","/repo/.env"="deny","/repo/**/*.pem"="deny","/repo/with spaces/.env"="deny","C:\\\\repo\\\\secret.env"="deny"}',
      ],
      expectedOverrides: [
        'permissions.worker.filesystem={glob_scan_max_depth=4,":root"="read",":workspace_roots"="read","/repo/.env"="deny","/repo/**/*.pem"="deny","/repo/with spaces/.env"="deny","C:\\\\repo\\\\secret.env"="deny"}',
      ],
    },
    {
      name: "raw profile names containing periods and spaces",
      configOverrides: [
        'permissions={"scan.profile with spaces"={filesystem={":root"="read","/repo/.env"="deny"}}}',
      ],
      expectedOverrides: [
        'permissions={"scan.profile with spaces"={filesystem={":root"="read","/repo/.env"="deny"}}}',
      ],
    },
    {
      name: "structured overrides before ordered raw overrides and duplicates",
      config: { approval_policy: "never", features: { plugins: false } },
      configOverrides: ['approval_policy="on-failure"', 'approval_policy="on-request"'],
      expectedOverrides: [
        'approval_policy="never"',
        "features.plugins=false",
        'approval_policy="on-failure"',
        'approval_policy="on-request"',
      ],
    },
    {
      name: "an empty raw override list without changing structured configuration",
      config: { retry_budget: 3 },
      configOverrides: [],
      expectedOverrides: ["retry_budget=3"],
    },
  ];

  it.each(configOverrideCases)(
    "passes $name to the PolyAct CLI",
    async ({ config, configOverrides, expectedOverrides }) => {
      const { PolyActExec } = await import("../src/exec");
      spawnMock.mockClear();
      const child = new FakeChildProcess();
      spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

      setImmediate(() => {
        child.stdout.end();
        child.stderr.end();
        child.emit("exit", 0, null);
      });

      const exec = new PolyActExec("polyact", undefined, config, configOverrides);
      for await (const _ of exec.run({ input: "hi" })) {
        // no-op
      }

      const commandArgs = spawnMock.mock.calls[0]?.[1] as string[] | undefined;
      expect(commandArgs).toEqual([
        "exec",
        "--experimental-json",
        ...expectedOverrides.flatMap((override) => ["--config", override]),
      ]);
    },
  );

  it("passes the thread source when starting a new thread", async () => {
    const { PolyActExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    const exec = new PolyActExec("polyact");
    for await (const _ of exec.run({ input: "hi", threadSource: "automated_review" })) {
      // no-op
    }

    expect(spawnMock.mock.calls[0]?.[1]).toEqual([
      "exec",
      "--experimental-json",
      "--thread-source",
      "automated_review",
    ]);
  });

  it("lets SDK-managed and thread settings override raw configuration when resuming", async () => {
    const { PolyActExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    const exec = new PolyActExec("polyact", undefined, { approval_policy: "never" }, [
      'approval_policy="on-failure"',
      'openai_base_url="https://raw.example.test"',
      "sandbox_workspace_write={network_access=true}",
    ]);
    for await (const _ of exec.run({
      input: "resume with overrides",
      threadId: "thread-id",
      threadSource: "should_not_override",
      baseUrl: "https://managed.example.test",
      approvalPolicy: "on-request",
      networkAccessEnabled: false,
    })) {
      // no-op
    }

    const commandArgs = spawnMock.mock.calls[0]?.[1] as string[] | undefined;
    expect(commandArgs).toEqual([
      "exec",
      "--experimental-json",
      "--config",
      'approval_policy="never"',
      "--config",
      'approval_policy="on-failure"',
      "--config",
      'openai_base_url="https://raw.example.test"',
      "--config",
      "sandbox_workspace_write={network_access=true}",
      "--config",
      'openai_base_url="https://managed.example.test"',
      "--config",
      "sandbox_workspace_write.network_access=false",
      "--config",
      'approval_policy="on-request"',
      "resume",
      "thread-id",
    ]);
  });

  it("allows overriding the env passed to the PolyAct CLI", async () => {
    const { PolyActExec } = await import("../src/exec");
    spawnMock.mockClear();
    const child = new FakeChildProcess();
    spawnMock.mockReturnValue(child as unknown as child_process.ChildProcess);

    setImmediate(() => {
      child.stdout.end();
      child.stderr.end();
      child.emit("exit", 0, null);
    });

    process.env.POLYACT_ENV_SHOULD_NOT_LEAK = "leak";

    try {
      const exec = new PolyActExec("polyact", {
        POLYACT_HOME: "/tmp/polyact-home",
        CUSTOM_ENV: "custom",
      });

      for await (const _ of exec.run({
        input: "custom env",
        apiKey: "test",
        baseUrl: "https://example.test",
      })) {
        // no-op
      }

      const commandArgs = spawnMock.mock.calls[0]?.[1] as string[] | undefined;
      expect(commandArgs).toBeDefined();
      const spawnOptions = spawnMock.mock.calls[0]?.[2] as child_process.SpawnOptions | undefined;
      const spawnEnv = spawnOptions?.env as Record<string, string> | undefined;
      expect(spawnEnv).toBeDefined();
      if (!spawnEnv || !commandArgs) {
        throw new Error("Spawn args missing");
      }

      expect(spawnEnv.POLYACT_HOME).toBe("/tmp/polyact-home");
      expect(spawnEnv.CUSTOM_ENV).toBe("custom");
      expect(spawnEnv.POLYACT_ENV_SHOULD_NOT_LEAK).toBeUndefined();
      expect(spawnEnv.POLYACT_API_KEY).toBe("test");
      expect(spawnEnv.POLYACT_INTERNAL_ORIGINATOR_OVERRIDE).toBeDefined();
      expect(commandArgs).toContain("--config");
      expect(commandArgs).toContain(`openai_base_url=${JSON.stringify("https://example.test")}`);
    } finally {
      delete process.env.POLYACT_ENV_SHOULD_NOT_LEAK;
    }
  });

  it("resolves the package-layout binary and PATH directory", async () => {
    const { resolveNativePackage } = await import("../src/exec");
    const vendorRoot = mkdtempSync(path.join(tmpdir(), "polyact-sdk-vendor-"));
    const packageRoot = path.join(vendorRoot, "x86_64-unknown-linux-musl");
    const binDir = path.join(packageRoot, "bin");
    const pathDir = path.join(packageRoot, "polyact-path");
    mkdirSync(binDir, { recursive: true });
    mkdirSync(pathDir, { recursive: true });
    writeFileSync(path.join(packageRoot, "polyact-package.json"), "{}");
    writeFileSync(path.join(binDir, "polyact"), "");

    expect(resolveNativePackage(vendorRoot, "x86_64-unknown-linux-musl", "polyact")).toEqual({
      executablePath: path.join(binDir, "polyact"),
      pathDirs: [pathDir],
    });
  });

  it("falls back to the legacy binary layout", async () => {
    const { resolveNativePackage } = await import("../src/exec");
    const vendorRoot = mkdtempSync(path.join(tmpdir(), "polyact-sdk-vendor-"));
    const packageRoot = path.join(vendorRoot, "x86_64-unknown-linux-musl");
    const binDir = path.join(packageRoot, "polyact");
    const pathDir = path.join(packageRoot, "path");
    mkdirSync(binDir, { recursive: true });
    mkdirSync(pathDir, { recursive: true });
    writeFileSync(path.join(binDir, "polyact"), "");

    expect(resolveNativePackage(vendorRoot, "x86_64-unknown-linux-musl", "polyact")).toEqual({
      executablePath: path.join(binDir, "polyact"),
      pathDirs: [pathDir],
    });
  });

  it("prepends package PATH entries without duplicating them", async () => {
    const { prependPathDirs } = await import("../src/exec");
    const pathDir = path.join(tmpdir(), "polyact-path");
    const env = { PATH: `/usr/bin${path.delimiter}${pathDir}` };

    prependPathDirs(env, [pathDir]);

    expect(env).toEqual({ PATH: `${pathDir}${path.delimiter}/usr/bin` });
  });

  it("preserves the Windows Path key when prepending package PATH entries", async () => {
    const { prependPathDirs } = await import("../src/exec");
    const pathDir = path.join(tmpdir(), "polyact-path");
    const env = { PATH: "/usr/bin", Path: `C\\Windows${path.delimiter}${pathDir}` };

    prependPathDirs(env, [pathDir], "win32");

    expect(env).toEqual({ Path: `${pathDir}${path.delimiter}C\\Windows` });
  });
});
