[Documentation](README.md) · [简体中文](../zh-CN/introduction.md)

# What is PolyAct?

You’ve just spent an hour tracking down a bug with a coding agent. Now you want a
regression test. **Keep the conversation going or start fresh?** You need the exact
input that triggered the bug. You can do without the hundred lines of logs from
each failed attempt.

With PolyAct, one **session** is the conversation you see in your terminal.
Inside it, several **threads** can work on different questions. Each runs its
own agent loop with its own context. You can follow up in the same session.

> Add a regression test using the input we found. Keep the old config format working.

## What carries over?

PolyAct can send the test to the thread that found the bug. That thread has
its own context, including the commands it ran and their output. Or it can open a
new thread. Either way, the thread can read your request in your own words and
see earlier findings in the **shared log**.

If the earlier answer mentions the cause but leaves out the input, the new
thread can look up the command and its output. You can inspect the same work
with `/threads`.

![Three ways to start task 3. A single agent carries earlier work, a subagent gets a task description, and a PolyAct thread reads the shared log.](../assets/structures.png)

In this diagram from the experiment, yellow marks the current task and blue
marks the shared log. The sizes are illustrative. The middle panel shows the
single agent with a subagent tool (+Subagent) used in the study.

## Who decides?

The **scheduler** assigns work and reviews the answers. When a message or
answer arrives, it builds a fresh context from the shared log, the plan, the
current state and the new events. It can ask for another check, accept an
answer or record why it set one aside. Threads do the coding.

That’s what the labels in the terminal mean. `scheduler S1` is the first time
the scheduler wakes up. `A #1` is thread A working on question 1. Independent
checks can run in parallel. A test that needs a specific failing input can
wait for the investigation.

## Does every thread see everything?

Threads starting together see the same log. While they work, each can see
status changes and look up another thread's progress. They don't receive a
live copy of every other thread's conversation.

Each question and answer forms a **node**. PolyAct can read a node at three
levels of detail. For the regression test, the answer might already name the
bad input. If it doesn't, the thread can inspect the steps to find the command,
then read the recorded output for that command. A tool may have truncated it.

As a session grows, PolyAct can shorten older steps and summarise the shared
log. The original records remain available by node ID. Start a separate session
and it gets a separate log. [Cross-session memory](configuration.md) is optional.

For a quick, self-contained question, a single conversation can cost less.
Start one with `pa --no-scheduler`. New local sessions use the scheduler by default.

[Get started](getting-started.md) · [Follow a thread](usage.md) · [Explore the experiments](research.md)
