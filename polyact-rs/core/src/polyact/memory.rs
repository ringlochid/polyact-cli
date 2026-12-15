//! Role-scoped access to the native memory extension. Memory is shared by
//! the owner, never a second worker log or a frozen role prefix.
use crate::config::Config;
use polyact_features::Feature;
use polyact_tools::ToolExecutor;
use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct MemoryAccess {
    pub read: bool,
    pub append: bool,
}

impl MemoryAccess {
    pub(super) fn for_role(config: &Config, scheduler: bool) -> Self {
        let enabled = config.features.enabled(Feature::MemoryTool);
        Self {
            read: enabled && config.memories.use_memories,
            append: enabled && scheduler && !config.ephemeral && config.memories.generate_memories,
        }
    }
}

/// Installed by the native extension. The scheduler takes tools only from
/// here, never by matching names in the general plugin or MCP catalog.
pub struct MemoryTools {
    pub executors: Vec<Arc<dyn ToolExecutor>>,
    pub summary: Option<String>,
}

#[cfg(test)]
mod tests {
    use super::*;
    use pretty_assertions::assert_eq;

    #[tokio::test]
    async fn owner_controls_access_and_only_the_scheduler_can_append() {
        let (session, _) = crate::session::tests::make_session_and_context().await;
        let mut config = Arc::unwrap_or_clone(session.get_config().await);
        config.scheduler = true;
        config.ephemeral = false;
        for enabled in [false, true] {
            if enabled {
                let _ = config.features.enable(Feature::MemoryTool);
            } else {
                let _ = config.features.disable(Feature::MemoryTool);
            }
            for read in [true, false] {
                config.memories.use_memories = read;
                for write in [true, false] {
                    config.memories.generate_memories = write;
                    assert_eq!(config.generates_thread_memories(), enabled && write);
                    for scheduler in [false, true] {
                        assert_eq!(
                            MemoryAccess::for_role(&config, scheduler),
                            MemoryAccess {
                                read: enabled && read,
                                append: enabled && write && scheduler,
                            }
                        );
                    }
                }
            }
        }
        config.ephemeral = true;
        config.memories.generate_memories = true;
        assert!(!MemoryAccess::for_role(&config, true).append);
    }
}
