// Modified by PolyAct contributors from OpenAI Codex rust-v0.177.4.
//! Cache reuse, bounded lifetime, and invalidation across frames.

use super::*;
use pretty_assertions::assert_eq;
use ratatui::text::Line;
use std::sync::atomic::AtomicUsize;
use std::sync::atomic::Ordering;

#[test]
fn polyact_shimmer_shares_one_tick_and_preserves_running_header_text() {
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    use crate::motion::MotionMode;
    let cells: Vec<Arc<dyn HistoryCell>> = (1..=8)
        .map(|id| {
            let mut event = update("owner", "running");
            event.node.id = format!("#{id}");
            event.node.running_since_ms = Some(chrono::Utc::now().timestamp_millis() - 65_000);
            event.node.current_activity = Some(
                if id % 2 == 0 {
                    "Thinking"
                } else {
                    "Running exec"
                }
                .into(),
            );
            Arc::new(PolyActNodeCell(event)) as Arc<dyn HistoryCell>
        })
        .collect();
    let area = Rect::new(1, 1, 80, 24);
    let mut view = TranscriptView::default();
    let mut buf = Buffer::empty(Rect::new(0, 0, 82, 26));
    view.sync_turn_details(&cells, true, None);
    for motion in [MotionMode::Animated, MotionMode::Reduced] {
        view.node_motion = motion;
        view.render(area, &mut buf, &cells);
        let text = crate::transcript_view::tests::text(&buf);
        assert_eq!(text.matches("Thinking 1m").count(), 4);
        assert_eq!(text.matches("Running exec 1m").count(), 4);
        assert_eq!(
            view.running_clock_delay(&cells),
            Some(if motion == MotionMode::Animated {
                crate::motion::LOADING_FRAME_INTERVAL
            } else {
                std::time::Duration::from_secs(1)
            })
        );
    }
    view.node_motion = MotionMode::Animated;
    view.render(Rect::new(0, 0, 5, 12), &mut buf, &cells);
    assert_ne!(
        view.running_clock_delay(&cells),
        Some(crate::motion::LOADING_FRAME_INTERVAL)
    );
    view.render(Rect::default(), &mut buf, &cells);
    assert_eq!(view.running_clock_delay(&cells), None);
}

#[test]
fn polyact_visible_running_rows_request_shared_refresh_until_finished() {
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    let mut cells: Vec<Arc<dyn HistoryCell>> = (1..=2)
        .map(|id| {
            let mut event = update("owner", "running");
            event.node.id = format!("#{id}");
            event.node.running_since_ms = Some(chrono::Utc::now().timestamp_millis() - id * 60_000);
            Arc::new(PolyActNodeCell(event)) as Arc<dyn HistoryCell>
        })
        .collect();
    let area = Rect::new(0, 0, 80, 10);
    let mut view = TranscriptView::default();
    let mut buf = Buffer::empty(area);
    let tick = Some(std::time::Duration::from_secs(1));
    for remaining in (0..=2).rev() {
        view.sync_turn_details(&cells, true, None);
        buf.reset();
        view.render(area, &mut buf, &cells);
        let rendered = crate::transcript_view::tests::text(&buf);
        assert_eq!(
            view.running_clock_delay(&cells),
            if remaining > 0 { tick } else { None }
        );
        assert_eq!(rendered.matches("running ").count(), remaining);
        if remaining > 0 {
            let row = view.visible.first().expect("running header");
            view.position = Position::Reading(Anchor {
                key: row.key,
                index: row.index,
                offset: 0,
                row_bias: 0,
            });
            view.hold_live_reading(&cells, Arc::clone(&row.layout));
            assert!(view.snapshot().is_none());
            view.jump_to_latest();
            assert!(rendered.contains(&format!("running {remaining}m ")));
            let mut done = update("owner", "merged");
            done.node.id = format!("#{remaining}");
            let replacement: Arc<dyn HistoryCell> = Arc::new(PolyActNodeCell(done));
            view.replace_group(&cells, remaining - 1..remaining, &replacement);
            cells[remaining - 1] = replacement;
        }
    }
}

#[test]
fn polyact_node_disclosure_keeps_its_selection_across_revisions() {
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    let mut cells: Vec<Arc<dyn HistoryCell>> =
        vec![Arc::new(PolyActNodeCell(update("owner", "running")))];
    let area = Rect::new(0, 0, 88, 20);
    let mut view = TranscriptView::default();
    let mut buf = Buffer::empty(area);
    view.sync_turn_details(&cells, true, None);
    view.render(area, &mut buf, &cells);
    let compact = crate::transcript_view::tests::text(&buf);
    assert!(compact.contains("A #1 · running · Inspect parser"));
    assert!(!compact.contains("private detail"));
    assert!(!compact.contains("Show details"));
    let row = (0..area.height)
        .find(|&y| (0..area.width).any(|x| buf[(x, y)].symbol() == "▸"))
        .unwrap();
    assert!(view.toggle_disclosure_at(&cells, 5, row));
    buf.reset();
    view.render(area, &mut buf, &cells);
    assert!(crate::transcript_view::tests::text(&buf).contains("private detail"));
    let replacement: Arc<dyn HistoryCell> = Arc::new(PolyActNodeCell(update("owner", "merged")));
    view.replace_group(&cells, 0..1, &replacement);
    cells[0] = replacement;
    view.sync_turn_details(&cells, true, None);
    buf.reset();
    view.render(area, &mut buf, &cells);
    let updated = crate::transcript_view::tests::text(&buf);
    assert!(updated.contains("A #1 · merged"));
    assert!(updated.contains("private detail"));
}

#[test]
fn polyact_attached_answers_single_page_preserves_long_reply_position() {
    use crate::history_cell::AgentMarkdownCell;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    use crate::transcript_view::tests::text;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    let body = format!("{}Result", "Long paragraph.\n\n".repeat(40));
    let mut scheduler = update("owner", "merged");
    scheduler.node.id = "S2".into();
    scheduler.node.thread = None;
    scheduler.node.detail = format!("Reply: [to user u2 #1] {body}");
    let mut a = update("owner", "merged");
    a.node.answer = Some("**Alpha** detail".into());
    let rows = [PolyActNodeCell(scheduler), PolyActNodeCell(a)];
    let message = AgentMarkdownCell::new(
        format!("{body}\n\n#1:\n**Alpha** detail"),
        std::path::Path::new("."),
    );
    message.bind_attachments(rows.iter());
    let cells: Vec<Arc<dyn HistoryCell>> = vec![Arc::new(message)];
    let mut view = TranscriptView::default();
    let render = |view: &mut TranscriptView| {
        let area = Rect::new(0, 0, 70, 12);
        let mut buf = Buffer::empty(area);
        view.render(area, &mut buf, &cells);
        text(&buf)
    };
    let before = render(&mut view);
    let row = before
        .lines()
        .position(|line| line.contains("Attached answer"))
        .expect("attachment");
    assert!(
        matches!(view.tool_output_at(&cells, 8, row as u16), Some(ViewAction::OpenToolOutput { title, text, markdown_cwd: Some(_) }) if title.contains("A #1") && text == "**Alpha** detail")
    );
    assert_eq!(render(&mut view), before);
    view.handle_key(KeyEvent::new(KeyCode::F(4), KeyModifiers::NONE), &cells);
    assert_eq!(render(&mut view), before);
    assert!(matches!(
        view.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &cells),
        Some(ViewAction::OpenToolOutput {
            markdown_cwd: Some(_),
            ..
        })
    ));
    assert_eq!(render(&mut view), before);
}

#[test]
fn polyact_attached_answers_fold_after_replay_and_expand_independently() {
    use crate::history_cell::AgentMarkdownCell;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    use crate::transcript_view::tests::text;
    let mut scheduler = update("owner", "merged");
    scheduler.node.id = "S29".into();
    scheduler.node.thread = None;
    scheduler.node.detail = "Reply: [to user u8] Findings #1 and #2".into();
    let mut a = update("owner", "merged");
    a.node.answer = Some("Alpha detail".into());
    let mut b = update("owner", "merged");
    b.node.id = "#2".into();
    b.node.thread = Some("B".into());
    b.node.answer = Some("Beta detail".into());
    let rows = [
        PolyActNodeCell(scheduler),
        PolyActNodeCell(a),
        PolyActNodeCell(b),
    ];
    let full = "Findings #1 and #2\n\n#1:\nAlpha detail\n\n#2:\nBeta detail";
    let message = Arc::new(AgentMarkdownCell::new(
        full.to_owned(),
        std::path::Path::new("."),
    ));
    let cells: Vec<Arc<dyn HistoryCell>> = vec![message.clone()];
    let mut view = TranscriptView::default();
    let render = |view: &mut TranscriptView| {
        let area = Rect::new(0, 0, 90, 24);
        let mut buffer = Buffer::empty(area);
        view.render(area, &mut buffer, &cells);
        text(&buffer)
    };
    let toggle = |view: &mut TranscriptView, label: &str| {
        let screen = render(view);
        let row = screen
            .lines()
            .position(|line| line.contains(label))
            .unwrap_or_else(|| panic!("{screen}"));
        assert!(view.toggle_disclosure_at(&cells, 8, row as u16), "{screen}");
    };
    assert!(render(&mut view).contains("Alpha detail"));
    message.bind_attachments(rows.iter());
    assert_eq!(message.copy_source(), Some(full));
    let compact = render(&mut view);
    assert!(compact.contains("Findings #1 and #2"), "{compact}");
    assert!(!compact.contains("Alpha detail") && !compact.contains("Beta detail"));
    toggle(&mut view, "2 attached answers");
    let expanded = render(&mut view);
    assert!(view.is_following());
    let header = expanded
        .lines()
        .position(|line| line.contains("2 attached answers"))
        .unwrap();
    assert!(
        expanded.lines().nth(header + 1).unwrap().contains("A #1"),
        "{expanded}"
    );
    assert!(
        expanded.lines().nth(header + 2).unwrap().contains("B #2"),
        "{expanded}"
    );
    for (node, expected) in [("A #1", "Alpha detail"), ("B #2", "Beta detail")] {
        let row = expanded
            .lines()
            .position(|line| line.contains(node))
            .expect("node");
        assert!(matches!(view.tool_output_at(&cells, 9, row as u16),
            Some(ViewAction::OpenToolOutput { title, text, markdown_cwd: Some(_) })
                if title.contains(node) && text == expected));
        assert_eq!(render(&mut view), expanded);
        assert!(!expanded.contains(expected));
    }
    assert_eq!(message.copy_source(), Some(full));
}

#[test]
fn polyact_node_tools_toggle_independently_of_the_worked_for_row() {
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    use crate::transcript_view::tests::text;
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use polyact_protocol::protocol::{PolyActActivity as Step, PolyActNodeTiming};

    let mut event = update("owner", "merged");
    event.node.timing = Some(PolyActNodeTiming {
        started_at_ms: 1700000000000,
        completed_at_ms: 1700000054000,
    });
    event.node.activity = Some(vec![
        Step::Message {
            text: "Checking **both** locations.".into(),
        },
        Step::Tool {
            name: "exec".into(),
            command: Some("df -h".into()),
            success: Some(true),
            output: "disk".into(),
            input_range: None,
            result_range: None,
        },
        Step::Tool {
            name: "exec".into(),
            command: Some("du -sh .".into()),
            success: Some(false),
            output: "access denied".into(),
            input_range: None,
            result_range: None,
        },
        Step::Message {
            text: "Checking the other drive.".into(),
        },
        Step::Tool {
            name: "exec".into(),
            command: Some("pwd".into()),
            success: Some(true),
            output: "other location".into(),
            input_range: None,
            result_range: None,
        },
    ]);
    event.node.answer = Some("## Storage\n\n| Drive | Size |\n|---|---|\n| D | 32 GB |".into());
    event.node.detail =
        "Question S2: Nodes in progress: none\nPlan: none\nCall exec raw script".into();
    let cells: Vec<Arc<dyn HistoryCell>> = vec![Arc::new(PolyActNodeCell(event))];
    let mut view = TranscriptView::default();
    view.sync_turn_details(&cells, true, None);
    let render = |view: &mut TranscriptView, width| {
        let area = Rect::new(0, 0, width, 40);
        let mut buf = Buffer::empty(area);
        view.render(area, &mut buf, &cells);
        text(&buf)
    };
    let closed = render(&mut view, 100);
    let header = closed
        .lines()
        .position(|line| line.contains("A #1 · Worked for 54s •"))
        .unwrap();
    assert!(view.toggle_disclosure_at(&cells, 4, header as u16));
    let open = render(&mut view, 100);
    assert!(open.contains("Checking both locations."));
    assert!(open.contains("32 GB"));
    assert!(!open.contains("Plan: none") && !open.contains("raw script"));
    assert!(!open.contains("df -h"));
    let group = open
        .lines()
        .position(|line| line.contains("2 tool calls"))
        .unwrap();
    assert!(view.toggle_disclosure_at(&cells, 6, group as u16));
    let tools = render(&mut view, 100);
    assert!(tools.contains("Ran df -h"));
    assert!(tools.contains("access denied"));
    assert!(!tools.contains("other location"));
    assert!(render(&mut view, 56).contains("Ran df -h"));
    for code in [KeyCode::Enter, KeyCode::Down, KeyCode::Enter] {
        view.handle_key(KeyEvent::new(code, KeyModifiers::NONE), &cells);
        render(&mut view, 100);
    }
    let next = render(&mut view, 100);
    assert!(!next.contains("df -h"));
    assert!(!next.contains("other location"));
    let output_row = next
        .lines()
        .position(|line| line.contains("Preview · 1 line"))
        .unwrap();
    assert!(matches!(view.tool_output_at(&cells, 9, output_row as u16),
        Some(ViewAction::OpenToolOutput { text, .. }) if text == "other location"));
    view.handle_key(KeyEvent::new(KeyCode::Down, KeyModifiers::NONE), &cells);
    let before = render(&mut view, 100);
    assert!(
        matches!(view.handle_key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE), &cells),
        Some(ViewAction::OpenToolOutput { text, title, .. }) if text == "other location" && title.contains("A #1 · Preview"))
    );
    assert_eq!(render(&mut view, 100), before);
    assert!(
        cells[0]
            .transcript_lines(100)
            .iter()
            .any(|line| line.to_string().contains("raw script"))
    );
}

#[test]
fn polyact_completed_turn_keeps_one_independent_row_per_node() {
    use crate::history_cell::new_user_prompt;
    use crate::history_cell::polyact::PolyActNodeCell;
    use crate::history_cell::polyact::tests::update;
    let scheduler = |id: &str| {
        let mut value = update("owner", "merged");
        value.node.thread = None;
        value.node.id = id.to_string();
        value.node.title = "Review".into();
        Arc::new(PolyActNodeCell(value))
    };
    let cells: Vec<Arc<dyn HistoryCell>> = vec![
        Arc::new(new_user_prompt(
            "Find the flag".into(),
            vec![],
            vec![],
            vec![],
        )),
        scheduler("S1"),
        Arc::new(PolyActNodeCell(update("owner", "merged"))),
        scheduler("S2"),
        Arc::new(crate::history_cell::PlainHistoryCell::new(vec![
            "Visible reply".into(),
        ])),
        Arc::new(crate::history_cell::FinalMessageSeparator::new(
            Some(1),
            None,
        )),
    ];
    let mut view = TranscriptView::default();
    view.sync_turn_details(&cells, true, None);
    for i in 0..cells.len() {
        assert!(view.turn_row(&cells, i).is_none());
    }
    for width in [106, 64] {
        let area = Rect::new(0, 0, width, 28);
        let mut buf = Buffer::empty(area);
        view.render(area, &mut buf, &cells);
        let text = crate::transcript_view::tests::text(&buf);
        let rows = text
            .lines()
            .filter(|line| line.contains('▸'))
            .collect::<Vec<_>>();
        assert_eq!(rows.len(), 3);
        let first = text
            .lines()
            .position(|line| line.contains("scheduler S1"))
            .unwrap();
        assert!(text.lines().nth(first + 1).unwrap().contains("A #1"));
        assert!(
            text.lines()
                .nth(first + 2)
                .unwrap()
                .contains("scheduler S2")
        );
        assert!(rows[0].contains("scheduler S1"));
        assert!(rows[1].contains("A #1"));
        assert!(rows[2].contains("scheduler S2"));
        assert!(text.contains("Visible reply"));
        assert!(!text.contains("private detail"));
        assert!(!text.contains("3 nodes"));
    }
}

impl TranscriptView {
    pub(crate) fn set_dot_test_size(&mut self, size: Option<(u32, u32)>) {
        self.cache.dot_test_size = Some(size);
    }
}

#[derive(Debug, Default)]
struct Cell {
    renders: AtomicUsize,
    tick: AtomicUsize,
    mutable: bool,
}

impl HistoryCell for Cell {
    fn display_lines(&self, _width: u16) -> Vec<Line<'static>> {
        self.renders.fetch_add(/*val*/ 1, Ordering::Relaxed);
        vec![format!("tick {}", self.tick.load(Ordering::Relaxed)).into()]
    }

    fn raw_lines(&self) -> Vec<Line<'static>> {
        vec![]
    }

    fn has_stable_transcript_height(&self) -> bool {
        !self.mutable
    }

    fn transcript_animation_tick(&self) -> Option<u64> {
        Some(self.tick.load(Ordering::Relaxed) as u64)
    }
}

#[test]
fn layouts_refresh_for_width_animation_geometry_and_mutable_frames() {
    for mutable in [false, true] {
        let cell = Arc::new(Cell {
            mutable,
            ..Cell::default()
        });
        let history = cell.clone() as Arc<dyn HistoryCell>;
        let mut cache = LayoutCache::default();
        let get = |cache: &mut LayoutCache, width| {
            cache.get(
                &history,
                width,
                CellPresentation {
                    bidi_layout: false,
                    summarized: false,
                    separated: false,
                    shares_prompt_background: false,
                    turn_tip_space: false,
                    expanded: false,
                    disclosure: false,
                    detailed: false,
                    image_protocol: None,
                },
                || TextLayout::new(history.transcript_hyperlink_lines(width), width),
            )
        };
        cache.begin_frame(/*viewport_height*/ 24, /*cell_size*/ None);
        get(&mut cache, /*width*/ 20);
        get(&mut cache, /*width*/ 20);
        assert_eq!(cell.renders.load(Ordering::Relaxed), 1);
        cache.begin_frame(/*viewport_height*/ 24, /*cell_size*/ None);
        get(&mut cache, /*width*/ 20);
        assert_eq!(
            cell.renders.load(Ordering::Relaxed),
            1 + usize::from(mutable)
        );
        cell.tick.store(/*val*/ 2, Ordering::Relaxed);
        cache.begin_frame(/*viewport_height*/ 24, /*cell_size*/ None);
        let next = get(&mut cache, /*width*/ 20);
        assert_eq!(next.text(), "tick 2");
        get(&mut cache, /*width*/ 10);
        assert_eq!(
            cell.renders.load(Ordering::Relaxed),
            3 + usize::from(mutable)
        );
        // A document drag wraps cached text across widths. On release, restore
        // width-specific rendering even when the last preview had the same width.
        let before_drag = cell.renders.load(Ordering::Relaxed);
        cache.set_document_resize_preview(/*active*/ true);
        let narrow = get(&mut cache, /*width*/ 4);
        assert!(narrow.row_count() > 1);
        let wide = get(&mut cache, /*width*/ 10);
        assert_eq!(wide.row_count(), 1);
        assert_eq!(cell.renders.load(Ordering::Relaxed), before_drag);
        cache.set_document_resize_preview(/*active*/ false);
        get(&mut cache, /*width*/ 10);
        assert_eq!(cell.renders.load(Ordering::Relaxed), before_drag + 1);
        crate::terminal_palette::with_test_default_colors(
            crate::terminal_probe::DefaultColors {
                fg: (12, 34, 56),
                bg: (65, 43, 21),
            },
            || {
                cache.begin_frame(/*viewport_height*/ 24, /*cell_size*/ None);
                get(&mut cache, /*width*/ 10);
                assert_eq!(
                    cell.renders.load(Ordering::Relaxed),
                    5 + usize::from(mutable)
                );
            },
        );

        let mut renders = cell.renders.load(Ordering::Relaxed);
        for (size, changed) in [
            (Some((10, 20)), true),
            (Some((10, 20)), false),
            (Some((12, 24)), true),
            (None, true),
        ] {
            cache.begin_frame(/*viewport_height*/ 24, size);
            get(&mut cache, /*width*/ 10);
            renders += usize::from(changed || mutable);
            assert_eq!(cell.renders.load(Ordering::Relaxed), renders);
        }
    }
}

#[test]
fn recent_entries_are_reused_and_old_entries_are_evicted() {
    let cells: Vec<_> = (0..100).map(|_| Arc::new(Cell::default())).collect();
    let mut cache = LayoutCache::default();
    cache.begin_frame(/*viewport_height*/ 88, /*cell_size*/ None);
    for cell in &cells {
        let history = cell.clone() as Arc<dyn HistoryCell>;
        cache.get(
            &history,
            /*width*/ 20,
            CellPresentation {
                bidi_layout: false,
                summarized: false,
                separated: false,
                shares_prompt_background: false,
                turn_tip_space: false,
                expanded: false,
                disclosure: false,
                detailed: false,
                image_protocol: None,
            },
            || {
                TextLayout::new(
                    history.transcript_hyperlink_lines(/*width*/ 20),
                    /*width*/ 20,
                )
            },
        );
    }
    cache.begin_frame(/*viewport_height*/ 24, /*cell_size*/ None);
    for index in [99, 98, 0] {
        let history = cells[index].clone() as Arc<dyn HistoryCell>;
        cache.get(
            &history,
            /*width*/ 20,
            CellPresentation {
                bidi_layout: false,
                summarized: false,
                separated: false,
                shares_prompt_background: false,
                turn_tip_space: false,
                expanded: false,
                disclosure: false,
                detailed: false,
                image_protocol: None,
            },
            || {
                TextLayout::new(
                    history.transcript_hyperlink_lines(/*width*/ 20),
                    /*width*/ 20,
                )
            },
        );
    }
    assert_eq!(
        [99, 98, 0].map(|index| cells[index].renders.load(Ordering::Relaxed)),
        [1, 1, 2]
    );
}

#[tokio::test]
async fn local_markdown_images_appear_at_their_labels_in_compact_replies() {
    use crate::history_cell::AgentMarkdownCell;
    use crate::pets::ImageProtocol;
    use crate::transcript_view::tests::text;
    use crate::tui::FrameRequester;
    use crossterm::event::KeyModifiers;
    use crossterm::event::MouseButton;
    use crossterm::event::MouseEvent;
    use crossterm::event::MouseEventKind;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("toolbar final.png");
    image::RgbaImage::new(/*width*/ 1, /*height*/ 1)
        .save(&path)
        .unwrap();
    std::fs::copy(&path, dir.path().join("trailing.png")).unwrap();
    let markdown = format!(
        "![Installed toolbar](<{}>)![](trailing.png)\n\n\
         Before ![two\nlines][toolbar] after.\n\n\
         - ![](toolbar%20final.png) caption\n\n\
         ![remote](https://example.com/t.png) and ![missing](missing.png).\n\n\
         Final ![trailing label](trailing.png)\n\n\
         [toolbar]: toolbar%20final.png",
        url::Url::from_file_path(&path).unwrap()
    );
    let cells: Vec<Arc<dyn HistoryCell>> =
        vec![Arc::new(AgentMarkdownCell::new(markdown, dir.path()))];
    let area = Rect::new(
        /*x*/ 3, /*y*/ 4, /*width*/ 48, /*height*/ 32,
    );
    let mut buf = Buffer::empty(area);
    let mut view = TranscriptView {
        copy_on_select: true,
        ..Default::default()
    };
    let (tx, mut rx) = tokio::sync::broadcast::channel(/*capacity*/ 1);
    let frames = FrameRequester::new(tx);
    view.render(area, &mut buf, &cells);
    let original = view.layout(&cells, /*index*/ 0).unwrap();
    assert!(text(&buf).contains("Installed toolbar"));

    view.image_protocol = Some(ImageProtocol::Kitty);
    view.render(area, &mut buf, &cells);
    tokio::time::timeout(std::time::Duration::from_secs(/*secs*/ 10), async {
        while view.image_placements().len() < 5 {
            view.request_visible_images(&frames, async { true });
            rx.recv().await.unwrap();
            view.render(area, &mut buf, &cells);
        }
    })
    .await
    .unwrap();
    for placement in view.image_placements() {
        buf[(placement.area.x, placement.area.y)].set_symbol("▣");
    }
    let displayed = crate::terminal_hyperlinks::strip_osc8(&text(&buf));
    let layout = view.layout(&cells, /*index*/ 0).unwrap();
    assert_eq!(layout.text(), original.text());
    let search = Arc::clone(&layout).for_search();
    assert_eq!(search.row_count(), original.row_count());
    assert_eq!(images::regions(&search).count(), 0);
    assert!(search.has_markdown_images);
    assert_eq!(images::regions(&layout.rewrap(/*width*/ 1)).count(), 0);

    let preview = view.image_placements().last().unwrap().area;
    assert_eq!(preview.height, 1);
    let before = (preview.x, preview.y - 1);
    for (column, expected) in [
        (preview.right() - 1, "Final "),
        (preview.right(), "Final trailing label"),
        (preview.right() + 2, "Final trailing label"),
    ] {
        let after = (column, preview.y);
        for (from, to) in [(before, after), (after, before)] {
            for (kind, (column, row)) in [
                (MouseEventKind::Down(MouseButton::Left), from),
                (MouseEventKind::Drag(MouseButton::Left), to),
            ] {
                view.handle_mouse(
                    MouseEvent {
                        kind,
                        column,
                        row,
                        modifiers: KeyModifiers::NONE,
                    },
                    &cells,
                );
            }
            let Some(ViewAction::CopyOnSelect(copied)) = view.handle_mouse(
                MouseEvent {
                    kind: MouseEventKind::Up(MouseButton::Left),
                    column: to.0,
                    row: to.1,
                    modifiers: KeyModifiers::NONE,
                },
                &cells,
            ) else {
                panic!("expected a copy on release for {from:?} → {to:?}");
            };
            assert_eq!(copied, expected, "{from:?} → {to:?}");
        }
    }
    insta::assert_snapshot!("inline_markdown_images", displayed.trim_end());
}

#[tokio::test]
async fn inspected_photo_requires_its_own_local_workspace_even_with_a_cached_namesake() {
    use crate::history_cell::new_view_image_tool_call;
    use crate::pets::ImageProtocol;
    use polyact_utils_path_uri::LegacyAppPathString;

    let dir = tempfile::tempdir().unwrap();
    let photo = dir.path().join("photo.jpg");
    image::RgbImage::new(16, 16).save(&photo).unwrap();
    let (frames, mut rx) = crate::tui::FrameRequester::test_channel();
    let area = Rect::new(0, 0, 48, 12);
    let mut buf = Buffer::empty(area);
    let mut view = TranscriptView {
        detailed: true,
        image_protocol: Some(ImageProtocol::Kitty),
        ..Default::default()
    };
    // Two threads on the same daemon inspect the same path on different executors.
    for (local, expected) in [(true, 1), (false, 0)] {
        let cells: [Arc<dyn HistoryCell>; 1] = [Arc::new(new_view_image_tool_call(
            "view-call".into(),
            LegacyAppPathString::from_string(photo.to_string_lossy().into_owned()),
        ))];
        view.render(area, &mut buf, &cells);
        assert!(view.image_placements().is_empty());
        view.request_visible_images(&frames, async move { local });
        rx.recv().await.unwrap();
        view.render(area, &mut buf, &cells);
        assert_eq!(view.image_placements().len(), expected);
    }
}

#[tokio::test]
async fn retained_sixel_layouts_follow_cell_size_during_selection_and_find() {
    use crate::history_cell::new_image_generation_call;
    use crate::pets::ImageProtocol;
    use polyact_utils_absolute_path::AbsolutePathBuf;

    async fn load_preview(view: &mut TranscriptView) {
        let (frames, mut rx) = crate::tui::FrameRequester::test_channel();
        view.request_visible_images(&frames, async { true });
        tokio::time::timeout(std::time::Duration::from_secs(/*secs*/ 5), rx.recv())
            .await
            .expect("image should become loadable with measured dimensions")
            .unwrap();
    }

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("generated.png");
    image::RgbImage::new(80, 60).save(&path).unwrap();
    let cells: Vec<Arc<dyn HistoryCell>> = vec![Arc::new(new_image_generation_call(
        "call".into(),
        "completed",
        Some("A preview".into()),
        Some(AbsolutePathBuf::try_from(path).unwrap()),
    ))];
    let area = Rect::new(
        /*x*/ 0, /*y*/ 0, /*width*/ 80, /*height*/ 20,
    );
    let mut buf = Buffer::empty(area);
    for (find, measured) in [(false, true), (true, true), (false, false), (true, false)] {
        let mut view = TranscriptView {
            image_protocol: Some(ImageProtocol::Sixel),
            cell_size: measured.then_some((10, 20)),
            ..TranscriptView::default()
        };
        if measured {
            view.render(area, &mut buf, &cells);
            load_preview(&mut view).await;
        }
        view.render(area, &mut buf, &cells);
        let key = EntryKey::cell(&cells[0]);
        let held = if find {
            view.begin_search();
            view.paste_search("Generated");
            view.advance_search(&cells);
            view.search.match_layout(key).unwrap()
        } else {
            view.begin_selection(&cells, /*column*/ 4, /*row*/ 0, /*clicks*/ 2);
            Arc::clone(&view.snapshot().unwrap().pinned[&key])
        };
        assert_eq!(held.visible_image().is_some(), measured);

        view.cell_size = None;
        view.render(area, &mut buf, &cells);
        let layout = view.layout(&cells, /*index*/ 0).unwrap();
        assert_eq!(layout.text(), held.text());
        assert_eq!(layout.row_count(), layout.text_row_count());
        assert!(view.image_placements().is_empty());

        view.cell_size = Some((10, 20));
        view.render(area, &mut buf, &cells);
        if !measured {
            load_preview(&mut view).await;
            view.render(area, &mut buf, &cells);
        }
        assert_eq!(view.image_placements().len(), 1);
    }
}

#[tokio::test]
async fn fullscreen_image_previews_follow_layout_without_entering_text_surfaces() {
    use crate::history_cell::new_image_generation_call;
    use crate::history_cell::new_view_image_tool_call;
    use crate::pets::ImageProtocol;
    use polyact_utils_absolute_path::AbsolutePathBuf;
    use polyact_utils_path_uri::LegacyAppPathString;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("artifact.png");
    image::RgbaImage::from_pixel(480, 160, image::Rgba([255, 0, 0, 255]))
        .save(&path)
        .unwrap();
    // The square needs 36 MiB at full resolution, above the preview budget.
    let square_path = dir.path().join("generated.jpg");
    image::RgbImage::new(3584, 3584).save(&square_path).unwrap();
    let cells: Vec<Arc<dyn HistoryCell>> = vec![
        Arc::new(new_view_image_tool_call(
            "view-call".to_string(),
            LegacyAppPathString::from_string(path.to_string_lossy().into_owned()),
        )),
        Arc::new(
            crate::history_cell::AgentMarkdownCell::new(
                "Here is the image.".to_string(),
                dir.path(),
            )
            .with_phase(Some(polyact_protocol::models::MessagePhase::FinalAnswer)),
        ),
        Arc::new(new_image_generation_call(
            "image-call".to_string(),
            "completed",
            Some("A square".to_string()),
            Some(AbsolutePathBuf::try_from(square_path.clone()).unwrap()),
        )),
        Arc::new(crate::history_cell::FinalMessageSeparator::new(
            Some(2),
            /*runtime_metrics*/ None,
        )),
    ];
    let area = Rect::new(
        /*x*/ 0, /*y*/ 0, /*width*/ 140, /*height*/ 40,
    );
    let frame = |buf: &Buffer| {
        let uri = url::Url::from_file_path(&path).unwrap().to_string();
        crate::transcript_view::tests::text(buf)
            .replace(&uri, "file:///workspace/artifact.png")
            .replace(path.to_str().unwrap(), "/workspace/artifact.png")
            .trim_end()
            .to_string()
    };
    let mut view = TranscriptView::default();
    let mut buf = Buffer::empty(area);
    view.render(area, &mut buf, &cells);
    let text_only = buf.clone();
    view.image_protocol = Some(ImageProtocol::Kitty);
    view.render(area, &mut buf, &cells);
    view.sync_turn_details(&cells, /*enabled*/ true, /*active*/ None);
    view.render(area, &mut buf, &cells);
    let (frames, mut rx) = crate::tui::FrameRequester::test_channel();
    view.request_visible_images(&frames, async { true });
    rx.recv().await.unwrap();
    view.render(area, &mut buf, &cells);
    let collapsed = frame(&buf);
    let collapsed_areas: Vec<_> = view.image_placements().iter().map(|p| p.area).collect();
    assert_eq!(collapsed_areas.len(), 1);
    assert!(
        collapsed.find("Here is the image.").unwrap() < collapsed.find("Generated image").unwrap()
    );
    assert_eq!(collapsed_areas[0].x, area.x + 2);
    assert!(collapsed_areas[0].height > 6);
    view.sync_turn_details(&cells, /*enabled*/ false, /*active*/ None);
    view.render(area, &mut buf, &cells);
    // Find may request full text, but only manual expansion may reveal inspected pixels.
    assert!(
        view.entry_layout(&cells, /*index*/ 0, /*full_content*/ true)
            .unwrap()
            .image
            .is_none()
    );

    // An inspected image only appears after its existing activity control is expanded.
    assert!(view.toggle_disclosure_at(&cells, /*column*/ 4, /*row*/ 1));
    view.image_protocol = None;
    view.render(area, &mut buf, &cells);
    let text: Vec<_> = (0..cells.len())
        .map(|index| view.layout(&cells, index).unwrap().text().to_string())
        .collect();
    view.image_protocol = Some(ImageProtocol::Kitty);
    view.render(area, &mut buf, &cells);
    view.request_visible_images(&frames, async { true });
    rx.recv().await.unwrap();
    view.render(area, &mut buf, &cells);
    let expanded_areas: Vec<_> = view.image_placements().iter().map(|p| p.area).collect();
    insta::assert_snapshot!(
        "fullscreen_image_artifact_rows",
        format!(
            "Collapsed inspection / generated output\n{collapsed}\nGraphics: {collapsed_areas:?}\n\nExpanded inspection / generated output\n{}\nGraphics: {expanded_areas:?}",
            frame(&buf)
        )
    );
    for index in [0, 2] {
        let expected = &text[index];
        let layout = view.layout(&cells, index).unwrap();
        assert_eq!(layout.text(), expected);
        let pinned_narrow = layout.rewrap(/*width*/ 8);
        assert!(pinned_narrow.visible_image().is_none());
        let pinned_restored = pinned_narrow.rewrap(area.width);
        assert_eq!(pinned_restored.row_count(), layout.row_count());
        assert!(pinned_restored.visible_image().is_some());
    }
    // Short, inset viewports may begin in an image. Its placement stays inside the viewport.
    let short = Rect::new(
        /*x*/ 7, /*y*/ 5, /*width*/ 16, /*height*/ 5,
    );
    view.jump_to_latest();
    view.render(short, &mut Buffer::empty(short), &cells);
    let placements = view.image_placements();
    assert!(!placements.is_empty());
    assert!(
        placements
            .iter()
            .all(|placement| short.contains(placement.area.as_position())
                && placement.area.right() <= short.right()
                && placement.area.bottom() <= short.bottom())
    );

    view.render(area, &mut buf, &cells);
    let control_row = view
        .visible
        .iter()
        .position(|visible| visible.layout.disclosure_row() == Some(visible.row))
        .unwrap() as u16;
    assert!(view.toggle_disclosure_at(&cells, /*column*/ 4, control_row));
    view.render(area, &mut buf, &cells);

    // Raw mode and unsupported terminals reserve no rows, even after rich previews were cached.
    view.jump_to_latest();
    view.set_presentation(/*detailed*/ false, HistoryRenderMode::Raw);
    view.render(area, &mut buf, &cells);
    assert!((0..cells.len()).all(|index| view.layout(&cells, index).unwrap().image.is_none()));
    view.set_presentation(/*detailed*/ false, HistoryRenderMode::Rich);
    view.image_protocol = None;
    view.render(area, &mut buf, &cells);
    assert_eq!(buf, text_only);

    // Resumed sessions with a deleted file fall back to the original text entry.
    std::fs::remove_file(&path).unwrap();
    std::fs::remove_file(&square_path).unwrap();
    view.image_protocol = Some(ImageProtocol::Kitty);
    view.render(area, &mut buf, &cells);
    assert_eq!(buf, text_only);
    assert!(view.image_placements().is_empty());

    // Only JPEG gets the scaled fallback. An oversized PNG keeps the text label.
    image::RgbImage::new(4000, 3000)
        .save_with_format(&square_path, image::ImageFormat::Png)
        .unwrap();
    view.image_protocol = None;
    view.render(area, &mut buf, &cells);
    view.image_protocol = Some(ImageProtocol::Kitty);
    view.render(area, &mut buf, &cells);
    view.request_visible_images(&frames, async { true });
    rx.recv().await.unwrap();
    view.render(area, &mut buf, &cells);
    assert_eq!(buf, text_only);
    assert!(view.image_placements().is_empty());
}

#[tokio::test]
async fn closed_find_keeps_expanded_tool_text_when_sixel_geometry_changes() {
    use crate::history_cell::new_image_generation_call;
    use crate::pets::ImageProtocol;
    use crossterm::event::KeyCode;
    use polyact_utils_absolute_path::AbsolutePathBuf;

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("generated.png");
    image::RgbImage::new(80, 60).save(&path).unwrap();
    let cells: Vec<Arc<dyn HistoryCell>> = vec![Arc::new(new_image_generation_call(
        "call".into(),
        "completed",
        Some("geometry needle".into()),
        Some(AbsolutePathBuf::try_from(path).unwrap()),
    ))];
    let area = Rect::new(
        /*x*/ 0, /*y*/ 0, /*width*/ 80, /*height*/ 20,
    );
    let mut buf = Buffer::empty(area);
    for keep_selecting in [true, false] {
        let mut view = TranscriptView {
            image_protocol: Some(ImageProtocol::Sixel),
            cell_size: Some((10, 20)),
            ..TranscriptView::default()
        };
        view.render(area, &mut buf, &cells);
        assert!(view.begin_select_mode(&cells));
        view.handle_key(KeyCode::Char('/').into(), &cells).unwrap();
        assert!(view.paste_search("geometry needle"));
        while view.advance_search(&cells) {}
        view.handle_key(KeyCode::Enter.into(), &cells).unwrap();
        view.render(area, &mut buf, &cells);
        let key = EntryKey::cell(&cells[0]);
        let expanded = view.search.match_layout(key).unwrap().text().to_owned();
        assert!(expanded.contains("geometry needle"));
        assert!(!view.detailed);
        view.handle_key(KeyCode::Char('q').into(), &cells).unwrap();
        assert!(!view.search.is_active());
        assert_eq!(view.snapshot().unwrap().pinned[&key].text(), expanded);
        if keep_selecting {
            assert!(view.begin_select_mode(&cells));
            assert_eq!(view.layout(&cells, /*index*/ 0).unwrap().text(), expanded);
        }
        let offsets = view
            .selection
            .as_ref()
            .map(|selection| (selection.start.offset, selection.end.offset));

        for size in [None, Some((12, 24)), Some((10, 20))] {
            view.cell_size = size;
            view.render(area, &mut buf, &cells);
            let layout = view.layout(&cells, /*index*/ 0).unwrap();
            assert_eq!(
                layout.text(),
                expanded,
                "pinned expanded image text must survive geometry changes"
            );
            assert_eq!(
                view.selection
                    .as_ref()
                    .map(|selection| { (selection.start.offset, selection.end.offset) }),
                offsets
            );
            if let Some(size) = size {
                let (frames, mut rx) = crate::tui::FrameRequester::test_channel();
                view.request_visible_images(&frames, async { true });
                tokio::time::timeout(std::time::Duration::from_secs(/*secs*/ 5), rx.recv())
                    .await
                    .expect("retained tool image should reload at the new size")
                    .unwrap();
                view.render(area, &mut buf, &cells);
                let layout = view.layout(&cells, /*index*/ 0).unwrap();
                let image = layout.visible_image().expect("refitted retained image");
                assert_eq!((image.cell_width, image.cell_height), size);
                assert_eq!(layout.text(), expanded);
            } else {
                assert!(layout.visible_image().is_none());
                assert_eq!(layout.row_count(), layout.text_row_count());
                assert!(view.image_placements().is_empty());
            }
        }
    }
}

#[tokio::test]
async fn retained_kitty_images_follow_cell_size_during_and_after_selection() {
    use crate::history_cell::new_image_generation_call;
    use crate::pets::ImageProtocol;
    use crossterm::event::KeyCode;
    use polyact_utils_absolute_path::AbsolutePathBuf;

    async fn load_preview(view: &mut TranscriptView) {
        let (frames, mut rx) = crate::tui::FrameRequester::test_channel();
        view.request_visible_images(&frames, async { true });
        tokio::time::timeout(std::time::Duration::from_secs(/*secs*/ 5), rx.recv())
            .await
            .expect("retained Kitty image should load at the frame dimensions")
            .unwrap();
    }

    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("generated.png");
    image::RgbImage::new(80, 96).save(&path).unwrap();
    let cells: Vec<Arc<dyn HistoryCell>> = vec![Arc::new(new_image_generation_call(
        "call".into(),
        "completed",
        Some("geometry needle".into()),
        Some(AbsolutePathBuf::try_from(path).unwrap()),
    ))];
    let area = Rect::new(
        /*x*/ 0, /*y*/ 0, /*width*/ 80, /*height*/ 20,
    );
    let mut buf = Buffer::empty(area);
    for protocol in [ImageProtocol::Kitty, ImageProtocol::KittyLocalFile] {
        let mut view = TranscriptView {
            image_protocol: Some(protocol),
            cell_size: Some((8, 16)),
            ..TranscriptView::default()
        };
        view.render(area, &mut buf, &cells);
        load_preview(&mut view).await;
        view.render(area, &mut buf, &cells);
        assert!(view.begin_select_mode(&cells));
        view.handle_key(KeyCode::Char('/').into(), &cells).unwrap();
        assert!(view.paste_search("geometry needle"));
        while view.advance_search(&cells) {}
        view.handle_key(KeyCode::Enter.into(), &cells).unwrap();
        view.render(area, &mut buf, &cells);
        let key = EntryKey::cell(&cells[0]);
        let held = view.search.match_layout(key).unwrap();
        let expanded = held.text().to_owned();
        assert!(held.visible_image().is_some());
        for (size, close_find, selecting) in [
            (Some((12, 24)), false, true),
            (None, true, true),
            (Some((8, 16)), false, false),
        ] {
            if close_find {
                view.handle_key(KeyCode::Char('q').into(), &cells).unwrap();
                assert!(!view.search.is_active());
                assert!(view.begin_select_mode(&cells));
            } else if !selecting {
                view.handle_key(KeyCode::Char('q').into(), &cells).unwrap();
            }
            view.cell_size = size;
            view.render(area, &mut buf, &cells);
            let layout = view.layout(&cells, /*index*/ 0).unwrap();
            assert_eq!(
                layout.tool_image.as_ref().unwrap().cell_size,
                size,
                "retained Kitty image request must use the frame dimensions"
            );
            if layout.visible_image().is_none() {
                load_preview(&mut view).await;
                view.render(area, &mut buf, &cells);
            }
            let layout = view.layout(&cells, /*index*/ 0).unwrap();
            let image = layout.visible_image().unwrap();
            let pixels = size.unwrap_or((8, 16));
            assert_eq!((image.cell_width, image.cell_height), pixels);
            assert_eq!(u32::from(image.rows), 96_u32.div_ceil(pixels.1));
            assert_eq!(layout.text(), expanded);
        }
    }
}

#[tokio::test]
async fn retained_tool_images_refit_after_width_changes() {
    check_retained_tool_image_refresh(/*replace_file*/ false).await;
}

#[tokio::test]
async fn retained_tool_images_reload_after_file_changes() {
    check_retained_tool_image_refresh(/*replace_file*/ true).await;
}

async fn check_retained_tool_image_refresh(replace_file: bool) {
    use crate::history_cell::new_image_generation_call;
    use crate::pets::ImageProtocol;
    use crossterm::event::KeyCode;
    use polyact_utils_absolute_path::AbsolutePathBuf;

    async fn load_preview(view: &mut TranscriptView) {
        let (frames, mut rx) = crate::tui::FrameRequester::test_channel();
        view.request_visible_images(&frames, async { true });
        tokio::time::timeout(std::time::Duration::from_secs(/*secs*/ 5), rx.recv())
            .await
            .expect("retained tool preview should load")
            .unwrap();
    }

    for protocol in [
        ImageProtocol::Sixel,
        ImageProtocol::Kitty,
        ImageProtocol::KittyLocalFile,
    ] {
        for state in ["find", "selection", "reading"] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("generated.png");
            image::RgbImage::from_pixel(640, 96, image::Rgb([255, 0, 0]))
                .save(&path)
                .unwrap();
            let cells: Vec<Arc<dyn HistoryCell>> = vec![Arc::new(new_image_generation_call(
                "call".into(),
                "completed",
                Some("geometry needle".into()),
                Some(AbsolutePathBuf::try_from(path.clone()).unwrap()),
            ))];
            let mut view = TranscriptView {
                image_protocol: Some(protocol),
                cell_size: Some((8, 16)),
                ..TranscriptView::default()
            };
            let area = Rect::new(
                /*x*/ 0, /*y*/ 0, /*width*/ 80, /*height*/ 30,
            );
            let mut buf = Buffer::empty(area);
            view.render(area, &mut buf, &cells);
            load_preview(&mut view).await;
            view.render(area, &mut buf, &cells);
            assert!(view.begin_select_mode(&cells));
            view.handle_key(KeyCode::Char('/').into(), &cells).unwrap();
            assert!(view.paste_search("geometry needle"));
            while view.advance_search(&cells) {}
            view.handle_key(KeyCode::Enter.into(), &cells).unwrap();
            view.render(area, &mut buf, &cells);
            let expanded = view.layout(&cells, /*index*/ 0).unwrap().text().to_owned();
            assert!(expanded.contains("geometry needle"));
            if state != "find" {
                view.handle_key(KeyCode::Char('q').into(), &cells).unwrap();
                assert!(!view.search.is_active());
                if state == "selection" {
                    assert!(view.begin_select_mode(&cells));
                }
            }
            let offsets = view
                .selection
                .as_ref()
                .map(|s| (s.start.offset, s.end.offset));
            if replace_file {
                image::RgbImage::from_pixel(320, 192, image::Rgb([0, 0, 255]))
                    .save(&path)
                    .unwrap();
                view.render(area, &mut buf, &cells);
                assert!(
                    view.layout(&cells, /*index*/ 0)
                        .unwrap()
                        .visible_image()
                        .is_none(),
                    "retained preview must invalidate changed image files"
                );
                load_preview(&mut view).await;
                view.render(area, &mut buf, &cells);
                let layout = view.layout(&cells, /*index*/ 0).unwrap();
                let image = layout.visible_image().expect("updated file preview");
                assert_eq!(*image.pixels.get_pixel(0, 0), image::Rgba([0, 0, 255, 255]));
                assert_eq!(layout.text(), expanded);
            } else {
                let mut previous_columns = 0;
                for width in [12, 40] {
                    let narrow = Rect { width, ..area };
                    view.render(narrow, &mut buf, &cells);
                    let layout = view.layout(&cells, /*index*/ 0).unwrap();
                    let image = layout
                        .visible_image()
                        .expect("retained preview must refit after width-only resize");
                    assert!(image.columns <= width - 2);
                    assert!(image.columns > previous_columns);
                    previous_columns = image.columns;
                    assert_eq!(layout.text(), expanded);
                    let again = view.layout(&cells, /*index*/ 0).unwrap();
                    assert!(
                        Arc::ptr_eq(image, again.visible_image().unwrap()),
                        "unchanged fitted pixels should be reused"
                    );
                }
            }
            assert_eq!(
                view.selection
                    .as_ref()
                    .map(|s| (s.start.offset, s.end.offset)),
                offsets
            );
            assert_eq!(view.search.is_active(), state == "find");
        }
    }
}
