//! Turn-independent control for background completions and one-node interrupts.
use super::engine::Engine;
use super::state::Status;
use crate::PolyActThread;
use crate::session::session::Session;
use polyact_protocol::error::Result as NativeResult;
use std::collections::HashMap;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Weak};
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

#[derive(Default)]
pub(super) struct Controls {
    wake: AtomicBool,
    nodes: Mutex<HashMap<String, Running>>,
}
struct Running {
    engine: Weak<Mutex<Engine>>,
    id: String,
    token: CancellationToken,
}

pub(super) fn controls(parent: &Session) -> Arc<Controls> {
    parent
        .services
        .thread_extension_data
        .get_or_init(Controls::default)
}

pub(crate) fn has_wake(parent: &Session) -> bool {
    parent
        .services
        .thread_extension_data
        .get::<Controls>()
        .is_some_and(|c| c.wake.load(Ordering::Acquire))
}

pub(crate) async fn wake_if_idle(parent: &Arc<Session>) {
    controls(parent).wake.store(true, Ordering::Release);
    parent.maybe_start_turn_for_pending_work().await;
}

impl Controls {
    pub fn acknowledge(&self) {
        self.wake.store(false, Ordering::Release);
    }
    pub async fn register(
        &self,
        thread: &str,
        id: &str,
        engine: &Arc<Mutex<Engine>>,
        token: CancellationToken,
    ) {
        self.nodes.lock().await.insert(
            thread.to_string(),
            Running {
                engine: Arc::downgrade(engine),
                id: id.into(),
                token,
            },
        );
    }
    pub async fn complete(&self, thread: &str, id: &str) {
        let mut nodes = self.nodes.lock().await;
        if nodes.get(thread).is_some_and(|n| n.id == id) {
            nodes.remove(thread);
        }
    }
}

impl PolyActThread {
    pub async fn interrupt_polyact_node(&self, worker: &str, node_id: &str) -> NativeResult<bool> {
        let Some(ctrl) = self
            .session
            .services
            .thread_extension_data
            .get::<Controls>()
        else {
            return Ok(false);
        };
        let nodes = ctrl.nodes.lock().await;
        let Some(target) = nodes
            .get(worker)
            .filter(|n| n.id == node_id && !n.token.is_cancelled())
        else {
            return Ok(false);
        };
        let Some(engine) = target.engine.upgrade() else {
            return Ok(false);
        };
        let state = engine.lock().await;
        if !state
            .store
            .view
            .active(worker)
            .is_some_and(|n| n.id == node_id && n.status == Status::Running)
        {
            return Ok(false);
        }
        // Publication and exit routing also take the engine lock. Fence just
        // this node before its native interrupt can cause a terminal to exit.
        super::background::mark_interrupted(&self.session, node_id);
        target.token.cancel();
        Ok(true)
    }
}
