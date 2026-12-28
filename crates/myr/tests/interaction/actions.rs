use myr::{
    actions::{ActionCatalog, ActionDefinition, Shortcut},
    commands::Command,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, BindingGroup, CommandScope, Dispatch, Key, Keymap, Keys},
    theme::Theme,
};
use std::time::Instant;

#[test]
fn command_protection_survives_converting_between_shortcuts_and_catalogs() {
    let definition =
        ActionDefinition::from(Command::force_quit()).shortcut(Shortcut::new(vec![Key::char('X')]));
    let mut bindings = ActionCatalog::new(vec![definition]).bindings();
    let binding = bindings.pop().unwrap();
    let actions = ActionCatalog::new(vec![binding.clone().into()]);
    assert!(actions.commands().unwrap().entries()[0].requires_exact_name);
    let unguarded =
        Binding::new(vec![Key::char('x')], Action::FORCE_QUIT, "Quit").command("forceQuit");
    assert!(Keymap::new(vec![binding, unguarded]).is_err());
}

#[test]
fn action_metadata_drives_keys_commands_and_scoped_help() {
    let pane = PaneId("records");
    let action = Action::Custom("edit");
    let mut catalog = ActionCatalog::new(vec![
        Binding::new(vec![Key::char('e')], action, "Old label")
            .pane(pane)
            .into(),
    ]);
    catalog.define(
        ActionDefinition::from(
            Command::new("editRecord", String::from("Edit selected record"), action)
                .aliases(&["edit"])
                .with_arguments(),
        )
        .scope(CommandScope::Pane)
        .group(BindingGroup::Editing),
    );
    catalog.entries.push(
        ActionDefinition::new(Action::Custom("reload"), "Reload screen")
            .scope(CommandScope::Screen)
            .command("reload")
            .shortcut(Shortcut::new(vec![Key::char('r')])),
    );
    let bindings = catalog.bindings();
    let context = Context {
        pane,
        kind: Kind::Rows,
        mode: Mode::Normal,
    };
    let keymap = Keymap::new(bindings.clone()).unwrap();
    assert_eq!(
        Keys::default().feed(
            &keymap,
            context,
            KeyEvent::new(KeyCode::Char('e'), KeyModifiers::NONE),
            Instant::now()
        ),
        Dispatch::Action(action, None)
    );
    assert!(!bindings[0].matches(Context {
        mode: Mode::Insert,
        ..context
    }));
    let commands = catalog.commands().unwrap();
    assert_eq!(commands.entries()[0].description, bindings[0].label);
    assert_eq!(commands.invocation("edit title").unwrap().1, "title");
    let text = catalog
        .help("Pane", "Screen", "Application")
        .lines(Theme::new(false), 120)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert_eq!(text.matches("Edit selected record").count(), 1);
    assert!(text.contains(":editRecord"));
    assert!(text.find("Edit selected record").unwrap() < text.find("Screen").unwrap());
    catalog.entries.retain(|entry| entry.action != action);
    assert!(catalog.bindings().iter().all(|b| b.action != action));
    assert!(
        catalog
            .commands()
            .unwrap()
            .invocation("edit title")
            .is_none()
    );
    assert!(
        !catalog
            .help("Pane", "Screen", "Application")
            .lines(Theme::new(false), 120)
            .iter()
            .any(|line| line.to_string().contains("Edit selected record"))
    );
}
#[test]
fn command_collisions_remain_errors_in_an_action_catalog() {
    let catalog = ActionCatalog::new(vec![
        Command::new("open", "Open", Action::Accept).into(),
        Command::new("other", "Other", Action::Help)
            .aliases(&["open"])
            .into(),
    ]);
    assert!(catalog.commands().is_err());
}

#[test]
fn active_actions_keep_effective_shortcuts_and_command_metadata() {
    use myr::interaction::InputDispatcher;
    let pane = PaneId("records");
    let context = Context {
        pane,
        kind: Kind::Rows,
        mode: Mode::Normal,
    };
    let export = Action::Custom("export");
    let mut application = ActionCatalog::new(vec![
        ActionDefinition::from(
            Command::new("export", "Export records", export)
                .aliases(&["ex"])
                .with_arguments(),
        )
        .scope(CommandScope::Pane)
        .shortcut(Shortcut::new(vec![Key::char('j')])),
        ActionDefinition::new(Action::Custom("reload"), "Reload data").command("reload"),
        ActionDefinition::new(Action::Down, "Next record").scope(CommandScope::Pane),
    ]);
    application.entries.push(
        Binding::new(vec![Key::char('e')], Action::Custom("edit"), "Edit")
            .pane(PaneId("other"))
            .command("edit")
            .into(),
    );
    let mut input = InputDispatcher::new(Keymap::new(application.bindings()).unwrap());
    let mut focus =
        myr::focus::Focus::new(vec![myr::focus::Target::new(pane, Kind::Rows)], pane).unwrap();
    input.configure_navigation(myr::focus::NavigationKeys::Hl, true, &mut focus);
    let active = input
        .active(
            context,
            vec![
                Binding::new(vec![Key::char('j')], Action::Down, "Down").command("down"),
                Binding::new(vec![Key::code(KeyCode::Down)], Action::Down, "Down").command("down"),
            ],
        )
        .unwrap();
    let catalog = active.actions(&application);
    let bindings = catalog.bindings();
    assert_eq!(bindings.len(), 3);
    assert!(bindings.iter().any(|b| b.action == Action::Yank));
    assert!(
        bindings
            .iter()
            .filter(|b| b.action != Action::Yank)
            .all(|b| b.action == Action::Down && b.label == "Next record")
    );
    let commands = catalog.commands().unwrap();
    assert_eq!(commands.invocation("ex all").unwrap().1, "all");
    assert!(commands.entries().iter().any(|c| c.name == "reload"));
    assert!(!commands.entries().iter().any(|c| c.name == "edit"));
    assert_eq!(
        commands
            .entries()
            .iter()
            .filter(|c| c.name == "down")
            .count(),
        1
    );
    assert!(
        catalog
            .entries
            .iter()
            .find(|e| e.action == export)
            .unwrap()
            .shortcuts
            .is_empty()
    );
    let help = catalog
        .help("Pane", "Screen", "App")
        .lines(Theme::new(false), 120)
        .iter()
        .map(ToString::to_string)
        .collect::<Vec<_>>()
        .join("\n");
    assert!(help.contains("Export records"));
    assert_eq!(help.matches("Next record").count(), 1);
    let text = input
        .active(
            Context {
                mode: Mode::Insert,
                ..context
            },
            vec![],
        )
        .unwrap()
        .actions(&application)
        .commands()
        .unwrap();
    assert!(!text.entries().iter().any(|c| c.name == "export"));
    assert!(text.entries().iter().any(|c| c.name == "reload"));
}

#[test]
fn explicit_commands_keep_their_own_quit_policy() {
    let app = ActionCatalog::new(vec![
        Command::new("quit", "Close workspace", Action::QUIT).into(),
    ]);
    assert!(app.commands().unwrap().entries()[0].aliases.is_empty());
    let mut app = app;
    app.define(
        Command::new("queue", "Inspect queue", Action::Custom("queue"))
            .aliases(&["q"])
            .into(),
    );
    let active = myr::interaction::InputDispatcher::default()
        .active(
            Context {
                pane: PaneId("jobs"),
                kind: Kind::Rows,
                mode: Mode::Normal,
            },
            vec![],
        )
        .unwrap();
    let commands = active.actions(&app).commands().unwrap();
    assert!(
        commands
            .entries()
            .iter()
            .any(|c| c.name == "queue" && c.aliases == ["q"])
    );
    assert!(
        commands
            .entries()
            .iter()
            .any(|c| c.action == Action::QUIT && c.aliases.is_empty())
    );
}

#[test]
fn active_actions_preserve_command_collision_errors() {
    use myr::interaction::InputDispatcher;
    let input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
    let active = input
        .active(
            Context {
                pane: PaneId("records"),
                kind: Kind::Rows,
                mode: Mode::Normal,
            },
            vec![Binding::new(vec![Key::char('j')], Action::Down, "Down").command("down")],
        )
        .unwrap();
    let application = ActionCatalog::new(vec![
        Command::new("export", "Export", Action::Custom("export"))
            .aliases(&["down"])
            .into(),
    ]);
    assert!(active.actions(&application).commands().is_err());
}
