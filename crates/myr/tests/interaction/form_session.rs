use super::*;
use myr::{
    button::Button,
    form::{Field, Form, FormSession},
    interaction::{InputDispatcher, InputResult},
    pane::PaneHost,
    widget::{Event, WidgetRef},
};
const HOST: PaneId = PaneId("editor");
const NAME: PaneId = PaneId("name");
const OTHER: PaneId = PaneId("other");
const SAVE: PaneId = PaneId("save");
#[test]
fn composed_forms_keep_field_input_and_discover_own_commands() {
    let mut form = FormSession::new(
        Form::new(vec![
            Field::new(NAME, "Name", ""),
            Field::new(OTHER, "Other", ""),
        ])
        .unwrap()
        .with_submit(Button::new(SAVE, "save", 's').unwrap())
        .unwrap(),
        SAVE,
        's',
    )
    .unwrap()
    .with_host_commands();
    let mut focus = Focus::new(vec![Target::new(HOST, Kind::Input)], HOST).unwrap();
    let mut host = PaneHost::<()>::default();
    let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    let send = |input: &mut InputDispatcher,
                host: &mut PaneHost<()>,
                focus: &mut Focus,
                form: &mut FormSession,
                code| {
        input
            .event(
                host,
                focus,
                form,
                Event::Key(KeyEvent::new(code, KeyModifiers::NONE)),
                Instant::now(),
            )
            .unwrap()
    };
    send(
        &mut input,
        &mut host,
        &mut focus,
        &mut form,
        KeyCode::Char('i'),
    );
    send(
        &mut input,
        &mut host,
        &mut focus,
        &mut form,
        KeyCode::Char('j'),
    );
    assert_eq!(form.form.value(NAME), Some("j"));
    send(&mut input, &mut host, &mut focus, &mut form, KeyCode::Tab);
    assert_eq!(form.focus.context().pane, OTHER);
    assert_eq!(form.mode(), Mode::Normal);
    send(
        &mut input,
        &mut host,
        &mut focus,
        &mut form,
        KeyCode::Char('k'),
    );
    assert_eq!(form.focus.context().pane, NAME);
    send(&mut input, &mut host, &mut focus, &mut form, KeyCode::Enter);
    send(&mut input, &mut host, &mut focus, &mut form, KeyCode::Esc);
    assert_eq!(form.mode(), Mode::Normal);
    assert_eq!(
        input
            .event(
                &mut host,
                &mut focus,
                &mut form,
                Event::Action(Action::SaveClose, 1),
                Instant::now()
            )
            .unwrap(),
        InputResult::Message(Action::SaveClose)
    );
    assert!(form.form.is_dirty());
    let view = WidgetRef::new(&mut form, |a| a);
    let active = input.active_for(focus.context(), &view).unwrap();
    assert!(active.bindings().all(|b| b.pane == Some(HOST)));
    let mut app = myr::actions::ActionCatalog::default();
    app.define(
        myr::commands::Command::new("wq", "Save document and quit", Action::SaveClose).into(),
    );
    let catalog = active.actions(&app);
    let save = catalog
        .entries
        .iter()
        .find(|a| a.action == Action::SaveClose)
        .unwrap();
    assert_eq!(save.label, "Save and close");
    assert_eq!(save.scope, myr::keys::CommandScope::Pane);
    assert!(catalog.commands().is_ok());
}

#[test]
fn composed_form_local_commands_accept_and_cancel_without_editing_fields() {
    let mut form = FormSession::new(
        Form::new(vec![Field::new(NAME, "Name", "original")])
            .unwrap()
            .with_submit(Button::new(SAVE, "save", 's').unwrap())
            .unwrap(),
        SAVE,
        's',
    )
    .unwrap();
    let mut focus = Focus::new(vec![Target::new(HOST, Kind::Input)], HOST).unwrap();
    let mut host = PaneHost::<()>::default();
    let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    for event in [
        Event::Action(Action::Commands, 1),
        Event::Paste("wq".into()),
    ] {
        input
            .event(&mut host, &mut focus, &mut form, event, Instant::now())
            .unwrap();
    }
    assert_eq!(
        input
            .event(
                &mut host,
                &mut focus,
                &mut form,
                Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
                Instant::now()
            )
            .unwrap(),
        InputResult::Message(Action::SaveClose)
    );
    form.action(Action::Commands, 1);
    form.action(Action::Escape, 1);
    assert_eq!(form.mode(), Mode::Normal);
    assert_eq!(form.form.value(NAME), Some("original"));
}

#[test]
fn local_form_commands_reserve_a_footer_and_keep_fields_visible() {
    let mut form = FormSession::new(
        Form::new(vec![Field::new(NAME, "Name", "original")])
            .unwrap()
            .with_submit(Button::new(SAVE, "save", 's').unwrap())
            .unwrap(),
        SAVE,
        's',
    )
    .unwrap();
    form.action(Action::Commands, 1);
    form.paste("wq");
    for width in [26, 80] {
        let mut terminal = Terminal::new(TestBackend::new(width, 14)).unwrap();
        terminal
            .draw(|frame| form.render(frame, frame.area(), true, Theme::new(false)))
            .unwrap();
        let buffer = terminal.backend().buffer();
        let row = |y| {
            (0..width)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
        };
        assert!(row(1).contains("original"));
        assert!(row(13).contains(": wq"));
        let text: String = buffer.content().iter().map(|c| c.symbol()).collect();
        assert!(text.contains("Save and close"));
        assert!(!text.contains("commands"), "No nested command pane");
    }
    assert_eq!(form.form.value(NAME), Some("original"));
    form.action(Action::Escape, 1);
    assert_eq!(form.mode(), Mode::Normal);
}
