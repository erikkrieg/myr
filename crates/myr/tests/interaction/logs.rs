use myr::{
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Keymap},
    logs::{self, LogEntry, LogView},
    pane::Pane,
    ratatui::{Terminal, backend::TestBackend, layout::Rect},
    theme::{Role, Theme},
};

#[test]
fn diagnostics_keep_host_order_metadata_and_escape_terminal_controls() {
    let theme = Theme::new(true);
    let view = LogView::new(vec![
        LogEntry {
            id: "load-2".into(),
            timestamp: "2026-01-02".into(),
            operation: "record.load".into(),
            context: "request 2".into(),
            message: "failed\x1b[2J\r\nreason".into(),
            details: vec!["trace\nsecond line".into()],
        },
        LogEntry {
            operation: "earlier.save".into(),
            ..LogEntry::default()
        },
    ])
    .with_source("Memory only\x1b[0m")
    .with_error("Persistence unavailable");
    let lines = view.lines(theme);
    let text = lines
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(text.contains("failed\\u{1b}[2J\\r\nreason"));
    assert!(!text.contains('\x1b'));
    assert!(text.contains("Memory only\\u{1b}[0m"));
    assert!(text.find("record.load").unwrap() < text.find("earlier.save").unwrap());
    assert!(text.contains("trace\nsecond line"));
    assert_eq!(lines[0].spans[0].style, theme.style(Role::Muted));
    assert_eq!(lines[1].spans[0].style, theme.style(Role::Negative));
    assert!(
        LogView::new(vec![]).lines(theme)[0]
            .to_string()
            .contains("No background errors")
    );
}

#[test]
fn viewer_composes_with_fixed_and_floating_panes_and_scrolls_wrapped_content() {
    for (width, color) in [(80, false), (120, true)] {
        let theme = Theme::new(color);
        let mut terminal = Terminal::new(TestBackend::new(width, 24)).unwrap();
        let mut view = LogView::new(
            (0..30)
                .map(|n| LogEntry {
                    operation: format!("operation-{n:02}"),
                    message: "A long synthetic failure that wraps on narrow screens. ".repeat(3),
                    ..LogEntry::default()
                })
                .collect(),
        );
        for area in [Rect::new(0, 0, width, 24), Rect::new(3, 2, width - 6, 16)] {
            view.action(Action::First);
            let mut draw = |view: &mut LogView| {
                terminal
                    .draw(|frame| {
                        let body = Pane::new("Diagnostics")
                            .focused(true)
                            .render(frame, area, theme);
                        view.render(frame, body, theme);
                    })
                    .unwrap();
                terminal
                    .backend()
                    .buffer()
                    .content
                    .iter()
                    .map(|cell| cell.symbol())
                    .collect::<String>()
            };
            let top = draw(&mut view);
            assert!(top.contains("operation-00"));
            assert!(top.contains('┃'));
            assert!(view.action(Action::HalfDown));
            assert!(view.offset() > 0);
            assert!(view.action(Action::Last));
            let end = draw(&mut view);
            assert!(end.contains("operation-29"));
            assert!(!end.contains("operation-00"));
            assert!(view.scroll(-3));
            assert!(view.action(Action::First));
            assert_eq!(view.offset(), 0);
            assert!(!view.action(Action::Accept));
        }
    }
    let pane = PaneId("diagnostics");
    let keys = Keymap::new(logs::bindings(pane)).unwrap();
    let context = Context {
        pane,
        kind: Kind::Preview,
        mode: Mode::Normal,
    };
    assert!(keys.active(context).any(|b| b.action == Action::HalfDown));
    assert!(
        !keys
            .active(Context {
                pane: PaneId("other"),
                ..context
            })
            .any(|_| true)
    );
}

#[test]
fn filters_operation_or_message_and_keeps_complete_entries_in_original_order() {
    let entries = vec![
        LogEntry {
            operation: "imports.preview".into(),
            message: "Invalid file".into(),
            details: vec!["full trace retained".into()],
            ..LogEntry::default()
        },
        LogEntry {
            operation: "documents.open".into(),
            message: "Viewer unavailable".into(),
            ..LogEntry::default()
        },
        LogEntry {
            operation: "imports.save".into(),
            message: "Invalid record".into(),
            ..LogEntry::default()
        },
    ];
    for (query, expected) in [
        (
            "",
            vec!["imports.preview", "documents.open", "imports.save"],
        ),
        ("IMPORTS", vec!["imports.preview", "imports.save"]),
        ("invalid", vec!["imports.preview", "imports.save"]),
        ("unavailable", vec!["documents.open"]),
        ("imprvw", vec!["imports.preview"]),
        ("zzzz", vec![]),
    ] {
        let mut view = LogView::new(entries.clone())
            .with_source("File: synthetic.jsonl")
            .with_error("Log storage offline");
        view.action(Action::Filter);
        view.paste(query);
        let text = view
            .lines(Theme::new(true))
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let operations = text
            .lines()
            .filter(|line| entries.iter().any(|e| e.operation == *line))
            .collect::<Vec<_>>();
        assert_eq!(operations, expected, "query: {query}");
        assert!(text.contains("File: synthetic.jsonl") && text.contains("Log storage offline"));
        assert_eq!(
            text.contains("full trace retained"),
            expected.contains(&"imports.preview")
        );
        assert_eq!(text.contains("No matching errors."), expected.is_empty());
    }
}

#[test]
fn filter_accept_and_cancel_preserve_query_viewport_and_input_key_routing() {
    let mut view = LogView::new(
        (0..20)
            .map(|n| LogEntry {
                operation: "imports.preview".into(),
                message: format!("Failure {n}"),
                ..LogEntry::default()
            })
            .collect(),
    );
    let mut terminal = Terminal::new(TestBackend::new(80, 12)).unwrap();
    let mut render = |view: &mut LogView| {
        terminal
            .draw(|frame| view.render(frame, frame.area(), Theme::new(true)))
            .unwrap();
    };
    view.action(Action::Filter);
    view.paste("IMPORTS");
    view.action(Action::Accept);
    assert_eq!(view.mode(), Mode::Normal);
    assert_eq!(view.query(), "IMPORTS");
    render(&mut view);
    view.action(Action::Last);
    let before = view.offset();
    assert!(before > 0);
    view.action(Action::Filter);
    assert_eq!(view.filter_input().unwrap().value(), "IMPORTS");
    view.text(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    view.paste("no-match");
    render(&mut view);
    assert_eq!(view.offset(), 0);
    view.action(Action::Escape);
    assert_eq!(view.mode(), Mode::Normal);
    assert_eq!(view.query(), "IMPORTS");
    assert_eq!(view.offset(), before);
    render(&mut view);
    assert_eq!(view.offset(), before);
    view.action(Action::Filter);
    view.text(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL));
    view.action(Action::Accept);
    assert!(view.query().is_empty());
    assert!(view.filter_input().is_none());

    use myr::keys::{Dispatch, Keys};
    let pane = PaneId("logs");
    let mut bindings = Keymap::standard();
    bindings.extend(logs::bindings(pane));
    let keymap = Keymap::new(bindings).unwrap();
    let mut keys = Keys::default();
    let mut context = Context {
        pane,
        kind: Kind::Preview,
        mode: Mode::Normal,
    };
    let mut press = |context, code| {
        keys.feed(
            &keymap,
            context,
            KeyEvent::new(code, KeyModifiers::NONE),
            std::time::Instant::now(),
        )
    };
    assert!(matches!(
        press(context, KeyCode::Char('/')),
        Dispatch::Action(Action::Filter, _)
    ));
    context.mode = Mode::Filter;
    for c in ['h', 'l', ':', '/', 'j'] {
        assert!(matches!(
            press(context, KeyCode::Char(c)),
            Dispatch::Text(_)
        ));
    }
    assert!(matches!(
        press(context, KeyCode::Enter),
        Dispatch::Action(Action::Accept, _)
    ));
    assert!(matches!(
        press(context, KeyCode::Esc),
        Dispatch::Action(Action::Escape, _)
    ));
    assert_eq!(
        view.controls(Theme::new(true)).spans[0].style,
        Theme::new(true).style(Role::Keybind)
    );
}

fn retained_errors() -> Vec<LogEntry> {
    (1..=20)
        .rev()
        .map(|n| LogEntry {
            id: n.to_string(),
            operation: "records.load".into(),
            message: format!(
                "Failure {n}: {}",
                "This synthetic explanation wraps over several terminal rows. ".repeat(5)
            ),
            details: vec![
                format!("Trace {n}"),
                "source line one\nsource line two".into(),
            ],
            ..LogEntry::default()
        })
        .collect()
}
fn draw_logs(view: &mut LogView, terminal: &mut Terminal<TestBackend>) -> String {
    terminal
        .draw(|frame| view.render(frame, frame.area(), Theme::new(false)))
        .unwrap();
    let buffer = terminal.backend().buffer();
    (0..buffer.area.height)
        .map(|y| {
            (0..buffer.area.width - 2)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        })
        .collect::<Vec<_>>()
        .join("\n")
}

#[test]
fn live_updates_anchor_wrapped_entries_and_filter_cancellation() {
    for width in [80, 120] {
        let mut entries = retained_errors();
        let mut view = LogView::new(entries.clone()).with_source("Memory only");
        let mut terminal = Terminal::new(TestBackend::new(width, 10)).unwrap();
        view.action(Action::Filter);
        view.paste("LOAD");
        view.action(Action::Accept);
        draw_logs(&mut view, &mut terminal);
        view.scroll(5);
        let before = draw_logs(&mut view, &mut terminal);
        let offset = view.offset();
        entries.insert(
            0,
            LogEntry {
                id: "21".into(),
                operation: "records.load".into(),
                message: "New failure".into(),
                ..LogEntry::default()
            },
        );
        assert!(view.update(entries.clone(), Some("Storage temporarily offline".into())));
        assert_eq!(draw_logs(&mut view, &mut terminal), before, "width {width}");
        assert!(view.offset() > offset);
        assert_eq!(view.query(), "LOAD");
        assert!(!view.update(entries.clone(), Some("Storage temporarily offline".into())));

        // Keep an active input, including its caret, while new matching and nonmatching entries arrive.
        view.action(Action::Filter);
        view.text(KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
        entries.insert(
            0,
            LogEntry {
                id: "22".into(),
                operation: "records.save".into(),
                message: "A save failed".into(),
                ..LogEntry::default()
            },
        );
        assert!(view.update(entries.clone(), None));
        assert_eq!(view.mode(), Mode::Filter);
        assert_eq!(draw_logs(&mut view, &mut terminal), before);
        view.text(KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE));
        assert_eq!(view.filter_input().unwrap().value(), "LOAxD");
        assert!(draw_logs(&mut view, &mut terminal).contains("No matching errors"));
        entries.insert(
            0,
            LogEntry {
                id: "23".into(),
                operation: "records.load".into(),
                message: "Another failure".into(),
                ..LogEntry::default()
            },
        );
        view.update(entries, None);
        view.action(Action::Escape);
        assert_eq!(view.query(), "LOAD");
        assert_eq!(draw_logs(&mut view, &mut terminal), before);
    }
}

#[test]
fn live_updates_follow_at_top_and_clamp_when_retention_removes_the_anchor() {
    let mut view = LogView::new(vec![]);
    let mut terminal = Terminal::new(TestBackend::new(80, 10)).unwrap();
    view.action(Action::Filter);
    view.paste("load");
    view.action(Action::Accept);
    draw_logs(&mut view, &mut terminal);
    let mut entries = retained_errors();
    view.update(entries.clone(), None);
    assert_eq!(view.offset(), 0);
    assert!(draw_logs(&mut view, &mut terminal).contains("Failure 20"));
    // Duplicate text still has distinct event identities.
    let mut duplicate = entries[0].clone();
    duplicate.id = "new occurrence".into();
    view.scroll(5);
    let before = draw_logs(&mut view, &mut terminal);
    let offset = view.offset();
    entries.insert(0, duplicate);
    view.update(entries.clone(), None);
    assert_eq!(draw_logs(&mut view, &mut terminal), before);
    assert!(view.offset() > offset);
    view.action(Action::Last);
    draw_logs(&mut view, &mut terminal);
    view.update(
        vec![LogEntry {
            id: "latest".into(),
            operation: "records.load".into(),
            message: "Only retained failure".into(),
            ..LogEntry::default()
        }],
        None,
    );
    assert_eq!(view.offset(), 0);
    assert!(draw_logs(&mut view, &mut terminal).contains("Only retained failure"));
    view.update(vec![], None);
    assert!(draw_logs(&mut view, &mut terminal).contains("No background errors"));
}
