// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use super::*;

#[test]
fn device_code_prompt_renders_phishing_warning() {
    let prompt = device_code_prompt("https://example.com/device", "ABCD-EFGH");

    assert!(prompt.contains("An independent terminal coding assistant"));
    assert!(!prompt.contains("OpenAI's command-line coding agent"));
    assert!(prompt.contains(
        "\x1b[90mContinue only if you started this login in PolyAct. If a website or another person gave you this code, cancel.\x1b[0m"
    ));
}
