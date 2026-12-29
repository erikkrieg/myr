use super::Suite;
use myr::{
    Widget,
    input::TextInput,
    keys::Action,
    picker::{Item, Picker},
    render::Surface,
    table::{Column, Direction, Sort, Table, TableSession},
    theme::Theme,
    widget::Event,
};
use std::{hint::black_box, time::Instant};

fn items(count: usize) -> Vec<Item<usize>> {
    (0..count)
        .map(|id| Item::new(id, format!("Row {id:05}"), ""))
        .collect()
}

fn picker(count: usize) -> Picker<usize> {
    Picker::new(items(count)).unwrap()
}

fn table(count: usize, offset: usize) -> Table<usize> {
    Table::new(
        vec![
            Column::text("Name", |id: &usize| format!("Row {id:05}").into())
                .sort_by(|id| *id)
                .default_sort(Direction::Ascending),
            Column::value("Value", |id: &usize| id.to_string().into()).sort_by(|id| *id),
        ],
        (0..count).map(|id| (id, id + offset)).collect(),
        None,
    )
    .unwrap()
}

fn session(count: usize) -> TableSession<usize> {
    TableSession::new(table(count, 0), picker(count)).unwrap()
}

fn draw(surface: &mut Surface, page: &mut TableSession<usize>) {
    black_box(surface.draw(|frame| {
        page.table.render(
            frame,
            frame.area(),
            &mut page.picker.rows,
            true,
            Theme::new(true),
        );
    }));
}

pub(super) fn run(suite: &mut Suite) {
    suite.bench("table/refresh-unsorted/50000", || {
        let count = 50_000;
        let mut page = session(count);
        let mut offset = 0;
        move || {
            offset ^= 1;
            let mut replacement = items(count);
            for index in 0..count {
                replacement.swap(index, (index * 773 + 179) % count);
            }
            let table = Table::new(
                vec![
                    Column::text("Name", |id: &usize| format!("Row {id:05}").into())
                        .sort_by(|id| id % 128)
                        .default_sort(Direction::Ascending),
                    Column::value("Value", |id: &usize| id.to_string().into()).sort_by(|id| *id),
                ],
                replacement
                    .iter()
                    .map(|item| (item.id, item.id + offset))
                    .collect(),
                None,
            )
            .unwrap();
            page.replace_items(table, replacement).unwrap();
            black_box(page.picker.rows.current());
        }
    });
    for rows in [100, 10_000, 50_000] {
        suite.bench(&format!("table/build/{rows}"), || move || session(rows));
        suite.bench(&format!("table/refresh/{rows}"), || {
            let mut page = session(rows);
            page.picker.rows.select(&(rows / 2));
            page.picker.rows.mark(1);
            let mut offset = 0;
            move || {
                offset ^= 1;
                page.replace_items(table(rows, offset), items(rows))
                    .unwrap();
                black_box(page.picker.rows.current());
            }
        });
        suite.bench(&format!("table/move/{rows}"), || {
            let mut page = session(rows);
            let mut down = false;
            move || {
                down = !down;
                let action = if down { Action::Down } else { Action::Up };
                page.event(Event::Action(action, 1), Instant::now())
            }
        });
        suite.bench(&format!("table/draw/{rows}"), || {
            let mut page = session(rows);
            let mut surface = Surface::new(120, 34);
            page.picker.rows.select(&(rows - 1));
            draw(&mut surface, &mut page);
            assert!(surface.text().contains(&format!("Row {:05}", rows - 1)));
            move || draw(&mut surface, &mut page)
        });
        suite.bench(&format!("table/sort/{rows}"), || {
            let mut page = session(rows);
            let mut ascending = true;
            move || {
                ascending = !ascending;
                let direction = if ascending {
                    Direction::Ascending
                } else {
                    Direction::Descending
                };
                page.set_sort(Sort {
                    column: 1,
                    direction,
                })
                .unwrap();
                black_box(page.picker.rows.ids());
            }
        });
        for (case, query) in [("all", "row"), ("one", "00042")] {
            suite.bench(&format!("picker/{case}/{rows}"), || {
                let mut picker = picker(rows);
                picker.query = TextInput::new(query);
                picker.refresh();
                assert_eq!(
                    picker.rows.ids().len(),
                    if case == "all" { rows } else { 1 }
                );
                move || {
                    picker.refresh();
                    black_box(picker.rows.ids());
                }
            });
        }
    }
}
