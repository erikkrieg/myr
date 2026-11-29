use myr_language::{parse, parse_options, themes};
use myr_layout::{
    Options,
    theme::{BuiltinTheme, Palette, ThemeColor, ThemeSettings, ThemeSource},
};

#[test]
fn inline_themes_merge_per_color_and_preserve_source_locations() {
    let app = parse("app.myr", "app {theme:'custom', themes:{custom:{base:'paper', colors:{accent:'#123456', accent2:'cyan'}}}} ").unwrap();
    let user = parse("user.myr", "app {themes:{custom:{colors:{accent2:42}}}}").unwrap();
    let mut options = app.overrides.app.unwrap().value;
    options.overlay(&user.overrides.app.unwrap().value, myr_layout::Layer::User);
    let resolved = ThemeSettings::from_options(&options).unwrap();
    let ThemeSource::Palette(palette) = resolved.source else {
        panic!()
    };
    assert_eq!(palette.background, BuiltinTheme::Paper.palette().background);
    assert_eq!(palette.accent, ThemeColor::Rgb(18, 52, 86));
    assert_eq!(palette.accent2, ThemeColor::Indexed(42));
    assert_eq!(
        options
            .path(&["themes", "custom", "colors", "accent2"])
            .unwrap()
            .source
            .name,
        "user.myr"
    );
    assert_eq!(
        ThemeSettings::from_options(&Options::default())
            .unwrap()
            .name
            .value,
        "terminal"
    );
}

#[test]
fn invalid_palettes_are_source_located_and_theme_names_remain_case_sensitive() {
    for (text, bad) in [
        ("{colors:{accent:'#12'}}", "'#12'"),
        ("{colors:{accent:256}}", "256"),
        ("{colors:{accent:-1}}", "-1"),
        ("{colors:{accent:1.5}}", "1.5"),
        ("{colors:{accent:NaN}}", "NaN"),
        ("{base:'Lavender'}", "'Lavender'"),
        ("{colors:{acccent:'red'}}", "'red'"),
    ] {
        let error =
            Palette::from_options(&parse_options("theme.json5", text).unwrap()).unwrap_err();
        assert_eq!(&text[error.source.bytes], bad, "{text}");
    }
    for text in [
        "app {theme:'Lavender'}",
        "app {themes:{paper:{}}}",
        "app {theme:false}",
        "app {themes:{custom:{file:'a', base:'paper'}}}",
    ] {
        assert!(
            ThemeSettings::from_options(&parse("x", text).unwrap().overrides.app.unwrap().value)
                .is_err()
        );
    }
    for text in [
        "{colors:{accent:'red',accent:'blue'}}",
        "{colors:{}} trailing",
        "[1,2]",
    ] {
        assert!(parse_options("theme.json5", text).is_err());
    }
}

#[test]
fn reusable_files_resolve_relative_to_config_including_file_uris() {
    let directory = tempfile::tempdir().unwrap();
    let folder = directory.path().join("theme folder");
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(
        folder.join("dusk.json5"),
        "{ // shared\n base:'lavender', colors:{accent:'#aBcDeF', accent2:0xff}, }",
    )
    .unwrap();
    for source in [
        folder.join("user.myr").display().to_string(),
        format!("file://{}", folder.join("user.myr").display()).replace(' ', "%20"),
    ] {
        let options = parse_options(&source, "{file:'dusk.json5'}").unwrap();
        let palette = themes::load(&ThemeSource::from_options(&options).unwrap()).unwrap();
        assert_eq!(palette.accent, ThemeColor::Rgb(171, 205, 239));
        assert_eq!(palette.accent2, ThemeColor::Indexed(255));
        assert_eq!(
            palette.background,
            BuiltinTheme::Lavender.palette().background
        );
    }
    std::fs::write(folder.join("dusk.json5"), "{colors:{accent:'bad'}}").unwrap();
    let source = folder.join("user.myr").display().to_string();
    let reference =
        ThemeSource::from_options(&parse_options(&source, "{file:'dusk.json5'}").unwrap()).unwrap();
    let error = themes::load(&reference).unwrap_err();
    assert!(error.source.name.ends_with("dusk.json5"));
    assert_eq!(error.related[0].name, source);
    std::fs::remove_file(folder.join("dusk.json5")).unwrap();
    assert!(themes::load(&reference).is_err());
}

#[test]
fn low_contrast_warns_but_inline_and_file_themes_remain_valid() {
    use myr_language::diagnostics;
    let text = "app {theme:'custom', themes:{custom:{base:'paper', colors:{accent3:'#ded7eb'}}}}";
    let document = parse("contrast.myr", text).unwrap();
    let warning = diagnostics::warnings(&document, None);
    assert_eq!(warning.len(), 2);
    assert!(warning.iter().all(|w| w.message.contains("accent3")));
    assert!(
        warning
            .iter()
            .any(|w| w.message.contains("1.00:1 contrast against focus"))
    );
    assert_eq!(&text[warning[0].source.bytes.clone()], "'#ded7eb'");
    assert!(ThemeSettings::from_options(&document.overrides.app.unwrap().value).is_ok());

    let dir = tempfile::tempdir().unwrap();
    std::fs::write(
        dir.path().join("custom.json5"),
        "{base:'paper', colors:{accent4:'#ded7eb'}}",
    )
    .unwrap();
    let file = parse(
        &dir.path().join("user.myr").display().to_string(),
        "app {theme:'custom', themes:{custom:{file:'custom.json5'}}}",
    )
    .unwrap();
    let warnings = diagnostics::warnings(&file, None);
    assert_eq!(warnings.len(), 2);
    assert!(warnings[0].source.name.ends_with("custom.json5"));
    assert_eq!(warnings[0].related.last().unwrap().name, file.source);
    let settings = ThemeSettings::from_options(&file.overrides.app.unwrap().value).unwrap();
    assert!(themes::load(&settings.source).is_ok());
}

#[test]
fn terminal_colors_are_not_assigned_invented_contrast_and_chart_is_not_a_color_key() {
    let doc = parse(
        "terminal.myr",
        "app {themes:{custom:{base:'terminal', colors:{accent3:'cyan', accent4:42}}}}",
    )
    .unwrap();
    assert!(myr_language::diagnostics::warnings(&doc, None).is_empty());
    let error =
        Palette::from_options(&parse_options("old.json5", "{colors:{chart:'blue'}}").unwrap())
            .unwrap_err();
    assert!(error.message.contains("chart"));
}

#[test]
fn contrast_diagnostics_use_user_values_over_catalog_defaults() {
    use myr_language::{catalog::Catalog, diagnostics};
    use myr_layout::{ApplicationDefinition, PaneCatalog};
    let mut catalog = Catalog::new(
        "test",
        &ApplicationDefinition::new(PaneCatalog::new(vec![]).unwrap(), vec![]),
    );
    catalog.app = parse(
        "embedded.myr",
        "app {themes:{custom:{base:'paper',colors:{accent3:'#ded7eb'}}}}",
    )
    .unwrap()
    .overrides
    .app
    .unwrap()
    .value;
    let unchanged = parse("user.myr", "").unwrap();
    assert_eq!(diagnostics::warnings(&unchanged, Some(&catalog)).len(), 2);
    let corrected = parse(
        "user.myr",
        "app {themes:{custom:{colors:{accent3:'#146b65'}}}}",
    )
    .unwrap();
    assert!(diagnostics::warnings(&corrected, Some(&catalog)).is_empty());
}

#[test]
fn every_builtin_can_be_selected_inherited_and_not_shadowed() {
    for builtin in BuiltinTheme::ALL {
        let name = builtin.name();
        let document = parse("user.myr", &format!("app {{theme:'{name}'}}")).unwrap();
        let settings = ThemeSettings::from_options(&document.overrides.app.unwrap().value).unwrap();
        assert_eq!(settings.name.value, name);
        assert_eq!(themes::load(&settings.source).unwrap(), builtin.palette());
        let definition = parse_options("theme.json5", &format!("{{base:'{name}'}}")).unwrap();
        assert_eq!(
            Palette::from_options(&definition).unwrap(),
            builtin.palette()
        );
        assert!(builtin.palette().contrast_warnings().is_empty(), "{name}");
        let shadow = parse("user.myr", &format!("app {{themes:{{'{name}':{{}}}}}}")).unwrap();
        assert!(ThemeSettings::from_options(&shadow.overrides.app.unwrap().value).is_err());
    }
}
