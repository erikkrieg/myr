use lsp_types::{Diagnostic, DiagnosticSeverity, Position, Range};
use myr_language::{self as layout, Document, Source};
use serde_json::{Value, json};

pub struct OpenDocument {
    pub version: i32,
    pub text: String,
    parsed: Result<Document, layout::Error>,
}
impl OpenDocument {
    pub fn new(uri: &str, version: i32, text: String) -> Self {
        let parsed = layout::parse(uri, &text);
        Self {
            version,
            text,
            parsed,
        }
    }
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let diagnostic = |source: &Source, message: &str, severity| Diagnostic {
            range: source_range(&self.text, source),
            severity: Some(severity),
            source: Some("myr".into()),
            message: message.into(),
            ..Diagnostic::default()
        };
        match &self.parsed {
            Ok(document) => document
                .warnings
                .iter()
                .map(|w| diagnostic(&w.source, &w.message, DiagnosticSeverity::WARNING))
                .collect(),
            Err(error) => vec![diagnostic(
                &error.source,
                &error.message,
                DiagnosticSeverity::ERROR,
            )],
        }
    }
    fn names(&self) -> Vec<(&str, &Source, &'static str)> {
        let Ok(document) = &self.parsed else {
            return vec![];
        };
        document
            .overrides
            .panes
            .iter()
            .map(|(name, pane)| (name.as_str(), &pane.source, "pane"))
            .chain(
                document
                    .overrides
                    .screens
                    .iter()
                    .map(|screen| (screen.name.value.as_str(), &screen.name.source, "screen")),
            )
            .collect()
    }
    pub fn symbols(&self) -> Value {
        let Ok(document) = &self.parsed else {
            return json!([]);
        };
        json!(self.names().into_iter().map(|(name, source, kind)| {
            let declaration = document.declarations.iter().find(|d| d.bytes.start <= source.bytes.start && d.bytes.end >= source.bytes.end).unwrap_or(source);
            json!({"name":name, "detail":kind, "kind":19, "range":source_range(&self.text, declaration), "selectionRange":source_range(&self.text, source)})
        }).collect::<Vec<_>>())
    }
    pub fn completion(&self, position: Position) -> Value {
        let Some(offset) = byte_offset(&self.text, position) else {
            return json!([]);
        };
        let Some(grid) = completion_context(&self.text[..offset]) else {
            return json!([]);
        };
        let words: &[&str] = if grid {
            &["empty"]
        } else {
            &["pane", "screen", "cols", "rows"]
        };
        let mut items = words
            .iter()
            .map(|word| json!({"label":word, "kind":14}))
            .collect::<Vec<_>>();
        if grid {
            for (name, _, kind) in self
                .names()
                .into_iter()
                .filter(|(_, _, kind)| *kind == "pane")
            {
                items.push(json!({"label":name, "kind":6, "detail":kind, "insertText":serde_json::to_string(name).unwrap()}));
            }
        }
        json!(items)
    }
    fn reference(&self, position: Position) -> Option<(&str, &Source, &str)> {
        let offset = byte_offset(&self.text, position)?;
        let document = self.parsed.as_ref().ok()?;
        for screen in &document.overrides.screens {
            if let Some(layout) = &screen.layout {
                for grid in std::iter::once(&layout.default)
                    .chain(layout.variants.iter().map(|(_, grid)| grid))
                {
                    for cell in grid.value.0.iter().flatten() {
                        if cell.source.bytes.contains(&offset) {
                            return Some((&cell.value, &cell.source, "pane"));
                        }
                    }
                }
            }
        }
        self.names()
            .into_iter()
            .find(|(_, source, _)| source.bytes.contains(&offset))
    }
    pub fn definition(&self, uri: &str, position: Position) -> Value {
        let Some((name, _, scope)) = self.reference(position) else {
            return Value::Null;
        };
        let Some((_, source, _)) = self
            .names()
            .into_iter()
            .find(|(candidate, _, kind)| *candidate == name && *kind == scope)
        else {
            return Value::Null;
        };
        json!({"uri":uri, "range":source_range(&self.text, source)})
    }
    pub fn hover(&self, position: Position) -> Value {
        let Some((name, source, kind)) = self.reference(position) else {
            return Value::Null;
        };
        let text = if name == "empty" {
            "Empty layout cell. It reserves space without placing a pane.".into()
        } else {
            format!(
                "{kind} {name}\n\nLayout reference or declaration. Widget settings are defined by the application."
            )
        };
        json!({"contents":{"kind":"plaintext", "value":text}, "range":source_range(&self.text, source)})
    }
}

fn completion_context(prefix: &str) -> Option<bool> {
    let mut chars = prefix.chars().peekable();
    let (mut objects, mut grids) = (0usize, 0usize);
    let (mut quote, mut line_comment, mut block_comment) = (None, false, false);
    while let Some(ch) = chars.next() {
        if line_comment {
            line_comment = ch != '\n';
            continue;
        }
        if block_comment {
            if ch == '*' && chars.peek() == Some(&'/') {
                chars.next();
                block_comment = false;
            }
            continue;
        }
        if let Some(end) = quote {
            if ch == '\\' {
                chars.next();
            } else if ch == end {
                quote = None;
            }
            continue;
        }
        match ch {
            '/' if chars.peek() == Some(&'/') => {
                chars.next();
                line_comment = true;
            }
            '/' if chars.peek() == Some(&'*') => {
                chars.next();
                block_comment = true;
            }
            '\'' | '"' => quote = Some(ch),
            '{' => objects += 1,
            '}' => objects = objects.saturating_sub(1),
            '[' if objects == 0 => grids += 1,
            ']' if objects == 0 => grids = grids.saturating_sub(1),
            _ => (),
        }
    }
    (quote.is_none() && !line_comment && !block_comment && objects == 0).then_some(grids > 0)
}

pub fn source_range(text: &str, source: &Source) -> Range {
    Range::new(
        position(text, source.bytes.start),
        position(text, source.bytes.end),
    )
}
fn position(text: &str, offset: usize) -> Position {
    let mut offset = offset.min(text.len());
    while !text.is_char_boundary(offset) {
        offset -= 1;
    }
    let before = &text[..offset];
    let line = before.bytes().filter(|&b| b == b'\n').count();
    let column = before
        .rsplit('\n')
        .next()
        .unwrap_or("")
        .trim_end_matches('\r')
        .encode_utf16()
        .count();
    Position::new(line as u32, column as u32)
}
fn byte_offset(text: &str, position: Position) -> Option<usize> {
    let mut start = 0;
    for _ in 0..position.line {
        start += text.get(start..)?.find('\n')? + 1;
    }
    let line = text
        .get(start..)?
        .split('\n')
        .next()?
        .trim_end_matches('\r');
    let mut units = 0;
    for (offset, ch) in line.char_indices() {
        if units == position.character {
            return Some(start + offset);
        }
        units += ch.len_utf16() as u32;
    }
    (units == position.character).then_some(start + line.len())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn completion_respects_json5_quotes_comments_and_grids() {
        for text in [
            "pane x {",
            "pane x {custom:[",
            "screen Main ['name",
            "// pane x",
            "/* comment",
            "pane x {s:'}'} // note",
        ] {
            assert_eq!(completion_context(text), None, "{text}");
        }
        assert_eq!(
            completion_context("pane x {s:'[\\\"'}\nscreen Main ["),
            Some(true)
        );
        assert_eq!(completion_context("// note\nscreen Main [x] "), Some(false));
        let document = OpenDocument::new(
            "file:///test.myr",
            1,
            "pane same {title:'A'}\nscreen same [same]".into(),
        );
        assert_eq!(
            document.definition("file:///test.myr", Position::new(1, 8))["range"]["start"]["line"],
            1
        );
    }
    #[test]
    fn positions_use_utf16_and_respect_crlf_and_eof() {
        let text = "a😀é\r\nrow\n";
        assert_eq!(position(text, 5), Position::new(0, 3));
        assert_eq!(position(text, 8), Position::new(0, 4));
        assert_eq!(byte_offset(text, Position::new(0, 3)), Some(5));
        assert_eq!(byte_offset(text, Position::new(0, 2)), None);
        assert_eq!(byte_offset(text, Position::new(1, 0)), Some(9));
        assert_eq!(position(text, text.len()), Position::new(2, 0));
        assert_eq!(byte_offset(text, Position::new(3, 0)), None);
    }
    #[test]
    fn parser_diagnostics_accept_custom_json5_and_clear_after_repair() {
        let valid = OpenDocument::new(
            "file:///test.myr",
            2,
            "pane records {custom:{nested:[0x2, 'hello',],},}\nscreen Main [records]".into(),
        );
        assert!(valid.diagnostics().is_empty());
        let invalid = OpenDocument::new("file:///test.myr", 3, "pane records {".into());
        assert_eq!(
            invalid.diagnostics()[0].severity,
            Some(DiagnosticSeverity::ERROR)
        );
        let warning = OpenDocument::new("file:///test.myr", 4, "pane records {}".into());
        assert_eq!(
            warning.diagnostics()[0].severity,
            Some(DiagnosticSeverity::WARNING)
        );
    }
    #[test]
    fn symbols_and_definition_follow_quoted_grid_references() {
        let document = OpenDocument::new(
            "file:///test.myr",
            1,
            "pane 'café 😀' {title:'A'}\nscreen Main ['café 😀' empty]".into(),
        );
        assert_eq!(document.symbols().as_array().unwrap().len(), 2);
        assert_eq!(
            document.definition("file:///test.myr", Position::new(1, 16))["range"]["start"]["character"],
            5
        );
        assert!(
            document.hover(Position::new(1, 24))["contents"]["value"]
                .as_str()
                .unwrap()
                .starts_with("Empty")
        );
        assert!(
            document
                .completion(Position::new(1, 13))
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["label"] == "café 😀")
        );
    }
}
