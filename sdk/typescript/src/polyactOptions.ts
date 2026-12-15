// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
export type PolyActConfigValue = string | number | boolean | PolyActConfigValue[] | PolyActConfigObject;

export type PolyActConfigObject = { [key: string]: PolyActConfigValue };

export type PolyActOptions = {
  polyactPathOverride?: string;
  baseUrl?: string;
  apiKey?: string;
  /**
   * Additional `--config key=value` overrides to pass to the PolyAct CLI.
   *
   * Provide a JSON object and the SDK will flatten it into dotted paths and
   * serialize values as TOML literals so they are compatible with the CLI's
   * `--config` parsing.
   */
  config?: PolyActConfigObject;
  /**
   * Raw `--config key=value` overrides to pass unchanged to the PolyAct CLI after
   * structured configuration and before SDK-managed or thread-specific overrides.
   */
  configOverrides?: string[];
  /**
   * Environment variables passed to the PolyAct CLI process. When provided, the SDK
   * will not inherit variables from `process.env`.
   */
  env?: Record<string, string>;
};
