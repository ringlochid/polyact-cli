// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Clear-screen history reset behavior.

use super::*;
use crate::app::tests::make_test_app_with_channels;
use crate::history_cell;
use crate::history_cell::PlainHistoryCell;
use pretty_assertions::assert_eq;

#[tokio::test]
async fn process_history_is_read_only_for_prompt_backtracking() -> Result<()> {
    use crate::app::tests::test_thread_session;
    let (mut app, _rx, _op_rx) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    let id = ThreadId::new();
    let session = test_thread_session(id, app.config.cwd.to_path_buf());
    app.chat_widget.handle_thread_session_quiet(session);
    app.chat_widget.bind_process_mode(id, true);
    let esc = crossterm::event::KeyEvent::from(crossterm::event::KeyCode::Esc);
    assert!(!app.should_handle_backtrack_esc(esc));
    app.handle_backtrack_esc_key(&mut tui);
    app.handle_backtrack_esc_key(&mut tui);
    assert!(!app.backtrack.primed);
    assert!(!app.backtrack.overlay_preview_active);
    assert!(!app.backtrack.revert_queued);
    Ok(())
}

#[tokio::test]
async fn polyact_live_and_replayed_snapshots_replace_one_row_in_their_own_view() -> Result<()> {
    use crate::app::tests::test_thread_session;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::process_nodes;
    use crate::history_cell::polyact::tests::update;
    let (mut app, _rx, _op_rx) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    tui.set_owned_screen(true)?;
    let id = ThreadId::new();
    let session = test_thread_session(id, app.config.cwd.to_path_buf());
    app.chat_widget.handle_thread_session_quiet(session);
    let owner = id.to_string();
    for status in [
        "queued",
        "running",
        "uncommitted",
        "merged",
        "queued",
        "merged",
    ] {
        app.insert_history_cell(&mut tui, Box::new(PolyActNodeCell(update(&owner, status))));
    }
    app.insert_history_cell(
        &mut tui,
        Box::new(PolyActNodeCell(update("other", "abandoned"))),
    );
    let nodes = process_nodes(&app.transcript_cells, &owner).collect::<Vec<_>>();
    assert_eq!(nodes.len(), 1);
    assert_eq!(nodes[0].status, "merged");
    assert_eq!(process_nodes(&app.transcript_cells, "other").count(), 0);
    Ok(())
}

#[tokio::test]
async fn polyact_running_rows_follow_messages_and_restore_history_on_completion() -> Result<()> {
    use crate::app::owned_transcript::tests::attach_thread;
    use crate::app::owned_transcript::tests::buffer_text;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    use crossterm::event::MouseButton;
    use crossterm::event::MouseEvent;
    use crossterm::event::MouseEventKind;
    use ratatui::buffer::Buffer;
    use ratatui::layout::Rect;

    let (mut app, _rx, _ops) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    tui.set_owned_screen(true)?;
    let id = ThreadId::new();
    attach_thread(&mut app, id);
    app.chat_widget.bind_process_mode(id, true);
    let node = |name: &str, status: &str| {
        let mut snap = update(&id.to_string(), status);
        snap.node.id = name.to_string();
        snap.node.thread = match name {
            "#22" => Some("A".into()),
            "#25" => Some("G".into()),
            _ => None,
        };
        Box::new(PolyActNodeCell(snap))
    };
    let draw = |app: &mut App, width: u16| {
        let thread = app.thread_views.current_mut();
        let cells = &thread.transcript_cells;
        let view = &mut thread.transcript_view;
        let area = Rect::new(0, 0, width, 42);
        let mut buf = Buffer::empty(area);
        view.sync_turn_details(cells, true, None);
        view.render(area, &mut buf, cells);
        buffer_text(&buf)
    };
    let order = |text: &str, labels: &[&str]| {
        let mut rest = text;
        for label in labels {
            assert_eq!(text.matches(*label).count(), 1, "{text}");
            rest = rest
                .split_once(*label)
                .unwrap_or_else(|| panic!("expected {label} in {rest}"))
                .1;
        }
    };
    app.insert_history_cell(&mut tui, node("#22", "running"));
    app.insert_history_cell(&mut tui, node("#25", "queued"));
    app.insert_history_cell(
        &mut tui,
        Box::new(history_cell::new_user_prompt(
            "latest prompt".into(),
            Vec::new(),
            Vec::new(),
            Vec::new(),
        )),
    );
    app.insert_history_cell(&mut tui, node("#25", "running"));
    app.insert_history_cell(&mut tui, node("S50", "running"));
    app.insert_history_cell(
        &mut tui,
        Box::new(history_cell::AgentMessageCell::new(
            vec!["latest reply".into()],
            true,
        )),
    );
    let mut revision = node("#22", "running");
    revision.0.node.title = "Revised title".into();
    app.insert_history_cell(&mut tui, revision);
    let screen = draw(&mut app, 96);
    order(
        &screen,
        &[
            "latest prompt",
            "latest reply",
            "A #22",
            "G #25",
            "scheduler S50",
        ],
    );
    assert!(screen.contains("Revised title"));
    let toggle = |app: &mut App, screen: &str| {
        let row = screen.lines().position(|s| s.contains("G #25")).unwrap();
        let thread = app.thread_views.current_mut();
        let action = thread.transcript_view.handle_mouse(
            MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 5,
                row: u16::try_from(row).unwrap(),
                modifiers: crossterm::event::KeyModifiers::NONE,
            },
            &thread.transcript_cells,
        );
        assert!(action.is_some());
    };
    toggle(&mut app, &screen);
    for width in [96, 48, 112] {
        order(
            &draw(&mut app, width),
            &[
                "latest reply",
                "A #22",
                "G #25",
                "private detail",
                "scheduler S50",
            ],
        );
    }
    app.transcript_view.jump_to_latest();
    app.insert_history_cell(&mut tui, node("#25", "uncommitted"));
    app.insert_history_cell(&mut tui, node("#25", "merged"));
    app.insert_history_cell(&mut tui, node("#25", "running"));
    order(
        &draw(&mut app, 96),
        &[
            "G #25",
            "private detail",
            "latest prompt",
            "latest reply",
            "A #22",
            "scheduler S50",
        ],
    );
    // The same disclosure now lives earlier in history. Close it at its
    // new position and ensure a wider reflow does not reopen it.
    let moved = draw(&mut app, 48);
    toggle(&mut app, &moved);
    app.transcript_view.jump_to_latest();
    assert!(!draw(&mut app, 112).contains("private detail"));
    app.insert_history_cell(&mut tui, node("S50", "merged"));
    app.insert_history_cell(&mut tui, node("#22", "cancelled"));
    order(
        &draw(&mut app, 96),
        &[
            "A #22",
            "G #25",
            "latest prompt",
            "scheduler S50",
            "latest reply",
        ],
    );
    assert_eq!(app.process_rows(id).count(), 3);
    assert_eq!(app.process_workers(id).len(), 2);
    assert!(
        !app.transcript_cells
            .iter()
            .any(|cell| cell.as_any().is::<history_cell::polyact::RunningSlot>())
    );
    Ok(())
}

#[tokio::test]
async fn polyact_running_suffix_survives_parallel_revisions_and_stream_consolidation() -> Result<()>
{
    use crate::app::owned_transcript::tests::attach_thread;
    use crate::app_event::ConsolidationScrollbackReflow;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    use crate::pager_overlay::TranscriptOverlay;
    let (mut app, _rx, _ops) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    tui.set_owned_screen(true)?;
    let id = ThreadId::new();
    attach_thread(&mut app, id);
    app.chat_widget.bind_process_mode(id, true);
    app.overlay = Some(Overlay::Transcript(TranscriptOverlay::new(
        app.transcript_cells.clone(),
        app.keymap.pager.clone(),
    )));
    let node = |n: u8, status: &str| {
        let mut snap = update(&id.to_string(), status);
        snap.node.id = format!("#{n}");
        snap.node.thread = Some(char::from(b'A' + n).to_string());
        Box::new(PolyActNodeCell(snap))
    };
    let check = |app: &App, active: Vec<u8>| {
        let Some(Overlay::Transcript(overlay)) = &app.overlay else {
            panic!("missing overlay")
        };
        assert!(overlay.has_same_cells(&app.transcript_cells));
        let suffix = app
            .transcript_cells
            .iter()
            .rev()
            .take_while(|row| history_cell::polyact::is_running(row))
            .map(|row| {
                row.as_any()
                    .downcast_ref::<PolyActNodeCell>()
                    .unwrap()
                    .0
                    .node
                    .id
                    .clone()
            })
            .collect::<Vec<_>>();
        assert_eq!(
            suffix,
            active
                .iter()
                .rev()
                .map(|n| format!("#{n}"))
                .collect::<Vec<_>>()
        );
        assert_eq!(app.process_rows(id).count(), 24);
    };
    for n in 1..=24 {
        app.insert_history_cell(&mut tui, node(n, "running"));
    }
    for n in 0..120 {
        app.insert_history_cell(
            &mut tui,
            Box::new(history_cell::AgentMessageCell::new(
                vec!["first fragment".into()],
                true,
            )),
        );
        let mut row = node(24 - (n % 24), "running");
        row.0.node.title = format!("revision {n}");
        app.insert_history_cell(&mut tui, row);
        let source =
            history_cell::AgentMarkdownCell::new(format!("reply {n}"), app.config.cwd.as_path());
        app.update_history(&mut tui, |view, output| {
            let _ = view.consolidate_agent_message(
                output,
                source,
                2,
                ConsolidationScrollbackReflow::Preserve,
                Some(Box::new(history_cell::AgentMessageCell::new(
                    vec!["last fragment".into()],
                    false,
                ))),
            );
        });
    }
    check(&app, (1..=24).collect());
    assert!(
        !app.transcript_cells
            .iter()
            .any(|cell| cell.as_any().is::<history_cell::AgentMessageCell>())
    );
    let replies = app
        .transcript_cells
        .iter()
        .filter(|cell| cell.as_any().is::<history_cell::AgentMarkdownCell>())
        .filter_map(|cell| cell.copy_source())
        .collect::<Vec<_>>();
    assert_eq!(
        replies,
        (0..120).map(|n| format!("reply {n}")).collect::<Vec<_>>()
    );
    for n in (2..=24).step_by(2).rev() {
        app.insert_history_cell(&mut tui, node(n, "merged"));
    }
    check(&app, (1..=24).step_by(2).collect());
    for n in (1..=24).step_by(2).rev() {
        app.insert_history_cell(&mut tui, node(n, "failed"));
    }
    check(&app, Vec::new());
    let ids = app
        .process_rows(id)
        .map(|row| row.0.node.id.clone())
        .collect::<Vec<_>>();
    assert_eq!(ids, (1..=24).map(|n| format!("#{n}")).collect::<Vec<_>>());
    Ok(())
}

#[tokio::test]
async fn polyact_running_row_survives_switch_and_page_arrival_while_parked() -> Result<()> {
    use crate::app::tests::test_thread_session;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;

    let (mut app, _rx, _ops) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    tui.set_owned_screen(true)?;
    let first = app.thread_view_key(ThreadId::new());
    app.configure_test_thread_quiet(first.thread_id);
    app.chat_widget.bind_process_mode(first.thread_id, true);
    app.scrollback_has_older_history = true;
    let question = |text: &str| history_cell::new_user_prompt(text.into(), vec![], vec![], vec![]);
    app.insert_history_cell(&mut tui, Box::new(question("recent")));
    let mut queued = update(&first.thread_id.to_string(), "queued");
    queued.history_after = Some(2);
    app.insert_history_cell(&mut tui, Box::new(PolyActNodeCell(queued)));
    let second = app.thread_view_key(ThreadId::new());
    let mut widget = ChatWidget::new_with_app_event(
        app.chatwidget_init_for_forked_or_resumed_thread(&mut tui, app.config.clone(), None),
    );
    widget.handle_thread_session_quiet(test_thread_session(
        second.thread_id,
        app.config.cwd.to_path_buf(),
    ));
    widget.bind_process_mode(second.thread_id, true);
    app.insert_attached_widget(second, widget);
    assert!(app.thread_views.switch(second).is_some());
    let node =
        |id: ThreadId, status: &str| Box::new(PolyActNodeCell(update(&id.to_string(), status)));
    app.insert_history_cell(&mut tui, node(second.thread_id, "running"));
    app.insert_history_cell(&mut tui, Box::new(question("another process")));
    // Both Processes use #1. The older page owns the first Process's slot
    // even though the row started running after we switched away.
    let parked = app.thread_views.get_mut(first).unwrap();
    let mut output = HistoryOutput::default();
    parked.insert_history_cell(&mut output, node(first.thread_id, "running"));
    let older: Vec<Arc<dyn HistoryCell>> = vec![
        Arc::new(question("earlier")),
        Arc::new(history_cell::AgentMessageCell::new(
            vec!["answer".into()],
            true,
        )),
    ];
    assert!(!parked.insert_older_page(None, older, vec![], None, &[], false));
    assert!(parked.pending_polyact_history.is_empty());
    assert!(app.thread_views.switch(first).is_some());
    assert!(
        app.transcript_cells
            .last()
            .is_some_and(history_cell::polyact::is_running)
    );
    assert_eq!(app.process_rows(first.thread_id).count(), 1);
    assert_eq!(app.process_rows(second.thread_id).count(), 0);
    assert!(app.thread_views.switch(second).is_some());
    let parked = app.thread_views.get_mut(first).unwrap();
    parked.insert_history_cell(&mut output, node(first.thread_id, "merged"));
    assert!(
        app.transcript_cells
            .last()
            .is_some_and(history_cell::polyact::is_running)
    );
    assert_eq!(app.process_rows(second.thread_id).count(), 1);
    assert!(app.thread_views.switch(first).is_some());
    let rows = app
        .transcript_cells
        .iter()
        .filter_map(|cell| {
            let any = cell.as_any();
            if let Some(node) = any.downcast_ref::<PolyActNodeCell>() {
                Some(node.0.node.status.as_str())
            } else if any.is::<history_cell::AgentMessageCell>() {
                Some("answer")
            } else {
                any.downcast_ref::<history_cell::UserHistoryCell>()
                    .map(|prompt| prompt.message.as_str())
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(rows, ["earlier", "merged", "answer", "recent"]);
    Ok(())
}

#[tokio::test]
async fn polyact_resume_places_each_node_before_its_own_answer() -> Result<()> {
    use crate::app::tests::test_thread_session;
    use crate::history_cell::AgentMessageCell;
    use crate::history_cell::UserHistoryCell;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    let (mut app, _rx, _op_rx) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    tui.set_owned_screen(true)?;
    let id = ThreadId::new();
    let session = test_thread_session(id, app.config.cwd.to_path_buf());
    app.chat_widget.handle_thread_session_quiet(session);
    for question in ["one", "two"] {
        app.insert_history_cell(
            &mut tui,
            Box::new(history_cell::new_user_prompt(
                question.into(),
                Vec::new(),
                Vec::new(),
                Vec::new(),
            )),
        );
        app.insert_history_cell(
            &mut tui,
            Box::new(AgentMessageCell::new(vec!["answer".into()], true)),
        );
    }
    for (node, after) in [("S1", 3), ("#1", 3), ("S2", 3), ("S3", 1), ("#1", 3)] {
        let mut snapshot = update(&id.to_string(), "merged");
        snapshot.node.id = node.into();
        snapshot.history_after = Some(after);
        app.insert_history_cell(&mut tui, Box::new(PolyActNodeCell(snapshot)));
    }
    let order = app
        .transcript_cells
        .iter()
        .filter_map(|cell| {
            let cell = cell.as_any();
            if let Some(row) = cell.downcast_ref::<PolyActNodeCell>() {
                Some(row.0.node.id.as_str())
            } else if cell.is::<UserHistoryCell>() {
                Some("user")
            } else if cell.is::<AgentMessageCell>() {
                Some("answer")
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        ["user", "S1", "#1", "S2", "answer", "user", "S3", "answer"]
    );
    Ok(())
}

#[tokio::test]
async fn polyact_partial_resume_coalesces_revisions_until_each_page_arrives() -> Result<()> {
    use crate::app::tests::test_thread_session;
    use crate::history_cell::AgentMessageCell;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::process_nodes;
    use crate::history_cell::polyact::tests::update;

    let (mut app, _rx, _op_rx) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    tui.set_owned_screen(true)?;
    let id = ThreadId::new();
    let owner = id.to_string();
    let session = test_thread_session(id, app.config.cwd.to_path_buf());
    app.chat_widget.handle_thread_session_quiet(session);
    app.chat_widget.bind_process_mode(id, true);
    app.scrollback_has_older_history = true;
    let question = |text: &str| history_cell::new_user_prompt(text.into(), vec![], vec![], vec![]);
    let answer = || AgentMessageCell::new(vec!["answer".into()], true);
    app.insert_history_cell(&mut tui, Box::new(question("third")));
    app.insert_history_cell(&mut tui, Box::new(answer()));
    for (node, after, status) in [
        ("S1", Some(5), "merged"),
        ("#1", Some(5), "running"),
        ("#1", None, "running"),
        ("S2", Some(3), "merged"),
        ("S3", Some(1), "merged"),
        ("#1", None, "merged"),
        ("#1", Some(5), "running"),
    ] {
        let mut snapshot = update(&owner, status);
        snapshot.node.id = node.into();
        if node.starts_with('S') {
            snapshot.node.thread = None;
        }
        snapshot.history_after = after;
        if after.is_none() && status == "running" {
            snapshot.node.title = "progress update".into();
        }
        app.insert_history_cell(&mut tui, Box::new(PolyActNodeCell(snapshot)));
        if after.is_none() && status == "running" {
            assert_eq!(app.process_workers(id)[0].title, "progress update");
        }
        if status == "running" && node == "#1" && app.pending_polyact_history.len() == 2 {
            assert!(
                app.transcript_cells
                    .last()
                    .is_some_and(history_cell::polyact::is_running)
            );
            assert_eq!(app.process_rows(id).count(), 2);
        }
    }
    assert_eq!(app.pending_polyact_history.len(), 3);
    assert_eq!(process_nodes(&app.transcript_cells, &owner).count(), 1);
    let before = app.process_workers(id);
    assert_eq!(before.len(), 1);
    assert_eq!(before[0].id, "#1");
    assert_eq!(before[0].status, "merged");
    assert_eq!(app.chat_widget.polyact_workers(), Some(before.as_slice()));
    assert_eq!(app.process_rows(id).count(), 4);
    assert!(app.process_workers(ThreadId::new()).is_empty());
    // A new prompt at the tail must not change outstanding page offsets.
    app.insert_history_cell(&mut tui, Box::new(question("fourth")));
    for (question_text, more) in [("second", true), ("first", false)] {
        let cells = vec![
            Arc::new(question(question_text)) as Arc<dyn HistoryCell>,
            Arc::new(answer()),
        ];
        assert!(!app.insert_older_page(None, cells, vec![], None, &[], more));
    }
    assert!(app.pending_polyact_history.is_empty());
    assert_eq!(app.process_workers(id), before);
    let order = app
        .transcript_cells
        .iter()
        .filter_map(|cell| {
            let cell = cell.as_any();
            if let Some(row) = cell.downcast_ref::<PolyActNodeCell>() {
                assert_eq!(row.0.node.status, "merged");
                Some(row.0.node.id.as_str())
            } else if let Some(user) = cell.downcast_ref::<history_cell::UserHistoryCell>() {
                Some(user.message.as_str())
            } else if cell.is::<AgentMessageCell>() {
                Some("answer")
            } else {
                None
            }
        })
        .collect::<Vec<_>>();
    assert_eq!(
        order,
        [
            "first", "S1", "#1", "answer", "second", "S2", "answer", "third", "S3", "answer",
            "fourth"
        ]
    );
    Ok(())
}

#[tokio::test]
async fn viewed_image_links_follow_workspace_locality() -> Result<()> {
    let dir = tempfile::tempdir()?;
    let path = dir.path().join("frame.png");
    image::RgbaImage::new(1, 1).save(&path)?;
    let endpoint = crate::resolve_remote_addr("ws://127.0.0.1:4500")?;
    let (mut app, _, _) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    let local_links = !crate::terminal_capabilities::is_ssh_session();
    for (target, linked) in [
        (AppServerTarget::Embedded, local_links),
        (
            AppServerTarget::LocalDaemon {
                endpoint: endpoint.clone(),
                allow_embedded_fallback: false,
            },
            local_links,
        ),
        (AppServerTarget::Remote { endpoint }, false),
    ] {
        app.app_server_target = target;
        let cell = history_cell::new_view_image_tool_call(
            "view".into(),
            polyact_utils_path_uri::LegacyAppPathString::from_path(&path),
        );
        app.insert_history_cell(&mut tui, Box::new(cell));
        let rows = app
            .transcript_cells
            .last()
            .unwrap()
            .compact_hyperlink_lines(/*width*/ 80);
        assert_eq!(!rows[0].hyperlinks.is_empty(), linked);
    }
    Ok(())
}

#[tokio::test]
async fn owned_clear_resets_navigation_and_retains_one_fresh_header() -> Result<()> {
    let (mut app, _rx, _op_rx) = make_test_app_with_channels().await;
    let mut tui = crate::tui::test_support::make_test_tui()?;
    tui.set_owned_screen(/*owned*/ true)?;
    app.insert_history_cell(
        &mut tui,
        Box::new(PlainHistoryCell::new(vec!["old".into()])),
    );
    app.jump_to_transcript_entry(/*index*/ 0);
    app.reset_transcript_state_after_clear();
    app.queue_clear_ui_header(&mut tui);
    app.queue_clear_ui_header(&mut tui);

    assert_eq!(app.transcript_cells.len(), 1);
    assert_eq!(
        app.transcript_cells[0].display_lines(/*width*/ 80),
        app.clear_ui_header_lines(/*width*/ 80),
    );
    app.chat_widget.set_raw_output_mode(/*enabled*/ true);
    assert_eq!(
        app.transcript_cells[0].raw_lines(),
        app.clear_ui_header_lines(/*width*/ 80),
    );
    assert!(app.transcript_view.is_following());
    assert!(tui.pending_history_lines_for_test().is_empty());
    tui.set_owned_screen(/*owned*/ false)?;
    Ok(())
}
