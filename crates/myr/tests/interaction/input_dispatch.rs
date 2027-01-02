use super::*;
use myr::{
    Widget,
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    interaction::{InputDispatcher, InputResult},
    keys::{DefaultBindings, KeymapOptions},
    layout::*,
    pane::PaneHost,
    ratatui::{Frame, layout::Size},
    widget::{Event, Outcome, View},
};
const TABLE: PaneId = PaneId("table");
const OTHER: PaneId = PaneId("other");
fn key(code: KeyCode) -> Event {
    Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
}
fn focus() -> Focus {
    let mut focus = Focus::new(
        vec![
            Target::new(TABLE, Kind::Rows),
            Target::new(OTHER, Kind::Display),
        ],
        TABLE,
    )
    .unwrap();
    focus.set_area(TABLE, Rect::new(0, 0, 30, 10));
    focus.set_area(OTHER, Rect::new(30, 0, 30, 10));
    focus
}
#[test]
fn displayed_bindings_control_dispatch_sequences_counts_and_domain_actions() {
    let mut widget = super::table_composition::widget();
    let mut focus = focus();
    let mut host = PaneHost::<()>::default();
    let map = Keymap::with_options(
        vec![
            Binding::new(
                vec![Key::char('j')],
                Action::Custom("hostDown"),
                "Host down",
            ),
            Binding::new(vec![Key::char('x')], Action::Custom("export"), "Export"),
        ],
        KeymapOptions {
            counted_motions: true,
        },
    )
    .unwrap();
    let mut input = InputDispatcher::new(map);
    let active = input.active_for(focus.context(), &widget).unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.keys == [Key::char('j')] && b.action == Action::Down)
    );
    assert!(
        !active
            .bindings()
            .any(|b| b.action == Action::Custom("hostDown"))
    );
    for code in [KeyCode::Char('j'), KeyCode::Char('2'), KeyCode::Char('j')] {
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut widget,
                    key(code),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Handled
        );
    }
    assert_eq!(widget.session.picker.rows.current(), Some(&2));
    for code in [KeyCode::Char('g'), KeyCode::Char('g')] {
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                key(code),
                Instant::now(),
            )
            .unwrap();
    }
    assert_eq!(widget.session.picker.rows.current(), Some(&1));
    assert_eq!(
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                key(KeyCode::Char('x')),
                Instant::now()
            )
            .unwrap(),
        InputResult::Action(Action::Custom("export"), 1)
    );
    assert_eq!(
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                Event::Action(Action::Custom("export"), 4),
                Instant::now()
            )
            .unwrap(),
        InputResult::Action(Action::Custom("export"), 4)
    );
}
#[test]
fn pane_mode_bypasses_widget_filter_and_mouse_respects_focus_scope() {
    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        let mut widget = super::table_composition::widget();
        let mut focus = focus();
        let mut host = PaneHost::<()>::default();
        let mut input = InputDispatcher::new(
            Keymap::new(Keymap::defaults([
                DefaultBindings::Common,
                DefaultBindings::PaneNavigation,
            ]))
            .unwrap(),
        );
        input.configure_navigation(myr::focus::NavigationKeys::Hl, true, &mut focus);
        for event in [
            key(KeyCode::Char('/')),
            Event::Paste("al".into()),
            Event::Action(Action::PaneMode, 1),
        ] {
            input
                .event(&mut host, &mut focus, &mut widget, event, Instant::now())
                .unwrap();
        }
        let active = input.active_for(focus.context(), &widget).unwrap();
        assert_eq!(active.context.mode, Mode::Pane);
        assert!(!active.bindings().any(|b| b.action == Action::Sort));
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                key(KeyCode::Char('l')),
                Instant::now(),
            )
            .unwrap();
        assert_eq!(focus.context().pane, OTHER);
        assert_eq!(widget.session.picker.query.value(), "al");
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                key(KeyCode::Esc),
                Instant::now(),
            )
            .unwrap();
        assert_eq!(focus.context().mode, Mode::Normal);
        focus.focus(TABLE);
        let mouse = MouseEvent {
            kind: MouseEventKind::Down(button),
            column: 35,
            row: 1,
            modifiers: KeyModifiers::NONE,
        };
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut widget,
                    Event::Mouse(mouse),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Focus(OTHER, mouse)
        );
        assert_eq!(focus.context().pane, TABLE);
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut widget,
                    Event::Mouse(MouseEvent {
                        kind: MouseEventKind::ScrollDown,
                        ..mouse
                    }),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Ignored
        );
        let config = resolve(
            &PaneCatalog::new(
                [TABLE, OTHER]
                    .into_iter()
                    .map(|id| PaneSpec {
                        name: id.0.to_string().into(),
                        id,
                        kind: Kind::Rows,
                        minimum: Size::new(1, 1),
                        widget: WidgetSettings::default(),
                        defaults: Default::default(),
                    })
                    .collect(),
            )
            .unwrap(),
            &[
                ScreenSpec::new("main", LayoutSpec::new(GridSpec::rows(&[&["other"]])))
                    .with_floating(&["table"]),
            ],
            &Overrides::default(),
        )
        .unwrap();
        let layout = config.screen("main").unwrap().layout();
        host.open(TABLE, layout, Size::new(60, 10), &mut focus);
        host.focus_mut(&mut focus)
            .set_area(TABLE, Rect::new(0, 0, 30, 10));
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut widget,
                    Event::Mouse(mouse),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Ignored
        );
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                key(KeyCode::Esc),
                Instant::now(),
            )
            .unwrap();
        assert_eq!(host.floating(), Some(TABLE));
        assert_eq!(widget.session.picker.query.value(), "");
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                key(KeyCode::Esc),
                Instant::now(),
            )
            .unwrap();
        assert_eq!(host.floating(), None);
    }
}

#[test]
fn text_keys_paste_and_enter_reach_the_widget_and_bindings_validate() {
    struct Input {
        text: String,
    }
    impl Widget for Input {
        type Settings = ();
        type Message = String;
        fn configure(&mut self, _: &()) {}
        fn render(&mut self, _: &mut Frame, _: View) {}
        fn context(&self, pane: PaneId) -> Option<Context> {
            Some(Context {
                pane,
                kind: Kind::Input,
                mode: Mode::Insert,
            })
        }
        fn event(&mut self, event: Event, _: Instant) -> Outcome<String> {
            match event {
                Event::Key(key) => {
                    if let KeyCode::Char(c) = key.code {
                        self.text.push(c);
                    }
                }
                Event::Paste(text) => self.text.push_str(&text),
                Event::Action(Action::Accept, _) => return Outcome::Message(self.text.clone()),
                _ => return Outcome::Ignored,
            }
            Outcome::Handled
        }
    }
    let mut widget = Input {
        text: String::new(),
    };
    let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    let mut focus = focus();
    let mut host = PaneHost::<()>::default();
    let context = widget.context(TABLE).unwrap();
    assert!(
        input
            .active(context, vec![])
            .unwrap()
            .bindings()
            .any(|b| b.action == Action::Accept)
    );
    for event in [key(KeyCode::Char('a')), Event::Paste("bc".into())] {
        input
            .event(&mut host, &mut focus, &mut widget, event, Instant::now())
            .unwrap();
    }
    assert_eq!(
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                key(KeyCode::Enter),
                Instant::now()
            )
            .unwrap(),
        InputResult::Message("abc".into())
    );
    let binding = Binding::new(vec![Key::char('x')], Action::Down, "Duplicate");
    assert!(
        input
            .active(focus.context(), vec![binding.clone(), binding])
            .is_err()
    );
}

fn enter_sequence() -> Binding {
    Binding::new(
        vec![Key::code(KeyCode::Enter), Key::char('x')],
        Action::Custom("export"),
        "Export",
    )
    .modes(&[Mode::Insert, Mode::Filter, Mode::Command])
}

fn assert_enter_sequence(host_bindings: Vec<Binding>, widget_bindings: Vec<Binding>) {
    struct Input(Vec<Binding>);
    impl Widget for Input {
        type Settings = ();
        type Message = KeyCode;
        fn configure(&mut self, _: &()) {}
        fn render(&mut self, _: &mut Frame, _: View) {}
        fn bindings(&self, _: PaneId) -> Vec<Binding> {
            self.0.clone()
        }
        fn event(&mut self, event: Event, _: Instant) -> Outcome<KeyCode> {
            match event {
                Event::Key(key) => Outcome::Message(key.code),
                _ => Outcome::Ignored,
            }
        }
    }

    let mut input = InputDispatcher::new(Keymap::new(host_bindings).unwrap());
    let mut widget = Input(widget_bindings);
    let mut host = PaneHost::<()>::default();
    let now = Instant::now();
    for (mode, kind) in [
        (Mode::Insert, Kind::Input),
        (Mode::Filter, Kind::Rows),
        (Mode::Command, Kind::Input),
    ] {
        let mut focus = Focus::new(vec![Target::new(TABLE, kind)], TABLE).unwrap();
        assert!(focus.set_mode(mode));
        let mut send = |code| {
            input
                .event(&mut host, &mut focus, &mut widget, key(code), now)
                .unwrap()
        };
        let x = KeyCode::Char('x');
        assert_eq!(send(x), InputResult::Message(x));
        assert_eq!(send(KeyCode::Enter), InputResult::Handled);
        assert_eq!(send(x), InputResult::Action(Action::Custom("export"), 1));
    }
}

#[test]
fn host_enter_sequence_takes_precedence_over_text_accept() {
    assert_enter_sequence(vec![enter_sequence()], vec![]);
}

#[test]
fn widget_enter_sequence_takes_precedence_over_text_accept() {
    assert_enter_sequence(vec![], vec![enter_sequence()]);
}

#[test]
fn widget_context_drives_discovery_and_dispatch_until_pane_mode_takes_over() {
    let mut widget = super::table_composition::widget();
    let mut focus = focus();
    let mut host = PaneHost::<()>::default();
    let mut input = InputDispatcher::new(
        Keymap::new(Keymap::defaults([
            DefaultBindings::Common,
            DefaultBindings::PaneNavigation,
        ]))
        .unwrap(),
    );
    input
        .event(
            &mut host,
            &mut focus,
            &mut widget,
            key(KeyCode::Char('/')),
            Instant::now(),
        )
        .unwrap();
    let active = input.active_for(focus.context(), &widget).unwrap();
    assert_eq!(active.context.mode, Mode::Filter);
    assert_eq!(
        InputDispatcher::context_for(focus.context(), &widget),
        active.context
    );
    assert!(!active.bindings().any(|b| b.action == Action::Sort));
    input
        .event(
            &mut host,
            &mut focus,
            &mut widget,
            key(KeyCode::Char('j')),
            Instant::now(),
        )
        .unwrap();
    assert_eq!(widget.session.picker.query.value(), "j");
    input
        .event(
            &mut host,
            &mut focus,
            &mut widget,
            Event::Action(Action::PaneMode, 1),
            Instant::now(),
        )
        .unwrap();
    assert_eq!(
        input
            .active_for(focus.context(), &widget)
            .unwrap()
            .context
            .mode,
        Mode::Pane
    );
    input
        .event(
            &mut host,
            &mut focus,
            &mut widget,
            key(KeyCode::Char('l')),
            Instant::now(),
        )
        .unwrap();
    assert_eq!(focus.context().pane, OTHER);
    assert_eq!(widget.session.picker.query.value(), "j");
}

#[test]
fn every_button_focuses_then_delivers_once_and_skips_non_focusable_panes() {
    struct Clicks(usize);
    impl Widget for Clicks {
        type Settings = ();
        type Message = MouseEvent;
        fn configure(&mut self, _: &()) {}
        fn render(&mut self, _: &mut Frame, _: View) {}
        fn event(&mut self, event: Event, _: Instant) -> Outcome<MouseEvent> {
            if let Event::Mouse(mouse) = event {
                self.0 += 1;
                Outcome::Message(mouse)
            } else {
                Outcome::Ignored
            }
        }
    }
    for button in [MouseButton::Left, MouseButton::Right, MouseButton::Middle] {
        let mut focus = focus();
        let mut host = PaneHost::<()>::default();
        let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
        let mut origin = Clicks(0);
        let mut destination = Clicks(0);
        let mouse = MouseEvent {
            kind: MouseEventKind::Down(button),
            column: 35,
            row: 1,
            modifiers: KeyModifiers::NONE,
        };
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut origin,
                    Event::Mouse(mouse),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Focus(OTHER, mouse)
        );
        assert_eq!(origin.0, 0);
        focus.focus(OTHER);
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut destination,
                    Event::Mouse(mouse),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Message(mouse)
        );
        assert_eq!(destination.0, 1);
        focus
            .replace_targets(vec![
                Target::new(TABLE, Kind::Rows),
                Target::new(OTHER, Kind::Display).with_focusable(false),
            ])
            .unwrap();
        focus.set_area(TABLE, Rect::new(0, 0, 30, 10));
        focus.set_area(OTHER, Rect::new(30, 0, 30, 10));
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut origin,
                    Event::Mouse(mouse),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Ignored
        );
        assert_eq!(origin.0, 0);
    }
}

#[test]
fn sort_overlay_routes_mouse_outside_owner_and_bypasses_parent_buttons() {
    use myr::{
        button::{ActionButton, ActionPanel},
        pane::Pane,
        widget::WidgetRef,
    };
    let mut panel = ActionPanel::new(
        super::table_composition::widget(),
        vec![ActionButton::new("Create", Action::Custom("create")).shortcut(Key::char('n'))],
    );
    let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    let mut host = PaneHost::<()>::default();
    let mut focus = focus();
    let now = Instant::now();
    input
        .event(
            &mut host,
            &mut focus,
            &mut panel,
            key(KeyCode::Char('s')),
            now,
        )
        .unwrap();
    assert!(panel.overlay_active());
    let mut terminal = Terminal::new(TestBackend::new(90, 24)).unwrap();
    terminal
        .draw(|f| {
            Pane::new("table")
                .focused(true)
                .with_widget(&mut panel)
                .draw(f, Rect::new(0, 0, 30, 24), Theme::new(false))
        })
        .unwrap();
    let popup = myr::pane::Placement::Center {
        width: 64,
        height: 7,
    }
    .area(Rect::new(0, 0, 90, 24));
    // This part of the popup is over the other pane, outside the table's hit area.
    let click = |x, y| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        })
    };
    {
        let mut adapted = WidgetRef::retained(&mut panel, std::convert::identity);
        assert!(adapted.overlay_active());
        assert_eq!(adapted.copy_text().unwrap(), "Amount ↑ · ascending");
        assert_eq!(
            input
                .event(
                    &mut host,
                    &mut focus,
                    &mut adapted,
                    click(40, popup.y + 2),
                    now
                )
                .unwrap(),
            InputResult::Handled
        );
        assert_eq!(adapted.copy_text().unwrap(), "Amount ↓ · descending");
    }
    assert_eq!(focus.context().pane, TABLE);
    // Clicking beneath the dialog, Tab, and button shortcuts cannot activate the parent.
    let button = panel.button_area(Action::Custom("create")).unwrap();
    for event in [
        click(35, 0),
        click(button.x, button.y),
        key(KeyCode::Tab),
        key(KeyCode::Char('n')),
    ] {
        assert_eq!(
            input
                .event(&mut host, &mut focus, &mut panel, event, now)
                .unwrap(),
            InputResult::Handled
        );
        assert!(panel.overlay_active());
    }
    input
        .event(&mut host, &mut focus, &mut panel, key(KeyCode::Enter), now)
        .unwrap();
    assert!(!panel.overlay_active());
    assert_eq!(panel.content.session.picker.rows.ids(), &[2, 3, 1]);
    assert!(matches!(
        input
            .event(&mut host, &mut focus, &mut panel, click(35, 0), now)
            .unwrap(),
        InputResult::Focus(OTHER, _)
    ));
}
