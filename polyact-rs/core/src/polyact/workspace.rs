//! Workspaces for a process. The caller serializes checkout operations and
//! supplies the current view and live background-command owners at cleanup.
//! Git commits and merges are always the thread's work, through its tools.

mod git;
mod include;

use super::state::Event;
use super::state::Status;
use super::state::View;
use polyact_worktree::CreateWorktree;
use polyact_worktree::ManagedWorktree;
use polyact_worktree::WorktreeManager;
use polyact_worktree::WorktreeSettings;
use std::collections::BTreeSet;
use std::collections::HashSet;
use std::fs;
use std::io;
use std::path::Path;
use std::path::PathBuf;

const MAIN: &str = "main";

#[derive(Debug, Clone)]
pub(super) struct Workspaces {
    root: PathBuf,
    repository: Option<PathBuf>,
    process_id: String,
    // Serialize checkout changes, including blocking jobs still draining
    // after an interrupted turn. Main and the scheduler need no permit.
    pub(super) checkout: std::sync::Arc<tokio::sync::Mutex<()>>,
    manager: WorktreeManager,
    legacy: Option<WorktreeManager>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Inspection {
    pub cwd: PathBuf,
    pub branch: Option<String>,
    pub head: String,
    pub unmerged: bool,
}

struct Registration {
    tree: ManagedWorktree,
    owner: Option<String>,
}

#[derive(PartialEq, Eq)]
enum Integration {
    Pending,
    Ancestor,
    Squashed,
}

impl Workspaces {
    pub fn new(root: &Path, process_id: &str, home: &Path) -> io::Result<Self> {
        if process_id.is_empty()
            || !process_id
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_'))
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "invalid process id",
            ));
        }
        let root = dunce::canonicalize(root)?;
        include::check_directory(&root)?;
        // A directory outside Git and an unborn repository both have one copy.
        let repository = git::run(&root, &["rev-parse", "--verify", "HEAD^{commit}"])
            .and_then(|_| git::run(&root, &["rev-parse", "--show-toplevel"]))
            .and_then(dunce::canonicalize)
            .ok();
        let settings = WorktreeSettings::for_cli(home, None).map_err(io::Error::other)?;
        Ok(Self {
            root,
            repository,
            process_id: process_id.to_owned(),
            checkout: Default::default(),
            manager: WorktreeManager::new(settings),
            legacy: None,
        })
    }

    /// Earlier processes always allocated under POLYACT_HOME/worktrees.
    /// Keep their existing checkouts accessible, but allocate only in the host pool.
    pub fn with_pool(mut self, settings: WorktreeSettings) -> Self {
        if self.manager.settings().root != settings.root {
            self.legacy = Some(std::mem::replace(
                &mut self.manager,
                WorktreeManager::new(settings),
            ));
        }
        self
    }

    pub fn isolated(&self) -> bool {
        self.repository.is_some()
    }

    pub fn branch(&self, name: &str) -> Option<String> {
        let number = name.strip_prefix('w')?;
        if !self.isolated()
            || number.starts_with('0')
            || number.is_empty()
            || !number.bytes().all(|c| c.is_ascii_digit())
        {
            return None;
        }
        // UUIDv7 starts with a timestamp. Independent processes created within
        // the same minute can share every one of the old eight characters.
        Some(format!("polyact-{}/{name}", self.process_id))
    }

    // Use a stable owner for the entire process. Several threads can use the
    // same checkout, and two processes can share a branch-name prefix.
    fn owner(&self, name: &str) -> String {
        format!("polyact/{}/{name}", self.process_id)
    }

    fn existing(&self, name: &str) -> io::Result<Option<ManagedWorktree>> {
        self.existing_in(name, None)
    }

    fn registrations(&self) -> io::Result<Vec<Registration>> {
        let mut registrations = Vec::new();
        let mut seen = HashSet::new();
        for manager in std::iter::once(&self.manager).chain(self.legacy.iter()) {
            for tree in manager.list(&self.root).map_err(io::Error::other)? {
                if seen.insert(tree.root.clone()) {
                    let owner = manager.owner(&tree.root).map_err(io::Error::other)?;
                    registrations.push(Registration { tree, owner });
                }
            }
        }
        Ok(registrations)
    }

    fn existing_in(
        &self,
        name: &str,
        registrations: Option<&[Registration]>,
    ) -> io::Result<Option<ManagedWorktree>> {
        let branch = self.branch(name).ok_or_else(|| {
            io::Error::new(
                io::ErrorKind::InvalidInput,
                format!("invalid workspace {name:?}"),
            )
        })?;
        let owner = self.owner(name);
        let short = &self.process_id[..self.process_id.len().min(8)];
        let legacy = format!("polyact-{short}/{name}");
        let mut found = None;
        let fresh;
        let registrations = match registrations {
            Some(entries) => entries,
            None => {
                fresh = self.registrations()?;
                &fresh
            }
        };
        for Registration {
            tree,
            owner: actual,
        } in registrations
        {
            let owns = actual.as_deref() == Some(&owner);
            let current = tree.branch.as_deref() == Some(&branch);
            // A legacy short branch is ours only with the original full owner
            // record. Another process's short branch does not reserve our name.
            let previous = owns && tree.branch.as_deref() == Some(&legacy);
            if owns != (current || previous) || (owns && found.is_some()) {
                return Err(io::Error::other(format!(
                    "workspace {name} has a different owner or branch"
                )));
            }
            if owns {
                include::check_directory(&tree.root)?;
                include::check_directory(&tree.cwd)?;
                found = Some(tree.clone());
            }
        }
        Ok(found)
    }

    pub fn ensure(&self, name: &str) -> io::Result<PathBuf> {
        if name == MAIN {
            return Ok(self.root.clone());
        }
        let repository = self.repository.as_deref().ok_or_else(|| {
            io::Error::other("only the shared workspace is available without a Git commit")
        })?;
        if let Some(tree) = self.existing(name)? {
            // A previous initialization may have published some ignored files
            // before the next copy failed. The full owner and branch have
            // already been checked. Never refresh an ordinary reopened tree.
            if let Some(pending) = include::pending(&tree.root, &self.owner(name))? {
                let files = include::selected(repository)?;
                include::copy_files(repository, &tree.root, &files, true)?;
                fs::remove_file(pending)?;
            }
            return Ok(tree.cwd);
        }
        let branch = self
            .branch(name)
            .ok_or_else(|| io::Error::other("invalid workspace"))?;
        let reference = format!("refs/heads/{branch}");
        if git::query(repository, &["show-ref", "--verify", "--quiet", &reference])? {
            return Err(io::Error::new(
                io::ErrorKind::AlreadyExists,
                format!("refusing to reset existing branch {branch}"),
            ));
        }
        let files = include::selected(repository)?;
        let base = &self.manager.settings().root;
        fs::create_dir_all(base)?;
        include::check_directory(base)?;
        let tree = self
            .manager
            .create(&CreateWorktree {
                source_cwd: self.root.clone(),
                base: Some("HEAD".to_owned()),
            })
            .map_err(io::Error::other)?;

        // create() already checked out the precise revision without running
        // repository hooks or filters. Attach a fresh branch without re-checkout.
        let mut created = false;
        let setup = (|| -> io::Result<()> {
            git::run(
                &tree.root,
                &["branch", "--no-track", &branch, &tree.head_sha],
            )?;
            created = true;
            git::run(&tree.root, &["symbolic-ref", "HEAD", &reference])?;
            // Bind before the first ignored file, while a failed bind can
            // still roll back through the manager's ordinary clean-tree path.
            let owner = self.owner(name);
            let pending = (!files.is_empty())
                .then(|| include::begin(&tree.root, &owner))
                .transpose()?;
            self.manager
                .bind_thread(&tree.root, &owner)
                .map_err(io::Error::other)?;
            if let Some(pending) = pending {
                include::copy_files(repository, &tree.root, &files, false)?;
                fs::remove_file(pending)?;
            }
            Ok(())
        })();
        if let Err(error) = setup {
            // Never force a rollback over unexpected files or an existing branch.
            if self.manager.remove(&self.root, &tree.root).is_ok() && created {
                let _ = git::run(repository, &["branch", "-d", "--", &branch]);
            }
            return Err(io::Error::other(format!(
                "setting up {name} at {}: {error}",
                tree.root.display()
            )));
        }
        Ok(tree.cwd)
    }

    pub fn head(&self, name: &str) -> io::Result<Option<String>> {
        if !self.isolated() {
            return Ok(None);
        }
        if name == MAIN {
            return git::run(&self.root, &["rev-parse", "--verify", "HEAD^{commit}"]).map(Some);
        }
        Ok(self.existing(name)?.map(|tree| tree.head_sha))
    }

    #[cfg(test)]
    pub fn inspect(&self, name: &str) -> io::Result<Option<Inspection>> {
        self.inspect_in(name, None)
    }

    fn inspect_in(
        &self,
        name: &str,
        registrations: Option<&[Registration]>,
    ) -> io::Result<Option<Inspection>> {
        if name == MAIN {
            return Ok(self.head(MAIN)?.map(|head| Inspection {
                cwd: self.root.clone(),
                branch: None,
                head,
                unmerged: false,
            }));
        }
        let Some(tree) = self.existing_in(name, registrations)? else {
            return Ok(None);
        };
        let unmerged = self.integration(&tree)? == Integration::Pending;
        Ok(Some(Inspection {
            cwd: tree.cwd,
            branch: tree.branch,
            head: tree.head_sha,
            unmerged,
        }))
    }

    /// Use the same idle decision as cleanup. A single busy thread, pending
    /// verdict, queued question or background command keeps the workspace here.
    pub fn active(view: &View, idle: &[String]) -> Vec<String> {
        let idle: HashSet<_> = idle.iter().map(String::as_str).collect();
        view.threads
            .values()
            .map(|thread| thread.workspace.as_str())
            .filter(|name| *name != MAIN && !idle.contains(name))
            .collect::<BTreeSet<_>>()
            .into_iter()
            .map(str::to_owned)
            .collect()
    }

    /// Blocking, read-only probe for one scheduler wake. Never create a queued
    /// checkout, remove a directory or publish paths, filenames or Git stderr.
    #[cfg(test)]
    pub fn snapshot(&self, active: Vec<String>) -> Vec<String> {
        if !self.isolated() {
            return Vec::new();
        }
        self.refresh(active, Vec::new())
    }

    /// One scan covers every active and idle checkout. Only a clean
    /// candidate for removal requires a second live registration check.
    pub fn refresh(&self, active: Vec<String>, idle: Vec<String>) -> Vec<String> {
        if !self.isolated() {
            return vec!["No Git worktrees: all threads share main.".to_owned()];
        }
        let names: BTreeSet<_> = active.into_iter().filter(|name| name != MAIN).collect();
        if names.is_empty() && idle.is_empty() {
            return Vec::new();
        }
        let started = std::time::Instant::now();
        let registrations = self.registrations();
        tracing::debug!(
            elapsed_ms = started.elapsed().as_millis() as u64,
            active = names.len(),
            idle = idle.len(),
            "PolyAct workspace registration scan"
        );
        let mut notes: Vec<String> = names
            .into_iter()
            .map(|name| {
                if self.branch(&name).is_none() {
                    return "Workspace status unavailable: invalid workspace identifier."
                        .to_owned();
                }
                let status = match &registrations {
                    Ok(entries) => self.inspect_in(&name, Some(entries)),
                    Err(_) => return format!("Workspace {name}: status unavailable."),
                };
                match status {
                    Ok(Some(Inspection {
                        branch: Some(branch),
                        head,
                        unmerged,
                        ..
                    })) if matches!(head.len(), 40 | 64)
                        && head.bytes().all(|b| b.is_ascii_hexdigit()) =>
                    {
                        let changes = if unmerged {
                            "has unmerged changes"
                        } else {
                            "no unmerged changes"
                        };
                        format!(
                            "Workspace {name}: branch {branch}, HEAD {}, {changes}.",
                            &head[..12]
                        )
                    }
                    Ok(None) => format!("Workspace {name}: no registered checkout yet."),
                    Ok(Some(_)) | Err(_) => format!("Workspace {name}: status unavailable."),
                }
            })
            .collect();
        for name in idle {
            let result = match &registrations {
                Ok(entries) => self.inspect_idle(&name, entries),
                Err(_) => Err(io::Error::other("registration scan unavailable")),
            };
            match result {
                Ok(None) => {}
                Ok(Some(note)) => notes.push(note),
                Err(error) => {
                    notes.push(format!("Workspaces not in use: {name} (retained: {error})"))
                }
            }
        }
        notes
    }

    fn inspect_idle(&self, name: &str, entries: &[Registration]) -> io::Result<Option<String>> {
        let Some(tree) = self.existing_in(name, Some(entries))? else {
            return Ok(None);
        };
        if self.integration(&tree)? == Integration::Pending {
            let branch = tree
                .branch
                .as_deref()
                .ok_or_else(|| io::Error::other("detached workspace"))?;
            return Ok(Some(format!(
                "Workspaces not in use: {name} ({branch}, has unmerged changes)"
            )));
        }
        self.remove_if_merged(name)
    }

    fn integration(&self, tree: &ManagedWorktree) -> io::Result<Integration> {
        if git::dirty(&tree.root)? {
            return Ok(Integration::Pending);
        }
        if git::query(
            &self.root,
            &["merge-base", "--is-ancestor", &tree.head_sha, "HEAD"],
        )? {
            return Ok(Integration::Ancestor);
        }
        let branch = tree
            .branch
            .as_deref()
            .ok_or_else(|| io::Error::other("detached workspace"))?;
        if git::integrated(&self.root, branch, &tree.head_sha)? {
            return Ok(Integration::Squashed);
        }
        Ok(Integration::Pending)
    }

    /// Only consider workspaces that have been recorded in this process. A
    /// failed probe retains the checkout and is reported in the state table.
    #[cfg(test)]
    pub fn cleanup(
        &self,
        view: &View,
        background_threads: &HashSet<String>,
    ) -> io::Result<Vec<String>> {
        Ok(self.refresh(Vec::new(), Self::idle(view, background_threads)))
    }

    /// Retire hosts for these idle names before cleanup. New launches
    /// targeting those worktrees must acquire the checkout permit first.
    pub fn idle(view: &View, background_threads: &HashSet<String>) -> Vec<String> {
        let mut idle = BTreeSet::new();
        let mut in_use = HashSet::new();
        for thread in view
            .threads
            .values()
            .filter(|thread| thread.workspace != MAIN)
        {
            let name = thread.workspace.as_str();
            idle.insert(name);
            if background_threads.contains(&thread.id)
                || (!view.background.is_empty() && background_threads.is_empty())
                || thread.nodes.iter().any(|id| {
                    view.nodes.get(id).is_none_or(|node| {
                        matches!(
                            node.status,
                            Status::Running | Status::Queued | Status::Uncommitted
                        )
                    })
                })
                || view.steers.iter().any(|send| send.thread == thread.id)
                || view.pending.iter().any(|event| match event {
                    Event::Answer { thread: id, .. }
                    | Event::Failed { thread: id, .. }
                    | Event::CommandDone { thread: id, .. } => *id == thread.id,
                    Event::Abandoned { node, .. } => thread.nodes.contains(node),
                    _ => false,
                })
            {
                in_use.insert(name);
            }
        }
        idle.into_iter()
            .filter(|name| !in_use.contains(name))
            .map(String::from)
            .collect()
    }

    fn remove_if_merged(&self, name: &str) -> io::Result<Option<String>> {
        let Some(tree) = self.existing(name)? else {
            return Ok(None);
        };
        let branch = tree
            .branch
            .as_deref()
            .ok_or_else(|| io::Error::other("detached workspace"))?;
        let integration = self.integration(&tree)?;
        if integration == Integration::Pending {
            return Ok(Some(format!(
                "Workspaces not in use: {name} ({branch}, has unmerged changes)"
            )));
        }
        #[cfg(windows)]
        include::check_removal(&tree.root)?;
        let archive = if integration == Integration::Squashed {
            let archive = format!("polyact-archive/{branch}/{}", tree.head_sha);
            let reference = format!("refs/heads/{archive}");
            if git::query(&self.root, &["show-ref", "--verify", "--quiet", &reference])? {
                return Err(io::Error::other("workspace archive already exists"));
            }
            Some(archive)
        } else {
            None
        };
        // The manager verifies the checkout registration again and refuses
        // ignored files or new edits. Never force-remove a user's checkout.
        let manager = self
            .legacy
            .as_ref()
            .filter(|legacy| {
                dunce::canonicalize(&legacy.settings().root).is_ok_and(|pool| {
                    tree.root.parent().and_then(Path::parent) == Some(pool.as_path())
                })
            })
            .unwrap_or(&self.manager);
        manager
            .remove_owned(&tree, &self.owner(name))
            .map_err(io::Error::other)?;
        if let Some(archive) = archive {
            // The original commits are not reachable from main. Preserve them
            // under a fresh branch and free the workspace name for reuse.
            if git::run(&self.root, &["branch", "-m", "--", branch, &archive]).is_err() {
                return Ok(Some(format!(
                    "Workspace {name} reclaimed. Could not archive {branch}. Check the branch before reusing {name}."
                )));
            }
            return Ok(Some(format!(
                "Workspace {name} reclaimed. Original commits kept on {archive}."
            )));
        }
        git::run(&self.root, &["branch", "-d", "--", branch])?;
        Ok(None)
    }
}

#[cfg(test)]
mod tests;
