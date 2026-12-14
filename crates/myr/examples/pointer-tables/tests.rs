use super::*;
use myr::{
    crossterm::event::{KeyCode, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    ratatui::{Terminal, backend::TestBackend, buffer::Buffer, layout::Position},
};

fn draw(app: &mut App, height: u16) -> Buffer {
    let mut terminal = Terminal::new(TestBackend::new(96, height)).unwrap();
    terminal.draw(|frame| terminal::draw(app, frame)).unwrap();
    terminal.backend().buffer().clone()
}

fn key(app: &mut App, code: KeyCode) {
    assert!(terminal::dispatch(app, Event::Key(code.into())));
}

fn mouse(app: &mut App, pane: PaneId, id: u16, kind: MouseEventKind) -> bool {
    let rows = &app.panels[&pane].content.session.picker.rows;
    let point = (0..app.size.height)
        .flat_map(|y| (0..app.size.width).map(move |x| Position::new(x, y)))
        .find(|point| rows.row_at(*point) == Some(&id))
        .expect("Visible job");
    pointer(app, point, kind)
}

fn pointer(app: &mut App, point: Position, kind: MouseEventKind) -> bool {
    terminal::dispatch(
        app,
        Event::Mouse(MouseEvent {
            kind,
            column: point.x,
            row: point.y,
            modifiers: KeyModifiers::NONE,
        }),
    )
}

#[test]
fn press_focus_hover_and_opt_in_activation() {
    let mut app = App::new(true).unwrap();
    draw(&mut app, 16);
    assert_eq!(app.mouse_tracking(), MouseTracking::Motion);
    let click = MouseEventKind::Down(MouseButton::Left);
    assert!(!mouse(&mut app, INSPECT, 2, MouseEventKind::Moved));
    assert!(!mouse(&mut app, QUICK, 2, MouseEventKind::Moved));
    assert!(app.focus.is_focused(INSPECT));
    assert!(mouse(&mut app, QUICK, 3, click));
    assert!(app.focus.is_focused(QUICK));
    assert_eq!(app.notice, "Opened job 03");
    assert!(mouse(&mut app, QUICK, 2, MouseEventKind::Moved));
    assert_eq!(app.notice, "Preview job 02");

    app.panels
        .get_mut(&QUICK)
        .unwrap()
        .content
        .configure(&TableOptions::default());
    assert!(mouse(&mut app, QUICK, 4, click));
    assert_eq!(app.notice, "Preview job 04");
    assert!(mouse(&mut app, INSPECT, 2, click));
    assert!(app.focus.is_focused(INSPECT));
    assert_eq!(app.notice, "Preview job 02");
    key(&mut app, KeyCode::Enter);
    assert_eq!(app.notice, "Opened job 02");
}

#[test]
fn wheel_scrolls_only_the_focused_body() {
    let mut app = App::new(false).unwrap();
    draw(&mut app, 16);
    let offset = |app: &App, pane| {
        app.panels[&pane]
            .content
            .session
            .picker
            .rows
            .scroll_metrics()
            .offset
    };
    assert!(!mouse(&mut app, QUICK, 1, MouseEventKind::ScrollDown));
    assert!(!mouse(&mut app, INSPECT, 1, MouseEventKind::ScrollRight));
    assert_eq!(offset(&app, INSPECT), 0);
    assert_eq!(offset(&app, QUICK), 0);
    assert!(mouse(&mut app, INSPECT, 1, MouseEventKind::ScrollDown));
    draw(&mut app, 16);
    assert_eq!(offset(&app, INSPECT), 3);
    assert_eq!(offset(&app, QUICK), 0);
    assert!(app.focus.is_focused(INSPECT));
    assert_eq!(app.notice, "Preview job 04");
}

#[test]
fn composite_copies_hidden_marks_and_flashes_visible_cells() {
    let mut app = App::new(true).unwrap();
    draw(&mut app, 16);
    for ch in [' ', 'j', 'j', ' ', '/', '0', '3'] {
        key(&mut app, KeyCode::Char(ch));
    }
    key(&mut app, KeyCode::Enter);
    let before = draw(&mut app, 16);
    let panel = &app.panels[&INSPECT];
    let cells = panel.copy_regions().unwrap();
    assert_eq!(cells.len(), 2);
    assert_eq!(panel.content.session.picker.rows.hidden_marks(), 1);
    assert_eq!(before[(cells[0].x, cells[0].y)].symbol(), "J");
    assert_eq!(before[(cells[1].right() - 1, cells[1].y)].symbol(), "3");
    let button = panel.button_area(REFRESH).unwrap();

    key(&mut app, KeyCode::Char('y'));
    let flash = draw(&mut app, 16);
    let clipboard = app.input.clipboard();
    assert_eq!(
        clipboard.take_copy().as_deref(),
        Some("Job 03\t3\nJob 01\t1")
    );
    assert!(clipboard.take_copy().is_none());
    for cell in &cells {
        assert!(cell.bottom() <= button.y);
        assert!((cell.x..cell.right()).any(|x| before[(x, cell.y)] != flash[(x, cell.y)]));
    }
    for y in 0..16 {
        for x in 0..96 {
            if !cells.iter().any(|area| area.contains(Position::new(x, y))) {
                assert_eq!(before[(x, y)], flash[(x, y)]);
            }
        }
    }

    key(&mut app, KeyCode::Char('/'));
    key(&mut app, KeyCode::Char('z'));
    key(&mut app, KeyCode::Enter);
    draw(&mut app, 16);
    assert_eq!(app.panels[&INSPECT].copy_regions(), Some(vec![]));
    key(&mut app, KeyCode::Char('y'));
    assert_eq!(
        app.input.clipboard().take_copy().as_deref(),
        Some("Job 01\t1\nJob 03\t3")
    );
    key(&mut app, KeyCode::Esc);
    key(&mut app, KeyCode::Char('y'));
    draw(&mut app, 16);
    assert_eq!(app.panels[&INSPECT].copy_text().as_deref(), Some(""));
    assert!(app.input.clipboard().take_copy().is_none());
}

#[test]
fn one_cross_pane_refresh_preserves_both_sessions() {
    use myr::table::Sort;

    let mut app = App::new(false).unwrap();
    draw(&mut app, 16);
    let quick = &mut app.panels.get_mut(&QUICK).unwrap().content.session;
    let descending = Sort {
        column: 1,
        direction: Direction::Descending,
    };
    quick.set_sort(descending).unwrap();
    for ch in [' ', 'j', '/', '2'] {
        key(&mut app, KeyCode::Char(ch));
    }
    key(&mut app, KeyCode::Enter);
    draw(&mut app, 16);
    let button = app.panels[&QUICK].button_area(REFRESH).unwrap();
    let press = MouseEventKind::Down(MouseButton::Left);
    assert!(pointer(&mut app, Position::new(button.x, button.y), press));
    draw(&mut app, 16);
    assert!(app.focus.is_focused(QUICK));
    assert_eq!(app.jobs.formats.get(), 48);

    let inspect = &app.panels[&INSPECT];
    let picker = &inspect.content.session.picker;
    assert_eq!(picker.query.value(), "2");
    assert_eq!(picker.rows.ids(), &[24, 23, 22, 21, 20, 12, 2]);
    assert_eq!(picker.rows.current(), Some(&2));
    assert_eq!(inspect.copy_text().as_deref(), Some("Job 01\t24"));
    assert_eq!(inspect.copy_regions(), Some(vec![]));
    let quick = &app.panels[&QUICK].content.session;
    assert_eq!(quick.sort, Some(descending));
    assert_eq!(quick.picker.query.value(), "");
    assert_eq!(quick.picker.rows.ids()[0], 1);
    assert!(quick.picker.rows.marked().is_empty());
}

#[test]
fn preview_recolors_roles_and_refresh_rebuilds_literals() {
    let mut app = App::new(true).unwrap();
    let initial = draw(&mut app, 52);
    let cells = app.panels[&INSPECT].copy_regions().unwrap();
    let job = (cells[0].x, cells[0].y);
    let ms = (cells[1].right() - 1, cells[1].y);
    let original = initial[job].fg;
    assert_eq!(initial[ms].fg, original);
    assert_eq!(initial[ms].symbol(), "1");

    key(&mut app, KeyCode::Char('t'));
    key(&mut app, KeyCode::Down);
    let preview = draw(&mut app, 52);
    let accent = app.config.theme().style(Role::Accent).fg.unwrap();
    assert_ne!(accent, original);
    assert_eq!(preview[job].fg, accent);
    assert_eq!(preview[ms].fg, original);
    key(&mut app, KeyCode::Esc);
    assert_eq!(draw(&mut app, 52)[job].fg, original);
    key(&mut app, KeyCode::Char('t'));
    key(&mut app, KeyCode::Down);
    key(&mut app, KeyCode::Enter);
    assert_eq!(draw(&mut app, 52)[ms].fg, original);
    assert_eq!(app.jobs.formats.get(), 24);
    assert_eq!(app.jobs.sort_keys.get(), 24);

    key(&mut app, KeyCode::Char('r'));
    let refreshed = draw(&mut app, 52);
    assert_eq!(app.jobs.formats.get(), 48);
    assert_eq!(app.jobs.sort_keys.get(), 48);
    assert_eq!(refreshed[ms].fg, accent);
    let panel = &app.panels[&INSPECT];
    assert_eq!(panel.content.session.picker.rows.ids()[0], 24);
    assert_eq!(panel.copy_text().as_deref(), Some("Job 01\t24"));
    assert!(app.focus.is_focused(INSPECT));
}
