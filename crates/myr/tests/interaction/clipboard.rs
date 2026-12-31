use super::*;
use myr::ratatui::text::Line;
use myr::{
    Widget,
    button::ActionPanel,
    interaction::{InputDispatcher, InputResult},
    pane::PaneHost,
    table::{TableSession, TableWidget},
    widget::{Event, WidgetRef},
};

#[cfg_attr(feature = "derive", derive(myr::Widget))]
struct Wrapped {
    #[cfg_attr(feature = "derive", widget)]
    inner: TableWidget<u8>,
}
#[cfg(not(feature = "derive"))]
impl Widget for Wrapped {
    type Settings = myr::table::TableOptions;
    type Message = u8;
    fn render(&mut self, f: &mut myr::ratatui::Frame, v: myr::widget::View) {
        self.inner.render(f, v);
    }
    fn copy_text(&self) -> Option<String> {
        self.inner.copy_text()
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        self.inner.copy_regions()
    }
    fn configure(&mut self, settings: &Self::Settings) {
        self.inner.configure(settings);
    }
}
fn table() -> TableWidget<u8> {
    let table = Table::new(
        vec![
            Column::text("Name", |r: &&str| Line::from(r.to_string())).unsortable(),
            Column::content("Value", |_: &&str| Line::from("42")).unsortable(),
        ],
        vec![(1, "long untruncated name"), (2, "second"), (3, "hidden")],
        None,
    )
    .unwrap();
    let picker = Picker::new(vec![
        Item::new(1, "one", ""),
        Item::new(2, "two", ""),
        Item::new(3, "three", ""),
    ])
    .unwrap();
    TableWidget::new(TableSession::new(table, picker).unwrap())
}
#[test]
fn clipboard_table_copy_uses_formatted_values_in_display_order_and_keeps_selection() {
    let mut widget = table();
    widget.session.picker.rows.set_visible(vec![2, 1]).unwrap();
    assert_eq!(widget.copy_text().unwrap(), "long untruncated name\t42");
    widget.session.picker.rows.select(&2);
    assert_eq!(widget.copy_text().unwrap(), "second\t42");
    widget.session.picker.rows.mark(1);
    widget.session.picker.rows.mark(3);
    assert_eq!(
        widget.copy_text().unwrap(),
        "long untruncated name\t42\nhidden\t42"
    );
    assert_eq!(widget.session.picker.rows.hidden_marks(), 1);
    widget.session.picker.rows.clear_marks();
    widget.session.picker.rows.select(&2);
    widget.session.picker.rows.begin_visual();
    widget
        .session
        .picker
        .rows
        .move_cursor(myr::selection::Motion::Down(1));
    assert_eq!(
        widget.copy_text().unwrap(),
        "second\t42\nlong untruncated name\t42"
    );
    assert!(widget.session.picker.rows.is_visual());
    let mut panel = ActionPanel::new(Wrapped { inner: widget }, vec![]);
    let mapped = WidgetRef::retained(&mut panel, |_| ());
    assert_eq!(
        mapped.copy_text().unwrap(),
        "second\t42\nlong untruncated name\t42"
    );
}
#[test]
fn clipboard_empty_table_copies_nothing_unless_hidden_rows_are_marked() {
    let mut widget = table();
    widget.session.picker.rows.set_visible(vec![]).unwrap();
    assert_eq!(widget.copy_text().as_deref(), Some(""));
    assert!(widget.copy_regions().unwrap().is_empty());
    widget.session.picker.rows.mark(3);
    assert_eq!(widget.copy_text().as_deref(), Some("hidden\t42"));
    assert!(widget.copy_regions().unwrap().is_empty());
}

#[test]
fn clipboard_regions_follow_visible_copied_cells_through_composition() {
    let mut panel = ActionPanel::new(Wrapped { inner: table() }, vec![]);
    let mut terminal = Terminal::new(TestBackend::new(60, 12)).unwrap();
    terminal
        .draw(|f| {
            panel.render(
                f,
                myr::widget::View {
                    area: Rect::new(1, 1, 58, 10),
                    outer: f.area(),
                    focused: true,
                    bordered: false,
                    theme: myr::theme::Theme::new(true),
                },
            )
        })
        .unwrap();
    let focused = panel.copy_regions().unwrap();
    assert_eq!(focused.len(), 2);
    assert!(focused.iter().all(|area| area.y == 4));
    panel.content.inner.session.picker.rows.select(&2);
    assert!(panel.copy_regions().unwrap().iter().all(|area| area.y == 5));
    panel.content.inner.session.picker.rows.mark(2);
    let mapped = WidgetRef::retained(&mut panel, |_| ());
    let marked = mapped.copy_regions().unwrap();
    assert_eq!(marked.len(), 2);
    assert!(marked.iter().all(|area| area.y == 5));
    drop(mapped);
    panel.content.inner.session.picker.rows.clear_marks();
    panel.content.inner.session.picker.rows.select(&1);
    panel.content.inner.session.picker.rows.begin_visual();
    panel
        .content
        .inner
        .session
        .picker
        .rows
        .move_cursor(myr::selection::Motion::Down(1));
    assert_eq!(panel.copy_regions().unwrap().len(), 4);
    panel.content.inner.session.picker.rows.cancel_visual();
    panel.content.inner.session.picker.rows.mark(3);
    panel
        .content
        .inner
        .session
        .picker
        .rows
        .set_visible(vec![1, 2])
        .unwrap();
    terminal
        .draw(|f| {
            panel.render(
                f,
                myr::widget::View {
                    area: Rect::new(1, 1, 58, 10),
                    outer: f.area(),
                    focused: true,
                    bordered: false,
                    theme: myr::theme::Theme::new(true),
                },
            )
        })
        .unwrap();
    assert!(panel.copy_regions().unwrap().is_empty());
    assert_eq!(panel.copy_text().unwrap(), "hidden\t42");
}

#[test]
fn clipboard_text_regions_exclude_scrollbars() {
    let lines = (0..20)
        .map(|n| Line::from(format!("line {n}")))
        .collect::<Vec<_>>();
    let mut scroll = myr::scroll::ScrollState::default();
    let mut text = myr::text::TextView::new(&lines, &mut scroll);
    assert!(text.copy_regions().unwrap().is_empty());
    let mut terminal = Terminal::new(TestBackend::new(20, 5)).unwrap();
    terminal
        .draw(|f| {
            text.render(
                f,
                myr::widget::View {
                    area: f.area(),
                    outer: f.area(),
                    focused: true,
                    bordered: false,
                    theme: myr::theme::Theme::new(true),
                },
            )
        })
        .unwrap();
    assert_eq!(text.copy_regions().unwrap(), vec![Rect::new(0, 0, 18, 5)]);
    assert!(text.copy_text().unwrap().ends_with("line 19"));
}

#[test]
fn clipboard_yank_shares_discovery_obeys_modes_and_rejects_conflicts() {
    let pane = PaneId("table");
    let mut widget = table();
    let mut focus = Focus::new(vec![Target::new(pane, Kind::Rows)], pane).unwrap();
    let mut host: PaneHost<()> = PaneHost::default();
    let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    let active = input.active_for(focus.context(), &widget).unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.action == Action::Yank && b.command_name == Some("yank"))
    );
    assert_eq!(
        input
            .event(
                &mut host,
                &mut focus,
                &mut widget,
                Event::Key(key('y')),
                Instant::now()
            )
            .unwrap(),
        InputResult::Handled
    );
    assert_eq!(
        input.clipboard().take_copy().as_deref(),
        Some("long untruncated name\t42")
    );
    widget.session.begin_filter();
    assert!(
        !input
            .active_for(focus.context(), &widget)
            .unwrap()
            .bindings()
            .any(|b| b.action == Action::Yank)
    );
    input
        .event(
            &mut host,
            &mut focus,
            &mut widget,
            Event::Key(key('y')),
            Instant::now(),
        )
        .unwrap();
    assert!(input.clipboard().take_copy().is_none());
    widget.session.cancel_filter();
    input.set_keymap(
        Keymap::new(vec![Binding::new(
            vec![Key::char('y')],
            Action::Custom("hostY"),
            "Host action",
        )])
        .unwrap(),
    );
    assert!(
        input
            .active_for(focus.context(), &widget)
            .err()
            .unwrap()
            .contains("reserved")
    );
    input.set_keymap(
        Keymap::new(vec![Binding::new(
            vec![Key::char('y'), Key::char('x')],
            Action::Custom("hostYX"),
            "Host prefix",
        )])
        .unwrap(),
    );
    assert!(
        input
            .active_for(focus.context(), &widget)
            .err()
            .unwrap()
            .contains("reserved")
    );

    assert!(input.clipboard().take_copy().is_none());
}

#[cfg(feature = "layout-config")]
#[path = "clipboard_floating.rs"]
mod floating;

#[cfg(feature = "layout-config")]
mod runtime {
    use super::*;
    use myr::{
        crossterm::event::Event as TerminalEvent,
        layout::{self, ConfigSession, ConfigView, PaneCatalog, PaneSpec, ResolvedScreen},
        ratatui::{Frame, layout::Size, widgets::Paragraph},
        terminal::{self, Application},
        widget::Draw,
    };
    const LEFT: PaneId = PaneId("left");
    const RIGHT: PaneId = PaneId("right");
    const POPUP: PaneId = PaneId("popup");
    struct App {
        session: ConfigSession,
        screen: ResolvedScreen,
        focus: Focus,
        host: PaneHost<()>,
        input: InputDispatcher,
        bypass: bool,
        events: usize,
        table: Option<TableWidget<u8>>,
        display_mode: Mode,
    }
    struct Display<'a> {
        text: &'a str,
        mode: Mode,
    }
    impl Widget for Display<'_> {
        type Settings = ();
        type Message = std::convert::Infallible;
        fn render(&mut self, f: &mut Frame, v: myr::widget::View) {
            f.render_widget(Paragraph::new(self.text), v.area);
        }
        fn configure(&mut self, _: &()) {}
        fn context(&self, pane: PaneId) -> Option<myr::focus::Context> {
            Some(myr::focus::Context {
                pane,
                kind: Kind::Display,
                mode: self.mode,
            })
        }
    }
    impl App {
        fn new() -> Self {
            let catalog = PaneCatalog::new(
                [LEFT, RIGHT, POPUP]
                    .map(|id| PaneSpec {
                        name: id.0.to_owned().into(),
                        id,
                        kind: Kind::Display,
                        minimum: Size::new(1, 1),
                        widget: Default::default(),
                        defaults: Default::default(),
                    })
                    .into(),
            )
            .unwrap();
            let definition = layout::parse(
                "app.myr",
                "screen home {floating:['popup']} [left right] screen other [left right]",
            )
            .unwrap()
            .application(&catalog)
            .unwrap();
            let config = definition.resolve(&Default::default()).unwrap();
            let screen = config.screen("home").unwrap().clone();
            Self {
                focus: Focus::new(screen.layout().panes(), LEFT).unwrap(),
                screen,
                session: ConfigSession::new(definition, config, None, false),
                host: PaneHost::default(),
                input: InputDispatcher::new(Keymap::new(vec![]).unwrap()),
                bypass: false,
                events: 0,
                table: None,
                display_mode: Mode::Normal,
            }
        }
    }
    impl Application for App {
        fn configuration(&mut self) -> Option<ConfigView<'_>> {
            Some(ConfigView {
                session: &mut self.session,
                screen: &self.screen,
                host: &mut self.host,
                focus: &mut self.focus,
                terminal: Size::new(40, 8),
                input: &mut self.input,
            })
        }
        fn finished(&self) -> bool {
            false
        }
        fn draw(&mut self, f: &mut Frame) {
            let targets = self
                .host
                .arrange(
                    self.screen.layout(),
                    f.area().as_size(),
                    f.area(),
                    &mut self.focus,
                )
                .unwrap();
            for target in targets {
                if target.id == LEFT
                    && let Some(table) = &mut self.table
                {
                    myr::pane::Pane::new("table").with_widget(table).draw(
                        f,
                        target.area,
                        myr::theme::Theme::new(false),
                    );
                    continue;
                }
                let text = if target.id == LEFT {
                    "left content\nsecond line"
                } else {
                    "right content\nsecond line"
                };
                let pane = myr::pane::Pane::new(target.id.0);
                if target.id == RIGHT {
                    let inside = pane.render(f, target.area, myr::theme::Theme::new(false));
                    f.render_widget(Paragraph::new(text), inside);
                } else {
                    pane.with_widget(Display {
                        text,
                        mode: self.display_mode,
                    })
                    .draw(f, target.area, myr::theme::Theme::new(false));
                }
            }
            if self.host.floating().is_some() {
                let rect = Rect::new(5, 2, 28, 5);
                self.host.focus_mut(&mut self.focus).set_area(POPUP, rect);
                f.render_widget(myr::ratatui::widgets::Clear, rect);
                myr::pane::Pane::new("popup")
                    .with_widget(Draw(|f: &mut Frame, v: myr::widget::View| {
                        f.render_widget(Paragraph::new("floating content"), v.area);
                    }))
                    .draw(f, rect, myr::theme::Theme::new(false));
            }
        }
        fn event(&mut self, event: TerminalEvent) -> bool {
            self.events += 1;
            if self.bypass {
                return true;
            }
            let event = match event {
                TerminalEvent::Key(key) => Event::Key(key),
                _ => return false,
            };
            let mut widget = Draw(|_: &mut Frame, _: myr::widget::View| {});
            let result = self
                .input
                .event(
                    &mut self.host,
                    &mut self.focus,
                    &mut widget,
                    event,
                    Instant::now(),
                )
                .unwrap();
            !matches!(result, InputResult::Ignored)
        }
    }
    #[test]
    fn clipboard_highlight_is_standard_and_preserves_copied_content() {
        let mut app = App::new();
        let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        let baseline = terminal.backend().buffer().clone();
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_ne!(terminal.backend().buffer(), &baseline);
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("left content\nsecond line")
        );
        // Another yank during the effect still reads the original snapshot.
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("left content\nsecond line")
        );
        app.focus.focus(RIGHT);
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(terminal.backend().buffer(), &baseline);
    }
    #[test]
    fn floating_overlay_follows_live_configuration_and_actual_float_geometry() {
        let mut app = App::new();
        let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        let normal = terminal.backend().buffer().clone();
        let disabled = app.session.configuration().clone();
        let catalog = PaneCatalog::new(
            [LEFT, RIGHT, POPUP]
                .map(|id| PaneSpec {
                    name: id.0.to_owned().into(),
                    id,
                    kind: Kind::Display,
                    minimum: Size::new(1, 1),
                    widget: Default::default(),
                    defaults: Default::default(),
                })
                .into(),
        )
        .unwrap();
        let definition = layout::parse(
            "app.myr",
            "app {floatingOverlay:true} screen home {floating:['popup']} [left right]",
        )
        .unwrap()
        .application(&catalog)
        .unwrap();
        let enabled = definition.resolve(&Default::default()).unwrap();
        app.session.publish(enabled.clone());
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(
            terminal.backend().buffer(),
            &normal,
            "No overlay for grid panes"
        );
        app.host
            .open(POPUP, app.screen.layout(), Size::new(40, 8), &mut app.focus);
        app.session.publish(disabled.clone());
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        let plain = terminal.backend().buffer().clone();
        app.session.publish(enabled.clone());
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        let dimmed = terminal.backend().buffer().clone();
        assert_ne!(dimmed, plain);
        let foreground = Rect::new(5, 2, 28, 5);
        for y in 0..8 {
            for x in 0..40 {
                assert_eq!(dimmed[(x, y)].symbol(), plain[(x, y)].symbol());
                if foreground.contains((x, y).into()) {
                    assert_eq!(dimmed[(x, y)], plain[(x, y)]);
                } else {
                    assert!(
                        dimmed[(x, y)]
                            .modifier
                            .contains(myr::ratatui::style::Modifier::DIM)
                    );
                }
            }
        }
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(
            terminal.backend().buffer(),
            &dimmed,
            "No accumulated dimming"
        );
        for (source, expected) in [
            ("pane popup { floating: { overlay: false } }", &plain),
            (
                "app { floatingOverlay: false } pane popup { floating: { overlay: '#24184880' } }",
                &dimmed,
            ),
        ] {
            let user = layout::parse("user.myr", source).unwrap();
            app.session
                .publish(definition.resolve(&user.overrides).unwrap());
            terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
            assert_eq!(terminal.backend().buffer(), expected, "{source}");
        }
        app.session.publish(disabled);
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(
            terminal.backend().buffer(),
            &plain,
            "Disable applies to an open float"
        );
        app.session.publish(enabled);
        app.host.close(&mut app.focus);
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(terminal.backend().buffer(), &normal);
    }
    #[test]
    fn clipboard_runner_uses_active_pane_interior_and_modal_scope() {
        let mut app = App::new();
        let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("left content\nsecond line")
        );
        app.focus.focus(RIGHT);
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("right content\nsecond line")
        );
        assert!(
            app.host
                .open(POPUP, app.screen.layout(), Size::new(40, 8), &mut app.focus)
        );
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(app.host.focus(&app.focus).context().pane, POPUP);
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("floating content")
        );
        terminal::dispatch(&mut app, TerminalEvent::Resize(30, 8));
        assert_eq!(app.host.focus(&app.focus).context().pane, POPUP);
    }
    #[test]
    fn clipboard_runner_covers_unwired_fixed_and_floating_panes() {
        let mut app = App::new();
        app.bypass = true;
        let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
        for (pane, text) in [
            (LEFT, "left content\nsecond line"),
            (RIGHT, "right content\nsecond line"),
            (POPUP, "floating content"),
        ] {
            if pane == POPUP {
                app.host
                    .open(pane, app.screen.layout(), Size::new(40, 8), &mut app.focus);
            } else {
                app.focus.focus(pane);
            }
            terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
            terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
            terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
            assert_eq!(app.input.clipboard().take_copy().as_deref(), Some(text));
        }
        assert_eq!(app.events, 3, "The host deliberately swallowed every key");
    }
    #[test]
    fn clipboard_runner_uses_current_widget_selection_and_typing_mode_without_dispatch() {
        let mut app = App::new();
        app.bypass = true;
        let mut table = table();
        table.session.picker.rows.mark(1);
        table.session.picker.rows.mark(3);
        table.session.picker.rows.set_visible(vec![2, 1]).unwrap();
        app.table = Some(table);
        let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("long untruncated name\t42\nhidden\t42")
        );
        assert_eq!(
            app.table
                .as_ref()
                .unwrap()
                .session
                .picker
                .rows
                .hidden_marks(),
            1
        );
        let rows = &mut app.table.as_mut().unwrap().session.picker.rows;
        rows.clear_marks();
        rows.select(&2);
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("second\t42")
        );
        app.table.as_mut().unwrap().session.begin_filter();
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert!(app.input.clipboard().take_copy().is_none());
        app.table = None;
        for mode in [Mode::Insert, Mode::Filter, Mode::Command, Mode::Pane] {
            app.display_mode = mode;
            terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
            terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
            assert!(app.input.clipboard().take_copy().is_none(), "{mode:?}");
        }
    }
    #[test]
    fn clipboard_deferred_copy_cannot_follow_focus_or_screen_changes() {
        let mut app = App::new();
        app.bypass = true;
        let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        app.focus.focus(RIGHT);
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert!(app.input.clipboard().take_copy().is_none());
        terminal::dispatch(&mut app, TerminalEvent::Key(key('y')));
        app.screen = app.session.configuration().screen("other").unwrap().clone();
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert!(app.input.clipboard().take_copy().is_none());
    }
    #[test]
    fn clipboard_utility_completion_copies_selection_without_an_app_action() {
        use myr::interaction::{UtilityMessage, UtilityPanes};
        let mut app = App::new();
        let mut table = table();
        table.session.picker.rows.mark(3);
        app.table = Some(table);
        let mut terminal = Terminal::new(TestBackend::new(40, 8)).unwrap();
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        let mut utilities = UtilityPanes::new(
            PaneId("help"),
            PaneId("commands"),
            LEFT,
            app.session.theme(),
        )
        .unwrap();
        let result = app
            .session
            .input(&mut app.input, &mut app.host, &mut app.focus)
            .complete_utility(
                &mut utilities,
                UtilityMessage::Help(Action::Yank),
                app.screen.layout(),
                Size::new(40, 8),
            )
            .unwrap();
        assert!(result.is_none());
        terminal.draw(|f| terminal::draw(&mut app, f)).unwrap();
        assert_eq!(
            app.input.clipboard().take_copy().as_deref(),
            Some("hidden\t42")
        );
        assert_eq!(app.events, 0);
    }
}
