use myr::crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use myr::{
    choice::{ChoiceDialog, ChoiceResult},
    focus::PaneId,
    interaction::FilterSession,
    keys::Action,
    picker::{Item, Picker},
    request::RequestSlot,
    selection::{Motion, Rows},
    table::{Column, Table},
};

#[test]
fn request_slots_correlate_results_without_cancelling_newer_work() {
    let mut slot = RequestSlot::default();
    let first = slot.begin("first visit");
    let second = slot.begin("second visit");
    assert_eq!(slot.finish(first), None);
    assert_eq!(slot.finish(second), Some("second visit"));
    assert_eq!(slot.finish(second), None);
    let third = slot.begin("third visit");
    assert_eq!(slot.cancel(), Some("third visit"));
    assert_eq!(slot.finish(third), None);
}

#[test]
fn choice_filter_accept_cancel_and_original_cursor_use_the_same_contract() {
    let picker = Picker::new(vec![Item::new(1, "Aster", ""), Item::new(2, "Birch", "")]).unwrap();
    let table = Table::new(
        vec![
            Column::text("Name", |r: &Vec<ratatui::text::Line<'static>>| r[0].clone()).unsortable(),
        ],
        vec![(1, vec!["Aster".into()]), (2, vec!["Birch".into()])],
        None,
    )
    .unwrap()
    .without_header();
    let mut dialog = ChoiceDialog::new(PaneId("choice"), "Choose", picker, table);
    dialog.action(Action::Down);
    dialog.action(Action::Filter);
    dialog.text(KeyEvent::new(KeyCode::Char('a'), KeyModifiers::NONE));
    assert_eq!(dialog.picker.rows.ids(), &[1]);
    dialog.action(Action::Escape);
    assert_eq!(dialog.picker.rows.current(), Some(&2));
    assert_eq!(dialog.picker.query.value(), "");
    dialog.action(Action::Filter);
    dialog.paste("aster");
    assert!(matches!(dialog.action(Action::Accept), ChoiceResult::None));
    assert_eq!(dialog.picker.query.value(), "aster");
    assert!(matches!(
        dialog.action(Action::Accept),
        ChoiceResult::Accept(1)
    ));
    assert!(matches!(dialog.action(Action::Escape), ChoiceResult::Close));
}

#[test]
fn filter_snapshot_retains_hidden_marks_and_scroll_selection() {
    let mut rows = Rows::new(vec![1, 2, 3]).unwrap();
    rows.mark(1);
    rows.move_cursor(Motion::Last);
    let mut filter = FilterSession::new("original", rows);
    filter.input.insert(" draft");
    let (query, rows) = filter.cancel();
    assert_eq!(query, "original");
    assert_eq!(rows.current(), Some(&3));
    assert!(rows.marked().contains(&1));
}

#[test]
fn independent_panes_reject_stale_results_and_preserve_data_on_refresh_failure() {
    use myr::request::Resource;
    let mut first = Resource::<&str>::default();
    let mut second = Resource::<&str>::default();
    let old = first.begin();
    let fresh = first.begin();
    let other = second.begin();
    assert!(!first.complete(other, Ok("wrong pane")));
    assert!(!first.complete(old, Err("old failure".into())));
    assert!(first.loading());
    assert!(second.loading());
    assert!(first.complete(fresh, Ok("first value")));
    assert!(second.complete(other, Ok("second value")));
    assert_eq!(first.value(), Some(&"first value"));
    assert_eq!(second.value(), Some(&"second value"));
    for reason in ["cancel", "replace", "error"] {
        let request = first.begin();
        match reason {
            "cancel" => first.cancel(),
            "replace" => first.replace("saved value"),
            _ => {
                assert!(first.complete(request, Err("offline".into())));
            }
        }
        assert!(!first.loading());
        assert!(!first.complete(request, Ok("late or duplicate")));
        assert_eq!(
            first.value(),
            Some(&if reason == "cancel" {
                "first value"
            } else {
                "saved value"
            })
        );
    }
    assert_eq!(first.error(), Some("offline"));
    let retry = first.begin();
    assert_eq!(first.error(), None);
    assert!(first.complete(retry, Ok("recovered")));
    assert_eq!(first.value(), Some(&"recovered"));
}
