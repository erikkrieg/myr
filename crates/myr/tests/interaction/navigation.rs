use super::*;
use myr::{
    Widget,
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    focus::NavigationKeys,
    interaction::{InputDispatcher, InputResult},
    pane::{Pane, PaneHost},
    table::{TableOptions, TableWidget},
    widget::Event,
};
const OTHER: PaneId = PaneId("other");
struct App {
    input: InputDispatcher,
    host: PaneHost<()>,
    focus: Focus,
    table: TableWidget<u8>,
}
impl App {
    fn new(keys: NavigationKeys, parent: bool) -> Self {
        let mut focus = Focus::new(
            vec![
                Target::new(TABLE, Kind::Rows),
                Target::new(OTHER, Kind::Display),
            ],
            TABLE,
        )
        .unwrap();
        focus.set_area(TABLE, Rect::new(0, 0, 40, 12));
        focus.set_area(OTHER, Rect::new(40, 0, 40, 12));
        let mut input = InputDispatcher::new(Keymap::new(Keymap::standard()).unwrap());
        input.configure_navigation(keys, parent, &mut focus);
        let mut table = super::table_composition::widget();
        table.configure(&TableOptions {
            activate: true,
            multi_select: true,
            ..table.options()
        });
        Self {
            input,
            host: PaneHost::default(),
            focus,
            table,
        }
    }
    fn key(&mut self, code: KeyCode) -> InputResult<u8> {
        self.event(Event::Key(KeyEvent::new(code, KeyModifiers::NONE)))
    }
    fn event(&mut self, event: Event) -> InputResult<u8> {
        self.input
            .event(
                &mut self.host,
                &mut self.focus,
                &mut self.table,
                event,
                Instant::now(),
            )
            .unwrap()
    }
    fn label(&self) -> &'static str {
        self.input.mode_label(InputDispatcher::context_for(
            self.host.focus(&self.focus).context(),
            &self.table,
        ))
    }
}
#[test]
fn escape_enter_enters_once_and_preserves_marks_between_panes() {
    let mut app = App::new(NavigationKeys::EscapeEnter, true);
    assert_eq!(app.label(), "SCREEN · NORMAL");
    assert_eq!(
        app.key(KeyCode::Char(':')),
        InputResult::Action(Action::Commands, 1)
    );
    let active = app
        .input
        .active_for(app.focus.context(), &app.table)
        .unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.keys == [Key::code(KeyCode::Enter)] && b.action == Action::NormalMode)
    );
    assert!(!active.bindings().any(|b| b.action == Action::Sort));
    assert_eq!(app.key(KeyCode::Char('l')), InputResult::Handled);
    assert_eq!(app.focus.context().pane, OTHER);
    app.key(KeyCode::Char('h'));
    assert_eq!(app.focus.context().pane, TABLE);
    assert_eq!(app.key(KeyCode::Enter), InputResult::Handled);
    assert_eq!(app.label(), "PANE · NORMAL");
    assert_eq!(app.key(KeyCode::Enter), InputResult::Message(1));
    assert_eq!(
        app.key(KeyCode::Char('h')),
        InputResult::Action(Action::Left, 1)
    );
    assert_eq!(
        app.key(KeyCode::Char('l')),
        InputResult::Action(Action::Right, 1)
    );
    app.key(KeyCode::Char(' '));
    let marked = app.table.session.picker.rows.marked().clone();
    assert!(!marked.is_empty());
    app.key(KeyCode::Esc);
    assert_eq!(app.label(), "SCREEN · NORMAL");
    assert_eq!(&marked, app.table.session.picker.rows.marked());
    app.key(KeyCode::Char('l'));
    app.key(KeyCode::Char('h'));
    app.key(KeyCode::Enter);
    assert_eq!(&marked, app.table.session.picker.rows.marked());
    app.key(KeyCode::Esc);
    assert_eq!(
        app.key(KeyCode::Esc),
        InputResult::Action(Action::Parent, 1)
    );
    assert_eq!(app.label(), "SCREEN · NORMAL");
    app.input
        .configure_navigation(NavigationKeys::EscapeEnter, false, &mut app.focus);
    assert!(
        !app.input
            .active_for(app.focus.context(), &app.table)
            .unwrap()
            .bindings()
            .any(|b| b.action == Action::Parent)
    );
    app.key(KeyCode::Esc);
    assert_eq!(app.label(), "SCREEN · NORMAL");
}
#[test]
fn navigation_remains_at_screen_when_reload_removes_selected_pane() {
    let mut app = App::new(NavigationKeys::EscapeEnter, false);
    app.key(KeyCode::Char('l'));
    assert_eq!(app.focus.context().pane, OTHER);
    app.focus
        .replace_targets(vec![Target::new(TABLE, Kind::Rows)])
        .unwrap();
    assert_eq!(app.focus.context().pane, TABLE);
    assert_eq!(app.label(), "SCREEN · NORMAL");
    assert_eq!(app.key(KeyCode::Enter), InputResult::Handled);
    assert_eq!(app.key(KeyCode::Enter), InputResult::Message(1));
}
#[test]
fn escape_unwinds_filter_visual_and_sort_before_screen_scope() {
    let mut app = App::new(NavigationKeys::EscapeEnter, false);
    app.key(KeyCode::Enter);
    app.key(KeyCode::Char('/'));
    app.key(KeyCode::Char('A'));
    assert_eq!(app.label(), "PANE · FILTER");
    app.key(KeyCode::Esc);
    assert_eq!(app.label(), "PANE · NORMAL");
    app.key(KeyCode::Char('V'));
    app.key(KeyCode::Char('j'));
    assert_eq!(app.label(), "PANE · VISUAL");
    app.key(KeyCode::Esc);
    assert_eq!(app.label(), "PANE · NORMAL");
    app.key(KeyCode::Char('s'));
    assert!(app.table.sort_is_open());
    app.key(KeyCode::Esc);
    assert!(!app.table.sort_is_open());
    assert_eq!(app.label(), "PANE · NORMAL");
    app.key(KeyCode::Esc);
    assert_eq!(app.label(), "SCREEN · NORMAL");
}
#[test]
fn navigation_profile_change_waits_for_input_and_keeps_the_draft() {
    let mut app = App::new(NavigationKeys::Hl, false);
    assert_eq!(app.label(), "NORMAL");
    assert_eq!(app.key(KeyCode::Char('l')), InputResult::Message(1));
    assert_eq!(
        app.key(KeyCode::Char('h')),
        InputResult::Action(Action::Parent, 1)
    );
    app.key(KeyCode::Char('/'));
    app.key(KeyCode::Char('A'));
    app.input
        .configure_navigation(NavigationKeys::EscapeEnter, false, &mut app.focus);
    app.key(KeyCode::Char('l'));
    assert_eq!(app.table.session.picker.query.value(), "Al");
    assert_eq!(app.label(), "FILTER");
    app.key(KeyCode::Enter);
    app.input.prepare(&app.host, &mut app.focus, &app.table);
    assert_eq!(app.label(), "SCREEN · NORMAL");
    assert_eq!(app.table.session.picker.query.value(), "Al");
    app.key(KeyCode::Enter);
    app.input
        .configure_navigation(NavigationKeys::Hl, false, &mut app.focus);
    app.input.prepare(&app.host, &mut app.focus, &app.table);
    assert_eq!(app.label(), "NORMAL");
    assert_eq!(app.key(KeyCode::Char('l')), InputResult::Message(1));
}
#[test]
fn navigation_mouse_enters_and_delivers_click_and_drag_once() {
    struct Canvas(Vec<MouseEvent>);
    impl Widget for Canvas {
        type Settings = ();
        type Message = ();
        fn configure(&mut self, _: &()) {}
        fn render(&mut self, _: &mut myr::ratatui::Frame, _: myr::widget::View) {}
        fn captures_pointer(&self, _: MouseButton) -> bool {
            true
        }
        fn event(&mut self, event: Event, _: Instant) -> myr::widget::Outcome<()> {
            if let Event::Mouse(mouse) = event {
                self.0.push(mouse);
                myr::widget::Outcome::Handled
            } else {
                myr::widget::Outcome::Ignored
            }
        }
    }
    let mut app = App::new(NavigationKeys::EscapeEnter, false);
    let mut canvas = Canvas(vec![]);
    for (kind, col) in [
        (MouseEventKind::Down(MouseButton::Left), 5),
        (MouseEventKind::Drag(MouseButton::Left), 55),
        (MouseEventKind::Up(MouseButton::Left), 55),
    ] {
        let event = MouseEvent {
            kind,
            column: col,
            row: 5,
            modifiers: KeyModifiers::NONE,
        };
        assert_eq!(
            app.input
                .event(
                    &mut app.host,
                    &mut app.focus,
                    &mut canvas,
                    Event::Mouse(event),
                    Instant::now()
                )
                .unwrap(),
            InputResult::Handled
        );
        if canvas.0.len() == 1 {
            assert_eq!(app.focus.context().mode, Mode::Normal);
            app.input
                .configure_navigation(NavigationKeys::Hl, false, &mut app.focus);
        }
    }
    assert_eq!(canvas.0.len(), 3);
    assert!(app.input.captured_pointer().is_none());
    app.input.prepare(&app.host, &mut app.focus, &canvas);
    assert_eq!(app.input.mode_label(app.focus.context()), "NORMAL");
}
#[test]
fn navigation_selected_border_does_not_activate_widget_cursor() {
    let mut app = App::new(NavigationKeys::EscapeEnter, false);
    let mut terminal = Terminal::new(TestBackend::new(80, 20)).unwrap();
    terminal
        .draw(|frame| {
            Pane::new("tasks")
                .focused(true)
                .active(false)
                .with_widget(&mut app.table)
                .draw(frame, Rect::new(0, 0, 40, 12), Theme::new(true))
        })
        .unwrap();
    let screen = terminal.backend().buffer().clone();
    terminal
        .draw(|frame| {
            Pane::new("tasks")
                .focused(true)
                .active(true)
                .with_widget(&mut app.table)
                .draw(frame, Rect::new(0, 0, 40, 12), Theme::new(true))
        })
        .unwrap();
    let entered = terminal.backend().buffer();
    assert_eq!(screen[(0, 0)].style(), entered[(0, 0)].style());
    assert_ne!(screen, *entered);
}

#[test]
fn navigation_form_escape_retains_draft_and_float_close_stays_app_owned() {
    use myr::ratatui::layout::Size;
    use myr::{
        button::Button,
        form::{Field, Form, FormSession},
        layout::*,
    };
    const NAME: PaneId = PaneId("name");
    const SAVE: PaneId = PaneId("save");
    let mut form = FormSession::new(
        Form::new(vec![Field::new(NAME, "Name", "")])
            .unwrap()
            .with_submit(Button::new(SAVE, "save", 's').unwrap())
            .unwrap(),
        SAVE,
        's',
    )
    .unwrap();
    let mut app = App::new(NavigationKeys::EscapeEnter, false);
    let send = |app: &mut App, form: &mut FormSession, code| {
        app.input
            .event(
                &mut app.host,
                &mut app.focus,
                form,
                Event::Key(KeyEvent::new(code, KeyModifiers::NONE)),
                Instant::now(),
            )
            .unwrap()
    };
    assert_eq!(
        send(&mut app, &mut form, KeyCode::Enter),
        InputResult::Handled
    );
    assert_eq!(form.mode(), Mode::Normal);
    send(&mut app, &mut form, KeyCode::Enter);
    assert_eq!(form.mode(), Mode::Insert);
    send(&mut app, &mut form, KeyCode::Char('h'));
    send(&mut app, &mut form, KeyCode::Char('l'));
    send(&mut app, &mut form, KeyCode::Esc);
    assert_eq!(form.mode(), Mode::Normal);
    assert_eq!(app.focus.context().mode, Mode::Normal);
    send(&mut app, &mut form, KeyCode::Char(':'));
    assert_eq!(form.mode(), Mode::Command);
    send(&mut app, &mut form, KeyCode::Esc);
    assert_eq!(app.focus.context().mode, Mode::Normal);
    send(&mut app, &mut form, KeyCode::Esc);
    assert_eq!(app.focus.context().mode, Mode::Pane);
    assert_eq!(form.form.value(NAME), Some("hl"));
    assert!(form.form.is_dirty());
    let catalog = PaneCatalog::new(
        [TABLE, OTHER]
            .into_iter()
            .map(|id| PaneSpec {
                name: id.0.to_string().into(),
                id,
                kind: Kind::Input,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: Default::default(),
            })
            .collect(),
    )
    .unwrap();
    let config = resolve(
        &catalog,
        &[
            ScreenSpec::new("home", LayoutSpec::new(GridSpec::rows(&[&["other"]])))
                .with_floating(&["table"]),
        ],
        &Overrides::default(),
    )
    .unwrap();
    app.host.open(
        TABLE,
        config.screen("home").unwrap().layout(),
        Size::new(80, 20),
        &mut app.focus,
    );
    assert_eq!(app.host.focus(&app.focus).context().mode, Mode::Normal);
    assert_eq!(
        send(&mut app, &mut form, KeyCode::Esc),
        InputResult::Action(Action::Escape, 1)
    );
    assert_eq!(app.host.floating(), Some(TABLE));
    assert!(form.form.is_dirty());
    app.host.close(&mut app.focus);
    assert_eq!(app.focus.context().mode, Mode::Pane);
}
#[test]
fn navigation_keeps_explicit_widget_horizontal_actions() {
    let app = App::new(NavigationKeys::EscapeEnter, false);
    let context = Context {
        pane: TABLE,
        kind: Kind::Rows,
        mode: Mode::Normal,
    };
    let active = app
        .input
        .active(
            context,
            vec![Binding::new(
                vec![Key::char('h')],
                Action::Custom("previousCard"),
                "Previous card",
            )],
        )
        .unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.keys == [Key::char('h')] && b.action == Action::Custom("previousCard"))
    );
    assert!(!active.bindings().any(|b| b.action == Action::Parent));
}

#[test]
fn navigation_keeps_explicit_screen_actions_in_dispatch_and_help() {
    let mut app = App::new(NavigationKeys::EscapeEnter, false);
    app.input.set_keymap(
        Keymap::new(vec![
            Binding::new(
                vec![Key::char('h')],
                Action::Custom("previousPage"),
                "Previous page",
            )
            .modes(&[Mode::Pane])
            .pane(TABLE)
            .command_scope(myr::keys::CommandScope::Screen),
            Binding::new(
                vec![Key::char('l')],
                Action::Custom("nextPage"),
                "Next page",
            )
            .modes(&[Mode::Pane])
            .pane(TABLE)
            .command_scope(myr::keys::CommandScope::Screen),
        ])
        .unwrap(),
    );
    assert_eq!(
        app.key(KeyCode::Char('l')),
        InputResult::Action(Action::Custom("nextPage"), 1)
    );
    assert_eq!(app.focus.context().pane, TABLE);
    let active = app
        .input
        .active_for(app.focus.context(), &app.table)
        .unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.label == "Next page" && b.keys == [Key::char('l')])
    );
    assert!(
        !active
            .bindings()
            .any(|b| b.keys == [Key::char('l')] && b.action == Action::FocusRight)
    );
    app.key(KeyCode::Right);
    assert_eq!(app.focus.context().pane, OTHER);
    app.key(KeyCode::Char('h'));
    assert_eq!(app.focus.context().pane, TABLE);
    app.key(KeyCode::Enter);
    assert_eq!(
        app.key(KeyCode::Char('h')),
        InputResult::Action(Action::Left, 1)
    );
}
