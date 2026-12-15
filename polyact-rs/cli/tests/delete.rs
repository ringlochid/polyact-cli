// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use predicates::prelude::*;

#[test]
fn missing_session_fails_before_delete_confirmation() -> anyhow::Result<()> {
    let polyact_home = tempfile::tempdir()?;
    let mut cmd = assert_cmd::Command::new(polyact_utils_cargo_bin::cargo_bin("polyact")?);
    cmd.env("POLYACT_HOME", polyact_home.path())
        .args(["delete", "123e4567-e89b-12d3-a456-426614174000"]);

    cmd.assert()
        .failure()
        .stderr(predicate::str::contains(
            "No active or archived session found matching",
        ))
        .stderr(predicate::str::contains("cannot confirm").not());
    Ok(())
}
