use super::*;
use myr::{
    commands::{Command, Commands},
    keys::CommandScope,
};

#[test]
fn commands_validate_names_and_reject_conflicts_without_duplicating_key_aliases() {
    for name in [
        "",
        "sort by",
        "Sort",
        "edit-screen",
        "edit_screen",
        "1sort",
        "sort!",
        "café",
    ] {
        let error =
            Commands::new(vec![Command::new(name, "Description", Action::Sort)]).unwrap_err();
        assert!(error.contains("camelCase"), "{error}");
    }
    for name in ["sort", "editScreen", "export2026"] {
        assert!(Commands::new(vec![Command::new(name, "", Action::Sort)]).is_ok());
    }
    let command = Command::new("sort", "Sort by column", Action::Sort);
    assert!(Commands::new(vec![command.clone(), command.clone().require_exact_name()]).is_err());
    assert_eq!(
        Commands::new(vec![command.clone(), command.clone()])
            .unwrap()
            .entries()
            .len(),
        1
    );
    let error = Commands::new(vec![
        command,
        Command::new("sort", "Something else", Action::Back),
    ])
    .unwrap_err();
    assert!(error.contains("sort"));
    assert!(
        Commands::new(vec![
            Command::new("editScreen", "First", Action::Insert),
            Command::new("editscreen", "Second", Action::Insert),
        ])
        .is_err()
    );
}

#[test]
fn command_search_matches_names_and_descriptions_but_exact_names_win() {
    let commands = Commands::new(vec![
        Command::new(
            "editScreen",
            "Form in screen pane",
            Action::Custom("screen"),
        ),
        Command::new("edit", "Form in floating pane", Action::Custom("floating")),
        Command::new("sort", "Sort by column", Action::Sort),
    ])
    .unwrap();
    let mut picker = commands.picker();
    for (query, expected) in [
        ("column", vec![2]),
        ("sort column", vec![2]),
        ("FORM", vec![0, 1]),
        ("form floating", vec![1]),
        ("editScreen", vec![0]),
        ("not-present", vec![]),
    ] {
        picker.query.set(query);
        picker.refresh();
        assert_eq!(picker.rows.ids(), expected, "{query}");
    }
    picker.query.set("edit");
    picker.refresh();
    assert_eq!(picker.current().unwrap().id, 1);
    assert_eq!(picker.current().unwrap().label, "edit");
    assert_eq!(
        commands.entries()[picker.current().unwrap().id].action,
        Action::Custom("floating")
    );
    let mut ordinary = Picker::new(vec![Item::new(0, "Name", "Unrelated preview")]).unwrap();
    ordinary.query.set("Unrelated");
    ordinary.refresh();
    assert!(
        ordinary.rows.ids().is_empty(),
        "Preview prose is not implicitly searchable"
    );
}

#[test]
fn keymap_catalog_preserves_scope_and_separates_names_from_help_labels() {
    let binding = Binding::new(
        vec![Key::char('e')],
        Action::Custom("edit-screen"),
        "Form in screen pane",
    )
    .command("editScreen")
    .require_exact_name()
    .command_scope(CommandScope::Pane)
    .pane(TABLE);
    let mut bindings = Keymap::standard();
    bindings.push(binding.clone());
    let map = Keymap::new(bindings).unwrap();
    let context = context(Mode::Normal, Kind::Rows);
    let commands = map.command_catalog(context, CommandScope::Pane);
    let edit = commands
        .entries()
        .iter()
        .find(|c| c.name == "editScreen")
        .unwrap();
    assert_eq!(edit.description, "Form in screen pane");
    assert!(edit.requires_exact_name);
    assert_eq!(
        commands
            .entries()
            .iter()
            .filter(|c| c.name == "nextRow")
            .count(),
        1
    );
    assert!(
        !commands
            .entries()
            .iter()
            .any(|c| c.action == Action::Parent)
    );
    assert!(
        map.commands(context, CommandScope::Pane)
            .any(|b| b.label == "Form in screen pane")
    );
    assert!(Keymap::new(vec![binding.clone().command("invalid command")]).is_err());
    assert!(
        Keymap::new(vec![
            binding,
            Binding::new(vec![Key::char('z')], Action::Sort, "Conflict")
                .command("editScreen")
                .command_scope(CommandScope::Pane)
                .pane(TABLE)
        ])
        .is_err()
    );
}

#[test]
fn command_columns_are_aligned_headerless_and_descriptions_stay_dim() {
    for color in [false, true] {
        for width in [32, 80, 120] {
            let theme = Theme::new(color);
            let commands = Commands::new(vec![
                Command::new("sort", "Sort by column", Action::Sort),
                Command::new("editScreen", "Form in screen pane", Action::Insert),
            ])
            .unwrap();
            let mut picker = commands.picker();
            let table = commands.table(theme);
            assert_eq!(table.height_for_rows(2), 2);
            let mut terminal = Terminal::new(TestBackend::new(width, 6)).unwrap();
            terminal
                .draw(|frame| {
                    table.render(frame, frame.area(), &mut picker.rows, true, theme);
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            assert_eq!(buffer[(0, 0)].symbol(), "s");
            assert_eq!(buffer[(0, 0)].fg, Color::Reset);
            assert_eq!(buffer[(12, 0)].symbol(), "S");
            assert_eq!(buffer[(12, 0)].fg, Color::Reset);
            assert_eq!(
                buffer[(12, 0)].bg,
                if color {
                    Color::Rgb(43, 39, 63)
                } else {
                    Color::Reset
                }
            );
            assert_eq!(buffer[(0, 0)].modifier.contains(Modifier::REVERSED), !color);
            assert!(buffer[(12, 0)].modifier.contains(Modifier::DIM));
            assert_eq!(buffer[(0, 1)].symbol(), "e");
            assert!(!buffer[(0, 1)].modifier.contains(Modifier::DIM));
            assert_eq!(buffer[(12, 1)].symbol(), "F");
            assert!(buffer[(12, 1)].modifier.contains(Modifier::DIM));
            assert_eq!(buffer[(0, 2)].symbol(), " ", "No footer or rule");
            picker.query.set("sort");
            picker.refresh();
            terminal
                .draw(|frame| {
                    table.render(frame, frame.area(), &mut picker.rows, true, theme);
                })
                .unwrap();
            let buffer = terminal.backend().buffer();
            assert_eq!(
                buffer[(12, 0)].symbol(),
                "S",
                "Filtering preserves column widths"
            );
            assert_eq!(buffer[(0, 1)].symbol(), " ");
        }
    }
}

#[test]
fn explicit_bang_aliases_resolve_without_changing_normal_quit() {
    let commands = Commands::new(vec![
        Command::new("quit", "Quit", Action::Custom("quit")).aliases(&["q"]),
        Command::new(
            "forceQuit",
            "Quit without saving",
            Action::Custom("forceQuit"),
        )
        .aliases(&["q!", "quit!"]),
    ])
    .unwrap();
    for (query, expected) in [("q", 0), ("quit", 0), ("q!", 1), ("quit!", 1)] {
        assert_eq!(
            commands
                .complete(&myr::input::TextInput::new(query))
                .current()
                .unwrap()
                .id,
            expected
        );
    }
    for aliases in [&["!"][..], &["q!!"][..], &["q !"][..], &["q!foo"][..]] {
        assert!(
            Commands::new(vec![
                Command::new("quit", "", Action::Back).aliases(aliases)
            ])
            .is_err()
        );
    }
    assert!(
        Commands::new(vec![
            Command::new("quit", "", Action::Back).aliases(&["q!"]),
            Command::new("forceQuit", "", Action::Forward).aliases(&["q!"]),
        ])
        .is_err()
    );
}

#[test]
fn command_only_widget_completes_invokes_and_updates_without_routes() {
    use myr::{
        Widget,
        interaction::{CommandDialog, CommandResult},
        widget::Event,
    };
    let theme = Theme::new(false);
    let now = std::time::Instant::now();
    let commands = || {
        Commands::new(vec![
            Command::new("quit", "Quit", Action::Custom("quit")).aliases(&["q", "q!"]),
            Command::new("period", "Choose period", Action::Custom("period")).with_arguments(),
        ])
        .unwrap()
    };
    let mut palette = CommandDialog::from_commands(commands(), theme);
    Keymap::new(palette.bindings(PaneId("commands"))).unwrap();
    assert_eq!(palette.context(PaneId("commands")).mode, Mode::Command);
    palette.event(Event::Paste("per".into()), now);
    palette.event(
        Event::Key(KeyEvent::new(KeyCode::Tab, KeyModifiers::NONE)),
        now,
    );
    palette.event(Event::Paste(" aug".into()), now);
    palette.update_actions(commands(), theme);
    assert!(
        matches!(palette.event(Event::Action(Action::Accept, 1), now).message(),
        Some(CommandResult::Invocation(Action::Custom("period"), args)) if args == "aug")
    );
    let mut palette = CommandDialog::from_commands(commands(), theme);
    palette.event(Event::Paste("q!".into()), now);
    assert!(matches!(
        palette
            .event(Event::Action(Action::Accept, 1), now)
            .message(),
        Some(CommandResult::Action(Action::Custom("quit")))
    ));
    assert!(matches!(
        palette
            .event(Event::Action(Action::Escape, 1), now)
            .message(),
        Some(CommandResult::Close)
    ));
    let mut palette = CommandDialog::from_commands(Commands::new(vec![]).unwrap(), theme);
    palette.event(Event::Paste("unknown".into()), now);
    assert!(
        palette
            .event(Event::Action(Action::Accept, 1), now)
            .message()
            .is_none()
    );
    let mut terminal = Terminal::new(TestBackend::new(42, 8)).unwrap();
    terminal
        .draw(|frame| palette.render(frame, frame.area(), theme))
        .unwrap();
    let text: String = terminal
        .backend()
        .buffer()
        .content
        .iter()
        .map(|c| c.symbol())
        .collect();
    assert!(text.contains("No matching command"));
    palette.update_actions(commands(), theme);
    palette.event(
        Event::Key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
        now,
    );
    palette.event(Event::Paste("q".into()), now);
    assert!(matches!(
        palette
            .event(Event::Action(Action::Accept, 1), now)
            .message(),
        Some(CommandResult::Action(Action::Custom("quit")))
    ));
}

#[test]
fn commands_share_the_inset_edge_with_filters_and_keep_feedback_above_it() {
    use myr::{
        Widget,
        input_area::InputPresentation,
        interaction::{CommandDialog, CommandSettings},
        render::Surface,
        theme::InterfaceStyle,
        widget::Event,
    };
    for style in [InterfaceStyle::Tiles, InterfaceStyle::Desktop] {
        let theme = Theme::new(true).with_interface_style(style);
        let mut dialog = CommandDialog::from_commands(
            Commands::new(vec![Command::new("help", "Help", Action::Help)]).unwrap(),
            theme,
        );
        dialog.configure(&CommandSettings {
            input: InputPresentation::BottomBorder,
        });
        dialog.event(Event::Paste("xyz".into()), Instant::now());
        dialog.set_error("Unknown command");
        let mut surface = Surface::new(42, 8);
        surface.draw(|frame| dialog.render(frame, frame.area(), theme));
        let text = surface.text();
        let rows = text.lines().collect::<Vec<_>>();
        assert!(
            rows[..6].iter().any(|row| row.contains("Unknown command")),
            "{text}"
        );
        assert!(rows[6].contains(": xyz"), "{text}");
        assert!(!rows.get(7).is_some_and(|row| row.contains(':')), "{text}");
    }
}

#[test]
fn command_reset_keeps_configuration_and_updated_catalog() {
    use myr::{
        Widget,
        commands::{Command, Commands},
        input_area::InputPresentation,
        interaction::{CommandDialog, CommandResult, CommandSettings},
        widget::{Event, Outcome},
    };
    let theme = Theme::new(false);
    let mut dialog = CommandDialog::from_commands(
        Commands::new(vec![
            Command::new("help", "Help", Action::Help),
            Command::new("quit", "Quit", Action::Custom("quit")),
        ])
        .unwrap(),
        theme,
    )
    .with_title("Actions");
    dialog.configure(&CommandSettings {
        input: InputPresentation::BottomBorder,
    });
    dialog.event(Event::Paste("quit".into()), Instant::now());
    assert_eq!(dialog.selected(), Some(1));
    dialog.update_actions(
        Commands::new(vec![Command::new(
            "reload",
            "Reload",
            Action::Custom("reload"),
        )])
        .unwrap(),
        theme,
    );
    dialog.set_error("Stale error");
    dialog.reset_input();
    assert_eq!(dialog.selected(), Some(0));
    let mut terminal = Terminal::new(TestBackend::new(50, 10)).unwrap();
    terminal
        .draw(|frame| dialog.render(frame, frame.area(), theme))
        .unwrap();
    let buffer = terminal.backend().buffer();
    let text: String = buffer.content().iter().map(|c| c.symbol()).collect();
    assert!(text.contains("Actions"));
    assert!(text.contains("Reload"));
    assert!(!text.contains("Stale error"));
    let bottom: String = (0..50).map(|x| buffer[(x, 9)].symbol()).collect();
    assert!(
        bottom.contains(": "),
        "Input must remain on the configured bottom border"
    );
    assert!(matches!(
        dialog.event(Event::Action(Action::Accept, 1), Instant::now()),
        Outcome::Message(CommandResult::Action(Action::Custom("reload")))
    ));
    dialog.update_actions(Commands::new(vec![]).unwrap(), theme);
    dialog.reset_input();
    assert_eq!(dialog.selected(), None);
}

#[test]
fn command_escape_clears_input_errors_and_selection_but_catalog_refresh_does_not() {
    use myr::{
        Widget,
        interaction::{CommandDialog, CommandResult},
        widget::{Event, Outcome},
    };
    for escape in [
        Event::Key(KeyCode::Esc.into()),
        Event::Action(Action::Escape, 1),
    ] {
        let theme = Theme::new(false);
        let mut dialog = CommandDialog::from_commands(
            Commands::new(vec![
                Command::new("help", "Help", Action::Help),
                Command::new("cd", "Change directory", Action::Custom("cd")).with_arguments(),
            ])
            .unwrap(),
            theme,
        );
        dialog.event(Event::Paste("cd unfinished path".into()), Instant::now());
        dialog.update_actions(
            Commands::new(vec![
                Command::new("help", "Help", Action::Help),
                Command::new("cd", "Updated directory command", Action::Custom("cd"))
                    .with_arguments(),
            ])
            .unwrap(),
            theme,
        );
        assert!(
            matches!(dialog.event(Event::Action(Action::Accept, 1), Instant::now()),
            Outcome::Message(CommandResult::Invocation(Action::Custom("cd"), ref args)) if args == "unfinished path")
        );
        dialog.set_error("Previous error");
        assert!(matches!(
            dialog.event(escape, Instant::now()),
            Outcome::Message(CommandResult::Close)
        ));
        assert_eq!(dialog.selected(), Some(0));
        let mut terminal = Terminal::new(TestBackend::new(60, 12)).unwrap();
        terminal
            .draw(|frame| dialog.render(frame, frame.area(), theme))
            .unwrap();
        let text: String = terminal
            .backend()
            .buffer()
            .content()
            .iter()
            .map(|c| c.symbol())
            .collect();
        assert!(!text.contains("unfinished path"));
        assert!(!text.contains("Previous error"));
        assert!(text.contains("Updated directory command"));
        assert!(matches!(
            dialog.event(Event::Action(Action::Accept, 1), Instant::now()),
            Outcome::Message(CommandResult::Action(Action::Help))
        ));
    }
}
