use super::*;
use myr::{
    Widget,
    confirmation::Confirmation,
    widget::{Event, Outcome},
};
#[test]
fn confirmation_requires_cancel_and_keeps_decisions_in_the_host() {
    let choices = vec![
        (1, "Save".to_string()),
        (2, "Discard".to_string()),
        (3, "Cancel".to_string()),
    ];
    assert!(Confirmation::new("Unsaved work", choices.clone(), 4).is_err());
    let mut prompt = Confirmation::new("Unsaved work", choices.clone(), 3).unwrap();
    let now = Instant::now();
    for action in [Action::Toggle, Action::Visual] {
        assert_eq!(
            prompt.event(Event::Action(action, 1), now),
            Outcome::Ignored
        );
    }
    assert_eq!(
        prompt.event(Event::Action(Action::Accept, 1), now),
        Outcome::Message(3)
    );
    prompt = Confirmation::new("Unsaved work", choices, 3)
        .unwrap()
        .with_initial(&1)
        .unwrap();
    prompt.event(Event::Action(Action::Down, 1), now);
    assert_eq!(
        prompt.event(Event::Action(Action::Accept, 1), now),
        Outcome::Message(2)
    );
    assert_eq!(
        prompt.event(Event::Action(Action::Escape, 1), now),
        Outcome::Message(3)
    );
    assert_eq!(
        prompt.event(
            Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
            now
        ),
        Outcome::Message(3)
    );
    assert!(!prompt.bindings(PaneId("prompt")).iter().any(|b| matches!(
        b.action,
        Action::Filter | Action::Sort | Action::Toggle | Action::Visual
    )));
}

#[test]
fn wrapped_confirmation_message_leaves_clickable_choices() {
    use myr::{
        crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
        widget::View,
    };
    let mut prompt = Confirmation::new(
        "Replace the existing document in this folder?",
        vec![(false, "Cancel".into()), (true, "Replace".into())],
        false,
    )
    .unwrap();
    let mut terminal = Terminal::new(TestBackend::new(22, 8)).unwrap();
    terminal
        .draw(|frame| {
            let area = frame.area();
            prompt.render(
                frame,
                View {
                    area,
                    outer: area,
                    focused: true,
                    bordered: false,
                    theme: Theme::new(false),
                },
            );
        })
        .unwrap();
    let y = (0..8)
        .find(|y| {
            (0..22)
                .map(|x| terminal.backend().buffer()[(x, *y)].symbol())
                .collect::<String>()
                .contains("Replace")
                && *y > 0
        })
        .unwrap();
    assert_eq!(
        prompt.event(
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 1,
                row: y,
                modifiers: KeyModifiers::NONE
            }),
            Instant::now()
        ),
        Outcome::Message(true)
    );
}
