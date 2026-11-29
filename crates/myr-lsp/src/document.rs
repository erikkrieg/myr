use lsp_types::{Diagnostic, DiagnosticSeverity, Position, Range};
use myr_language::{self as layout, Document, Source, catalog::Catalog};
use serde_json::{Value, json};
use std::sync::Arc;

pub struct OpenDocument {
    pub version: i32,
    pub text: String,
    parsed: Document,
    parse_errors: Vec<layout::Error>,
    catalog: Option<Arc<Catalog>>,
}
impl OpenDocument {
    pub fn new(uri: &str, version: i32, text: String) -> Self {
        let parsed = layout::parse_recovering(uri, &text);
        Self {
            version,
            text,
            parsed: parsed.document,
            parse_errors: parsed.errors,
            catalog: None,
        }
    }
    pub fn with_catalog(mut self, catalog: Option<Arc<Catalog>>) -> Self {
        self.catalog = catalog;
        self
    }
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let diagnostic = |source: &Source, message: &str, severity| Diagnostic {
            range: source_range(&self.text, source),
            severity: Some(severity),
            source: Some("myr".into()),
            message: message.into(),
            ..Diagnostic::default()
        };
        let document = &self.parsed;
        let mut diagnostics: Vec<_> = self
            .parse_errors
            .iter()
            .map(|e| diagnostic(&e.source, &e.message, DiagnosticSeverity::ERROR))
            .collect();
        diagnostics.extend(
            layout::diagnostics::warnings(document, self.catalog.as_deref())
                .iter()
                .map(|warning| crate::diagnostics::warning(document, warning)),
        );
        if self.parse_errors.is_empty()
            && let Some(catalog) = &self.catalog
            && let Err(error) = catalog.resolve(document)
        {
            let source = if error.source.name == document.source {
                error.source.clone()
            } else {
                Source::rust(&document.source)
            };
            diagnostics.push(diagnostic(
                &source,
                &error.to_string(),
                DiagnosticSeverity::ERROR,
            ));
        }
        diagnostics
    }

    fn names(&self) -> Vec<(&str, &Source, &'static str)> {
        let document = &self.parsed;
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
            .chain(
                document
                    .overrides
                    .app
                    .as_ref()
                    .map(|app| ("app", &app.source, "application")),
            )
            .collect()
    }
    pub fn formatting(&self) -> Value {
        match layout::format(&self.parsed.source, &self.text) {
            Ok(text) if text != self.text => {
                json!([{"range":Range::new(Position::new(0,0), position(&self.text, self.text.len())),"newText":text}])
            }
            _ => json!([]),
        }
    }
    pub fn symbols(&self) -> Value {
        let document = &self.parsed;
        json!(self.names().into_iter().map(|(name, source, kind)| {
            let declaration = document.declarations.iter().find(|d| d.bytes.start <= source.bytes.start && d.bytes.end >= source.bytes.end).unwrap_or(source);
            let children = document.overrides.screens.iter().find(|s| &s.name.source == source)
                .and_then(|s| s.layout.as_ref()).map(|l| crate::groups::symbols(l, &self.text)).unwrap_or_default();
            json!({"name":name, "detail":kind, "kind":19, "range":source_range(&self.text, declaration), "selectionRange":source_range(&self.text, source), "children":children})
        }).collect::<Vec<_>>())
    }
    pub fn completion(&self, position: Position) -> Value {
        let Some(offset) = byte_offset(&self.text, position) else {
            return json!([]);
        };
        if let Some((path, value)) = declaration_completion_context(&self.text[..offset], "app") {
            return self.app_completion(&path, value);
        }
        if let Some((path, value)) = declaration_completion_context(&self.text[..offset], "screen")
        {
            if path.is_empty() && !value {
                return json!([
                    {"label":"title","kind":10},
                    {"label":"panes","kind":10},
                    {"label":"floating","kind":10,"documentation":FLOATING_HELP},
                ]);
            }
            if path == ["floating"] && value {
                let mut names = std::collections::BTreeSet::new();
                names.extend(
                    self.names()
                        .into_iter()
                        .filter(|(_, _, kind)| *kind == "pane")
                        .map(|(name, _, _)| name),
                );
                if let Some(catalog) = &self.catalog {
                    names.extend(
                        catalog
                            .panes
                            .iter()
                            .map(|p| p.definition.name.value.as_str()),
                    );
                }
                return json!(names.into_iter().map(|name| json!({"label":name,"kind":6,"insertText":serde_json::to_string(name).unwrap()})).collect::<Vec<_>>());
            }
        }
        if grid_sizing_context(&self.text[..offset]) {
            return json!(GRID_FIELDS.iter().map(|(name, description)|
                json!({"label":name,"kind":10,"documentation":description})
            ).collect::<Vec<_>>());
        }
        if let Some((pane, path)) = self.setting_context(offset, false)
            && let Some(metadata) = self.catalog.as_ref().and_then(|c| c.pane(&pane))
        {
            return json!(metadata.settings.iter().filter(|s| s.path.len() == path.len()+1 && s.path.starts_with(&path)).map(|s| {
                    let key = s.path.last().unwrap();
                    json!({"label":key,"kind":10,"documentation":s.description,"detail":format!("{:?}",s.kind),"insertText":serde_json::to_string(key).unwrap()})
                }).collect::<Vec<_>>());
        }
        let Some(grid) = completion_context(
            &self.text[self
                .parsed
                .declarations
                .iter()
                .filter(|s| s.bytes.start <= offset)
                .map(|s| s.bytes.start)
                .next_back()
                .unwrap_or(0)..offset],
        ) else {
            return json!([]);
        };
        let words: &[&str] = if grid {
            &["empty", "group"]
        } else {
            &["app", "pane", "screen", "cols", "rows"]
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
        if grid {
            for name in crate::groups::completions(&self.text, offset) {
                items.push(json!({"label":name,"kind":3,"detail":"local grid group","insertText":serde_json::to_string(&name).unwrap()}));
            }
        }
        if grid && let Some(catalog) = &self.catalog {
            for pane in &catalog.panes {
                let name = &pane.definition.name.value;
                if !items.iter().any(|item| item["label"] == *name) {
                    items.push(json!({"label":name,"kind":6,"detail":"inherited pane","documentation":pane.description,"insertText":serde_json::to_string(name).unwrap()}));
                }
            }
        }
        json!(items)
    }
    fn app_completion(&self, path: &[String], value: bool) -> Value {
        let mut items = vec![];
        if value && path == ["startScreen"] {
            let mut names = std::collections::BTreeSet::new();
            names.extend(self.parsed.overrides.screens.iter().map(|s| &s.name.value));
            if let Some(catalog) = &self.catalog {
                names.extend(catalog.screens.iter().map(|s| &s.name.value));
            }
            items.extend(names.into_iter().map(|name| json!({"label":name,"kind":12,"insertText":serde_json::to_string(name).unwrap()})));
            items.push(json!({"label":"null","kind":12,"documentation":"Use the host's default initial screen"}));
        } else if value {
            if let Some(setting) = self
                .catalog
                .as_ref()
                .and_then(|c| c.app_settings.iter().find(|s| s.path == path))
            {
                items.extend(setting.choices.iter().map(|choice| json!({"label":choice,"kind":12,"insertText":serde_json::to_string(choice).unwrap()})));
            }
        } else {
            if path.is_empty() {
                items.push(json!({"label":"startScreen","kind":10,"documentation":layout::catalog::START_SCREEN_HELP}));
            }
            if let Some(catalog) = &self.catalog {
                items.extend(catalog.app_settings.iter().filter(|s| s.path.len() == path.len()+1 && s.path.starts_with(path)).map(|s| {
                    let key = s.path.last().unwrap();
                    json!({"label":key,"kind":10,"documentation":s.description,"insertText":serde_json::to_string(key).unwrap()})
                }));
            }
        }
        json!(items)
    }
    fn setting_context(&self, offset: usize, value: bool) -> Option<(String, Vec<String>)> {
        let document = &self.parsed;
        for (name, pane) in &document.overrides.panes {
            let object = layout::editing::options_after(document, &pane.source).ok()??;
            if object.source.bytes.contains(&offset) {
                return Some((name.clone(), option_path(&object, offset, value)));
            }
        }
        for screen in &document.overrides.screens {
            if let Some(object) = layout::editing::options_after(document, &screen.name.source)
                .ok()
                .flatten()
                && let Some(panes) = object.optional("panes")
            {
                for (name, settings) in panes.fields().ok()? {
                    if settings.source.bytes.contains(&offset) {
                        return Some((name.clone(), option_path(settings, offset, value)));
                    }
                }
            }
        }
        None
    }
    fn reference(&self, position: Position) -> Option<(&str, &Source, &str)> {
        let offset = byte_offset(&self.text, position)?;
        let document = &self.parsed;
        if let Some(start) = document
            .overrides
            .app
            .as_ref()
            .and_then(|a| a.value.optional("startScreen"))
            && start.source.bytes.contains(&offset)
            && let myr_layout::Value::String(name) = &start.value
        {
            return Some((name, &start.source, "screen"));
        }
        for screen in &document.overrides.screens {
            if let Some(names) = &screen.settings.floating {
                for name in &names.value {
                    if name.source.bytes.contains(&offset) {
                        return Some((&name.value, &name.source, "pane"));
                    }
                }
            }
            if let Some(layout) = &screen.layout {
                for grid in layout::grids(layout) {
                    for cell in grid.value.cells.iter().flatten() {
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
        if let Some(group) = byte_offset(&self.text, position)
            .and_then(|o| crate::groups::reference(&self.parsed, o))
        {
            return json!({"uri":uri,"range":source_range(&self.text,&group.group.name.source)});
        }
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
    pub fn references(&self, uri: &str, position: Position, include_declaration: bool) -> Value {
        let Some(offset) = byte_offset(&self.text, position) else {
            return json!([]);
        };
        let mut sources = vec![];
        if let Some(group) = crate::groups::reference(&self.parsed, offset) {
            if include_declaration {
                sources.push(&group.group.name.source);
            }
            sources.extend(
                group
                    .grid
                    .cells
                    .iter()
                    .flatten()
                    .filter(|c| c.value == group.group.name.value)
                    .map(|c| &c.source),
            );
        } else if let Some((name, _, kind)) = self.reference(position) {
            if include_declaration {
                sources.extend(
                    self.names()
                        .into_iter()
                        .filter(|(n, _, k)| *n == name && *k == kind)
                        .map(|(_, s, _)| s),
                );
            }
            if kind == "pane" {
                for screen in &self.parsed.overrides.screens {
                    if let Some(layout) = &screen.layout {
                        for grid in layout::grids(layout) {
                            if !grid.value.groups.iter().any(|g| g.name.value == name) {
                                sources.extend(
                                    grid.value
                                        .cells
                                        .iter()
                                        .flatten()
                                        .filter(|c| c.value == name)
                                        .map(|c| &c.source),
                                );
                            }
                        }
                    }
                    if let Some(floating) = &screen.settings.floating {
                        sources.extend(
                            floating
                                .value
                                .iter()
                                .filter(|n| n.value == name)
                                .map(|n| &n.source),
                        );
                    }
                }
            } else if kind == "screen"
                && let Some(start) = self
                    .parsed
                    .overrides
                    .app
                    .as_ref()
                    .and_then(|a| a.value.optional("startScreen"))
                && matches!(&start.value, myr_layout::Value::String(n) if n == name)
            {
                sources.push(&start.source);
            }
        }
        sources.sort_by_key(|s| s.bytes.start);
        sources.dedup_by_key(|s| s.bytes.start);
        json!(
            sources
                .into_iter()
                .map(|s| json!({"uri":uri,"range":source_range(&self.text,s)}))
                .collect::<Vec<_>>()
        )
    }
    pub fn hover(&self, position: Position) -> Value {
        if let Some(group) = byte_offset(&self.text, position)
            .and_then(|o| crate::groups::reference(&self.parsed, o))
        {
            return json!({"contents":{"kind":"plaintext","value":format!("group {}\n\nLocal to this grid. Geometry only; no widget or focus stop. Child variants use the allocated rectangle, first match wins.",group.group.name.value)},"range":source_range(&self.text,group.source)});
        }
        if let Some(offset) = byte_offset(&self.text, position) {
            for screen in &self.parsed.overrides.screens {
                if let Some(layout) = &screen.layout {
                    for grid in layout::grids(layout) {
                        if let Some(sizing) = &grid.value.sizing
                            && sizing.source.bytes.contains(&offset)
                        {
                            return json!({"contents":{"kind":"plaintext","value":format!("Grid sizing\n{}",
                                GRID_FIELDS.iter().map(|(key, help)| format!("{key}: {help}")).collect::<Vec<_>>().join("\n"))},
                                "range":source_range(&self.text, &sizing.source)});
                        }
                    }
                }
            }
        }
        if let Some(offset) = byte_offset(&self.text, position)
            && let Some(app) = &self.parsed.overrides.app
            && app.value.source.bytes.contains(&offset)
        {
            let path = option_path(&app.value, offset, true);
            if let Some(catalog) = &self.catalog
                && let Ok(value) = catalog.explain_app(&self.parsed, &path)
            {
                return json!({"contents":{"kind":"plaintext","value":format!("{}\n{} ({:?}, {})", value.description.unwrap_or_default(), value.value, value.layer, value.source)}});
            }
            if path == ["startScreen"] {
                return json!({"contents":{"kind":"plaintext","value":layout::catalog::START_SCREEN_HELP}});
            }
        }
        if let Some(catalog) = &self.catalog
            && let Some(offset) = byte_offset(&self.text, position)
            && let Some((pane, path)) = self.setting_context(offset, true)
            && !path.is_empty()
            && self.parse_errors.is_empty()
        {
            let document = &self.parsed;
            let mut lines = vec![];
            if let Some(setting) = catalog
                .pane(&pane)
                .and_then(|p| p.settings.iter().find(|s| s.path == path))
            {
                lines.push(setting.description.clone());
            }
            for screen in &catalog.screens {
                if let Ok(value) = catalog.explain(document, &screen.name.value, &pane, &path) {
                    lines.push(format!(
                        "{}: {} ({:?}, {})",
                        value.screen, value.value, value.layer, value.source
                    ));
                }
            }
            if !lines.is_empty() {
                return json!({"contents":{"kind":"plaintext","value":lines.join("\n")}});
            }
        }
        let Some((name, source, kind)) = self.reference(position) else {
            return Value::Null;
        };
        let text = if name == "empty" {
            "Empty layout cell. It reserves space without placing a pane.".into()
        } else if let Some(pane) = self.catalog.as_ref().and_then(|c| c.pane(name)) {
            format!("{kind} {name}\n\n{}", pane.description)
        } else {
            format!(
                "{kind} {name}\n\nLayout reference or declaration. Widget settings are defined by the application."
            )
        };
        json!({"contents":{"kind":"plaintext", "value":text}, "range":source_range(&self.text, source)})
    }
}

// Shared lexer tokens keep completion available while the JSON5 object is unfinished.
fn declaration_completion_context(prefix: &str, declaration: &str) -> Option<(Vec<String>, bool)> {
    use layout::syntax::{Kind, tokens};
    struct Frame {
        delimiter: char,
        settings: bool,
        path: Vec<String>,
        key: Option<String>,
        value: bool,
    }
    let mut stack: Vec<Frame> = vec![];
    let mut previous = "";
    let mut before_previous = "";
    for token in tokens(prefix) {
        let text = token.text(prefix);
        if token.bytes.end == prefix.len()
            && matches!(token.kind, Kind::LineComment | Kind::BlockComment)
        {
            return None;
        }
        if token.trivia() {
            continue;
        }
        match text {
            "{" | "[" => {
                let mut path = vec![];
                let settings = if let Some(parent) = stack.last() {
                    path = parent.path.clone();
                    if let Some(key) = &parent.key {
                        path.push(key.clone());
                    }
                    parent.settings
                        && parent.value
                        && parent.key.is_some()
                        && (text == "{" || (declaration == "screen" && path == ["floating"]))
                } else {
                    text == "{"
                        && if declaration == "app" {
                            previous == "app"
                        } else {
                            before_previous == "screen"
                        }
                };
                stack.push(Frame {
                    delimiter: text.chars().next().unwrap(),
                    settings,
                    path,
                    key: None,
                    value: false,
                });
            }
            "}" | "]" => {
                stack.pop();
            }
            ":" => {
                if let Some(frame) = stack.last_mut() {
                    frame.value = true;
                }
            }
            "," => {
                if let Some(frame) = stack.last_mut() {
                    frame.key = None;
                    frame.value = false;
                }
            }
            _ => {
                if let Some(frame) = stack.last_mut()
                    && frame.delimiter == '{'
                    && !frame.value
                {
                    frame.key = token.name(prefix);
                }
            }
        }
        before_previous = previous;
        previous = text;
    }
    let frame = stack.pop()?;
    if !frame.settings {
        return None;
    }
    let mut path = frame.path;
    if frame.value {
        path.push(frame.key?);
    }
    Some((path, frame.value || frame.delimiter == '['))
}

const FLOATING_HELP: &str = "Optional panes, initially closed. Open through :panes or an application action. Inherits when omitted; [] clears. Must not also appear in a grid variant.";

const GRID_FIELDS: &[(&str, &str)] = &[
    (
        "columns",
        "One track per column: positive fixed cell count or weighted remainder, e.g. '1fr'. Defaults to equal flexible tracks.",
    ),
    (
        "rows",
        "One track per row: positive fixed cell count or weighted remainder, e.g. '1fr'. Defaults to equal flexible tracks.",
    ),
    (
        "columnGap",
        "Cells between columns; defaults to zero. Spanning panes include internal gaps.",
    ),
    (
        "rowGap",
        "Cells between rows; defaults to zero. Spanning panes include internal gaps.",
    ),
];
fn grid_sizing_context(prefix: &str) -> bool {
    use myr_language::syntax::{Kind, tokens};
    let mut stack = vec![];
    let mut previous = "";
    for token in tokens(prefix) {
        let text = token.text(prefix);
        if token.bytes.end == prefix.len() {
            match token.kind {
                Kind::LineComment | Kind::BlockComment => return false,
                Kind::Quoted if text.len() < 2 || !text.ends_with(text.chars().next().unwrap()) => {
                    return false;
                }
                _ => (),
            }
        }
        if token.trivia() {
            continue;
        }
        match text {
            "[" => stack.push(('[', false)),
            "{" => {
                let sizing = !stack.is_empty()
                    && stack.iter().all(|(delimiter, _)| *delimiter == '[')
                    && previous == "[";
                stack.push(('{', sizing));
            }
            "]" | "}" => {
                stack.pop();
            }
            _ => (),
        }
        previous = text;
    }
    stack.last() == Some(&('{', true))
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

fn option_path(node: &myr_layout::Options, offset: usize, value: bool) -> Vec<String> {
    if let Ok(fields) = node.fields() {
        for (key, child) in fields {
            if child.source.bytes.contains(&offset) && (value || child.fields().is_ok()) {
                let mut path = vec![key.clone()];
                path.extend(option_path(child, offset, value));
                return path;
            }
        }
    }
    vec![]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nested_groups_have_local_definitions_references_symbols_and_hover() {
        let text = "pane a {title:'A'}\npane b {title:'B'}\nscreen one [work group work [local group local [a]]]\nscreen two [work group work [local group local [b]]]";
        let doc = OpenDocument::new("file:///user.myr", 1, text.into());
        assert!(doc.diagnostics().is_empty());
        for (usage, declaration) in [
            (
                text.find("[work").unwrap() + 1,
                text.find("group work").unwrap() + 6,
            ),
            (
                text.rfind("[work").unwrap() + 1,
                text.rfind("group work").unwrap() + 6,
            ),
            (
                text.find("[local").unwrap() + 1,
                text.find("group local").unwrap() + 6,
            ),
            (
                text.rfind("[local").unwrap() + 1,
                text.rfind("group local").unwrap() + 6,
            ),
        ] {
            let at = position(text, usage);
            let def = doc.definition("file:///user.myr", at);
            assert_eq!(def["range"]["start"], json!(position(text, declaration)));
            let refs = doc.references("file:///user.myr", at, true);
            assert_eq!(refs.as_array().unwrap().len(), 2);
            assert_eq!(refs[0]["range"]["start"], json!(at));
            assert_eq!(
                refs[1]["range"]["start"],
                json!(position(text, declaration))
            );
            assert_eq!(
                doc.references("file:///user.myr", at, false)
                    .as_array()
                    .unwrap()
                    .len(),
                1
            );
            assert!(
                doc.hover(at)["contents"]["value"]
                    .as_str()
                    .unwrap()
                    .contains("allocated rectangle")
            );
        }
        let defs = doc.symbols();
        let screen = defs
            .as_array()
            .unwrap()
            .iter()
            .find(|s| s["name"] == "one")
            .unwrap();
        assert_eq!(screen["children"][0]["name"], "work");
        assert_eq!(screen["children"][0]["children"][0]["name"], "local");
        let leaf = position(text, text.find("[a]").unwrap() + 1);
        assert_eq!(
            doc.definition("file:///user.myr", leaf)["range"]["start"],
            json!(position(text, text.find("a {").unwrap()))
        );
        assert_eq!(
            doc.references("file:///user.myr", leaf, true)
                .as_array()
                .unwrap()
                .len(),
            2
        );
        assert!(!doc.formatting().as_array().unwrap().is_empty());
    }
    #[test]
    fn incomplete_nested_grids_complete_only_local_groups_and_sizing() {
        for (text, offset, present, absent) in [
            (
                "screen x [wo group work [a] group side [b]",
                12,
                "work",
                "a",
            ),
            (
                "screen x [work group work [lo group local [a]",
                28,
                "local",
                "work",
            ),
            ("screen x [work group work [{ col", 32, "columns", "work"),
        ] {
            let doc = OpenDocument::new("user.myr", 1, text.into());
            let items = doc.completion(position(text, offset.min(text.len())));
            let items = items.as_array().unwrap();
            assert!(
                items.iter().any(|i| i["label"] == present),
                "{text}: {items:?}"
            );
            assert!(
                !items.iter().any(|i| i["label"] == absent),
                "{text}: {items:?}"
            );
        }
        let text = "screen x [work group work [{rows:[3,'1fr']} a\nb]]";
        let doc = OpenDocument::new("user.myr", 1, text.into());
        assert!(
            doc.hover(position(text, text.find("rows").unwrap()))["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("Grid sizing")
        );
    }
    #[test]
    fn case_warnings_use_shared_catalog_analysis_and_clear_after_exact_override() {
        use myr_layout::*;
        let app = ApplicationDefinition::new(
            PaneCatalog::new(vec![PaneSpec {
                name: "records".to_owned().into(),
                minimum: Size::new(1, 1),
                widget: Options::default(),
                defaults: PanePatch::default(),
            }])
            .unwrap(),
            vec![ScreenSpec::new(
                "Issues",
                LayoutSpec::new(GridSpec::rows(&[&["records"]])),
            )],
        );
        let catalog = Arc::new(Catalog::new("Synthetic", &app));
        let text = "screen issues [records]";
        let parsed = layout::parse("file:///user.myr", text).unwrap();
        let shared = layout::diagnostics::warnings(&parsed, Some(&catalog));
        let doc = OpenDocument::new("file:///user.myr", 1, text.into())
            .with_catalog(Some(catalog.clone()));
        let diagnostics = doc.diagnostics();
        assert_eq!(diagnostics.len(), 1);
        assert_eq!(diagnostics[0].severity, Some(DiagnosticSeverity::WARNING));
        assert!(diagnostics[0].message.starts_with(&shared[0].message));
        assert_eq!(diagnostics[0].range, source_range(text, &shared[0].source));
        assert!(
            diagnostics[0]
                .message
                .contains("application catalog \"Synthetic\"")
        );
        let repaired =
            OpenDocument::new("file:///user.myr", 2, "screen Issues {title:'Mine'}".into())
                .with_catalog(Some(catalog.clone()));
        assert!(repaired.diagnostics().is_empty());
        let invalid =
            OpenDocument::new("file:///user.myr", 3, "pane Records {title:'typo'}".into())
                .with_catalog(Some(catalog));
        let diagnostics = invalid.diagnostics();
        assert_eq!(diagnostics.len(), 2);
        assert_eq!(diagnostics[0].severity, Some(DiagnosticSeverity::WARNING));
        assert_eq!(diagnostics[1].severity, Some(DiagnosticSeverity::ERROR));
    }
    #[test]
    fn floating_completion_references_and_diagnostics_share_screen_membership() {
        use myr_layout::*;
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
        let app = ApplicationDefinition::new(
            panes,
            vec![ScreenSpec::new(
                "home",
                LayoutSpec::new(GridSpec::rows(&[&["records"]])),
            )],
        );
        let catalog = Arc::new(Catalog::new("Synthetic", &app));
        for (text, expected) in [
            ("screen home {flo", "floating"),
            ("screen home {floating:[", "notes"),
            ("screen 'home' {floating:['no", "notes"),
            ("screen home {floating:['records', ", "notes"),
        ] {
            let doc =
                OpenDocument::new("user.myr", 1, text.into()).with_catalog(Some(catalog.clone()));
            assert!(
                doc.completion(position(text, text.len()))
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["label"] == expected),
                "{text}"
            );
        }
        for text in [
            "screen home {floating:[ // comment",
            "pane notes {floating:[",
            "screen home {panes:{notes:{custom:[",
        ] {
            let doc =
                OpenDocument::new("user.myr", 1, text.into()).with_catalog(Some(catalog.clone()));
            assert!(
                !doc.completion(position(text, text.len()))
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["label"] == "notes"),
                "{text}"
            );
        }
        let text = "pane notes {title:'notes'}\nscreen home {floating:['notes']}";
        let doc = OpenDocument::new("user.myr", 1, text.into()).with_catalog(Some(catalog.clone()));
        assert!(doc.diagnostics().is_empty());
        let at = position(text, text.rfind("notes").unwrap());
        assert_eq!(doc.definition("user.myr", at)["range"]["start"]["line"], 0);
        assert!(
            doc.hover(at)["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("pane notes")
        );
        for (name, message) in [
            ("records", "both grid and floating"),
            ("missing", "Unknown floating pane"),
        ] {
            let text = format!("screen home {{floating:['{name}']}}");
            let doc =
                OpenDocument::new("user.myr", 2, text.clone()).with_catalog(Some(catalog.clone()));
            let diagnostic = &doc.diagnostics()[0];
            assert!(diagnostic.message.contains(message));
            assert_eq!(
                diagnostic.range.start,
                position(&text, text.find('\'').unwrap())
            );
        }
    }
    #[test]
    fn sizing_completion_hover_diagnostics_and_references_share_the_parser() {
        let draft = "screen home [ { col";
        let document = OpenDocument::new("file:///sized.myr", 1, draft.into());
        let choices = document.completion(Position::new(0, draft.len() as u32));
        assert_eq!(choices.as_array().unwrap().len(), 4);
        assert!(
            choices
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["label"] == "columnGap")
        );
        let text = "pane a {}\nscreen home [{columns:[24, '1fr'], columnGap:2}\n a empty]";
        let document = OpenDocument::new("file:///sized.myr", 2, text.into());
        assert!(
            document.hover(Position::new(1, 16))["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("fixed cell count")
        );
        assert_eq!(
            document.definition("file:///sized.myr", Position::new(2, 1))["range"]["start"]["line"],
            0
        );
        assert!(
            document
                .completion(Position::new(2, 1))
                .as_array()
                .unwrap()
                .iter()
                .any(|c| c["label"] == "a")
        );
        let invalid = OpenDocument::new(
            "file:///sized.myr",
            3,
            "screen home [{columns:[0]} a]".into(),
        );
        assert_eq!(invalid.diagnostics()[0].range.start.character, 23);
        assert!(invalid.diagnostics()[0].message.contains("positive"));
        assert!(!grid_sizing_context("screen home [{columns:['"));
        assert!(!grid_sizing_context("pane x {custom:[{"));
    }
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
    #[test]
    fn nested_catalog_keeps_inherited_leaves_available_without_exposing_groups_as_panes() {
        use myr_layout::*;
        let app = ApplicationDefinition::new(
            PaneCatalog::new(vec![PaneSpec {
                name: "records".to_owned().into(),
                minimum: Size::new(1, 1),
                widget: Default::default(),
                defaults: Default::default(),
            }])
            .unwrap(),
            vec![ScreenSpec::new(
                "home",
                LayoutSpec::new(GridSpec::rows(&[&["work"]]).with_group(GroupSpec::new(
                    "work",
                    LayoutSpec::new(GridSpec::rows(&[&["records"]])),
                ))),
            )],
        );
        let json = Catalog::new("Synthetic", &app).to_json().unwrap();
        let decoded: Catalog = serde_json::from_str(&json).unwrap();
        decoded.validate().unwrap();
        let catalog = Arc::new(decoded);
        let text = "screen home {panes:{records:{title:'Mine'}}}";
        let document =
            OpenDocument::new("user.myr", 1, text.into()).with_catalog(Some(catalog.clone()));
        assert!(document.diagnostics().is_empty());
        let draft = "screen home [";
        let completions =
            OpenDocument::new("user.myr", 1, draft.into()).with_catalog(Some(catalog.clone()));
        let completion = completions.completion(position(draft, draft.len()));
        let items = completion.as_array().unwrap();
        assert!(items.iter().any(|c| c["label"] == "records"));
        assert!(!items.iter().any(|c| c["label"] == "work"));
        let hover = document.hover(position(text, text.find("Mine").unwrap()));
        assert!(
            hover["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("UserScreen")
        );
        let duplicate =
            OpenDocument::new("user.myr", 2, "screen home {floating:['records']}".into())
                .with_catalog(Some(catalog.clone()));
        assert!(
            duplicate
                .diagnostics()
                .iter()
                .any(|d| d.message.contains("both grid and floating"))
        );
        let unknown = OpenDocument::new("user.myr", 3, "screen home [work]".into())
            .with_catalog(Some(catalog));
        assert!(
            unknown
                .diagnostics()
                .iter()
                .any(|d| d.message.contains("Unknown pane"))
        );
    }
    #[test]
    fn explicit_catalog_completes_inherited_panes_and_explains_declared_settings() {
        use myr_layout::*;
        let app = ApplicationDefinition {
            settings: Default::default(),
            panes: PaneCatalog::new(vec![PaneSpec {
                name: "records".to_owned().into(),
                minimum: Size::new(1, 1),
                widget: Options::object([("wrap", true.into())]),
                defaults: PanePatch::default(),
            }])
            .unwrap(),
            screens: vec![ScreenSpec::new(
                "home",
                LayoutSpec::new(GridSpec::rows(&[&["records"]])),
            )],
        };
        let mut catalog = Catalog::new("Synthetic", &app);
        catalog.panes[0].description = "Records from the application".into();
        catalog.panes[0].settings.push(layout::catalog::Setting {
            path: vec!["wrap".into()],
            description: "Wrap long lines".into(),
            kind: Some(layout::catalog::Kind::Boolean),
            choices: vec![],
        });
        let catalog = Arc::new(catalog);
        let inherited = OpenDocument::new("user.myr", 1, "screen home [records]".into())
            .with_catalog(Some(catalog.clone()));
        assert!(inherited.diagnostics().is_empty());
        assert!(
            inherited
                .completion(Position::new(0, 13))
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["label"] == "records" && v["detail"] == "inherited pane")
        );
        let text = "pane records {wrap:false}";
        let document =
            OpenDocument::new("user.myr", 2, text.into()).with_catalog(Some(catalog.clone()));
        let hover = document.hover(position(text, text.find("false").unwrap() + 1));
        let hover = hover["contents"]["value"].as_str().unwrap();
        assert!(
            hover.contains("Wrap long lines")
                && hover.contains("UserPane")
                && hover.contains("false"),
            "{hover}"
        );
        assert!(
            document
                .completion(Position::new(0, 14))
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["label"] == "wrap")
        );
        let bad = OpenDocument::new("user.myr", 3, "pane records {wrap:'no'}".into())
            .with_catalog(Some(catalog));
        assert!(
            bad.diagnostics()
                .iter()
                .any(|d| d.message.contains("Boolean"))
        );
    }
    #[test]
    fn incomplete_edit_keeps_valid_symbols_and_local_completions() {
        let text = "pane before {title:'before'}\npane broken {value:\npane after {title:'after'}\nscreen home [before after]";
        let document = OpenDocument::new("file:///draft.myr", 1, text.into());
        assert_eq!(document.diagnostics().len(), 1);
        assert_eq!(document.symbols().as_array().unwrap().len(), 3);
        assert!(
            document
                .completion(Position::new(3, 13))
                .as_array()
                .unwrap()
                .iter()
                .any(|v| v["label"] == "after")
        );
        assert_eq!(
            document.definition("file:///draft.myr", Position::new(3, 21))["range"]["start"]["line"],
            2
        );
    }
    #[test]
    fn app_settings_have_contextual_completion_hover_symbols_and_validation() {
        let panes = myr_layout::PaneCatalog::new(vec![myr_layout::PaneSpec {
            name: "records".to_owned().into(),
            minimum: myr_layout::Size::new(1, 1),
            widget: Default::default(),
            defaults: Default::default(),
        }])
        .unwrap();
        let declarations = layout::parse(
            "embedded.myr",
            "app {startScreen:'home', banner:'App', custom:{mode:'compact'}} screen home [records]",
        )
        .unwrap();
        let app =
            myr_layout::ApplicationDefinition::from_declarations(&panes, &declarations.overrides)
                .unwrap();
        let mut catalog = Catalog::new("Synthetic", &app);
        catalog.app_settings = vec![
            layout::catalog::Setting {
                path: vec!["banner".into()],
                description: "Workspace title".into(),
                kind: Some(layout::catalog::Kind::String),
                choices: vec![],
            },
            layout::catalog::Setting {
                path: vec!["custom".into(), "mode".into()],
                description: "Density".into(),
                kind: Some(layout::catalog::Kind::String),
                choices: vec!["compact".into(), "relaxed".into()],
            },
        ];
        let catalog = Arc::new(catalog);
        for (draft, label) in [
            ("app { ban", "banner"),
            ("app {", "startScreen"),
            ("app {custom: {mo", "mode"),
            ("app {startScreen: ", "home"),
            ("app {custom: {mode: ", "relaxed"),
        ] {
            let document =
                OpenDocument::new("user.myr", 1, draft.into()).with_catalog(Some(catalog.clone()));
            assert!(
                document
                    .completion(position(draft, draft.len()))
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|c| c["label"] == label),
                "{draft}"
            );
        }
        for draft in [
            "app { // ban",
            "app { /* ban",
            "pane custom {banner:",
            "app {custom: [",
        ] {
            assert!(
                declaration_completion_context(draft, "app").is_none(),
                "{draft}"
            );
        }
        let text = "app {banner:'Mine', startScreen:'local'}\nscreen local [records]";
        let document =
            OpenDocument::new("user.myr", 2, text.into()).with_catalog(Some(catalog.clone()));
        assert!(document.diagnostics().is_empty());
        assert!(
            document
                .symbols()
                .as_array()
                .unwrap()
                .iter()
                .any(|s| s["name"] == "app")
        );
        let hover = document.hover(position(text, text.find("Mine").unwrap()));
        let hover = hover["contents"]["value"].as_str().unwrap();
        assert!(
            hover.contains("Workspace title") && hover.contains("User") && hover.contains("Mine"),
            "{hover}"
        );
        assert_eq!(
            document.definition("user.myr", position(text, text.find("local").unwrap()))["range"]["start"]
                ["line"],
            1
        );
        let hover = document.hover(position(text, text.find("local").unwrap()));
        assert!(
            hover["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("startup")
        );
        let bad = OpenDocument::new("user.myr", 3, "app {startScreen:'missing'}".into())
            .with_catalog(Some(catalog.clone()));
        assert!(
            bad.diagnostics()[0]
                .message
                .contains("Unknown start screen")
        );
        assert_eq!(bad.diagnostics()[0].range.start.character, 17);
        let bad = OpenDocument::new("user.myr", 4, "app {banner:false}".into())
            .with_catalog(Some(catalog));
        assert!(bad.diagnostics()[0].message.contains("String"));
    }
}
