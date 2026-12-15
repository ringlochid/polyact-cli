//! Own a resumable terminal by the worker node that actually launched it.
//! Native terminal IDs are local to a worker and can be reused. The process
//! menu therefore has its own handles; write_stdin still uses the native ID.

use super::Role;
use super::engine::Engine;
use super::state::Change;
use super::state::CommandNotice;
#[cfg(test)]
use super::state::Event;
use super::state::Status;
use super::store::Store;
use crate::PolyActThread;
use crate::TurnInputRequest;
use crate::WithTurnExtensionData;
use crate::polyact_thread::BackgroundTerminalInfo;
use crate::session::session::Session;
use crate::unified_exec::UnifiedExecContext;
use crate::unified_exec::UnifiedExecProcess;
use polyact_utils_path_uri::PathUri;
use std::collections::BTreeMap;
use std::collections::HashSet;
use std::sync::Arc;
use std::sync::Mutex;
use std::sync::MutexGuard;
use std::sync::Weak;
use tokio::sync::oneshot;

#[cfg(test)]
mod tests;

// The native allocator chooses [1000, 100000). Never hand a retired worker
// menu handle to the main conversation's independent native allocator.
const FIRST_ID: i32 = 100_000;

struct Binding {
    parent: Weak<Session>,
    engine: Weak<tokio::sync::Mutex<Engine>>,
    registry: Arc<Registry>,
    thread: String,
    node: String,
}

/// Capture in the turn, not in mutable worker settings. A late background
/// dispatch may start after this same worker has accepted another question.
pub(super) async fn bind(
    parent: &Arc<Session>,
    worker: &Arc<PolyActThread>,
    node: &str,
    request: TurnInputRequest,
) -> WithTurnExtensionData<TurnInputRequest> {
    let Some(role) = worker.session.services.thread_extension_data.get::<Role>() else {
        return request.into();
    };
    let Some(thread) = &role.thread else {
        return request.into();
    };
    let mut data = worker.config_snapshot().await.turn_extension_init;
    data.insert(Binding {
        parent: Arc::downgrade(parent),
        engine: Arc::downgrade(&role.engine),
        registry: parent
            .services
            .thread_extension_data
            .get_or_init(Registry::default),
        thread: thread.clone(),
        node: node.to_owned(),
    });
    WithTurnExtensionData::new(request, data)
}

#[derive(Clone)]
struct Terminal {
    thread: String,
    node: String,
    turn: String,
    call: String,
    session: Weak<Session>,
    process: Weak<UnifiedExecProcess>,
    native_id: i32,
    command: String,
    cwd: PathUri,
    yielded: bool,
    collected: bool,
}

impl Terminal {
    fn label(&self) -> String {
        format!(
            "[{} {} · session {}] {}",
            self.thread, self.node, self.native_id, self.command
        )
    }

    fn live(&self) -> bool {
        self.yielded
            && self
                .process
                .upgrade()
                .is_some_and(|process| !process.has_exited())
    }

    async fn stop(&self) -> bool {
        let Some(worker) = self.session.upgrade() else {
            return false;
        };
        worker
            .services
            .unified_exec_manager
            .terminate_if_current(self.native_id, Some(&self.process))
            .await
    }
}

#[derive(Default)]
struct State {
    terminals: BTreeMap<i32, Terminal>,
    // Nodes are unique within a process. Keep a tombstone so a command
    // already in the native startup path cannot escape a concurrent Esc.
    interrupted: HashSet<String>,
    next: i32,
}

impl State {
    fn register(&mut self, terminal: Terminal) -> Option<i32> {
        if self.interrupted.contains(&terminal.node) {
            return None;
        }
        let id = self.next.max(FIRST_ID);
        self.next = id.checked_add(1)?;
        self.terminals.insert(id, terminal);
        Some(id)
    }

    fn for_stop(&mut self, node: Option<&str>) -> Vec<Terminal> {
        if let Some(node) = node {
            self.interrupted.insert(node.to_owned());
        }
        self.terminals
            .values()
            .filter(|terminal| match node {
                Some(node) => node == terminal.node,
                None => terminal.live(),
            })
            .cloned()
            .collect()
    }

    fn rows(&self) -> Vec<String> {
        let labels: Vec<_> = self
            .terminals
            .values()
            .filter(|t| t.live())
            .map(|t| {
                let label = t.label();
                label
                    .lines()
                    .next()
                    .unwrap_or_default()
                    .chars()
                    .take(160)
                    .collect::<String>()
            })
            .collect();
        if labels.is_empty() {
            Vec::new()
        } else {
            vec![format!(
                "Background commands still running: {}",
                labels.join("; ")
            )]
        }
    }
}

#[derive(Default)]
struct Registry(Mutex<State>);

impl Registry {
    fn lock(&self) -> MutexGuard<'_, State> {
        self.0
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }
}

fn registry(parent: &Session) -> Option<Arc<Registry>> {
    parent.services.thread_extension_data.get::<Registry>()
}

/// A terminal using a checkout keeps it alive independently of process idle.
/// Count pending starts and final output drain until the native watcher ends.
pub(super) fn owners(parent: &Session) -> HashSet<String> {
    let Some(registry) = registry(parent) else {
        return HashSet::new();
    };
    let state = registry.lock();
    state
        .terminals
        .values()
        .map(|entry| entry.thread.clone())
        .collect()
}

pub(crate) fn list(parent: &Session) -> Vec<BackgroundTerminalInfo> {
    let Some(registry) = registry(parent) else {
        return vec![];
    };
    let state = registry.lock();
    state
        .terminals
        .iter()
        .filter(|(_, entry)| entry.live())
        .map(|(id, entry)| BackgroundTerminalInfo {
            item_id: format!("{}:{}:{}", entry.thread, entry.turn, entry.call),
            process_id: id.to_string(),
            command: entry.label(),
            cwd: entry.cwd.clone(),
        })
        .collect()
}

pub(crate) async fn terminate(parent: &Session, id: i32) -> bool {
    let Some(registry) = registry(parent) else {
        return false;
    };
    let target = registry
        .lock()
        .terminals
        .get(&id)
        .filter(|t| t.live())
        .cloned();
    match target {
        Some(target) => target.stop().await,
        None => false,
    }
}

pub(crate) fn owns_handle_range(parent: &Session, id: i32) -> bool {
    id >= FIRST_ID && registry(parent).is_some()
}

pub(super) async fn stop_node(parent: &Session, node: &str) {
    let registry = parent
        .services
        .thread_extension_data
        .get_or_init(Registry::default);
    let targets = registry.lock().for_stop(Some(node));
    stop(targets).await;
}

/// Fence a late publication before releasing the engine lock. The actual
/// process shutdown may wait and must never hold that lock.
pub(super) fn mark_interrupted(parent: &Session, node: &str) {
    parent
        .services
        .thread_extension_data
        .get_or_init(Registry::default)
        .lock()
        .interrupted
        .insert(node.to_owned());
}

pub(crate) async fn stop_all(parent: &Session) {
    let Some(registry) = registry(parent) else {
        return;
    };
    let targets = registry.lock().for_stop(None);
    stop(targets).await;
}

async fn stop(targets: Vec<Terminal>) {
    futures::future::join_all(targets.iter().map(|terminal|async move {
        if !terminal.stop().await && terminal.live() {
            tracing::warn!(node=%terminal.node, session=terminal.native_id, "could not stop worker terminal");
        }
    })).await;
}

// A native watcher can finish before exec_command decides whether it returned
// a session ID. The one-shot makes the decision authoritative in either order.
pub(crate) struct Publication {
    binding: Arc<Binding>,
    id: i32,
    yielded: oneshot::Sender<()>,
}
pub(crate) struct Exit {
    binding: Arc<Binding>,
    id: i32,
    yielded: oneshot::Receiver<()>,
}

pub(crate) fn register(
    context: &UnifiedExecContext,
    process: &Arc<UnifiedExecProcess>,
    native_id: i32,
    command: &str,
    cwd: &PathUri,
) -> Option<(Publication, Exit)> {
    let turn = &context.step_context.turn;
    let binding = turn.extension_data.get::<Binding>()?;
    let terminal = Terminal {
        thread: binding.thread.clone(),
        node: binding.node.clone(),
        turn: turn.sub_id.clone(),
        call: context.call_id.clone(),
        session: Arc::downgrade(&context.session),
        process: Arc::downgrade(process),
        native_id,
        command: command.to_owned(),
        cwd: cwd.clone(),
        yielded: false,
        collected: false,
    };
    let id = binding.registry.lock().register(terminal);
    let Some(id) = id else {
        process.terminate();
        return None;
    };
    let (tx, rx) = oneshot::channel();
    Some((
        Publication {
            binding: Arc::clone(&binding),
            id,
            yielded: tx,
        },
        Exit {
            binding,
            id,
            yielded: rx,
        },
    ))
}

impl Publication {
    pub(crate) async fn publish(self) {
        if let Some(engine) = self.binding.engine.upgrade() {
            let mut engine = engine.lock().await;
            let mut state = self.binding.registry.lock();
            if let Some(terminal) = state.terminals.get_mut(&self.id) {
                terminal.yielded = true;
            }
            engine.store.view.background = state.rows();
        }
        let _ = self.yielded.send(());
    }
}

/// The original command has already reported its exit through write_stdin.
/// Process identity is stronger than the worker-local numeric ID.
pub(crate) fn collected(context: &UnifiedExecContext, process: &Arc<UnifiedExecProcess>) {
    let Some(binding) = context.step_context.turn.extension_data.get::<Binding>() else {
        return;
    };
    let process = Arc::downgrade(process);
    let mut state = binding.registry.lock();
    if let Some(terminal) = state
        .terminals
        .values_mut()
        .find(|t| t.process.ptr_eq(&process))
    {
        terminal.collected = true;
    }
}

impl Exit {
    pub(crate) async fn finished(self, code: Option<i32>, failure: Option<String>) {
        let yielded = self.yielded.await.is_ok();
        let registry = &self.binding.registry;
        let Some(engine) = self.binding.engine.upgrade() else {
            registry.lock().terminals.remove(&self.id);
            return;
        };
        let mut engine = engine.lock().await;
        let terminal = {
            let mut state = registry.lock();
            let Some(terminal) = state.terminals.remove(&self.id) else {
                return;
            };
            engine.store.view.background = state.rows();
            if !yielded || terminal.collected || state.interrupted.contains(&terminal.node) {
                return;
            }
            terminal
        };
        let text = completion(&terminal, code, failure);
        let notice = CommandNotice {
            source: terminal.node,
            handle: self.id,
            thread: terminal.thread,
            text,
        };
        let wake = match route(&mut engine, notice) {
            Ok(wake) => wake,
            Err(err) => {
                tracing::error!(%err,"could not record background command completion");
                return;
            }
        };
        engine.changed.notify_one();
        drop(engine);
        if wake && let Some(parent) = self.binding.parent.upgrade() {
            super::wake_if_idle(&parent).await;
        }
    }
}

fn completion(terminal: &Terminal, code: Option<i32>, failure: Option<String>) -> String {
    let outcome = match (code, failure) {
        (_, Some(text)) => format!("failed: {text}"),
        (Some(code), None) => format!("exited with code {code}"),
        (None, None) => "exited".into(),
    };
    format!(
        "Background command {} from {} {} {outcome}. Use write_stdin in thread {} to collect its output.",
        terminal.native_id, terminal.thread, terminal.node, terminal.thread
    )
}

/// Finishing the node and choosing its recipient share the Engine lock. A
/// reused thread receives even an earlier node's completion while active.
fn route(engine: &mut Engine, notice: CommandNotice) -> std::io::Result<bool> {
    if engine
        .store
        .view
        .command_exits
        .contains(&(notice.source.clone(), notice.handle))
    {
        return Ok(false);
    }
    let running = engine
        .store
        .view
        .active(&notice.thread)
        .is_some_and(|n| n.status == Status::Running);
    engine.store.record(Change::CommandExited { notice })?;
    Ok(!running)
}

/// Append all waiting notices as harness steers at the original boundary.
/// Keep the inbox intact until the journal write succeeds.
pub(super) fn deliver(store: &mut Store, thread: &str) -> std::io::Result<bool> {
    let Some(node) = store
        .view
        .active(thread)
        .filter(|n| n.status == Status::Running && store.view.command_notices.contains_key(&n.id))
        .map(|n| n.id.clone())
    else {
        return Ok(false);
    };
    store.record(Change::DeliverCommands { node })?;
    Ok(true)
}
