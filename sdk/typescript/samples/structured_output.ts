#!/usr/bin/env node
// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

import { PolyAct } from "@polyact/cli-sdk";

import { polyactPathOverride } from "./helpers.ts";

const polyact = new PolyAct({ polyactPathOverride: polyactPathOverride() });

const thread = polyact.startThread();

const schema = {
  type: "object",
  properties: {
    summary: { type: "string" },
    status: { type: "string", enum: ["ok", "action_required"] },
  },
  required: ["summary", "status"],
  additionalProperties: false,
} as const;

const turn = await thread.run("Summarize repository status", { outputSchema: schema });
console.log(turn.finalResponse);
