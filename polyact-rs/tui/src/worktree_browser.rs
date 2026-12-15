// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Local worktree discovery and explicit removal; ownership is not activity or exclusion.

use crate::app_event::AppEvent;
use crate::app_event_sender::AppEventSender;
use polyact_app_server_client::AppServerRequestHandle;
use polyact_app_server_protocol::ClientRequest;
use polyact_app_server_protocol::RequestId;
use polyact_app_server_protocol::ThreadReadParams;
use polyact_app_server_protocol::ThreadReadResponse;
use polyact_protocol::ThreadId;
use std::path::PathBuf;

#[derive(Clone, Debug)]
pub(crate) struct Request {
    pub id: uuid::Uuid,
    pub cwd: PathBuf,
    pub thread_id: Option<ThreadId>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Entry {
    pub root: PathBuf,
    pub cwd: PathBuf,
    pub owner: Owner,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct ThreadSummary {
    pub id: ThreadId,
    pub title: String,
    pub updated_at: i64,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Owner {
    None,
    Unknown,
    Process { id: ThreadId, workspace: String },
    Unavailable(ThreadId),
    Archived(ThreadSummary),
    Resumable(ThreadSummary),
}

impl Owner {
    fn decode(raw: Option<&str>) -> Self {
        let Some(raw) = raw else { return Self::None };
        if let Ok(id) = ThreadId::from_string(raw) {
            return Self::Unavailable(id);
        }
        if let Some((id, workspace)) = raw.strip_prefix("polyact/").and_then(|s| s.split_once('/'))
            && let Ok(id) = ThreadId::from_string(id)
            && let Some(number) = workspace.strip_prefix('w')
            && !number.is_empty()
            && !number.starts_with('0')
            && number.bytes().all(|byte| byte.is_ascii_digit())
        {
            return Self::Process {
                id,
                workspace: workspace.to_owned(),
            };
        }
        Self::Unknown
    }

    pub(crate) fn removal_blocker(&self) -> Option<&'static str> {
        match self {
            Self::Process { .. } => Some("This workspace is managed by its PolyAct process"),
            Self::Unknown => Some("Cannot verify the worktree owner"),
            Self::None | Self::Unavailable(_) | Self::Archived(_) | Self::Resumable(_) => None,
        }
    }
}

#[derive(Clone, Debug)]
pub(crate) enum Action {
    Resume(ThreadId),
    Copy(PathBuf),
    Remove(PathBuf),
}

pub(crate) fn fetch(
    request: Request,
    polyact_home: PathBuf,
    app_server: AppServerRequestHandle,
    tx: AppEventSender,
) {
    tokio::spawn(async move {
        let result = async {
            let mut entries = list(polyact_home.clone(), request.cwd.clone()).await?;
            let archive_root = polyact_home.join(polyact_rollout::ARCHIVED_SESSIONS_SUBDIR);
            for entry in &mut entries {
                let Owner::Unavailable(id) = entry.owner else {
                    continue;
                };
                let response = app_server
                    .request_typed::<ThreadReadResponse>(ClientRequest::ThreadRead {
                        request_id: RequestId::String(uuid::Uuid::new_v4().to_string()),
                        params: ThreadReadParams {
                            thread_id: id.to_string(),
                            include_turns: false,
                        },
                    })
                    .await;
                if let Ok(response) = response {
                    let thread = response.thread;
                    let Some(path) = thread.path.as_ref() else {
                        continue;
                    };
                    let Some(path) = polyact_rollout::existing_rollout_path(path).await else {
                        continue;
                    };
                    let archived = path.starts_with(&archive_root);
                    let title = thread
                        .name
                        .filter(|name| !name.trim().is_empty())
                        .unwrap_or_else(|| {
                            thread
                                .preview
                                .lines()
                                .next()
                                .filter(|preview| !preview.trim().is_empty())
                                .unwrap_or("Untitled conversation")
                                .to_string()
                        });
                    let title = if title.chars().count() > 80 {
                        format!("{}…", title.chars().take(79).collect::<String>())
                    } else {
                        title
                    };
                    let summary = ThreadSummary {
                        id,
                        title,
                        updated_at: thread.updated_at,
                    };
                    entry.owner = if archived {
                        Owner::Archived(summary)
                    } else {
                        Owner::Resumable(summary)
                    };
                }
            }
            anyhow::Ok(entries)
        }
        .await
        .map_err(|error| error.to_string());
        tx.send(AppEvent::ManagedWorktreesLoaded { request, result });
    });
}

pub(crate) async fn list(polyact_home: PathBuf, cwd: PathBuf) -> anyhow::Result<Vec<Entry>> {
    let host = crate::legacy_core::config::load_config_toml_with_layer_stack(
        &polyact_home,
        /*cwd*/ None,
        Vec::new(),
        polyact_config::ConfigLoadOptions::default(),
    )
    .await?;
    let settings = polyact_worktree::WorktreeSettings::for_cli(
        &polyact_home,
        host.config_toml.desktop.as_ref(),
    )?;
    // Closing the popup discards its result; an already-running blocking Git call still finishes.
    tokio::task::spawn_blocking(move || {
        let cwd = polyact_git_utils::get_git_repo_root(&cwd).unwrap_or(cwd);
        // Older P processes always used the default pool. Include only their
        // workspaces from there when the host has configured a different pool.
        let default = polyact_worktree::WorktreeSettings::for_cli(&polyact_home, None)?;
        let legacy = (settings.root != default.root).then_some(default);
        let mut entries = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for (index, pool) in std::iter::once(settings).chain(legacy).enumerate() {
            let manager = polyact_worktree::WorktreeManager::new(pool);
            for checkout in manager.list(&cwd)? {
                if !seen.insert(checkout.root.clone()) {
                    continue;
                }
                let owner = manager
                    .owner(&checkout.root)
                    .map_or(Owner::Unknown, |raw| Owner::decode(raw.as_deref()));
                if index == 0 || matches!(owner, Owner::Process { .. }) {
                    entries.push(Entry {
                        root: checkout.root,
                        cwd: checkout.cwd,
                        owner,
                    });
                }
            }
        }
        Ok(entries)
    })
    .await?
}

pub(crate) async fn remove(
    polyact_home: PathBuf,
    source_cwd: PathBuf,
    root: PathBuf,
) -> anyhow::Result<()> {
    let host = crate::legacy_core::config::load_config_toml_with_layer_stack(
        &polyact_home,
        /*cwd*/ None,
        Vec::new(),
        polyact_config::ConfigLoadOptions::default(),
    )
    .await?;
    let settings = polyact_worktree::WorktreeSettings::for_cli(
        &polyact_home,
        host.config_toml.desktop.as_ref(),
    )?;
    tokio::task::spawn_blocking(move || {
        let manager = polyact_worktree::WorktreeManager::new(settings);
        // A checkout can acquire an owner after the picker was opened.
        if let Some(reason) = Owner::decode(manager.owner(&root)?.as_deref()).removal_blocker() {
            anyhow::bail!("{reason}");
        }
        manager.remove(&source_cwd, &root)
    })
    .await?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn process_owner_is_distinct_from_an_unattached_or_native_checkout() {
        let id = ThreadId::from_string("00000000-0000-0000-0000-000000000002").unwrap();
        let owner = Owner::decode(Some(&format!("polyact/{id}/w12")));
        assert_eq!(
            owner,
            Owner::Process {
                id,
                workspace: "w12".into()
            }
        );
        assert!(owner.removal_blocker().is_some());
        for name in ["", "w", "w0", "w01", "w1/path", "w../"] {
            let invalid = Owner::decode(Some(&format!("polyact/{id}/{name}")));
            assert_eq!(invalid, Owner::Unknown);
            assert!(invalid.removal_blocker().is_some());
        }
        assert_eq!(Owner::decode(None), Owner::None);
        assert_eq!(Owner::decode(Some(&id.to_string())), Owner::Unavailable(id));
    }
}
