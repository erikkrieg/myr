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
fn adjustable_fields_take_precedence_over_hl_navigation_only_while_focused() {
    use myr::focus::NavigationKeys;
    for profile in [
        NavigationKeys::Hl,
        NavigationKeys::ShiftHjkl,
        NavigationKeys::EscapeEnter,
    ] {
        let field = Field::new(NAME, "Rate", "10")
            .on_adjust(|text, step| Some((text.parse::<i32>().ok()? + step.delta()).to_string()));
        let draft = Form::new(vec![field, Field::new(OTHER, "Other", "")])
            .unwrap()
            .with_submit(Button::new(SAVE, "save", 's').unwrap())
            .unwrap();
        let mut form = FormSession::new(draft, SAVE, 's').unwrap();
        let mut focus = Focus::new(vec![Target::new(HOST, Kind::Input)], HOST).unwrap();
        let mut host = PaneHost::<()>::default();
        let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
        input.configure_navigation(profile, true, &mut focus);
        if profile == NavigationKeys::EscapeEnter {
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut form,
                    Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
                    Instant::now(),
                )
                .unwrap();
        }
        let mut send = |form: &mut FormSession, key| {
            input
                .event(
                    &mut host,
                    &mut focus,
                    form,
                    Event::Key(KeyEvent::new(KeyCode::Char(key), KeyModifiers::NONE)),
                    Instant::now(),
                )
                .unwrap()
        };
        for (key, expected) in [
            ('l', "11"),
            ('h', "10"),
            ('i', "10"),
            ('l', "l"),
            ('h', "lh"),
        ] {
            assert_eq!(send(&mut form, key), InputResult::Handled);
            assert_eq!(form.form.value(NAME), Some(expected), "{profile:?} {key}");
        }
        form.action(Action::Escape, 1);
        send(&mut form, 'j');
        assert!(form.focus.is_focused(OTHER));
        if profile == NavigationKeys::Hl {
            assert_eq!(send(&mut form, 'h'), InputResult::Action(Action::Parent, 1));
        }
    }
}

#[cfg(unix)]
#[test]
fn unresolved_json_blocks_every_submit_route_until_one_corrected_accept() {
    use myr::{
        Widget,
        crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
        form::{FormSettings, SubmissionError, SubmissionMode},
    };
    use std::{fs, os::unix::process::ExitStatusExt, path::PathBuf, process::ExitStatus};

    let dir = tempfile::tempdir().unwrap();
    let old = dir.path().join("existing");
    let new = dir.path().join("corrected");
    fs::write(&old, b"original").unwrap();
    let field = Field::new(NAME, "Path", old.to_str().unwrap()).on_activate("submit", "Save");
    let mut form = FormSession::new(
        Form::new(vec![field])
            .unwrap()
            .with_submit(Button::new(SAVE, "save", 's').unwrap())
            .unwrap(),
        SAVE,
        's',
    )
    .unwrap();
    form.configure(&FormSettings {
        editor_enabled: true,
        ..Default::default()
    });
    let mut focus = Focus::new(vec![Target::new(HOST, Kind::Input)], HOST).unwrap();
    focus.set_area(HOST, Rect::new(0, 0, 80, 16));
    let mut host = PaneHost::<()>::default();
    let save = Binding::new(vec![Key::ctrl('s')], Action::Save, "Save");
    let mut input = InputDispatcher::new(Keymap::new(vec![save]).unwrap());
    input.configure_navigation(myr::focus::NavigationKeys::Hl, true, &mut focus);
    let mut send = |input: &mut InputDispatcher, form: &mut FormSession, event| {
        input
            .event(&mut host, &mut focus, form, event, Instant::now())
            .unwrap()
    };
    let enter = || Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE));
    let edit = |input: &mut InputDispatcher, form: &mut FormSession| {
        form.edit_with("unused-editor");
        let request = input.take_editor_request(HOST, form).unwrap();
        PathBuf::from(request.command.get_args().last().unwrap())
    };
    let finish = |input: &mut InputDispatcher, form: &mut FormSession| {
        let status = Ok(ExitStatus::from_raw(0));
        assert_eq!(
            input.editor_finished(status, |_| WidgetRef::retained(
                form,
                std::convert::identity
            )),
            Some(myr::widget::Outcome::Handled)
        );
    };
    form.focus.focus(SAVE);
    let path = edit(&mut input, &mut form);
    assert_eq!(send(&mut input, &mut form, enter()), InputResult::Handled);
    fs::write(&path, "{").unwrap();
    finish(&mut input, &mut form);
    assert!(input.editor_owner().is_none());
    assert_eq!(form.form.value(NAME), old.to_str());

    let mut terminal = Terminal::new(TestBackend::new(80, 16)).unwrap();
    let render = |frame: &mut myr::ratatui::Frame, form: &mut FormSession| {
        form.render(frame, frame.area(), true, Theme::new(false));
    };
    terminal.draw(|frame| render(frame, &mut form)).unwrap();
    let click = |column, row| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column,
            row,
            modifiers: KeyModifiers::NONE,
        })
    };
    let click_control = |id| {
        let (_, area) = form.focus.areas().find(|(pane, _)| *pane == id).unwrap();
        click(area.x + 1, area.y + area.height / 2)
    };
    for event in [
        enter(),
        Event::Key(key('l')),
        Event::Key(key('s')),
        Event::Key(KeyEvent::new(KeyCode::Char('s'), KeyModifiers::CONTROL)),
        Event::Action(Action::Accept, 1),
        Event::Action(Action::Insert, 1),
        Event::Action(Action::Custom("submit"), 1),
        Event::Action(Action::Save, 1),
        Event::Action(Action::SaveClose, 1),
        click_control(SAVE),
        click_control(NAME),
        Event::Action(Action::Accept, 1),
        enter(),
    ] {
        assert_eq!(
            send(&mut input, &mut form, event.clone()),
            InputResult::Handled,
            "{event:?}"
        );
    }
    assert_eq!(form.focus.context().pane, NAME);
    assert_eq!(form.key(key('i'), Instant::now()), None);
    assert_eq!(form.mode(), Mode::Insert);
    for action in [Action::Save, Action::SaveClose, Action::Escape] {
        assert_eq!(
            send(&mut input, &mut form, Event::Action(action, 1)),
            InputResult::Handled
        );
    }
    for command in ["w", "wq"] {
        for event in [Event::Key(key(':')), Event::Paste(command.into()), enter()] {
            assert_eq!(send(&mut input, &mut form, event), InputResult::Handled);
        }
        assert_eq!(form.mode(), Mode::Normal);
    }
    form.action(Action::Commands, 1);
    form.paste("wq");
    terminal.draw(|frame| render(frame, &mut form)).unwrap();
    let buffer = terminal.backend().buffer();
    let row = (0..15)
        .rev()
        .find(|&y| {
            (0..80)
                .map(|x| buffer[(x, y)].symbol())
                .collect::<String>()
                .contains("wq")
        })
        .unwrap();
    let column = (0..80).find(|&x| buffer[(x, row)].symbol() == "w").unwrap();
    assert_eq!(
        send(&mut input, &mut form, click(column, row)),
        InputResult::Handled
    );
    assert_eq!(form.mode(), Mode::Normal);
    assert_eq!(
        form.prepare_submission(SubmissionMode::All),
        Err(SubmissionError::EditorDraftPending)
    );
    assert_eq!(fs::read(&path).unwrap(), b"{");
    assert!(!new.exists());
    assert_eq!(edit(&mut input, &mut form), path);
    fs::write(&path, serde_json::json!({"name": new}).to_string()).unwrap();
    finish(&mut input, &mut form);
    form.focus.focus(SAVE);
    assert_eq!(
        send(&mut input, &mut form, enter()),
        InputResult::Message(Action::Custom("submit"))
    );
    let submission = form.prepare_submission(SubmissionMode::All).unwrap();
    let mut values = submission.values();
    let (id, destination) = values.next().unwrap();
    assert_eq!((id, Some(destination)), (NAME, new.to_str()));
    assert_eq!(values.next(), None);
    fs::write(destination, b"updated").unwrap();
    assert_eq!(fs::read(new).unwrap(), b"updated");
    assert_eq!(fs::read(old).unwrap(), b"original");
}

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
    input.configure_navigation(myr::focus::NavigationKeys::Hl, true, &mut focus);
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
    assert_eq!(form.mode(), Mode::Insert);
    send(
        &mut input,
        &mut host,
        &mut focus,
        &mut form,
        KeyCode::Char('k'),
    );
    assert_eq!(form.form.value(OTHER), Some("k"));
    send(&mut input, &mut host, &mut focus, &mut form, KeyCode::Enter);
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
    let view = WidgetRef::retained(&mut form, std::convert::identity);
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
