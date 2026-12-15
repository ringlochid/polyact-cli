//! Drive P from one ordinary host turn. Each private native session has exactly
//! one event consumer. Its TurnComplete releases a worker slot, never the host.
use super::approvals;
use super::background;
use super::control::controls;
use super::engine::{Engine, Role, now};
use super::goals;
use super::state::{Change, Event, Settings, Status};
use super::workspace::Workspaces;
use crate::session::TurnInput;
use crate::session::session::Session;
use crate::session::turn::run_hooks_and_record_input_entries;
use crate::session::turn_context::TurnContext;
use crate::{
    NewThread, PromptCacheKey, StartIfIdleSubmission, StartThreadOptions, ThreadManager,
    TurnInputRequest,
};
use futures::future::BoxFuture;
use futures::stream::{FuturesUnordered, StreamExt};
use polyact_protocol::error::{PolyActErr, Result as NativeResult};
use polyact_protocol::models::ContentItem;
use polyact_protocol::protocol::{EventMsg, Op};
use polyact_protocol::user_input::UserInput;
use polyact_thread_store::PersistContext;
use polyact_user_input::ResolvedUserInput;
use polyact_utils_absolute_path::AbsolutePathBuf;
use polyact_utils_path::replace_path_and_deduplicate;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::time::{Duration, Instant};
use tokio::sync::{Mutex, OnceCell};
use tokio::task::JoinSet;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
struct Owner(OnceCell<Mutex<Process>>);

/// The host task may be forcibly dropped while awaiting a child or a write.
/// Keep the cleanup obligation in the owner, outside the task future. A late
/// abort callback must never stop the next turn that acquired the same owner.
#[derive(Default)]
struct Drive {
    settled: CancellationToken,
}

#[cfg(test)]
#[path = "control/interrupt_tests.rs"]
mod interrupt_tests;

struct Process {
    engine: Arc<Mutex<Engine>>,
    workers: HashMap<String, Arc<NewThread>>,
    drive_owner: Option<Arc<Drive>>,
    scheduler: Option<Arc<NewThread>>,
    stopping: Vec<(String, String)>,
    display: super::display::Display,
    refresh: Option<WorkspaceJob>,
    refresh_revision: u64,
    #[cfg(windows)]
    output_access: Arc<OnceCell<()>>,
}

/// Startup futures own only their inputs. They are polled by the driver
/// alongside the inbox, not detached tasks that could outlive their turn.
#[derive(Clone)]
struct SessionFactory {
    engine: Arc<Mutex<Engine>>,
    #[cfg(windows)]
    output_access: Arc<OnceCell<()>>,
}

struct Started {
    thread: String,
    node: String,
    token: CancellationToken,
    result: NativeResult<Arc<NewThread>>,
}

/// Waiting on another checkout can be cancelled. Once Git starts, the
/// blocking closure keeps the permit until it has safely finished or rolled
/// back. Dropping the outer future never allows a second writer through.
async fn checkout_job<T: Send + 'static>(
    ws: &Workspaces,
    cancel: &CancellationToken,
    run: impl FnOnce(Workspaces) -> std::io::Result<T> + Send + 'static,
) -> NativeResult<T> {
    let permit = tokio::select! {
        biased;
        _ = cancel.cancelled() => return Err(PolyActErr::TurnAborted),
        permit = Arc::clone(&ws.checkout).lock_owned() => permit,
    };
    let ws = ws.clone();
    let task = tokio::task::spawn_blocking(move || {
        let _permit = permit;
        run(ws)
    });
    tokio::select! {
        biased;
        _ = cancel.cancelled() => Err(PolyActErr::TurnAborted),
        result = task => Ok(result.map_err(fail)??),
    }
}

type WorkspaceJob = tokio::task::JoinHandle<NativeResult<Vec<String>>>;

async fn refresh_notes(job_slot: &mut Option<WorkspaceJob>, user: bool) -> Vec<String> {
    let mut notes = vec!["Workspace status pending. Merge state has not been verified.".to_owned()];
    if let Some(job) = job_slot {
        // A quick probe can inform the current verdict. Delayed results
        // are explicitly historical and never authorize a later removal.
        if user && !job.is_finished() {
            return notes;
        }
        if let Ok(result) = tokio::time::timeout(Duration::from_millis(100), job).await {
            *job_slot = None;
            match result {
                Ok(Ok(mut previous)) => {
                    previous.insert(
                        0,
                        "Last workspace check (files may have changed since):".into(),
                    );
                    notes = previous;
                }
                _ => notes = vec!["Workspace check failed. Merge state is unknown.".into()],
            }
        }
    }

    notes
}

fn publish_workspace_notes(view: &mut super::state::View, revision: u64, notes: Vec<String>) {
    view.workspace_notes = if revision == view.workspace_revision {
        notes
    } else {
        vec!["Workspace status pending. Merge state has not been verified.".to_owned()]
    };
}

impl SessionFactory {
    /// The elevated worker has its own Windows account. Only the text files
    /// named by this process's output placeholders need a read grant. Never
    /// give it the parent journal, other sessions, or the login directory.
    #[cfg(windows)]
    async fn prepare_output_access(&self, config: &crate::config::Config) -> NativeResult<()> {
        use crate::windows_sandbox::WindowsSandboxLevelExt;
        use polyact_protocol::config_types::WindowsSandboxLevel;

        if !matches!(
            WindowsSandboxLevel::from_config(config),
            WindowsSandboxLevel::Elevated
        ) {
            return Ok(());
        }
        let outputs = self.engine.lock().await.store.dir.join("outputs");
        let policy = config.permissions.file_system_sandbox_policy();
        if !policy.can_read_local_path_with_cwd(&outputs, config.cwd.as_path()) {
            return Ok(());
        }
        self.output_access
            .get_or_try_init(|| async {
                let permissions = config.permissions.permission_profile().clone();
                let roots = config.workspace_roots.clone();
                let cwd = config.cwd.clone();
                let home = config.polyact_home.clone();
                tokio::task::spawn_blocking(move || {
                    super::journal::prepare_directory(&outputs, true)?;
                    crate::grant_read_root_non_elevated(
                        &permissions,
                        &roots,
                        cwd.as_path(),
                        &HashMap::new(),
                        home.as_path(),
                        &outputs,
                    )?;
                    Ok::<_, anyhow::Error>(())
                })
                .await
                .map_err(fail)?
                .map_err(fail)
            })
            .await?;
        Ok(())
    }
    async fn session(
        &self,
        host: &Host,
        worker: Option<&str>,
        workspace: &str,
        cancel: &CancellationToken,
    ) -> NativeResult<Arc<NewThread>> {
        let mut config = host.turn.config.as_ref().clone();
        let memory = super::MemoryAccess::for_role(&config, worker.is_none());
        config.ephemeral = true;
        config.scheduler = false;
        config.update_plan_enabled = true;
        let selected = {
            let e = self.engine.lock().await;
            e.admitted(worker)?.clone()
        };
        config.model = Some(selected.model.clone());
        config.model_reasoning_effort = selected.effort.as_deref().and_then(|v| v.parse().ok());
        if worker.is_none() {
            // The entire answer (including text preceding calls) defines
            // whether this wake has written an intent and may dispatch.
            config.response_process_mode =
                polyact_config::config_toml::ResponseProcessMode::AfterCompleteResponse;
        }
        let ws = self.engine.lock().await.workspaces.clone();
        let started = Instant::now();
        let cwd = if workspace == "main" {
            ws.ensure(workspace)?
        } else {
            let location = workspace.to_string();
            let lifetime = Arc::clone(&self.engine);
            checkout_job(&ws, cancel, move |store| {
                // Keep the process writer lease through a non-cancellable
                // checkout, even if its requesting owner was interrupted.
                let _lifetime = lifetime;
                store.ensure(&location)
            })
            .await?
        };
        tracing::debug!(
            workspace,
            elapsed_ms = started.elapsed().as_millis() as u64,
            "PolyAct workspace ready"
        );
        relocate(&mut config, AbsolutePathBuf::from_absolute_path(cwd)?);
        #[cfg(windows)]
        if worker.is_some() {
            self.prepare_output_access(&config).await?;
        }
        let role = Role {
            engine: Arc::clone(&self.engine),
            thread: worker.map(str::to_string),
        };
        let mut options = StartThreadOptions::new(config);
        options.prompt_cache_key = PromptCacheKey::Custom(format!(
            "{}:{}",
            host.sess.thread_id(),
            if worker.is_some() {
                "worker"
            } else {
                "scheduler"
            }
        ));
        options.request_country = host.turn.request_country().clone();
        options.session_source = Some(host.turn.session_source.clone());
        options
            .thread_extension_init
            .insert(crate::compact::AutoCompactionDisabled);
        options.thread_extension_init.insert(role);
        options.thread_extension_init.insert(memory);
        if worker.is_some() {
            super::approvals::attach_cache(&host.sess, &mut options.thread_extension_init);
        }
        options
            .thread_extension_init
            .insert(crate::client::ProcessPrefix(host.sess.thread_id()));
        if cancel.is_cancelled() {
            return Err(PolyActErr::TurnAborted);
        }
        let native_start = Instant::now();
        let handle = host.manager.start_thread(options).await?;
        tracing::debug!(
            workspace,
            elapsed_ms = native_start.elapsed().as_millis() as u64,
            "PolyAct native session ready"
        );
        Ok(Arc::new(handle))
    }
}

fn settings(turn: &TurnContext) -> Settings {
    Settings {
        model: turn.capture_current_model_info().slug.clone(),
        effort: turn.effective_reasoning_effort().map(|v| v.to_string()),
        window: turn.model_context_window().unwrap_or(128_000).max(1) as usize,
    }
}

fn fail(err: impl std::fmt::Display) -> PolyActErr {
    PolyActErr::Fatal(format!("PolyAct process: {err}"))
}

// Use the same symbolic-root relocation as a native cwd change. Changing
// only config.cwd leaves the isolated checkout read-only and grants the
// worker the original project's write scope. Never widen the profile.
fn relocate(config: &mut crate::config::Config, cwd: AbsolutePathBuf) {
    config.workspace_roots = replace_path_and_deduplicate(
        std::mem::take(&mut config.workspace_roots),
        config.cwd.as_path(),
        cwd.clone(),
    );
    config
        .permissions
        .set_workspace_roots(config.workspace_roots.clone());
    config.cwd = cwd;
}

#[cfg(test)]
#[tokio::test]
async fn worktree_changes_only_the_native_project_root() {
    use polyact_protocol::models::PermissionProfile;
    use polyact_protocol::permissions::NetworkSandboxPolicy;
    use pretty_assertions::assert_eq;

    let dir = tempfile::tempdir().unwrap();
    let base = AbsolutePathBuf::from_absolute_path(dir.path().canonicalize().unwrap()).unwrap();
    let main = base.join("main");
    let isolated = base.join("w1");
    let extra = base.join("additional");
    for root in [&main, &isolated, &extra] {
        std::fs::create_dir(root.as_path()).unwrap();
    }
    std::fs::create_dir(isolated.join(".git")).unwrap();
    let mut config = crate::config::test_config().await;
    config.cwd = main.clone();
    config.workspace_roots = vec![main.clone(), extra.clone()];
    config
        .permissions
        .set_permission_profile(PermissionProfile::workspace_write_with(
            &[],
            NetworkSandboxPolicy::Restricted,
            true,
            true,
        ))
        .unwrap();
    relocate(&mut config, isolated.clone());
    assert_eq!(config.workspace_roots, [isolated.clone(), extra.clone()]);
    assert_eq!(
        config.permissions.workspace_roots(),
        &config.workspace_roots
    );
    let policy = config.permissions.file_system_sandbox_policy();
    let writable =
        |p: &AbsolutePathBuf| policy.can_write_local_path_with_cwd(p.as_path(), isolated.as_path());
    assert!(writable(&isolated.join("result.txt")));
    assert!(writable(&extra.join("test.txt")));
    assert!(!writable(&main.join("result.txt")));
    assert!(!writable(&isolated.join(".git/config")));
    config
        .permissions
        .set_permission_profile(PermissionProfile::read_only())
        .unwrap();
    relocate(&mut config, main.clone());
    assert!(
        !config
            .permissions
            .file_system_sandbox_policy()
            .can_write_local_path_with_cwd(main.join("result.txt").as_path(), main.as_path())
    );
}

fn refresh_roles(state: &mut Engine, effective: Settings) {
    state.settings = state
        .store
        .view
        .scheduler_settings
        .as_ref()
        .unwrap_or(&effective)
        .bounded_for_model();
    state.thread_settings = state
        .store
        .view
        .worker_settings
        .as_ref()
        .unwrap_or(&effective)
        .bounded_for_model();
}

impl Process {
    async fn open(sess: &Arc<Session>, turn: &TurnContext) -> NativeResult<Mutex<Self>> {
        let engine = goals::engine(sess, settings(turn)).await?;
        Ok(Mutex::new(Self {
            engine,
            workers: HashMap::new(),
            drive_owner: None,
            scheduler: None,
            stopping: Vec::new(),
            display: Default::default(),
            refresh: None,
            refresh_revision: 0,
            #[cfg(windows)]
            output_access: Arc::new(OnceCell::new()),
        }))
    }

    async fn on_input(&self, input: &TurnInput) -> NativeResult<()> {
        // Steers can arrive after initial turn validation.
        super::validate_owner_input(input)?;
        let TurnInput::UserInput { content, .. } = input else {
            return Ok(());
        };
        let text = content
            .iter()
            .filter_map(|item| match item {
                ResolvedUserInput::Text { text, .. } => Some(text.clone()),
                ResolvedUserInput::Skill { name, .. } => Some(format!("${name}")),
                ResolvedUserInput::Mention { name, .. } => Some(format!("@{name}")),
                _ => None,
            })
            .collect::<Vec<_>>()
            .join("\n");
        let images = if content.iter().any(ResolvedUserInput::is_image) {
            let captured: Vec<_> = content
                .iter()
                .filter(|item| item.is_image())
                .cloned()
                .collect();
            tokio::task::spawn_blocking(move || {
                let (input, _) = ResolvedUserInput::into_message(
                    &captured,
                    polyact_user_input::LocalImagePreparation::Process,
                );
                let polyact_protocol::models::ResponseInputItem::Message { content, .. } = input
                else {
                    return Vec::new();
                };
                content
                    .into_iter()
                    .filter(|item| matches!(item, ContentItem::InputImage { .. }))
                    .collect::<Vec<_>>()
            })
            .await
            .map_err(fail)?
        } else {
            Vec::new()
        };
        if images.len() != content.iter().filter(|item| item.is_image()).count() {
            return Err(PolyActErr::InvalidRequest(
                "Could not load one or more attached images.".into(),
            ));
        }
        let mut state = self.engine.lock().await;
        if !images.is_empty() {
            state.store.record(Change::UserImages { text, images })?;
        } else if text == "/abandon" {
            return Err(PolyActErr::InvalidRequest(
                "Usage: /abandon #N <reason>".into(),
            ));
        } else if let Some(args) = text.strip_prefix("/abandon ") {
            let (node, reason) = args
                .trim()
                .split_once(char::is_whitespace)
                .unwrap_or((args, ""));
            let change = state
                .store
                .view
                .abandoned_change(node, reason)
                .map_err(PolyActErr::InvalidRequest)?;
            state.store.record(change)?;
        } else if !text.is_empty() {
            state.store.input(text)?;
        }
        Ok(())
    }

    async fn accept_inputs(&self, host: &Host) -> NativeResult<()> {
        let turn = &host.turn;
        for input in crate::hook_runtime::take_process_inputs(turn) {
            // A malformed local command may share a batch with valid steers.
            // Reject just that command rather than dropping other user input.
            if let Err(err) = self.on_input(&input).await {
                if let polyact_protocol::error::PolyActErrorDetails::InvalidRequest(message) =
                    err.details()
                {
                    host.sess
                        .send_event(
                            turn,
                            EventMsg::Warning(polyact_protocol::protocol::WarningEvent {
                                message: message.clone(),
                            }),
                        )
                        .await;
                } else {
                    return Err(err);
                }
            }
        }
        for text in crate::hook_runtime::take_process_notices(turn) {
            self.engine.lock().await.store.record(Change::Input {
                event: Event::Notice { text },
            })?;
        }
        Ok(())
    }

    /// Git can run hundreds of child processes on a large checkout pool.
    /// A follow-up must be able to start a wake before those probes finish.
    async fn refresh_workspaces(
        &mut self,
        host: &Host,
        busy: &HashSet<String>,
        starting: bool,
    ) -> NativeResult<()> {
        let mut owners = background::owners(&host.sess);
        owners.extend(busy.iter().cloned());
        let (ws, idle, active, release, user, revision) = {
            let state = self.engine.lock().await;
            let v = &state.store.view;
            if v.pending.is_empty() {
                return Ok(());
            }
            let idle = Workspaces::idle(v, &owners);
            let active = Workspaces::active(v, &idle);
            let release = v
                .threads
                .values()
                .filter(|thread| idle.contains(&thread.workspace))
                .map(|thread| thread.id.clone())
                .collect::<Vec<_>>();
            let user = v.pending.iter().any(|e| matches!(e, Event::User { .. }));
            (
                state.workspaces.clone(),
                idle,
                active,
                release,
                user,
                v.workspace_revision,
            )
        };
        if active.is_empty() && idle.is_empty() {
            if !ws.isolated() {
                self.engine.lock().await.store.view.workspace_notes =
                    vec!["No Git worktrees: all threads share main.".to_owned()];
            }
            return Ok(());
        }
        if self.refresh_revision != revision {
            // Detaching the obsolete check never drops its owned checkout
            // permit. A new probe starts only when that lock is available.
            self.refresh = None;
            self.refresh_revision = revision;
        }
        if self.refresh.is_none() && !starting {
            // Take the permit *before* retiring native hosts. A checkout
            // assigned during maintenance must reopen only after cleanup.
            if let Ok(permit) = Arc::clone(&ws.checkout).try_lock_owned() {
                let retired = release
                    .into_iter()
                    .filter_map(|id| self.workers.remove(&id))
                    .collect::<Vec<_>>();
                let owner = host.clone();
                let lifetime = Arc::clone(&self.engine);
                self.refresh = Some(tokio::spawn(async move {
                    let started = Instant::now();
                    for worker in retired {
                        owner.stop(worker).await;
                    }
                    let notes = tokio::task::spawn_blocking(move || {
                        let _permit = permit;
                        let _lifetime = lifetime;
                        ws.refresh(active, idle)
                    })
                    .await
                    .map_err(fail)?;
                    tracing::debug!(
                        elapsed_ms = started.elapsed().as_millis() as u64,
                        "PolyAct workspace refresh complete"
                    );
                    Ok(notes)
                }));
            }
        }
        let notes = refresh_notes(&mut self.refresh, user).await;
        let mut engine = self.engine.lock().await;
        publish_workspace_notes(&mut engine.store.view, revision, notes);
        Ok(())
    }

    fn release_drive(&mut self) {
        if let Some(drive) = self.drive_owner.take() {
            drive.settled.cancel();
        }
    }

    /// Settle the durable state before any potentially slow native teardown.
    /// Retain outstanding child IDs across cancellation of this future itself.
    async fn interrupt(
        &mut self,
        session: &Arc<Session>,
        turn: &Arc<TurnContext>,
    ) -> NativeResult<()> {
        let controls = controls(session);
        {
            let mut engine = self.engine.lock().await;
            if self.stopping.is_empty() {
                self.stopping = engine
                    .store
                    .view
                    .nodes
                    .values()
                    .filter(|node| node.status == Status::Running)
                    .map(|node| (node.thread.clone(), node.id.clone()))
                    .collect();
            }
            for (_, node) in &self.stopping {
                background::mark_interrupted(session, node);
            }
            settle_interrupted(&mut engine)?;
            controls.acknowledge();
        }
        // The owner lock prevents reuse until every old callback has drained.
        // Stop workers concurrently, and never shut down their earlier services.
        let mut drains = Vec::with_capacity(self.stopping.len());
        for (thread, node) in &self.stopping {
            let worker = self.workers.get(thread);
            let controls = &controls;
            drains.push(async move {
                controls.complete(thread, node).await;
                let drain = async {
                    if let Some(worker) = worker {
                        worker.thread.io.interrupt_process_worker().await;
                    }
                };
                tokio::join!(drain, background::stop_node(session, node));
            });
        }
        futures::future::join_all(drains).await;
        if let Some(current) = &self.scheduler {
            let _ = current.thread.shutdown_and_wait().await;
            session
                .services
                .local_agent_runtime
                .process_manager()?
                .remove_thread_if_matches(&current.thread_id, &current.thread)
                .await;
            self.scheduler = None;
        }
        self.stopping.clear();
        let snapshots = {
            let engine = self.engine.lock().await;
            self.display.changes(&engine)
        };
        for node in snapshots {
            session
                .send_event(turn, EventMsg::PolyActNodeUpdated(node))
                .await;
        }
        goals::notify(session, turn, &self.engine).await;
        self.release_drive();
        Ok(())
    }

    async fn consume_input(&self, host: &Host) -> NativeResult<()> {
        let queue = &host.sess.input_queue;
        if !queue.has_pending_input(&host.sess.active_turn).await {
            return Ok(());
        }
        let started = Instant::now();
        let entries = queue.get_pending_input(&host.sess.active_turn).await.0;
        if !entries.is_empty() {
            let blocked = run_hooks_and_record_input_entries(
                &host.sess,
                &host.turn,
                &host.turn.capture_current_model_info(),
                None,
                &entries,
                PersistContext::SteeredUserInput,
            )
            .await?;
            if !blocked {
                self.accept_inputs(host).await?;
            }
            tracing::debug!(
                count = entries.len(),
                elapsed_ms = started.elapsed().as_millis() as u64,
                "PolyAct input batch processed"
            );
        }
        Ok(())
    }

    async fn drive(
        &mut self,
        host: &Host,
        cancel: CancellationToken,
    ) -> NativeResult<Option<String>> {
        let mut tasks = JoinSet::new();
        let factory = SessionFactory {
            engine: Arc::clone(&self.engine),
            #[cfg(windows)]
            output_access: Arc::clone(&self.output_access),
        };
        let mut starting: FuturesUnordered<BoxFuture<'static, Started>> = FuturesUnordered::new();
        let mut busy = HashSet::<String>::new();
        let mut last = None;
        let mut input_rx = host.sess.input_queue.subscribe_process_input();
        let changed = self.engine.lock().await.changed.clone();
        let mut stopped = false;
        let mut stop_hook_active = false;
        let mut problem = None;
        let max = host.turn.config.polyact_parallelism;
        let controls = controls(&host.sess);
        loop {
            if cancel.is_cancelled() {
                stopped = true;
            }
            if !stopped && let Err(err) = self.consume_input(host).await {
                problem = Some(err);
                stopped = true;
            }
            goals::notify(&host.sess, &host.turn, &self.engine).await;
            let snapshots = {
                let mut state = self.engine.lock().await;
                let snapshots = self.display.changes(&state);
                let pending = state.store.view.outbox.len();
                super::history::remember(&mut state.store, &host.turn.sub_id, &snapshots, pending)?;
                snapshots
            };
            for node in snapshots {
                host.sess
                    .send_event(&host.turn, EventMsg::PolyActNodeUpdated(node))
                    .await;
            }
            match super::delivery::flush(&self.engine, &host.sess, &host.turn).await {
                Ok(Some(text)) => last = Some(text),
                Ok(None) => {}
                Err(error) => {
                    problem = Some(error.into());
                    stopped = true;
                }
            }
            if stopped || cancel.is_cancelled() {
                return Err(problem.unwrap_or(PolyActErr::TurnAborted));
            }
            // Do not let a pending mark race the launch of a queued node.
            if self.scheduler.is_none() {
                while busy.len() < max && !cancel.is_cancelled() {
                    // Stop admitting workers at the next slot boundary.
                    // An unstarted question can still be abandoned.
                    if host
                        .sess
                        .input_queue
                        .has_pending_user_input(&host.sess.active_turn, &host.turn.sub_id)
                        .await
                    {
                        break;
                    }
                    let next = {
                        let e = self.engine.lock().await;
                        let view = &e.store.view;
                        if view
                            .pending
                            .iter()
                            .any(|event| matches!(event, Event::User { .. }))
                        {
                            break;
                        }
                        view.queue
                            .iter()
                            .map(|id| &view.nodes[id])
                            .find(|n| !busy.contains(&n.thread))
                            .map(|n| {
                                (
                                    n.id.clone(),
                                    n.thread.clone(),
                                    view.threads[&n.thread].workspace.clone(),
                                )
                            })
                    };
                    let Some((node, thread, workspace)) = next else {
                        break;
                    };
                    {
                        let mut engine = self.engine.lock().await;
                        if cancel.is_cancelled() {
                            return Err(PolyActErr::TurnAborted);
                        }
                        engine.start_question(node.clone())?;
                    }
                    // Reserve the slot and install cancellation before any
                    // slow work. A steer during setup targets this exact node.
                    busy.insert(thread.clone());
                    let token = cancel.child_token();
                    controls
                        .register(&thread, &node, &self.engine, token.clone())
                        .await;
                    let factory = factory.clone();
                    let host = host.clone();
                    let mut worker = self.workers.get(&thread).cloned();
                    starting.push(Box::pin(async move {
                        let started = Instant::now();
                        if let Some(live) = &worker
                            && !host.can_reuse(live).await
                            && let Some(old) = worker.take()
                        {
                            host.stop(old).await;
                        }
                        let result = match worker {
                            Some(live) => Ok(live),
                            None if token.is_cancelled() => Err(PolyActErr::TurnAborted),
                            None => factory.session(&host, Some(&thread), &workspace, &token).await,
                        };
                        tracing::debug!(%node, %thread, elapsed_ms = started.elapsed().as_millis() as u64,
                            "PolyAct worker startup finished");
                        Started { node, thread, token, result }
                    }));
                }
                if cancel.is_cancelled() {
                    return Err(PolyActErr::TurnAborted);
                }
                let had_events = !self.engine.lock().await.store.view.pending.is_empty();
                if had_events {
                    self.refresh_workspaces(host, &busy, !starting.is_empty())
                        .await?;
                }
                // Messages that arrived while updating the display, running
                // hooks or checking workspaces belong in this wake too.
                self.consume_input(host).await?;
                if !had_events && !self.engine.lock().await.store.view.pending.is_empty() {
                    self.refresh_workspaces(host, &busy, !starting.is_empty())
                        .await?;
                }
                let wake = {
                    let mut engine = self.engine.lock().await;
                    if cancel.is_cancelled() {
                        return Err(PolyActErr::TurnAborted);
                    }
                    if busy.is_empty() {
                        engine.goal_if_idle(super::has_wake(&host.sess))?;
                    }
                    controls.acknowledge();
                    // Use the launcher's actual slot count. A finished node
                    // may still occupy its slot while its worker drains.
                    engine.store.view.thread_slots = Some(super::state::ThreadSlots {
                        occupied: busy.len(),
                        limit: max,
                    });
                    engine.store.view.background = background::list(&host.sess)
                        .into_iter()
                        .map(|t| t.command)
                        .collect();
                    if engine.store.view.pending.is_empty() {
                        None
                    } else {
                        let started = Instant::now();
                        let id = engine.start_wake()?;
                        tracing::debug!(%id, elapsed_ms = started.elapsed().as_millis() as u64, "PolyAct scheduler snapshot ready");
                        Some(id)
                    }
                };
                if let Some(id) = wake {
                    match factory.session(host, None, "main", &cancel).await {
                        Ok(handle) => {
                            tasks.spawn(host.clone().run_node(
                                Arc::clone(&handle),
                                None,
                                id,
                                cancel.child_token(),
                            ));
                            self.scheduler = Some(handle);
                        }
                        Err(err) => {
                            let mut e = self.engine.lock().await;
                            e.close_wake(false, false)?;
                            if e.store.view.scheduler_calls_failed >= 3 {
                                problem = Some(err);
                                stopped = true;
                            }
                            continue;
                        }
                    }
                }
            }
            if tasks.is_empty() && starting.is_empty() {
                // Hooks can reject a steer that deferred worker admission.
                if !self.engine.lock().await.store.view.queue.is_empty() && max > 0 {
                    continue;
                }
                if let Some(text) = crate::hook_runtime::run_process_stop_hooks(
                    &host.sess,
                    &host.turn,
                    stop_hook_active,
                    last.clone(),
                )
                .await
                {
                    stop_hook_active = true;
                    self.engine.lock().await.store.record(Change::Input {
                        event: Event::Notice { text },
                    })?;
                    continue;
                }
                break;
            }
            let snapshots = {
                let mut state = self.engine.lock().await;
                let snapshots = self.display.changes(&state);
                let pending = state.store.view.outbox.len();
                super::history::remember(&mut state.store, &host.turn.sub_id, &snapshots, pending)?;
                snapshots
            };
            for node in snapshots {
                host.sess
                    .send_event(&host.turn, EventMsg::PolyActNodeUpdated(node))
                    .await;
            }
            let joined = tokio::select! {
                _=cancel.cancelled()=>continue,
                _=changed.notified()=>continue,
                _=input_rx.changed()=>continue,
                Some(Started { node, thread, token, result }) = starting.next(), if !starting.is_empty() => {
                    match result {
                        Ok(worker) => {
                            self.workers.insert(thread.clone(), Arc::clone(&worker));
                            tasks.spawn(host.clone().run_node(worker, Some(thread), node, token));
                        }
                        Err(err) => {
                            controls.complete(&thread, &node).await;
                            busy.remove(&thread);
                            self.workers.remove(&thread);
                            let reason = if token.is_cancelled() { "stopped (interrupted)".into() } else { err.to_string() };
                            self.engine.lock().await.finish(&node, None, Some(reason))?;
                        }
                    }
                    continue;
                }
                joined=tasks.join_next(), if !tasks.is_empty()=>joined,
            };
            let Some(result) = joined else { break };
            let (worker, id, result) = match result {
                Ok(v) => v,
                Err(err) => {
                    problem = Some(fail(err));
                    stopped = true;
                    continue;
                }
            };
            if let Some(thread) = worker {
                controls.complete(&thread, &id).await;
                busy.remove(&thread);
                let failure = result.err().map(|e| {
                    if crate::tasks::ends_turn_as_interrupted(&e) {
                        "stopped (interrupted)".to_string()
                    } else {
                        e.to_string()
                    }
                });
                if failure.is_some() {
                    background::stop_node(&host.sess, &id).await;
                }
                self.engine.lock().await.finish(
                    &id,
                    None,
                    Some(failure.unwrap_or_else(|| "turn ended without an answer".to_owned())),
                )?;
            } else {
                let terminal = self.scheduler.as_ref().is_some_and(|handle| {
                    handle
                        .thread
                        .thread_extension_data()
                        .get::<super::TerminalWakeError>()
                        .is_some()
                });
                if let Some(handle) = &self.scheduler {
                    let started = Instant::now();
                    host.stop(Arc::clone(handle)).await;
                    tracing::debug!(
                        elapsed_ms = started.elapsed().as_millis() as u64,
                        "PolyAct scheduler session closed"
                    );
                    self.scheduler = None;
                }
                let mut engine = self.engine.lock().await;
                let interrupted = cancel.is_cancelled();
                engine.close_wake(result.is_ok() && !interrupted, interrupted)?;
                if let Err(err) = result
                    && (terminal
                        || engine.store.view.scheduler_calls_failed >= 3
                        || err.to_string().contains("context window"))
                {
                    problem = Some(err);
                    stopped = true;
                }
            }
        }
        Ok(last)
    }
}

fn settle_interrupted(engine: &mut Engine) -> std::io::Result<()> {
    if engine.awake.is_some() {
        engine.close_wake(false, true)?;
    }
    let interrupted = engine
        .store
        .view
        .nodes
        .values()
        .filter(|node| node.status == Status::Running)
        .map(|node| node.id.clone())
        .collect::<Vec<_>>();
    for node in interrupted {
        engine.finish(&node, None, Some("stopped (interrupted)".into()))?;
    }
    while let Some(node) = engine.store.view.queue.front().cloned() {
        engine.store.record(Change::Cancel { node })?;
    }
    if let Some(mut goal) = engine
        .store
        .view
        .goal
        .clone()
        .filter(|g| g.status == "active")
    {
        goal.status = "paused".into();
        goal.updated_at = now() / 1000;
        engine.store.record(Change::Goal { goal: Some(goal) })?;
    }
    Ok(())
}

// Elide the repeated label only when expansion actually added an answer.
// Never strip the first line of literal issue text supplied by the scheduler.
pub(super) fn display_reply<'a>(original: &str, text: &'a str) -> &'a str {
    if original
        .strip_prefix('#')
        .is_some_and(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
        && let Some(rest) = text
            .strip_prefix(original)
            .and_then(|s| s.strip_prefix("\n\n"))
        && rest
            .strip_prefix(original)
            .is_some_and(|s| s.starts_with(":\n"))
    {
        return rest;
    }
    text
}

#[test]
fn only_a_duplicate_bare_reference_loses_its_first_line() {
    assert_eq!(display_reply("#1", "#1\n\n#1:\nresult"), "#1:\nresult");
    for text in [
        "#1",
        "#1\n\n#1:\nresult",
        "See #1\n\n#1:\nresult",
        "#1\n\n#10:\nresult",
        "X\n\nX:\nresult",
    ] {
        assert_eq!(display_reply(text, text), text);
    }
}

#[derive(Clone)]
struct Host {
    sess: Arc<Session>,
    turn: Arc<TurnContext>,
    manager: Arc<ThreadManager>,
}

impl Host {
    // A new session gets the updated approval and filesystem policy.
    // Its PolyAct context survives replacing the native worker.
    async fn can_reuse(&self, live: &NewThread) -> bool {
        let old = live.thread.config().await;
        let mut new = self.turn.config.as_ref().clone();
        relocate(&mut new, old.cwd.clone());
        old.permissions == new.permissions
            && old.features.enabled(polyact_features::Feature::MemoryTool)
                == new.features.enabled(polyact_features::Feature::MemoryTool)
            && old.memories.use_memories == new.memories.use_memories
            && old.memories.version == new.memories.version
            && old.approvals_reviewer == new.approvals_reviewer
            && old.application_network_policy == new.application_network_policy
            && !live.thread.has_shutdown_status()
    }

    async fn stop(&self, session: Arc<NewThread>) {
        let _ = session.thread.shutdown_and_wait().await;
        self.manager
            .remove_thread_if_matches(&session.thread_id, &session.thread)
            .await;
    }
    async fn run_node(
        self,
        session: Arc<NewThread>,
        worker: Option<String>,
        node: String,
        cancel: CancellationToken,
    ) -> (Option<String>, String, NativeResult<()>) {
        let label = worker
            .as_ref()
            .map_or_else(|| node.clone(), |t| format!("{t} {node}"));
        let result = self.consume(&session, &label, &node, &cancel).await;
        cancel.cancel();
        if worker.is_some() && result.is_err() {
            // An error can be emitted before native task teardown completes.
            // Keep this worker busy until the same boundary as global Esc.
            session.thread.io.interrupt_process_worker().await;
        }
        (worker, node, result)
    }
    async fn consume(
        &self,
        session: &NewThread,
        label: &str,
        node: &str,
        cancel: &CancellationToken,
    ) -> NativeResult<()> {
        let child = &session.thread;
        let mut request = TurnInputRequest::user_input(vec![UserInput::Text {
            text: label.to_owned(),
            text_elements: Vec::new(),
        }]);
        if let Some(role) = child.thread_extension_data().get::<Role>() {
            let e = role.engine.lock().await;
            let current = e.admitted(role.thread.as_deref())?;
            request.thread_settings.model = Some(current.model.clone());
            request.thread_settings.effort =
                Some(current.effort.as_deref().and_then(|s| s.parse().ok()));
        }
        let request = background::bind(&self.sess, child, node, request).await;
        if cancel.is_cancelled() {
            return Err(PolyActErr::TurnAborted);
        }
        let start = child.start_turn_if_idle(request).await?;
        let StartIfIdleSubmission::Started { turn_id, .. } = start else {
            return Err(fail("worker was not idle"));
        };
        let mut interrupted = false;
        loop {
            let event = tokio::select! {
                _=cancel.cancelled(), if !interrupted=>{
                    interrupted=true;
                    child.submit(Op::Interrupt).await?;
                    continue;
                }
                event=child.next_event()=>event?,
            };
            // The interrupted turn can have left buffered events behind even
            // after its task joined. Never forward an old approval as the new
            // node's, or treat an old failure as a failure of the new node.
            if !event.id.is_empty()
                && event.id != turn_id
                && matches!(
                    &event.msg,
                    EventMsg::Error(_)
                        | EventMsg::ExecApprovalRequest(_)
                        | EventMsg::ApplyPatchApprovalRequest(_)
                        | EventMsg::RequestPermissions(_)
                        | EventMsg::RequestUserInput(_)
                )
            {
                continue;
            }
            if approvals::forward(&self.sess, &self.turn, child, label, &event.msg, cancel)
                .await
                .map_err(fail)?
            {
                continue;
            }
            match event.msg {
                EventMsg::TurnComplete(done) if done.turn_id == turn_id => {
                    if interrupted {
                        return Err(PolyActErr::TurnAborted);
                    }
                    return if let Some(error) = done.error {
                        Err(fail(error.message))
                    } else {
                        Ok(())
                    };
                }
                EventMsg::Error(err) => return Err(fail(err.message)),
                EventMsg::TurnAborted(_) if event.id != turn_id => continue,
                EventMsg::TurnAborted(_) | EventMsg::ShutdownComplete => {
                    return Err(PolyActErr::TurnAborted);
                }
                _ => {}
            }
        }
    }
}

/// Erase the outer future type: internal sessions run through the same regular
/// task implementation, but a role-bound turn cannot recursively own a process.
pub(crate) fn run_process(
    sess: Arc<Session>,
    turn: Arc<TurnContext>,
    cancel: CancellationToken,
) -> BoxFuture<'static, NativeResult<Option<String>>> {
    Box::pin(async move {
        let owner = sess
            .services
            .thread_extension_data
            .get_or_init(Owner::default);
        let process = owner
            .0
            .get_or_try_init(|| Process::open(&sess, &turn))
            .await?;
        let mut process = process.lock().await;
        let manager = Arc::new(sess.services.local_agent_runtime.process_manager()?);
        let host = Host {
            sess,
            turn,
            manager,
        };
        // If a forced drop beat the previous task's abort callback, the owner
        // lock still fences this turn until that exact run has been settled.
        if process.drive_owner.is_some() {
            process.interrupt(&host.sess, &host.turn).await?;
        }
        {
            let mut engine = process.engine.lock().await;
            refresh_roles(&mut engine, settings(&host.turn));
            engine.max_goal_token_budget = host.turn.config.max_goal_token_budget;
        }
        let drive = Arc::new(Drive::default());
        host.turn.extension_data.insert_arc(Arc::clone(&drive));
        process.drive_owner = Some(drive);
        let result = async {
            process.accept_inputs(&host).await?;
            process.drive(&host, cancel.clone()).await
        }
        .await;
        if result.is_err() || cancel.is_cancelled() {
            cancel.cancel();
            process.interrupt(&host.sess, &host.turn).await?;
        } else {
            process.release_drive();
        }
        result
    })
}

/// Runs after native teardown has joined (or forcibly aborted) the regular
/// task. A graceful interruption has already settled and needs no second pass.
pub(crate) async fn interrupt_process(
    session: &Arc<Session>,
    turn: &Arc<TurnContext>,
) -> NativeResult<()> {
    let Some(drive) = turn.extension_data.get::<Drive>() else {
        return Ok(());
    };
    let Some(owner) = session.services.thread_extension_data.get::<Owner>() else {
        return Ok(());
    };
    let Some(process) = owner.0.get() else {
        return Ok(());
    };
    let mut process = tokio::select! {
        biased;
        _ = drive.settled.cancelled() => return Ok(()),
        process = process.lock() => process,
    };
    if process
        .drive_owner
        .as_ref()
        .is_some_and(|current| Arc::ptr_eq(current, &drive))
    {
        process.interrupt(session, turn).await?;
    }
    Ok(())
}
