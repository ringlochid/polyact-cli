//! Synchronous, noninteractive Git probes for process-owned checkouts.
//! WorktreeManager performs the actual checkout and removal.

use polyact_git_utils::SAFE_BARE_REPOSITORY_CONFIG;
use polyact_git_utils::git_config_override_env;
use polyact_protocol::shell_environment::scrub_non_inheritable_env_vars;
use std::collections::BTreeSet;
use std::io;
use std::path::Path;
use std::process::Command;
use std::process::Output;

fn command(cwd: &Path) -> Command {
    let mut git = Command::new("git");
    git.current_dir(cwd);
    // A process can be started by another Git command. Never inherit its
    // repository, index, pathspec policy or command-scoped configuration.
    for (key, _) in std::env::vars_os() {
        if key
            .to_string_lossy()
            .to_ascii_uppercase()
            .starts_with("GIT_")
        {
            git.env_remove(key);
        }
    }
    scrub_non_inheritable_env_vars(&mut git);
    let no_hooks = if cfg!(windows) { "NUL" } else { "/dev/null" };
    git.args(["-c", SAFE_BARE_REPOSITORY_CONFIG])
        .args(["-c", &format!("core.hooksPath={no_hooks}")])
        .args(["-c", "core.fsmonitor=", "-c", "core.untrackedCache=false"])
        .arg("--no-optional-locks")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_LFS_SKIP_SMUDGE", "1");
    git
}

fn error(output: &Output) -> io::Error {
    io::Error::other(format!(
        "git failed ({}): {}",
        output.status,
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

pub(super) fn run(cwd: &Path, args: &[&str]) -> io::Result<String> {
    let output = command(cwd).args(args).output()?;
    if !output.status.success() {
        return Err(error(&output));
    }
    let text = String::from_utf8(output.stdout).map_err(io::Error::other)?;
    Ok(text.trim_end_matches(['\r', '\n']).to_owned())
}

/// Only for commands documenting exit 1 as a negative answer.
pub(super) fn query(cwd: &Path, args: &[&str]) -> io::Result<bool> {
    let output = command(cwd).args(args).output()?;
    match output.status.code() {
        Some(0) => Ok(true),
        Some(1) => Ok(false),
        _ => Err(error(&output)),
    }
}

/// Compare committed trees only. NUL delimiters keep even non-UTF8 paths
/// distinct. Never run a repository's merge driver or use the user's index.
fn changed_paths(cwd: &Path, from: &str, to: &str) -> io::Result<Vec<u8>> {
    let output = command(cwd)
        .args([
            "diff-tree",
            "-r",
            "--no-commit-id",
            "--name-only",
            "-z",
            "--no-relative",
            "--no-renames",
            "--ignore-submodules=none",
            "--no-ext-diff",
            from,
            to,
            "--",
        ])
        .output()?;
    if !output.status.success() || !output.stderr.is_empty() {
        return Err(error(&output));
    }
    Ok(output.stdout)
}

pub(super) fn integrated(cwd: &Path, branch: &str, tip: &str) -> io::Result<bool> {
    let main = run(cwd, &["rev-parse", "--verify", "HEAD^{commit}"])?;
    // Local acknowledgement for an edited squash. Neither a later worker
    // commit nor a different main history can inherit the approval.
    let receipt = format!("refs/polyact/integrated/{branch}/{tip}");
    if query(cwd, &["show-ref", "--verify", "--quiet", &receipt])?
        && query(cwd, &["merge-base", "--is-ancestor", &receipt, &main])?
    {
        return Ok(true);
    }
    let bases = run(cwd, &["merge-base", "--all", tip, &main])?;
    if bases.lines().count() != 1 || bases == main {
        return Ok(false);
    }
    // Every path touched by the net worker change must match the worker
    // exactly, including deletions, modes and both sides of renames.
    let delta = changed_paths(cwd, &bases, tip)?;
    let paths: BTreeSet<_> = delta.split(|b| *b == 0).filter(|p| !p.is_empty()).collect();
    Ok(!paths.is_empty()
        && !changed_paths(cwd, tip, &main)?
            .split(|b| *b == 0)
            .any(|path| paths.contains(path)))
}

pub(super) fn dirty(cwd: &Path) -> io::Result<bool> {
    if polyact_worktree::operation_in_progress(cwd).map_err(io::Error::other)? {
        return Ok(true);
    }
    // As in the worktree crate, inspecting files must not start a filter
    // driver. A failed inspection never grants permission to remove a tree.
    let output = command(cwd)
        .args([
            "config",
            "--null",
            "--name-only",
            "--get-regexp",
            r"^filter\.",
        ])
        .output()?;
    if !matches!(output.status.code(), Some(0 | 1)) {
        return Err(error(&output));
    }
    let names = String::from_utf8(output.stdout).map_err(io::Error::other)?;
    let filters = names
        .split('\0')
        .filter_map(|name| name.strip_prefix("filter.")?.rsplit_once('.'))
        .filter_map(|(driver, _)| (!driver.is_empty()).then_some(driver))
        .collect::<BTreeSet<_>>();
    let overrides = filters.into_iter().flat_map(|driver| {
        [
            (format!("filter.{driver}.clean"), String::new()),
            (format!("filter.{driver}.smudge"), String::new()),
            (format!("filter.{driver}.process"), String::new()),
            (format!("filter.{driver}.required"), "false".to_owned()),
        ]
    });
    let status = command(cwd)
        .envs(git_config_override_env(overrides))
        .args([
            "status",
            "--porcelain=v1",
            "--untracked-files=all",
            "--ignore-submodules=none",
            "-z",
        ])
        .output()?;
    if !status.status.success() {
        return Err(error(&status));
    }
    if !status.stdout.is_empty() || !status.stderr.is_empty() {
        return Ok(true);
    }
    // A clean status can hide modified paths marked skip-worktree or
    // assume-unchanged. Do not attempt cleanup of such checkouts.
    let flags = command(cwd).args(["ls-files", "-v", "-z"]).output()?;
    if !flags.status.success() {
        return Err(error(&flags));
    }
    Ok(flags
        .stdout
        .split(|byte| *byte == 0)
        .any(|line| line.first().is_some_and(|flag| *flag != b'H')))
}
