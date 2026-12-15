//! The process journal is the only source of PolyAct goals. The UI and the
//! driver share the same engine, including when /goal precedes any model turn.

use super::Role;
use super::engine::Engine;
use super::engine::now;
use super::state::Change;
use super::state::Goal;
use super::state::Settings;
use super::store::Metadata;
use super::store::Store;
use super::workspace::Workspaces;
use crate::PolyActThread;
use crate::TurnContext;
use crate::config::Config;
use crate::context::UserGoalUpdate;
use crate::session::session::Session;
use polyact_extension_api::ExtensionData;
use polyact_protocol::ThreadId;
use polyact_protocol::protocol::EventMsg;
use polyact_protocol::protocol::SessionSource;
use polyact_protocol::protocol::ThreadGoal;
use polyact_protocol::protocol::ThreadGoalStatus;
use polyact_protocol::protocol::ThreadGoalUpdatedEvent;
use polyact_protocol::protocol::validate_thread_goal_objective;
use polyact_worktree::WorktreeSettings;
use std::io;
use std::path::Path;
use std::path::PathBuf;
use std::sync::Arc;
use tempfile::TempDir;
use tokio::sync::Mutex;
use tokio::sync::OnceCell;

#[cfg(test)]
mod tests;

#[derive(Default)]
struct Owner {
    opened: OnceCell<Opened>,
    published: std::sync::Mutex<Option<ThreadGoal>>,
}

struct Opened {
    engine: Arc<Mutex<Engine>>,
    // Keep ephemeral process state alive only for this root session.
    _temporary: Option<TempDir>,
}

pub(super) fn directory(home: &Path, id: ThreadId) -> PathBuf {
    home.join("processes").join(id.to_string())
}

pub fn stored(home: &Path, id: ThreadId) -> bool {
    directory(home, id).join("journal.lock").is_file()
}

/// An unloaded process has no live engine. Use the normal exclusive journal
/// replay (including interrupted-node recovery) and never open the native DB.
pub async fn stored_goal(home: &Path, id: ThreadId) -> io::Result<Option<ThreadGoal>> {
    let dir = directory(home, id);
    tokio::task::spawn_blocking(move || {
        let store = Store::open_existing(&dir, &id.to_string())?;
        snapshot(&store, id)
    })
    .await
    .map_err(io::Error::other)?
}

/// Only creation consults the current default. Resuming a native session
/// without a process journal must never convert it into a new process.
pub(crate) fn mark_owner(
    store: &ExtensionData,
    source: &SessionSource,
    config: &Config,
    id: ThreadId,
    creating: bool,
) {
    if store.get::<Role>().is_none()
        && matches!(
            source,
            SessionSource::Cli | SessionSource::Exec | SessionSource::VSCode
        )
        && if creating {
            config.scheduler
        } else {
            stored(config.polyact_home.as_path(), id)
        }
    {
        store.get_or_init(Owner::default);
    }
}

/// The native goal extension must neither enroll nor auto-continue these
/// conversations. The scheduler has its own process-scoped tool handlers.
pub fn uses_process_runtime(store: &ExtensionData) -> bool {
    store.get::<Owner>().is_some() || store.get::<Role>().is_some()
}

pub(crate) fn is_owner(session: &Session) -> bool {
    session
        .services
        .thread_extension_data
        .get::<Owner>()
        .is_some()
}

fn owner(session: &Session) -> io::Result<Arc<Owner>> {
    session
        .services
        .thread_extension_data
        .get::<Owner>()
        .ok_or_else(|| invalid("not a PolyAct process"))
}

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

fn open_with_pool(
    home: &Path,
    id: ThreadId,
    cwd: PathBuf,
    ephemeral: bool,
    settings: Settings,
    pool: WorktreeSettings,
) -> io::Result<Opened> {
    let temporary = if ephemeral {
        Some(
            tempfile::Builder::new()
                .prefix("polyact-process-")
                .tempdir()?,
        )
    } else {
        None
    };
    let dir = temporary
        .as_ref()
        .map_or_else(|| directory(home, id), |temp| temp.path().to_path_buf());
    let store = Store::open(
        &dir,
        Metadata {
            id: id.to_string(),
            cwd,
            started_ms: now(),
        },
    )?;
    let workspaces = Workspaces::new(&store.meta.cwd, &store.meta.id, home)?.with_pool(pool);
    Ok(Opened {
        engine: Arc::new(Mutex::new(Engine::new(store, workspaces, settings))),
        _temporary: temporary,
    })
}

pub(super) fn loaded_engine(parent: &Session) -> Option<Arc<Mutex<Engine>>> {
    let owner = owner(parent).ok()?;
    owner.opened.get().map(|opened| Arc::clone(&opened.engine))
}

pub(super) async fn engine(
    parent: &Arc<Session>,
    settings: Settings,
) -> io::Result<Arc<Mutex<Engine>>> {
    let owner = owner(parent)?;
    let opened = owner
        .opened
        .get_or_try_init(|| async {
            let config = parent.get_config().await;
            let id = parent.thread_id();
            // Use the same host-only configuration as /worktrees. A project
            // config may not redirect where another checkout gets created.
            let home = config.polyact_home.as_path();
            let host = crate::config::load_config_toml_with_layer_stack(
                home,
                /*cwd*/ None,
                Vec::new(),
                polyact_config::ConfigLoadOptions::default(),
            )
            .await?;
            let pool = WorktreeSettings::for_cli(home, host.config_toml.desktop.as_ref())
                .map_err(io::Error::other)?;
            tokio::task::spawn_blocking(move || {
                open_with_pool(
                    config.polyact_home.as_path(),
                    id,
                    config.cwd.to_path_buf(),
                    config.ephemeral,
                    settings,
                    pool,
                )
            })
            .await
            .map_err(io::Error::other)?
        })
        .await?;
    Ok(Arc::clone(&opened.engine))
}

fn status_name(status: ThreadGoalStatus) -> &'static str {
    match status {
        ThreadGoalStatus::Active => "active",
        ThreadGoalStatus::Paused => "paused",
        ThreadGoalStatus::Blocked => "blocked",
        ThreadGoalStatus::UsageLimited => "usage_limited",
        ThreadGoalStatus::BudgetLimited => "budget_limited",
        ThreadGoalStatus::Complete => "complete",
    }
}

pub(super) fn status_of(status: &str) -> io::Result<ThreadGoalStatus> {
    match status {
        "active" => Ok(ThreadGoalStatus::Active),
        "paused" => Ok(ThreadGoalStatus::Paused),
        "blocked" => Ok(ThreadGoalStatus::Blocked),
        "usage_limited" => Ok(ThreadGoalStatus::UsageLimited),
        "budget_limited" => Ok(ThreadGoalStatus::BudgetLimited),
        "complete" => Ok(ThreadGoalStatus::Complete),
        _ => Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "invalid process goal status",
        )),
    }
}

fn snapshot(store: &Store, id: ThreadId) -> io::Result<Option<ThreadGoal>> {
    let Some(goal) = &store.view.goal else {
        return Ok(None);
    };
    let used = store
        .view
        .total_tokens
        .saturating_sub(goal.started_at_tokens);
    let created = if goal.created_at == 0 {
        store.meta.started_ms / 1000
    } else {
        goal.created_at
    };
    Ok(Some(ThreadGoal {
        thread_id: id,
        objective: goal.objective.clone(),
        status: status_of(&goal.status)?,
        token_budget: goal
            .token_budget
            .map(|n| i64::try_from(n).unwrap_or(i64::MAX)),
        tokens_used: i64::try_from(used).unwrap_or(i64::MAX),
        time_used_seconds: 0, // No independent wall-clock accounting for process goals.
        created_at: created,
        updated_at: goal.updated_at.max(created),
    }))
}

pub(super) fn update(
    existing: Option<&Goal>,
    total_tokens: u64,
    objective: Option<&str>,
    status: Option<ThreadGoalStatus>,
    budget: Option<Option<i64>>,
    maximum: Option<i64>,
    timestamp: i64,
) -> io::Result<Goal> {
    let objective = objective.map(str::trim);
    if let Some(text) = objective {
        validate_thread_goal_objective(text).map_err(invalid)?;
    }
    let objective = objective
        .or_else(|| existing.map(|goal| goal.objective.as_str()))
        .ok_or_else(|| invalid("cannot update goal: no goal exists"))?;
    let old_budget = existing
        .and_then(|goal| goal.token_budget)
        .map(i64::try_from)
        .transpose()
        .map_err(|_| invalid("goal token budget is too large"))?;
    // Omission preserves the budget. Explicit null restores the managed cap,
    // or removes the limit if the administrator did not set one.
    let prior = existing.map(|goal| status_of(&goal.status)).transpose()?;
    let mut status = status.or(prior).unwrap_or(ThreadGoalStatus::Active);
    let editing_budget = budget.is_some();
    let budget = budget.unwrap_or(old_budget).or(maximum);
    if budget.is_some_and(|n| n <= 0) {
        return Err(invalid("goal budgets must be positive when provided"));
    }
    if let (Some(value), Some(max)) = (budget, maximum)
        && value > max
        && (status == ThreadGoalStatus::Active || editing_budget)
    {
        return Err(invalid(format!(
            "goal token budget {value} exceeds the maximum allowed goal token budget of {max}"
        )));
    }
    let started = existing.map_or(total_tokens, |g| g.started_at_tokens);
    let token_budget = budget.map(|value| value as u64);
    if prior == Some(ThreadGoalStatus::BudgetLimited)
        && matches!(status, ThreadGoalStatus::Paused | ThreadGoalStatus::Blocked)
    {
        status = ThreadGoalStatus::BudgetLimited;
    }
    let mut goal = Goal {
        created_at: existing.map_or(timestamp, |g| g.created_at),
        updated_at: timestamp,
        objective: objective.to_owned(),
        status: status_name(status).to_string(),
        token_budget,
        started_at_tokens: started,
    };
    goal.enforce_budget(total_tokens);
    Ok(goal)
}

impl Owner {
    fn remember(&self, goal: Option<ThreadGoal>) -> bool {
        let mut last = self
            .published
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner);
        if *last == goal {
            return false;
        }
        *last = goal;
        true
    }
}

impl PolyActThread {
    pub fn owns_process_goal(&self) -> bool {
        is_owner(&self.session)
    }

    pub(super) async fn goal_engine(&self) -> io::Result<Arc<Mutex<Engine>>> {
        let config = self.config().await;
        engine(
            &self.session,
            Settings {
                model: config.model.clone().unwrap_or_default(),
                effort: config
                    .model_reasoning_effort
                    .as_ref()
                    .map(|v| v.to_string()),
                window: config.model_context_window.unwrap_or(128_000).max(1) as usize,
            },
        )
        .await
    }

    pub async fn process_goal(&self) -> io::Result<Option<ThreadGoal>> {
        let engine = self.goal_engine().await?;
        let engine = engine.lock().await;
        snapshot(&engine.store, self.session.thread_id())
    }

    pub async fn set_process_goal(
        &self,
        objective: Option<&str>,
        status: Option<ThreadGoalStatus>,
        token_budget: Option<Option<i64>>,
        from_user: bool,
    ) -> io::Result<ThreadGoal> {
        let config = self.config().await;
        let engine = self.goal_engine().await?;
        let mut engine = engine.lock_owned().await;
        let goal = update(
            engine.store.view.goal.as_ref(),
            engine.store.view.total_tokens,
            objective,
            status,
            token_budget,
            config.max_goal_token_budget,
            now() / 1000,
        )?;
        // Preserve the original provenance boundary. The journal serializes
        // this update with commits from a concurrent scheduler wake.
        if from_user && (objective.is_some() || status.is_some()) {
            self.session
                .record_user_goal_update(UserGoalUpdate::Set {
                    objective: objective.map(|text| text.trim().to_owned()),
                    status,
                })
                .await?;
        }
        engine.store.record(Change::Goal { goal: Some(goal) })?;
        let updated = snapshot(&engine.store, self.session.thread_id())?
            .ok_or_else(|| io::Error::other("missing committed process goal"))?;
        owner(&self.session)?.remember(Some(updated.clone()));
        engine.changed.notify_one();
        Ok(updated)
    }

    pub async fn clear_process_goal(&self, from_user: bool) -> io::Result<bool> {
        let engine = self.goal_engine().await?;
        let mut engine = engine.lock_owned().await;
        if engine.store.view.goal.is_none() {
            // A scheduler can be preparing create_goal before the first goal
            // becomes visible. An explicit clear also supersedes that edit.
            if engine.awake.is_some() {
                engine.store.record(Change::Goal { goal: None })?;
            }
            return Ok(false);
        }
        if from_user {
            self.session
                .record_user_goal_update(UserGoalUpdate::Clear)
                .await?;
        }
        engine.store.record(Change::Goal { goal: None })?;
        owner(&self.session)?.remember(None);
        engine.changed.notify_one();
        Ok(true)
    }

    /// Invoke only after the API update and its notification have been sent.
    pub async fn continue_process_goal_if_idle(&self) {
        if self.owns_process_goal() {
            super::wake_if_idle(&self.session).await;
        }
    }
}

/// The driver calls this after a committed wake, usage update or interruption,
/// without holding the engine mutex. Never announce a staged scheduler change.
pub(super) async fn notify(parent: &Arc<Session>, turn: &TurnContext, engine: &Arc<Mutex<Engine>>) {
    let Ok(owner) = owner(parent) else { return };
    let goal = {
        let engine = engine.lock().await;
        match snapshot(&engine.store, parent.thread_id()) {
            Ok(Some(goal)) if owner.remember(Some(goal.clone())) => goal,
            Ok(_) => return,
            Err(err) => {
                tracing::warn!(%err,"could not project committed process goal");
                return;
            }
        }
    };
    parent
        .send_event(
            turn,
            EventMsg::ThreadGoalUpdated(ThreadGoalUpdatedEvent {
                thread_id: parent.thread_id(),
                turn_id: Some(turn.sub_id.clone()),
                goal,
            }),
        )
        .await;
}
