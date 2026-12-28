use myr::{
    Widget,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    focus::{Mode, PaneId},
    history::{HistoryEntry, HistoryPane, HistoryResult, HistorySettings},
    keys::{Action, Keymap},
    layout::*,
    pane::Presentation,
    ratatui::{
        Terminal,
        backend::TestBackend,
        layout::{Position, Rect},
    },
    theme::Theme,
    widget::{Event, Outcome},
};
use std::time::Instant;
const HISTORY: PaneId = PaneId("visits");
fn configuration() -> Configuration {
    resolve(
        &PaneCatalog::new(vec![HistoryPane::<usize>::spec("visits", HISTORY)]).unwrap(),
        &[ScreenSpec::new(
            "main",
            LayoutSpec::new(GridSpec::rows(&[&["visits"]])),
        )],
        &Overrides::default(),
    )
    .unwrap()
}
fn entry(id: usize) -> HistoryEntry<usize> {
    HistoryEntry {
        id,
        title: format!("Visit {id:02}"),
        context: format!("record {id}"),
        is_current: id == 2,
    }
}
fn render(history: &mut HistoryPane<usize>, settings: &PaneSettings, area: Rect) -> String {
    let mut terminal = Terminal::new(TestBackend::new(80, 18)).unwrap();
    terminal
        .draw(|frame| {
            history
                .draw(
                    frame,
                    settings,
                    Presentation {
                        area,
                        screen: frame.area(),
                        focused: true,
                        active: true,
                        theme: Theme::new(true),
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
    buffer.content().iter().map(|c| c.symbol()).collect()
}
fn action(history: &mut HistoryPane<usize>, action: Action) -> Outcome<HistoryResult<usize>> {
    history.event(Event::Action(action, 1), Instant::now())
}
#[test]
fn history_uses_app_order_and_context_and_returns_a_stable_visit_identity() {
    let config = configuration();
    let settings = config.screen("main").unwrap().pane(HISTORY).unwrap();
    for area in [Rect::new(0, 0, 80, 18), Rect::new(3, 2, 74, 12)] {
        let mut history =
            HistoryPane::new(vec![entry(9), entry(2), entry(5)], Theme::new(true)).unwrap();
        assert_eq!(history.selected(), Some(&2));
        let text = render(&mut history, settings, area);
        assert!(text.find("Visit 09").unwrap() < text.find("Visit 02").unwrap());
        assert!(text.contains("Current") && text.contains("record 5"));
        assert!(!text.contains("Screen") && !text.contains("Status"));
        action(&mut history, Action::Filter);
        history.event(Event::Paste("record 5".into()), Instant::now());
        let text = render(&mut history, settings, area);
        assert!(text.contains("Visit 05") && !text.contains("Visit 09"));
        assert_eq!(action(&mut history, Action::Accept), Outcome::Handled);
        assert_eq!(history.mode(), Mode::Normal);
        assert_eq!(
            action(&mut history, Action::Accept),
            Outcome::Message(HistoryResult::Jump(5))
        );
        assert_eq!(
            action(&mut history, Action::Escape),
            Outcome::Message(HistoryResult::Close)
        );
        Keymap::new(history.bindings(HISTORY)).unwrap();
    }
}
#[test]
fn history_refresh_preserves_selection_input_and_cancel_state_without_reviving_removed_visits() {
    let config = configuration();
    let settings = config.screen("main").unwrap().pane(HISTORY).unwrap();
    let area = Rect::new(0, 0, 80, 10);
    let mut history = HistoryPane::new((0..30).map(entry).collect(), Theme::new(true)).unwrap();
    render(&mut history, settings, area);
    action(&mut history, Action::Last);
    render(&mut history, settings, area);
    let offset = history.offset();
    assert!(offset > 0);
    action(&mut history, Action::Filter);
    history.event(Event::Paste("missing".into()), Instant::now());
    let mut updated = (0..30).map(entry).collect::<Vec<_>>();
    updated[29].title = "Renamed last visit".into();
    assert!(history.update(updated.clone(), Theme::new(true)).unwrap());
    assert_eq!(history.filter_input().unwrap().value(), "missing");
    assert!(!history.update(updated, Theme::new(true)).unwrap());
    action(&mut history, Action::Escape);
    assert_eq!(history.selected(), Some(&29));
    assert_eq!(history.offset(), offset);
    assert!(render(&mut history, settings, area).contains("Renamed last visit"));
    action(&mut history, Action::Filter);
    history.event(Event::Paste("Visit 02".into()), Instant::now());
    history
        .update(vec![entry(8), entry(2)], Theme::new(true))
        .unwrap();
    assert_eq!(history.selected(), Some(&2));
    action(&mut history, Action::Escape);
    assert_eq!(history.selected(), Some(&8));
    assert_eq!(
        action(&mut history, Action::Accept),
        Outcome::Message(HistoryResult::Jump(8))
    );
    assert!(
        history
            .update(vec![entry(8), entry(8)], Theme::new(true))
            .is_err()
    );
    assert_eq!(history.selected(), Some(&8));
    assert!(HistoryPane::new(vec![entry(1), entry(1)], Theme::new(true)).is_err());
    history.update(vec![], Theme::new(true)).unwrap();
    assert!(history.selected().is_none());
    assert_eq!(action(&mut history, Action::Accept), Outcome::Handled);
    assert!(render(&mut history, settings, area).contains("No matching rows"));
}
#[test]
fn history_mouse_focus_is_separate_from_activation_and_updates_clear_stale_targets() {
    let config = configuration();
    let settings = config.screen("main").unwrap().pane(HISTORY).unwrap();
    let area = Rect::new(0, 0, 80, 10);
    let mut history = HistoryPane::new((0..30).map(entry).collect(), Theme::new(true)).unwrap();
    render(&mut history, settings, area);
    let pos = (0..10)
        .flat_map(|y| (0..80).map(move |x| Position::new(x, y)))
        .find(|p| history.row_at(*p) == Some(&4))
        .unwrap();
    assert_eq!(
        history.event(
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: pos.x,
                row: pos.y,
                modifiers: KeyModifiers::NONE
            }),
            Instant::now()
        ),
        Outcome::Handled
    );
    assert_eq!(history.selected(), Some(&4));
    assert_eq!(
        action(&mut history, Action::Accept),
        Outcome::Message(HistoryResult::Jump(4))
    );
    history.event(
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::ScrollDown,
            column: pos.x,
            row: pos.y,
            modifiers: KeyModifiers::NONE,
        }),
        Instant::now(),
    );
    assert!(history.offset() > 0);
    history.update(vec![entry(20)], Theme::new(true)).unwrap();
    assert!(history.focus_at(pos).is_none());
    assert_eq!(history.selected(), Some(&20));
    action(&mut history, Action::Filter);
    history.event(
        Event::Key(KeyEvent::new(KeyCode::Char('2'), KeyModifiers::NONE)),
        Instant::now(),
    );
    history.configure(&HistorySettings {
        filter_enabled: false,
        ..HistorySettings::default()
    });
    assert_eq!(history.mode(), Mode::Filter);
    assert_eq!(history.query(), "2");
    history.event(
        Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        Instant::now(),
    );
    assert_eq!(history.query(), "");
    assert_eq!(action(&mut history, Action::Filter), Outcome::Ignored);
    assert!(history.controls(Theme::new(true)).is_none());
    assert!(
        !history
            .bindings(HISTORY)
            .iter()
            .any(|b| b.action == Action::Filter)
    );
}
#[cfg(feature = "layout-config")]
#[test]
fn history_settings_control_presentation_without_defining_entries_or_navigation() {
    use myr::input_area::{InputPresentation, InputScope};
    let catalog = PaneCatalog::new(vec![HistoryPane::<usize>::spec("visits", HISTORY)]).unwrap();
    let app = parse(
        "app.myr",
        "pane visits {title:'recent screens',input:'reserved'} screen main [visits]",
    )
    .unwrap()
    .application(&catalog)
    .unwrap();
    let config=app.resolve(&parse("user.myr","pane visits {border:false,filter:{location:'screen'},floating:{position:'bottom',height:8}}").unwrap().overrides).unwrap();
    let settings = config.screen("main").unwrap().pane(HISTORY).unwrap();
    let widget = settings.widget.get::<HistorySettings>().unwrap();
    assert_eq!(widget.input.scope, InputScope::Screen);
    assert_eq!(widget.input.presentation, InputPresentation::Reserved);
    let area = settings.floating.area(Rect::new(0, 0, 80, 18));
    assert_eq!(area, Rect::new(0, 10, 80, 8));
    let mut history = HistoryPane::new(vec![entry(1)], Theme::new(true)).unwrap();
    settings.widget.configure(&mut history).unwrap();
    action(&mut history, Action::Filter);
    history.event(Event::Paste("visit".into()), Instant::now());
    let text = render(&mut history, settings, area);
    assert!(text.contains("recent screens") && text.contains("/ visit"));
    for invalid in ["pane visits {entries:[]}", "pane visits {goto:'home'}"] {
        assert!(
            app.resolve(&parse("user.myr", invalid).unwrap().overrides)
                .is_err()
        );
    }
}

#[test]
fn long_history_titles_remain_usable_in_narrow_panes() {
    let config = configuration();
    let settings = config.screen("main").unwrap().pane(HISTORY).unwrap();
    let mut current = entry(2);
    current.title = "An intentionally long history destination".into();
    current.context.clear();
    let mut history = HistoryPane::new(vec![current.clone()], Theme::new(true)).unwrap();
    let text = render(&mut history, settings, Rect::new(0, 0, 40, 10));
    assert!(text.contains("An intentionally") && text.contains("Current"));
    assert!(!text.contains("Widen pane"));
    current.context = "Record context".into();
    history.update(vec![current], Theme::new(true)).unwrap();
    let text = render(&mut history, settings, Rect::new(0, 0, 16, 8));
    assert!(text.contains("Current"));
    assert!(!text.contains("Widen pane"));
}

#[test]
fn resetting_entries_keeps_settings_and_discards_the_previous_search() {
    let theme = Theme::new(true);
    let mut history = HistoryPane::new(vec![entry(1), entry(2)], theme).unwrap();
    action(&mut history, Action::Filter);
    history.event(
        Event::Key(KeyEvent::new(KeyCode::Char('1'), KeyModifiers::NONE)),
        Instant::now(),
    );
    history.configure(&HistorySettings {
        filter_enabled: false,
        ..HistorySettings::default()
    });
    assert!(history.reset(vec![entry(1), entry(1)], theme).is_err());
    assert_eq!(history.query(), "1");
    assert_eq!(history.selected(), Some(&1));

    history.reset(vec![entry(1), entry(2)], theme).unwrap();
    assert_eq!(history.mode(), Mode::Normal);
    assert!(history.query().is_empty());
    assert_eq!(history.selected(), Some(&2));
    assert_eq!(action(&mut history, Action::Filter), Outcome::Ignored);
}
