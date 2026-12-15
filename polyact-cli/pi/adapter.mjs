import { createHash } from "node:crypto";
import { normalizeContext } from "@earendil-works/pi-ai";

// Keep human-readable names where possible. Only advertised names are accepted
// on the return path, including tools with a namespace or a freeform input.
function alias(namespace, name) {
  if (!namespace && /^[a-zA-Z_][a-zA-Z0-9_-]{0,63}$/.test(name)) return name;
  const suffix = createHash("sha256")
    .update(JSON.stringify([namespace, name]))
    .digest("hex")
    .slice(0, 16);
  return (
    "pa_" + name.replace(/[^a-zA-Z0-9_]/g, "_").slice(0, 40) + "_" + suffix
  );
}

function toolMap(specs) {
  const map = new Map();
  function add(tool, namespace) {
    if (tool.type === "namespace") {
      for (const child of tool.tools) add(child, tool.name);
      return;
    }
    if (!["custom", "function"].includes(tool.type)) return;
    const name = alias(namespace, tool.name);
    const old = map.get(name);
    if (
      old &&
      (old.namespace !== namespace ||
        old.tool.name !== tool.name ||
        old.tool.type !== tool.type)
    ) {
      throw new Error("ambiguous tool alias");
    }
    const parameters =
      tool.type === "function"
        ? tool.parameters
        : {
            type: "object",
            properties: { code: { type: "string" } },
            required: ["code"],
            additionalProperties: false,
          };
    const description = namespace
      ? namespace + "." + tool.name + " — " + tool.description
      : tool.description;
    map.set(name, { namespace, tool, spec: { name, description, parameters } });
  }
  for (const spec of specs) add(spec);
  return map;
}

function content(items, acceptsImages) {
  if (typeof items === "string") return [{ type: "text", text: items }];
  return items.map((item) => {
    if (typeof item.text === "string") return { type: "text", text: item.text };
    // A worker can resume an image-bearing conversation on a text-only
    // model. Project each attachment without changing the stored history.
    if (!acceptsImages && item.type === "input_image")
      return {
        type: "text",
        text: "[Image unavailable to this text-only model.]",
      };
    const image = /^data:(image\/[\w.+-]+);base64,(.+)$/.exec(item.image_url);
    if (image) return { type: "image", mimeType: image[1], data: image[2] };
    throw new Error("unsupported content");
  });
}

// Signed blocks must survive tool round trips and resume, but must not be
// replayed to a different model. Rust removes this tag on native requests.
const marker = "polyact-pi:1:";
export function signature(model, data) {
  if (data)
    return (
      marker + JSON.stringify([model.provider, model.id, model.baseUrl, data])
    );
}

function replay(model, item) {
  const value = item.encrypted_content;
  if (!value?.startsWith(marker)) return;
  const [provider, id, url, data] = JSON.parse(value.slice(marker.length));
  if (provider === model.provider && id === model.id && url === model.baseUrl)
    return data;
}

export function adapt(model, request) {
  const project = (items) => content(items, model.input.includes("image"));
  const messages = [];
  const system = [request.instructions];
  const declarations = [...request.tools];
  const calls = new Map();
  const timestamp = Date.now();
  function assistant(block) {
    if (messages.at(-1)?.role !== "assistant") {
      messages.push({
        role: "assistant",
        model: model.id,
        api: model.api,
        provider: model.provider,
        timestamp,
        content: [],
        stopReason: "stop",
        usage: {
          input: 0,
          output: 0,
          cacheRead: 0,
          cacheWrite: 0,
          totalTokens: 0,
          cost: { input: 0, output: 0, cacheRead: 0, cacheWrite: 0, total: 0 },
        },
      });
    }
    messages.at(-1).content.push(block);
    if (block.type === "toolCall") messages.at(-1).stopReason = "toolUse";
  }
  for (const item of request.input) {
    switch (item.type) {
      case "additional_tools":
        declarations.push(...item.tools);
        break;
      case "message":
        if (item.role === "assistant") {
          for (const block of project(item.content)) assistant(block);
        } else if (item.role === "developer" || item.role === "system") {
          const text = project(item.content)
            .map((b) => b.text)
            .join("\n");
          if (!messages.length) system.push(text);
          else messages.push({ role: "system", content: text, timestamp });
        } else {
          messages.push({
            role: "user",
            content: project(item.content),
            timestamp,
          });
        }
        break;
      case "reasoning": {
        const thinking = replay(model, item);
        if (thinking) assistant({ ...thinking, type: "thinking" });
        break;
      }
      case "function_call":
      case "custom_tool_call": {
        const name = alias(item.namespace ?? undefined, item.name);
        calls.set(item.call_id, name);
        assistant({
          type: "toolCall",
          name,
          id: item.call_id,
          thoughtSignature: replay(model, item),
          arguments:
            item.type === "function_call"
              ? JSON.parse(item.arguments)
              : { code: item.input },
        });
        break;
      }
      case "function_call_output":
      case "custom_tool_call_output": {
        const toolName = calls.get(item.call_id);
        if (toolName) {
          messages.push({
            role: "toolResult",
            toolName,
            toolCallId: item.call_id,
            content: project(item.output),
            isError: false,
            timestamp,
          });
        } else {
          messages.push({
            role: "user",
            content: project(item.output),
            timestamp,
          });
        }
        break;
      }
    }
  }
  const map = toolMap(declarations);
  const tools = Array.from(map.values(), (t) => t.spec);
  const context = normalizeContext({
    systemPrompt: system.filter(Boolean).join("\n\n"),
    messages,
    tools,
  });
  function call(block) {
    const entry = map.get(block.name);
    if (!entry || !block.id) throw new Error("unknown tool");
    const common = {
      name: entry.tool.name,
      namespace: entry.namespace,
      call_id: block.id,
      encrypted_content: signature(model, block.thoughtSignature),
    };
    if (entry.tool.type === "custom") {
      if (typeof block.arguments.code !== "string")
        throw new Error("invalid code");
      return {
        ...common,
        type: "custom_tool_call",
        input: block.arguments.code,
      };
    }
    return {
      ...common,
      type: "function_call",
      arguments: JSON.stringify(block.arguments),
    };
  }
  return { context, call };
}
