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
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.json");
    std::fs::write(&path, catalog.to_json().unwrap()).unwrap();
    let decoded = Catalog::read(&path).unwrap();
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
fn catalog_export_obeys_the_reader_byte_limit_before_writing() {
    const LIMIT: usize = 4 * 1024 * 1024;
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("app.json");
    let mut catalog = catalog();
    catalog.panes[0].description = "🦀\n".into();
    let padding = LIMIT - 1 - catalog.to_json().unwrap().len();
    catalog.panes[0].description.push_str(&"x".repeat(padding));
    for size in [LIMIT - 1, LIMIT] {
        let json = catalog.to_json().unwrap();
        assert_eq!(json.len(), size);
        assert!(json.ends_with('\n'));
        std::fs::write(&path, json).unwrap();
        let decoded = Catalog::read(&path).unwrap();
        assert!(decoded.panes[0].description == catalog.panes[0].description);
        catalog.panes[0].description.push('x');
    }

    let rejected = dir.path().join("rejected.json");
    let export = |destination: &std::path::Path| -> Result<(), Box<dyn std::error::Error>> {
        std::fs::write(destination, catalog.to_json()?)?;
        Ok(())
    };
    assert!(export(&rejected).unwrap_err().to_string().contains("4 MiB"));
    assert!(!rejected.exists());
    let previous = std::fs::read(&path).unwrap();
    assert!(export(&path).is_err());
    assert_eq!(std::fs::read(&path).unwrap(), previous);
    let oversized = serde_json::to_string_pretty(&catalog).unwrap() + "\n";
    assert_eq!(oversized.len(), LIMIT + 1);
    std::fs::write(&rejected, oversized).unwrap();
    assert!(
        Catalog::read(&rejected)
            .unwrap_err()
            .message
            .contains("4 MiB")
    );
}

#[test]
fn resolved_explanations_reuse_the_validated_palette_snapshot() {
    let catalog = catalog();
    let directory = tempfile::tempdir().unwrap();
    let palette = directory.path().join("selected.json5");
    let document = parse(
        &directory.path().join("user.myr").display().to_string(),
        "app {theme:'custom',themes:{custom:{file:'selected.json5'}}}
         pane records {custom:{enabled:false}}
         screen reader {panes:{records:{custom:{enabled:true}}}} [records]",
    )
    .unwrap();
    let mut dependency = None;
    let result = catalog.resolve_tracking(&document, |path| dependency = Some(path.to_owned()));
    assert!(result.is_err());
    assert_eq!(dependency.as_ref(), Some(&palette));
    std::fs::write(&palette, "{base:'paper'}").unwrap();
    let config = catalog.resolve(&document).unwrap();
    std::fs::write(&palette, "{").unwrap();
    let path = ["custom".into(), "enabled".into()];
    for (screen, value, layer) in [
        ("home", "false", Layer::UserPane),
        ("reader", "true", Layer::UserScreen),
    ] {
        let setting = catalog
            .explain_in(&config, screen, "records", &path)
            .unwrap();
        assert_eq!(setting.value, value);
        assert_eq!(setting.layer, layer);
        assert_eq!(&document.text[setting.source.bytes], value);
        assert_eq!(setting.description.as_deref(), Some("Enabled"));
    }
    let theme = catalog.explain_app_in(&config, &["theme".into()]).unwrap();
    assert_eq!(theme.value, "\"custom\"");
    assert!(catalog.resolve(&document).is_err());
}

#[test]
fn explicit_preferences_choose_the_tracked_palette_without_changing_the_catalog() {
    let mut catalog = catalog();
    let directory = tempfile::tempdir().unwrap();
    let path = directory.path().join("app.myr");
    catalog.app = myr_language::parse_options(
        path.to_str().unwrap(),
        "{theme:'dusk', themes:{dusk:{file:'missing.json5'}}}",
    )
    .unwrap();
    let original = catalog.to_json().unwrap();
    let shared = parse("preferences.myr", "app {theme:'paper'}").unwrap();
    let preferences = Preferences::from_overrides(&shared.overrides).unwrap();
    let empty = parse("user.myr", "").unwrap();
    let config = catalog
        .resolve_tracking_with_preferences(&empty, &preferences, |_| {
            panic!("A built-in selection must not track the inherited palette")
        })
        .unwrap();
    assert_eq!(config.app().theme.name.layer, Layer::Preferences);
    let user = parse("user.myr", "app {theme:'dusk'}").unwrap();
    let mut tracked = None;
    assert!(
        catalog
            .resolve_tracking_with_preferences(&user, &preferences, |path| {
                tracked = Some(path.to_owned());
            })
            .is_err()
    );
    assert_eq!(tracked.unwrap(), directory.path().join("missing.json5"));
    assert_eq!(catalog.to_json().unwrap(), original);
    assert!(catalog.resolve(&empty).is_err());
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
fn integer_bounds_are_exact_across_catalog_round_trips() {
    let mut catalog = catalog();
    let integer = |min, max| Setting::new("count", Kind::Integer { min, max }, "Row count");
    catalog.app_settings = vec![
        integer(9_007_199_254_740_993, u64::MAX.into()),
        Setting::new("ratio", Kind::Number, "Scale"),
    ];
    catalog.panes[0].settings.push(integer(i64::MIN.into(), -1));
    let catalog: Catalog = serde_json::from_str(&catalog.to_json().unwrap()).unwrap();
    let valid = parse(
        "user.myr",
        "app { count: +9007199254740993, ratio: Infinity }
         pane records { count: -0x8000000000000000 }",
    )
    .unwrap();
    catalog.resolve(&valid).unwrap();
    let max = parse("user.myr", "app {count: 0xFFFFFFFFFFFFFFFF}").unwrap();
    catalog.resolve(&max).unwrap();
    for value in [
        "9007199254740992",
        "18446744073709551616",
        "9007199254740993.0",
        "1e16",
        "NaN",
        "-Infinity",
        "'9007199254740993'",
        "false",
        "null",
    ] {
        let text = format!("app {{count: {value}}}");
        let error = catalog
            .resolve(&parse("user.myr", &text).unwrap())
            .unwrap_err();
        assert!(error.message.contains("9007199254740993"), "{error}");
        assert_eq!(&text[error.source.bytes], value);
    }
}

#[test]
fn invalid_integer_declarations_fail_even_for_absent_values() {
    let mut catalog = catalog();
    for (min, max) in [
        (2, 1),
        (i128::from(i64::MIN) - 1, 0),
        (0, i128::from(u64::MAX) + 1),
    ] {
        catalog.app_settings = vec![Setting::new("rows", Kind::Integer { min, max }, "Rows")];
        assert!(
            catalog
                .to_json()
                .unwrap_err()
                .message
                .contains("Invalid integer range")
        );
    }
    for invalid in [
        r#"{"integer":{"min":1,"max":2,"step":1}}"#,
        r#"{"integer":{"min":1.5,"max":2}}"#,
        r#"{"integer":{"max":2}}"#,
    ] {
        assert!(serde_json::from_str::<Kind>(invalid).is_err());
    }
}

#[test]
fn catalog_explains_inherited_and_overridden_float_tints() {
    let catalog = catalog();
    let path = ["floating".to_owned(), "overlay".to_owned()];
    for (source, layer, expected) in [
        (
            "app {floatingOverlay:'#24184880'}",
            Layer::User,
            "\"#24184880\"",
        ),
        (
            "app {floatingOverlay:true} pane records {floating:{overlay:'#213548'}}",
            Layer::UserPane,
            "\"#213548\"",
        ),
    ] {
        let doc = parse("user.myr", source).unwrap();
        let overlay = catalog.explain(&doc, "home", "records", &path).unwrap();
        assert_eq!(overlay.value, expected);
        assert_eq!(overlay.layer, layer);
        assert!(overlay.description.unwrap().contains("#RRGGBBAA"));
    }
}

#[test]
fn empty_app_path_tracks_the_last_nonempty_settings_object() {
    let mut catalog = catalog();
    let empty = parse("user.myr", "app {}").unwrap();
    let root = catalog.explain_app(&empty, &[]).unwrap();
    assert_eq!(root.layer, Layer::Framework);

    catalog.app = Options::object([("banner", "Welcome".into())]).at(Source::rust("defaults"));
    let root = catalog.explain_app(&empty, &[]).unwrap();
    assert_eq!(root.layer, Layer::Application);
    assert_eq!(root.source, Source::rust("defaults"));

    let user = parse("user.myr", "app {floatingOverlay:true}").unwrap();
    let config = catalog.resolve(&user).unwrap();
    let root = catalog.explain_app_in(&config, &[]).unwrap();
    assert_eq!(root.layer, Layer::User);
    assert_eq!(root.source.name, "user.myr");
    assert_eq!(&user.text[root.source.bytes], "{floatingOverlay:true}");
    let banner = catalog.explain_app_in(&config, &["banner".into()]).unwrap();
    assert_eq!(banner.layer, Layer::Application);
    assert_eq!(banner.value, "\"Welcome\"");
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
    let graphics = catalog.explain_app(&input, &["graphics".into()]).unwrap();
    assert_eq!(graphics.layer, Layer::Framework);
    assert_eq!(graphics.value, r#""text""#);
    assert!(graphics.description.unwrap().contains("kitty"));
    let mut reserved = catalog.clone();
    reserved.app_settings[0].path = vec!["graphics".into()];
    assert!(
        reserved
            .validate()
            .unwrap_err()
            .message
            .contains("framework setting")
    );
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
fn floating_catalog_round_trip_retains_presentation_and_rejects_unsupported_versions() {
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
fn flat_catalogs_round_trip_and_reject_obsolete_geometry() {
    let catalog = catalog();
    assert_eq!(catalog.version, myr_language::catalog::VERSION);
    let json = catalog.to_json().unwrap();
    let decoded: Catalog = serde_json::from_str(&json).unwrap();
    decoded
        .resolve(&parse("user.myr", "screen home {title:'Mine'}").unwrap())
        .unwrap();
    for version in [4, 5, 6, catalog.version + 1] {
        let mut unsupported = catalog.clone();
        unsupported.version = version;
        assert!(
            unsupported
                .validate()
                .unwrap_err()
                .message
                .contains("Re-export")
        );
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("incompatible.json");
        let bytes = serde_json::to_vec(&unsupported).unwrap();
        std::fs::write(&path, &bytes).unwrap();
        assert!(
            Catalog::read(&path)
                .unwrap_err()
                .message
                .contains("Re-export")
        );
        assert_eq!(std::fs::read(&path).unwrap(), bytes);
    }
    for field in ["sizing", "groups"] {
        let mut value: serde_json::Value = serde_json::from_str(&json).unwrap();
        value["screens"][0]["layout"]["default"]["value"][field] = serde_json::json!([]);
        assert!(
            serde_json::from_value::<Catalog>(value).is_err(),
            "{field} must not be ignored"
        );
    }
}
