// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
/// Note that the cwd, env, and command args are preserved in the ultimate call
/// to `execv`, so the caller is responsible for ensuring those values are
/// correct.
fn main() -> ! {
    polyact_linux_sandbox::run_main()
}
