// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use anyhow::Result;
use predicates::str::contains;
use std::path::Path;
use tempfile::TempDir;

fn polyact_command(polyact_home: &Path) -> Result<assert_cmd::Command> {
    let mut cmd = assert_cmd::Command::new(polyact_utils_cargo_bin::cargo_bin("polyact")?);
    cmd.env("POLYACT_HOME", polyact_home);
    Ok(cmd)
}

#[tokio::test]
async fn update_does_not_start_interactive_prompt() -> Result<()> {
    let polyact_home = TempDir::new()?;

    polyact_command(polyact_home.path())?
        .arg("update")
        .assert()
        .failure()
        .stderr(contains("Online updates are unavailable"));

    Ok(())
}
