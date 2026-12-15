// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Uninstalls the legacy Windows sandbox without loading config or removing user data.

use clap::Args;

#[derive(Debug, Args)]
#[command(
    about = "Remove the legacy Windows sandbox's machine-wide accounts and network rules",
    after_help = "Run as administrator after stopping apps using the legacy sandbox and its provisioning service, if installed.\nPreserves PolyAct home, including sandbox directories and filesystem permissions."
)]
pub(crate) struct SandboxUninstallCommand {}

impl SandboxUninstallCommand {
    pub(crate) fn run(self) -> anyhow::Result<()> {
        #[cfg(target_os = "windows")]
        {
            polyact_windows_sandbox::clean_up_legacy_windows_sandbox()
        }
        #[cfg(not(target_os = "windows"))]
        anyhow::bail!("`polyact sandbox uninstall` is only supported on Windows")
    }
}
