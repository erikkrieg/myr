use myr_language::{parse, parse_options, themes};
use myr_layout::{
    Options,
    theme::{BuiltinTheme, Palette, ThemeColor, ThemeSettings, ThemeSource},
};

#[test]
fn inline_themes_merge_per_color_and_preserve_source_locations() {
    let app = parse("app.myr", "app {theme:'custom', themes:{custom:{base:'paper', colors:{accent:'#123456', chart:'cyan'}}}} ").unwrap();
    let user = parse("user.myr", "app {themes:{custom:{colors:{chart:42}}}}").unwrap();
    let mut options = app.overrides.app.unwrap().value;
    options.overlay(&user.overrides.app.unwrap().value, myr_layout::Layer::User);
    let resolved = ThemeSettings::from_options(&options).unwrap();
    let ThemeSource::Palette(palette) = resolved.source else {
        panic!()
    };
    assert_eq!(palette.background, BuiltinTheme::Paper.palette().background);
    assert_eq!(palette.accent, ThemeColor::Rgb(18, 52, 86));
    assert_eq!(palette.chart, ThemeColor::Indexed(42));
    assert_eq!(
        options
            .path(&["themes", "custom", "colors", "chart"])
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
        "{ // shared\n base:'lavender', colors:{accent:'#aBcDeF', chart:0xff}, }",
    )
    .unwrap();
    for source in [
        folder.join("user.myr").display().to_string(),
        format!("file://{}", folder.join("user.myr").display()).replace(' ', "%20"),
    ] {
        let options = parse_options(&source, "{file:'dusk.json5'}").unwrap();
        let palette = themes::load(&ThemeSource::from_options(&options).unwrap()).unwrap();
        assert_eq!(palette.accent, ThemeColor::Rgb(171, 205, 239));
        assert_eq!(palette.chart, ThemeColor::Indexed(255));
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
