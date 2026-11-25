use myr::{
    Widget,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseEvent, MouseEventKind},
    focus::{Mode, PaneId},
    keys::{Action, Keymap},
    layout::*,
    logs::{LogEntry, LogPane, LogSettings},
    pane::Presentation,
    ratatui::{Terminal, backend::TestBackend, layout::Rect},
    theme::Theme,
    widget::{Event, Outcome},
};
use std::time::Instant;
const LOGS: PaneId = PaneId("diagnostics");
fn configuration() -> Configuration {
    resolve(
        &PaneCatalog::new(vec![LogPane::spec("diagnostics", LOGS)]).unwrap(),
        &[ScreenSpec::new(
            "main",
            LayoutSpec::new(GridSpec::rows(&[&["diagnostics"]])),
        )],
        &Overrides::default(),
    )
    .unwrap()
}
fn entry(n: usize) -> LogEntry {
    LogEntry {
        id: n.to_string(),
        operation: format!("load-{n:02}"),
        message: format!("Synthetic failure {n}"),
        ..LogEntry::default()
    }
}
fn render(logs: &mut LogPane, settings: &PaneSettings, area: Rect, active: bool) -> Vec<String> {
    let mut terminal = Terminal::new(TestBackend::new(60, 16)).unwrap();
    terminal
        .draw(|frame| {
            logs.draw(
                frame,
                settings,
                Presentation {
                    area,
                    screen: frame.area(),
                    focused: active,
                    active,
                    theme: Theme::new(false),
                },
            )
            .unwrap()
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    if settings.border.value {
        assert_eq!(buffer[(area.x, area.bottom() - 1)].symbol(), "└");
        assert_eq!(buffer[(area.right() - 1, area.bottom() - 1)].symbol(), "┘");
    }
    (0..16)
        .map(|y| (0..60).map(|x| buffer[(x, y)].symbol()).collect())
        .collect()
}
#[test]
fn log_pane_filters_live_snapshots_and_anchors_the_entry_in_fixed_and_floating_regions() {
    let config = configuration();
    let settings = config.screen("main").unwrap().pane(LOGS).unwrap();
    assert_eq!(settings.title.value, "Logs");
    for area in [Rect::new(0, 0, 60, 16), Rect::new(3, 2, 54, 10)] {
        let mut logs = LogPane::new((0..20).map(entry).collect());
        render(&mut logs, settings, area, true);
        logs.event(Event::Action(Action::Filter, 1), Instant::now());
        logs.event(Event::Paste("load".into()), Instant::now());
        logs.event(Event::Action(Action::Down, 7), Instant::now());
        assert_eq!(logs.offset(), 7);
        let before = render(&mut logs, settings, area, true);
        let updated = std::iter::once(entry(20))
            .chain((0..20).map(entry))
            .collect::<Vec<_>>();
        assert!(logs.update(updated.clone(), None));
        assert!(!logs.update(updated, None));
        assert_eq!(logs.query(), "load");
        assert_eq!(logs.filter_input().unwrap().value(), "load");
        assert_eq!(logs.offset(), 10);
        let after = render(&mut logs, settings, area, true);
        let content_width = usize::from(area.right() - 4);
        assert!(
            before[usize::from(area.y + 2)]
                .chars()
                .take(content_width)
                .eq(after[usize::from(area.y + 2)].chars().take(content_width))
        );
        logs.event(
            Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
            Instant::now(),
        );
        assert_eq!(logs.mode(), Mode::Normal);
        logs.event(Event::Action(Action::Filter, 1), Instant::now());
        logs.event(
            Event::Key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
            Instant::now(),
        );
        logs.event(Event::Paste("unmatched".into()), Instant::now());
        assert!(
            render(&mut logs, settings, area, true)
                .join("\n")
                .contains("No matching errors")
        );
        logs.event(
            Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            Instant::now(),
        );
        assert_eq!(logs.query(), "load");
        assert_eq!(logs.offset(), 10);
        assert_eq!(
            logs.event(Event::Action(Action::Escape, 1), Instant::now()),
            Outcome::Message(Action::Escape)
        );
        Keymap::new(logs.bindings(LOGS)).unwrap();
    }
}
#[test]
fn log_pane_handles_wheel_scroll_and_disabled_filter_settings() {
    let config = configuration();
    let settings = config.screen("main").unwrap().pane(LOGS).unwrap();
    let area = Rect::new(0, 0, 60, 16);
    let mut logs = LogPane::new((0..20).map(entry).collect())
        .with_source("Memory only")
        .with_error("Storage offline");
    let text = render(&mut logs, settings, area, true).join("\n");
    assert!(text.contains("Memory only") && text.contains("Storage offline"));
    logs.event(
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: 5,
            row: 5,
            modifiers: KeyModifiers::NONE,
        }),
        Instant::now(),
    );
    let offset = logs.offset();
    assert!(offset > 0);
    logs.event(Event::Action(Action::Filter, 1), Instant::now());
    logs.event(Event::Paste("unmatched".into()), Instant::now());
    logs.configure(&LogSettings {
        filter_enabled: false,
        ..LogSettings::default()
    });
    assert_eq!(logs.mode(), Mode::Filter);
    assert_eq!(logs.query(), "unmatched");
    logs.event(Event::Action(Action::Escape, 1), Instant::now());
    assert_eq!(logs.mode(), Mode::Normal);
    assert_eq!(logs.query(), "");
    assert_eq!(logs.offset(), offset);
    assert!(logs.controls(Theme::new(false)).is_none());
    assert!(
        !logs
            .bindings(LOGS)
            .iter()
            .any(|b| b.action == Action::Filter)
    );
    assert_eq!(
        logs.event(Event::Action(Action::Filter, 1), Instant::now()),
        Outcome::Ignored
    );
}
#[cfg(feature = "layout-config")]
#[test]
fn logs_accept_app_defaults_and_user_presentation_overrides_but_not_collection_settings() {
    use myr::input_area::{InputPresentation, InputScope};
    let catalog = PaneCatalog::new(vec![LogPane::spec("diagnostics", LOGS)]).unwrap();
    let app = parse(
        "app.myr",
        "pane diagnostics {title:'app errors',input:'reserved'} screen main [diagnostics]",
    )
    .unwrap()
    .application(&catalog)
    .unwrap();
    let config = app.resolve(&parse("user.myr", "pane diagnostics {border:false,filter:{location:'screen'},floating:{position:'bottom',height:8}}")
        .unwrap().overrides).unwrap();
    let settings = config.screen("main").unwrap().pane(LOGS).unwrap();
    assert_eq!(settings.title.value, "app errors");
    let widget = settings.widget.get::<LogSettings>().unwrap();
    assert_eq!(widget.input.scope, InputScope::Screen);
    assert_eq!(widget.input.presentation, InputPresentation::Reserved);
    let area = settings.floating.area(Rect::new(0, 0, 60, 16));
    assert_eq!(area, Rect::new(0, 8, 60, 8));
    let mut logs = LogPane::new(vec![entry(1)]);
    settings.widget.configure(&mut logs).unwrap();
    logs.event(Event::Action(Action::Filter, 1), Instant::now());
    logs.event(Event::Paste("load".into()), Instant::now());
    let text = render(&mut logs, settings, area, true);
    assert!(text.join("\n").contains("app errors"));
    assert!(text[15].contains("/ load"));
    let inactive = render(&mut logs, settings, area, false);
    assert!(!inactive[15].contains("/ load"));
    assert_eq!(logs.query(), "load");
    for invalid in [
        "pane diagnostics {entries:[]}",
        "pane diagnostics {file:'log.jsonl'}",
    ] {
        assert!(
            app.resolve(&parse("user.myr", invalid).unwrap().overrides)
                .is_err()
        );
    }
}
