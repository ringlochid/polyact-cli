// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! The configured executable must not create a new PolyAct registry when pointed at the wrong directory.

#[test]
fn requires_an_existing_registry_without_creating_databases() -> anyhow::Result<()> {
    let directory = tempfile::tempdir()?;
    let output = polyact_utils_process::background_command(polyact_utils_cargo_bin::cargo_bin(
        "polyact-message-board-mcp",
    )?)
    .env("POLYACT_MESSAGE_BOARD_TOKEN", "startup-test-only-token")
    .arg("--sqlite-home")
    .arg(directory.path())
    .args(["--listen", "127.0.0.1:0"])
    .output()?;
    assert!(!output.status.success());
    assert!(directory.path().read_dir()?.next().is_none());
    Ok(())
}
