use myr_language::{catalog::Catalog, diagnostics::warnings, parse};
use myr_layout::*;
use std::{
    fs,
    path::Path,
    process::{Command, Output},
};

fn check(path: &Path, catalog: Option<&Path>) -> Output {
    let mut command = Command::new(env!("CARGO_BIN_EXE_myr-config"));
    command.arg("check").arg(path);
    if let Some(catalog) = catalog {
        command.arg("--catalog").arg(catalog);
    }
    command.output().unwrap()
}
fn catalog() -> Catalog {
    Catalog::new(
        "Synthetic",
        &ApplicationDefinition::new(
            PaneCatalog::new(vec![PaneSpec {
                name: "Records".to_owned().into(),
                minimum: Size::new(1, 1),
                widget: Options::default(),
                defaults: PanePatch::default(),
            }])
            .unwrap(),
            vec![ScreenSpec::new(
                "Issues",
                LayoutSpec::new(GridSpec::rows(&[&["Records"]])),
            )],
        ),
    )
}
#[test]
fn check_warns_without_a_catalog_and_does_not_rewrite_the_input() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let source = "pane Records {title:'a'} pane records {title:'b'} screen Issues [Records Records] screen issues [records]";
    fs::write(&path, source).unwrap();
    let result = check(&path, None);
    assert!(result.status.success());
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert_eq!(stderr.matches("warning:").count(), 2);
    assert!(stderr.contains("related declaration:"));
    assert!(
        String::from_utf8(result.stdout)
            .unwrap()
            .contains("Valid syntax")
    );
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}
#[test]
fn check_validates_local_grids_and_links_selected_palette_errors_without_a_catalog() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let palette = dir.path().join("dusk.json5");
    let text = "/* 😀 */ app {theme:'dusk',themes:{dusk:{file:'dusk.json5'}}}\n";
    fs::write(&path, text).unwrap();
    fs::write(&palette, "{\n  /* 😀 */ colors:{accent:'#12'}\n}").unwrap();
    let result = check(&path, None);
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr).unwrap();
    let marker = format!("{}:1:46: ", path.display());
    assert!(stderr.starts_with(&marker), "{stderr}");
    assert!(stderr.contains("related: ") && stderr.contains("dusk.json5:2:26"));
    assert_eq!(fs::read_to_string(&path).unwrap(), text);

    fs::write(&palette, "{base:'slate'}").unwrap();
    fs::write(&path, format!("{text}screen home [a a] cols < 80 [b]")).unwrap();
    assert!(check(&path, None).status.success());
    let invalid = format!("{text}screen home [a a] cols < 80 [b empty b]");
    fs::write(&path, invalid).unwrap();
    let result = check(&path, None);
    assert!(!result.status.success());
    let stderr = String::from_utf8(result.stderr).unwrap();
    assert!(stderr.contains("one rectangle") && stderr.contains("user.myr:2:"));
}

#[test]
fn catalog_warnings_match_the_shared_analysis_and_do_not_hide_hard_errors() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let catalog_path = dir.path().join("app.json");
    let catalog = catalog();
    fs::write(&catalog_path, catalog.to_json().unwrap()).unwrap();
    for (source, success) in [
        ("screen issues [Records]", true),
        ("pane records {title:'typo'}", false),
    ] {
        fs::write(&path, source).unwrap();
        let document = parse(&path.display().to_string(), source).unwrap();
        let expected = warnings(&document, Some(&catalog));
        assert_eq!(expected.len(), 1);
        let result = check(&path, Some(&catalog_path));
        assert_eq!(result.status.success(), success);
        let stderr = String::from_utf8(result.stderr).unwrap();
        assert!(stderr.contains(&expected[0].to_string()), "{stderr}");
        assert!(stderr.contains("application catalog \"Synthetic\""));
        if !success {
            assert!(stderr.contains("Unknown pane"));
            assert!(result.stdout.is_empty());
        }
        assert_eq!(fs::read_to_string(&path).unwrap(), source);
    }
    fs::write(
        &path,
        "pane Records {title:'correct'} screen Issues {title:'correct'}",
    )
    .unwrap();
    let result = check(&path, Some(&catalog_path));
    assert!(result.status.success());
    assert!(result.stderr.is_empty());
}

#[test]
fn check_enforces_declared_integer_bounds_only_with_a_catalog() {
    use myr_language::catalog::{Kind, Setting};
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let metadata = dir.path().join("app.json");
    let mut catalog = catalog();
    catalog.app_settings.push(Setting::new(
        "intervalMs",
        Kind::Integer {
            min: 500,
            max: 10_000,
        },
        "Sampling interval",
    ));
    fs::write(&metadata, catalog.to_json().unwrap()).unwrap();
    for value in ["0", "10001"] {
        fs::write(&path, format!("app {{ intervalMs: {value} }}")).unwrap();
        assert!(check(&path, None).status.success());
        let result = check(&path, Some(&metadata));
        assert!(!result.status.success());
        let stderr = String::from_utf8(result.stderr).unwrap();
        assert!(
            stderr.contains("user.myr:1:19: intervalMs must be between 500 and 10000"),
            "{stderr}"
        );
    }
    fs::write(&path, "app { intervalMs: 500, other: NaN }").unwrap();
    assert!(check(&path, Some(&metadata)).status.success());
}

#[test]
fn flat_source_uses_catalog_validation_and_round_trips_through_cli_formatting() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("spans.myr");
    let catalog_path = dir.path().join("catalog.json");
    fs::write(&catalog_path, catalog().to_json().unwrap()).unwrap();
    let source = "screen Issues [Records Records empty] rows < 10 [Records]";
    fs::write(&path, source).unwrap();
    assert!(check(&path, Some(&catalog_path)).status.success());
    let result = Command::new(env!("CARGO_BIN_EXE_myr-config"))
        .arg("format")
        .arg(&path)
        .output()
        .unwrap();
    assert!(result.status.success());
    let formatted = String::from_utf8(result.stdout).unwrap();
    assert!(formatted.contains("Records Records empty"));
    assert_eq!(fs::read_to_string(&path).unwrap(), source);
    fs::write(&path, formatted.replace("Records", "missing")).unwrap();
    let invalid = check(&path, Some(&catalog_path));
    assert!(!invalid.status.success());
    let error = String::from_utf8(invalid.stderr).unwrap();
    assert!(error.contains("Unknown pane"));
    assert!(error.contains("spans.myr:"));
}

#[test]
fn low_contrast_warns_without_failing_catalog_validation() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("user.myr");
    let metadata = dir.path().join("app.json");
    fs::write(&metadata, catalog().to_json().unwrap()).unwrap();
    let source = "app {theme:'custom',themes:{custom:{base:'paper',colors:{accent3:'#ded7eb'}}}}";
    fs::write(&path, source).unwrap();
    let output = check(&path, Some(&metadata));
    assert!(output.status.success());
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!(stderr.matches("warning:").count(), 2);
    assert!(stderr.contains("1.00:1 contrast against focus"));
    assert_eq!(fs::read_to_string(path).unwrap(), source);
}
