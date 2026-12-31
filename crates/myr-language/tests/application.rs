use myr_language::{format, parse, parse_recovering};
use myr_layout::*;

fn application() -> ApplicationDefinition {
    let panes = PaneCatalog::new(vec![PaneSpec {
        name: "records".to_owned().into(),
        minimum: Size::new(1, 1),
        widget: Options::default(),
        defaults: PanePatch::default(),
    }])
    .unwrap();
    ApplicationDefinition::from_declarations(
        &panes,
        &parse(
            "app.myr",
            r#"
        app { startScreen: 'home', custom: {enabled: true, names: ['old']}, limit: Infinity }
        screen home [records]
        screen other [records]
    "#,
        )
        .unwrap()
        .overrides,
    )
    .unwrap()
}

#[test]
fn app_settings_merge_recursively_with_leaf_provenance_and_explicit_reset() {
    let source = "app { startScreen: 'other', custom: {names: ['new']}, limit: null }";
    let config = application()
        .resolve(&parse("user.myr", source).unwrap().overrides)
        .unwrap();
    assert_eq!(config.app().start_screen.value.as_deref(), Some("other"));
    assert_eq!(config.app().start_screen.layer, Layer::User);
    assert_eq!(
        &source[config.app().start_screen.source.bytes.clone()],
        "'other'"
    );
    let custom = &config.app().custom;
    assert_eq!(
        custom.path(&["custom", "enabled"]).unwrap().layer,
        Layer::Application
    );
    assert_eq!(
        custom
            .path(&["custom", "names"])
            .unwrap()
            .strings()
            .unwrap()
            .value,
        vec!["new"]
    );
    assert!(matches!(custom.get("limit").unwrap().value, Value::Null));
    let cleared = application()
        .resolve(
            &parse("user.myr", "app {startScreen:null}")
                .unwrap()
                .overrides,
        )
        .unwrap();
    assert_eq!(cleared.app().start_screen.value, None);
    let restored = application().resolve(&Overrides::default()).unwrap();
    assert_eq!(restored.app().start_screen.value.as_deref(), Some("home"));
    assert_eq!(restored.app().start_screen.layer, Layer::Application);
}

#[test]
fn start_screen_validates_against_final_screens_and_reports_the_value() {
    let source = "app {startScreen:'missing'}";
    let error = application()
        .resolve(&parse("user.myr", source).unwrap().overrides)
        .unwrap_err();
    assert_eq!(&source[error.source.bytes], "'missing'");
    assert!(error.message.contains("Unknown start screen"));
    let config = application()
        .resolve(
            &parse(
                "user.myr",
                "app {startScreen:'custom'} screen custom [records]",
            )
            .unwrap()
            .overrides,
        )
        .unwrap();
    assert_eq!(config.app().start_screen.value.as_deref(), Some("custom"));
    let mut app = application();
    app.settings = Options::object([("startScreen", false.into())]);
    assert!(app.resolve(&Overrides::default()).is_err());
}

#[test]
fn app_syntax_rejects_duplicate_named_and_invalid_declarations() {
    for source in [
        "app {} app {}",
        "app named {}",
        "app {startScreen:42}",
        "pane app {}",
        "screen 'APP' [records]",
        "'app' {}",
    ] {
        assert!(parse("bad.myr", source).is_err(), "{source}");
    }
    let recovered = parse_recovering(
        "draft.myr",
        "app {startScreen: }
screen home [records]
app {startScreen:'home'}",
    );
    assert!(!recovered.errors.is_empty());
    assert_eq!(recovered.document.overrides.screens.len(), 1);
    assert!(recovered.document.overrides.app.is_some());
}

#[test]
fn app_formatting_preserves_comments_and_json5_literals() {
    let output = format("app.myr", "// default\napp {startScreen:'home', nested:{limit:0x10,/* reason */ list:['a','b']}} screen home [records]").unwrap();
    assert!(output.contains("  nested: {\n    limit: 0x10,"));
    assert!(output.contains("/* reason */"));
    assert_eq!(format("app.myr", &output).unwrap(), output);
}

#[test]
fn floating_overlay_default_off_merge_and_round_trip_as_a_framework_setting() {
    let mut app = application();
    let default = app.resolve(&Overrides::default()).unwrap();
    assert!(!default.app().floating_overlay.value);
    assert_eq!(default.app().floating_overlay.layer, Layer::Framework);
    app.settings.overlay(
        &Options::object([("floatingOverlay", true.into())]),
        Layer::Application,
    );
    let enabled = app.resolve(&Overrides::default()).unwrap();
    assert!(enabled.app().floating_overlay.value);
    assert!(enabled.app().custom.optional("floatingOverlay").is_none());
    let source = "app {floatingOverlay:false}";
    let config = app
        .resolve(&parse("user.myr", source).unwrap().overrides)
        .unwrap();
    assert!(!config.app().floating_overlay.value);
    assert_eq!(config.app().floating_overlay.layer, Layer::User);
    assert_eq!(
        &source[config.app().floating_overlay.source.bytes.clone()],
        "false"
    );
    assert!(
        !config
            .app()
            .options()
            .get("floatingOverlay")
            .unwrap()
            .boolean()
            .unwrap()
            .value
    );
    for value in ["null", "1", "'yes'", "{}"] {
        assert!(parse("invalid.myr", &format!("app {{floatingOverlay:{value}}}")).is_err());
    }
    app.settings = Options::object([("floatingOverlay", "yes".into())]);
    assert!(app.resolve(&Overrides::default()).is_err());
}

#[test]
fn floating_tints_follow_the_app_pane_and_screen_layers() {
    let app = application();
    let source = "app {floatingOverlay:'#1234AB80'} screen home {panes:{records:{floating:{overlay:false}}}}";
    let user = parse("user.myr", source).unwrap();
    let config = app.resolve(&user.overrides).unwrap();
    let rgba = [0x12, 0x34, 0xab, 0x80];
    assert!(config.app().floating_overlay.value);
    assert_eq!(config.app().floating_tint, Some(rgba));
    assert_eq!(
        config
            .app()
            .options()
            .get("floatingOverlay")
            .unwrap()
            .string()
            .unwrap()
            .value,
        "#1234ab80"
    );
    let records = |name| {
        &config
            .screen(name)
            .unwrap()
            .pane("records")
            .unwrap()
            .floating
            .overlay
    };
    assert_eq!(records("home").value, FloatingOverlay::Off);
    assert_eq!(records("home").layer, Layer::UserScreen);
    assert_eq!(records("other").value, FloatingOverlay::Tint(rgba));
    assert_eq!(records("other").layer, Layer::User);
    assert_eq!(
        &source[records("other").source.bytes.clone()],
        "'#1234AB80'"
    );

    let user = parse("user.myr", "pane records {floating:{overlay:'#123456'}} screen home {panes:{records:{floating:{width:40}}}}").unwrap();
    let config = app.resolve(&user.overrides).unwrap();
    let pane = config.screen("home").unwrap().pane("records").unwrap();
    assert_eq!(pane.floating.overlay.layer, Layer::UserPane);
    assert_eq!(
        pane.floating.overlay.value,
        FloatingOverlay::Tint([0x12, 0x34, 0x56, 153])
    );
    assert_eq!(pane.floating.width.value, 40);
    assert!(pane.widget.optional("floating").is_none());
    assert!(!config.app().floating_overlay.value);
}

#[test]
fn invalid_tints_are_reported_at_their_source() {
    for value in [
        "'#abc'",
        "'#12abef0'",
        "'#112233ff0'",
        "'#ffffffZZ'",
        "'#abcé0'",
        "'#-12345'",
        "'red'",
        "255",
        "null",
        "{}",
    ] {
        for source in [
            format!("app {{floatingOverlay:{value}}}"),
            format!("pane records {{floating:{{overlay:{value}}}}}"),
        ] {
            let error = parse("user.myr", &source).unwrap_err();
            assert_eq!(&source[error.source.bytes], value);
            assert!(error.message.contains("#RRGGBBAA"));
        }
    }
}

#[test]
fn navigation_settings_defaults_overrides_validation_and_formatting() {
    let mut app = application();
    let defaults = app.resolve(&Default::default()).unwrap();
    assert_eq!(
        defaults.app().navigation_keys.value,
        NavigationKeys::ShiftHjkl
    );
    assert!(defaults.screen("home").unwrap().back_to_parent().value);
    app.settings = Options::object([("navigationKeys", "escapeEnter".into())]);
    let configured = app.resolve(&Default::default()).unwrap();
    assert_eq!(
        configured.app().navigation_keys.value,
        NavigationKeys::EscapeEnter
    );
    app.screens[0].settings.back_to_parent = Some(false.into());
    let source = "app {navigationKeys:'hl'} screen home {backToParent:true}";
    let config = app
        .resolve(&parse("user", source).unwrap().overrides)
        .unwrap();
    assert_eq!(config.app().navigation_keys.layer, Layer::User);
    assert_eq!(config.app().navigation_keys.value, NavigationKeys::Hl);
    assert!(config.app().custom.optional("navigationKeys").is_none());
    let parent = config.screen("home").unwrap().back_to_parent();
    assert!(parent.value);
    assert_eq!(parent.layer, Layer::UserScreen);
    assert_eq!(&source[parent.source.bytes.clone()], "true");
    let formatted = format("user", source).unwrap();
    assert!(
        app.resolve(&parse("user", &formatted).unwrap().overrides)
            .unwrap()
            .screen("home")
            .unwrap()
            .back_to_parent()
            .value
    );
    for source in [
        "app {navigationKeys:'screenFirst'}",
        "app {navigationKeys:true}",
        "screen home {backToParent:'true'}",
    ] {
        assert!(parse("bad", source).is_err(), "{source}");
    }
    app.settings = Options::object([("navigationKeys", "unknown".into())]);
    assert!(app.resolve(&Default::default()).is_err());
}

#[test]
fn graphics_preference_round_trips_without_needing_a_terminal() {
    let mut app = application();
    let implicit = app.resolve(&Overrides::default()).unwrap();
    assert_eq!(implicit.app().graphics.value, GraphicsPreference::Text);
    assert_eq!(implicit.app().graphics.layer, Layer::Framework);

    app.settings = Options::object([("graphics", "kitty".into())]);
    let initial = app.resolve(&Overrides::default()).unwrap();
    assert_eq!(initial.app().graphics.value, GraphicsPreference::Kitty);
    assert_eq!(initial.app().graphics.layer, Layer::Application);

    let source = "app { graphics: 'text', other: { graphics: false } }";
    let doc = parse("user", source).unwrap();
    let user = app.resolve(&doc.overrides).unwrap();
    let value = &user.app().graphics;
    assert_eq!(value.layer, Layer::User);
    assert_eq!(value.value, GraphicsPreference::Text);
    assert_eq!(&source[value.source.bytes.clone()], "'text'");
    assert!(user.app().custom.optional("graphics").is_none());
    assert!(user.app().custom.optional("other").is_some());
    let resolved = user.app().options();
    let exported = resolved.get("graphics").unwrap().string().unwrap();
    assert_eq!(exported.value, "text");
    assert_eq!(exported.layer, value.layer);
    assert_eq!(exported.source, value.source);

    let formatted = format("user", "app {graphics:'kitty'}").unwrap();
    let parsed = parse("user", &formatted).unwrap();
    assert_eq!(
        app.resolve(&parsed.overrides).unwrap().app().graphics.value,
        GraphicsPreference::Kitty
    );
    for invalid in ["'other'", "true", "null", "[]"] {
        let source = format!("app {{graphics:{invalid}}}");
        let error = parse("bad", &source).unwrap_err();
        assert_eq!(&source[error.source.bytes], invalid);
    }
    app.settings = Options::object([("graphics", "unknown".into())]);
    assert!(app.resolve(&Overrides::default()).is_err());
}
