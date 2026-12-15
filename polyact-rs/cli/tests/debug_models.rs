// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use std::path::Path;

use anyhow::Result;
use tempfile::TempDir;

fn polyact_command(polyact_home: &Path) -> Result<assert_cmd::Command> {
    let mut cmd = assert_cmd::Command::new(polyact_utils_cargo_bin::cargo_bin("polyact")?);
    cmd.env("POLYACT_HOME", polyact_home);
    Ok(cmd)
}

#[test]
fn debug_models_bundled_prints_json() -> Result<()> {
    let polyact_home = TempDir::new()?;
    let mut cmd = polyact_command(polyact_home.path())?;
    let output = cmd.args(["debug", "models", "--bundled"]).output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    let value: serde_json::Value = serde_json::from_str(&stdout)?;
    assert!(value["models"].is_array());
    assert!(!value["models"].as_array().unwrap_or(&Vec::new()).is_empty());

    Ok(())
}

#[test]
fn debug_models_default_prints_json_without_auth() -> Result<()> {
    let polyact_home = TempDir::new()?;
    let mut cmd = polyact_command(polyact_home.path())?;
    let output = cmd.args(["debug", "models"]).output()?;

    assert!(output.status.success());
    let stdout = String::from_utf8(output.stdout)?;
    let value: serde_json::Value = serde_json::from_str(&stdout)?;
    assert!(value["models"].is_array());
    assert!(!value["models"].as_array().unwrap_or(&Vec::new()).is_empty());

    Ok(())
}
