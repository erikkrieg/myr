use super::*;
use crate::{Widget, widget::Outcome};
use crossterm::event::KeyModifiers;
use serde_json::json;
const NAME: PaneId = PaneId("name");
const STATUS: PaneId = PaneId("status");
const PROJECT: PaneId = PaneId("project");
const SAVE: PaneId = PaneId("save");
fn draft() -> Form {
    Form::new(vec![
        Field::new(NAME, "Name", "Shared"),
        Field::select(
            STATUS,
            "Status",
            SelectInput::new(
                vec![
                    SelectOption::new("open", "Open"),
                    SelectOption::new("done", "Done"),
                ],
                "open",
            )
            .unwrap(),
        )
        .mixed(),
        Field::new(PROJECT, "Project", "").mixed(),
    ])
    .unwrap()
}
#[test]
fn untouched_and_canceled_mixed_fields_never_become_updates() {
    let mut form = draft();
    assert_eq!(form.value(NAME), Some("Shared"));
    assert_eq!(form.value(STATUS), None);
    assert_eq!(form.original_value(STATUS), None);
    assert_eq!(form.changes().count(), 0);
    form.begin_edit(STATUS);
    form.edit(
        STATUS,
        KeyEvent::new(KeyCode::Char('j'), KeyModifiers::NONE),
    );
    form.cancel_edit(STATUS);
    assert!(!form.is_dirty());
    assert_eq!(
        form.json(),
        json!({"name":"Shared","status":null,"project":null})
    );
    form.begin_edit(PROJECT);
    form.cancel_edit(PROJECT);
    assert_eq!(form.changes().count(), 0);
}
#[test]
fn accepting_first_choice_and_clearing_mixed_text_are_explicit_changes() {
    let mut form = draft();
    form.begin_edit(STATUS);
    form.accept(STATUS);
    form.set_value(PROJECT, "").unwrap();
    assert_eq!(
        form.changes().collect::<Vec<_>>(),
        vec![(STATUS, "open"), (PROJECT, "")]
    );
    assert_eq!(form.value(PROJECT), Some(""));
    assert!(form.set_value(STATUS, "bogus").is_err());
    assert_eq!(form.value(STATUS), Some("open"));
    form.reset_field(STATUS);
    form.reset_field(PROJECT);
    assert!(!form.is_dirty());
    assert_eq!(form.value(PROJECT), None);
}
#[test]
fn typing_and_erasing_a_mixed_text_field_means_clear() {
    let mut form = draft();
    form.edit(
        PROJECT,
        KeyEvent::new(KeyCode::Char('x'), KeyModifiers::NONE),
    );
    form.edit(
        PROJECT,
        KeyEvent::new(KeyCode::Backspace, KeyModifiers::NONE),
    );
    assert_eq!(form.changes().collect::<Vec<_>>(), vec![(PROJECT, "")]);
    form.reset_field(PROJECT);
    form.edit(PROJECT, KeyEvent::new(KeyCode::Left, KeyModifiers::NONE));
    assert!(!form.is_dirty());
    form.edit(PROJECT, KeyEvent::new(KeyCode::Delete, KeyModifiers::NONE));
    assert_eq!(form.value(PROJECT), Some(""));
}
#[test]
fn json_round_trip_preserves_mixed_intent_and_rejects_invalid_patch_atomically() {
    let mut form = draft();
    form.apply_json(&form.json()).unwrap();
    assert!(!form.is_dirty());
    for value in [
        json!({"name":"Changed","status":"bogus","project":""}),
        json!({"name":null,"status":"done","project":""}),
        json!({"status":"done","project":""}),
    ] {
        assert!(form.apply_json(&value).is_err());
        assert!(!form.is_dirty());
    }
    form.apply_json(&json!({"name":"Shared","status":"done","project":""}))
        .unwrap();
    assert_eq!(
        form.changes().collect::<Vec<_>>(),
        vec![(STATUS, "done"), (PROJECT, "")]
    );
    form.apply_json(&json!({"name":"Shared","status":null,"project":null}))
        .unwrap();
    assert!(!form.is_dirty());
}
#[test]
fn mark_saved_retains_untouched_mixed_fields_and_resets_applied_baselines() {
    let mut form = draft();
    form.set_value(NAME, "After").unwrap();
    form.mark_saved();
    assert!(!form.is_dirty());
    assert_eq!(form.value(STATUS), None);
    form.set_value(STATUS, "done").unwrap();
    form.mark_saved();
    assert_eq!(form.original_value(STATUS), Some("done"));
    assert_eq!(form.value(PROJECT), None);
    form.set_value(STATUS, "open").unwrap();
    form.reset_field(STATUS);
    assert_eq!(form.value(STATUS), Some("done"));
    assert!(!form.is_dirty());
}
#[test]
fn clear_and_reset_commands_are_owned_by_form_session() {
    let mut session = FormSession::new(
        draft()
            .with_submit(Button::new(SAVE, "save", 's').unwrap())
            .unwrap(),
        SAVE,
        's',
    )
    .unwrap();
    session.focus.focus(PROJECT);
    assert!(session.commands().iter().any(|c| c.name == "clear"));
    assert_eq!(
        session.action(Action::Custom("clearFormField"), 1),
        Outcome::Handled
    );
    assert_eq!(session.form.value(PROJECT), Some(""));
    session.action(Action::Custom("resetFormField"), 1);
    assert_eq!(session.form.value(PROJECT), None);
    session.focus.focus(STATUS);
    assert!(!session.commands().iter().any(|c| c.name == "clear"));
}

#[test]
fn mouse_choice_of_empty_select_option_is_an_explicit_clear() {
    use ratatui::{Terminal, backend::TestBackend, layout::Position};
    let mut form = Form::new(vec![
        Field::select(
            PROJECT,
            "Project",
            SelectInput::new(
                vec![
                    SelectOption::new("", "No project"),
                    SelectOption::new("work", "Work"),
                ],
                "work",
            )
            .unwrap(),
        )
        .mixed(),
    ])
    .unwrap();
    let mut focus = Focus::new(form.targets(), PROJECT).unwrap();
    form.begin_edit(PROJECT);
    focus.set_mode(Mode::Insert);
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal
        .draw(|frame| form.render(frame, frame.area(), &mut focus, true, Theme::new(false)))
        .unwrap();
    assert!(form.choose_at(PROJECT, Position::new(2, 1)));
    assert_eq!(form.changes().collect::<Vec<_>>(), vec![(PROJECT, "")]);
}
