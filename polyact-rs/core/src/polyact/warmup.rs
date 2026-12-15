//! Each batch of newly opened threads shares one cold prefix. Only the first
//! request of each follower waits, never a reused thread or a later wake.
use super::state::SendEntry;
use std::collections::HashMap;
use std::time::Duration;
use tokio::time::Instant;
use tokio_util::sync::CancellationToken;

const MAX_WAIT: Duration = Duration::from_secs(20);

#[derive(Clone)]
pub(super) struct Wait {
    ready: CancellationToken,
    deadline: Instant,
}
impl Wait {
    pub async fn wait(self) {
        let _ = tokio::time::timeout_at(self.deadline, self.ready.cancelled()).await;
    }
}
#[derive(Default)]
pub(super) struct Warmup {
    leads: HashMap<String, CancellationToken>,
    followers: HashMap<String, Wait>,
}

impl Warmup {
    pub fn commit(&mut self, sends: &[SendEntry]) {
        self.followers
            .retain(|_, wait| !wait.ready.is_cancelled() && wait.deadline > Instant::now());
        let mut opened = sends.iter().filter(|s| s.opens.is_some() && !s.steer);
        let Some(first) = opened.next() else { return };
        let Some(second) = opened.next() else { return };
        let ready = CancellationToken::new();
        self.leads.insert(first.node.clone(), ready.clone());
        let request = Wait {
            ready,
            deadline: Instant::now() + MAX_WAIT,
        };
        for entry in std::iter::once(second).chain(opened) {
            self.followers.insert(entry.node.clone(), request.clone());
        }
    }

    pub fn take(&mut self, node: &str) -> Option<Wait> {
        self.followers.remove(node)
    }
    pub fn release(&mut self, node: &str) {
        if let Some(ready) = self.leads.remove(node) {
            ready.cancel();
        }
        self.followers.remove(node);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entry(id: &str, new: bool) -> SendEntry {
        SendEntry {
            thread: id.into(),
            node: id.into(),
            text: "task".into(),
            title: "work".into(),
            steer: false,
            opens: new.then(|| "main".into()),
            images: vec![],
        }
    }

    #[tokio::test(start_paused = true)]
    async fn different_batches_never_share_waiters() {
        let mut w = Warmup::default();
        w.commit(&[entry("R", false), entry("A", true), entry("B", true)]);
        w.commit(&[entry("C", true), entry("D", true)]);
        assert!(w.take("A").is_none() && w.take("R").is_none());
        let b = w.take("B").unwrap();
        let d = w.take("D").unwrap();
        assert!(w.take("B").is_none());
        let start = Instant::now();
        w.release("A");
        b.wait().await;
        assert_eq!(start, Instant::now());
        d.wait().await;
        assert!(Instant::now() >= start + MAX_WAIT);
    }
}
