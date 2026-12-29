use super::*;
use crate::{
    Widget,
    focus::{Context, Mode},
    keys::{Binding, Key, Keymap},
    widget::{Outcome, View, WidgetRef},
};
use std::cell::Cell;

#[derive(Default)]
struct AppWidget {
    text: String,
    conflicting: bool,
}
impl Widget for AppWidget {
    type Settings = ();
    type Message = String;
    fn render(&mut self, _: &mut Frame, _: View) {}
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            mode: Mode::Filter,
            kind: Kind::Input,
        })
    }
    fn bindings(&self, _: PaneId) -> Vec<Binding> {
        let mut bindings = vec![
            Binding::new(
                vec![Key::char('x')],
                Action::Custom("widget"),
                "Widget action",
            )
            .modes(&[Mode::Filter]),
        ];
        if self.conflicting {
            bindings.push(
                Binding::new(vec![Key::char('x')], Action::Custom("conflict"), "Conflict")
                    .modes(&[Mode::Filter]),
            );
        }
        bindings
    }
    fn event(&mut self, event: WidgetEvent, _: Instant) -> Outcome<String> {
        match event {
            WidgetEvent::Paste(text) => {
                self.text.push_str(&text);
                Outcome::Message(self.text.clone())
            }
            WidgetEvent::Action(Action::Custom("widget"), count) => {
                Outcome::Message(format!("widget {count}"))
            }
            _ => Outcome::Ignored,
        }
    }
}
fn no_app_widget(_: PaneId) -> AppWidget {
    panic!("Framework input must not select an application widget")
}

#[test]
fn configured_input_uses_one_lazy_selector_and_preserves_typed_messages_and_actions() {
    let mut host = Host::new();
    let mut widget = AppWidget::default();
    let selected = Cell::new(0);
    let mut input = host
        .session
        .input(&mut host.input, &mut host.host, &mut host.focus);
    let active = input
        .active(|id| {
            assert_eq!(id, PaneId("body"));
            WidgetRef::retained(&mut widget, std::convert::identity)
        })
        .unwrap();
    assert_eq!(active.context, input.context(|_| &mut widget));
    assert_eq!(active.context.mode, Mode::Filter);
    assert!(
        active
            .bindings()
            .any(|b| b.action == Action::Custom("widget"))
    );
    let result = input
        .event(
            WidgetEvent::Paste("retained".into()),
            Instant::now(),
            |id| {
                assert_eq!(id, PaneId("body"));
                selected.set(selected.get() + 1);
                WidgetRef::retained(&mut widget, std::convert::identity)
            },
        )
        .unwrap();
    assert_eq!(selected.get(), 1);
    assert_eq!(result, InputResult::Message("retained".to_owned()));
    assert_eq!(widget.text, "retained");
    assert_eq!(
        input
            .event(
                WidgetEvent::Key(KeyCode::Char('x').into()),
                Instant::now(),
                |_| &mut widget
            )
            .unwrap(),
        InputResult::Message("widget 1".into())
    );
    assert_eq!(
        input
            .event(
                WidgetEvent::Action(Action::Custom("host"), 7),
                Instant::now(),
                |_| &mut widget
            )
            .unwrap(),
        InputResult::Action(Action::Custom("host"), 7)
    );
    assert_eq!(
        input
            .event(
                WidgetEvent::Key(KeyCode::Char('z').into()),
                Instant::now(),
                |_| &mut widget
            )
            .unwrap(),
        InputResult::Ignored
    );
}

#[test]
fn configured_framework_input_is_lazy_in_filter_and_pane_modes() {
    for command in ["theme", "panes"] {
        let mut host = Host::new();
        host.input.set_keymap(
            Keymap::new(vec![
                Binding::new(vec![Key::ctrl('c')], Action::Custom("quit"), "Quit").modes(&[
                    Mode::Normal,
                    Mode::Filter,
                    Mode::Pane,
                ]),
            ])
            .unwrap(),
        );
        host.session.action(Action::Custom(command));
        host.configuration().unwrap().sync();
        {
            let mut input = host
                .session
                .input(&mut host.input, &mut host.host, &mut host.focus);
            assert_eq!(input.context(no_app_widget).mode, Mode::Normal);
            assert_eq!(
                input
                    .event(
                        WidgetEvent::Action(Action::Filter, 1),
                        Instant::now(),
                        no_app_widget
                    )
                    .unwrap(),
                InputResult::Handled
            );
            assert_eq!(
                input
                    .event(
                        WidgetEvent::Paste("a".into()),
                        Instant::now(),
                        no_app_widget
                    )
                    .unwrap(),
                InputResult::Handled
            );
            let active = input.active(no_app_widget).unwrap();
            assert_eq!(active.context, input.context(no_app_widget));
            assert_eq!(active.context.mode, Mode::Filter);
            assert!(
                active
                    .bindings()
                    .any(|b| b.action == Action::Custom("quit"))
            );
            assert_eq!(
                input
                    .event(
                        WidgetEvent::Key(KeyEvent::new(KeyCode::Char('c'), KeyModifiers::CONTROL)),
                        Instant::now(),
                        no_app_widget
                    )
                    .unwrap(),
                InputResult::Action(Action::Custom("quit"), 1)
            );
            assert_eq!(
                input
                    .event(
                        WidgetEvent::Action(Action::Custom("host"), 4),
                        Instant::now(),
                        no_app_widget
                    )
                    .unwrap(),
                InputResult::Action(Action::Custom("host"), 4)
            );
        }
        host.host.focus_mut(&mut host.focus).set_mode(Mode::Pane);
        {
            let mut input = host
                .session
                .input(&mut host.input, &mut host.host, &mut host.focus);
            assert_eq!(input.context(no_app_widget).mode, Mode::Pane);
            assert_eq!(
                input.active(no_app_widget).unwrap().context.mode,
                Mode::Pane
            );
        }
        host.host.focus_mut(&mut host.focus).set_mode(Mode::Normal);
        let mut input = host
            .session
            .input(&mut host.input, &mut host.host, &mut host.focus);
        input
            .event(
                WidgetEvent::Key(KeyCode::Esc.into()),
                Instant::now(),
                no_app_widget,
            )
            .unwrap();
        assert_eq!(input.context(no_app_widget).mode, Mode::Normal);
        assert_eq!(
            input
                .event(
                    WidgetEvent::Key(KeyCode::Char('z').into()),
                    Instant::now(),
                    no_app_widget
                )
                .unwrap(),
            InputResult::Handled
        );
    }
}

#[test]
fn configured_input_propagates_binding_errors_without_delivering_input() {
    let mut host = Host::new();
    let mut widget = AppWidget {
        conflicting: true,
        ..Default::default()
    };
    let mut input = host
        .session
        .input(&mut host.input, &mut host.host, &mut host.focus);
    let error = input.active(|_| &mut widget).err().unwrap();
    assert_eq!(
        input
            .event(
                WidgetEvent::Key(KeyCode::Char('x').into()),
                Instant::now(),
                |_| &mut widget
            )
            .err(),
        Some(error)
    );
    assert!(widget.text.is_empty());
}

#[test]
fn configured_input_returns_mouse_focus_for_host_policy_and_redispatch() {
    use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
    let mut host = Host::new();
    let document = parse("mouse.myr", "screen home [body themes]").unwrap();
    let config = host
        .session
        .definition
        .resolve(&document.overrides)
        .unwrap();
    host.screen = config.screen("home").unwrap().clone();
    host.focus
        .replace_targets(host.screen.layout().panes())
        .unwrap();
    host.session.publish(config);
    let mut terminal = Terminal::new(TestBackend::new(100, 30)).unwrap();
    terminal.draw(|f| terminal::draw(&mut host, f)).unwrap();
    let mouse = MouseEvent {
        kind: MouseEventKind::Down(MouseButton::Left),
        column: 75,
        row: 4,
        modifiers: KeyModifiers::NONE,
    };
    let result = host
        .session
        .input(&mut host.input, &mut host.host, &mut host.focus)
        .event(WidgetEvent::Mouse(mouse), Instant::now(), |_| {
            AppWidget::default()
        })
        .unwrap();
    assert_eq!(result, InputResult::Focus(THEMES, mouse));
    assert_eq!(host.focus.context().pane, PaneId("body"));
    host.host.open(
        THEMES,
        host.screen.layout(),
        Size::new(100, 30),
        &mut host.focus,
    );
    host.configuration().unwrap().sync();
    let result = host
        .session
        .input(&mut host.input, &mut host.host, &mut host.focus)
        .event(WidgetEvent::Mouse(mouse), Instant::now(), no_app_widget)
        .unwrap();
    assert_eq!(result, InputResult::Handled);
}

#[test]
fn utility_completion_restores_focus_resets_keys_and_preserves_app_arguments() {
    use crate::interaction::{CommandResult, UtilityIntent, UtilityMessage, UtilityPanes};
    let mut host = Host::new();
    let mut utilities = UtilityPanes::new(
        PaneId("help"),
        PaneId("commands"),
        PaneId("body"),
        host.session.theme(),
    )
    .unwrap();
    host.input.set_keymap(
        Keymap::new(vec![Binding::new(
            vec![Key::char('g'), Key::char('g')],
            Action::First,
            "First",
        )])
        .unwrap(),
    );
    host.input
        .event(
            &mut host.host,
            &mut host.focus,
            &mut crate::widget::Draw(|_: &mut Frame, _: View| {}),
            WidgetEvent::Key(KeyCode::Char('g').into()),
            Instant::now(),
        )
        .unwrap();
    assert!(!host.input.pending_label().is_empty());
    let expected = UtilityIntent::Invocation(Action::Custom("cd"), "folder with spaces".into());
    let result = host
        .session
        .input(&mut host.input, &mut host.host, &mut host.focus)
        .complete_utility(
            &mut utilities,
            UtilityMessage::Command(CommandResult::Invocation(
                Action::Custom("cd"),
                "folder with spaces".into(),
            )),
            host.screen.layout(),
            Size::new(80, 24),
        )
        .unwrap();
    assert_eq!(result, Some(expected));
    assert!(host.input.pending_label().is_empty());
    assert_eq!(host.focus.context().pane, PaneId("body"));
    let result = host
        .session
        .input(&mut host.input, &mut host.host, &mut host.focus)
        .complete_utility(
            &mut utilities,
            UtilityMessage::Help(Action::Yank),
            host.screen.layout(),
            Size::new(80, 24),
        )
        .unwrap();
    assert_eq!(result, None);
    assert!(host.input.clipboard().requested());
}

#[test]
fn utility_completion_handles_framework_commands_and_errors_before_app_dispatch() {
    use crate::interaction::{CommandResult, UtilityMessage, UtilityPanes};
    let mut host = Host::new();
    let mut utilities = UtilityPanes::new(
        PaneId("help"),
        PaneId("commands"),
        PaneId("body"),
        host.session.theme(),
    )
    .unwrap();
    for (argument, valid) in [("escapeEnter", true), ("invalid", false)] {
        let result = host
            .session
            .input(&mut host.input, &mut host.host, &mut host.focus)
            .complete_utility(
                &mut utilities,
                UtilityMessage::Command(CommandResult::Invocation(
                    Action::Custom("navigationKeys"),
                    argument.into(),
                )),
                host.screen.layout(),
                Size::new(80, 24),
            );
        if valid {
            assert_eq!(result.unwrap(), None);
            assert_eq!(
                host.session
                    .take_update()
                    .unwrap()
                    .app()
                    .navigation_keys
                    .value,
                crate::focus::NavigationKeys::EscapeEnter
            );
        } else {
            assert!(result.unwrap_err().contains("navigationKeys"));
            assert!(host.session.take_update().is_none());
        }
        assert_eq!(host.focus.context().pane, PaneId("body"));
    }
    let result = host
        .session
        .input(&mut host.input, &mut host.host, &mut host.focus)
        .complete_utility(
            &mut utilities,
            UtilityMessage::Help(Action::Custom("theme")),
            host.screen.layout(),
            Size::new(80, 24),
        )
        .unwrap();
    assert_eq!(result, None);
    host.configuration().unwrap().sync();
    assert_eq!(host.host.floating(), Some(THEMES));
}

#[test]
fn cancelled_or_missing_utility_origin_never_invokes_a_command() {
    use crate::interaction::{CommandResult, UtilityMessage, UtilityPanes};
    let mut host = Host::new();
    for origin in [PaneId("body"), PaneId("removed")] {
        let mut utilities = UtilityPanes::new(
            PaneId("help"),
            PaneId("commands"),
            origin,
            host.session.theme(),
        )
        .unwrap();
        let message = if origin == PaneId("body") {
            UtilityMessage::Command(CommandResult::Close)
        } else {
            UtilityMessage::Command(CommandResult::Invocation(
                Action::Custom("navigationKeys"),
                "escapeEnter".into(),
            ))
        };
        let result = host
            .session
            .input(&mut host.input, &mut host.host, &mut host.focus)
            .complete_utility(
                &mut utilities,
                message,
                host.screen.layout(),
                Size::new(80, 24),
            )
            .unwrap();
        assert_eq!(result, None);
        assert!(host.session.take_update().is_none());
        assert_eq!(host.focus.context().pane, PaneId("body"));
    }
}
