// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
#![cfg(test)]

use super::*;
use polyact_tui::DaemonUpdateSource;
use pretty_assertions::assert_eq;
use std::os::unix::fs::PermissionsExt;

#[test]
fn online_daemon_handoff_is_unavailable() {
    let error = run_update_action(UpdateAction::Daemon(DaemonUpdateSource::PublicStable), None)
        .unwrap_err();
    assert!(error.to_string().contains("Online updates are unavailable"));
}

#[test]
fn daemon_handoff_uses_selected_executable_and_propagates_failure() -> anyhow::Result<()> {
    let dir = tempfile::tempdir()?;
    let executable = dir.path().join("launching CLI");
    let receipt = dir.path().join("launching CLI.args");
    polyact_utils_cargo_bin::write_executable(
        &executable,
        "#!/bin/sh\nprintf '%s\\n' \"$@\" > \"$0.args\"\n",
    )?;
    std::fs::set_permissions(&executable, std::fs::Permissions::from_mode(/*mode*/ 0o700))?;
    run_update_action(
        UpdateAction::Daemon(DaemonUpdateSource::ThisCli),
        Some(&executable),
    )?;
    assert_eq!(
        std::fs::read_to_string(&receipt)?,
        "app-server\ndaemon\nupdate\n--from-cli\n--yes\n"
    );
    polyact_utils_cargo_bin::write_executable(&executable, "#!/bin/sh\nexit 7\n")?;
    let error = run_update_action(
        UpdateAction::Daemon(DaemonUpdateSource::ThisCli),
        Some(&executable),
    )
    .unwrap_err();
    assert!(error.to_string().contains("Daemon update failed"));
    Ok(())
}
