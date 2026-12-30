use super::*;
use crate::{
    actions::ActionDefinition, event::KeyCode, logs::LogPane, render::Surface, widget::Event,
};

fn logs() -> App<(LogPane, LogPane)> {
    App::new("logs", (LogPane::new(vec![]), LogPane::new(vec![])))
        .widget("first", |state| &mut state.0)
        .widget("second", |state| &mut state.1)
}

#[test]
fn settings_keep_the_row_and_custom_grids_keep_the_utilities() {
    for (source, utilities) in [
        ("pane second { title: 'Latest' }", 2),
        ("screen home [second\nfirst]", 2),
        ("screen home [help first second]", 1),
        ("screen home { floating: [] } [first second]", 0),
    ] {
        let definition = logs().layout(source).definition().unwrap();
        let config = definition.resolve(&Default::default()).unwrap();
        let screen = config.screen("home").unwrap();
        assert_eq!(
            screen
                .layout()
                .floating()
                .filter(|p| matches!(p.id.0, "help" | "commands"))
                .count(),
            utilities,
            "{source}"
        );
        if source.starts_with("pane") {
            assert_eq!(screen.pane(PaneId("second")).unwrap().title.value, "Latest");
        }
    }
}

#[test]
fn app_commands_reach_the_model_and_leave_default_actions_alone() {
    const CLEAR: Action = Action::Custom("clearLog");
    let mut app = App::new("log", (LogPane::new(vec![]), 0))
        .widget("log", |state| &mut state.0)
        .setup(|_, path| {
            let mut actions = ActionCatalog::configured(path);
            actions
                .entries
                .push(ActionDefinition::new(CLEAR, "Clear log").command("clearLog"));
            ScreenSetup::standard(actions)
        })
        .on_action(|state, action, count| {
            if action != CLEAR {
                return false;
            }
            state.1 += count;
            true
        })
        .build(None)
        .unwrap();
    app.initialize().unwrap();
    Surface::new(70, 20).draw(|frame| terminal::draw(&mut app, frame));
    for code in ":clearLog"
        .chars()
        .map(KeyCode::Char)
        .chain([KeyCode::Enter])
    {
        app.input(Event::Key(code.into()));
    }
    assert_eq!(app.as_ref().1, 1);
    app.input(Event::Key(KeyCode::Char('q').into()));
    assert!(app.finished());
}

#[test]
fn utility_first_layout_returns_to_content_and_forwards_actions() {
    let mut app = logs()
        .layout("screen home [help first second]")
        .build(None)
        .unwrap();
    app.initialize().unwrap();
    Surface::new(120, 25).draw(|frame| terminal::draw(&mut app, frame));
    assert_eq!(app.controls().active(), PaneId("first"));
    assert_eq!(app.session().utilities.origin(), PaneId("first"));
    app.message(Action::FocusPane(PaneId("second")));
    assert_eq!(app.controls().active(), PaneId("second"));
    app.message(Action::SaveClose);
    assert!(!app.finished());
    let mut frame = Surface::new(120, 25);
    frame.draw(|frame| terminal::draw(&mut app, frame));
    assert!(frame.text().contains("no save handler"), "{}", frame.text());
}

#[test]
fn save_and_config_errors_are_independent() {
    let mut app = logs()
        .on_save(|_| Err("Save failed".into()))
        .build(None)
        .unwrap();
    app.initialize().unwrap();
    let mut frame = Surface::new(90, 20);
    let mut draw = |app: &mut _| {
        frame.draw(|frame| terminal::draw(app, frame));
        frame.text()
    };
    app.message(Action::Save);
    app.on_config_applied();
    assert!(draw(&mut app).contains("Save failed"));
    app.set_error(Some("Config failed".into()));
    app.message(Action::FocusPane(PaneId("second")));
    assert!(draw(&mut app).contains("Config failed"));
    app.on_config_applied();
    assert!(draw(&mut app).contains("Save failed"));
}

#[test]
fn custom_commands_keep_the_arguments_after_dismissing_the_palette() {
    const LABEL: Action = Action::Custom("label");
    let mut app = App::new("logs", (LogPane::new(vec![]), String::new()))
        .widget("log", |state| &mut state.0)
        .setup(|_, path| {
            let mut actions = ActionCatalog::configured(path);
            actions.define(
                crate::commands::Command::new("label", "Set label", LABEL)
                    .with_arguments()
                    .into(),
            );
            ScreenSetup::standard(actions)
        })
        .on_command(|state, action, argument| {
            assert_eq!(action, LABEL);
            state.1 = argument;
            Ok(())
        })
        .build(None)
        .unwrap();
    app.initialize().unwrap();
    Surface::new(75, 20).draw(|frame| terminal::draw(&mut app, frame));
    for code in ":label Build logs"
        .chars()
        .map(KeyCode::Char)
        .chain([KeyCode::Enter])
    {
        app.input(Event::Key(code.into()));
    }
    assert_eq!(app.as_ref().1, "Build logs");
    assert_eq!(app.controls().active(), PaneId("log"));
}
