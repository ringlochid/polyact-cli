// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
#[test]
fn plugin_arguments_are_parsed_before_startup() -> Result<(), Box<dyn std::error::Error>> {
    let program = polyact_utils_cargo_bin::cargo_bin("polyact-code-mode-host")?;
    for arguments in [
        ["--help", "--polyact-ui-plugin-process"],
        ["--polyact-ui-plugin-process", "--help"],
    ] {
        let output = polyact_utils_process::background_command(&program)
            .args(arguments)
            .output()?;
        assert!(output.status.success());
        assert!(String::from_utf8(output.stdout)?.contains("Usage:"));
    }
    for arguments in [
        ["--unknown", "--polyact-ui-plugin-process"],
        ["--polyact-ui-plugin-process", "--unknown"],
        ["--listen=stdio", "--polyact-ui-plugin-process"],
        ["--polyact-ui-plugin-process", "--listen=stdio"],
    ] {
        let output = polyact_utils_process::background_command(&program)
            .args(arguments)
            .output()?;
        assert!(!output.status.success());
        assert!(output.stdout.is_empty());
        assert!(String::from_utf8(output.stderr)?.contains("error:"));
    }
    Ok(())
}
