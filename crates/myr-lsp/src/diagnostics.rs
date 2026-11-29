use lsp_types::{
    Diagnostic, DiagnosticRelatedInformation, DiagnosticSeverity, Location, Position, Range, Uri,
};
use myr_language::{Document, Source, Warning};
use std::{fmt::Write, path::Path};

pub fn warning(document: &Document, warning: &Warning) -> Diagnostic {
    let local = warning.source.name == document.source;
    let mut diagnostic = Diagnostic {
        range: if local {
            crate::document::source_range(&document.text, &warning.source)
        } else {
            Range::default()
        },
        severity: Some(DiagnosticSeverity::WARNING),
        source: Some("myr".into()),
        message: warning.message.clone(),
        ..Default::default()
    };
    let mut related = vec![];
    for source in (!local)
        .then_some(&warning.source)
        .into_iter()
        .chain(&warning.related)
    {
        let message = format!("Declaration at {source}");
        if let Some(location) = location(document, source) {
            related.push(DiagnosticRelatedInformation { location, message });
        } else {
            write!(diagnostic.message, "\n{message}").unwrap();
        }
    }
    if !related.is_empty() {
        diagnostic.related_information = Some(related);
    }
    diagnostic
}
fn location(document: &Document, source: &Source) -> Option<Location> {
    if source.bytes.is_empty() {
        return None;
    }
    let uri = file_uri(&source.name)?;
    let range = if source.name == document.source {
        crate::document::source_range(&document.text, source)
    } else {
        // Catalogs retain scalar columns, not the text needed for exact UTF-16 positions.
        // Link to the known line; the message retains the original column.
        let line = u32::try_from(source.line.checked_sub(1)?).ok()?;
        Range::new(Position::new(line, 0), Position::new(line, 0))
    };
    Some(Location { uri, range })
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
    use myr_language::{diagnostics::warnings, parse};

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
