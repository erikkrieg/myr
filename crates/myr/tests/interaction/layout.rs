use myr::{
    focus::{Focus, Kind, PaneId},
    input_area::InputScope,
    layout::*,
    ratatui::layout::{Rect, Size},
    selection::Rows,
    table::{Column, Direction, Table, TableSettings},
};
use std::collections::BTreeMap;
const A: PaneId = PaneId("a");
const B: PaneId = PaneId("b");
fn table() -> Table<usize> {
    Table::new(
        vec![
            Column::text("Name", |r: &(String, i32)| r.0.clone().into())
                .sort_by(|r| r.0.clone())
                .default_sort(Direction::Ascending),
            Column::value("Amount", |r: &(String, i32)| r.1.to_string().into()).sort_by(|r| r.1),
        ],
        vec![(0, ("Nine".into(), 9)), (1, ("Twenty".into(), 20))],
        None,
    )
    .unwrap()
}
fn catalog() -> PaneCatalog {
    PaneCatalog::new(vec![
        PaneSpec {
            name: "a".to_string().into(),
            id: A,
            kind: Kind::Rows,
            minimum: Size::new(4, 3),
            widget: table().layout_settings(true),
            defaults: PanePatch::default(),
        },
        PaneSpec {
            name: "b".to_string().into(),
            id: B,
            kind: Kind::Display,
            minimum: Size::new(4, 3),
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        },
    ])
    .unwrap()
}
fn app() -> ScreenSpec {
    ScreenSpec {
        name: "Overview".to_string().into(),
        settings: ScreenPatch::default(),
        layout: LayoutSpec {
            default: GridSpec::rows(&[&["a", "b"], &["a", "b"]]).into(),
            variants: vec![(
                Condition::Compare(Dimension::Cols, Comparison::Less, 80).into(),
                GridSpec::rows(&[&["b"], &["a"]]).into(),
            )],
        },
        customizable: true,
    }
}
fn override_screen(layout: Option<LayoutSpec>) -> ScreenOverride {
    ScreenOverride {
        name: "Overview".to_string().into(),
        settings: ScreenPatch::default(),
        layout,
    }
}
#[test]
fn grid_validation_rejects_invalid_variants_and_disconnected_spans() {
    for grid in [
        GridSpec::rows(&[]),
        GridSpec::rows(&[&["a"], &["a", "b"]]),
        GridSpec::rows(&[&["a", "b"], &["b", "a"]]),
        GridSpec::rows(&[&["a", "missing"]]),
        GridSpec::rows(&[&["empty"]]),
    ] {
        let mut screen = app();
        screen.layout.variants[0].1 = grid.into();
        assert!(resolve(&catalog(), &[screen], &Overrides::default()).is_err());
    }
}
#[test]
fn shared_grid_edges_cover_area_and_filler_does_not_create_focus_targets() {
    let mut screen = app();
    screen.layout = LayoutSpec::new(GridSpec::rows(&[&["a", "a", "b"], &["a", "a", "empty"]]));
    let config = resolve(&catalog(), &[screen], &Overrides::default()).unwrap();
    let layout = config.screen("Overview").unwrap().layout();
    let targets = layout
        .select(Size::new(120, 40))
        .targets(Rect::new(3, 2, 101, 31))
        .unwrap();
    assert_eq!(targets.len(), 2);
    assert_eq!(targets[0].area, Rect::new(3, 2, 67, 31));
    assert_eq!(targets[1].area, Rect::new(70, 2, 34, 15));
    assert!(
        layout
            .select(Size::new(120, 40))
            .targets(Rect::new(0, 0, 5, 4))
            .is_err()
    );
}
#[test]
fn omitted_layout_inherits_and_supplied_layout_replaces_variants() {
    let inherited = resolve(
        &catalog(),
        &[app()],
        &Overrides {
            screens: vec![override_screen(None)],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        inherited
            .screen("Overview")
            .unwrap()
            .layout()
            .select(Size::new(60, 40))
            .targets(Rect::new(0, 0, 60, 38))
            .unwrap()[0]
            .id,
        B
    );
    let replaced = resolve(
        &catalog(),
        &[app()],
        &Overrides {
            screens: vec![override_screen(Some(LayoutSpec::new(GridSpec::rows(&[
                &["a"],
            ]))))],
            ..Default::default()
        },
    )
    .unwrap();
    assert_eq!(
        replaced.screen("Overview").unwrap().layout().panes().len(),
        1
    );
    assert_eq!(
        replaced
            .screen("Overview")
            .unwrap()
            .layout()
            .select(Size::new(60, 40))
            .targets(Rect::new(0, 0, 60, 38))
            .unwrap()[0]
            .id,
        A
    );
}
#[test]
fn ordered_variants_recover_focus_without_changing_retained_state() {
    let mut screen = app();
    screen.layout.variants.insert(
        0,
        (
            Condition::Compare(Dimension::Cols, Comparison::Less, 70).into(),
            GridSpec::rows(&[&["b"]]).into(),
        ),
    );
    let config = resolve(&catalog(), &[screen], &Overrides::default()).unwrap();
    let layout = config.screen("Overview").unwrap().layout();
    let mut focus = Focus::new(layout.panes(), A).unwrap();
    layout
        .arrange(Size::new(60, 40), Rect::new(0, 0, 60, 38), &mut focus)
        .unwrap();
    assert!(focus.is_focused(B));
    assert!(!focus.focus_visible(A));
    layout
        .arrange(Size::new(120, 40), Rect::new(0, 0, 120, 38), &mut focus)
        .unwrap();
    assert!(focus.is_focused(B));
    assert!(focus.focus_visible(A));
}
#[test]
fn precedence_merges_leaves_and_preserves_origins() {
    let mut screen = app();
    screen.settings.panes.insert(
        "a".into(),
        PanePatch {
            widget: Options::object([
                (
                    "filter",
                    Options::object([("enable", true.into()), ("location", "screen".into())]),
                ),
                ("input", "reserved".into()),
            ]),
            ..Default::default()
        },
    );
    let source = Source::rust("user preferences");
    let user = Overrides {
        app: None,
        panes: BTreeMap::from([(
            "a".into(),
            Located::at(
                PanePatch {
                    widget: Options::object([
                        ("input", Options::from("bottomBorder").at(source.clone())),
                        ("filter", Options::object([("location", "pane".into())])),
                    ]),
                    ..Default::default()
                },
                source.clone(),
            ),
        )]),
        screens: vec![ScreenOverride {
            settings: ScreenPatch {
                panes: BTreeMap::from([(
                    "a".into(),
                    PanePatch {
                        title: Some("Transactions".to_string().into()),
                        ..Default::default()
                    },
                )]),
                ..Default::default()
            },
            ..override_screen(None)
        }],
    };
    let config = resolve(&catalog(), &[screen], &user).unwrap();
    let pane = config.screen("Overview").unwrap().pane(A).unwrap();
    assert!(
        pane.widget
            .get::<TableSettings>()
            .unwrap()
            .filter_enabled
            .value
    );
    assert_eq!(
        pane.widget
            .get::<TableSettings>()
            .unwrap()
            .filter_enabled
            .layer,
        Layer::ApplicationScreen
    );
    assert_eq!(
        pane.widget
            .get::<TableSettings>()
            .unwrap()
            .filter_location
            .value,
        InputScope::Pane
    );
    assert_eq!(
        pane.widget.get::<TableSettings>().unwrap().input.source,
        source
    );
    assert_eq!(pane.title.layer, Layer::UserScreen);
    assert_eq!(
        pane.widget.get::<TableSettings>().unwrap().input.layer,
        Layer::UserPane
    );
}
#[test]
fn final_cross_setting_validation_reports_both_origins() {
    let mut screen = app();
    screen.settings.panes.insert(
        "a".into(),
        PanePatch {
            widget: Options::object([(
                "sort",
                Options::object([(
                    "column",
                    Options::from("Name").at(Source::rust("application sort")),
                )]),
            )]),
            ..Default::default()
        },
    );
    let patch = PanePatch {
        widget: Options::object([(
            "columns",
            Options::from(vec!["Amount".into()]).at(Source::rust("user columns")),
        )]),
        ..Default::default()
    };
    let mut user = Overrides {
        panes: BTreeMap::from([("a".into(), patch.into())]),
        ..Default::default()
    };
    let error = resolve(&catalog(), &[screen.clone()], &user).unwrap_err();
    assert_eq!(error.source.name, "application sort");
    assert!(error.related.iter().any(|s| s.name == "user columns"));
    user.screens.push(ScreenOverride {
        settings: ScreenPatch {
            panes: BTreeMap::from([(
                "a".into(),
                PanePatch {
                    widget: Options::object([(
                        "sort",
                        Options::object([
                            ("column", "Amount".into()),
                            ("direction", "descending".into()),
                        ]),
                    )]),
                    ..Default::default()
                },
            )]),
            ..Default::default()
        },
        ..override_screen(None)
    });
    let config = resolve(&catalog(), &[screen], &user).unwrap();
    let settings = config.screen("Overview").unwrap().pane(A).unwrap();
    assert_eq!(
        settings
            .widget
            .get::<TableSettings>()
            .unwrap()
            .columns
            .value,
        vec!["Amount"]
    );
    let projected = table()
        .with_layout(settings.widget.get::<TableSettings>().unwrap())
        .unwrap();
    let mut rows = Rows::new(vec![0, 1]).unwrap();
    projected.sort(&mut rows, None).unwrap();
    assert_eq!(rows.ids(), &[1, 0]);
    assert_eq!(projected.sort_label(None).unwrap(), "Amount ↓");
    let mut disabled = settings.widget.get::<TableSettings>().unwrap().clone();
    disabled.sort_enabled.value = false;
    let mut projected = table().with_layout(&disabled).unwrap();
    assert!(projected.sort_choices().is_empty());
    projected.set_sorting_enabled(true).unwrap();
    assert_eq!(projected.sort_label(None).as_deref(), Some("Amount ↓"));
    disabled.sort_column.value = "Name".into();
    let mut projected = table().with_layout(&disabled).unwrap();
    assert_eq!(
        projected.set_sorting_enabled(true),
        Err("A sortable table requires a displayed default sort column")
    );
    assert!(projected.sort_choices().is_empty());
}
#[test]
fn unsupported_capabilities_and_invalid_names_are_errors() {
    for name in ["pane", "ScReEn", "empty", ""] {
        let mut screen = app();
        screen.name = name.to_string().into();
        assert!(resolve(&catalog(), &[screen], &Overrides::default()).is_err());
    }
    let mut screen = app();
    screen.settings.panes.insert(
        "b".into(),
        PanePatch {
            widget: Options::object([("filter", Options::object([("enable", true.into())]))]),
            ..Default::default()
        },
    );
    assert!(
        resolve(&catalog(), &[screen], &Overrides::default())
            .unwrap_err()
            .message
            .contains("Unsupported")
    );
    let user = Overrides {
        screens: vec![override_screen(None)],
        ..Default::default()
    };
    assert!(
        resolve(&catalog(), &[], &user)
            .unwrap_err()
            .message
            .contains("require a layout")
    );
    let mut screen = app();
    screen.customizable = false;
    assert!(resolve(&catalog(), &[screen], &user).is_err());
}

#[cfg(feature = "layout-config")]
mod files {
    use super::*;
    #[test]
    fn json5_options_comments_quotes_and_boolean_precedence_resolve() {
        let text = r#"// source text survives parsing
pane a {filter: {enable: true, location: 'pane'}, sort: {column: 'Amount', direction: 'descending', location: 'screen'},}
screen Overview {title: 'My \'overview\''}
screen 'My screen' {panes: {a: {columns: ['Amount', 'Name'],},},} [
  a /* inline */ b
  a             b
] (cols < 80 && rows >= 30) || cols < 40 [
  b
] cols < 80 [ a ]
"#;
        let document = parse("example.myr", text).unwrap();
        assert_eq!(document.text, text);
        assert_eq!(document.declarations.len(), 3);
        assert_eq!(
            &text[document.declarations[0].bytes.clone()],
            "pane a {filter: {enable: true, location: 'pane'}, sort: {column: 'Amount', direction: 'descending', location: 'screen'},}"
        );
        let config = document.resolve(&catalog(), &[app()]).unwrap();
        let overview = config.screen("Overview").unwrap();
        assert_eq!(overview.title().value, "My 'overview'");
        let pane = overview.pane(A).unwrap();
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_column
                .value,
            "Amount"
        );
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_placement()
                .scope,
            InputScope::Screen
        );
        let empty = parse("empty.myr", "pane a {}").unwrap();
        assert_eq!(empty.warnings.len(), 1);
        assert_eq!(empty.warnings[0].source.bytes, 7..9);
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_column
                .source
                .line,
            2
        );
        assert_eq!(
            &text[pane
                .widget
                .get::<TableSettings>()
                .unwrap()
                .sort_column
                .source
                .bytes
                .clone()],
            "'Amount'"
        );
        let screen = config.screen("My screen").unwrap();
        for (size, first) in [
            (Size::new(60, 40), B),
            (Size::new(60, 20), A),
            (Size::new(120, 40), A),
        ] {
            assert_eq!(
                screen
                    .layout()
                    .select(size)
                    .targets(Rect::new(0, 0, 120, 38))
                    .unwrap()[0]
                    .id,
                first
            );
        }
        assert_eq!(
            screen
                .pane(A)
                .unwrap()
                .widget
                .get::<TableSettings>()
                .unwrap()
                .columns
                .value,
            vec!["Amount", "Name"]
        );
    }
    #[test]
    fn malformed_files_fail_at_sources_without_fallback() {
        for text in [
            "pane a {border: true, border: false}",
            "pane a {title: 'unterminated}",
            "pane a {} /* unterminated",
            "pane a {border: tru}",
            "pane a {} pane a {}",
            "screen Foo [a] screen Foo [b]",
            "screen Foo [a] cols = 80 [b]",
            "screen Foo [a] cols < -1 [b]",
            "screen Foo [a] cols < 65536 [b]",
            "screen Foo [a] cols < 50 && [b]",
            "screen Foo [a] (cols < 50 [b]",
            "screen Foo [",
            "screen 'SCREEN' [a]",
            "pane 'pane' {}",
            "screen Foo {panes: []}",
            "screen Foo {surprise: true}",
            "app {}",
            "pane a {filter: {enable: true} input: 'reserved'}",
            "screen Foo [a, b]",
            "screen Foo ['a''b']",
            "'screen' Foo [a]",
            "screen ' Foo ' [a]",
        ] {
            let error = parse("broken.myr", text).unwrap_err();
            assert_eq!(error.source.name, "broken.myr", "{text}");
            assert!(error.source.line >= 1);
        }
        for text in [
            "pane a {filter: {enabel: true}}",
            "pane a {filter: null}",
            "pane a {columns: ['Name', 3]}",
            "screen New",
            "screen Overview []",
            "screen Foo [unknown]",
            "pane b {filter: {enable: true}}",
            "pane a {columns: ['Amount']}",
        ] {
            let document = parse("invalid.myr", text).unwrap();
            assert!(document.resolve(&catalog(), &[app()]).is_err(), "{text}");
        }
    }
    #[test]
    fn syntax_diagnostics_and_conflicting_settings_keep_exact_origins() {
        let text = "// first line\npane a { columns: ['Amount'] }\n";
        let document = parse("user.myr", text).unwrap();
        let error = document.resolve(&catalog(), &[app()]).unwrap_err();
        assert!(
            error
                .related
                .iter()
                .any(|s| s.name == "user.myr" && s.line == 2 && s.column == 19)
        );
        let error = parse("bad.myr", "\n\npane a { border: yes }").unwrap_err();
        assert_eq!((error.source.line, error.source.column), (3, 18));
    }
    #[test]
    fn nesting_and_size_are_bounded_and_unicode_ranges_are_bytes() {
        let too_deep = format!(
            "screen Foo [a] {}cols < 10{} [b]",
            "(".repeat(100),
            ")".repeat(100)
        );
        assert!(
            parse("deep.myr", &too_deep)
                .unwrap_err()
                .message
                .contains("nesting")
        );
        assert!(parse("large.myr", &" ".repeat(1024 * 1024 + 1)).is_err());
        let text = "pane a { title: 'écran' }\nscreen 'Résumé' [a]";
        let doc = parse("unicode.myr", text).unwrap();
        let config = doc.resolve(&catalog(), &[app()]).unwrap();
        let title = &config.screen("Résumé").unwrap().pane(A).unwrap().title;
        assert_eq!(&text[title.source.bytes.clone()], "'écran'");
        assert_eq!(title.source.column, 17);
    }
    #[test]
    fn json5_escaped_keys_are_decoded_before_duplicate_checks() {
        let doc = parse("keys.myr", r#"pane a { \u0074itle: 'Renamed' }"#).unwrap();
        assert_eq!(
            doc.resolve(&catalog(), &[app()])
                .unwrap()
                .screen("Overview")
                .unwrap()
                .pane(A)
                .unwrap()
                .title
                .value,
            "Renamed"
        );
        assert!(
            parse("keys.myr", r#"pane a { title: 'one', \u0074itle: 'two' }"#)
                .unwrap_err()
                .message
                .contains("Duplicate")
        );
    }
    #[test]
    fn application_and_user_documents_keep_four_layers_and_inherited_variants() {
        let application = parse("app.myr", r#"
pane a { filter: {enable: true, location: 'screen'}, columns: ['Amount','Name'], sort: {column: 'Amount', direction: 'ascending'} }
screen Overview { panes: {a: { title: 'application title', sort: {direction: 'descending'} }} } [a b] cols < 80 [b a]
"#).unwrap().application(&catalog()).unwrap();
        let user = parse(
            "user.myr",
            r#"
pane a { sort: {direction: 'ascending'} }
screen Overview { panes: {a: {title: 'user title'}} }
"#,
        )
        .unwrap();
        let config = application.resolve(&user.overrides).unwrap();
        let screen = config.screen("Overview").unwrap();
        let pane = screen.pane(A).unwrap();
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_column
                .value,
            "Amount"
        );
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_column
                .layer,
            Layer::ApplicationPane
        );
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_column
                .source
                .name,
            "app.myr"
        );
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_direction
                .value,
            Direction::Ascending
        );
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_direction
                .layer,
            Layer::UserPane
        );
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .sort_direction
                .source
                .name,
            "user.myr"
        );
        assert_eq!(pane.title.value, "user title");
        assert_eq!(pane.title.layer, Layer::UserScreen);
        assert_eq!(
            pane.widget.get::<TableSettings>().unwrap().columns.value,
            vec!["Amount", "Name"]
        );
        assert!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .filter_enabled
                .value
        );
        assert_eq!(
            pane.widget
                .get::<TableSettings>()
                .unwrap()
                .filter_location
                .value,
            InputScope::Screen
        );
        assert_eq!(screen.layout_source().name, "app.myr");
        assert_eq!(
            screen
                .layout()
                .select(Size::new(60, 20))
                .targets(Rect::new(0, 0, 60, 20))
                .unwrap()[0]
                .id,
            B
        );

        let original = application.resolve(&Overrides::default()).unwrap();
        assert_eq!(
            original
                .screen("Overview")
                .unwrap()
                .pane(A)
                .unwrap()
                .widget
                .get::<TableSettings>()
                .unwrap()
                .sort_direction
                .layer,
            Layer::ApplicationScreen
        );
        assert_eq!(
            original
                .screen("Overview")
                .unwrap()
                .pane(A)
                .unwrap()
                .widget
                .get::<TableSettings>()
                .unwrap()
                .sort_direction
                .value,
            Direction::Descending
        );
        let override_all = parse(
            "user.myr",
            "screen Overview {panes:{a:{columns:['Name'],sort:{column:'Name'}}}} [a]",
        )
        .unwrap();
        let final_config = application.resolve(&override_all.overrides).unwrap();
        let final_screen = final_config.screen("Overview").unwrap();
        assert_eq!(final_screen.layout().panes().len(), 1);
        assert_eq!(
            final_screen
                .pane(A)
                .unwrap()
                .widget
                .get::<TableSettings>()
                .unwrap()
                .columns
                .value,
            vec!["Name"]
        );
        assert_eq!(
            final_screen
                .pane(A)
                .unwrap()
                .widget
                .get::<TableSettings>()
                .unwrap()
                .sort_direction
                .value,
            Direction::Descending
        );
        assert_eq!(
            final_screen
                .pane(A)
                .unwrap()
                .widget
                .get::<TableSettings>()
                .unwrap()
                .sort_column
                .layer,
            Layer::UserScreen
        );
    }
    #[test]
    fn application_documents_cannot_invent_panes_or_inherit_missing_layouts() {
        for text in [
            "pane missing {}",
            "screen Overview {title:'missing layout'}",
        ] {
            assert!(
                parse("app.myr", text)
                    .unwrap()
                    .application(&catalog())
                    .is_err()
            );
        }
        let application = parse("app.myr", "screen Overview [a]")
            .unwrap()
            .application(&catalog())
            .unwrap();
        let user = parse("user.myr", "pane a {columns:['Amount']}").unwrap();
        let error = application.resolve(&user.overrides).unwrap_err();
        assert!(error.message.contains("ApplicationPane"));
        assert!(error.message.contains("UserPane"));
        assert!(error.related.iter().any(|source| source.name == "user.myr"));
    }
    #[test]
    fn loader_reads_explicit_files_and_never_changes_the_source() {
        use std::io::Write;
        let mut file = tempfile::NamedTempFile::new().unwrap();
        let text = "screen Custom [a]\n";
        file.write_all(text.as_bytes()).unwrap();
        let (_, config) = load(file.path(), &catalog(), &[app()]).unwrap();
        assert!(config.screen("Custom").is_some());
        assert_eq!(std::fs::read_to_string(file.path()).unwrap(), text);
        assert!(load(file.path().join("missing"), &catalog(), &[app()]).is_err());
    }
}

#[test]
fn reconfigured_focus_preserves_identity_and_recovers_when_a_pane_disappears() {
    use myr::focus::{Mode, Target};
    let a = Target::new(A, Kind::Rows);
    let b = Target::new(B, Kind::Display);
    let mut focus = Focus::new(vec![a, b], A).unwrap();
    focus.set_mode(Mode::Filter);
    focus.replace_targets(vec![b, a]).unwrap();
    assert_eq!(focus.context().pane, A);
    assert_eq!(focus.context().mode, Mode::Filter);
    assert!(focus.replace_targets(vec![b, b]).is_err());
    assert_eq!(focus.context().pane, A);
    assert!(focus.replace_targets(vec![]).is_err());
    focus.replace_targets(vec![b]).unwrap();
    assert_eq!(focus.context().pane, B);
    assert_eq!(focus.context().mode, Mode::Normal);
}

#[cfg(feature = "layout-config")]
mod reload {
    use super::*;
    use std::time::{Duration, Instant};
    fn next(watcher: &mut ConfigWatcher) -> Result<Reload, Error> {
        let until = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(update) = watcher.take_update() {
                return update;
            }
            assert!(Instant::now() < until, "No configuration update");
            std::thread::sleep(Duration::from_millis(10));
        }
    }
    #[test]
    fn watcher_handles_atomic_saves_invalid_edits_deletion_and_recreation() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("user.myr");
        std::fs::write(&path, "screen Overview {title:'First'}").unwrap();
        let application = ApplicationDefinition {
            settings: Default::default(),
            panes: catalog(),
            screens: vec![app()],
        };
        let mut watcher = ConfigWatcher::spawn(
            &path,
            application,
            WatchOptions {
                poll_interval: Some(Duration::from_millis(10)),
                debounce: Duration::from_millis(20),
                ..WatchOptions::default()
            },
        )
        .unwrap();
        let mut active = next(&mut watcher).unwrap().configuration;
        assert_eq!(active.screen("Overview").unwrap().title().value, "First");
        let replacement = directory.path().join("replacement");
        std::fs::write(&replacement, "screen Overview {title:'Second'} [b a]").unwrap();
        std::fs::rename(replacement, &path).unwrap();
        active = next(&mut watcher).unwrap().configuration;
        assert_eq!(active.screen("Overview").unwrap().title().value, "Second");
        std::fs::write(&path, "screen Overview [missing]").unwrap();
        let error = next(&mut watcher).unwrap_err();
        assert!(error.message.contains("missing"));
        assert_eq!(error.source.name, path.display().to_string());
        assert_eq!(active.screen("Overview").unwrap().title().value, "Second");
        std::fs::remove_file(&path).unwrap();
        assert!(next(&mut watcher).is_err());
        std::fs::write(&path, "screen Overview {title:'Recovered'}").unwrap();
        let recovered = next(&mut watcher).unwrap().configuration;
        assert_eq!(
            recovered.screen("Overview").unwrap().title().value,
            "Recovered"
        );
    }
    #[test]
    fn optional_user_file_can_appear_later_but_deletion_is_an_error() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("user.myr");
        let mut watcher = ConfigWatcher::spawn(
            &path,
            ApplicationDefinition {
                settings: Default::default(),
                panes: catalog(),
                screens: vec![app()],
            },
            WatchOptions {
                poll_interval: Some(Duration::from_millis(10)),
                debounce: Duration::from_millis(20),
                allow_initial_missing: true,
            },
        )
        .unwrap();
        assert!(next(&mut watcher).is_ok());
        std::fs::write(&path, "screen Overview {title:'Created'}").unwrap();
        assert_eq!(
            next(&mut watcher)
                .unwrap()
                .configuration
                .screen("Overview")
                .unwrap()
                .title()
                .value,
            "Created"
        );
        std::fs::remove_file(&path).unwrap();
        assert!(next(&mut watcher).is_err());
    }
    #[test]
    fn manual_only_mode_rereads_without_watching() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("user.myr");
        std::fs::write(&path, "").unwrap();
        let application = ApplicationDefinition {
            settings: Default::default(),
            panes: catalog(),
            screens: vec![app()],
        };
        let mut watcher = ConfigWatcher::spawn(
            &path,
            application,
            WatchOptions {
                poll_interval: None,
                ..Default::default()
            },
        )
        .unwrap();
        next(&mut watcher).unwrap();
        std::fs::write(&path, "screen Overview {title:'Manual'}").unwrap();
        assert!(watcher.take_update().is_none());
        assert!(watcher.request_reload());
        assert_eq!(
            next(&mut watcher)
                .unwrap()
                .configuration
                .screen("Overview")
                .unwrap()
                .title()
                .value,
            "Manual"
        );
    }
}

#[test]
#[cfg(feature = "layout-config")]
fn floating_panes_share_layered_settings_even_when_absent_from_the_grid() {
    let application = parse(
        "app.myr",
        "pane b {floating:{width:70,height:18}} screen main [a]",
    )
    .unwrap()
    .application(&catalog())
    .unwrap();
    let user = parse(
        "user.myr",
        "pane b {floating:{height:12}} screen main {panes:{b:{floating:{position:'bottom'}}}}",
    )
    .unwrap();
    let config = application.resolve(&user.overrides).unwrap();
    let settings = &config.screen("main").unwrap().pane(B).unwrap().floating;
    assert_eq!(settings.width.value, 70);
    assert_eq!(settings.width.layer, Layer::ApplicationPane);
    assert_eq!(settings.height.value, 12);
    assert_eq!(settings.height.layer, Layer::UserPane);
    assert_eq!(settings.position.layer, Layer::UserScreen);
    assert_eq!(
        settings.area(Rect::new(2, 3, 100, 40)),
        Rect::new(2, 31, 100, 12)
    );
    for text in [
        "pane b {floating:{height:0}}",
        "pane b {floating:{width:-1}}",
        "pane b {floating:{position:'side'}}",
    ] {
        assert!(
            parse("bad.myr", text)
                .and_then(|d| application.resolve(&d.overrides))
                .is_err(),
            "{text}"
        );
    }
}

#[test]
fn fixed_tracks_gutters_and_spans_have_stable_geometry() {
    let grid = GridSpec::rows(&[&["a", "a"], &["b", "empty"]])
        .with_columns(&[Track::Fixed(24), Track::Flex(1)])
        .with_rows(&[Track::Fixed(3), Track::Flex(1)])
        .with_gaps(2, 1);
    let config = resolve(
        &catalog(),
        &[ScreenSpec::new("sized", LayoutSpec::new(grid))],
        &Overrides::default(),
    )
    .unwrap();
    let layout = config.screen("sized").unwrap().layout();
    for (width, height) in [(101, 31), (80, 20)] {
        let targets = layout
            .select(Size::new(width, height))
            .targets(Rect::new(3, 2, width, height))
            .unwrap();
        assert_eq!(targets[0].area, Rect::new(3, 2, width, 3));
        assert_eq!(targets[1].area, Rect::new(3, 6, 24, height - 4));
    }
    assert!(matches!(
        layout
            .select(Size::new(25, 20))
            .targets(Rect::new(0, 0, 25, 20)),
        Err(ArrangeError::Grid {
            minimum: Size {
                width: 26,
                height: 4
            },
            ..
        })
    ));
    assert!(matches!(
        layout
            .select(Size::new(80, 6))
            .targets(Rect::new(0, 0, 80, 6)),
        Err(ArrangeError::Pane(TooSmall {
            pane: B,
            available: Size { height: 2, .. },
            ..
        }))
    ));
}

#[test]
fn weighted_tracks_distribute_remainders_and_fixed_only_tracks_leave_trailing_space() {
    let grid = GridSpec::rows(&[&["a", "a", "b"], &["a", "a", "empty"]])
        .with_columns(&[Track::Fixed(10), Track::Flex(1), Track::Flex(2)])
        .with_rows(&[Track::Fixed(3), Track::Flex(1)])
        .with_gaps(2, 1);
    let config = resolve(
        &catalog(),
        &[ScreenSpec::new("sized", LayoutSpec::new(grid))],
        &Overrides::default(),
    )
    .unwrap();
    let targets = config
        .screen("sized")
        .unwrap()
        .layout()
        .select(Size::new(102, 31))
        .targets(Rect::new(3, 2, 102, 31))
        .unwrap();
    assert_eq!(targets[0].area, Rect::new(3, 2, 41, 31));
    assert_eq!(targets[1].area, Rect::new(46, 2, 59, 3));
    let fixed = GridSpec::rows(&[&["a", "b"]])
        .with_columns(&[Track::Fixed(4), Track::Fixed(5)])
        .with_gaps(1, 0);
    let config = resolve(
        &catalog(),
        &[ScreenSpec::new("fixed", LayoutSpec::new(fixed))],
        &Overrides::default(),
    )
    .unwrap();
    let targets = config
        .screen("fixed")
        .unwrap()
        .layout()
        .select(Size::new(20, 10))
        .targets(Rect::new(0, 0, 20, 10))
        .unwrap();
    assert_eq!(targets[0].area, Rect::new(0, 0, 4, 10));
    assert_eq!(targets[1].area, Rect::new(5, 0, 5, 10));
}

#[test]
fn invalid_track_specs_are_rejected_even_in_inactive_variants() {
    for grid in [
        GridSpec::rows(&[&["a", "b"]]).with_columns(&[Track::Flex(1)]),
        GridSpec::rows(&[&["a", "b"]]).with_columns(&[Track::Fixed(0), Track::Flex(1)]),
        GridSpec::rows(&[&["a", "b"]]).with_columns(&[Track::Flex(0), Track::Flex(1)]),
        GridSpec::rows(&[&["a", "b"]]).with_columns(&[Track::Fixed(u16::MAX), Track::Fixed(1)]),
        GridSpec::rows(&[&["a", "b", "empty"]]).with_gaps(u16::MAX, 0),
    ] {
        let mut screen = app();
        screen.layout.variants[0].1 = grid.into();
        assert!(resolve(&catalog(), &[screen], &Overrides::default()).is_err());
    }
}
