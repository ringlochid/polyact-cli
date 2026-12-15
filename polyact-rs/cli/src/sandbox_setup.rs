// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
use std::path::PathBuf;

use anyhow::Context;
use clap::ArgAction;
use clap::ArgGroup;
use clap::Parser;
use polyact_core::config::ConfigBuilder;
use polyact_core::config::edit::ConfigEditsBuilder;
use polyact_core::config::find_polyact_home;
use polyact_utils_cli::ProfileV2Name;
use toml::Value as TomlValue;

#[derive(Debug, Parser)]
#[command(group(
    ArgGroup::new("sandbox_user")
        .required(true)
        .args(["user", "current_user"])
))]
pub(crate) struct SandboxSetupCommand {
    /// Set up the elevated Windows sandbox.
    #[arg(long = "elevated", action = ArgAction::SetTrue)]
    elevated_sandbox_level: bool,

    /// Windows user that will run PolyAct after managed deployment.
    #[arg(
        long = "user",
        value_name = "USER",
        conflicts_with = "current_user",
        requires = "polyact_home"
    )]
    user: Option<String>,

    /// Use the current Windows user as the PolyAct user.
    #[arg(
        long = "current-user",
        default_value_t = false,
        conflicts_with = "user"
    )]
    current_user: bool,

    /// POLYACT_HOME for the PolyAct user. Required with --user.
    #[arg(long = "polyact-home", value_name = "DIR")]
    polyact_home: Option<PathBuf>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SandboxSetupLevel {
    Elevated,
}

impl SandboxSetupCommand {
    fn setup_level(&self) -> anyhow::Result<SandboxSetupLevel> {
        if self.elevated_sandbox_level {
            Ok(SandboxSetupLevel::Elevated)
        } else {
            anyhow::bail!("`polyact sandbox setup` currently requires --elevated");
        }
    }
}

pub(crate) async fn run(
    cmd: SandboxSetupCommand,
    config_profile: Option<ProfileV2Name>,
    cli_overrides: Vec<(String, TomlValue)>,
) -> anyhow::Result<()> {
    match cmd.setup_level()? {
        SandboxSetupLevel::Elevated => run_elevated(cmd, config_profile, cli_overrides).await,
    }
}

async fn run_elevated(
    cmd: SandboxSetupCommand,
    config_profile: Option<ProfileV2Name>,
    cli_overrides: Vec<(String, TomlValue)>,
) -> anyhow::Result<()> {
    let identity = resolve_sandbox_setup_identity(&cmd)?;
    let config = ConfigBuilder::default()
        .polyact_home(identity.polyact_home.clone())
        .fallback_cwd(Some(identity.polyact_home.clone()))
        .loader_overrides(super::loader_overrides_for_profile_at_polyact_home(
            config_profile.as_ref(),
            &identity.polyact_home,
        ))
        .cli_overrides(cli_overrides)
        .build()
        .await
        .context("failed to load target user's PolyAct config for sandbox provisioning")?;

    polyact_core::windows_sandbox::run_elevated_provisioning_setup(
        identity.polyact_home.as_path(),
        identity.real_user.as_str(),
        config.permissions.network.as_ref(),
    )?;
    ConfigEditsBuilder::new(identity.polyact_home.as_path())
        .set_windows_sandbox_mode("elevated")
        .apply()
        .await
        .map_err(|err| {
            anyhow::anyhow!(
                "sandbox provisioning succeeded, but failed to persist elevated sandbox config: {err}"
            )
        })?;

    println!(
        "Windows elevated sandbox setup completed for {} at {}.",
        identity.real_user,
        identity.polyact_home.display()
    );
    Ok(())
}

struct SandboxSetupIdentity {
    real_user: String,
    polyact_home: PathBuf,
}

fn resolve_sandbox_setup_identity(
    cmd: &SandboxSetupCommand,
) -> anyhow::Result<SandboxSetupIdentity> {
    if cmd.current_user {
        let real_user = std::env::var("USERNAME")
            .or_else(|_| std::env::var("USER"))
            .map_err(|err| {
                anyhow::anyhow!("failed to determine current user from environment: {err}")
            })?;
        let polyact_home = match cmd.polyact_home.clone() {
            Some(polyact_home) => polyact_home,
            None => find_polyact_home()?.to_path_buf(),
        };
        return Ok(SandboxSetupIdentity {
            real_user,
            polyact_home,
        });
    }

    let real_user = cmd
        .user
        .clone()
        .ok_or_else(|| anyhow::anyhow!("--user or --current-user is required"))?;
    let polyact_home = cmd
        .polyact_home
        .clone()
        .ok_or_else(|| anyhow::anyhow!("--polyact-home is required with --user"))?;
    Ok(SandboxSetupIdentity {
        real_user,
        polyact_home,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_managed_user_identity() {
        let command = SandboxSetupCommand::try_parse_from([
            "setup",
            "--elevated",
            "--user",
            "DOMAIN\\alice",
            "--polyact-home",
            r"C:\Users\alice\.polyact",
        ])
        .expect("parse");

        assert!(command.elevated_sandbox_level);
        assert_eq!(command.user.as_deref(), Some(r"DOMAIN\alice"));
        assert!(!command.current_user);
        assert_eq!(
            command.polyact_home.as_deref(),
            Some(std::path::Path::new(r"C:\Users\alice\.polyact"))
        );
    }

    #[test]
    fn requires_explicit_user_identity() {
        let err = SandboxSetupCommand::try_parse_from(["setup", "--elevated"])
            .expect_err("parse should fail");

        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn requires_polyact_home_for_managed_user() {
        let err =
            SandboxSetupCommand::try_parse_from(["setup", "--elevated", "--user", "DOMAIN\\alice"])
                .expect_err("parse should fail");

        assert_eq!(err.kind(), clap::error::ErrorKind::MissingRequiredArgument);
    }

    #[test]
    fn parses_setup_from_sandbox_command_args() {
        let cli = crate::config_override_args::try_parse_from([
            "polyact",
            "sandbox",
            "setup",
            "--elevated",
            "--user",
            r"DOMAIN\alice",
            "--polyact-home",
            r"C:\Users\alice\.polyact",
        ])
        .unwrap();
        let Some(crate::Subcommand::Sandbox(crate::SandboxCommand {
            subcommand: Some(crate::SandboxSubcommand::Setup(command)),
            ..
        })) = cli.subcommand
        else {
            panic!("expected sandbox setup")
        };
        assert_eq!(command.user.as_deref(), Some(r"DOMAIN\alice"));
    }

    #[test]
    fn sandbox_setup_help_and_command_separator() {
        let error =
            crate::config_override_args::try_parse_from(["polyact", "sandbox", "setup", "--help"])
                .unwrap_err();
        assert_eq!(error.kind(), clap::error::ErrorKind::DisplayHelp);
        let cli = crate::config_override_args::try_parse_from([
            "polyact", "sandbox", "--", "setup", "--help",
        ])
        .unwrap();
        let Some(crate::Subcommand::Sandbox(command)) = cli.subcommand else {
            panic!("expected sandbox")
        };
        assert!(command.subcommand.is_none());
        assert_eq!(command.host.command, vec!["setup", "--help"]);
    }
}
