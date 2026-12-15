// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
#[cfg(target_os = "windows")]
fn main() -> anyhow::Result<()> {
    polyact_windows_sandbox::setup_helper_main()
}

#[cfg(not(target_os = "windows"))]
fn main() {
    panic!("polyact-windows-sandbox-setup is Windows-only");
}
