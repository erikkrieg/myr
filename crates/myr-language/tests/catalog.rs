use myr_language::{
    catalog::{Catalog, Kind, Setting},
    parse,
};
use myr_layout::*;
fn catalog() -> Catalog {
    let app = ApplicationDefinition {
        settings: Default::default(),
        panes: PaneCatalog::new(vec![PaneSpec {
            name: "records".to_owned().into(),
            minimum: Size::new(10, 3),
            widget: Options::object([(
                "custom",
                Options::object([("mode", "cards".into()), ("enabled", true.into())]),
            )]),
            defaults: PanePatch::default(),
        }])
        .unwrap(),
        screens: vec![ScreenSpec::new(
            "home",
            LayoutSpec::new(GridSpec::rows(&[&["records"]])),
        )],
    };
    let mut catalog = Catalog::new("Synthetic", &app);
    catalog.panes[0].settings = vec![
        Setting {
            path: vec!["custom".into(), "mode".into()],
            description: "Presentation mode".into(),
            kind: Some(Kind::String),
            choices: vec!["cards".into(), "list".into()],
        },
        Setting {
            path: vec!["custom".into(), "enabled".into()],
            description: "Enabled".into(),
            kind: Some(Kind::Boolean),
            choices: vec![],
        },
    ];
    catalog
}
#[test]
fn catalog_round_trip_preserves_inheritance_and_arbitrary_json5() {
    let catalog = catalog();
    let decoded: Catalog = serde_json::from_str(&catalog.to_json().unwrap()).unwrap();
    decoded.validate().unwrap();
    let document = parse(
        "user.myr",
        "pane records {custom:{mode:'list'}, extra:{number:Infinity}} screen home {title:'Mine'}",
    )
    .unwrap();
    let config = decoded.resolve(&document).unwrap();
    assert_eq!(config.screen("home").unwrap().title().value, "Mine");
    let explanation = decoded
        .explain(
            &document,
            "home",
            "records",
            &["custom".into(), "mode".into()],
        )
        .unwrap();
    assert_eq!(explanation.value, "\"list\"");
    assert_eq!(explanation.layer, Layer::UserPane);
    assert_eq!(explanation.source.name, "user.myr");
    assert_eq!(
        explanation.description.as_deref(),
        Some("Presentation mode")
    );
    let original = parse("user.myr", "").unwrap();
    assert_eq!(
        decoded
            .explain(
                &original,
                "home",
                "records",
                &["custom".into(), "mode".into()]
            )
            .unwrap()
            .layer,
        Layer::ApplicationPane
    );
}
#[test]
fn catalog_rejects_declared_constraints_and_structural_errors() {
    let catalog = catalog();
    for input in [
        "pane records {custom:{mode:'other'}}",
        "pane records {custom:{enabled:'yes'}}",
        "pane records {custom:false}",
        "screen home [unknown]",
    ] {
        assert!(
            catalog.resolve(&parse("user.myr", input).unwrap()).is_err(),
            "{input}"
        );
    }
    let mut bad = catalog.clone();
    bad.version += 1;
    assert!(bad.validate().unwrap_err().message.contains("version"));
    bad = catalog.clone();
    bad.panes.push(catalog.panes[0].clone());
    assert!(bad.validate().is_err());
}

#[test]
fn app_catalog_metadata_validates_and_explains_effective_values() {
    let mut catalog = catalog();
    catalog.app = Options::object([
        ("startScreen", "home".into()),
        (
            "appearance",
            Options::object([("density", "compact".into())]),
        ),
    ]);
    catalog.app_settings = vec![Setting {
        path: vec!["appearance".into(), "density".into()],
        description: "Preferred density".into(),
        kind: Some(Kind::String),
        choices: vec!["compact".into(), "relaxed".into()],
    }];
    let catalog: Catalog = serde_json::from_str(&catalog.to_json().unwrap()).unwrap();
    let input = parse(
        "user.myr",
        "app {appearance:{density:'relaxed'}, extra:[Infinity,0x10]}",
    )
    .unwrap();
    let value = catalog
        .explain_app(&input, &["appearance".into(), "density".into()])
        .unwrap();
    assert_eq!(value.value, "\"relaxed\"");
    assert_eq!(value.layer, Layer::User);
    assert_eq!(value.description.as_deref(), Some("Preferred density"));
    let start = catalog
        .explain_app(&input, &["startScreen".into()])
        .unwrap();
    assert_eq!(start.layer, Layer::Application);
    assert!(start.description.unwrap().contains("startup"));
    for source in [
        "app {appearance:{density:false}}",
        "app {appearance:{density:'unknown'}}",
        "app {startScreen:'missing'}",
    ] {
        assert!(
            catalog
                .resolve(&parse("user.myr", source).unwrap())
                .is_err(),
            "{source}"
        );
    }
    let mut bad = catalog.clone();
    bad.app_settings.push(bad.app_settings[0].clone());
    assert!(bad.validate().unwrap_err().message.contains("duplicate"));
    bad.app_settings = vec![Setting {
        path: vec!["startScreen".into()],
        description: String::new(),
        kind: Some(Kind::Boolean),
        choices: vec![],
    }];
    assert!(
        bad.validate()
            .unwrap_err()
            .message
            .contains("framework setting")
    );
}

#[test]
fn floating_catalog_round_trip_retains_presentation_and_rejects_older_versions() {
    let mut catalog = catalog();
    let mut notes = catalog.panes[0].clone();
    notes.definition.name = "notes".to_owned().into();
    catalog.panes.push(notes);
    catalog.screens[0] = catalog.screens[0].clone().with_floating(&["notes"]);
    let decoded: Catalog = serde_json::from_str(&catalog.to_json().unwrap()).unwrap();
    let config = decoded.resolve(&parse("user.myr", "").unwrap()).unwrap();
    assert_eq!(
        config.screen("home").unwrap().floating().value,
        vec!["notes"]
    );
    assert!(
        decoded
            .resolve(&parse("user.myr", "screen home {floating:['records']}").unwrap())
            .is_err()
    );
    let mut older = decoded;
    older.version = 3;
    assert!(older.validate().unwrap_err().message.contains("version"));
}

#[test]
fn nested_catalogs_are_complete_versioned_and_old_flat_catalogs_still_work() {
    use myr_layout::{GridSpec, GroupSpec, LayoutSpec};
    let source = "screen home [records]";
    let panes = myr_layout::PaneCatalog::new(vec![myr_layout::PaneSpec {
        name: "records".to_owned().into(),
        minimum: myr_layout::Size::new(1, 1),
        widget: Default::default(),
        defaults: Default::default(),
    }])
    .unwrap();
    let doc = myr_language::parse("app.myr", source).unwrap();
    let mut app =
        myr_layout::ApplicationDefinition::from_declarations(&panes, &doc.overrides).unwrap();
    let mut flat = myr_language::catalog::Catalog::new("flat", &app);
    flat.version = 4;
    flat.to_json().unwrap();
    app.screens[0].layout = LayoutSpec::new(GridSpec::rows(&[&["work"]]).with_group(
        GroupSpec::new("work", LayoutSpec::new(GridSpec::rows(&[&["records"]]))),
    ));
    let mut nested = myr_language::catalog::Catalog::new("nested", &app);
    assert_eq!(nested.version, 5);
    let json = nested.to_json().unwrap();
    let decoded: myr_language::catalog::Catalog = serde_json::from_str(&json).unwrap();
    let user = myr_language::parse("user.myr", "screen home {title:'Mine'}").unwrap();
    let config = decoded.resolve(&user).unwrap();
    assert_eq!(
        config.screen("home").unwrap().layout().panes()[0].value,
        "records"
    );
    assert!(decoded.screens[0].layout.is_nested());
    nested.version = 4;
    assert!(nested.to_json().unwrap_err().message.contains("version 5"));
}
