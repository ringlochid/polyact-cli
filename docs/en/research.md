[Documentation](README.md) · [简体中文](../zh-CN/research.md)

# How much context should a new thread inherit?

Give a new thread the entire transcript and it inherits the clutter. Give it
only a task description and whoever writes it may omit a requirement.
[PolyAct](introduction.md) shares the user's messages and reviewed questions
and answers. Each thread keeps its own tool history. Other threads can retrieve
the steps behind an answer when they need them.

The experiments below used the **pi research prototype**. The current Rust CLI
implements the same idea on a different base. Its performance can differ.

[Interactive replay](https://ringlochid.github.io/polyact-research/polyact_stepper.html) · [HF Space](https://huggingface.co/spaces/ringlochid/polyact) · [Blog](https://ringlochid.github.io/polyact-research/blog/)

## What was compared?

The single agent works in one context and compacts its history as needed.
The second setup gives that agent a subagent tool. It decides whether to delegate
and what to tell the subagent. In PolyAct the scheduler assigns work to threads
that can consult the shared log.

The standard benchmark sessions group independent tasks from one repository.
Each task has its own container and score. To test whether earlier work carries
over, the authors also wrote seven sessions with ten tasks each. In each of
these sessions the tasks share a container and later tasks depend on earlier results.

## Replay a change of requirements

In one recorded SFTPGo session, the user gave ten tasks in one message.
Follow thread C in blue. The dashed line marks a correction to task 6.

![SFTPGo timeline. Thread C revisits task 6 before starting task 7. Other threads continue working.](../assets/sftpgo.png)

<details>
<summary>Start · Which tasks can run together?</summary>

The scheduler starts tasks 1, 4, 6 and 9 on separate threads. Tasks 7 and 8
need the database from task 6, so they wait.

</details>

<details>
<summary>3:20 · What happens to the answer already in flight?</summary>

The user corrects the database permissions. Three seconds later, C reports
results for the old permissions. The scheduler sees both the correction
and the answer. It asks C to repeat the check before proceeding to task 7.

</details>

<details>
<summary>3:44 · Why reuse C and later open G?</summary>

C still has the setup steps and can start the correction. Later, task 10
needs only the first nine answers. A fresh thread, G, can work from those
results without inheriting all nine investigations.

</details>

PolyAct solved 9 of 10 tasks here. This session had the largest gap against
the single agent among seven hand-written sessions. Across all seven,
PolyAct solved **49/70**, the agent with a subagent tool **38/70** and the
single agent **22/70**. Of 42 dependencies on state in the container, the
scheduler got the order right in 41. Of 42 dependencies on information held
in an earlier context, 29 stayed on the same thread. The other 13 crossed
threads and relied on the log.

## What changed across benchmarks?

Each comparison held the underlying agent loop, working tools and model settings
constant. The study used GPT-6.1 Sol and GPT-6 Luna at medium reasoning effort,
with one scored run per task per setup. The main experiments used a 60,000-token window
per context to test how each system handled limited space.

The table gives tasks solved. **+Sub** is the single agent with a subagent
tool. Cost and elapsed time are ratios for PolyAct relative to the single agent.
Costs use recorded model list prices and exclude grading. Timing runs from
the start of the first model call to the end of the last. For benchmarks,
the analysis splits session cost and time evenly among tasks before exclusions
and sums the retained shares. A dash means the
paper reports no comparison. Batch sizes are tasks per session.

| Task set | Delivery | Tasks | Single | +Sub | PolyAct | Cost | Time |
| --- | --- | ---: | ---: | ---: | ---: | ---: | ---: |
| SWE-Atlas QnA · Sol | Single | 66 | 35 | — | 41 | 1.63× | 1.31× |
| QnA · Luna | Single | 75 | 15 | — | 21 | 2.52× | 2.56× |
| SWE-bench Pro · Luna | Single | 240 | 188 | — | 215 | 2.89× | 2.10× |
| Terminal-Bench-Science · Sol | Single | 59 | 21 | 23 | 18 | 1.05× | 1.15× |
| QnA · Sol | Together | 66 | 13 | 29 | 34 | 2.65× | 0.54× |
| QnA · Sol, 272k | Together | 66 | 33 | — | 35 | 3.13× | 0.55× |
| SWE-bench Pro · Luna | 5 together | 240 | 119 | 121 | 207 | 3.73× | 1.77× |
| SWE-bench Pro · Luna | 10 together | 240 | 78 | 89 | 206 | 6.57× | 2.38× |
| QnA · Sol | One by one | 66 | 39 | 35 | 39 | 0.53× | 0.15× |
| SWE-bench Pro · Luna | 20 one by one | 240 | 192 | 181 | 206 | 1.87× | 0.36× |
| SWE-bench Pro · Luna | 40 one by one | 240 | 196 | 200 | 206 | 2.07× | 0.21× |
| Dependent tasks · Sol | 10 together | 70 | 22 | 38 | 49 | 1.30× | 0.67× |

**How tasks arrive matters.** With ten SWE-bench Pro tasks in one message,
PolyAct solved 128 more tasks across the 24 sessions but took 2.38 times as
long. When tasks arrived 30 seconds apart without waiting for replies,
elapsed time was 15–36% of the single agent's across the three settings.
Concurrency varied between systems. On long single science tasks the result was inconclusive.

![Difference in solve rates with 95% paired bootstrap intervals. The largest gain was 53.3 percentage points on SWE-bench Pro with ten tasks per message.](../assets/results.png)

The chart shows the difference in solve rates in percentage points. Each bar
spans a 95% paired bootstrap interval from 10,000 resamples, keeping tasks in
a session together. An interval crossing zero leaves the direction uncertain.
The intervals have no correction for the number of comparisons.

**Did the first instructions stick?** In a separate QnA test, the user asked
once for a `Summary:` line first, a `Files:` line last and no Markdown headings.
With tasks arriving one by one, PolyAct followed all three rules in all 67
answers. The single agent followed each rule in 35, 29 and 54 answers,
respectively. With tasks delivered together, both followed all three every time.
The 67 answers include one task later excluded from the solve-rate comparison.

**Window size matters.** With QnA tasks together, raising the window from 60k
to 272k reduced the gap from 31.8 points to 3.0. The study compared whole
systems. It cannot tell us how much each mechanism contributed, or establish
that more follow-up questions improve long tasks.

## Paper and sources

Yunan Zhang (2026). [*PolyAct: Organising Many Agent Loops Around a Shared Log*](https://doi.org/10.5281/zenodo.25140842). Zenodo preprint.

To reproduce the results, record the revision of the [research implementation](https://github.com/ringlochid/polyact-research)
and the [dataset](https://huggingface.co/datasets/ringlochid/polyact-run-metrics) version you use.
The [walkthrough](#replay-a-change-of-requirements) and [results](#what-changed-across-benchmarks)
use Figures 5 and 3 from the paper. The dataset provides structured metrics and call timing. For Terminal-Bench-Science
it provides condition-level aggregates only. Full session transcripts are excluded.
The terminal example on the project home page shows the Rust CLI.
