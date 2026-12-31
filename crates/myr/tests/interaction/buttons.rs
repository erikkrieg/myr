use super::*;
use myr::{
    button::Button,
    form::{self, Field, Form},
};
const SAVE: PaneId = PaneId("save");

#[test]
fn button_renders_exact_hotkey_and_limits_its_hitbox() {
    assert!(Button::new(SAVE, "Save", 's').is_err());
    for color in [true, false] {
        let button = Button::new(SAVE, "save", 's').unwrap();
        let mut focus = Focus::new(vec![button.target()], SAVE).unwrap();
        assert!(!focus.set_mode(Mode::Insert));
        let mut terminal = Terminal::new(TestBackend::new(24, 5)).unwrap();
        terminal
            .draw(|frame| {
                button.render(
                    frame,
                    Rect::new(2, 1, 20, 3),
                    &mut focus,
                    true,
                    Theme::new(color),
                )
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        assert_eq!(buffer[(4, 1)].symbol(), "s");
        assert!(buffer[(4, 1)].modifier.contains(Modifier::BOLD));
        assert_eq!(buffer[(5, 1)].modifier.contains(Modifier::BOLD), color);
        assert_eq!(
            buffer[(4, 1)].bg,
            if color {
                Theme::new(true).style(myr::theme::Role::Accent).fg.unwrap()
            } else {
                Color::Reset
            }
        );
        assert_eq!(buffer[(4, 1)].fg, Color::Reset);
        assert_eq!(buffer[(4, 1)].modifier.contains(Modifier::REVERSED), !color);
        assert_eq!(focus.target_at(Position::new(9, 1)), Some(SAVE));
        assert_eq!(focus.target_at(Position::new(10, 1)), None);
        assert_eq!(focus.target_at(Position::new(4, 2)), None);
    }
}

#[test]
fn submit_participates_in_form_motions_and_remains_visible_while_fields_scroll() {
    let mut form = Form::new(vec![Field::new(INPUT, "Name", "before")])
        .unwrap()
        .with_submit(Button::new(SAVE, "save", 's').unwrap())
        .unwrap();
    assert_eq!(form.adjacent_field(INPUT, false), Some(SAVE));
    assert_eq!(form.adjacent_field(SAVE, false), Some(SAVE));
    assert_eq!(form.adjacent_field(SAVE, true), Some(INPUT));
    assert_eq!(form.cycle_field(SAVE, false), Some(INPUT));
    assert_eq!(form.cycle_field(INPUT, true), Some(SAVE));
    let mut bindings = Keymap::standard();
    bindings.extend(form::bindings(&[INPUT, SAVE]));
    let map = Keymap::new(bindings).unwrap();
    let mut keys = Keys::default();
    let mut focus = Focus::new(form.targets(), SAVE).unwrap();
    for (key, expected) in [
        (key('j'), Action::NextField),
        (key('k'), Action::PreviousField),
        (
            KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE),
            Action::Accept,
        ),
    ] {
        assert_eq!(
            keys.feed(&map, focus.context(), key, Instant::now()),
            Dispatch::Action(expected, None)
        );
    }
    for height in [2, 5] {
        let mut terminal = Terminal::new(TestBackend::new(24, height)).unwrap();
        terminal
            .draw(|frame| {
                focus.clear_areas();
                form.render(frame, frame.area(), &mut focus, true, Theme::new(false));
            })
            .unwrap();
        assert_eq!(focus.target_at(Position::new(2, height - 1)), Some(SAVE));
    }
    form.input_mut(INPUT).unwrap().set("saved");
    assert!(form.is_dirty());
    form.mark_saved();
    assert!(!form.is_dirty());
    form.input_mut(INPUT).unwrap().set("later draft");
    assert!(form.is_dirty());
    form.input_mut(INPUT).unwrap().set("saved");
    assert!(!form.is_dirty());
    assert!(
        Form::new(vec![Field::new(INPUT, "Name", "")])
            .unwrap()
            .with_submit(Button::new(INPUT, "save", 's').unwrap())
            .is_err()
    );
}

#[test]
fn form_placeholders_are_not_values_and_changes_are_field_specific() {
    use myr::form::{SelectInput, SelectOption};
    const PURPOSE: PaneId = PaneId("purpose");
    let mut form = Form::new(vec![
        Field::new(INPUT, "Name", "").placeholder("Mixed values"),
        Field::select(
            PURPOSE,
            "Purpose",
            SelectInput::unselected(
                vec![
                    SelectOption::new("expense", "Expense"),
                    SelectOption::new("refund", "Refund"),
                ],
                "Mixed values",
            )
            .unwrap(),
        ),
    ])
    .unwrap();
    let mut focus = Focus::new(form.targets(), INPUT).unwrap();
    let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
    terminal
        .draw(|frame| form.render(frame, frame.area(), &mut focus, true, Theme::new(false)))
        .unwrap();
    let display = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|cell| cell.symbol())
        .collect::<String>();
    assert!(display.contains("Mixed values"));
    assert_eq!(form.value(INPUT), Some(""));
    assert_eq!(form.value(PURPOSE), Some(""));
    assert!(!form.is_dirty());
    form.begin_edit(PURPOSE);
    form.edit(PURPOSE, KeyEvent::new(KeyCode::Down, KeyModifiers::NONE));
    form.cancel_edit(PURPOSE);
    assert!(!form.field_changed(PURPOSE));
    form.begin_edit(PURPOSE);
    form.accept(PURPOSE);
    assert_eq!(form.value(PURPOSE), Some("expense"));
    assert!(form.field_changed(PURPOSE));
    assert!(!form.field_changed(INPUT));
    form.input_mut(INPUT).unwrap().set("One name");
    assert!(form.field_changed(INPUT));
    form.input_mut(INPUT).unwrap().set("");
    assert!(!form.field_changed(INPUT));
    form.mark_saved();
    assert!(!form.is_dirty());
}
