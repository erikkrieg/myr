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
