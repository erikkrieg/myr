use myr_language::{format, parse};
use myr_layout::*;
fn panes() -> PaneCatalog {
    PaneCatalog::new(
        ["records", "notes", "help"]
            .into_iter()
            .map(|name| PaneSpec {
                name: name.to_owned().into(),
                minimum: Size::new(1, 1),
                widget: Options::default(),
                defaults: PanePatch::default(),
            })
            .collect(),
    )
    .unwrap()
}
fn app() -> ApplicationDefinition {
    ApplicationDefinition::from_declarations(
        &panes(),
        &parse(
            "app.myr",
            "screen home {floating:['notes']} [records] screen other [records notes]",
        )
        .unwrap()
        .overrides,
    )
    .unwrap()
}
#[test]
fn floating_rust_and_text_declarations_resolve_the_same_screen_membership() {
    let rust = ApplicationDefinition::new(
        panes(),
        vec![
            ScreenSpec::new("home", LayoutSpec::new(GridSpec::rows(&[&["records"]])))
                .with_floating(&["notes"]),
        ],
    )
    .resolve(&Overrides::default())
    .unwrap();
    let text = app().resolve(&Overrides::default()).unwrap();
    assert_eq!(
        rust.screen("home").unwrap().floating().value,
        text.screen("home").unwrap().floating().value
    );
    assert_eq!(
        text.screen("home").unwrap().floating().layer,
        Layer::ApplicationScreen
    );
    assert!(text.screen("other").unwrap().floating().value.is_empty());
}
#[test]
fn floating_screen_overrides_inherit_replace_and_clear_without_replacing_grids() {
    for (source, expected) in [
        ("screen home {title:'Renamed'}", vec!["notes"]),
        ("screen home {floating:['help']}", vec!["help"]),
        ("screen home {floating:[]}", vec![]),
        ("screen home [records]", vec!["notes"]),
    ] {
        let config = app()
            .resolve(&parse("user.myr", source).unwrap().overrides)
            .unwrap();
        let screen = config.screen("home").unwrap();
        assert_eq!(screen.floating().value, expected);
        assert_eq!(screen.layout().default_grid().regions()[0].pane, "records");
        if source.contains("floating") {
            assert_eq!(screen.floating().layer, Layer::UserScreen);
        }
    }
    let config = app()
        .resolve(
            &parse("user.myr", "screen home {floating:[]} [records notes]")
                .unwrap()
                .overrides,
        )
        .unwrap();
    assert_eq!(
        config
            .screen("home")
            .unwrap()
            .layout()
            .default_grid()
            .regions()
            .len(),
        2
    );
}
#[test]
fn floating_validation_reports_unknown_duplicate_and_conflicting_names_at_the_source() {
    for (source, message, token, related) in [
        (
            "screen home {floating:['missing']}",
            "Unknown floating pane",
            "'missing'",
            false,
        ),
        (
            "screen home {floating:['notes','notes']}",
            "Duplicate floating pane",
            "'notes'",
            true,
        ),
        (
            "screen home {floating:['records']}",
            "both grid and floating",
            "'records'",
            true,
        ),
        (
            "screen home [records] cols < 80 [notes]",
            "both grid and floating",
            "'notes'",
            true,
        ),
    ] {
        let error = app()
            .resolve(&parse("user.myr", source).unwrap().overrides)
            .unwrap_err();
        assert!(error.message.contains(message), "{error}");
        let contents = if error.source.name == "app.myr" {
            "screen home {floating:['notes']} [records] screen other [records notes]"
        } else {
            source
        };
        assert_eq!(&contents[error.source.bytes.clone()], token);
        assert_eq!(!error.related.is_empty(), related);
    }
    for source in [
        "screen home {floating:'notes'}",
        "screen home {floating:[42]}",
    ] {
        assert!(parse("bad.myr", source).is_err());
    }
}
#[test]
fn floating_formatting_preserves_comments_and_effective_values() {
    let source =
        "screen home { // optional tools\nfloating:['notes', /* retained */ 'help'],} [records]";
    let formatted = format("user.myr", source).unwrap();
    assert!(formatted.contains("optional tools") && formatted.contains("retained"));
    assert_eq!(format("user.myr", &formatted).unwrap(), formatted);
    let config = app()
        .resolve(&parse("user.myr", &formatted).unwrap().overrides)
        .unwrap();
    assert_eq!(
        config.screen("home").unwrap().floating().value,
        vec!["notes", "help"]
    );
}
