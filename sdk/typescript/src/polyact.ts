// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
import { PolyActOptions } from "./polyactOptions";
import { PolyActExec } from "./exec";
import { Thread } from "./thread";
import { ThreadOptions } from "./threadOptions";

/**
 * PolyAct is the main class for interacting with the PolyAct agent.
 *
 * Use the `startThread()` method to start a new thread or `resumeThread()` to resume a previously started thread.
 */
export class PolyAct {
  private exec: PolyActExec;
  private options: PolyActOptions;

  constructor(options: PolyActOptions = {}) {
    const { polyactPathOverride, env, config, configOverrides } = options;
    this.exec = new PolyActExec(polyactPathOverride, env, config, configOverrides);
    this.options = options;
  }

  /**
   * Starts a new conversation with an agent.
   * @returns A new thread instance.
   */
  startThread(options: ThreadOptions = {}): Thread {
    return new Thread(this.exec, this.options, options);
  }

  /**
   * Resumes a conversation with an agent based on the thread id.
   * Threads are persisted in ~/.polyact/sessions.
   *
   * @param id The id of the thread to resume.
   * @returns A new thread instance.
   */
  resumeThread(id: string, options: ThreadOptions = {}): Thread {
    return new Thread(this.exec, this.options, options, id);
  }
}
