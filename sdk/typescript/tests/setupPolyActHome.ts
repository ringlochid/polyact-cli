// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
import fs from "node:fs/promises";
import os from "node:os";
import path from "node:path";

import { afterEach, beforeEach } from "@jest/globals";

const originalPolyActHome = process.env.POLYACT_HOME;
let currentPolyActHome: string | undefined;

beforeEach(async () => {
  currentPolyActHome = await fs.mkdtemp(path.join(os.tmpdir(), "polyact-sdk-test-"));
  process.env.POLYACT_HOME = currentPolyActHome;
});

afterEach(async () => {
  const polyactHomeToDelete = currentPolyActHome;
  currentPolyActHome = undefined;

  if (originalPolyActHome === undefined) {
    delete process.env.POLYACT_HOME;
  } else {
    process.env.POLYACT_HOME = originalPolyActHome;
  }

  if (polyactHomeToDelete) {
    await fs.rm(polyactHomeToDelete, { recursive: true, force: true });
  }
});
