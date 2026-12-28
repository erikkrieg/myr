use super::*;
use myr::{
    Widget,
    confirmation::{Confirmation, UnsavedChanges, UnsavedDecision},
    widget::{Event, Outcome},
};

#[test]
fn unsaved_changes_delivers_the_requested_action_once_and_resets_to_save() {
    #[derive(Debug, PartialEq, Eq)]
    struct Open(String);
    let mut prompt = UnsavedChanges::new("Save this draft?");
    let now = Instant::now();
    let accept = || Event::Action(Action::Accept, 1);
    assert_eq!(prompt.event(accept(), now), Outcome::Ignored);
    prompt.request(Open("old".into()));
    assert!(prompt.is_pending());
    prompt.event(Event::Action(Action::Down, 1), now);
    assert_eq!(
        prompt.event(accept(), now),
        Outcome::Message(UnsavedDecision::Discard(Open("old".into())))
    );
    assert!(!prompt.is_pending());
    assert_eq!(prompt.event(accept(), now), Outcome::Ignored);

    prompt.request(Open("next".into()));
    assert_eq!(
        prompt.event(accept(), now),
        Outcome::Message(UnsavedDecision::Save(Open("next".into())))
    );
    prompt.request(Open("replaced".into()));
    prompt.event(Event::Action(Action::Down, 1), now);
    prompt.request(Open("last".into()));
    assert_eq!(
        prompt.event(accept(), now),
        Outcome::Message(UnsavedDecision::Save(Open("last".into())))
    );
}

#[test]
fn cancelling_unsaved_changes_drops_the_request_without_dispatching_it() {
    let mut prompt = UnsavedChanges::with_labels("Save?", "Write", "Discard", "Keep editing");
    let now = Instant::now();
    for event in [
        Event::Action(Action::Parent, 1),
        Event::Action(Action::Escape, 1),
        Event::Key(KeyCode::Esc.into()),
        Event::Action(Action::Accept, 1),
    ] {
        prompt.request(Action::QUIT);
        prompt.event(Event::Action(Action::Down, 2), now);
        assert_eq!(
            prompt.event(event, now),
            Outcome::Message(UnsavedDecision::Cancel)
        );
        assert!(!prompt.is_pending());
    }
    prompt.request(Action::QUIT);
    prompt.cancel();
    assert!(!prompt.is_pending());
    assert_eq!(
        prompt.event(Event::Action(Action::Accept, 1), now),
        Outcome::Ignored
    );
}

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
