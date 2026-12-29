use super::*;
use crate::{
    Widget,
    event::WidgetEvent,
    selection::Motion,
    table::{Direction, Filtering, Sort, TableOptions},
};
use std::time::Instant;

fn cities(records: &[(u8, &str)]) -> TableModel<u8> {
    TableModel::new(
        vec![
            Column::text("City", |name: &&str| (*name).to_owned().into())
                .sort_by(|name| (*name).to_owned())
                .default_sort(Direction::Ascending),
        ],
        records
            .iter()
            .map(|&(id, name)| (Item::new(id, name, ""), name)),
    )
    .unwrap()
}

fn model() -> TableModel<u8> {
    cities(&[(1, "Lima"), (2, "Oslo"), (3, "London"), (4, "Bath")])
}

#[test]
fn views_share_cells_ranks_and_search_data_but_own_their_order_and_selection() {
    let model = model();
    let mut left = model.widget();
    let mut right = model.clone().without_header().widget();
    assert_eq!(left.session.table.height_for_rows(4), 6);
    assert_eq!(right.session.table.height_for_rows(4), 4);
    assert!(Arc::ptr_eq(
        &left.session.table.rows,
        &right.session.table.rows
    ));
    assert!(Arc::ptr_eq(
        &left.session.table.rank_ids,
        &right.session.table.rank_ids
    ));
    assert!(std::ptr::eq(
        left.session.picker.items(),
        right.session.picker.items()
    ));
    left.session
        .set_sort(Sort {
            column: 0,
            direction: Direction::Descending,
        })
        .unwrap();
    left.rows_mut().mark(4);
    left.session.begin_filter();
    left.event(WidgetEvent::Paste("l".into()), Instant::now());
    left.rows_mut().select(&1);
    left.rows_mut().viewport(1);
    assert_eq!(left.rows().ids(), [2, 3, 1]);
    assert_eq!(left.rows().scroll_metrics().offset, 2);
    assert_eq!(right.rows().ids(), [4, 1, 3, 2]);
    assert_eq!(right.rows().current(), Some(&4));
    assert!(right.rows().marked().is_empty());
    assert_eq!(right.rows().scroll_metrics().offset, 0);
    assert!(right.rows_mut().select(left.rows().current().unwrap()));
    assert_eq!(right.rows().current(), Some(&1));
    assert!(right.session.filter.is_none());
}

#[test]
fn released_view_rebuilds_the_draft_and_its_escape_destination_without_stale_ids() {
    let mut table = model().widget();
    table.rows_mut().select(&2);
    table.rows_mut().mark(4);
    table.rows_mut().mark(3);
    table.rows_mut().viewport(2);
    table.session.begin_filter();
    table.event(WidgetEvent::Paste("lo".into()), Instant::now());
    table.rows_mut().select(&3);
    let state = table.take_state().unwrap();
    assert!(table.rows().ids().is_empty());
    assert!(table.session.filter.is_none());
    table.restore_state(&state).unwrap();
    assert_eq!(table.session.picker.query.value(), "lo");
    assert_eq!(table.rows().current(), Some(&3));
    table.session.cancel_filter();
    assert_eq!(table.rows().current(), Some(&2));
    assert_eq!(table.rows_mut().viewport(2), 2..4);
    assert_eq!(table.rows().action_targets(), [3, 4]);

    let mut changed = cities(&[(4, "Bath"), (2, "Oslo"), (1, "Lima")]).widget();
    changed.restore_state(&state).unwrap();
    assert_eq!(changed.rows().ids(), [2]);
    assert_eq!(changed.rows().action_targets(), [4]);
    changed.session.cancel_filter();
    assert!(!changed.rows().ids().contains(&3));
    assert_eq!(changed.rows().current(), Some(&2));
    changed.configure(&TableOptions {
        filtering: false,
        multi_select: false,
        ..Default::default()
    });
    changed.restore_state(&state).unwrap();
    assert!(changed.session.filter.is_none());
    assert!(changed.rows().marked().is_empty());
    assert_eq!(changed.rows().ids(), [4, 1, 2]);
}

#[test]
fn a_saved_range_tracks_its_endpoints_and_replacements_are_transactional() {
    let mut view = model().widget();
    view.rows_mut().select(&1);
    view.rows_mut().begin_visual();
    view.rows_mut().move_cursor(Motion::Last);
    let state = view.take_state().unwrap();
    view.restore_state(&state).unwrap();
    assert_eq!(view.rows().visual_endpoints(), Some((1, 2)));
    let unsortable = TableModel::new(
        vec![Column::text("N", |id: &u8| id.to_string().into()).unsortable()],
        [(Item::new(5, "five", ""), 5)],
    )
    .unwrap();
    assert!(view.replace_model(&unsortable).is_err());
    assert!(unsortable.widget().restore_state(&state).is_err());
    assert_eq!(view.rows().visual_endpoints(), Some((1, 2)));
    view.replace_model(&cities(&[(1, "Lima"), (2, "Oslo")]))
        .unwrap();
    assert_eq!(view.rows().visual_endpoints(), Some((1, 2)));
    view.replace_model(&cities(&[(2, "Oslo")])).unwrap();
    assert!(!view.rows().is_visual());
    view.session.filtering = Filtering::Application;
    assert!(view.take_state().is_none());
    assert!(view.restore_state(&state).is_err());
    assert_eq!(view.rows().ids(), [2]);
}

#[test]
fn projections_validate_ids_and_allow_nonselectable_headings() {
    let table = model().table().clone();
    assert!(TableModel::from_items(table.clone(), vec![Item::new(9, "missing", "")]).is_err());
    assert!(
        TableModel::from_items(
            table.clone(),
            vec![Item::new(1, "a", ""), Item::new(1, "b", "")]
        )
        .is_err()
    );
    let subset = TableModel::from_items(table, vec![Item::new(2, "Oslo", "")]).unwrap();
    assert_eq!(subset.widget().rows().ids(), [2]);
    assert_eq!(
        subset
            .table()
            .copy_text(&crate::selection::Rows::new(vec![1]).unwrap()),
        "Lima"
    );
}
