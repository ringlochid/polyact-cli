//! Bound inheritable grants at both ends of the setup protocol. A command's
//! read policy is not a request to grant persistent access to an entire profile.

use super::USERPROFILE_ROOT_EXCLUSIONS;
use crate::path_normalization::canonical_path_key;
use std::path::Path;
use std::path::PathBuf;

#[cfg(test)]
#[path = "private_roots_tests.rs"]
mod tests;

const PRIVATE_HOMES: &[&str] = &[
    ".polyact",
    ".polyact-cli",
    ".codex",
    ".claude",
    ".claude.json",
    ".agents",
    ".gemini",
    ".cursor",
    ".openai",
    ".git-credentials",
    ".netrc",
    "_netrc",
];

/// Use the package actually running and the active patch shim, never the
/// entire install parent, LOCALAPPDATA, or an arbitrary directory from PATH.
pub(super) fn runtime_tools(home: &Path) -> Vec<PathBuf> {
    runtime_tools_for(
        home,
        std::env::current_exe().ok().as_deref(),
        std::env::var_os("PATH").as_deref(),
        std::env::var_os("LOCALAPPDATA").as_deref().map(Path::new),
    )
}

fn runtime_tools_for(
    home: &Path,
    exe: Option<&Path>,
    path: Option<&std::ffi::OsStr>,
    local: Option<&Path>,
) -> Vec<PathBuf> {
    let mut roots = Vec::new();
    if let Some(exe) = exe
        && let Some(bin) = exe.parent()
        && let Some(package) = bin.parent()
        && bin.ends_with("bin")
        && package.join("polyact-package.json").is_file()
    {
        for name in [
            "polyact.exe",
            "polyact-code-mode-host.exe",
            "polyact-exec-server.exe",
        ] {
            roots.push(bin.join(name));
        }
        roots.push(package.join("polyact-path").join("rg.exe"));
    }
    if let Some(path) = path {
        let arg0 = home.join("tmp").join("arg0-windows");
        if let Some(session) = std::env::split_paths(path).find(|dir| {
            dir.parent() == Some(arg0.as_path())
                && dir
                    .file_name()
                    .is_some_and(|name| name.to_string_lossy().starts_with("polyact-arg0"))
                && dir.join("apply_patch.bat").is_file()
        }) {
            roots.push(session);
        }
    }
    if let Some(local) = local
        && local.is_absolute()
    {
        let programs = local.join("Programs");
        for (directory, executable) in [
            ("Git", r"cmd\git.exe"),
            (r"PowerShell\7", "pwsh.exe"),
            (r"PowerShell\7-preview", "pwsh.exe"),
        ] {
            let dir = programs.join(directory);
            if dir.join(executable).is_file() {
                roots.push(dir);
            }
        }
    }
    roots.retain(|path| path.exists());
    roots
}

pub(crate) struct PrivateRoots {
    home: PathBuf,
    profile: Option<PathBuf>,
    private: Vec<PathBuf>,
}

impl PrivateRoots {
    pub(crate) fn new(home: &Path, profile: Option<&Path>) -> Self {
        let home = PathBuf::from(canonical_path_key(home));
        let profile = profile
            .filter(|p| p.is_absolute())
            .map(|p| PathBuf::from(canonical_path_key(p)));
        // Resolve existing junction targets as well as checking names. A second
        // spelling of a personal directory must not make it a project root.
        let private = profile
            .as_ref()
            .into_iter()
            .flat_map(|p| PRIVATE_HOMES.iter().map(move |name| p.join(name)))
            .map(|p| PathBuf::from(canonical_path_key(&p)))
            .collect();
        Self {
            home,
            profile,
            private,
        }
    }

    pub(crate) fn allows(&self, root: &Path, write: bool) -> bool {
        if !root.is_absolute()
            || root.parent().is_none()
            || root
                .components()
                .any(|part| part == std::path::Component::ParentDir)
        {
            return false;
        }
        let key = PathBuf::from(canonical_path_key(root));
        // A grant on an ancestor propagates to a nested custom POLYACT_HOME.
        if self.home.starts_with(&key)
            || self
                .profile
                .as_ref()
                .is_some_and(|profile| profile.starts_with(&key))
        {
            return false;
        }
        if let Ok(relative) = key.strip_prefix(&self.home) {
            return runtime_child(relative, write);
        }
        for home in &self.private {
            if home.starts_with(&key) {
                return false;
            }
            if let Ok(relative) = key.strip_prefix(home) {
                return checkout(relative);
            }
        }
        if let Some(profile) = &self.profile {
            if let Ok(relative) = key.strip_prefix(profile) {
                return !USERPROFILE_ROOT_EXCLUSIONS
                    .iter()
                    .any(|name| relative.starts_with(name));
            }
        } else if key.iter().any(|part| {
            PRIVATE_HOMES
                .iter()
                .chain(USERPROFILE_ROOT_EXCLUSIONS)
                .any(|name| part == *name)
        }) {
            // Older setup payloads can omit USERPROFILE. Do not interpret
            // that omission as permission to grant a known private tree.
            return false;
        }
        true
    }
}

fn checkout(relative: &Path) -> bool {
    relative
        .strip_prefix("worktrees")
        .is_ok_and(|rest| rest.components().next().is_some())
}

fn runtime_child(relative: &Path, write: bool) -> bool {
    if checkout(relative) {
        return true;
    }
    if write {
        return false;
    }
    if relative.starts_with(".sandbox-bin") {
        return true;
    }
    let mut parts = relative
        .iter()
        .map(|part| part.to_str().unwrap_or_default());
    match (parts.next(), parts.next(), parts.next()) {
        (Some("tmp"), Some("arg0" | "arg0-windows"), Some(session)) => {
            session.starts_with("polyact-arg0")
        }
        (Some("processes"), Some(_), Some("outputs")) => true,
        _ => false,
    }
}
