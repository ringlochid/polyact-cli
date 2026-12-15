// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
// Keep the ACL probe independent of test-harness startup, which writes POLYACT_HOME.
#[cfg(target_os = "windows")]
mod win;

#[cfg(target_os = "windows")]
fn main() {
    win::main();
}

#[cfg(not(target_os = "windows"))]
fn main() {
    panic!("polyact-windows-managed-deny-probe is Windows-only");
}
