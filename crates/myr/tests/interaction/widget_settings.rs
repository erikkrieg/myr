use myr::{
    focus::{Kind, PaneId},
    layout::*,
    ratatui::layout::Size,
};
use serde::Deserialize;

const CUSTOM: PaneId = PaneId("custom");

#[test]
fn pane_declarations_bind_text_options_and_keep_plain_panes_closed() {
    use myr::text::TextSettings;

    let notes = PaneId("notes");
    let plain = PaneId("plain");
    let panes = PaneCatalog::with_utilities(
        PaneId("help"),
        PaneId("commands"),
        [
            PaneSpec::new(notes, Kind::Display, Size::new(20, 4))
                .with_settings(TextSettings::default().layout_settings()),
            PaneSpec::new(plain, Kind::Display, Size::new(20, 4)),
        ],
    )
    .unwrap();
    let app = parse(
        "base.myr",
        "screen home { floating: ['help', 'commands'] } [notes plain]",
    )
    .unwrap()
    .application(&panes)
    .unwrap();
    let resolve = |source| app.resolve(&parse("user.myr", source).unwrap().overrides);
    for (source, wrap) in [("", true), ("pane notes { wrap: false }", false)] {
        let config = resolve(source).unwrap();
        let screen = config.screen("home").unwrap();
        let settings = &screen.pane(notes).unwrap().widget;
        assert_eq!(settings.get::<TextSettings>().unwrap().wrap, wrap);
        assert!(screen.pane(plain).unwrap().widget.get::<()>().is_some());
    }
    for source in [
        "pane notes { wrap: 'no' }",
        "pane notes { wrapLines: true }",
        "pane plain { wrap: true }",
    ] {
        let error = resolve(source).unwrap_err();
        assert_eq!(error.source.name, "user.myr");
    }
}

#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct CustomSettings {
    columns: ColumnPolicy,
    badges: Vec<Badge>,
    threshold: f64,
    limit: u64,
    empty: Option<String>,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct ColumnPolicy {
    label: String,
    visible: bool,
}
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
struct Badge {
    label: String,
    urgent: bool,
}
fn application() -> ApplicationDefinition {
    let catalog = PaneCatalog::new(vec![PaneSpec {
        name: "custom".to_string().into(),
        id: CUSTOM,
        kind: Kind::Display,
        minimum: Size::new(1, 1),
        widget: WidgetSettings::typed::<CustomSettings>(Options::default()),
        defaults: PanePatch::default(),
    }])
    .unwrap();
    parse(
        "app.myr",
        r#"
        pane custom {
          columns: {label:'App', visible:false},
          badges: [{label:'old', urgent:false}],
          threshold: Infinity, limit: 0xff, empty: 'present',
        }
        screen main {panes:{custom:{columns:{label:'Screen', visible:true}}}} [custom]
    "#,
    )
    .unwrap()
    .application(&catalog)
    .unwrap()
}
#[test]
fn arbitrary_widget_values_merge_before_typed_validation_and_keep_leaf_sources() {
    let source = r#"
        pane custom {
          columns: {label:'User'},
          badges: [{label:'first', urgent:true}, {label:'second', urgent:false}],
          empty:null, threshold:NaN, limit:18446744073709551615,
        }
        screen main {panes:{custom:{columns:{visible:false}}}}
    "#;
    let doc = parse("user.myr", source).unwrap();
    let config = application().resolve(&doc.overrides).unwrap();
    let settings = &config.screen("main").unwrap().pane(CUSTOM).unwrap().widget;
    let typed = settings.get::<CustomSettings>().unwrap();
    assert_eq!(typed.columns.label, "User");
    assert!(!typed.columns.visible);
    assert_eq!(typed.badges.len(), 2);
    assert_eq!(typed.badges[0].label, "first");
    assert!(typed.badges[0].urgent);
    assert!(typed.empty.is_none());
    assert!(typed.threshold.is_nan());
    assert_eq!(typed.limit, u64::MAX);
    let leaf = settings.values.path(&["columns", "label"]).unwrap();
    assert_eq!(leaf.layer, Layer::UserPane);
    assert_eq!(&source[leaf.source.bytes.clone()], "'User'");
    assert_eq!(
        settings.values.path(&["columns", "visible"]).unwrap().layer,
        Layer::UserScreen
    );
    let Value::Array(badges) = &settings.values.get("badges").unwrap().value else {
        panic!()
    };
    let label = badges[1].get("label").unwrap();
    assert_eq!(&source[label.source.bytes.clone()], "'second'");
    assert_eq!(label.layer, Layer::UserPane);
    let original = application().resolve(&Overrides::default()).unwrap();
    let original = original
        .screen("main")
        .unwrap()
        .pane(CUSTOM)
        .unwrap()
        .widget
        .get::<CustomSettings>()
        .unwrap();
    assert!(original.threshold.is_infinite());
    assert_eq!(original.limit, 255);
}
#[test]
fn widget_contract_rejects_unknown_and_wrong_types_without_changing_last_configuration() {
    let app = application();
    let good = app.resolve(&Overrides::default()).unwrap();
    for source in [
        "pane custom {unknown: true}",
        "pane custom {columns: ['not a table contract']}",
        "pane custom {badges:[{label:42,urgent:true}]}",
    ] {
        let parsed = parse("invalid.myr", source).unwrap();
        let error = app.resolve(&parsed.overrides).unwrap_err();
        assert_eq!(error.source.name, "invalid.myr", "{source}: {error}");
    }
    assert_eq!(
        good.screen("main")
            .unwrap()
            .pane(CUSTOM)
            .unwrap()
            .widget
            .get::<CustomSettings>()
            .unwrap()
            .columns
            .label,
        "Screen"
    );
}
#[test]
fn custom_validation_uses_exact_value_sources_and_object_merges_replace_arrays() {
    let mut app = application();
    let spec = PaneSpec {
        name: "custom".to_string().into(),
        id: CUSTOM,
        kind: Kind::Display,
        minimum: Size::new(1, 1),
        defaults: PanePatch::default(),
        widget: WidgetSettings::new(Options::default(), |values| {
            let typed: CustomSettings = values.decode()?;
            if typed.badges.is_empty() {
                return Err(values
                    .get("badges")?
                    .error("At least one badge is required"));
            }
            Ok(typed)
        }),
    };
    app.panes = PaneCatalog::new(vec![spec]).unwrap();
    let app= parse("app.myr", "pane custom {columns:{label:'x',visible:true},badges:[{label:'x',urgent:false}],threshold:1,limit:1,empty:null} screen main [custom]").unwrap().application(&app.panes).unwrap();
    let source = "pane custom {badges: []}";
    let bad = parse("bad.myr", source).unwrap();
    let error = app.resolve(&bad.overrides).unwrap_err();
    assert_eq!(error.message, "At least one badge is required");
    assert_eq!(&source[error.source.bytes], "[]");
}
#[test]
fn arbitrary_nested_objects_retain_duplicate_checks_and_round_trip_json5_strings() {
    for source in [
        r"pane custom {extras:{hello:1, h\u0065llo:2}}",
        "pane custom {extras:[{x:1,x:2}]}",
    ] {
        assert!(parse("duplicate.myr", source).is_err());
    }
    let value = Options::from("quote\" slash\\ null\0 newline\n separator\u{2028}");
    assert_eq!(
        value.decode::<String>().unwrap(),
        "quote\" slash\\ null\0 newline\n separator\u{2028}"
    );
}

#[test]
fn typed_errors_point_to_the_invalid_nested_value() {
    let source = "pane custom {badges:[{label:42,urgent:true}]}";
    let doc = parse("bad.myr", source).unwrap();
    let error = application().resolve(&doc.overrides).unwrap_err();
    assert_eq!(&source[error.source.bytes], "42");
}

#[test]
fn app_contract_combines_rust_embedded_and_user_defaults_without_framework_keys() {
    #[derive(Deserialize)]
    #[serde(deny_unknown_fields)]
    struct Preferences {
        banner: String,
        enabled: bool,
    }
    let mut app = application();
    app.settings = SettingsContract::open(Options::object([
        ("startScreen", "main".into()),
        ("banner", "Embedded".into()),
    ]));
    let app = app.with_app_settings(SettingsContract::typed::<Preferences>(Options::object([
        ("banner", "Rust".into()),
        ("enabled", true.into()),
    ])));
    let initial = app.resolve(&Overrides::default()).unwrap();
    assert_eq!(initial.start_screen().unwrap().name(), "main");
    assert_eq!(
        initial.app().custom.get::<Preferences>().unwrap().banner,
        "Embedded"
    );
    let user = parse("user.myr", "app {banner:'User', enabled:false}").unwrap();
    let config = app.resolve(&user.overrides).unwrap();
    let settings = config.app().custom.get::<Preferences>().unwrap();
    assert_eq!(settings.banner, "User");
    assert!(!settings.enabled);
    for source in [
        "app {enabled:42}",
        "app {unknown:true}",
        "app {startScreen:'missing'}",
    ] {
        assert!(
            app.resolve(&parse("user.myr", source).unwrap().overrides)
                .is_err()
        );
    }
    assert_eq!(
        config.app().custom.get::<Preferences>().unwrap().banner,
        "User"
    );
}
