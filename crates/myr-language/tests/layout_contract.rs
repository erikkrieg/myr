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
fn sized_grids_match_rust_inherit_and_replace_as_a_unit() {
    let text = "screen home [ { columns:[24, '2fr'], rows:[3, '1fr'], columnGap:2, rowGap:1 }\nrecords records\nnotes empty\n] cols < 80 [{rows:[3, '1fr']} records\nnotes]";
    let document = parse("app.myr", text).unwrap();
    let app = ApplicationDefinition::from_declarations(&catalog(), &document.overrides).unwrap();
    let rust = LayoutSpec::new(
        GridSpec::rows(&[&["records", "records"], &["notes", "empty"]])
            .with_columns(&[Track::Fixed(24), Track::Flex(2)])
            .with_rows(&[Track::Fixed(3), Track::Flex(1)])
            .with_gaps(2, 1),
    );
    let from_rust = Layout::validate(&rust, &catalog()).unwrap();
    let user = parse("user.myr", "screen home {title:'Mine'}").unwrap();
    let resolved = app.resolve(&user.overrides).unwrap();
    let layout = resolved.screen("home").unwrap().layout();
    let grid = layout.default_grid();
    assert_eq!(
        grid.column_tracks(),
        from_rust.default_grid().column_tracks()
    );
    assert_eq!(grid.row_tracks(), &[Track::Fixed(3), Track::Flex(1)]);
    assert_eq!((grid.column_gap(), grid.row_gap()), (2, 1));
    assert_eq!(layout.variants()[0].1.column_tracks(), &[Track::Flex(1)]);
    assert_eq!(layout.variants()[0].1.row_gap(), 0);
    let replacement = parse("user.myr", "screen home [notes records]").unwrap();
    let resolved = app.resolve(&replacement.overrides).unwrap();
    let layout = resolved.screen("home").unwrap().layout();
    assert!(layout.variants().is_empty());
    assert_eq!(layout.default_grid().column_gap(), 0);
    let snapshot = myr_language::catalog::Catalog::new("sized", &app);
    let decoded: myr_language::catalog::Catalog =
        serde_json::from_str(&snapshot.to_json().unwrap()).unwrap();
    assert_eq!(decoded.version, myr_language::catalog::VERSION);
    assert_eq!(
        decoded
            .application()
            .unwrap()
            .resolve(&Overrides::default())
            .unwrap()
            .screen("home")
            .unwrap()
            .layout()
            .default_grid()
            .column_tracks(),
        &[Track::Fixed(24), Track::Flex(2)]
    );
}

#[test]
fn sizing_errors_point_to_the_invalid_value_without_a_catalog() {
    for (options, token) in [
        ("columns: ['0fr', 24]", "'0fr'"),
        ("columns: [0, '1fr']", "0"),
        ("columns: ['1.5fr', 24]", "'1.5fr'"),
        ("columns: [true, 24]", "true"),
        ("columns: [1.5, 24]", "1.5"),
        ("columns: [-1, 24]", "-1"),
        ("columns: [65536, 24]", "65536"),
        ("columnGap: -1", "-1"),
        ("unknown: 1", "1"),
        ("columns: ['1fr']", "['1fr']"),
        ("rows: []", "[]"),
    ] {
        let text = format!("screen home [\n  {{{options}}}\n  records notes\n]");
        let error = parse("sized.myr", &text).unwrap_err();
        assert_eq!(error.source.line, 2, "{options}: {error}");
        assert_eq!(&text[error.source.bytes], token, "{options}");
    }
}
