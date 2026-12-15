// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use std::collections::HashMap;
use std::process::Command;

use pretty_assertions::assert_eq;

use super::*;

const CHILD_MODE_ENV_VAR: &str = "POLYACT_SHELL_ENVIRONMENT_SCRUBBER_TEST_MODE";
const TEST_NAME: &str =
    "shell_environment::tests::command_scrubber_removes_names_from_real_child_environment";

#[test]
fn tool_call_id_replaces_platform_equivalent_names() {
    let representable = format!("exec-雪-{}", "x".repeat(512));
    for (call_id, expected_call) in [
        (None, None),
        (Some(""), Some("")),
        (Some("invalid\0call"), None),
        (Some("current-call"), Some("current-call")),
        (Some(representable.as_str()), Some(representable.as_str())),
    ] {
        let mut env = HashMap::from([
            ("POLYACT_TOOL_CALL_ID".to_string(), "stale-call".to_string()),
            (
                "PolyAct_Tool_Call_Id".to_string(),
                "mixed-case-call".to_string(),
            ),
            (
                "polyact_tool_call_id".to_string(),
                "lowercase-call".to_string(),
            ),
            ("OTHER".to_string(), "unchanged".to_string()),
        ]);

        set_tool_call_id_env_var(&mut env, call_id);

        let mut expected = HashMap::from([("OTHER".to_string(), "unchanged".to_string())]);
        #[cfg(not(windows))]
        expected.extend([
            (
                "PolyAct_Tool_Call_Id".to_string(),
                "mixed-case-call".to_string(),
            ),
            (
                "polyact_tool_call_id".to_string(),
                "lowercase-call".to_string(),
            ),
        ]);
        if let Some(expected_call) = expected_call {
            expected.insert("POLYACT_TOOL_CALL_ID".to_string(), expected_call.to_string());
        }
        assert_eq!(env, expected, "call_id: {call_id:?}");
    }
}

#[test]
fn non_inheritable_environment_is_removed_after_policy_overrides() {
    let vars = [
        ("SAFE".to_string(), "inherited".to_string()),
        (
            "polyact_guardian_decisions_api_key".into(),
            "synthetic-inherited-key".into(),
        ),
        ("node_repl_auth_token".into(), "inherited-token".into()),
        ("OPENAI_IDENTITY_TOKEN_SOURCE".into(), "spiffe".into()),
        ("openai_spiffe_audience".into(), "polyact-test".into()),
        (
            "OpenAI_Spiffe_Id".into(),
            "spiffe://example.org/workload".into(),
        ),
        (
            "openai_federation_rule_id".to_string(),
            "inherited-rule".to_string(),
        ),
        (
            "OPENAI_WORKLOAD_IDENTITY_CONTEXT".to_string(),
            r#"{"instance_id":"box-one"}"#.to_string(),
        ),
        (
            "polyact_exec_server_noise_auth_token".to_string(),
            "inherited-noise-token".to_string(),
        ),
    ];
    let policy = ShellEnvironmentPolicy {
        inherit: ShellEnvironmentPolicyInherit::All,
        ignore_default_excludes: true,
        r#set: HashMap::from([
            ("SAFE".to_string(), "override".to_string()),
            (
                "POLYACT_GUARDIAN_DECISIONS_API_KEY".into(),
                "synthetic-override-key".into(),
            ),
            ("Node_Repl_Auth_Token".into(), "configured-token".into()),
            (
                "OpenAI_Identity_Token_File".to_string(),
                "/run/identity-token".to_string(),
            ),
            (
                "PolyAct_Exec_Server_Noise_Auth_Token".to_string(),
                "configured-noise-token".to_string(),
            ),
        ]),
        ..Default::default()
    };

    assert_eq!(
        populate_env(vars, &policy, /*thread_id*/ None),
        HashMap::from([("SAFE".to_string(), "override".to_string())])
    );
}

#[test]
fn command_scrubber_removes_names_from_real_child_environment() {
    if std::env::var_os(CHILD_MODE_ENV_VAR).is_none() {
        let output = Command::new(std::env::current_exe().expect("locate current test binary"))
            .args([TEST_NAME, "--exact", "--nocapture"])
            .env(CHILD_MODE_ENV_VAR, "1")
            .env("Anthropic_Api_Key", "synthetic-pi")
            .env("POLYACT_PI_CHAT_API_KEY", "synthetic-chat")
            .env("HF_TOKEN", "synthetic-hf")
            .env(
                "PolyAct_Guardian_Decisions_Api_Key",
                "synthetic-inherited-key",
            )
            .env("Node_Repl_Auth_Token", "inherited-token")
            .env("OpenAI_Federation_Rule_Id", "inherited-rule")
            .env(
                "OpenAI_Workload_Identity_Context",
                r#"{"instance_id":"box-one"}"#,
            )
            .env(
                "PolyAct_Exec_Server_Noise_Auth_Token",
                "inherited-noise-token",
            )
            .output()
            .expect("run inherited-environment test process");
        assert!(
            output.status.success(),
            "child failed\nstdout:\n{}\nstderr:\n{}",
            String::from_utf8_lossy(&output.stdout),
            String::from_utf8_lossy(&output.stderr),
        );
        return;
    }

    let mut command = environment_command();
    command
        .env("NODE_REPL_AUTH_TOKEN", "configured-token")
        .env("openai_identity_token_file", "/run/identity-token")
        .env(
            POLYACT_EXEC_SERVER_NOISE_AUTH_TOKEN_ENV_VAR,
            "configured-noise-token",
        )
        .env(
            "POLYACT_GUARDIAN_DECISIONS_API_KEY",
            "synthetic-override-key",
        )
        .env("HF_TOKEN", "explicit-tool-key")
        .env("SAFE", "value");
    scrub_non_inheritable_env_vars(&mut command);
    let output = command.output().expect("read child environment");
    assert!(output.status.success());
    let stdout = String::from_utf8_lossy(&output.stdout);
    assert!(!stdout.contains("synthetic-pi"));
    assert!(!stdout.contains("synthetic-chat"));
    assert!(!stdout.contains("synthetic-hf"));
    assert!(stdout.contains("explicit-tool-key"));
    let restricted_names = stdout
        .lines()
        .filter_map(|line| line.split_once('=').map(|(name, _)| name))
        .filter(|name| is_non_inheritable_env_var(name))
        .collect::<Vec<_>>();
    assert_eq!(restricted_names, Vec::<&str>::new());
}

#[test]
fn pi_credentials_require_explicit_shell_access() {
    let vars = [
        "Anthropic_Api_Key",
        "POLYACT_PI_CHAT_API_KEY",
        "COPILOT_GITHUB_TOKEN",
        "HF_TOKEN",
        "AWS_BEARER_TOKEN_BEDROCK",
        "AWS_ACCESS_KEY_ID",
        "AWS_SECRET_ACCESS_KEY",
        "AWS_SESSION_TOKEN",
        "GOOGLE_APPLICATION_CREDENTIALS",
        "GH_TOKEN",
        "NPM_TOKEN",
        "AWS_REGION",
        "APP_API_KEY",
    ]
    .map(|key| (key.to_owned(), "inherited".to_owned()));
    let defaults = ShellEnvironmentPolicy::default();
    let mut policy = defaults.clone();
    policy
        .include_only
        .push(EnvironmentVariablePattern::new_case_insensitive("*"));
    let mut expected = HashMap::from(
        ["GH_TOKEN", "NPM_TOKEN", "AWS_REGION", "APP_API_KEY"]
            .map(|key| (key.to_owned(), "inherited".to_owned())),
    );
    for active in [&defaults, &policy] {
        assert_eq!(populate_env(vars.clone(), active, None), expected);
    }
    policy
        .include_only
        .push(EnvironmentVariablePattern::new_case_insensitive(
            "anthropic_api_key",
        ));
    policy
        .r#set
        .insert("HF_TOKEN".into(), "explicit-tool-key".into());
    expected.insert("Anthropic_Api_Key".into(), "inherited".into());
    expected.insert("HF_TOKEN".into(), "explicit-tool-key".into());
    assert_eq!(populate_env(vars.clone(), &policy, None), expected);
    policy
        .exclude
        .push(EnvironmentVariablePattern::new_case_insensitive(
            "anthropic_*",
        ));
    expected.remove("Anthropic_Api_Key");
    assert_eq!(populate_env(vars, &policy, None), expected);
}

#[cfg(windows)]
fn environment_command() -> Command {
    let mut command = Command::new("cmd.exe");
    command.args(["/D", "/C", "set"]);
    command
}

#[cfg(not(windows))]
fn environment_command() -> Command {
    Command::new("env")
}
