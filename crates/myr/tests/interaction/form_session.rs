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
fn local_form_commands_overlay_content_without_reflow_and_use_the_pane_footer() {
    use myr::{
        Widget,
        crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
        pane::Pane,
    };
    for width in [26, 80] {
        for bordered in [true, false] {
            let mut form = FormSession::new(
                Form::new(vec![
                    Field::new(NAME, "Name", "original"),
                    Field::new(PaneId("second"), "Second", "second value"),
                    Field::new(PaneId("third"), "Third", "third value"),
                    Field::new(OTHER, "Other", "last value"),
                ])
                .unwrap()
                .with_submit(Button::new(SAVE, "save", 's').unwrap())
                .unwrap(),
                SAVE,
                's',
            )
            .unwrap();
            form.focus.focus(OTHER);
            let mut terminal = Terminal::new(TestBackend::new(width, 18)).unwrap();
            let render = |form: &mut FormSession, terminal: &mut Terminal<TestBackend>| {
                terminal
                    .draw(|frame| {
                        let mut pane = Pane::new("editor").focused(true);
                        pane.bordered = bordered;
                        pane.with_widget(form)
                            .draw(frame, frame.area(), Theme::new(false));
                    })
                    .unwrap();
            };
            render(&mut form, &mut terminal);
            let before = terminal.backend().buffer().clone();
            form.action(Action::Commands, 1);
            render(&mut form, &mut terminal);
            for query in ["", "wq"] {
                if !query.is_empty() {
                    form.paste(query);
                }
                render(&mut form, &mut terminal);
                let after = terminal.backend().buffer();
                for y in 0..8 {
                    for x in 0..width {
                        assert_eq!(
                            after[(x, y)].symbol(),
                            before[(x, y)].symbol(),
                            "field moved at {x},{y}"
                        );
                    }
                }
                let bottom: String = (0..width).map(|x| after[(x, 17)].symbol()).collect();
                assert!(bottom.contains(&format!(": {query}")), "{bottom}");
                if bordered {
                    assert_eq!(after[(0, 17)], before[(0, 17)]);
                    assert_eq!(after[(width - 1, 17)], before[(width - 1, 17)]);
                }
                assert_eq!(form.focus.context().pane, OTHER);
                assert_eq!(form.form.value(NAME), Some("original"));
            }
            let after = terminal.backend().buffer();
            let row = (0..17)
                .find(|&y| {
                    (0..width)
                        .map(|x| after[(x, y)].symbol())
                        .collect::<String>()
                        .contains("wq")
                })
                .unwrap();
            let column = (0..width)
                .find(|&x| after[(x, row)].symbol() == "w")
                .unwrap();
            assert_eq!(
                form.event(
                    Event::Mouse(MouseEvent {
                        kind: MouseEventKind::Down(MouseButton::Left),
                        column,
                        row,
                        modifiers: KeyModifiers::NONE,
                    }),
                    Instant::now()
                ),
                myr::widget::Outcome::Message(Action::SaveClose)
            );
            render(&mut form, &mut terminal);
            assert_eq!(terminal.backend().buffer(), &before);
            form.action(Action::Commands, 1);
            form.action(Action::Escape, 1);
            render(&mut form, &mut terminal);
            assert_eq!(terminal.backend().buffer(), &before);
        }
    }
}
