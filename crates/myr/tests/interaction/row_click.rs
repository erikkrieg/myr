use super::*;

#[test]
fn row_hits_follow_displayed_ids_and_exclude_table_chrome() {
    let theme = Theme::new(false);
    let table = Table::new(
        vec![
            Column::text("Name", |id: &i32| {
                theme.line(format!("Row {id}"), Role::Text)
            })
            .sort_by(|id| *id)
            .default_sort(myr::table::Direction::Ascending),
        ],
        (1..=6).map(|id| (id * 10, id)).collect(),
        Some(vec![theme.line("Total", Role::Strong)]),
    )
    .unwrap();
    let mut rows = Rows::new(vec![10, 20, 30, 40, 50, 60]).unwrap();
    let area = Rect::new(2, 1, 26, 8);
    let mut terminal = Terminal::new(TestBackend::new(32, 12)).unwrap();
    let render = |rows: &mut Rows<i32>, area| {
        terminal
            .draw(|frame| {
                table.render(frame, area, rows, true, theme);
            })
            .unwrap();
    };
    let mut render = render;
    render(&mut rows, area);
    for (y, id) in [(3, 10), (4, 20), (5, 30), (6, 40)] {
        assert_eq!(rows.row_at(Position::new(2, y)), Some(&id));
        assert_eq!(rows.row_at(Position::new(20, y)), Some(&id));
    }
    for (x, y) in [
        (1, 3),
        (2, 1),
        (2, 2),
        (2, 7),
        (2, 8),
        (26, 3),
        (27, 3),
        (28, 3),
    ] {
        assert_eq!(
            rows.row_at(Position::new(x, y)),
            None,
            "({x}, {y}) is not a body row"
        );
    }
    rows.move_cursor(Motion::Last);
    render(&mut rows, area);
    assert_eq!(rows.row_at(Position::new(2, 3)), Some(&30));
    assert_eq!(rows.row_at(Position::new(2, 6)), Some(&60));
    table
        .sort(
            &mut rows,
            myr::table::Sort {
                column: 0,
                direction: myr::table::Direction::Descending,
            },
        )
        .unwrap();
    assert_eq!(rows.row_at(Position::new(2, 3)), None);
    render(&mut rows, area);
    assert_eq!(rows.row_at(Position::new(2, 3)), Some(&60));
    rows.set_visible(vec![20]).unwrap();
    assert_eq!(rows.row_at(Position::new(2, 3)), None);
    render(&mut rows, area);
    assert_eq!(rows.row_at(Position::new(2, 3)), Some(&20));
    assert_eq!(rows.row_at(Position::new(2, 4)), None);
}

#[test]
fn headerless_hits_clear_when_no_rows_can_be_rendered() {
    let theme = Theme::new(false);
    let table = Table::new(
        vec![
            Column::content("Hidden", |r: &Vec<ratatui::text::Line<'static>>| {
                r[0].clone()
            })
            .unsortable(),
        ],
        vec![(7, vec![theme.line("Choose", Role::Text)])],
        None,
    )
    .unwrap()
    .without_header();
    let mut rows = Rows::new(vec![7]).unwrap();
    let mut terminal = Terminal::new(TestBackend::new(24, 8)).unwrap();
    let area = Rect::new(2, 1, 20, 6);
    for unavailable in [Rect::new(2, 1, 0, 0), Rect::new(2, 1, 1, 6)] {
        terminal
            .draw(|frame| {
                table.render(frame, area, &mut rows, false, theme);
            })
            .unwrap();
        assert_eq!(rows.row_at(Position::new(2, 1)), Some(&7));
        assert_eq!(rows.row_at(Position::new(2, 2)), None);
        terminal
            .draw(|frame| {
                table.render(frame, unavailable, &mut rows, false, theme);
            })
            .unwrap();
        assert_eq!(rows.row_at(Position::new(2, 1)), None);
    }
    rows.set_visible(vec![]).unwrap();
    terminal
        .draw(|frame| {
            table.render(frame, area, &mut rows, false, theme);
        })
        .unwrap();
    assert_eq!(rows.row_at(Position::new(2, 1)), None);
}

#[test]
fn delayed_activation_waits_replaces_cancels_and_fires_once() {
    use myr::activation::DelayedActivation;
    let now = Instant::now();
    let mut activation = DelayedActivation::new(Duration::from_millis(200));
    activation.schedule("first", now);
    assert_eq!(activation.take_due(now + Duration::from_millis(199)), None);
    assert_eq!(
        activation.take_due(now + Duration::from_millis(200)),
        Some("first")
    );
    assert_eq!(activation.take_due(now + Duration::from_secs(1)), None);
    activation.schedule("old", now);
    activation.schedule("latest", now + Duration::from_millis(100));
    assert_eq!(activation.take_due(now + Duration::from_millis(200)), None);
    assert_eq!(
        activation.take_due(now + Duration::from_millis(300)),
        Some("latest")
    );
    activation.schedule("cancelled", now);
    activation.cancel();
    assert_eq!(activation.take_due(now + Duration::from_secs(1)), None);
}
