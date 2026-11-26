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
    widget.configure(&());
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
