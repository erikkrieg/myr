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
    let picker = Picker::new(
        records
            .iter()
            .map(|(id, (name, _))| Item::new(*id, *name, ""))
            .collect(),
    )
    .unwrap();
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
    (table, picker)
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
    let mut session = session();
    session.filtering = myr::table::Filtering::Application;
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
    action(&mut session, Action::Escape);
    assert_eq!(session.picker.query.value(), "");
    let (table, picker) = data();
    session.replace(table, picker, vec![1, 2, 3]).unwrap();
    assert_eq!(session.picker.rows.ids(), &[1, 3, 2]);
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
