// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Collect explicit config arguments in order before expanding root launch flags.

use crate::MultitoolCli;
use crate::Subcommand;
use clap::CommandFactory;
use clap::FromArgMatches;
use polyact_utils_cli::collect_config_overrides;
use std::ffi::OsString;

/// Keep the flags global so their order does not affect parsing. Override
/// clap's inherited copies in branches where the product rejects mode flags.
pub(super) fn command() -> clap::Command {
    let root = MultitoolCli::command();
    let mode_args = root
        .get_arguments()
        .filter(|arg| matches!(arg.get_id().as_str(), "scheduler" | "no_scheduler"))
        .cloned()
        .map(|arg| arg.hide(true))
        .collect::<Vec<_>>();
    root.mut_subcommands(|child| match child.get_name() {
        "resume" => child,
        "exec" => child.mut_subcommands(|action| {
            if action.get_name() == "resume" {
                action
            } else {
                action.args(mode_args.clone())
            }
        }),
        _ => child.args(mode_args.clone()),
    })
}

pub(super) fn try_parse_from(
    args: impl IntoIterator<Item = impl Into<OsString>>,
) -> Result<MultitoolCli, clap::Error> {
    let args: Vec<OsString> = args.into_iter().map(Into::into).collect();
    let mut command = command();
    // A retired command can otherwise become a prompt, even in `cloud exec work`.
    // Let clap distinguish root prompts from option values and subcommand arguments.
    for (index, arg) in args
        .iter()
        .enumerate()
        .skip(1)
        .take_while(|(_, arg)| *arg != "--")
    {
        if let Some(name @ ("cloud" | "cloud-tasks" | "apply" | "a")) = arg.to_str()
            && let Ok(prefix) = command.clone().try_get_matches_from(&args[..=index])
            && prefix.subcommand().is_none()
            && prefix
                .get_one::<String>("prompt")
                .is_some_and(|prompt| prompt == name)
        {
            return Err(command.error(
                clap::error::ErrorKind::InvalidSubcommand,
                format!("unrecognized subcommand '{name}'"),
            ));
        }
    }
    let mut matches = command.try_get_matches_from_mut(&args)?;
    crate::queue_cmd::validate_options(&command, &matches)?;
    let mut cli = MultitoolCli::from_arg_matches_mut(&mut matches)
        .map_err(|error| error.format(&mut command))?;
    if cli.subcommand.is_none() || cli.config_overrides.raw_overrides.is_empty() {
        return Ok(cli);
    }

    // Keep child copies unchanged: dispatch merges apply them after feature overrides.
    cli.config_overrides = collect_config_overrides(MultitoolCli::command(), args)?;
    Ok(cli)
}

/// Before expansion, the root contains every explicit `-c` exactly once.
/// Child copies still participate in command-specific precedence during dispatch.
pub(super) fn expand_flags(cli: &mut MultitoolCli) -> anyhow::Result<()> {
    cli.config_overrides
        .raw_overrides
        .extend(cli.feature_toggles.to_overrides()?);
    if !matches!(
        cli.subcommand,
        None | Some(Subcommand::Agents(_) | Subcommand::Resume(_) | Subcommand::Fork(_))
    ) {
        cli.interactive
            .shared
            .take_auto_review_config_overrides(&mut cli.config_overrides);
    }
    Ok(())
}

#[cfg(test)]
#[path = "config_override_args_tests.rs"]
mod tests;
