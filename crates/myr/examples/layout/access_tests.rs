use super::*;
use myr::{
    crossterm::event::KeyEvent,
    ratatui::{Terminal, backend::TestBackend},
};
fn app() -> App {
    let (panes, screens) = definitions();
    App::new(
        ApplicationDefinition::new(panes, screens)
            .with_app_settings(options::app_settings())
            .resolve(&Overrides::default())
            .unwrap(),
    )
    .unwrap()
}
fn draw(app: &mut App, width: u16) -> String {
    let mut terminal = Terminal::new(TestBackend::new(width, 34)).unwrap();
    terminal.draw(|frame| app.draw(frame)).unwrap();
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}
fn key(app: &mut App, code: KeyCode) {
    app.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)));
}
fn choose(app: &mut App, id: PaneId) {
    app.action(Action::Custom("panes"));
    let Some(Overlay::Panes(dialog)) = &mut app.overlay else {
        panic!("Missing pane chooser")
    };
    assert!(dialog.picker.rows.select(&id));
    key(app, KeyCode::Enter);
}
#[test]
fn omitted_note_retains_edits_without_history_and_never_steals_focus_on_return() {
    let mut app = app();
    draw(&mut app, 120);
    let visit = app.router.current_id();
    choose(&mut app, NOTES);
    assert!(app.router.current().state.access.floating().is_none());
    key(&mut app, KeyCode::Char('i'));
    app.event(Event::Paste("Draft: ".into()));
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 80);
    assert!(app.router.current().state.focus.is_focused(TABLE));
    for _ in 0..3 {
        choose(&mut app, NOTES);
        assert_eq!(app.router.current().state.access.floating(), Some(NOTES));
        key(&mut app, KeyCode::Char('i'));
        app.event(Event::Paste("retained ".into()));
        let draft = app.router.current().state.note.value().to_owned();
        for width in [120, 80] {
            let text = draw(&mut app, width);
            assert_eq!(text.matches("Application-provided content").count(), 1);
            assert_eq!(
                app.router.current().state.active_focus().context().mode,
                Mode::Insert
            );
            assert_eq!(app.router.current().state.note.value(), draft);
        }
        key(&mut app, KeyCode::Esc);
        assert_eq!(app.router.current().state.access.floating(), Some(NOTES));
        key(&mut app, KeyCode::Esc);
        assert!(app.router.current().state.access.floating().is_none());
        assert!(app.router.current().state.focus.is_focused(TABLE));
        draw(&mut app, 120);
        assert!(app.router.current().state.focus.is_focused(TABLE));
        assert_eq!(app.router.current().state.note.value(), draft);
        draw(&mut app, 80);
    }
    assert_eq!(app.router.current_id(), visit);
    assert_eq!(app.router.history().count(), 1);
    let help = app
        .help_content()
        .lines(app.theme, 120)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    let screen = help
        .split("\nScreen\n")
        .nth(1)
        .unwrap()
        .split("\nApplication\n")
        .next()
        .unwrap();
    assert!(screen.contains(":panes"));
}
#[test]
fn omitted_table_keeps_filter_selection_marks_and_viewport_and_blocks_background_clicks() {
    let (panes, mut screens) = definitions();
    let overview = screens
        .iter_mut()
        .find(|s| s.name.value == "Overview")
        .unwrap();
    overview.layout.variants[0].1 = GridSpec::rows(&[&["notes"]]).into();
    let mut app = App::new(
        ApplicationDefinition::new(panes, screens)
            .with_app_settings(options::app_settings())
            .resolve(&Overrides::default())
            .unwrap(),
    )
    .unwrap();
    draw(&mut app, 120);
    let page = &mut app.router.current_mut().state;
    page.picker.query = TextInput::new("0");
    page.picker.refresh();
    page.picker.rows.select(&65);
    page.picker.rows.toggle();
    draw(&mut app, 120);
    let before = app
        .router
        .current()
        .state
        .picker
        .rows
        .scroll_metrics()
        .offset;
    draw(&mut app, 80);
    assert_eq!(
        app.router
            .current()
            .state
            .picker
            .rows
            .scroll_metrics()
            .offset,
        before
    );
    choose(&mut app, TABLE);
    draw(&mut app, 80);
    let page = &app.router.current().state;
    assert_eq!(page.picker.query.value(), "0");
    assert_eq!(page.picker.rows.current(), Some(&65));
    assert!(page.picker.rows.marked().contains(&65));
    assert!(page.picker.rows.scroll_metrics().offset > 0);
    assert!(before > 0);
    let floating_offset = page.picker.rows.scroll_metrics().offset;
    app.event(Event::Mouse(myr::crossterm::event::MouseEvent {
        kind: myr::crossterm::event::MouseEventKind::Down(myr::crossterm::event::MouseButton::Left),
        column: 0,
        row: 1,
        modifiers: KeyModifiers::NONE,
    }));
    assert_eq!(
        app.router.current().state.active_focus().context().pane,
        TABLE
    );
    key(&mut app, KeyCode::Char('/'));
    app.event(Event::Paste("12".into()));
    key(&mut app, KeyCode::Esc);
    assert_eq!(app.router.current().state.picker.query.value(), "0");
    assert_eq!(app.router.current().state.access.floating(), Some(TABLE));
    key(&mut app, KeyCode::Esc);
    draw(&mut app, 120);
    assert_eq!(app.router.current().state.picker.rows.current(), Some(&65));
    assert_eq!(
        app.router
            .current()
            .state
            .picker
            .rows
            .scroll_metrics()
            .offset,
        floating_offset
    );
    assert!(app.router.current().state.focus.is_focused(NOTES));
    assert_eq!(app.router.history().count(), 1);
}
