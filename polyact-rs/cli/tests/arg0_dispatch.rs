// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Exercises Linux sandbox helper dispatch through the real PolyAct CLI.
#![cfg(target_os = "linux")]

#[test]
fn fd_launch_dispatches_to_linux_sandbox() -> anyhow::Result<()> {
    assert_cmd::Command::new("/bin/sh")
        .args([
            "-ec",
            r#"exec 7<"$1"; exec /proc/self/fd/7 --apply-seccomp-then-exec --inner-exe-fd=7 --help"#,
            "sh",
        ])
        .arg(polyact_utils_cargo_bin::cargo_bin("polyact")?)
        .assert()
        .success()
        .stdout(predicates::str::contains("--sandbox-policy-cwd"));
    Ok(())
}
