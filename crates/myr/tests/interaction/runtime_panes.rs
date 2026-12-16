use myr::{
    focus::{Context, Kind, Mode, PaneId},
    help::Help,
    keys::{Action, Binding, CommandScope, Key, Keymap},
    pane::Pane,
    pane_hotkeys::{PaneDefinition, PaneMetadata, runtime_bindings},
    ratatui::{Terminal, backend::TestBackend, style::Modifier},
    theme::Theme,
};
const RECORDS: PaneId = PaneId("records");

#[test]
fn runtime_title_shortcut_and_owned_help_label_share_metadata() {
    let mut terminal = Terminal::new(TestBackend::new(44, 5)).unwrap();
    let bindings = {
        let title = String::from("écran records");
        let metadata = PaneMetadata::new(RECORDS, title.as_str(), Some('r')).unwrap();
        terminal
            .draw(|frame| {
                Pane::from_metadata(&metadata).render(frame, frame.area(), Theme::new(false));
            })
            .unwrap();
        runtime_bindings(&[metadata]).unwrap()
    };
    let rendered: String = (0..44)
        .map(|x| terminal.backend().buffer()[(x, 0)].symbol())
        .collect();
    assert!(rendered.contains("écran records"));
    let highlighted: Vec<_> = (0..44)
        .filter_map(|x| {
            let cell = &terminal.backend().buffer()[(x, 0)];
            cell.modifier
                .contains(Modifier::BOLD)
                .then(|| cell.symbol())
        })
        .collect();
    assert_eq!(highlighted, ["r"]);
    assert_eq!(bindings[0].label, "Focus écran records");
    let help = Help::new(&[("Screen", bindings.iter().collect())]);
    drop(bindings);
    assert!(
        help.lines(Theme::new(false), 100)
            .iter()
            .any(|line| line.to_string().contains("Focus écran records"))
    );
}
#[test]
fn runtime_validation_returns_errors_for_invalid_titles_and_scope_collisions() {
    for (title, shortcut) in [
        ("", None),
        ("records", Some('x')),
        ("records", Some('h')),
        ("records", Some('é')),
    ] {
        assert!(PaneMetadata::new(RECORDS, title, shortcut).is_err());
    }
    let records = PaneMetadata::new(RECORDS, String::from("records"), Some('r')).unwrap();
    let reports = PaneMetadata::new(PaneId("reports"), "reports", Some('r')).unwrap();
    assert_eq!(
        runtime_bindings(&[records.clone(), reports]).unwrap_err(),
        "Duplicate pane hotkey in pane set"
    );
    assert_eq!(
        runtime_bindings(&[records.clone(), records]).unwrap_err(),
        "Duplicate pane identity in pane set"
    );
}
#[test]
fn runtime_pane_rejects_the_yank_key() {
    assert!(PaneMetadata::new(RECORDS, "Yearly records", Some('Y')).is_ok());
    assert!(PaneMetadata::new(RECORDS, "Yearly records", Some('y')).is_err());
}

#[test]
#[should_panic(expected = "Pane hotkey conflicts with a framework Normal-mode key")]
fn static_pane_rejects_the_yank_key() {
    PaneDefinition::checked(RECORDS, "Yearly records", Some('y'), "Focus yearly records");
}

#[test]
fn command_catalog_retains_owned_binding_descriptions() {
    let map = Keymap::new(vec![
        Binding::new(
            vec![Key::char('x')],
            Action::Custom("open"),
            format!("Open {}", "records"),
        )
        .command("open"),
    ])
    .unwrap();
    let context = Context {
        pane: RECORDS,
        kind: Kind::Rows,
        mode: Mode::Normal,
    };
    let commands = map.command_catalog(context, CommandScope::Application);
    drop(map);
    assert_eq!(commands.entries()[0].description, "Open records");
}
