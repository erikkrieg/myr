use lsp_types::{
    Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, Location, Position, Range, Uri,
};
use myr_language::{Document, Error, Source, Warning};
use std::{fmt::Write, path::Path};

pub fn warning(document: &Document, warning: &Warning) -> Diagnostic {
    diagnostic(
        document,
        &warning.source,
        &warning.related,
        &warning.message,
        DiagnosticSeverity::WARNING,
    )
}

pub fn error(document: &Document, error: &Error) -> Diagnostic {
    diagnostic(
        document,
        &error.source,
        &error.related,
        &error.message,
        DiagnosticSeverity::ERROR,
    )
}

fn diagnostic(
    document: &Document,
    source: &Source,
    related: &[Source],
    message: &str,
    severity: DiagnosticSeverity,
) -> Diagnostic {
    let sources = std::iter::once(source).chain(related);
    let primary = sources.clone().find(|s| s.name == document.source);
    let mut diagnostic = Diagnostic {
        range: primary
            .map(|s| crate::document::source_range(&document.text, s))
            .unwrap_or_default(),
        severity: Some(severity),
        source: Some("myr".into()),
        message: message.into(),
        ..Default::default()
    };
    let mut locations = vec![];
    for source in sources.filter(|s| Some(*s) != primary) {
        let message = format!("Related location at {source}");
        if let Some(location) = location(document, source) {
            locations.push(DiagnosticRelatedInformation { location, message });
        } else {
            write!(diagnostic.message, "\n{message}").unwrap();
        }
    }
    if !locations.is_empty() {
        diagnostic.related_information = Some(locations);
    }
    diagnostic
}

fn location(document: &Document, source: &Source) -> Option<Location> {
    let uri = file_uri(&source.name)?;
    let range = if source.name == document.source {
        crate::document::source_range(&document.text, source)
    } else if let Some(range) = external_range(source) {
        range
    } else {
        // A missing or changed catalog source has no reliable UTF-16 columns.
        let line = u32::try_from(source.line.checked_sub(1)?).ok()?;
        Range::new(Position::new(line, 0), Position::new(line, 0))
    };
    Some(Location { uri, range })
}

fn external_range(source: &Source) -> Option<Range> {
    let path = myr_language::themes::source_path(source).ok()?;
    if !path.is_absolute() || !path.is_file() {
        return None;
    }
    let text = myr_language::read_text(&path).ok()?;
    text.get(source.bytes.clone())?;
    let prefix = &text[..source.bytes.start];
    if prefix.bytes().filter(|&b| b == b'\n').count() + 1 != source.line
        || prefix.rsplit('\n').next()?.chars().count() + 1 != source.column
    {
        return None;
    }
    Some(crate::document::source_range(&text, source))
}

fn file_uri(name: &str) -> Option<Uri> {
    if name.starts_with("file://") {
        return name.parse().ok();
    }
    if !Path::new(name).is_absolute() {
        return None;
    }
    #[cfg(windows)]
    let path = format!("/{}", name.replace('\\', "/"));
    #[cfg(not(windows))]
    let path = name;
    let mut uri = String::from("file://");
    for byte in path.bytes() {
        if byte.is_ascii_alphanumeric() || b"/-._~:".contains(&byte) {
            uri.push(char::from(byte));
        } else {
            write!(uri, "%{byte:02X}").unwrap();
        }
    }
    uri.parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::document::OpenDocument;
    use myr_language::{catalog::Catalog, diagnostics::warnings, parse};
    use myr_layout::{ApplicationDefinition, Options, PaneCatalog, PanePatch, PaneSpec, Size};
    use std::sync::Arc;

    fn fixture_uri(file: &str) -> String {
        let path = Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("tests/fixtures/diagnostics")
            .join(file);
        file_uri(path.to_str().unwrap())
            .unwrap()
            .as_str()
            .to_owned()
    }

    fn catalog() -> Arc<Catalog> {
        let panes = PaneCatalog::new(
            ["records", "notes"]
                .map(|name| PaneSpec {
                    name: name.to_owned().into(),
                    minimum: Size::new(1, 1),
                    widget: Options::default(),
                    defaults: PanePatch::default(),
                })
                .into(),
        )
        .unwrap();
        let defaults = parse(
            &fixture_uri("embedded.myr"),
            include_str!("../tests/fixtures/diagnostics/embedded.myr"),
        )
        .unwrap();
        let app = ApplicationDefinition::from_declarations(&panes, &defaults.overrides).unwrap();
        Arc::new(Catalog::new("Synthetic", &app))
    }

    fn span(line: u32, start: u32, end: u32) -> Range {
        Range::new(Position::new(line, start), Position::new(line, end))
    }

    #[test]
    fn floating_conflicts_point_to_the_override_in_both_directions() {
        let catalog = catalog();
        let uri = "file:///user.myr";
        for (text, local_bytes, local, inherited_bytes, inherited) in [
            (
                "// edit\r\nscreen home [records] cols < 80 [/* 😀 */ notes]",
                53..58,
                span(1, 42, 47),
                45..52,
                span(1, 32, 39),
            ),
            (
                "// edit\r\nscreen home {/* 😀 */ floating:['records']}",
                43..52,
                span(1, 32, 41),
                56..63,
                span(1, 43, 50),
            ),
        ] {
            let parsed = parse(uri, text).unwrap();
            let failure = catalog.resolve(&parsed).unwrap_err();
            let editable = myr_language::diagnostics::editable_error(&parsed, failure);
            assert_eq!(editable.source.name, uri);
            assert_eq!(editable.source.bytes, local_bytes);
            assert_eq!(editable.related[0].bytes, inherited_bytes);

            let open = OpenDocument::new(uri, 1, text.into()).with_catalog(Some(catalog.clone()));
            let result = open.diagnostics();
            assert_eq!(result.len(), 1);
            assert_eq!(result[0].severity, Some(DiagnosticSeverity::ERROR));
            assert_eq!(result[0].range, local);
            let related = result[0].related_information.as_ref().unwrap();
            assert_eq!(related.len(), 1);
            assert_eq!(
                related[0].location.uri.as_str(),
                fixture_uri("embedded.myr")
            );
            assert_eq!(related[0].location.range, inherited);
        }
    }

    #[test]
    fn palette_errors_and_warnings_link_the_value_from_the_editable_file_reference() {
        let uri = fixture_uri("user.myr");
        let text = "/* 😀 */ app {theme:'dusk',themes:{dusk:{file:'bad palette.json5'}}}";
        let parsed = parse(&uri, text).unwrap();
        let failure = catalog().resolve(&parsed).unwrap_err();
        assert_eq!(failure.source.bytes, 30..35);
        assert_eq!(failure.related[0].bytes, 48..67);
        for metadata in [None, Some(catalog())] {
            for (file, severity, location) in [
                ("bad", DiagnosticSeverity::ERROR, span(1, 26, 31)),
                ("dim", DiagnosticSeverity::WARNING, span(1, 40, 49)),
            ] {
                let open = OpenDocument::new(&uri, 1, text.replace("bad", file))
                    .with_catalog(metadata.clone());
                let results = open.diagnostics();
                assert!(!results.is_empty());
                for diagnostic in results {
                    assert_eq!(diagnostic.severity, Some(severity));
                    assert_eq!(diagnostic.range, span(0, 46, 65));
                    let related = diagnostic.related_information.unwrap();
                    assert_eq!(related.len(), 1);
                    let expected = format!("{file}%20palette.json5");
                    assert_eq!(
                        related[0].location.uri.as_str(),
                        uri.replace("user.myr", &expected)
                    );
                    assert_eq!(related[0].location.range, location);
                }
            }
        }
    }

    #[test]
    fn local_grid_diagnostics_cover_variants_without_assuming_host_membership() {
        let uri = "file:///user.myr";
        for (text, bytes, range) in [
            (
                "screen home [records] cols < 80 [/* 😀 */ 'café' empty 'café']",
                44..51,
                span(0, 42, 48),
            ),
            ("screen home [a b\n  /* 😀 */ c]", 30..31, span(1, 11, 12)),
            ("screen home [a\n  /* 😀 */ b c]", 30..31, span(1, 13, 14)),
            ("screen home []", 12..14, span(0, 12, 14)),
            ("screen home [empty]", 12..19, span(0, 12, 19)),
        ] {
            let parsed = parse(uri, text).unwrap();
            let failure = myr_language::diagnostics::validate_local(&parsed).unwrap_err();
            assert_eq!(failure.source.bytes, bytes);
            let results = OpenDocument::new(uri, 1, text.into()).diagnostics();
            assert_eq!(results.len(), 1);
            assert_eq!(results[0].severity, Some(DiagnosticSeverity::ERROR));
            assert_eq!(results[0].range, range);
            assert!(results[0].related_information.is_none());
        }
        let text = "app {theme:'inherited'} screen home {title:'Local'}\n\
                    screen other [a a empty] rows < 5 [b]";
        let repaired = OpenDocument::new(uri, 2, text.into());
        assert!(repaired.diagnostics().is_empty());
    }

    #[test]
    fn low_contrast_is_an_advisory_at_the_color_value() {
        let text = "app {themes:{custom:{base:'paper',colors:{accent3:'#ded7eb'}}}}";
        let document = parse("file:///user.myr", text).unwrap();
        let warnings = warnings(&document, None);
        let diagnostic = warning(&document, &warnings[0]);
        assert_eq!(diagnostic.severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(
            diagnostic.range.start.character as usize,
            text.find("'#ded7eb'").unwrap()
        );
        assert!(diagnostic.message.contains("accent3"));
    }

    #[test]
    fn local_related_locations_use_utf16_and_preserve_quoted_ranges() {
        let text = "pane 'café 😀' {title:'a'} /* 😀 */ pane 'CAFÉ 😀' {title:'b'}";
        let document = parse("file:///draft.myr", text).unwrap();
        let result = warning(&document, &warnings(&document, None)[0]);
        assert_eq!(result.severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(result.range.start, Position::new(0, 41));
        let related = &result.related_information.unwrap()[0];
        assert_eq!(related.location.uri.as_str(), "file:///draft.myr");
        assert_eq!(
            related.location.range,
            Range::new(Position::new(0, 5), Position::new(0, 14))
        );
    }
    #[test]
    fn external_catalog_sources_link_known_lines_without_guessing_utf16_columns() {
        let document = parse("file:///user.myr", "screen home [records]").unwrap();
        let source = Source {
            name: "/synthetic/app space.myr".into(),
            bytes: 100..108,
            line: 7,
            column: 20,
        };
        let result = warning(
            &document,
            &Warning {
                source: document.overrides.screens[0].name.source.clone(),
                message: "Existing catalog declaration".into(),
                related: vec![source],
            },
        );
        let related = &result.related_information.unwrap()[0];
        assert_eq!(
            related.location.uri.as_str(),
            "file:///synthetic/app%20space.myr"
        );
        assert_eq!(
            related.location.range,
            Range::new(Position::new(6, 0), Position::new(6, 0))
        );
        assert!(related.message.contains(":7:20"));
    }
    #[test]
    fn catalog_only_and_logical_sources_never_become_offsets_in_the_user_file() {
        let document = parse("file:///user.myr", "").unwrap();
        let source = Source {
            name: "embedded.myr".into(),
            bytes: 100..108,
            line: 7,
            column: 20,
        };
        let result = warning(
            &document,
            &Warning {
                source,
                message: "Catalog collision".into(),
                related: vec![Source::rust("Rust definition")],
            },
        );
        assert_eq!(result.range, Range::default());
        assert!(result.message.contains("embedded.myr:7:20"));
        assert!(result.message.contains("Rust definition"));
        assert!(result.related_information.is_none());
    }
}
