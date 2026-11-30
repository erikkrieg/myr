use super::*;
use myr::{
    Widget,
    crossterm::event::{MouseButton, MouseEvent, MouseEventKind},
    focus::Context,
};
use myr::{
    button::{ActionButton, ActionPanel, ActionPanelMessage},
    interaction::InputDispatcher,
    widget::{Event, Outcome, View},
};
#[test]
fn buttons_wrap_keep_hits_inside_and_compose_keyboard_focus() {
    let content = super::table_composition::widget();
    let mut panel = ActionPanel::new(
        content,
        vec![
            ActionButton::new("new", Action::Custom("new")).shortcut(Key::char('n')),
            ActionButton::new("保存", Action::Custom("save")),
            ActionButton::new("export", Action::Custom("export")),
        ],
    );
    let mut terminal = Terminal::new(TestBackend::new(16, 8)).unwrap();
    let now = Instant::now();
    let render = |panel: &mut ActionPanel<_>, terminal: &mut Terminal<_>| {
        terminal
            .draw(|f| {
                let area = f.area();
                panel.render(
                    f,
                    View {
                        area,
                        outer: area,
                        bordered: false,
                        focused: true,
                        theme: Theme::new(false),
                    },
                );
            })
            .unwrap();
    };
    render(&mut panel, &mut terminal);
    let first = panel.button_area(Action::Custom("new")).unwrap();
    let second = panel.button_area(Action::Custom("save")).unwrap();
    assert_eq!(first.y, second.y);
    assert!(panel.button_area(Action::Custom("export")).unwrap().y > first.y);
    assert_eq!(
        panel.event(Event::Action(Action::FocusNext, 1), now),
        Outcome::Handled
    );
    panel.event(Event::Action(Action::Down, 1), now);
    assert_eq!(
        panel.event(Event::Action(Action::Accept, 1), now),
        Outcome::Message(ActionPanelMessage::Action(Action::Custom("save")))
    );
    panel.event(Event::Action(Action::FocusNext, 1), now);
    let input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    let active = input
        .active_for(
            Context {
                pane: PaneId("host"),
                kind: Kind::Rows,
                mode: Mode::Normal,
            },
            &panel,
        )
        .unwrap();
    assert!(
        active
            .bindings()
            .any(|b| b.keys == [Key::char('n')] && b.action == Action::Custom("new"))
    );
    panel.event(Event::Action(Action::Filter, 1), now);
    assert_eq!(panel.context(PaneId("host")).unwrap().mode, Mode::Filter);
    let active = input
        .active_for(
            Context {
                pane: PaneId("host"),
                kind: Kind::Rows,
                mode: Mode::Normal,
            },
            &panel,
        )
        .unwrap();
    assert!(!active.bindings().any(|b| b.action == Action::Custom("new")));
    panel.event(Event::Action(Action::Escape, 1), now);
    assert_eq!(
        panel.event(
            Event::Mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: second.x,
                row: second.y,
                modifiers: KeyModifiers::NONE
            }),
            now
        ),
        Outcome::Message(ActionPanelMessage::Action(Action::Custom("save")))
    );
    terminal = Terminal::new(TestBackend::new(5, 3)).unwrap();
    render(&mut panel, &mut terminal);
    for action in [
        Action::Custom("new"),
        Action::Custom("save"),
        Action::Custom("export"),
    ] {
        if let Some(area) = panel.button_area(action) {
            assert!(area.right() <= 5 && area.bottom() <= 3);
        }
    }
}

#[test]
fn editable_button_exposes_edit_command_with_the_same_activation_action() {
    let action = Action::Custom("openForm");
    let mut panel = ActionPanel::new(
        super::table_composition::widget(),
        vec![ActionButton::new("settings", action).editable()],
    );
    panel.event(Event::Action(Action::FocusNext, 1), Instant::now());
    let input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    let active = input
        .active_for(
            Context {
                pane: PaneId("tools"),
                kind: Kind::Rows,
                mode: Mode::Normal,
            },
            &panel,
        )
        .unwrap();
    let mut app = myr::actions::ActionCatalog::default();
    app.define(myr::commands::Command::new("settings", "Open settings", action).into());
    let actions = active.actions(&app);
    assert!(
        actions
            .entries
            .iter()
            .any(|e| e.command.as_ref().is_some_and(|c| c.name == "edit") && e.action == action)
    );
    assert!(
        active
            .bindings()
            .any(|b| b.keys == [Key::char('e')] && b.action == action)
    );
    assert_eq!(
        panel.event(Event::Action(action, 1), Instant::now()),
        Outcome::Message(ActionPanelMessage::Action(action))
    );
}
