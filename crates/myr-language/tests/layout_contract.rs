use myr_language::parse;
use myr_layout::*;

fn catalog() -> PaneCatalog {
    PaneCatalog::new(
        ["records", "notes"]
            .into_iter()
            .map(|name| PaneSpec {
                name: name.to_owned().into(),
                minimum: Size::new(1, 1),
                widget: Options::object([("custom", Options::object([("enabled", true.into())]))]),
                defaults: PanePatch::default(),
            })
            .collect(),
    )
    .unwrap()
}

#[test]
fn rust_and_language_feed_the_same_layout_contract() {
    let document = parse("app.myr", "screen home [records records\nnotes notes]").unwrap();
    let from_file =
        ApplicationDefinition::from_declarations(&catalog(), &document.overrides).unwrap();
    let from_rust = ApplicationDefinition {
        settings: Default::default(),
        panes: catalog(),
        screens: vec![ScreenSpec::new(
            "home",
            LayoutSpec::new(GridSpec::rows(&[
                &["records", "records"],
                &["notes", "notes"],
            ])),
        )],
    };
    for app in [from_file, from_rust] {
        let resolved = app.resolve(&Overrides::default()).unwrap();
        let screen = resolved.screen("home").unwrap();
        let grid = screen.layout().default_grid();
        assert_eq!((grid.columns(), grid.rows()), (2, 2));
        let regions = grid.regions();
        assert_eq!(
            (
                regions[0].pane.as_str(),
                regions[0].x,
                regions[0].y,
                regions[0].width,
                regions[0].height
            ),
            ("records", 0, 0, 2, 1)
        );
        assert_eq!(
            (regions[1].pane.as_str(), regions[1].y, regions[1].width),
            ("notes", 1, 2)
        );
    }
}

#[test]
fn layering_preserves_custom_json5_values_sources_and_inherited_variants() {
    let document = parse(
        "app.myr",
        r#"
        pane records { custom: { enabled: true, count: 0x2A, special: Infinity, missing: null } }
        screen home { panes: { records: { custom: { enabled: false } } } }
        [records notes]
        cols < 80 [records
notes]
    "#,
    )
    .unwrap();
    let app = ApplicationDefinition::from_declarations(&catalog(), &document.overrides).unwrap();
    let user = parse(
        "user.myr",
        "pane records {custom:{enabled:true}} screen home {title:'Mine'}",
    )
    .unwrap();
    let resolved = app.resolve(&user.overrides).unwrap();
    let screen = resolved.screen("home").unwrap();
    assert_eq!(screen.title().value, "Mine");
    assert_eq!(screen.layout().variants().len(), 1);
    let pane = screen.pane("records").unwrap();
    let enabled = pane
        .widget
        .path(&["custom", "enabled"])
        .unwrap()
        .boolean()
        .unwrap();
    assert!(enabled.value);
    assert_eq!(enabled.layer, Layer::UserPane);
    assert_eq!(enabled.source.name, "user.myr");
    assert_eq!(
        pane.widget.path(&["custom", "count"]).unwrap().value,
        Value::Number("0x2A".into())
    );
    assert_eq!(
        pane.widget.path(&["custom", "missing"]).unwrap().value,
        Value::Null
    );
    let replacement = parse("user.myr", "screen home [notes records]").unwrap();
    assert!(
        app.resolve(&replacement.overrides)
            .unwrap()
            .screen("home")
            .unwrap()
            .layout()
            .variants()
            .is_empty()
    );
}

#[test]
fn omitted_widget_options_preserve_non_object_roots() {
    let app = parse(
        "app.myr",
        "screen home {panes:{records:{border:false}}} [records]",
    )
    .unwrap();
    let user = parse(
        "user.myr",
        "pane records {title:'Mine'} screen home {panes:{records:{focusable:false}}}",
    )
    .unwrap();
    for (widget, expected) in [
        (Options::from(false), "false"),
        (Options::array([true.into()]), "[true]"),
        (Options::new(Value::Null), "null"),
    ] {
        let mut pane = catalog().get("records").unwrap().clone();
        pane.widget = widget.at(Source::rust("widget defaults"));
        let panes = PaneCatalog::new(vec![pane]).unwrap();
        let definition = ApplicationDefinition::from_declarations(&panes, &app.overrides).unwrap();
        let config = definition.resolve(&user.overrides).unwrap();
        let records = config.screen("home").unwrap().pane("records").unwrap();
        assert_eq!(records.widget.to_json5(), expected);
        assert_eq!(records.widget.source, Source::rust("widget defaults"));
        assert_eq!(records.widget.layer, Layer::ApplicationPane);
        assert_eq!(records.title.value, "Mine");
        assert!(!records.border.value);
        assert!(!records.focusable.value);
    }
}

#[test]
fn pane_declarations_inherit_widget_defaults_until_replaced() {
    let mut pane = catalog().get("records").unwrap().clone();
    pane.defaults.widget = Options::new(Value::Null);
    let panes = PaneCatalog::new(vec![pane]).unwrap();
    let app = parse(
        "app.myr",
        "pane records {title:'Rows'} screen home [records]",
    )
    .unwrap();
    let definition = ApplicationDefinition::from_declarations(&panes, &app.overrides).unwrap();
    let config = definition.resolve(&Overrides::default()).unwrap();
    let records = config.screen("home").unwrap().pane("records").unwrap();
    assert_eq!(records.title.value, "Rows");
    assert_eq!(records.widget.value, Value::Null);

    let user = parse(
        "user.myr",
        "pane records {custom:true} screen home {panes:{records:{custom:{}}}}",
    )
    .unwrap();
    let config = definition.resolve(&user.overrides).unwrap();
    let records = config.screen("home").unwrap().pane("records").unwrap();
    let custom = records.widget.get("custom").unwrap();
    assert!(custom.fields().unwrap().is_empty());
    assert_eq!(custom.layer, Layer::UserScreen);
}

#[test]
fn unknown_screen_pane_reports_the_declaring_layer() {
    let invalid = "screen home {panes:{missing:{border:false}}}";
    let valid = "screen home {title:'Mine'}";
    for (app, user, source) in [(invalid, valid, "app.myr"), (valid, invalid, "user.myr")] {
        let app = parse("app.myr", &format!("{app} [records]")).unwrap();
        let user = parse("user.myr", user).unwrap();
        let definition =
            ApplicationDefinition::from_declarations(&catalog(), &app.overrides).unwrap();
        let error = definition.resolve(&user.overrides).unwrap_err();
        assert!(error.message.contains("Unknown pane override \"missing\""));
        assert_eq!(error.source.name, source);
        assert_eq!(&invalid[error.source.bytes], "home");
    }
}

#[test]
fn shared_validation_rejects_invalid_layouts_without_terminal_types() {
    for source in [
        "screen home [missing]",
        "screen home [records notes\nrecords records]",
        "screen home [records notes\nrecords]",
    ] {
        let document = parse("invalid.myr", source).unwrap();
        let app =
            ApplicationDefinition::from_declarations(&catalog(), &document.overrides).unwrap();
        assert!(app.resolve(&Overrides::default()).is_err(), "{source}");
    }
}

#[test]
fn repeated_names_define_spans_and_newlines_define_rows() {
    let document = parse("app.myr", "screen home [records records notes]").unwrap();
    let app = ApplicationDefinition::from_declarations(&catalog(), &document.overrides).unwrap();
    let config = app.resolve(&Overrides::default()).unwrap();
    let grid = config.screen("home").unwrap().layout().default_grid();
    assert_eq!((grid.columns(), grid.rows()), (3, 1));
    assert_eq!((grid.regions()[0].x, grid.regions()[0].width), (0, 2));
    assert_eq!((grid.regions()[1].x, grid.regions()[1].width), (2, 1));
}

#[test]
fn grid_settings_are_rejected_without_restricting_widget_json5() {
    for value in ["{}", "{rows:[3,'1fr']}", "{columnGap:1}", "{rowGap:0}"] {
        let text = format!("screen home [\n  {value}\n  records notes\n]");
        let error = parse("grid.myr", &text).unwrap_err();
        assert_eq!(error.source.line, 2);
        assert!(error.message.contains("not settings blocks"));
        assert!(myr_language::format("grid.myr", &text).is_err());
    }
    let document = parse(
        "widget.myr",
        "pane notes {custom:{rows:[3,'1fr'],columnGap:1}} screen home [notes]",
    )
    .unwrap();
    let app = ApplicationDefinition::from_declarations(&catalog(), &document.overrides).unwrap();
    let config = app.resolve(&Overrides::default()).unwrap();
    assert_eq!(
        config
            .screen("home")
            .unwrap()
            .pane("notes")
            .unwrap()
            .widget
            .path(&["custom", "columnGap"])
            .unwrap()
            .value,
        Value::Number("1".into())
    );
}

#[test]
fn nested_grids_are_rejected_but_group_is_an_ordinary_pane_name() {
    for source in [
        "screen home [[records]]",
        "screen home [work group work [records]]",
        "screen home [records] cols < 80 [group work [notes]]",
    ] {
        assert!(parse("invalid.myr", source).is_err(), "{source}");
        assert!(myr_language::format("invalid.myr", source).is_err());
    }
    let document = parse("app.myr", "pane group {} screen home [group group]").unwrap();
    assert_eq!(
        document.overrides.screens[0]
            .layout
            .as_ref()
            .unwrap()
            .default
            .value
            .cells[0]
            .len(),
        2
    );
}

#[test]
fn overlay_without_widget_fields_preserves_the_base_value() {
    let mut base = PanePatch {
        widget: Options::from(false),
        ..Default::default()
    };
    let app = parse("app.myr", "pane records { border: false }").unwrap();
    base.overlay(&app.overrides.panes["records"].value);
    assert_eq!(base.widget.to_json5(), "false");
    assert!(!base.border.as_ref().unwrap().value);
    base.overlay(&PanePatch {
        widget: Options::object([("value", true.into())]),
        ..Default::default()
    });
    assert_eq!(
        base.widget.path(&["value"]).unwrap().value,
        Value::Bool(true)
    );
}
