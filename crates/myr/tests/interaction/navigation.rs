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
        let mut app = Self::with_input(InputDispatcher::new(
            Keymap::new(Keymap::standard()).unwrap(),
        ));
        app.input.configure_navigation(keys, parent, &mut app.focus);
        app
    }
    fn with_input(input: InputDispatcher) -> Self {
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
fn a_default_dispatcher_enters_the_primary_pane_and_supplies_quit_and_navigation() {
    let mut app = App::with_input(InputDispatcher::default());
    assert_eq!(app.label(), "PANE · NORMAL");
    assert_eq!(app.focus.context().pane, TABLE);
    assert_eq!(app.key(KeyCode::Char('L')), InputResult::Handled);
    assert_eq!(app.focus.context().pane, OTHER);
    assert_eq!(app.key(KeyCode::Char('H')), InputResult::Handled);
    assert_eq!(app.focus.context().pane, TABLE);
    assert_eq!(app.key(KeyCode::Enter), InputResult::Message(1));
    assert_eq!(
        app.key(KeyCode::Esc),
        InputResult::Action(Action::Parent, 1)
    );
    assert_eq!(
        app.key(KeyCode::Char('q')),
        InputResult::Action(Action::QUIT, 1)
    );
    app.key(KeyCode::Char('/'));
    for c in "qHJKL".chars() {
        app.key(KeyCode::Char(c));
    }
    assert_eq!(app.table.session.picker.query.value(), "qHJKL");
    assert_eq!(app.focus.context().pane, TABLE);
    assert_eq!(app.key(KeyCode::Esc), InputResult::Handled);
    assert_eq!(app.label(), "PANE · NORMAL");
}

#[test]
fn explicit_pane_shortcuts_can_reuse_inactive_navigation_keys() {
    let mut app = App::with_input(InputDispatcher::default());
    let open = Key::char('l');
    let before = app
        .input
        .active_for(app.focus.context(), &app.table)
        .unwrap();
    assert!(
        before
            .bindings()
            .any(|b| b.keys == [open] && b.action == Action::Right)
    );

    let map = Keymap::application(vec![
        Binding::new(vec![Key::char('h')], Action::Parent, "Go up").pane(TABLE),
        Binding::new(vec![open], Action::Accept, "Open item").pane(TABLE),
    ])
    .unwrap();
    app.input.set_keymap(map);
    let active = app
        .input
        .active_for(app.focus.context(), &app.table)
        .unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.keys == [open] && b.label == "Open item")
    );
    assert_eq!(app.key(KeyCode::Char('l')), InputResult::Message(1));
    assert_eq!(
        app.key(KeyCode::Char('h')),
        InputResult::Action(Action::Parent, 1)
    );
    assert_eq!(app.key(KeyCode::Char('L')), InputResult::Handled);
    assert_eq!(app.focus.context().pane, OTHER);
    assert_eq!(app.key(KeyCode::Char('H')), InputResult::Handled);
    assert_eq!(app.focus.context().pane, TABLE);

    let local = Binding::new(vec![open], Action::Right, "Next column");
    let active = app.input.active(app.focus.context(), vec![local]).unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.keys == [open] && b.label == "Next column")
    );
}

#[test]
fn shifted_pane_movement_yields_to_an_explicit_sequence() {
    let map = Keymap::application(vec![Binding::new(
        vec![Key::char('L'), Key::char('s')],
        Action::Custom("listSessions"),
        "List sessions",
    )])
    .unwrap();
    let mut app = App::with_input(InputDispatcher::new(map));
    let bindings = app
        .input
        .active_for(app.focus.context(), &app.table)
        .unwrap();
    assert!(!bindings.bindings().any(|b| b.keys == [Key::char('L')]));
    assert_eq!(app.key(KeyCode::Char('L')), InputResult::Handled);
    assert_eq!(
        app.key(KeyCode::Char('s')),
        InputResult::Action(Action::Custom("listSessions"), 1)
    );
    assert_eq!(app.focus.context().pane, TABLE);
    assert_eq!(
        app.key(KeyCode::Char('q')),
        InputResult::Action(Action::QUIT, 1)
    );
}

#[test]
fn shift_hjkl_moves_between_entered_panes_and_keeps_widget_state() {
    let mut app = App::new(NavigationKeys::ShiftHjkl, true);
    app.key(KeyCode::Char(' '));
    let marked = app.table.session.picker.rows.marked().clone();
    assert!(!marked.is_empty());
    for (key, pane) in [('L', OTHER), ('L', OTHER), ('H', TABLE)] {
        assert_eq!(app.key(KeyCode::Char(key)), InputResult::Handled);
        assert_eq!(app.focus.context().pane, pane);
        assert_eq!(app.label(), "PANE · NORMAL");
    }
    app.focus.set_area(OTHER, Rect::new(0, 12, 40, 12));
    app.key(KeyCode::Char('J'));
    assert_eq!(app.focus.context().pane, OTHER);
    app.key(KeyCode::Char('K'));
    assert_eq!(app.focus.context().pane, TABLE);
    assert_eq!(app.table.session.picker.rows.marked(), &marked);
    assert_eq!(app.key(KeyCode::Esc), InputResult::Handled);
    assert!(app.table.session.picker.rows.marked().is_empty());
    assert_eq!(
        app.key(KeyCode::Esc),
        InputResult::Action(Action::Parent, 1)
    );
    app.input
        .configure_navigation(NavigationKeys::ShiftHjkl, false, &mut app.focus);
    assert_eq!(app.key(KeyCode::Esc), InputResult::Handled);
    assert_eq!(app.label(), "PANE · NORMAL");
}

#[test]
fn shift_hjkl_preserves_filter_input_and_overlay_focus() {
    let mut app = App::new(NavigationKeys::ShiftHjkl, true);
    app.input.set_keymap(Keymap::new(vec![]).unwrap());
    assert!(
        app.input
            .active(app.focus.context(), vec![])
            .unwrap()
            .bindings()
            .any(|b| b.keys == [Key::code(KeyCode::Esc)] && b.action == Action::Escape)
    );
    app.key(KeyCode::Char('/'));
    for c in "HJKL".chars() {
        app.key(KeyCode::Char(c));
    }
    assert_eq!(app.table.session.picker.query.value(), "HJKL");
    assert_eq!(app.focus.context().pane, TABLE);
    app.key(KeyCode::Esc);
    assert_eq!(app.table.session.picker.query.value(), "");
    assert_eq!(app.label(), "PANE · NORMAL");
    app.key(KeyCode::Char('s'));
    assert!(app.table.sort_is_open());
    app.key(KeyCode::Char('L'));
    assert_eq!(app.focus.context().pane, TABLE);
    app.key(KeyCode::Esc);
    assert!(!app.table.sort_is_open());
    assert_eq!(app.key(KeyCode::Enter), InputResult::Message(1));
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
    for key in [Key::code(KeyCode::Enter), Key::char(' ')] {
        assert!(
            active
                .bindings()
                .any(|b| b.keys == [key] && b.action == Action::NormalMode)
        );
    }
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
    assert_eq!(app.key(KeyCode::Char(' ')), InputResult::Handled);
    assert_eq!(app.label(), "PANE · NORMAL");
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
    let theme = Theme::new(true);
    assert_eq!(screen[(0, 0)].symbol(), "╔");
    assert_eq!(screen[(0, 0)].bg, theme.focus_highlight.bg.unwrap());
    assert_eq!(entered[(0, 0)].symbol(), "┌");
    assert_eq!(entered[(0, 0)].bg, theme.base_style().bg.unwrap());
    let first_row = (1..11)
        .find(|&y| app.table.session.picker.rows.row_at((2, y).into()) == Some(&1))
        .expect("Alpha row");
    assert_eq!(screen[(0, first_row)].symbol(), "║");
    assert_eq!(entered[(0, first_row)].symbol(), "▐");
    assert_eq!(screen[(2, first_row)].symbol(), "A");
    assert_eq!(entered[(2, first_row)].symbol(), "A");
}

#[test]
fn monochrome_screen_focus_and_entered_rows_have_distinct_borders() {
    let mut app = App::new(NavigationKeys::EscapeEnter, false);
    let mut terminal = Terminal::new(TestBackend::new(40, 12)).unwrap();
    for (key, label, corner, edge) in [
        (None, "SCREEN · NORMAL", "╔", "║"),
        (Some(KeyCode::Enter), "PANE · NORMAL", "┌", "▐"),
        (Some(KeyCode::Esc), "SCREEN · NORMAL", "╔", "║"),
    ] {
        if let Some(key) = key {
            app.key(key);
        }
        assert_eq!(app.label(), label);
        let entered = app.focus.context().mode != Mode::Pane;
        terminal
            .draw(|frame| {
                Pane::new("tasks")
                    .focused(true)
                    .active(entered)
                    .with_widget(&mut app.table)
                    .draw(frame, Rect::new(0, 0, 40, 12), Theme::new(false))
            })
            .unwrap();
        let cells = terminal.backend().buffer();
        let row = (1..11)
            .find(|&y| app.table.session.picker.rows.row_at((2, y).into()) == Some(&1))
            .expect("Alpha row");
        assert_eq!(cells[(0, 0)].symbol(), corner);
        assert_eq!(cells[(0, row)].symbol(), edge);
        assert_eq!(cells[(2, row)].symbol(), "A");
    }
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
            Binding::new(
                vec![Key::char(' '), Key::char('o')],
                Action::Custom("overview"),
                "Open overview",
            )
            .modes(&[Mode::Pane]),
        ])
        .unwrap(),
    );
    assert_eq!(app.key(KeyCode::Char(' ')), InputResult::Handled);
    assert_eq!(app.label(), "SCREEN · NORMAL");
    assert_eq!(
        app.key(KeyCode::Char('o')),
        InputResult::Action(Action::Custom("overview"), 1)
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
