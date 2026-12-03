use super::*;
use crate::{
    picker::{Item, Picker},
    selection::Motion,
};
use ratatui::{Terminal, backend::TestBackend};
use std::cell::Cell as Counter;

#[test]
fn dataset_sizing_keeps_columns_stable_through_scroll_filter_and_footer_changes() {
    fn draw(
        table: &Table<usize>,
        rows: &mut crate::selection::Rows<usize>,
        width: u16,
    ) -> Vec<String> {
        let mut terminal = Terminal::new(TestBackend::new(width, 6)).unwrap();
        terminal
            .draw(|frame| {
                table.render(frame, frame.area(), rows, true, Theme::new(true));
            })
            .unwrap();
        terminal
            .backend()
            .buffer()
            .content
            .chunks(usize::from(width))
            .map(|row| row.iter().map(|cell| cell.symbol()).collect())
            .collect()
    }
    let table = Table::new(
        vec![
            Column::text("Description", |row: &[String; 3]| row[0].clone().into())
                .sort_by(|row| row[0].clone())
                .default_sort(Direction::Ascending)
                .width(Width::Flexible { min: 12 }),
            Column::text("Account", |row: &[String; 3]| row[1].clone().into())
                .unsortable()
                .width(Width::Flexible { min: 8 }),
            Column::value("Value", |row: &[String; 3]| row[2].clone().into()).unsortable(),
        ],
        (0..8)
            .map(|i| {
                (
                    i,
                    [
                        format!("Entry {i}"),
                        if i == 0 {
                            "A long account name".into()
                        } else {
                            "Short".into()
                        },
                        "25.00 CAD".into(),
                    ],
                )
            })
            .collect(),
        None,
    )
    .unwrap()
    .with_footer_rows(vec![vec![
        "Total".into(),
        Line::default(),
        "-999,999.99 CAD".into(),
    ]])
    .unwrap()
    .fit_dataset_columns()
    .with_footer_rows(vec![vec![
        "Total".into(),
        Line::default(),
        "200.00 CAD".into(),
    ]])
    .unwrap();
    for width in [60, 100] {
        let mut rows = crate::selection::Rows::new((0..8).collect()).unwrap();
        rows.mark(0);
        let before = draw(&table, &mut rows, width);
        rows.move_cursor(Motion::Last);
        assert_eq!(draw(&table, &mut rows, width)[0], before[0]);
        rows.set_visible(vec![7]).unwrap();
        let filtered = table
            .clone()
            .with_footer_rows(vec![vec![
                "Total".into(),
                Line::default(),
                "25.00 CAD".into(),
            ]])
            .unwrap();
        let after = draw(&filtered, &mut rows, width);
        assert_eq!(after[0], before[0]);
        assert!(after[5].contains("25.00 CAD") && !after[5].contains("200.00"));
        assert!(rows.marked().contains(&0));
        assert_eq!(rows.current(), Some(&7));
        rows.set_visible(vec![]).unwrap();
        assert_eq!(draw(&filtered, &mut rows, width)[0], before[0]);
    }
    let mut settings = table
        .layout_settings(false)
        .resolve(table.layout_defaults())
        .unwrap()
        .get::<TableSettings>()
        .unwrap()
        .clone();
    settings.columns.value = vec!["Value".into(), "Description".into()];
    let projected = table.with_layout(&settings).unwrap();
    let mut rows = crate::selection::Rows::new((0..8).collect()).unwrap();
    let before = draw(&projected, &mut rows, 60);
    rows.set_visible(vec![7]).unwrap();
    let filtered = projected
        .with_footer_rows(vec![vec!["25.00 CAD".into(), "Total".into()]])
        .unwrap();
    assert_eq!(draw(&filtered, &mut rows, 60)[0], before[0]);
    let remeasured = filtered.fit_dataset_columns();
    assert_ne!(draw(&remeasured, &mut rows, 60)[0], before[0]);
}

#[test]
fn viewport_sizing_reclaims_hidden_content_without_reformatting_or_losing_state() {
    let formats = Counter::new(0);
    let wide = "Offscreen ".repeat(16);
    let records = vec![
        (
            "first",
            [
                "A long description that fits when unused space is reclaimed".to_string(),
                "Alex(Reserve)".into(),
                "—".into(),
                "25.00 CAD".into(),
            ],
        ),
        (
            "second",
            [
                "Another description".into(),
                "River(Reserve)".into(),
                "—".into(),
                "30.00 CAD".into(),
            ],
        ),
        (
            "last",
            [
                "Later record".into(),
                "Accounts".into(),
                wide,
                "100.00 CAD".into(),
            ],
        ),
    ];
    let table = Table::new(
        vec![
            Column::text("Description", |r: &[String; 4]| {
                formats.set(formats.get() + 1);
                r[0].clone().into()
            })
            .sort_by(|r| r[0].clone())
            .default_sort(Direction::Ascending)
            .width(Width::Flexible { min: 14 }),
            Column::text("Accounts", |r: &[String; 4]| r[1].clone().into())
                .unsortable()
                .width(Width::Flexible { min: 10 }),
            Column::value("Assets", |r: &[String; 4]| r[2].clone().into())
                .unsortable()
                .optional(),
            Column::value("Value", |r: &[String; 4]| r[3].clone().into()).unsortable(),
        ],
        records,
        None,
    )
    .unwrap()
    .fit_viewport_columns()
    .with_footer_rows(vec![vec![
        Line::default(),
        "Total".into(),
        Line::default(),
        "155.00 CAD".into(),
    ]])
    .unwrap();
    let mut rows = Picker::new(
        ["first", "second", "last"]
            .map(|id| Item::new(id, id, ""))
            .to_vec(),
    )
    .unwrap()
    .rows;
    rows.mark("first");
    let ids = rows.ids().to_vec();
    let mut terminal = Terminal::new(TestBackend::new(100, 6)).unwrap();
    terminal
        .draw(|f| {
            table.render(f, f.area(), &mut rows, true, Theme::new(false));
        })
        .unwrap();
    let lines = terminal
        .backend()
        .buffer()
        .content
        .chunks(100)
        .map(|r| r.iter().map(|c| c.symbol()).collect::<String>())
        .collect::<Vec<_>>();
    assert!(
        lines[2].contains("A long description that fits when unused space is reclaimed"),
        "{lines:?}"
    );
    assert!(lines[2].contains("Alex(Reserve)"), "{lines:?}");
    assert!(lines[0].contains("Assets"), "{lines:?}");
    let column = |line: &str| line.chars().position(|c| c == 'C');
    assert_eq!(column(&lines[2]), column(&lines[5]));
    assert_eq!(rows.current(), Some(&"first"));
    assert!(rows.marked().contains(&"first"));
    rows.move_cursor(Motion::Last);
    terminal
        .draw(|f| {
            table.render(f, f.area(), &mut rows, true, Theme::new(false));
        })
        .unwrap();
    assert_eq!(rows.current(), Some(&"last"));
    assert_eq!(rows.ids(), ids);
    assert_eq!(formats.get(), 3, "Resizing must use cached cells");
    terminal.backend_mut().resize(60, 6);
    terminal.resize(Rect::new(0, 0, 60, 6)).unwrap();
    terminal
        .draw(|f| {
            table.render(f, f.area(), &mut rows, true, Theme::new(false));
        })
        .unwrap();
    let text = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect::<String>();
    assert!(
        text.contains("100.00 CAD") && text.contains("155.00 CAD"),
        "{text}"
    );
    assert_eq!(rows.current(), Some(&"last"));
    assert!(rows.marked().contains(&"first"));
    rows.set_visible(vec!["first"]).unwrap();
    terminal
        .draw(|f| {
            table.render(f, f.area(), &mut rows, true, Theme::new(false));
        })
        .unwrap();
    assert_eq!(rows.current(), Some(&"first"));
    assert_eq!(formats.get(), 3);
}
