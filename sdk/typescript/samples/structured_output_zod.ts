#!/usr/bin/env node
// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

import { PolyAct } from "@polyact/cli-sdk";
import { polyactPathOverride } from "./helpers.ts";
import z from "zod";
import zodToJsonSchema from "zod-to-json-schema";

const polyact = new PolyAct({ polyactPathOverride: polyactPathOverride() });
const thread = polyact.startThread();

const schema = z.object({
  summary: z.string(),
  status: z.enum(["ok", "action_required"]),
});

const turn = await thread.run("Summarize repository status", {
  outputSchema: zodToJsonSchema(schema, { target: "openAi" }),
});
console.log(turn.finalResponse);
