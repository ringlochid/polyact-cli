> Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.

# Getting Started

This guide gets a published PolyAct Python SDK installation running
with a multi-turn thread.

## 1. Install

Install the SDK:

```bash
pip install openai-codex
```

Requirements:

- Python `>=3.10`
- An existing PolyAct account session, or one of the login flows below

The SDK installs its matching `openai-codex-cli-bin` runtime dependency
automatically. Stable SDK releases track the corresponding stable PolyAct CLI release.

## 2. Authenticate When Needed

Existing PolyAct authentication is reused automatically. For ChatGPT browser
login:

```python
from openai_polyact import PolyAct

with PolyAct() as polyact:
    login = polyact.login_chatgpt()
    print(login.auth_url)
    print(login.wait().success)
```

For device-code login:

```python
with PolyAct() as polyact:
    login = polyact.login_chatgpt_device_code()
    print(login.verification_url, login.user_code)
    print(login.wait().success)
```

For API-key login:

```python
with PolyAct() as polyact:
    polyact.login_api_key("sk-...")
    print(polyact.account().account)
```

## 3. Run A Turn

```python
from openai_polyact import PolyAct, Sandbox

with PolyAct() as polyact:
    thread = polyact.thread_start(sandbox=Sandbox.workspace_write)
    result = thread.run("Say hello in one sentence.")

    print("Thread:", thread.id)
    print("Text:", result.final_response)
    print("Items:", len(result.items))
```

`Thread.run(...)` starts a turn, waits for completion, and returns
`TurnResult`. Plain strings are shorthand for `TextInput(...)`.

Use `Thread.turn(...)` when you need a `TurnHandle` for streaming, steering,
or interrupting an active turn.

For **untrusted content** from another agent, tool, or application, pass an
[`ExternalMessage`](api-reference.md#externalmessage). It retains tool-level
authority and does not establish user authorization or approval. Plain strings
and `TextInput` represent user input.

## 4. Choose Sandbox Access

Use one enum for the initial thread and later turn overrides:

```python
from openai_polyact import PolyAct, Sandbox

with PolyAct() as polyact:
    thread = polyact.thread_start(sandbox=Sandbox.workspace_write)
    thread.run("Make the requested changes.")
    review = thread.run("Review the diff only.", sandbox=Sandbox.read_only)
```

Available presets:

- `Sandbox.read_only`: read files without allowing writes.
- `Sandbox.workspace_write`: read files and write inside the workspace and
  configured writable roots; this is the normal default for workspace work.
- `Sandbox.full_access`: run without filesystem access restrictions.

When `sandbox=` is omitted, PolyAct uses its configured default. A turn override
also applies to subsequent turns on that thread.

## 5. Continue A Thread

```python
from openai_polyact import PolyAct

with PolyAct() as polyact:
    thread = polyact.thread_start()
    thread.run("Summarize Rust ownership in two bullets.")
    result = thread.run("Now explain it to a Python developer.")
    print(result.final_response)
```

To resume a stored thread later:

```python
with PolyAct() as polyact:
    thread = polyact.thread_resume("thr_123")
    print(thread.run("Continue where we left off.").final_response)
```

## 6. Use The Async Client

```python
import asyncio

from openai_polyact import AsyncPolyAct, Sandbox


async def main() -> None:
    async with AsyncPolyAct() as polyact:
        thread = await polyact.thread_start(sandbox=Sandbox.workspace_write)
        result = await thread.run("Continue where we left off.")
        print(result.final_response)


asyncio.run(main())
```

## 7. Get Help

Python's built-in documentation tools cover the curated SDK surface:

```python
import openai_polyact
from openai_polyact import PolyAct, PolyActConfig

help(openai_polyact)
help(PolyAct)
help(PolyActConfig)
```

```bash
python -m pydoc openai_polyact
```

## Developing From This Repository

Contributors working from a checkout can install development dependencies from
the repository:

```bash
cd sdk/python
uv sync --group dev
source .venv/bin/activate
```

## Next Stops

- [API reference](https://github.com/openai/codex/blob/main/sdk/python/docs/api-reference.md)
- [FAQ](https://github.com/openai/codex/blob/main/sdk/python/docs/faq.md)
- [Runnable examples](https://github.com/openai/codex/blob/main/sdk/python/examples/README.md)
