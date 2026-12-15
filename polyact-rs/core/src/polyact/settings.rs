//! A role setting selects future nodes only. Each wake/question snapshots its
//! actual model settings on admission; existing turns keep their own copy.
use super::goals;
use super::state::{Change, Settings, View};
use crate::PolyActThread;
use polyact_protocol::openai_models::ReasoningEffort;
use std::io;

fn invalid(message: impl Into<String>) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidInput, message.into())
}

impl Settings {
    // Older journals could pin an override above a Pi model's actual limit.
    // Clamp future admissions without rewriting any historical node settings.
    pub(super) fn bounded_for_model(&self) -> Self {
        let mut selected = self.clone();
        if self.model.starts_with("pi/") {
            let info = polyact_models_manager::model_info::model_info_from_slug(&self.model);
            if info.max_context_window.is_some()
                && let Some(max) = info.usable_context_window()
            {
                selected.window = selected.window.min(max.max(1) as usize);
            }
        }
        selected
    }
}

#[derive(Debug)]
pub struct ProcessRoleSettings {
    pub model: String,
    pub effort: Option<String>,
    pub window: u64,
}

#[derive(Debug)]
pub struct ProcessThreadUsage {
    pub thread: String,
    pub context_tokens: u64,
    pub context_window: u64,
    pub input_tokens: u64,
    pub cached_tokens: u64,
    pub output_tokens: u64,
}

#[derive(Debug)]
pub struct ProcessStatus {
    pub scheduler: ProcessRoleSettings,
    pub worker: ProcessRoleSettings,
    pub threads: Vec<ProcessThreadUsage>,
    pub total_tokens: u64,
    pub cached_tokens: u64,
}

fn status(view: &View, default: &Settings) -> ProcessStatus {
    let role = |selected: Option<&Settings>| {
        let settings = selected.unwrap_or(default).bounded_for_model();
        ProcessRoleSettings {
            model: settings.model,
            effort: settings.effort,
            window: settings.window as u64,
        }
    };
    let mut threads = Vec::with_capacity(view.threads.len());
    for thread in view.threads.values() {
        // The live context can shrink after compaction. Cumulative usage,
        // including failed and abandoned work, continues across all nodes.
        let mut usage = ProcessThreadUsage {
            thread: thread.id.clone(),
            context_tokens: thread.used as u64,
            context_window: thread.limit as u64,
            input_tokens: 0,
            cached_tokens: 0,
            output_tokens: 0,
        };
        for node in thread.nodes.iter().filter_map(|id| view.usage.get(id)) {
            usage.input_tokens = usage
                .input_tokens
                .saturating_add(node.input_tokens.max(0) as u64);
            usage.cached_tokens = usage
                .cached_tokens
                .saturating_add(node.cached_tokens.max(0) as u64);
            usage.output_tokens = usage
                .output_tokens
                .saturating_add(node.output_tokens.max(0) as u64);
        }
        threads.push(usage);
    }
    ProcessStatus {
        scheduler: role(view.scheduler_settings.as_ref()),
        worker: role(view.worker_settings.as_ref()),
        threads,
        total_tokens: view.total_tokens,
        cached_tokens: view.cached_tokens,
    }
}

impl PolyActThread {
    /// Read one consistent process snapshot without creating a journal for a
    /// fresh conversation. A cold resume may not have run its first turn yet.
    pub async fn process_status(&self) -> io::Result<ProcessStatus> {
        if !self.owns_process_goal() {
            return Err(invalid("This is a single conversation."));
        }
        let config = self.config().await;
        let host = self.thread_view_settings().await;
        let info = self
            .model_info(&host.model, &config.to_models_manager_config())
            .await;
        let default = Settings {
            model: host.model,
            effort: host
                .reasoning_effort
                .or_else(|| info.default_reasoning_level.clone())
                .map(|value| value.to_string()),
            window: info.usable_context_window().unwrap_or(128_000).max(1) as usize,
        };
        let engine = if let Some(engine) = goals::loaded_engine(&self.session) {
            engine
        } else if !config.ephemeral
            && goals::stored(config.polyact_home.as_path(), self.session.thread_id())
        {
            self.goal_engine().await?
        } else {
            return Ok(status(&View::default(), &default));
        };
        let engine = engine.lock().await;
        Ok(status(&engine.store.view, &default))
    }

    pub async fn set_process_model(
        &self,
        role: &str,
        model: &str,
        effort: Option<String>,
        window: Option<u64>,
    ) -> io::Result<()> {
        if !self.owns_process_goal() {
            return Err(invalid("This is a single conversation."));
        }
        let scheduler = match role {
            "scheduler" => true,
            "thread" => false,
            _ => return Err(invalid("Unknown process role.")),
        };
        let model = model.trim();
        if model.is_empty() || model.chars().any(char::is_control) {
            return Err(invalid("Specify a model."));
        }
        let config = self.config().await;
        let catalog = config.to_models_manager_config();
        let info = self.model_info(model, &catalog).await;
        let max = info.usable_context_window().unwrap_or(128_000).max(1) as u64;
        let window = window.unwrap_or(max);
        if window == 0 || window > max {
            return Err(invalid(format!(
                "Expected a context window from 1 to {max} tokens for {model}."
            )));
        }
        let effort = effort
            .map(|s| {
                s.parse::<ReasoningEffort>()
                    .map_err(|_| invalid("Invalid reasoning effort."))
            })
            .transpose()?;
        if let Some(e) = &effort
            && !info.supported_reasoning_levels.is_empty()
            && !info
                .supported_reasoning_levels
                .iter()
                .any(|level| level.effort == *e)
        {
            return Err(invalid(format!(
                "Model {model} does not support {e} effort."
            )));
        }
        let next = Settings {
            model: model.into(),
            effort: effort
                .or_else(|| info.default_reasoning_level.clone())
                .map(|v| v.to_string()),
            window: window as usize,
        };
        let engine = self.goal_engine().await?;
        let mut e = engine.lock().await;
        e.store.record(Change::Model {
            scheduler,
            settings: next.clone(),
        })?;
        if scheduler {
            e.settings = next;
        } else {
            e.thread_settings = next;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::polyact::context::ThreadContext;
    use crate::polyact::state::{Event, Thread, Wake};

    #[test]
    fn status_uses_role_choices_and_counts_all_worker_nodes_but_only_latest_context() {
        let mut view = View::default();
        let default = Settings {
            model: "host".into(),
            effort: None,
            window: 4096,
        };
        let fresh = status(&view, &default);
        assert_eq!(fresh.scheduler.model, "host");
        assert_eq!(fresh.worker.window, 4096);
        assert!(fresh.threads.is_empty());
        for (scheduler, model, window) in [(true, "coordinator", 1024), (false, "reader", 600)] {
            view.apply(Change::Model {
                scheduler,
                settings: Settings {
                    model: model.into(),
                    effort: Some("low".into()),
                    window,
                },
            });
        }
        for (name, nodes) in [("A", vec!["#1", "#3"]), ("B", vec!["#2"])] {
            view.threads.insert(
                name.to_owned(),
                Thread {
                    id: name.into(),
                    workspace: "main".into(),
                    nodes: nodes.into_iter().map(str::to_owned).collect(),
                    inherited_nodes: 0,
                    closed_by: None,
                    context: ThreadContext::new(name.to_owned()),
                    log_up_to: 0,
                    pending_tools: Default::default(),
                    last_active_ms: 0,
                    used: 0,
                    limit: 0,
                },
            );
        }
        for (node, response, input, cached, output) in [
            ("S1", "one", 40, 30, 5),
            ("#1", "two", 80, 60, 20),
            ("#1", "three", 30, 25, 5),
            ("#1", "three", 30, 25, 5),
            ("#3", "four", 8, 2, 1),
        ] {
            view.apply(Change::Tokens {
                node: node.into(),
                reader: "A".into(),
                response: response.into(),
                window: 600,
                input,
                cached,
                output,
            });
        }
        view.apply(Change::Usage {
            thread: "A".into(),
            used: 7,
            limit: 600,
        });
        let report = status(&view, &default);
        assert_eq!(report.scheduler.model, "coordinator");
        assert_eq!(report.worker.model, "reader");
        assert_eq!(report.worker.effort.as_deref(), Some("low"));
        assert_eq!((report.total_tokens, report.cached_tokens), (189, 117));
        assert_eq!(report.threads.len(), 2);
        let a = &report.threads[0];
        assert_eq!(a.thread, "A");
        assert_eq!((a.context_tokens, a.context_window), (7, 600));
        assert_eq!(
            (a.input_tokens, a.cached_tokens, a.output_tokens),
            (118, 87, 26)
        );
        assert_eq!(report.threads[1].input_tokens, 0);
        assert_eq!(report.threads[1].context_window, 0);
    }

    #[test]
    fn a_later_choice_preserves_the_admitted_wake_and_other_role() {
        let old = Settings {
            model: "first".into(),
            window: 1000,
            effort: None,
        };
        let new = Settings {
            model: "other".into(),
            window: 600,
            effort: Some("low".into()),
        };
        let mut view = View::default();
        let user = Event::User {
            id: "u1".into(),
            text: "hello".into(),
        };
        view.apply(Change::Input {
            event: user.clone(),
        });
        view.apply(Change::Model {
            scheduler: true,
            settings: old.clone(),
        });
        let wake = Wake {
            id: "S1".into(),
            events: vec![user],
            settings: old.clone(),
            ..Wake::default()
        };
        view.apply(Change::Model {
            scheduler: true,
            settings: new.clone(),
        });
        view.apply(Change::Commit { wake });
        assert_eq!(view.wakes["S1"].settings, old);
        assert_eq!(view.scheduler_settings, Some(new));
        assert!(view.worker_settings.is_none());
    }
}
