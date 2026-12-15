//! A process has one input route. Its workers can be inspected in the
//! existing pager, but never selected as an app-server conversation.

use super::*;
#[cfg(test)]
use crate::history_cell::polyact;
use crate::pager_overlay::PagerAction;
use crate::pager_overlay::StaticOverlay;
use polyact_app_server_protocol::ClientRequest;
use polyact_app_server_protocol::PolyActThreadInterruptParams;
use polyact_app_server_protocol::PolyActThreadInterruptResponse;
use polyact_app_server_protocol::TurnInterruptParams;
use polyact_app_server_protocol::TurnInterruptResponse;

#[cfg(test)]
#[path = "polyact_sidebar_tests.rs"]
mod tests;

#[derive(Debug)]
pub(crate) enum Action {
    Stop {
        owner: ThreadId,
        turn: String,
        step: StopStep,
    },
    ListTerminals {
        owner: ThreadId,
    },
    Terminals {
        owner: ThreadId,
        terminals: Vec<polyact_app_server_protocol::ThreadBackgroundTerminal>,
    },
    View {
        owner: ThreadId,
        worker: String,
    },
    ConfirmNode {
        owner: ThreadId,
        worker: String,
        node: String,
    },
    Interrupt {
        owner: ThreadId,
        worker: String,
        node: String,
    },
    Error {
        owner: ThreadId,
        message: String,
    },
}

#[derive(Debug, Clone, Copy)]
pub(crate) enum StopStep {
    ChooseNode,
    ConfirmAll,
    InterruptAll,
}

fn keep_running() -> SelectionItem {
    SelectionItem {
        name: "Continue running".into(),
        dismiss_on_select: true,
        ..Default::default()
    }
}

fn stop_choice(name: &str, owner: ThreadId, turn: &str, step: StopStep) -> SelectionItem {
    let turn = turn.to_owned();
    SelectionItem {
        name: name.into(),
        require_explicit_confirmation: true,
        actions: vec![Box::new(move |tx| {
            tx.send(AppEvent::PolyActThread(Action::Stop {
                owner,
                turn: turn.clone(),
                step,
            }));
        })],
        dismiss_on_select: true,
        ..Default::default()
    }
}

pub(crate) fn interrupt_menu(owner: ThreadId, turn: &str) -> SelectionViewParams {
    SelectionViewParams {
        title: Some("Interrupt process?".into()),
        items: vec![
            keep_running(),
            stop_choice("Stop a specific node…", owner, turn, StopStep::ChooseNode),
            stop_choice("Interrupt all work…", owner, turn, StopStep::ConfirmAll),
        ],
        ..SelectionViewParams::confirmation()
    }
}

impl App {
    fn running_worker_node(&self, owner: ThreadId, worker: &str, node: &str) -> bool {
        self.process_rows(owner).any(|cell| {
            let n = &cell.0.node;
            n.id == node && n.thread.as_deref() == Some(worker) && n.status == "running"
        })
    }

    fn process_stop_menu(&self, owner: ThreadId, turn: &str, all: bool) -> SelectionViewParams {
        let mut items = vec![keep_running()];
        let mut queued = 0;
        let mut running = 0;
        for row in self.process_rows(owner) {
            let node = &row.0.node;
            let Some(worker) = node.thread.clone() else {
                continue;
            };
            if node.status == "queued" {
                queued += 1;
            }
            if node.status != "running" {
                continue;
            }
            running += 1;
            if !all {
                let id = node.id.clone();
                items.push(SelectionItem {
                    name: format!("Stop {worker} {id}"),
                    require_explicit_confirmation: true,
                    description: Some(node.title.clone()),
                    actions: vec![Box::new(move |tx| {
                        tx.send(AppEvent::PolyActThread(Action::Interrupt {
                            owner,
                            worker: worker.clone(),
                            node: id.clone(),
                        }));
                    })],
                    dismiss_on_select: true,
                    ..Default::default()
                });
            }
        }
        let (title, subtitle) = if all {
            items.push(stop_choice(
                "Interrupt all work",
                owner,
                turn,
                StopStep::InterruptAll,
            ));
            (
                "Interrupt all work in this process?",
                format!(
                    "Stop the scheduler and workers, cancel queued nodes and pause any active goal. Worker nodes: {running} running, {queued} queued at last update. File changes remain. Remote jobs may keep running."
                ),
            )
        } else if running == 0 {
            ("Stop a specific node", "No running worker nodes.".into())
        } else {
            (
                "Stop a specific node",
                "Other work continues. The scheduler can dispatch more work to this thread.".into(),
            )
        };
        SelectionViewParams {
            title: Some(title.into()),
            subtitle: Some(subtitle),
            items,
            ..SelectionViewParams::confirmation()
        }
    }

    pub(super) fn open_polyact_threads(&mut self) {
        let Some(owner) = self.chat_widget.thread_id() else {
            self.chat_widget
                .add_error_message("The process is still starting.".into());
            return;
        };
        let workers = self.process_workers(owner);
        if workers.is_empty() {
            self.chat_widget
                .add_info_message("No threads in this process yet.".into(), None);
            return;
        }
        let items = workers
            .into_iter()
            .map(|worker| {
                let name = format!("{}  {}", worker.name, worker.title);
                let noun = if worker.count == 1 { "node" } else { "nodes" };
                let description = Some(format!(
                    "{} · {} · {} {noun}",
                    worker.id, worker.status, worker.count
                ));
                SelectionItem {
                    name,
                    description,
                    actions: vec![Box::new(move |tx| {
                        tx.send(AppEvent::PolyActThread(Action::View {
                            owner,
                            worker: worker.name.clone(),
                        }));
                    })],
                    dismiss_on_select: true,
                    ..Default::default()
                }
            })
            .collect();
        self.chat_widget.show_selection_view(SelectionViewParams {
            title: Some("Threads".into()),
            subtitle: Some("Inspect a thread. Send messages from the main conversation.".into()),
            footer_hint: Some(standard_popup_hint_line()),
            items,
            ..Default::default()
        });
    }

    pub(super) fn handle_polyact_thread_action(
        &mut self,
        tui: &mut tui::Tui,
        server: &mut AppServerSession,
        action: Action,
    ) {
        let owner = match &action {
            Action::Stop { owner, .. }
            | Action::ListTerminals { owner }
            | Action::Terminals { owner, .. }
            | Action::View { owner, .. }
            | Action::ConfirmNode { owner, .. }
            | Action::Interrupt { owner, .. }
            | Action::Error { owner, .. } => *owner,
        };
        if self.chat_widget.thread_id() != Some(owner) || !self.chat_widget.is_polyact() {
            return;
        }
        match action {
            Action::Stop { turn, step, .. } => {
                if !self.chat_widget.is_agent_turn_running()
                    || self.chat_widget.last_turn_id() != Some(turn.as_str())
                    || turn.is_empty()
                {
                    self.chat_widget
                        .add_info_message("That turn is no longer running.".into(), None);
                    return;
                }
                if !matches!(step, StopStep::InterruptAll) {
                    let menu =
                        self.process_stop_menu(owner, &turn, matches!(step, StopStep::ConfirmAll));
                    self.chat_widget.show_selection_view(menu);
                    return;
                }
                // Only interrupt the confirmed turn. Generic interrupts may
                // retry against a newer one. The driver pauses the goal.
                let request = ClientRequest::TurnInterrupt {
                    request_id: server.next_request_id(),
                    params: TurnInterruptParams {
                        thread_id: owner.to_string(),
                        turn_id: turn,
                    },
                };
                let client = server.request_handle();
                let tx = self.app_event_tx.clone();
                tokio::spawn(async move {
                    if let Err(error) = client.request_typed::<TurnInterruptResponse>(request).await
                    {
                        tx.send(AppEvent::PolyActThread(Action::Error {
                            owner,
                            message: format!("Could not interrupt this process: {error}"),
                        }));
                    }
                });
            }
            Action::ListTerminals { .. } => {
                let mut client = server.request_view();
                let tx = self.chat_widget.event_sender().clone();
                tokio::spawn(async move {
                    let result = match client.list_background_terminals(owner).await {
                        Ok(terminals) => Action::Terminals { owner, terminals },
                        Err(error) => Action::Error {
                            owner,
                            message: format!("Could not list background terminals: {error}"),
                        },
                    };
                    tx.send(AppEvent::PolyActThread(result));
                });
            }
            Action::Terminals { terminals, .. } => {
                let processes = terminals
                    .into_iter()
                    .map(|terminal| history_cell::UnifiedExecProcessDetails {
                        command_display: terminal.command,
                        recent_chunks: Vec::new(),
                    })
                    .collect();
                self.chat_widget
                    .add_to_history(history_cell::new_unified_exec_processes_output(processes));
            }
            Action::View { worker, .. } => {
                let mut cells: Vec<Arc<dyn HistoryCell>> = Vec::new();
                let mut active = None;
                // A queued follow-up can precede its active predecessor in the
                // main view. Keep the worker pager in dispatch order.
                let mut rows = self
                    .process_rows(owner)
                    .filter(|cell| cell.0.node.thread.as_deref() == Some(worker.as_str()))
                    .collect::<Vec<_>>();
                rows.sort_by_key(|cell| cell.0.node.id.trim_start_matches('#').parse::<u64>().ok());
                for cell in rows {
                    if cell.0.node.status == "running" {
                        active = Some(cell.0.node.id.clone());
                    }
                    cells.push(Arc::new(history_cell::polyact::PolyActNodeCell(
                        cell.0.clone(),
                    )));
                }
                if cells.is_empty() {
                    self.chat_widget
                        .add_error_message("Thread is no longer available.".into());
                    return;
                }
                let mut pager = StaticOverlay::worker_thread(
                    cells,
                    format!("Thread {worker} · read only"),
                    &self.keymap,
                );
                if let Some(node) = active
                    && let Some(key) = self
                        .keymap
                        .chat
                        .interrupt_turn
                        .iter()
                        .copied()
                        .find(|binding| !self.keymap.pager.close.contains(binding))
                {
                    let tx = self.app_event_tx.clone();
                    pager.action = Some(PagerAction {
                        key,
                        label: "Stop this node…",
                        run: Box::new(move || {
                            tx.send(AppEvent::PolyActThread(Action::ConfirmNode {
                                owner,
                                worker,
                                node,
                            }))
                        }),
                    });
                }
                let _ = tui.enter_alt_screen();
                self.overlay = Some(Overlay::Static(pager));
            }
            Action::ConfirmNode { worker, node, .. } => {
                if !self.running_worker_node(owner, &worker, &node) {
                    self.chat_widget
                        .add_info_message(format!("{worker} {node} is no longer running."), None);
                    return;
                }
                self.chat_widget.show_selection_view(SelectionViewParams {
                    title: Some(format!("Stop {worker} {node}?")),
                    subtitle: Some(
                        "Other work continues. File changes remain. Remote jobs may keep running."
                            .into(),
                    ),
                    items: vec![
                        keep_running(),
                        SelectionItem {
                            name: format!("Stop {worker} {node}"),
                            require_explicit_confirmation: true,
                            actions: vec![Box::new(move |tx| {
                                tx.send(AppEvent::PolyActThread(Action::Interrupt {
                                    owner,
                                    worker: worker.clone(),
                                    node: node.clone(),
                                }));
                            })],
                            dismiss_on_select: true,
                            ..Default::default()
                        },
                    ],
                    ..SelectionViewParams::confirmation()
                });
            }
            Action::Interrupt { worker, node, .. } => {
                let id = owner.to_string();
                if !self.running_worker_node(owner, &worker, &node) {
                    self.chat_widget
                        .add_info_message(format!("{worker} {node} is no longer running."), None);
                    return;
                }
                let request = ClientRequest::PolyActThreadInterrupt {
                    request_id: server.next_request_id(),
                    params: PolyActThreadInterruptParams {
                        thread_id: id,
                        worker: worker.clone(),
                        node_id: node.clone(),
                    },
                };
                let client = server.request_handle();
                let tx = self.app_event_tx.clone();
                tokio::spawn(async move {
                    let message = match client
                        .request_typed::<PolyActThreadInterruptResponse>(request)
                        .await
                    {
                        Ok(response) if response.interrupted => return,
                        Ok(_) => format!("{worker} {node} is no longer running."),
                        Err(error) => format!("Could not interrupt {worker} {node}: {error}"),
                    };
                    tx.send(AppEvent::PolyActThread(Action::Error { owner, message }));
                });
            }
            Action::Error { message, .. } => self.chat_widget.add_error_message(message),
        }
    }
}
