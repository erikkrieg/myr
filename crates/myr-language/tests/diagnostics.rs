use myr_language::{catalog::Catalog, diagnostics::warnings, parse, parse_recovering};
use myr_layout::*;

fn catalog(panes: &[&str], screens: &[&str]) -> Catalog {
    let app = ApplicationDefinition::new(
        PaneCatalog::new(
            panes
                .iter()
                .map(|name| PaneSpec {
                    name: (*name).to_owned().into(),
                    minimum: Size::new(1, 1),
                    widget: Options::default(),
                    defaults: PanePatch::default(),
                })
                .collect(),
        )
        .unwrap(),
        screens
            .iter()
            .map(|name| ScreenSpec::new(*name, LayoutSpec::new(GridSpec::rows(&[&[panes[0]]]))))
            .collect(),
    );
    Catalog::new("Synthetic", &app)
}
#[test]
fn local_names_warn_at_later_declarations_with_both_exact_spans() {
    let text = "pane 'café notes' {title:'a'}\npane 'CAFÉ NOTES' {title:'b'}\nscreen issues ['café notes']\nscreen Issues ['CAFÉ NOTES']";
    let document = parse("user.myr", text).unwrap();
    let warnings = warnings(&document, None);
    assert_eq!(warnings.len(), 2);
    for (warning, later, earlier) in [
        (&warnings[0], "'CAFÉ NOTES'", "'café notes'"),
        (&warnings[1], "Issues", "issues"),
    ] {
        assert_eq!(&text[warning.source.bytes.clone()], later);
        assert_eq!(&text[warning.related[0].bytes.clone()], earlier);
        assert!(warning.message.contains("differs only by case"));
        assert!(warning.message.contains("use"));
    }
    assert_eq!(document.overrides.panes.len(), 2);
    assert_eq!(document.overrides.screens.len(), 2);
}
#[test]
fn catalog_near_misses_warn_without_merging_or_renaming() {
    let catalog = catalog(&["Records", "records"], &["Issues"]);
    let text =
        "pane Records {title:'upper'} pane records {title:'lower'} screen issues [Records records]";
    let document = parse("user.myr", text).unwrap();
    let warnings = warnings(&document, Some(&catalog));
    assert_eq!(warnings.len(), 2);
    assert!(
        warnings[0]
            .message
            .contains("application catalog \"Synthetic\"")
    );
    assert_eq!(warnings[0].source.name, "Rust definition");
    assert_eq!(&text[warnings[1].source.bytes.clone()], "issues");
    assert_eq!(warnings[1].related[0].name, "Rust definition");
    assert!(warnings[1].message.contains("use \"Issues\""));
    let config = catalog.resolve(&document).unwrap();
    assert_eq!(config.screens().count(), 2);
    assert!(config.screen("Issues").is_some());
    let screen = config.screen("issues").unwrap();
    assert_eq!(screen.pane("Records").unwrap().title.value, "upper");
    assert_eq!(screen.pane("records").unwrap().title.value, "lower");
    assert!(screen.pane("RECORDS").is_none());
}
#[test]
fn pane_typo_keeps_the_existing_validation_error_and_catalog_source() {
    let mut catalog = catalog(&["Records"], &["Issues"]);
    let embedded = parse("embedded.myr", "pane Records {title:'records'}").unwrap();
    catalog.panes[0].definition.name.source = embedded.overrides.panes["Records"].source.clone();
    let document = parse("user.myr", "pane records {title:'local'}").unwrap();
    let warnings = warnings(&document, Some(&catalog));
    assert_eq!(warnings.len(), 1);
    assert_eq!(warnings[0].related[0].name, "embedded.myr");
    assert!(warnings[0].message.contains("use \"Records\""));
    assert!(catalog.resolve(&document).is_err());
}
#[test]
fn exact_overrides_independent_namespaces_and_grid_spans_are_quiet() {
    let catalog = catalog(&["Issues"], &["issues"]);
    let document = parse("user.myr", "pane Issues {title:'mine'} screen issues [Issues Issues]\nscreen Other [Issues] cols < 80 [Issues]").unwrap();
    assert!(warnings(&document, Some(&catalog)).is_empty());
    assert!(warnings(&document, None).is_empty());
    assert!(catalog.resolve(&document).is_ok());
    let distinct = parse("user.myr", "pane Cafe {title:'a'} pane Café {title:'b'}").unwrap();
    assert!(warnings(&distinct, None).is_empty());
}
#[test]
fn collisions_are_bounded_and_exact_catalog_overrides_do_not_warn_again() {
    let catalog = catalog(&["Records", "records", "RECORDS"], &["Issues", "issues"]);
    let document = parse("user.myr", "pane Records {title:'a'} pane records {title:'b'} pane RECORDS {title:'c'} screen Issues {title:'a'} screen issues {title:'b'}").unwrap();
    let warnings = warnings(&document, Some(&catalog));
    assert_eq!(warnings.len(), 3);
    assert!(
        warnings
            .iter()
            .all(|w| w.source.name == "Rust definition" && w.related.len() == 1)
    );
    assert!(catalog.resolve(&document).is_ok());
}
#[test]
fn recovered_declarations_and_existing_syntax_warnings_share_the_analysis() {
    let text = "pane Records {}\npane broken {title:\npane records {title:'ok'}";
    let recovered = parse_recovering("draft.myr", text);
    assert_eq!(recovered.errors.len(), 1);
    let warnings = warnings(&recovered.document, None);
    assert_eq!(warnings.len(), 2);
    assert_eq!(warnings[0].message, "Empty pane options have no effect");
    assert!(warnings[0].related.is_empty());
    assert_eq!(warnings[1].source.line, 3);
    assert_eq!(warnings[1].related[0].line, 1);
    let formatted = warnings[1].to_string();
    assert!(formatted.contains("draft.myr:3:6: warning:"));
    assert!(formatted.contains("related declaration: draft.myr:1:6"));
}
