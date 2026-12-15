//! Process sidebar rows share the compact history projection used for mentions.
//! An activation opens a local pager without attaching a backend conversation.

use super::*;
use crate::app::owned_transcript::tests::attach_thread;
use crate::app::owned_transcript::tests::buffer_text;
use crate::app::sidebar::PaneFocus;
use crate::app::sidebar::SidebarContent;
use crate::app::test_support::enable_side_retention;
use crate::app::test_support::side_frame;
use crate::app::tests::make_test_app_with_channels;
use crate::history_cell::polyact::PolyActNodeCell;
use crate::history_cell::polyact::tests::update;
use pretty_assertions::assert_eq;
use ratatui::buffer::Buffer;
use ratatui::layout::Size;

#[tokio::test]
async fn process_sidebar_opens_a_worker_in_the_read_only_pager() -> color_eyre::Result<()> {
    let (mut app, mut events, _ops) = make_test_app_with_channels().await;
    enable_side_retention(&mut app)?;
    let owner = ThreadId::new();
    attach_thread(&mut app, owner);
    app.primary_thread_id = Some(owner);
    app.local_settings.tui.animations = false;
    app.chat_widget.bind_process_mode(owner, true);
    let mut done = update(&owner.to_string(), "merged");
    done.node.id = "#2".into();
    done.node.thread = Some("B".into());
    done.node.title = "Completed title".into();
    done.node.detail = "Hidden B detail".into();
    let mut foreign = update(&ThreadId::new().to_string(), "running");
    foreign.node.thread = Some("C".into());
    foreign.node.title = "Another process".into();
    let mut first = update(&owner.to_string(), "running");
    first.node.activity = Some(vec![
        polyact_protocol::protocol::PolyActActivity::Message {
            text: "Inspecting **paths**.".into(),
        },
        polyact_protocol::protocol::PolyActActivity::Tool {
            name: "exec".into(),
            command: Some("rg paths".into()),
            success: Some(true),
            output: "private detail".into(),
            input_range: None,
            result_range: None,
        },
    ]);
    for entry in [first, done, foreign] {
        app.transcript_cells.push(Arc::new(PolyActNodeCell(entry)));
    }
    app.thread_views.current_mut().refresh_worker_mentions();
    app.sidebar_mut()
        .show(SidebarContent::Chooser, PaneFocus::Sidebar);
    let size = Size::new(180, 26);
    let mut tui = crate::tui::test_support::make_test_tui_with_size(size)?;
    tui.set_owned_screen(true)?;
    for width in [120, 180] {
        let screen = side_frame(&mut app, &mut tui, Size::new(width, size.height))?;
        let sidebar = screen
            .lines()
            .filter_map(|line| line.split_once('│').map(|(_, row)| row))
            .collect::<Vec<_>>()
            .join("\n");
        for visible in [
            "Process",
            "Threads",
            "Inspect parser",
            "#1 · running",
            "1 finished",
        ] {
            assert!(sidebar.contains(visible), "{sidebar}");
        }
        for hidden in [
            "New side chat",
            "Subagents",
            "Completed title",
            "private detail",
            "Another process",
        ] {
            assert!(!sidebar.contains(hidden), "{sidebar}");
        }
    }
    let mut server = Box::pin(crate::start_embedded_app_server_for_picker(&app.config)).await?;
    for code in [KeyCode::Down, KeyCode::Enter] {
        assert!(
            Box::pin(app.handle_sidebar_input(&mut tui, &mut server, &TuiEvent::Key(code.into()),))
                .await
        );
    }
    let action = std::iter::from_fn(|| events.try_recv().ok())
        .find_map(|event| match event {
            AppEvent::PolyActThread(action) => Some(action),
            AppEvent::StartSide { .. } | AppEvent::OpenSidebarAgent { .. } => {
                panic!("a worker must not open a native thread")
            }
            _ => None,
        })
        .expect("a process worker selection");
    assert!(matches!(&action, Action::View { owner: id, worker } if *id == owner && worker == "A"));
    app.handle_polyact_thread_action(&mut tui, &mut server, action);
    assert_eq!(app.chat_widget.thread_id(), Some(owner));
    let Some(Overlay::Static(pager)) = &mut app.overlay else {
        panic!("expected the read-only worker pager");
    };
    let area = Rect::new(0, 0, 96, 28);
    let mut buffer = Buffer::empty(area);
    pager.render(area, &mut buffer);
    let text = buffer_text(&buffer);
    for visible in ["Thread A", "scheduler", "Inspecting paths.", "Ran rg paths"] {
        assert!(text.contains(visible), "{text}");
    }
    for hidden in [
        "private detail",
        "Output of exec",
        "Workspace",
        "Activity",
        "Hidden B detail",
    ] {
        assert!(!text.contains(hidden), "{text}");
    }
    pager.handle_event(
        &mut tui,
        TuiEvent::Key(KeyEvent::new(
            KeyCode::Char('t'),
            crossterm::event::KeyModifiers::CONTROL,
        )),
    )?;
    pager.render(area, &mut buffer);
    let text = buffer_text(&buffer);
    assert!(text.contains("private detail"), "{text}");
    assert!(!text.contains("Hidden B detail"));
    // A pager action only asks. Neither a second Esc nor accepting the
    // default can interrupt the worker. Confirming is bound to this node.
    pager.handle_event(&mut tui, TuiEvent::Key(KeyCode::Esc.into()))?;
    let ask = std::iter::from_fn(|| events.try_recv().ok())
        .find_map(|event| match event {
            AppEvent::PolyActThread(action) => Some(action),
            _ => None,
        })
        .expect("stop prompt");
    assert!(
        matches!(&ask,Action::ConfirmNode{owner:id,worker,node} if *id==owner && worker=="A" && node=="#1")
    );
    app.overlay = None;
    app.handle_polyact_thread_action(&mut tui, &mut server, ask);
    app.chat_widget.handle_key_event(KeyCode::Esc.into());
    let prompt = || Action::ConfirmNode {
        owner,
        worker: "A".into(),
        node: "#1".into(),
    };
    app.handle_polyact_thread_action(&mut tui, &mut server, prompt());
    app.chat_widget.handle_key_event(KeyCode::Enter.into());
    assert!(
        !std::iter::from_fn(|| events.try_recv().ok())
            .any(|event| matches!(event, AppEvent::PolyActThread(Action::Interrupt { .. })))
    );
    app.handle_polyact_thread_action(&mut tui, &mut server, prompt());
    for key in [KeyCode::Down, KeyCode::Enter] {
        app.chat_widget.handle_key_event(key.into());
    }
    let stop = std::iter::from_fn(|| events.try_recv().ok())
        .find_map(|e| match e {
            AppEvent::PolyActThread(action) => Some(action),
            _ => None,
        })
        .expect("confirmed stop");
    assert!(
        matches!(&stop, Action::Interrupt{owner:id,worker,node} if *id==owner && worker=="A" && node=="#1")
    );
    app.transcript_cells.clear();
    let mut next = update(&owner.to_string(), "running");
    next.node.id = "#3".into();
    app.transcript_cells.push(Arc::new(PolyActNodeCell(next)));
    assert!(!app.running_worker_node(owner, "A", "#1"));
    assert!(app.running_worker_node(owner, "A", "#3"));
    app.handle_polyact_thread_action(&mut tui, &mut server, stop);
    server.shutdown().await?;
    Ok(())
}

#[test]
fn process_sidebar_follows_the_selected_worker_across_insertions() {
    let mut pane = crate::app::sidebar::SidebarPane::default();
    let nav = AgentNavigationState::default();
    let worker = |name: &str| polyact::Worker {
        name: name.into(),
        title: "Inspect".into(),
        status: "running".into(),
        id: "#1".into(),
        count: 1,
    };
    pane.sync_agent_rows(&nav, Some(&[worker("B")]));
    pane.choice = 1;
    pane.sync_agent_rows(&nav, Some(&[worker("A"), worker("B")]));
    let tabs = pane.chat_tabs();
    assert_eq!(tabs.worker(pane.choice).expect("selected worker").name, "B");
    assert!(tabs.agent(pane.choice).is_none());
    assert!(tabs.choice(pane.choice).is_none());
    pane.sync_agent_rows(&nav, Some(&[]));
    assert_eq!(pane.choice, 0);
    assert_eq!(pane.chat_tabs().choice_count(), 1);
    pane.sync_agent_rows(&nav, None);
    assert!(pane.chat_tabs().workers.is_none());
}

#[tokio::test]
async fn polyact_esc_only_targets_current_running_workers_and_defaults_to_keep_running() {
    let (mut app, mut events, _ops) = make_test_app_with_channels().await;
    let owner = ThreadId::new();
    for (i, (id, status)) in [
        (owner, "running"),
        (owner, "queued"),
        (owner, "merged"),
        (ThreadId::new(), "running"),
    ]
    .into_iter()
    .enumerate()
    {
        let mut entry = update(&id.to_string(), status);
        entry.node.id = format!("#{}", i + 1);
        app.transcript_cells.push(Arc::new(PolyActNodeCell(entry)));
    }
    let one = app.process_stop_menu(owner, "turn-1", false);
    assert_eq!(one.items.len(), 2);
    assert!(one.items[0].actions.is_empty());
    assert_eq!(one.items[1].name, "Stop A #1");
    one.items[1].actions[0](app.chat_widget.event_sender());
    let all = app.process_stop_menu(owner, "turn-1", true);
    assert_eq!(all.items.len(), 2);
    assert!(all.items[0].actions.is_empty());
    assert!(all.subtitle.unwrap().contains("1 running, 1 queued"));
    all.items[1].actions[0](app.chat_widget.event_sender());
    let mut actions =
        std::iter::from_fn(|| events.try_recv().ok()).filter_map(|event| match event {
            AppEvent::PolyActThread(action) => Some(action),
            _ => None,
        });
    assert!(
        matches!(actions.next(), Some(Action::Interrupt { owner: id, worker, node }) if id == owner && worker == "A" && node == "#1")
    );
    assert!(
        matches!(actions.next(), Some(Action::Stop { owner: id, turn, step: StopStep::InterruptAll }) if id == owner && turn == "turn-1")
    );
    assert!(actions.next().is_none());
}
