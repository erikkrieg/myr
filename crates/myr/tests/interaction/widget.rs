use myr::{
    Widget,
    keys::Action,
    pane::{Footer, Pane},
    ratatui::{Frame, Terminal, backend::TestBackend, layout::Rect, widgets::Paragraph},
    selection::Rows,
    table::{Column, Table},
    theme::Theme,
    widget::{Event, Outcome, View},
};
use std::time::Instant;

#[test]
fn mapping_an_outcome_only_calls_the_converter_for_a_message() {
    let prefix = String::from("row");
    assert_eq!(
        Outcome::Message(3).map(|id| (prefix, id)),
        Outcome::Message(("row".into(), 3))
    );
    for outcome in [Outcome::<()>::Handled, Outcome::Ignored] {
        assert_eq!(outcome.clone().map(|_| panic!("no message")), outcome);
    }
}

struct Counter {
    count: usize,
    label: String,
    last_area: Rect,
}
impl Widget for Counter {
    type Settings = String;
    type Message = usize;
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.last_area = view.area;
        frame.render_widget(
            Paragraph::new(format!("{} {}", self.label, self.count)),
            view.area,
        );
    }
    fn event(&mut self, event: Event, _: Instant) -> Outcome<usize> {
        if matches!(event, Event::Action(Action::Accept, _)) {
            self.count += 1;
            Outcome::Message(self.count)
        } else {
            Outcome::Ignored
        }
    }
    fn context(&self, pane: myr::focus::PaneId) -> Option<myr::focus::Context> {
        Some(myr::focus::Context {
            pane,
            kind: myr::focus::Kind::Input,
            mode: myr::focus::Mode::Insert,
        })
    }
    fn configure(&mut self, label: &String) {
        self.label.clone_from(label);
    }
}
#[test]
fn pane_hosts_custom_content_and_leaves_state_with_the_widget() {
    let mut content = Counter {
        count: 4,
        label: "Visits".into(),
        last_area: Rect::default(),
    };
    let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
    terminal
        .draw(|frame| {
            Pane::new("custom")
                .focused(true)
                .footer(Footer::new("saved"))
                .with_widget(&mut content)
                .draw(frame, Rect::new(1, 1, 30, 8), Theme::new(false))
        })
        .unwrap();
    assert_eq!(content.last_area, Rect::new(3, 2, 26, 5));
    assert_eq!(terminal.backend().buffer()[(3, 2)].symbol(), "V");
    let now = Instant::now();
    assert_eq!(
        Pane::new("custom")
            .with_widget(&mut content)
            .event(Event::Action(Action::Accept, 1), now),
        Outcome::Ignored
    );
    assert_eq!(
        Pane::new("custom")
            .focused(true)
            .with_widget(&mut content)
            .event(Event::Action(Action::Accept, 1), now),
        Outcome::Message(5)
    );
    content.configure(&"Updated".into());
    assert_eq!(content.count, 5);
}
#[test]
fn framework_table_uses_the_same_widget_contract_and_preserves_selection() {
    let table = Table::new(
        vec![Column::text("Name", |r: &String| r.clone().into()).unsortable()],
        vec![(1, "Aster".into()), (2, "Birch".into())],
        None,
    )
    .unwrap();
    let mut rows = Rows::new(vec![1, 2]).unwrap();
    let mut terminal = Terminal::new(TestBackend::new(30, 10)).unwrap();
    terminal
        .draw(|frame| {
            Pane::new("table")
                .focused(true)
                .with_widget(table.view(&mut rows))
                .draw(frame, frame.area(), Theme::new(false))
        })
        .unwrap();
    assert_eq!(
        table
            .view(&mut rows)
            .event(Event::Action(Action::Down, 1), Instant::now()),
        Outcome::Handled
    );
    assert_eq!(
        table
            .view(&mut rows)
            .event(Event::Action(Action::Accept, 1), Instant::now()),
        Outcome::Message(2)
    );
    terminal
        .draw(|frame| {
            Pane::new("moved")
                .borderless()
                .with_widget(table.view(&mut rows))
                .draw(frame, Rect::new(5, 2, 20, 7), Theme::new(false))
        })
        .unwrap();
    assert_eq!(rows.current(), Some(&2));
}
#[cfg(feature = "derive")]
#[test]
fn derive_delegates_settings_messages_and_rendering_for_named_and_tuple_structs() {
    #[derive(myr::Widget)]
    struct Custom<W> {
        #[widget]
        content: W,
        model_id: u32,
    }
    #[derive(myr::Widget)]
    struct Wrapper<W>(#[widget] W);
    let mut widget = Wrapper(Custom {
        content: Counter {
            count: 1,
            label: "Old".into(),
            last_area: Rect::default(),
        },
        model_id: 42,
    });
    widget.configure(&"New".into());
    assert_eq!(
        widget.event(Event::Action(Action::Accept, 1), Instant::now()),
        Outcome::Message(2)
    );
    assert_eq!(widget.0.model_id, 42);
    assert_eq!(
        widget.context(myr::focus::PaneId("counter")).unwrap().mode,
        myr::focus::Mode::Insert
    );
    let mut terminal = Terminal::new(TestBackend::new(20, 6)).unwrap();
    terminal
        .draw(|frame| {
            Pane::new("derived").with_widget(&mut widget).draw(
                frame,
                frame.area(),
                Theme::new(false),
            )
        })
        .unwrap();
    assert_eq!(terminal.backend().buffer()[(2, 1)].symbol(), "N");
}

#[test]
fn owned_widget_survives_repeated_pane_draws() {
    let mut pane = Pane::new("owned").focused(true).with_widget(Counter {
        count: 0,
        label: "Count".into(),
        last_area: Rect::default(),
    });
    let mut terminal = Terminal::new(TestBackend::new(20, 6)).unwrap();
    for expected in 1..=2 {
        assert_eq!(
            pane.event(Event::Action(Action::Accept, 1), Instant::now()),
            Outcome::Message(expected)
        );
        terminal
            .draw(|frame| pane.draw(frame, frame.area(), Theme::new(false)))
            .unwrap();
    }
    assert_eq!(pane.widget.count, 2);
}

#[test]
fn resolved_widget_settings_apply_without_replacing_widget_state() {
    use myr::focus::{Kind, PaneId};
    use myr::layout::*;
    use myr::ratatui::layout::Size;
    let id = PaneId("counter");
    let catalog = PaneCatalog::new(vec![PaneSpec {
        name: "counter".to_string().into(),
        id,
        kind: Kind::Display,
        minimum: Size::new(1, 1),
        widget: WidgetSettings::new(Options::object([("label", "Count".into())]), |values| {
            Ok(values.get("label")?.string()?.value)
        }),
        defaults: PanePatch::default(),
    }])
    .unwrap();
    let screen = ScreenSpec::new("main", LayoutSpec::new(GridSpec::rows(&[&["counter"]])));
    let config = resolve(&catalog, &[screen], &Overrides::default()).unwrap();
    let mut counter = Counter {
        count: 7,
        label: "Old".into(),
        last_area: Rect::default(),
    };
    let settings = &config.screen("main").unwrap().pane(id).unwrap().widget;
    settings.configure(&mut counter).unwrap();
    assert_eq!(counter.label, "Count");
    assert_eq!(counter.count, 7);
}

#[test]
fn text_widget_settings_control_wrapping_and_scrolling_without_replacing_content() {
    use myr::{
        scroll::ScrollState,
        text::{TextSettings, TextView},
    };
    let lines = vec![
        "one two three four five six seven eight nine ten".into(),
        "last".into(),
    ];
    let mut scroll = ScrollState::default();
    let mut view = TextView::new(&lines, &mut scroll);
    let mut terminal = Terminal::new(TestBackend::new(18, 6)).unwrap();
    terminal
        .draw(|frame| {
            Pane::new("text")
                .with_widget(&mut view)
                .draw(frame, frame.area(), Theme::new(false))
        })
        .unwrap();
    assert!(view.scroll.metrics().total > 2);
    assert!(matches!(
        view.event(Event::Action(Action::Last, 1), Instant::now()),
        Outcome::Handled
    ));
    assert!(view.scroll.offset() > 0);
    view.configure(&TextSettings { wrap: false });
    terminal
        .draw(|frame| {
            Pane::new("text")
                .with_widget(&mut view)
                .draw(frame, frame.area(), Theme::new(false))
        })
        .unwrap();
    assert_eq!(view.scroll.metrics().total, 2);
    assert_eq!(view.scroll.offset(), 0);
    assert_eq!(view.lines.len(), 2);
}

#[test]
fn form_widget_routes_edits_and_emits_save_messages_to_the_host() {
    use myr::{
        button::Button,
        crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
        focus::PaneId,
        form::{Field, Form, FormSession},
    };
    let name = PaneId("name");
    let save = PaneId("save");
    let form = Form::new(vec![Field::new(name, "Name", "")])
        .unwrap()
        .with_submit(Button::new(save, "save", 's').unwrap())
        .unwrap();
    let mut widget = FormSession::new(form, save, 's').unwrap();
    for key in [KeyCode::Char('i'), KeyCode::Char('X')] {
        assert!(matches!(
            widget.event(
                Event::Key(KeyEvent::new(key, KeyModifiers::NONE)),
                Instant::now()
            ),
            Outcome::Handled
        ));
    }
    assert!(matches!(
        widget.event(Event::Paste(" pasted".into()), Instant::now()),
        Outcome::Handled
    ));
    widget.event(
        Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        Instant::now(),
    );
    assert_eq!(widget.form.value(name), Some("X pasted"));
    assert_eq!(
        widget.event(Event::Action(Action::SaveClose, 1), Instant::now()),
        Outcome::Message(Action::SaveClose)
    );
    widget.configure(&myr::form::FormSettings::default());
    assert_eq!(widget.form.value(name), Some("X pasted"));
}

#[test]
fn field_activation_uses_one_intent_for_keys_actions_and_clicks_without_editing() {
    use myr::{
        button::Button,
        crossterm::event::{
            KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
        },
        focus::{Mode, PaneId},
        form::{Field, Form, FormSession},
    };
    let owner = PaneId("owner");
    let save = PaneId("save");
    let mut form = FormSession::new(
        Form::new(vec![
            Field::textarea(owner, "Owner", "Alex", 2).on_activate("chooseOwner", "Choose owner"),
        ])
        .unwrap()
        .with_submit(Button::new(save, "save", 's').unwrap())
        .unwrap(),
        save,
        's',
    )
    .unwrap();
    let now = Instant::now();
    for code in [KeyCode::Enter, KeyCode::Char('l')] {
        assert_eq!(
            form.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)), now),
            Outcome::Message(Action::Custom("chooseOwner"))
        );
        assert_eq!(form.focus.context().pane, owner);
        assert_eq!(form.mode(), Mode::Normal);
        assert!(!form.form.field_changed(owner));
    }
    assert_eq!(
        form.event(Event::Action(Action::Accept, 1), now),
        Outcome::Message(Action::Custom("chooseOwner"))
    );
    assert!(
        form.bindings()
            .iter()
            .any(|binding| binding.action == Action::Custom("chooseOwner")
                && binding.label == "Choose owner")
    );
    let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
    terminal
        .draw(|frame| form.render(frame, frame.area(), true, Theme::new(false)))
        .unwrap();
    let click = |x, y| {
        Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: x,
            row: y,
            modifiers: KeyModifiers::NONE,
        })
    };
    assert_eq!(form.event(click(0, 0), now), Outcome::Handled);
    assert_eq!(
        form.event(click(3, 1), now),
        Outcome::Message(Action::Custom("chooseOwner"))
    );
    assert_eq!(form.form.value(owner), Some("Alex"));
    form.event(
        Event::Key(KeyEvent::new(KeyCode::Char('i'), KeyModifiers::NONE)),
        now,
    );
    assert_eq!(form.mode(), Mode::Insert);
    let mut release = KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE);
    release.kind = KeyEventKind::Release;
    form.event(Event::Key(release), now);
    assert_eq!(form.form.value(owner), Some("Alex"));
    form.event(
        Event::Key(KeyEvent::new(KeyCode::Char('l'), KeyModifiers::NONE)),
        now,
    );
    form.event(
        Event::Key(KeyEvent::new(KeyCode::Enter, KeyModifiers::NONE)),
        now,
    );
    assert_eq!(form.mode(), Mode::Insert);
    assert_eq!(form.form.value(owner), Some("l\nAlex"));
    form.event(
        Event::Key(KeyEvent::new(KeyCode::Esc, KeyModifiers::NONE)),
        now,
    );
    assert!(form.form.field_changed(owner));
    assert_eq!(
        form.event(Event::Action(Action::Save, 1), now),
        Outcome::Message(Action::Save)
    );
}

#[test]
fn mapped_widget_ref_borrows_state_and_preserves_typed_configuration() {
    use myr::{
        focus::{Kind, Mode, PaneId},
        widget::WidgetRef,
    };
    let mut counter = Counter {
        count: 4,
        label: String::new(),
        last_area: Rect::default(),
    };
    let screen = counter_settings_screen();
    let settings = &screen.pane(PaneId("counter")).unwrap().widget;
    {
        let mut mapped = WidgetRef::retained(&mut counter, |n| format!("Count {n}"));
        settings.validate(&mapped).unwrap();
        settings.configure(&mut mapped).unwrap();
        let context = mapped.context(PaneId("counter")).unwrap();
        assert_eq!(context.kind, Kind::Input);
        assert_eq!(context.mode, Mode::Insert);
        assert_eq!(
            mapped.event(Event::Action(Action::Accept, 1), Instant::now()),
            Outcome::Message("Count 5".into())
        );
        assert_eq!(
            mapped.event(Event::Action(Action::Down, 1), Instant::now()),
            Outcome::Ignored
        );
        let mut terminal = Terminal::new(TestBackend::new(32, 8)).unwrap();
        terminal
            .draw(|frame| {
                Pane::new("counter").with_widget(&mut mapped).draw(
                    frame,
                    frame.area(),
                    Theme::new(false),
                )
            })
            .unwrap();
        let content: String = terminal
            .backend()
            .buffer()
            .content
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(content.contains("Configured 5"));
    }
    assert_eq!(counter.count, 5);
    assert_eq!(counter.label, "Configured");
    assert_ne!(counter.last_area, Rect::default());
}

#[test]
fn widget_ref_keeps_discovery_and_dispatch_on_the_selected_widget() {
    use myr::{
        crossterm::event::KeyCode,
        focus::{Focus, Kind, PaneId, Target},
        interaction::{InputDispatcher, InputResult},
        keys::{DefaultBindings, Keymap},
        pane::PaneHost,
        scroll::ScrollState,
        text::TextView,
        widget::WidgetRef,
    };
    let id = PaneId("content");
    let mut counter = Counter {
        count: 0,
        label: "Counter".into(),
        last_area: Rect::default(),
    };
    let mut scroll = ScrollState::default();
    scroll.update(30, 5);
    let mut focus = Focus::new(vec![Target::new(id, Kind::Display)], id).unwrap();
    let mut host = PaneHost::<()>::default();
    let mut input =
        InputDispatcher::new(Keymap::new(Keymap::defaults([DefaultBindings::Common])).unwrap());
    for use_text in [false, true] {
        let mut selected = if use_text {
            WidgetRef::view(TextView::new(&[], &mut scroll), myr::widget::no_message)
        } else {
            WidgetRef::retained(&mut counter, std::convert::identity)
        };
        let active = input.active_for(focus.context(), &selected).unwrap();
        assert_eq!(
            active.bindings().any(|b| b.action == Action::Down),
            use_text
        );
        let result = input
            .event(
                &mut host,
                &mut focus,
                &mut selected,
                Event::Key(KeyCode::Char('j').into()),
                Instant::now(),
            )
            .unwrap();
        assert_eq!(matches!(result, InputResult::Handled), use_text);
    }
    assert_eq!(scroll.offset(), 1);
    assert_eq!(counter.count, 0);
}

fn counter_settings_screen() -> myr::layout::ResolvedScreen {
    use myr::{
        focus::{Kind, PaneId},
        layout::*,
        ratatui::layout::Size,
    };
    let panes = PaneCatalog::new(vec![
        PaneSpec {
            name: "counter".to_owned().into(),
            id: PaneId("counter"),
            kind: Kind::Display,
            minimum: Size::new(1, 1),
            widget: WidgetSettings::new(Options::default(), |_| Ok("Configured".to_owned())),
            defaults: PanePatch::default(),
        },
        PaneSpec {
            name: "hidden".to_owned().into(),
            id: PaneId("hidden"),
            kind: Kind::Display,
            minimum: Size::new(1, 1),
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        },
    ])
    .unwrap();
    let app = ApplicationDefinition::new(
        panes,
        vec![ScreenSpec::new(
            "main",
            LayoutSpec::new(GridSpec::rows(&[&["counter"]])),
        )],
    );
    app.resolve(&Overrides::default())
        .unwrap()
        .screen("main")
        .unwrap()
        .clone()
}

#[test]
fn mapped_settings_reject_the_wrong_contract_without_mutating_borrowed_state() {
    use myr::{focus::PaneId, widget::WidgetRef};
    let screen = counter_settings_screen();
    assert!(screen.panes().any(|(id, _)| id == PaneId("hidden")));
    assert!(
        !screen
            .layout()
            .panes()
            .iter()
            .any(|p| p.id == PaneId("hidden"))
    );
    let wrong = &screen.pane(PaneId("hidden")).unwrap().widget;
    let mut counter = Counter {
        count: 7,
        label: "Retained".into(),
        last_area: Rect::default(),
    };
    {
        let inner = WidgetRef::retained(&mut counter, std::convert::identity);
        let mut outer = WidgetRef::view(inner, |n| n.to_string());
        let validation = wrong.validate(&outer).unwrap_err();
        let application = wrong.configure(&mut outer).unwrap_err();
        assert!(validation.message.contains("different Rust type"));
        assert!(validation.message.contains(std::any::type_name::<String>()));
        assert_eq!(application.message, validation.message);
        assert_eq!(application.source, wrong.values.source);
    }
    assert_eq!(counter.count, 7);
    assert_eq!(counter.label, "Retained");
}

#[test]
fn action_panel_forwards_settings_through_nested_borrowed_views() {
    use myr::{button::ActionPanel, focus::PaneId, widget::WidgetRef};
    let screen = counter_settings_screen();
    let settings = &screen.pane(PaneId("counter")).unwrap().widget;
    let mut counter = Counter {
        count: 7,
        label: "Retained".into(),
        last_area: Rect::default(),
    };
    {
        let inner = WidgetRef::retained(&mut counter, std::convert::identity);
        let mut panel = ActionPanel::new(inner, vec![]);
        let mut outer = WidgetRef::retained(&mut panel, std::convert::identity);
        settings.validate(&outer).unwrap();
        settings.configure(&mut outer).unwrap();
    }
    assert_eq!(counter.count, 7);
    assert_eq!(counter.label, "Configured");
}

#[test]
fn widget_adapters_preserve_the_full_interaction_contract() {
    use myr::{
        commands::Command,
        editor::Request,
        event::MouseButton,
        focus::{Context, Kind, Mode, PaneId},
        keys::{Binding, Key},
        render::Surface,
        widget::WidgetRef,
    };

    #[derive(Default)]
    struct Probe(String);
    impl Widget for Probe {
        type Message = usize;
        type Settings = String;

        fn configure(&mut self, value: &String) {
            self.0.clone_from(value);
        }
        fn render(&mut self, frame: &mut Frame, view: View) {
            frame.render_widget(Paragraph::new(self.0.as_str()), view.area);
        }
        fn copy_text(&self) -> Option<String> {
            Some(self.0.clone())
        }
        fn copy_regions(&self) -> Option<Vec<Rect>> {
            Some(vec![Rect::new(1, 0, 2, 1)])
        }
        fn overlay_active(&self) -> bool {
            true
        }
        fn captures_pointer(&self, button: MouseButton) -> bool {
            button == MouseButton::Right
        }
        fn context(&self, pane: PaneId) -> Option<Context> {
            Some(Context {
                pane,
                kind: Kind::Input,
                mode: Mode::Insert,
            })
        }
        fn bindings(&self, _: PaneId) -> Vec<Binding> {
            vec![Binding::new(vec![Key::char('a')], Action::Accept, "Accept")]
        }
        fn commands(&self) -> Vec<Command> {
            vec![Command::new("accept", "Accept", Action::Accept)]
        }
        fn event(&mut self, event: Event, _: Instant) -> Outcome<usize> {
            match event {
                Event::Action(Action::Accept, n) => Outcome::Message(n),
                _ => Outcome::Ignored,
            }
        }
        fn take_editor_request(&mut self) -> Option<Request> {
            Some(Request::new(std::process::Command::new("test-editor")))
        }
        fn editor_finished(
            &mut self,
            _: std::io::Result<std::process::ExitStatus>,
        ) -> Outcome<usize> {
            Outcome::Message(3)
        }
    }

    fn check<W: Widget<Message = usize>>(mut widget: W, offset: usize)
    where
        W::Settings: 'static,
    {
        let screen = counter_settings_screen();
        let pane = PaneId("counter");
        let settings = &screen.pane(pane).unwrap().widget;
        settings.validate(&widget).unwrap();
        settings.configure(&mut widget).unwrap();
        let mut surface = Surface::new(16, 3);
        surface.draw(|frame| {
            Pane::new("counter")
                .borderless()
                .with_widget(&mut widget)
                .draw(frame, frame.area(), Theme::new(false))
        });
        assert!(surface.text().contains("Configured"));
        assert_eq!(widget.copy_text().as_deref(), Some("Configured"));
        assert_eq!(widget.copy_regions(), Some(vec![Rect::new(1, 0, 2, 1)]));
        assert!(widget.overlay_active());
        assert!(widget.captures_pointer(MouseButton::Right));
        assert!(!widget.captures_pointer(MouseButton::Left));
        assert_eq!(widget.context(pane).unwrap().mode, Mode::Insert);
        assert_eq!(widget.bindings(pane)[0].action, Action::Accept);
        assert_eq!(widget.commands()[0].name, "accept");
        assert_eq!(
            widget.event(Event::Action(Action::Accept, 7), Instant::now()),
            Outcome::Message(7 + offset)
        );
        assert!(widget.take_editor_request().is_some());
        assert_eq!(
            widget.editor_finished(Err(std::io::Error::other("test"))),
            Outcome::Message(3 + offset)
        );
    }

    check(&mut Probe::default(), 0);
    let mut retained = Probe::default();
    check(WidgetRef::retained(&mut retained, |n| n + 5), 5);
    let erased: &mut dyn Widget<Settings = String, Message = usize> = &mut retained;
    check(WidgetRef::retained(erased, std::convert::identity), 0);
    check(WidgetRef::view(Probe::default(), std::convert::identity), 0);
    check(WidgetRef::view(Probe::default(), |n| n + 10), 10);
    #[cfg(feature = "derive")]
    {
        #[derive(myr::Widget)]
        struct Wrapper(#[widget] Probe);
        check(Wrapper(Probe::default()), 0);
    }
}

#[test]
#[cfg(feature = "derive")]
fn derived_widget_forwards_resolved_settings_to_its_erased_delegate() {
    use myr::{focus::PaneId, widget::WidgetRef};
    #[derive(myr::Widget)]
    struct Wrapper<W>(#[widget] W);
    let screen = counter_settings_screen();
    let settings = &screen.pane(PaneId("counter")).unwrap().widget;
    let mut counter = Counter {
        count: 7,
        label: "Retained".into(),
        last_area: Rect::default(),
    };
    {
        let mut wrapper = Wrapper(WidgetRef::retained(&mut counter, std::convert::identity));
        settings.validate(&wrapper).unwrap();
        settings.configure(&mut wrapper).unwrap();
    }
    assert_eq!(counter.count, 7);
    assert_eq!(counter.label, "Configured");
}
