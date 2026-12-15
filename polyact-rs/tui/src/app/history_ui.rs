// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Terminal history and clear-screen UI helpers for the TUI app.
//!
//! This module owns rendering the fresh session header, clearing inline or alternate-screen UI
//! state, and resetting transcript-related app state after `/clear` or Ctrl-L. Owned-screen sessions
//! keep committed cells as the render source and never enqueue terminal-scrollback rows here.

use super::view_history::HistoryOutput;
use super::view_history::HistoryPrint;
use super::*;
use crate::history_cell::polyact;

/// Count native messages from the end of this page. Tool cells and split
/// stream continuations do not occupy slots in the process journal.
fn process_position(
    cells: &[Arc<dyn HistoryCell>],
    mut remaining: usize,
    has_older: bool,
) -> std::result::Result<usize, usize> {
    if remaining == 0 {
        return Ok(cells.len());
    }
    let mut first = cells.len();
    for (index, row) in cells.iter().enumerate().rev() {
        let any = row.as_any();
        if any.is::<history_cell::UserHistoryCell>()
            || any.is::<history_cell::AgentMarkdownCell>()
            || (any.is::<history_cell::AgentMessageCell>() && !row.is_stream_continuation())
        {
            first = index;
            remaining -= 1;
            if remaining == 0 {
                return Ok(index);
            }
        }
    }
    // Older journals may not have a precise anchor. Keep the row visible
    // even if there is no older page left to satisfy it.
    if has_older { Err(remaining) } else { Ok(first) }
}

impl App {
    pub(super) fn link_viewed_image(&self, cell: &mut dyn HistoryCell, target: &AppServerTarget) {
        if let Some(image) = cell
            .as_any_mut()
            .downcast_mut::<history_cell::ViewImageHistoryCell>()
            && !target.uses_remote_workspace()
            && crate::projectless::has_only_local_environments(&self.environment_manager)
            && !crate::terminal_capabilities::is_ssh_session()
        {
            image.link_local_image();
        }
    }

    pub(crate) fn insert_history_cell(
        &mut self,
        tui: &mut tui::Tui,
        mut cell: Box<dyn HistoryCell>,
    ) {
        self.link_viewed_image(cell.as_mut(), &self.app_server_target);
        self.update_history(tui, |view, output| view.insert_history_cell(output, cell));
    }
}

impl ThreadView {
    pub(super) fn insert_history_cell(
        &mut self,
        output: &mut HistoryOutput<'_>,
        cell: Box<dyn HistoryCell>,
    ) {
        // Global deprecations can be delivered again by hidden threads. Scope deduplication to
        // retained history so clearing or rebuilding a transcript can show the notice again.
        if let Some(notice) = cell
            .as_any()
            .downcast_ref::<history_cell::DeprecationNoticeCell>()
            && self.transcript_cells.iter().any(|existing| {
                existing
                    .as_any()
                    .downcast_ref::<history_cell::DeprecationNoticeCell>()
                    == Some(notice)
            })
        {
            return;
        }
        if !crate::empty_state_animation::is_startup_cell(cell.as_ref()) {
            self.chat_widget
                .empty_state_animation
                .borrow_mut()
                .dismiss();
        }
        if let Some(node) = cell.as_any().downcast_ref::<polyact::PolyActNodeCell>() {
            if !self
                .chat_widget
                .thread_id()
                .is_some_and(|id| id.to_string() == node.0.thread_id)
            {
                return;
            }
            if let Some((_, old)) = self.pending_polyact_history.iter_mut().find(|(_, entry)| {
                entry
                    .as_any()
                    .downcast_ref::<polyact::PolyActNodeCell>()
                    .is_some_and(|old| polyact::same_node(&old.0, &node.0))
            }) {
                if let Some(previous) = old.as_any().downcast_ref::<polyact::PolyActNodeCell>()
                    && polyact::accepts_revision(&previous.0, &node.0)
                {
                    if node.0.node.status == "running" {
                        *old = Arc::new(polyact::RunningSlot(node.0.node.id.clone()));
                        self.append_history_cell(output, cell.into());
                    } else {
                        *old = cell.into();
                    }
                    self.refresh_worker_mentions();
                }
                return;
            }
            let existing =
                self.transcript_cells
                    .iter()
                    .enumerate()
                    .rev()
                    .find_map(|(index, entry)| {
                        let old = entry.as_any().downcast_ref::<polyact::PolyActNodeCell>()?;
                        polyact::same_node(&old.0, &node.0).then_some((index, old))
                    });
            if let Some((index, old)) = existing {
                if polyact::accepts_revision(&old.0, &node.0) {
                    let running = node.0.node.status == "running";
                    let moving = (running != (old.0.node.status == "running"))
                        .then(|| node.0.node.id.clone());
                    let emit_final = output.native_width.is_some()
                        && !old.finished()
                        && node.finished()
                        && !self.native_history.contains(&self.transcript_cells[index]);
                    let replacement: Arc<dyn HistoryCell> = cell.into();
                    self.replace_activity_group(
                        index..index + 1,
                        Arc::clone(&replacement),
                        output.overlay.as_deref_mut(),
                    );
                    if let Some(id) = moving {
                        self.move_process_row(output, index, id, running);
                    }
                    if emit_final && !self.native_history.insert(&replacement) {
                        output.print = Some(HistoryPrint::Cell(replacement));
                    }
                    output.redraw = true;
                    self.refresh_worker_mentions();
                }
                return;
            }
            // A resume sends the native user/assistant history first. Several
            // nodes may have appeared between the same two messages. Insert
            // each before the next message, after any rows already restored.
            let position = process_position(
                &self.transcript_cells,
                node.0.history_after.unwrap_or_default() as usize,
                self.scrollback_has_older_history,
            );
            let live = node.0.node.status == "running";
            let slot = live.then(|| polyact::RunningSlot(node.0.node.id.clone()));
            let cell: Arc<dyn HistoryCell> = cell.into();
            let slot: Arc<dyn HistoryCell> = match slot {
                Some(slot) => Arc::new(slot),
                None => cell.clone(),
            };
            match position {
                Err(remaining) => self.pending_polyact_history.push((remaining, slot)),
                Ok(index) if index < self.transcript_cells.len() => {
                    if let Some(Overlay::Transcript(overlay)) = output.overlay.as_deref_mut() {
                        overlay.insert_history_page(index, vec![slot.clone()]);
                    }
                    self.transcript_cells.insert(index, slot);
                    self.transcript_view
                        .history_loaded(&self.transcript_cells, index..index + 1);
                    output.refresh_backtrack =
                        self.backtrack.overlay_preview_active && output.overlay.is_none();
                    output.redraw = true;
                }
                Ok(_) if live => self.insert_before_running(output, slot),
                Ok(_) => self.append_history_cell(output, slot),
            }
            if live {
                self.append_history_cell(output, cell);
            }
            self.refresh_worker_mentions();
            return;
        }
        if let Some(warnings) = cell
            .as_any()
            .downcast_ref::<history_cell::StartupWarningsCell>()
        {
            self.merge_startup_warnings(output, warnings);
            return;
        }
        let is_session_header = cell.as_any().is::<history_cell::SessionInfoCell>();
        self.append_history_cell(output, cell.into());
        // A committed cell can unblock a settled /usage card that was waiting
        // behind a transient active cell or a provisional stream tail.
        self.chat_widget.request_pending_usage_output_insertion();
        if is_session_header {
            self.merge_startup_warnings(output, &history_cell::StartupWarningsCell::default());
        }
    }

    pub(super) fn restore_process_page(
        &mut self,
        cells: &mut Vec<Arc<dyn HistoryCell>>,
        has_older: bool,
    ) -> bool {
        let mut restored = false;
        for (remaining, node) in std::mem::take(&mut self.pending_polyact_history) {
            match process_position(cells, remaining, has_older) {
                Ok(index) => {
                    cells.insert(index, node);
                    restored = true;
                }
                Err(left) => self.pending_polyact_history.push((left, node)),
            }
        }
        restored
    }

    /// History pagination delays placement in the main conversation, not
    /// visibility in /threads. Pending rows precede the loaded suffix, and
    /// insert_history_cell coalesces live revisions in either collection.
    pub(super) fn process_rows(
        &self,
        owner: ThreadId,
    ) -> impl Iterator<Item = &polyact::PolyActNodeCell> {
        let id = owner.to_string();
        self.pending_polyact_history
            .iter()
            .map(|(_, row)| row)
            .chain(self.transcript_cells.iter())
            .filter_map(|cell| cell.as_any().downcast_ref::<polyact::PolyActNodeCell>())
            .filter(move |row| row.0.thread_id == id)
    }

    pub(super) fn process_workers(&self, owner: ThreadId) -> Vec<polyact::Worker> {
        polyact::worker_list(self.process_rows(owner).map(|row| &row.0.node))
    }

    pub(super) fn refresh_worker_mentions(&mut self) {
        if let Some(id) = self.chat_widget.thread_id() {
            let workers = self.process_workers(id);
            let nodes = self.process_rows(id).map(|row| row.reference()).collect();
            self.chat_widget.set_polyact_threads(workers, nodes);
            self.refresh_reply_attachments();
        }
    }

    pub(super) fn refresh_reply_attachments(&self) {
        if self.chat_widget.is_polyact()
            && let Some(owner) = self.chat_widget.thread_id()
        {
            for cell in &self.transcript_cells {
                if let Some(reply) = cell
                    .as_any()
                    .downcast_ref::<history_cell::AgentMarkdownCell>()
                {
                    reply.bind_attachments(self.process_rows(owner));
                }
            }
        }
    }

    /// A live row stays in start order across revisions. Append new messages
    /// just ahead of that suffix, including the last deferred stream fragment.
    pub(super) fn insert_before_running(
        &mut self,
        output: &mut HistoryOutput<'_>,
        cell: Arc<dyn HistoryCell>,
    ) {
        let end = self.transcript_cells.len();
        let mut index = end;
        if !polyact::is_running(&cell) {
            while index > 0 && polyact::is_running(&self.transcript_cells[index - 1]) {
                index -= 1;
            }
        }
        if let Some(Overlay::Transcript(overlay)) = &mut output.overlay {
            if index == end {
                overlay.insert_cell(cell.clone());
            } else {
                overlay.insert_before_running(index, cell.clone());
            }
            output.redraw = true;
        }
        self.transcript_cells.insert(index, cell);
        if index != end {
            self.transcript_view.inserted_before_running(index);
        }
    }

    fn move_process_row(
        &mut self,
        output: &mut HistoryOutput<'_>,
        index: usize,
        id: String,
        running: bool,
    ) {
        let matches = |cell: &Arc<dyn HistoryCell>| {
            cell.as_any()
                .downcast_ref::<polyact::RunningSlot>()
                .is_some_and(|slot| slot.0 == id)
        };
        if running {
            let row = std::mem::replace(
                &mut self.transcript_cells[index],
                Arc::new(polyact::RunningSlot(id)),
            );
            self.transcript_cells.push(row);
        } else if let Some(slot) = self.transcript_cells.iter().position(matches) {
            let row = self.transcript_cells.remove(index);
            self.transcript_cells[slot] = row;
        } else if let Some((_, slot)) = self
            .pending_polyact_history
            .iter_mut()
            .find(|(_, cell)| matches(cell))
        {
            *slot = self.transcript_cells.remove(index);
        } else {
            return;
        }
        self.transcript_view
            .history_loaded(&self.transcript_cells, 0..0);
        if let Some(Overlay::Transcript(overlay)) = output.overlay.as_deref_mut() {
            overlay.replace_cells(self.transcript_cells.clone());
        }
    }

    pub(super) fn append_history_cell(
        &mut self,
        output: &mut HistoryOutput<'_>,
        cell: Arc<dyn HistoryCell>,
    ) {
        if self.chat_widget.is_polyact()
            && let Some(owner) = self.chat_widget.thread_id()
            && let Some(reply) = cell
                .as_any()
                .downcast_ref::<history_cell::AgentMarkdownCell>()
        {
            reply.bind_attachments(self.process_rows(owner));
        }
        self.insert_before_running(output, cell.clone());
        if output.native_width.is_some() && !self.native_history.insert(&cell) {
            output.print = Some(HistoryPrint::Cell(cell));
        } else {
            output.redraw = true;
        }
    }
}

impl App {
    pub(super) fn render_inserted_history_cell(
        &mut self,
        tui: &mut tui::Tui,
        cell: &Arc<dyn HistoryCell>,
    ) {
        let width = self
            .chat_widget
            .history_wrap_width(tui.terminal.last_known_screen_size.width);
        if self.initial_history_replay_buffer.is_some() {
            self.insert_history_cell_lines_with_initial_replay_buffer(tui, cell.as_ref(), width);
        } else {
            self.insert_history_cell_lines(tui, cell.as_ref(), width);
        }
    }

    pub(super) fn pending_usage_output_insertion_blocked(&self) -> bool {
        self.chat_widget.usage_history_insertion_blocked()
            || self
                .transcript_cells
                .last()
                .is_some_and(|cell| cell.as_any().is::<history_cell::AgentMessageCell>())
    }

    fn insert_pending_usage_output(&mut self, tui: &mut tui::Tui) {
        if let Some(cell) = self.chat_widget.take_pending_rate_limit_reset_hint() {
            self.insert_history_cell(tui, Box::new(history_cell::SessionNoticeCell(cell)));
        }
    }

    pub(super) fn insert_pending_usage_output_if_ready(&mut self, tui: &mut tui::Tui) {
        if self.pending_usage_output_insertion_blocked() {
            return;
        }
        self.insert_pending_usage_output(tui);
    }

    pub(super) fn insert_pending_usage_output_after_stream_shutdown(&mut self, tui: &mut tui::Tui) {
        if self.chat_widget.usage_history_insertion_blocked() {
            return;
        }
        self.insert_pending_usage_output(tui);
    }

    pub(super) fn open_url_in_browser(&mut self, url: String) {
        if let Some(thread_id) = crate::thread_links::thread_id(&url) {
            self.app_event_tx
                .send(AppEvent::OpenThreadLink { thread_id });
            return;
        }
        if let Err(err) = webbrowser::open(&url) {
            self.chat_widget
                .add_error_message(format!("Failed to open browser for {url}: {err}"));
        }
    }

    pub(super) fn clear_ui_header_lines_with_version(
        &self,
        width: u16,
        version: &'static str,
    ) -> Vec<Line<'static>> {
        self.clear_ui_header_cell(version)
            .display_lines_for_mode(width, self.chat_widget.history_render_mode())
    }

    /// Share the source-backed header between retained drawing and legacy terminal insertion.
    fn clear_ui_header_cell(
        &self,
        version: &'static str,
    ) -> history_cell::SessionHeaderHistoryCell {
        history_cell::SessionHeaderHistoryCell::new(
            self.chat_widget.model_display_name().to_string(),
            self.chat_widget.current_reasoning_effort(),
            self.config.cwd.to_path_buf(),
            version,
        )
        .with_yolo_mode(history_cell::is_yolo_mode(&self.config))
    }

    pub(super) fn clear_ui_header_lines(&self, width: u16) -> Vec<Line<'static>> {
        self.clear_ui_header_lines_with_version(width, POLYACT_CLI_VERSION)
    }

    pub(super) fn start_cleared_display(&mut self, tui: &mut tui::Tui) {
        self.reset_terminal_display_state();
        self.transcript_cells
            .retain(|cell| !cell.as_any().is::<history_cell::ClearScreenHeader>());
        let header =
            history_cell::ClearScreenHeader(self.clear_ui_header_cell(POLYACT_CLI_VERSION));
        self.insert_history_cell(tui, Box::new(header));
    }

    pub(super) fn queue_clear_ui_header(&mut self, tui: &mut tui::Tui) {
        if tui.is_owned_screen() {
            if !self.transcript_cells.iter().any(|cell| {
                cell.as_any().is::<history_cell::SessionInfoCell>()
                    || cell.as_any().is::<history_cell::SessionHeaderHistoryCell>()
            }) {
                let header: Arc<dyn HistoryCell> =
                    Arc::new(self.clear_ui_header_cell(POLYACT_CLI_VERSION));
                self.transcript_cells.insert(/*index*/ 0, header);
            }
            tui.frame_requester().schedule_frame();
            return;
        }
        let width = self
            .chat_widget
            .history_wrap_width(tui.terminal.last_known_screen_size.width);
        let header_lines = self.clear_ui_header_lines(width);
        if !header_lines.is_empty() {
            tui.insert_history_lines_with_wrap_policy(
                header_lines,
                self.history_line_wrap_policy(),
            );
            self.has_emitted_history_lines = true;
        }
    }

    pub(super) fn clear_terminal_ui(
        &mut self,
        tui: &mut tui::Tui,
        redraw_header: bool,
    ) -> Result<()> {
        let is_alt_screen_active = tui.is_alt_screen_active();

        // Drop queued history insertions so stale transcript lines cannot be flushed after /clear.
        tui.clear_pending_history_lines();

        if tui.is_owned_screen() || is_alt_screen_active {
            tui.terminal.clear_visible_screen()?;
        } else {
            // Some terminals (Terminal.app, Warp) do not reliably drop scrollback when purge and
            // clear are emitted as separate backend commands. Prefer a single ANSI sequence.
            tui.terminal.clear_scrollback_and_visible_screen_ansi()?;
        }

        let mut area = tui.terminal.viewport_area;
        if area.y > 0 {
            // After a full clear, anchor the inline viewport at the top and redraw a fresh header
            // box. `insert_history_lines()` will shift the viewport down by the rendered height.
            area.y = 0;
            tui.terminal.set_viewport_area(area);
        }
        self.has_emitted_history_lines = false;

        if redraw_header {
            self.queue_clear_ui_header(tui);
        }
        Ok(())
    }

    pub(super) fn reset_app_ui_state_after_clear(&mut self) {
        self.reset_transcript_state_after_clear();
    }

    pub(super) fn reset_transcript_state_after_clear(&mut self) {
        self.transcript_cells.clear();
        self.pending_polyact_history.clear();
        self.reset_terminal_display_state();
    }

    fn reset_terminal_display_state(&mut self) {
        self.overlay = None;
        self.threads.turn_tips.dismiss();
        self.chat_widget.warning_display_state.dismissed.clear();
        self.chat_widget.warning_display_state.transcript = Arc::default();
        self.chat_widget.warning_display_state.synced_cells = None;
        self.native_history = Default::default();
        self.cancel_pending_key_chord();
        self.transcript_view = Default::default();
        *self.chat_widget.rendered_selection.borrow_mut() = Default::default();
        self.deferred_history_lines.clear();
        self.has_emitted_history_lines = false;
        self.transcript_reflow.clear();
        self.chat_widget.clear_pending_rate_limit_reset_hint();
        self.initial_history_replay_buffer = None;
        self.scrollback_has_older_history = false;
        self.backtrack = BacktrackState::default();
        self.backtrack_render_pending = false;
        self.skill_load_warnings.clear();
    }
}

#[cfg(test)]
#[path = "history_ui_tests.rs"]
mod tests;
