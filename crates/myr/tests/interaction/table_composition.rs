use myr::{
    Widget,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind},
    focus::{Mode, PaneId},
    keys::Action,
    pane::Pane,
    picker::{Item, Picker},
    ratatui::{Terminal, backend::TestBackend, layout::Rect},
    table::{Column, Direction, Table, TableOptions, TableSession, TableWidget},
    theme::Theme,
    widget::{Event, Outcome},
};
use std::time::Instant;
const PANE: PaneId = PaneId("devices");
fn data(extra: bool) -> (Table<u8>, Vec<Item<u8>>) {
    let mut records = vec![(1, ("Alpha", 2)), (2, ("Alpine", 100)), (3, ("Beta", 10))];
    if extra {
        records.push((4, ("Bravo", 20)));
    }
    let items = records
        .iter()
        .map(|(id, (name, _))| Item::new(*id, *name, ""))
        .collect();
    let table = Table::new(
        vec![
            Column::text("Name", |r: &(&str, u32)| r.0.to_owned().into()).unsortable(),
            Column::value("Amount", |r: &(&str, u32)| format!("${}", r.1).into())
                .sort_by(|r| r.1)
                .default_sort(Direction::Ascending),
        ],
        records,
        None,
    )
    .unwrap();
    (table, items)
}
pub(super) fn widget() -> TableWidget<u8> {
    let (table, items) = data(false);
    TableWidget::new(TableSession::new(table, Picker::new(items).unwrap()).unwrap())
}
fn key(widget: &mut TableWidget<u8>, code: KeyCode) -> Outcome<u8> {
    widget.event(
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE)),
        Instant::now(),
    )
}
fn render(widget: &mut TableWidget<u8>, area: Rect) -> Terminal<TestBackend> {
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    terminal
        .draw(|f| {
            Pane::new("devices")
                .focused(true)
                .with_widget(widget)
                .draw(f, area, Theme::new(false))
        })
        .unwrap();
    terminal
}
fn text(terminal: &Terminal<TestBackend>) -> String {
    terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|c| c.symbol())
        .collect()
}
#[test]
fn raw_input_drives_filter_and_numeric_sort_without_host_actions() {
    let mut w = widget();
    assert_eq!(key(&mut w, KeyCode::Char('s')), Outcome::Handled);
    assert!(w.sort_is_open());
    key(&mut w, KeyCode::Char('j'));
    key(&mut w, KeyCode::Enter);
    assert_eq!(w.session.picker.rows.ids(), &[2, 3, 1]);
    key(&mut w, KeyCode::Char('/'));
    w.event(Event::Paste("Al".into()), Instant::now());
    assert_eq!(w.session.picker.rows.ids(), &[2, 1]);
    key(&mut w, KeyCode::Char('s'));
    assert!(!w.sort_is_open());
    assert_eq!(w.session.picker.query.value(), "Als");
    key(&mut w, KeyCode::Backspace);
    key(&mut w, KeyCode::Enter);
    assert_eq!(w.context(PANE).unwrap().mode, Mode::Normal);
    assert_eq!(w.session.picker.query.value(), "Al");
    assert_eq!(key(&mut w, KeyCode::Enter), Outcome::Ignored);
    w.configure(&TableOptions {
        activate: true,
        ..w.options()
    });
    assert_eq!(key(&mut w, KeyCode::Enter), Outcome::Message(1));
}
#[test]
fn disabled_controls_and_actions_agree_with_help_and_rendering() {
    let mut w = widget();
    w.configure(&TableOptions {
        filtering: false,
        sorting: false,
        ..w.options()
    });
    let bindings = w.bindings(PANE);
    assert!(!bindings.iter().any(|b| matches!(
        b.action,
        Action::Filter | Action::Sort | Action::Toggle | Action::Visual | Action::Accept
    )));
    for action in [
        Action::Filter,
        Action::Sort,
        Action::Toggle,
        Action::Visual,
        Action::Accept,
    ] {
        assert_eq!(
            w.event(Event::Action(action, 1), Instant::now()),
            Outcome::Ignored
        );
    }
    assert_eq!(key(&mut w, KeyCode::Char('/')), Outcome::Ignored);
    assert_eq!(key(&mut w, KeyCode::Char('s')), Outcome::Ignored);
    let rendered = text(&render(&mut w, Rect::new(0, 0, 80, 20)));
    assert!(!rendered.contains("Filter:"));
    assert!(!rendered.contains("Sort:"));
    let table = Table::new(
        vec![Column::text("Name", |s: &String| s.clone().into()).unsortable()],
        vec![(1, "Alpha".into())],
        None,
    )
    .unwrap();
    let mut w = TableWidget::new(
        TableSession::new(table, Picker::new(vec![Item::new(1, "Alpha", "")]).unwrap()).unwrap(),
    );
    assert!(!w.bindings(PANE).iter().any(|b| b.action == Action::Sort));
    assert!(!text(&render(&mut w, Rect::new(0, 0, 80, 20))).contains("Sort:"));
}
#[test]
fn refresh_keeps_sort_picker_and_filter_draft_but_cancel_uses_current_records() {
    let mut w = widget();
    w.session.picker.rows.select(&3);
    w.session.picker.rows.mark(1);
    key(&mut w, KeyCode::Char('/'));
    w.event(Event::Paste("Al".into()), Instant::now());
    let (table, items) = data(true);
    w.replace_items(table, items).unwrap();
    assert_eq!(w.session.picker.rows.ids(), &[1, 2]);
    assert_eq!(w.context(PANE).unwrap().mode, Mode::Filter);
    key(&mut w, KeyCode::Esc);
    assert_eq!(w.session.picker.rows.ids(), &[1, 3, 4, 2]);
    assert_eq!(w.session.picker.rows.current(), Some(&3));
    assert!(w.session.picker.rows.marked().contains(&1));
    key(&mut w, KeyCode::Char('s'));
    key(&mut w, KeyCode::Char('j'));
    let (table, items) = data(true);
    w.replace_items(table, items).unwrap();
    assert!(w.sort_is_open());
    key(&mut w, KeyCode::Enter);
    assert_eq!(w.session.picker.rows.ids(), &[2, 4, 3, 1]);
    key(&mut w, KeyCode::Char('s'));
    key(&mut w, KeyCode::Char('k'));
    key(&mut w, KeyCode::Esc);
    assert_eq!(w.session.picker.rows.ids(), &[2, 4, 3, 1]);
}
#[test]
fn controls_are_clickable_and_filter_keeps_floating_border_corners() {
    let mut w = widget();
    let area = Rect::new(5, 3, 70, 16);
    let terminal = render(&mut w, area);
    let mouse = |kind, column, row| {
        Event::Mouse(MouseEvent {
            kind,
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    assert_eq!(
        w.event(
            mouse(MouseEventKind::Down(MouseButton::Left), 8, 4),
            Instant::now()
        ),
        Outcome::Handled
    );
    assert_eq!(w.context(PANE).unwrap().mode, Mode::Filter);
    let filtered = render(&mut w, area);
    for x in [area.x, area.right() - 1] {
        assert_eq!(
            filtered.backend().buffer()[(x, area.bottom() - 1)],
            terminal.backend().buffer()[(x, area.bottom() - 1)]
        );
    }
    key(&mut w, KeyCode::Esc);
    render(&mut w, area);
    assert_eq!(
        w.event(mouse(MouseEventKind::ScrollDown, 10, 8), Instant::now()),
        Outcome::Handled
    );
    // Locate the rendered sort control instead of coupling this to the filter label's width.
    let row: String = (area.x..area.right())
        .map(|x| terminal.backend().buffer()[(x, 4)].symbol())
        .collect();
    let offset = row
        .chars()
        .collect::<Vec<_>>()
        .windows(4)
        .position(|chars| chars == ['S', 'o', 'r', 't'])
        .unwrap();
    w.event(
        mouse(
            MouseEventKind::Down(MouseButton::Left),
            area.x + offset as u16,
            4,
        ),
        Instant::now(),
    );
    assert!(w.sort_is_open());
    for size in [0, 1, 2, 3, 5] {
        render(&mut w, Rect::new(0, 0, size, size));
    }
}

#[test]
fn schema_replacement_cancels_stale_sort_without_row_activation() {
    for remove_column in [true, false] {
        let primary = || {
            Column::value("Primary", |r: &u32| r.to_string().into())
                .sort_by(|r| *r)
                .default_sort(Direction::Ascending)
        };
        let old = Table::new(
            vec![
                primary(),
                Column::value("Secondary", |r: &u32| r.to_string().into()).sort_by(|r| *r),
            ],
            vec![(1, 10)],
            None,
        )
        .unwrap();
        let items = || vec![Item::new(1, "Alpha", "")];
        let mut w =
            TableWidget::new(TableSession::new(old, Picker::new(items()).unwrap()).unwrap());
        w.configure(&TableOptions {
            activate: true,
            ..Default::default()
        });
        key(&mut w, KeyCode::Char('s'));
        for _ in 0..3 {
            key(&mut w, KeyCode::Char('j'));
        }
        let mut columns = vec![primary()];
        if !remove_column {
            columns.push(Column::value("Renamed", |r: &u32| r.to_string().into()).sort_by(|r| *r));
        }
        let new = Table::new(columns, vec![(1, 20)], None).unwrap();
        w.session
            .replace(new, Picker::new(items()).unwrap(), vec![1])
            .unwrap();
        assert_eq!(key(&mut w, KeyCode::Enter), Outcome::Handled);
        assert!(!w.sort_is_open());
        assert_eq!(w.session.sort, Some(myr::table::Sort::ascending(0)));
    }
}
