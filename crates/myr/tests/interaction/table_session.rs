use myr::{
    Widget,
    focus::Mode,
    keys::Action,
    picker::{Item, Picker},
    table::{Column, Direction, Sort, Table, TableSession},
    widget::{Event, Outcome},
};
use std::time::Instant;

fn data() -> (Table<u8>, Picker<u8>) {
    let records = vec![(1, ("Alpha", 2)), (2, ("Alpine", 100)), (3, ("Beta", 10))];
    let (table, items) = formatted(records);
    (table, Picker::new(items).unwrap())
}
fn formatted(records: Vec<(u8, (&str, u32))>) -> (Table<u8>, Vec<Item<u8>>) {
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
fn session() -> TableSession<u8> {
    let (table, picker) = data();
    TableSession::new(table, picker).unwrap()
}
fn action(session: &mut TableSession<u8>, action: Action) -> Outcome<u8> {
    session.event(Event::Action(action, 1), Instant::now())
}
#[test]
fn toggling_sort_keeps_typed_values_choice_and_selection() {
    let mut session = session();
    assert_eq!(session.picker.rows.ids(), &[1, 3, 2]);
    session
        .set_sort(Sort {
            column: 1,
            direction: Direction::Descending,
        })
        .unwrap();
    session.picker.rows.select(&3);
    session.picker.rows.mark(1);
    session.set_sorting_enabled(false).unwrap();
    assert!(session.table.sort_choices().is_empty());
    assert_eq!(session.table.sort_label(session.sort), None);
    assert_eq!(
        session
            .table
            .sort(&mut session.picker.rows, Sort::ascending(1)),
        Err("Sorting is disabled")
    );
    session.picker.rows.set_visible(vec![1, 2, 3]).unwrap();
    session.set_sorting_enabled(true).unwrap();
    assert_eq!(session.picker.rows.ids(), &[2, 3, 1]);
    assert_eq!(session.picker.rows.current(), Some(&3));
    assert!(session.picker.rows.marked().contains(&1));
    assert_eq!(session.table.default_sort(), Some(Sort::ascending(1)));
    assert_eq!(
        session.table.sort_label(session.sort).as_deref(),
        Some("Amount ↓")
    );
}
#[test]
fn replacement_follows_the_first_match_or_starts_in_display_order_when_empty() {
    let mut session = session();
    session.picker.rows.select(&1);
    let (table, picker) = data();
    session.replace(table, picker, vec![2, 3]).unwrap();
    assert_eq!(session.picker.rows.ids(), &[3, 2]);
    assert_eq!(session.picker.rows.current(), Some(&2));
    let (table, picker) = data();
    session.replace(table, picker, vec![]).unwrap();
    let (table, picker) = data();
    session.replace(table, picker, vec![2, 3]).unwrap();
    assert_eq!(session.picker.rows.current(), Some(&3));
}

#[test]
fn filter_cancel_restores_cursor_marks_and_scroll_accept_keeps_query() {
    let mut session = session();
    session.picker.rows.select(&2);
    session.picker.rows.mark(3);
    session.picker.rows.viewport(1);
    let offset = session.picker.rows.scroll_metrics().offset;
    action(&mut session, Action::Filter);
    session.event(Event::Paste("Al".into()), Instant::now());
    assert_eq!(session.mode(), Mode::Filter);
    assert_eq!(session.picker.rows.ids(), &[1, 2]);
    assert_eq!(session.picker.rows.current(), Some(&2));
    action(&mut session, Action::Escape);
    assert_eq!(session.picker.query.value(), "");
    assert_eq!(session.picker.rows.ids(), &[1, 3, 2]);
    assert_eq!(session.picker.rows.current(), Some(&2));
    assert_eq!(session.picker.rows.scroll_metrics().offset, offset);
    assert!(session.picker.rows.marked().contains(&3));
    action(&mut session, Action::Filter);
    session.event(Event::Paste("Beta".into()), Instant::now());
    assert_eq!(action(&mut session, Action::Accept), Outcome::Handled);
    assert_eq!(session.mode(), Mode::Normal);
    assert_eq!(session.picker.query.value(), "Beta");
    assert_eq!(action(&mut session, Action::Accept), Outcome::Message(3));
}
#[test]
fn visual_selection_and_host_projection_keep_stable_ids() {
    let mut session = session();
    action(&mut session, Action::Visual);
    action(&mut session, Action::Down);
    action(&mut session, Action::Toggle);
    assert_eq!(session.mode(), Mode::Normal);
    assert_eq!(session.picker.rows.action_targets(), vec![1, 3]);
    action(&mut session, Action::Filter);
    let (table, picker) = data();
    session.replace(table, picker, vec![2, 3]).unwrap();
    assert_eq!(session.picker.rows.ids(), &[3, 2]);
    assert_eq!(session.picker.rows.current(), Some(&3));
    assert!(session.filter.is_some());
    action(&mut session, Action::Escape);
    assert_eq!(session.picker.rows.ids(), &[1, 3, 2]);
    assert_eq!(session.picker.rows.action_targets(), vec![1, 3]);
}
#[test]
fn replacement_errors_leave_the_current_session_intact() {
    let mut session = session();
    let (table, picker) = data();
    assert!(session.replace(table, picker, vec![9]).is_err());
    assert_eq!(session.picker.rows.ids(), &[1, 3, 2]);
    let (table, picker) = data();
    assert!(session.replace(table, picker, vec![1, 1]).is_err());
    assert_eq!(session.picker.rows.ids(), &[1, 3, 2]);
}

#[test]
fn application_filtering_accepts_a_search_index_larger_than_the_rendered_projection() {
    use myr::ratatui::{Terminal, backend::TestBackend, layout::Rect};

    let mut session = session();
    session.filtering = myr::table::Filtering::Application;
    session.picker.rows.mark(1);
    session.picker.rows.mark(3);
    action(&mut session, Action::Filter);
    session.event(Event::Paste("Beta".into()), Instant::now());
    assert_eq!(session.picker.query.value(), "Beta");
    assert_eq!(session.picker.rows.ids(), &[1, 3, 2]);
    let table = Table::new(
        vec![
            Column::text("Name", |r: &u32| r.to_string().into()).unsortable(),
            Column::value("Amount", |r: &u32| r.to_string().into())
                .sort_by(|r| *r)
                .default_sort(Direction::Ascending),
        ],
        vec![(3, 10)],
        None,
    )
    .unwrap();
    let (_, picker) = data();
    session.replace(table, picker, vec![3]).unwrap();
    assert_eq!(session.picker.rows.ids(), &[3]);
    assert_eq!(session.picker.rows.action_targets(), [1, 3]);
    assert_eq!(session.copy_text().as_deref(), Some("10\t10\nAlpha\t$2"));
    let mut terminal = Terminal::new(TestBackend::new(32, 5)).unwrap();
    terminal
        .draw(|frame| {
            session.table.render(
                frame,
                frame.area(),
                &mut session.picker.rows,
                true,
                myr::theme::Theme::new(false),
            );
        })
        .unwrap();
    assert_eq!(
        session.copy_regions(),
        Some(vec![Rect::new(0, 2, 24, 1), Rect::new(26, 2, 6, 1)])
    );
    action(&mut session, Action::Escape);
    assert_eq!(session.picker.query.value(), "");
    assert_eq!(session.copy_text().as_deref(), Some("Alpha\t$2\n10\t10"));
    let (table, picker) = data();
    session.replace(table, picker, vec![1, 2, 3]).unwrap();
    assert_eq!(session.picker.rows.ids(), &[1, 3, 2]);
    assert_eq!(session.copy_text().as_deref(), Some("Alpha\t$2\nBeta\t$10"));
}

#[test]
fn cancelling_partial_projections_restores_renderable_rows_by_id() {
    use myr::ratatui::{Terminal, backend::TestBackend, layout::Position};

    let mut s = session();
    s.filtering = myr::table::Filtering::Application;
    s.picker.rows.select(&2);
    s.picker.rows.mark(1);
    s.picker.rows.viewport(1);
    s.begin_filter();
    s.event(Event::Paste("Beta".into()), Instant::now());
    let (table, _) = formatted(vec![(3, ("Beta", 17))]);
    let (_, picker) = data();
    s.replace(table, picker, vec![3]).unwrap();
    s.event(Event::Paste("x".into()), Instant::now());
    let (empty, _) = formatted(vec![]);
    let (_, picker) = data();
    s.replace(empty.without_header().fit_dataset_columns(), picker, vec![])
        .unwrap();

    action(&mut s, Action::Escape);
    assert_eq!(s.picker.query.value(), "");
    assert_eq!(s.picker.rows.ids(), &[1, 3, 2]);
    assert_eq!(s.picker.rows.current(), Some(&2));
    assert_eq!(s.picker.rows.scroll_metrics().offset, 2);
    assert_eq!(s.copy_text().as_deref(), Some("Alpha\t$2"));

    let mut terminal = Terminal::new(TestBackend::new(32, 3)).unwrap();
    terminal
        .draw(|frame| {
            s.table.render(
                frame,
                frame.area(),
                &mut s.picker.rows,
                true,
                myr::theme::Theme::new(false),
            );
        })
        .unwrap();
    let buffer = terminal.backend().buffer();
    for (y, id, name, amount) in [
        (0, 1, "Alpha", "$2"),
        (1, 3, "Beta", "$17"),
        (2, 2, "Alpine", "$100"),
    ] {
        let line: String = (0..32).map(|x| buffer[(x, y)].symbol()).collect();
        assert_eq!(line.split_whitespace().collect::<Vec<_>>(), [name, amount]);
        assert_eq!(s.picker.rows.row_at(Position::new(0, y)), Some(&id));
    }
}

#[test]
fn omitted_cancel_rows_require_unchanged_items_and_columns() {
    let mut s = session();
    s.filtering = myr::table::Filtering::Application;
    s.begin_filter();
    s.event(Event::Paste("Beta".into()), Instant::now());
    let (partial, _) = formatted(vec![(3, ("Beta", 10))]);
    let changed = Picker::new(vec![Item::new(2, "New", ""), Item::new(3, "Beta", "")]).unwrap();
    assert!(s.replace(partial, changed, vec![3]).is_err());

    let renamed = Table::new(
        vec![
            Column::text("Label", |r: &u32| r.to_string().into()).unsortable(),
            Column::value("Amount", |r: &u32| r.to_string().into())
                .sort_by(|r| *r)
                .default_sort(Direction::Ascending),
        ],
        vec![(3, 10)],
        None,
    )
    .unwrap();
    let (_, picker) = data();
    assert!(s.replace(renamed, picker, vec![3]).is_err());
    assert_eq!(s.picker.query.value(), "Beta");
    assert_eq!(s.picker.rows.ids(), &[1, 3, 2]);
    s.cancel_filter();
    assert_eq!(s.picker.query.value(), "");
    assert_eq!(s.picker.rows.ids(), &[1, 3, 2]);
    assert_eq!(s.copy_text().as_deref(), Some("Alpha\t$2"));
}

#[test]
fn hidden_copy_uses_latest_cells_and_forgets_deleted_marks_even_on_cancel() {
    use myr::table::{Filtering, TableWidget};

    let project = |records: &[(u8, &str)]| {
        Table::new(
            vec![Column::text("Row", |label: &&str| label.to_string().into()).unsortable()],
            records.to_vec(),
            None,
        )
        .unwrap()
    };
    let index = |ids: &[u8]| {
        Picker::new(ids.iter().map(|id| Item::new(*id, "search", "")).collect()).unwrap()
    };
    let table = project(&[(1, "one"), (2, "two"), (3, "three")]);
    let mut s = TableSession::new(table, index(&[1, 2, 3])).unwrap();
    s.filtering = Filtering::Application;
    s.picker.rows.mark(1);
    s.picker.rows.mark(3);
    s.begin_filter();
    for label in ["three", "updated"] {
        s.replace(project(&[(3, label)]), index(&[1, 2, 3]), vec![3])
            .unwrap();
    }
    s.accept_filter();
    let mut widget = TableWidget::new(s);
    assert_eq!(widget.copy_text().as_deref(), Some("updated\none"));
    let s = &mut widget.session;
    s.begin_filter();
    s.replace(project(&[]), index(&[2, 3]), vec![]).unwrap();
    assert_eq!(s.copy_text().as_deref(), Some("updated"));
    s.cancel_filter();
    assert_eq!(s.picker.rows.action_targets(), [3]);
    assert_eq!(s.copy_text().as_deref(), Some("updated"));
    s.replace(project(&[(2, "two")]), index(&[2]), vec![2])
        .unwrap();
    assert!(s.picker.rows.marked().is_empty());
    assert_eq!(s.copy_text().as_deref(), Some("two"));
}

#[test]
fn missing_copy_cells_never_publish_a_partial_result_or_replace_the_session() {
    use myr::{
        clipboard::Clipboard,
        focus::PaneId,
        ratatui::{buffer::Buffer, layout::Rect},
    };

    let mut s = session();
    s.picker.rows.mark(1);
    s.picker.rows.mark(3);
    s.begin_filter();
    let (table, original) = data();
    let changed = Picker::new(vec![Item::new(1, "changed", ""), Item::new(3, "Beta", "")]).unwrap();
    s.replace(table, original, vec![3]).unwrap();
    let (projection, _) = formatted(vec![(3, ("Beta", 10))]);
    assert!(projection.try_copy_text(&s.picker.rows).is_err());
    assert_eq!(projection.copy_text(&s.picker.rows), "");
    let pane = PaneId("projected");
    let mut clipboard = Clipboard::default();
    clipboard.capture(
        "test",
        vec![(pane, Rect::new(0, 0, 4, 1))],
        &Buffer::with_lines(["Beta"]),
    );
    let view = projection.view(&mut s.picker.rows);
    clipboard.yank(pane, || view.copy_text());
    assert!(clipboard.take_copy().is_none());
    assert_eq!(view.copy_regions(), Some(vec![]));
    assert!(s.replace(projection, changed, vec![3]).is_err());
    assert_eq!(s.copy_text().as_deref(), Some("Beta\t$10\nAlpha\t$2"));
    s.cancel_filter();
    assert_eq!(s.picker.rows.ids(), &[1, 3, 2]);
    assert_eq!(s.copy_text().as_deref(), Some("Alpha\t$2\nBeta\t$10"));

    let (table, items) = formatted(vec![(1, ("New", 8)), (3, ("Beta", 10))]);
    s.replace(table, Picker::new(items).unwrap(), vec![3])
        .unwrap();
    assert_eq!(s.copy_text().as_deref(), Some("Beta\t$10\nNew\t$8"));
}

#[test]
fn first_population_uses_sorted_order_and_refresh_retains_selection() {
    for (direction, first) in [(Direction::Ascending, 1), (Direction::Descending, 2)] {
        let (table, _) = data();
        let mut session = TableSession::new(table, Picker::new(vec![]).unwrap()).unwrap();
        session
            .set_sort(Sort {
                column: 1,
                direction,
            })
            .unwrap();
        let (table, picker) = data();
        let reversed = picker.items().iter().rev().cloned().collect();
        session.replace_items(table, reversed).unwrap();
        assert_eq!(session.picker.rows.current(), Some(&first));
        session.picker.rows.select(&3);
        session.picker.rows.mark(1);
        let (table, picker) = data();
        session
            .replace_items(table, picker.items().to_vec())
            .unwrap();
        assert_eq!(session.picker.rows.current(), Some(&3));
        assert_eq!(
            session.sort,
            Some(Sort {
                column: 1,
                direction
            })
        );
        assert!(session.picker.rows.marked().contains(&1));
        let (table, _) = data();
        session.replace_items(table, vec![]).unwrap();
        assert!(session.picker.rows.current().is_none());
        let (table, picker) = data();
        session
            .replace_items(table, picker.items().iter().rev().cloned().collect())
            .unwrap();
        assert_eq!(session.picker.rows.current(), Some(&first));
    }
}

#[test]
fn an_empty_filtered_table_selects_first_match_after_refresh() {
    let (table, _) = data();
    let mut session = TableSession::new(table, Picker::new(vec![]).unwrap()).unwrap();
    action(&mut session, Action::Filter);
    session.event(Event::Paste("Al".into()), Instant::now());
    let (table, picker) = data();
    session
        .replace_items(table, picker.items().iter().rev().cloned().collect())
        .unwrap();
    assert_eq!(session.picker.rows.ids(), &[1, 2]);
    assert_eq!(session.picker.rows.current(), Some(&1));
    assert_eq!(session.picker.query.value(), "Al");
    assert_eq!(session.mode(), Mode::Filter);
}

#[test]
fn cancelling_a_changed_sorted_query_uses_the_latest_rows_and_surviving_marks() {
    let mut s = session();
    let descending = Sort {
        column: 1,
        direction: Direction::Descending,
    };
    s.set_sort(descending).unwrap();
    s.begin_filter();
    s.event(Event::Paste("Al".into()), Instant::now());
    s.accept_filter();
    assert!(s.picker.rows.select(&2));
    s.picker.rows.mark(1);
    s.picker.rows.mark(3);
    s.begin_filter();
    s.event(Event::Paste("pha".into()), Instant::now());
    assert_eq!(s.picker.rows.ids(), &[1]);

    let (table, items) = formatted(vec![
        (2, ("Alpine", 40)),
        (3, ("Beta", 12)),
        (4, ("Albatross", 20)),
        (5, ("Alpha", 7)),
    ]);
    s.replace_items(table, items).unwrap();
    assert_eq!(s.picker.query.value(), "Alpha");
    assert_eq!(s.picker.rows.ids(), &[5]);
    s.cancel_filter();
    assert_eq!(s.sort, Some(descending));
    assert_eq!(s.picker.query.value(), "Al");
    assert_eq!(s.picker.rows.ids(), &[2, 4, 5]);
    assert_eq!(s.picker.rows.current(), Some(&2));
    assert_eq!(s.picker.rows.action_targets(), [3]);
    assert_eq!(s.picker.rows.hidden_marks(), 1);
    assert_eq!(s.copy_text().as_deref(), Some("Beta\t$12"));
}

mod cost {
    use super::*;
    use std::{cell::Cell, cmp::Ordering};

    thread_local! {
        static COMPARISONS: Cell<usize> = const { Cell::new(0) };
    }

    #[derive(Clone, Debug, Eq)]
    struct Id(usize);
    impl PartialEq for Id {
        fn eq(&self, other: &Self) -> bool {
            self.cmp(other).is_eq()
        }
    }
    impl PartialOrd for Id {
        fn partial_cmp(&self, other: &Self) -> Option<Ordering> {
            Some(self.cmp(other))
        }
    }
    impl Ord for Id {
        fn cmp(&self, other: &Self) -> Ordering {
            COMPARISONS.set(COMPARISONS.get() + 1);
            self.0.cmp(&other.0)
        }
    }

    #[test]
    fn bulk_copy_bounds_identity_comparisons_and_deduplicates_visual_marks() {
        use myr::selection::{Motion, Rows};
        const N: usize = 2048;
        let table = Table::new(
            vec![Column::text("Row", |value: &usize| value.to_string().into()).unsortable()],
            (0..N).map(|id| (Id(id), id)).collect(),
            None,
        )
        .unwrap();
        let mut rows = Rows::new((1..N).step_by(2).rev().map(Id).collect()).unwrap();
        let expected = (1..N)
            .step_by(2)
            .rev()
            .chain((0..N).step_by(2))
            .map(|n| n.to_string())
            .collect::<Vec<_>>()
            .join("\n");
        for id in 0..N {
            rows.mark(Id(id));
        }
        rows.begin_visual();
        rows.move_cursor(Motion::Last);
        COMPARISONS.set(0);
        assert_eq!(table.copy_text(&rows), expected);
        let comparisons = COMPARISONS.get();
        assert!(comparisons < 256 * N, "{comparisons} identity comparisons");
    }

    #[test]
    fn sorting_looks_up_each_visible_rank_once_and_preserves_ties() {
        use myr::selection::Rows;
        const N: usize = 4096;
        let table = Table::new(
            vec![
                Column::value("Rank", |value: &usize| value.to_string().into())
                    .sort_by(|value| *value)
                    .default_sort(Direction::Ascending),
            ],
            (0..N).map(|id| (Id(id), id % 97)).collect(),
            None,
        )
        .unwrap();
        for direction in [Direction::Ascending, Direction::Descending] {
            let initial = (0..N).map(|id| (id * 1171) % N).collect::<Vec<_>>();
            let mut rows = Rows::new(initial.iter().copied().map(Id).collect()).unwrap();
            rows.select(&Id(12));
            rows.mark(Id(23));
            let mut expected = initial;
            expected.sort_by_key(|id| match direction {
                Direction::Ascending => id % 97,
                Direction::Descending => 96 - id % 97,
            });
            COMPARISONS.set(0);
            table
                .sort(
                    &mut rows,
                    Sort {
                        column: 0,
                        direction,
                    },
                )
                .unwrap();
            let comparisons = COMPARISONS.get();
            assert!(comparisons < 96 * N, "{comparisons} identity comparisons");
            assert_eq!(rows.current(), Some(&Id(12)));
            assert_eq!(rows.action_targets(), [Id(23)]);
            assert!(rows.ids().iter().map(|id| id.0).eq(expected));
        }
        let mut rows = Rows::new(vec![Id(5), Id(N), Id(1)]).unwrap();
        rows.select(&Id(N));
        assert!(table.sort(&mut rows, Sort::ascending(0)).is_err());
        assert_eq!(rows.ids(), [Id(5), Id(N), Id(1)]);
        assert_eq!(rows.current(), Some(&Id(N)));
    }
}
