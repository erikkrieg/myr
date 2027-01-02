mod hover;
use lsp_types::{Diagnostic, Position, Range};
use myr_language::{self as layout, Document, Source, catalog::Catalog};
use serde_json::{Value, json};
use std::sync::Arc;

pub struct OpenDocument {
    pub version: i32,
    pub text: String,
    parsed: Document,
    parse_errors: Vec<layout::Error>,
    catalog: Option<Arc<Catalog>>,
    snapshot: crate::snapshot::Snapshot,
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
            snapshot: Default::default(),
        }
    }
    pub fn set_source(&mut self, source: &crate::snapshot::CatalogFile) {
        self.catalog = source.catalog.clone();
        self.snapshot = source.snapshot();
    }
    #[cfg(test)]
    pub fn with_catalog(mut self, catalog: Option<Arc<Catalog>>) -> Self {
        self.set_catalog(catalog);
        self
    }
    #[cfg(test)]
    pub fn set_catalog(&mut self, catalog: Option<Arc<Catalog>>) {
        self.catalog = catalog;
        self.snapshot = Default::default();
    }
    pub fn diagnostics(&self) -> Vec<Diagnostic> {
        let document = &self.parsed;
        let mut diagnostics: Vec<_> = self
            .parse_errors
            .iter()
            .map(|error| crate::diagnostics::error(document, error))
            .collect();
        diagnostics.extend(
            layout::diagnostics::warnings(document, self.catalog.as_deref())
                .iter()
                .map(|warning| crate::diagnostics::warning(document, warning)),
        );
        if self.parse_errors.is_empty() {
            let result = match &self.catalog {
                Some(catalog) => self.snapshot.resolve(catalog, document).map(drop),
                None => layout::diagnostics::validate_local(document),
            };
            if let Err(error) = result {
                diagnostics.push(crate::diagnostics::error(document, &error));
            }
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
            json!({"name":name, "detail":kind, "kind":19, "range":source_range(&self.text, declaration), "selectionRange":source_range(&self.text, source)})
        }).collect::<Vec<_>>())
    }
    pub fn completion(&self, position: Position) -> Value {
        let Some(offset) = byte_offset(&self.text, position) else {
            return json!([]);
        };
        let Some((target, range)) = completion_site(&self.parsed, offset) else {
            return json!([]);
        };
        let mut items = match target {
            Completion::App(path, value) => self.app_completion(&path, value),
            Completion::Pane(name, path, value) => self.pane_completion(&name, &path, value),
            Completion::Screen(path, value) => self.screen_completion(&path, value),
            Completion::Grid => {
                let mut items = self.pane_names();
                items.insert(0, json!({"label":"empty","kind":14}));
                Value::Array(items)
            }
            Completion::Keywords => {
                json!(
                    ["app", "pane", "screen", "cols", "rows"]
                        .map(|word| json!({"label":word,"kind":14}))
                )
            }
        };
        for item in items.as_array_mut().unwrap() {
            let text = item.get("insertText").unwrap_or(&item["label"]);
            item["textEdit"] = json!({"range":range,"newText":text});
        }
        items
    }

    fn screen_completion(&self, path: &[String], value: bool) -> Value {
        if path.is_empty() && !value {
            return json!([
                {"label":"title","kind":10},
                {"label":"backToParent","kind":10,"documentation":layout::catalog::BACK_TO_PARENT_HELP},
                {"label":"panes","kind":10},
                {"label":"floating","kind":10,"documentation":FLOATING_HELP},
            ]);
        }
        if path == ["backToParent"] && value {
            return json!(boolean_items());
        }
        if (path == ["floating"] && value) || (path == ["panes"] && !value) {
            return Value::Array(self.pane_names());
        }
        if let [panes, name, rest @ ..] = path
            && panes == "panes"
        {
            return self.pane_completion(name, rest, value);
        }
        json!([])
    }

    fn pane_completion(&self, name: &str, path: &[String], value: bool) -> Value {
        let mut items = vec![];
        if value {
            if path == ["focusable"] || path == ["border"] {
                return json!(boolean_items());
            }
            if path == ["floating", "position"] {
                return json!(["center", "bottom", "fill"].map(string_item));
            }
            if path == ["floating", "overlay"] {
                return overlay_items();
            }
        } else if path.is_empty() {
            items.push(json!({"label":"focusable","kind":10,"detail":"Boolean","documentation":layout::catalog::FOCUSABLE_HELP}));
            items.extend(
                ["title", "border", "floating"].map(|label| json!({"label":label,"kind":10})),
            );
        } else if path == ["floating"] {
            items.push(json!({"label":"overlay","kind":10,"documentation":layout::catalog::FLOATING_OVERLAY_HELP}));
            items.extend(
                ["position", "width", "height"].map(|label| json!({"label":label,"kind":10})),
            );
        }
        if let Some(pane) = self.catalog.as_ref().and_then(|catalog| catalog.pane(name)) {
            add_settings(&mut items, &pane.settings, path, value);
        }
        Value::Array(items)
    }

    fn pane_names(&self) -> Vec<Value> {
        let mut items = vec![];
        for (name, _, kind) in self
            .names()
            .into_iter()
            .filter(|(_, _, kind)| *kind == "pane")
        {
            items.push(json!({"label":name, "kind":6, "detail":kind, "insertText":serde_json::to_string(name).unwrap()}));
        }
        if let Some(catalog) = &self.catalog {
            for pane in &catalog.panes {
                let name = &pane.definition.name.value;
                if !self.parsed.overrides.panes.contains_key(name) {
                    items.push(json!({"label":name,"kind":6,"detail":"inherited pane","documentation":pane.description,"insertText":serde_json::to_string(name).unwrap()}));
                }
            }
        }
        items
    }
    fn app_completion(&self, path: &[String], value: bool) -> Value {
        let mut items = vec![];
        if value && path == ["startScreen"] {
            let mut names = std::collections::BTreeSet::new();
            names.extend(self.parsed.overrides.screens.iter().map(|s| &s.name.value));
            if let Some(catalog) = &self.catalog {
                names.extend(catalog.screens.iter().map(|s| &s.name.value));
            }
            items.extend(names.into_iter().map(|name| string_item(name)));
            items.push(json!({"label":"null","kind":12,"documentation":"Use the host's default initial screen"}));
        } else if value && path == ["style"] {
            items.extend(myr_layout::InterfaceStyle::ALL.map(|style| string_item(style.name())));
        } else if value && path == ["background"] {
            items.extend(myr_layout::Background::ALL.map(|kind| string_item(kind.name())));
        } else if value && path == ["backgroundImage"] {
            items.push(json!({"label":"null","kind":12,"documentation":"Clear the shared background image"}));
        } else if value && path == ["graphics"] {
            use myr_layout::GraphicsPreference::{Kitty, Text};
            items.extend([Text, Kitty].map(|value| string_item(value.name())));
        } else if value && path == ["navigationKeys"] {
            use myr_layout::NavigationKeys::{EscapeEnter, Hl, ShiftHjkl};
            items.extend([Hl, EscapeEnter, ShiftHjkl].map(|profile| string_item(profile.name())));
        } else if value && path == ["floatingOverlay"] {
            return overlay_items();
        } else if value
            && (path == ["theme"] || (path.len() == 3 && path[0] == "themes" && path[2] == "base"))
        {
            let mut names: std::collections::BTreeSet<String> =
                myr_layout::theme::BuiltinTheme::ALL
                    .into_iter()
                    .map(|t| t.name().into())
                    .collect();
            if path == ["theme"] {
                for options in self
                    .catalog
                    .iter()
                    .map(|c| &c.app)
                    .chain(self.parsed.overrides.app.iter().map(|a| &a.value))
                {
                    if let Some(themes) = options.optional("themes").and_then(|t| t.fields().ok()) {
                        names.extend(themes.keys().cloned());
                    }
                }
            }
            items.extend(names.into_iter().map(|name| string_item(&name)));
        } else if !value {
            if path.is_empty() {
                items.push(json!({"label":"graphics","kind":10,"documentation":layout::catalog::GRAPHICS_HELP}));
                items.push(
                    json!({"label":"style","kind":10,"documentation":layout::catalog::STYLE_HELP}),
                );
                items.push(json!({"label":"background","kind":10,"documentation":layout::catalog::BACKGROUND_HELP}));
                items.push(json!({"label":"backgroundImage","kind":10,"documentation":layout::catalog::BACKGROUND_IMAGE_HELP}));
                items.push(json!({"label":"navigationKeys","kind":10,"documentation":layout::catalog::NAVIGATION_KEYS_HELP}));
                items.push(json!({"label":"floatingOverlay","kind":10,"documentation":layout::catalog::FLOATING_OVERLAY_HELP}));
                items.push(json!({"label":"startScreen","kind":10,"documentation":layout::catalog::START_SCREEN_HELP}));
                items.push(
                    json!({"label":"theme","kind":10,"documentation":layout::catalog::THEME_HELP}),
                );
                items.push(json!({"label":"themes","kind":10,"documentation":layout::catalog::THEMES_HELP}));
            }
            if path.len() == 2 && path[0] == "themes" {
                items.extend(["base", "colors", "file"].map(|key| json!({"label":key,"kind":10})));
            }
            if path.len() == 3 && path[0] == "themes" && path[2] == "colors" {
                items.extend(
                    myr_layout::theme::Palette::KEYS
                        .iter()
                        .map(|key| json!({"label":key,"kind":10})),
                );
            }
        }
        if let Some(catalog) = &self.catalog {
            add_settings(&mut items, &catalog.app_settings, path, value);
        }
        Value::Array(items)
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
                for grid in std::iter::once(&layout.default)
                    .chain(layout.variants.iter().map(|(_, grid)| grid))
                {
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
        let mut sources = vec![];
        if let Some((name, _, kind)) = self.reference(position) {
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
}

fn string_item(name: &str) -> Value {
    json!({"label":name,"kind":12,"insertText":serde_json::to_string(name).unwrap()})
}

fn boolean_items() -> [Value; 2] {
    ["true", "false"].map(|label| json!({"label":label,"kind":12}))
}

fn overlay_items() -> Value {
    let mut items = Vec::from(boolean_items());
    let mut tint = string_item("#24184880");
    tint["documentation"] = json!(layout::catalog::FLOATING_OVERLAY_HELP);
    items.push(tint);
    Value::Array(items)
}

fn add_settings(
    items: &mut Vec<Value>,
    settings: &[layout::catalog::Setting],
    path: &[String],
    value: bool,
) {
    if value {
        if let Some(setting) = settings.iter().find(|s| s.path == path) {
            if matches!(setting.kind, Some(layout::catalog::Kind::Boolean)) {
                items.extend(boolean_items());
            }
            items.extend(setting.choices.iter().map(|choice| string_item(choice)));
        }
        return;
    }
    let mut children = std::collections::BTreeMap::new();
    for setting in settings {
        if let Some([key, rest @ ..]) = setting.path.strip_prefix(path) {
            let child = children.entry(key).or_default();
            if rest.is_empty() {
                *child = Some(setting);
            }
        }
    }
    let framework = items.len();
    for (key, setting) in children {
        if items[..framework].iter().any(|item| item["label"] == *key) {
            continue;
        }
        let mut item =
            json!({"label":key,"kind":10,"insertText":serde_json::to_string(key).unwrap()});
        if let Some(setting) = setting {
            item["documentation"] = json!(setting.help());
            if let Some(kind) = setting.kind {
                item["detail"] = json!(match kind {
                    layout::catalog::Kind::Integer { .. } => "Integer".to_owned(),
                    _ => format!("{kind:?}"),
                });
            }
        }
        items.push(item);
    }
}

const FLOATING_HELP: &str = "Optional panes, initially closed. Open through :panes or an application action. Inherits when omitted; [] clears. Must not also appear in a grid variant.";

enum Completion {
    Keywords,
    Grid,
    App(Vec<String>, bool),
    Screen(Vec<String>, bool),
    Pane(String, Vec<String>, bool),
}

fn completion_site(document: &Document, offset: usize) -> Option<(Completion, Range)> {
    use layout::syntax::{Kind, tokens};
    let text = &document.text;
    let base = document
        .declarations
        .iter()
        .rev()
        .find(|s| s.bytes.start <= offset)
        .map_or(0, |s| {
            if s.bytes.end <= offset {
                s.bytes.end
            } else {
                s.bytes.start
            }
        });
    let end = text[offset..]
        .find('\n')
        .map_or(text.len(), |n| offset + n + 1);
    // Match the parser's input limit even when an oversized document has no declarations.
    if end - base > 1024 * 1024 {
        return None;
    }
    let source = &text[base..end];
    let cursor = offset - base;
    let mut prefix = tokens(source);
    let mut replace = cursor..cursor;
    for token in &prefix {
        if token.bytes.start > cursor {
            break;
        }
        if token.bytes.end >= cursor {
            match token.kind {
                Kind::LineComment => return None,
                Kind::BlockComment
                    if cursor < token.bytes.end || !token.text(source).ends_with("*/") =>
                {
                    return None;
                }
                Kind::Word | Kind::Quoted => {
                    replace = token.bytes.clone();
                    if token.kind == Kind::Quoted {
                        if token.text(source).contains(['\r', '\n']) {
                            return None;
                        }
                        let next = source[replace.end..].chars().next();
                        if token.name(source).is_none()
                            || next.is_some_and(|c| !c.is_whitespace() && !",:}]/".contains(c))
                        {
                            let suffix = &source[cursor..replace.end];
                            replace.end = cursor + unfinished_suffix_len(suffix);
                        }
                    }
                    break;
                }
                _ => (),
            }
        }
    }
    prefix.retain(|token| !token.trivia() && token.bytes.end <= replace.start);
    let target = completion_context(source, &prefix)?;
    if matches!(target, Completion::Keywords) && source[replace.clone()].starts_with(['\'', '"']) {
        return None;
    }
    let range = Range::new(
        position(text, base + replace.start),
        position(text, base + replace.end),
    );
    Some((target, range))
}

// An unclosed quote may run into a comment or the opening quote of the next value.
fn unfinished_suffix_len(suffix: &str) -> usize {
    let end = [
        suffix.find([',', ':', '}', ']']),
        suffix.find("//"),
        suffix.find("/*"),
    ]
    .into_iter()
    .flatten()
    .min()
    .unwrap_or(suffix.len());
    suffix[..end].trim_end().len()
}

fn completion_context(source: &str, tokens: &[layout::syntax::Token]) -> Option<Completion> {
    // Only unmatched containers lead to the cursor. Closed JSON5 values are opaque.
    let mut open = vec![];
    for (i, token) in tokens.iter().enumerate() {
        match token.text(source) {
            "{" | "[" => {
                if open.len() == 64 {
                    return None;
                }
                open.push(i);
            }
            "}" | "]" => {
                let opener = tokens[open.pop()?].text(source);
                if (opener == "{") != (token.text(source) == "}") {
                    return None;
                }
            }
            _ => (),
        }
    }
    let Some((&root, nested)) = open.split_first() else {
        return Some(Completion::Keywords);
    };
    if tokens[root].text(source) == "[" {
        return nested.is_empty().then_some(Completion::Grid);
    }
    let before = |i: usize| tokens.get(i.checked_sub(1)?);
    let key_before = |i: usize| {
        let key = before(i)?;
        if key.kind == layout::syntax::Kind::Word && key.text(source).contains('\\') {
            let object =
                layout::parse_options("key", &format!("{{{}:null}}", key.text(source))).ok()?;
            return object.fields().ok()?.keys().next().cloned();
        }
        key.name(source)
    };
    let mut path = Vec::new();
    let mut array = false;
    for &i in nested {
        if array || before(i)?.text(source) != ":" {
            return None;
        }
        path.push(key_before(i - 1)?);
        array = tokens[i].text(source) == "[";
    }
    let value = match tokens.last()?.text(source) {
        ":" if !array => {
            path.push(key_before(tokens.len() - 1)?);
            true
        }
        "{" | "[" | "," => array,
        _ => return None,
    };
    let name = before(root)?;
    if name.text(source) == "app" {
        return (!array).then_some(Completion::App(path, value));
    }
    match before(root - 1)?.text(source) {
        "pane" if !array => Some(Completion::Pane(name.name(source)?, path, value)),
        "screen" if !array || path == ["floating"] => Some(Completion::Screen(path, value)),
        _ => None,
    }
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
    use lsp_types::DiagnosticSeverity;

    #[test]
    fn focusable_completion_and_hover_use_shared_pane_settings() {
        use myr_layout::*;
        let app = ApplicationDefinition::new(
            PaneCatalog::new(vec![PaneSpec {
                name: "notes".to_owned().into(),
                minimum: Size::new(1, 1),
                widget: Options::default(),
                defaults: PanePatch::default(),
            }])
            .unwrap(),
            vec![ScreenSpec::new(
                "home",
                LayoutSpec::new(GridSpec::rows(&[&["notes"]])),
            )],
        );
        let catalog = Arc::new(Catalog::new("Synthetic", &app));
        let text = "pane notes { }";
        let doc = OpenDocument::new("user.myr", 1, text.into());
        assert!(
            doc.completion(position(text, text.find('}').unwrap() - 1))
                .as_array()
                .unwrap()
                .iter()
                .any(|entry| entry["label"] == "focusable")
        );
        let text = "pane notes { focusable: false }";
        let doc = OpenDocument::new("user.myr", 2, text.into()).with_catalog(Some(catalog));
        assert!(doc.diagnostics().is_empty());
        let hover = doc
            .hover(position(text, text.find("false").unwrap() + 1))
            .to_string();
        assert!(
            hover.contains("false")
                && hover.contains("UserPane")
                && hover.contains("Defaults to true"),
            "{hover}"
        );
        let formatted = doc.formatting();
        let formatted = formatted.as_array().unwrap();
        if let Some(edit) = formatted.first() {
            let parsed = layout::parse("formatted.myr", edit["newText"].as_str().unwrap()).unwrap();
            assert!(
                !parsed.overrides.panes["notes"]
                    .value
                    .focusable
                    .as_ref()
                    .unwrap()
                    .value
            );
        }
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

    fn completion_catalog() -> Arc<Catalog> {
        Arc::new(
            Catalog::read(concat!(
                env!("CARGO_MANIFEST_DIR"),
                "/tests/fixtures/completion.catalog.json"
            ))
            .unwrap(),
        )
    }

    #[test]
    fn bounded_integer_help_and_diagnostics_use_the_same_catalog_range() {
        use layout::catalog::{Kind, Setting};
        let mut catalog = completion_catalog();
        let setting = Setting::new("rows", Kind::Integer { min: 10, max: 300 }, "Rows to keep");
        Arc::make_mut(&mut catalog)
            .app_settings
            .push(setting.clone());
        Arc::make_mut(&mut catalog).panes[0].settings.push(setting);
        let open = |text: &str| {
            OpenDocument::new("user.myr", 1, text.into()).with_catalog(Some(catalog.clone()))
        };
        for prefix in ["app {", "pane profile {"] {
            let items = open(prefix).completion(position(prefix, prefix.len()));
            let item = items
                .as_array()
                .unwrap()
                .iter()
                .find(|i| i["label"] == "rows")
                .unwrap();
            assert_eq!(item["detail"], "Integer");
            let help = "Rows to keep (integer, 10 to 300)";
            assert_eq!(item["documentation"], help);

            let text = format!("{prefix} /* 😀 */ rows: 301}}");
            let errors = open(&text).diagnostics();
            assert_eq!(errors.len(), 1);
            assert_eq!(errors[0].severity, Some(DiagnosticSeverity::ERROR));
            assert!(
                errors[0]
                    .message
                    .contains("rows must be between 10 and 300")
            );
            let start = text.find("301").unwrap();
            assert_eq!(
                errors[0].range,
                Range::new(position(&text, start), position(&text, start + 3))
            );

            let repaired = text.replace("301", "300");
            let document = open(&repaired);
            assert!(document.diagnostics().is_empty());
            let hover = document.hover(position(&repaired, start));
            assert!(hover["contents"]["value"].as_str().unwrap().contains(help));
        }
    }

    fn apply_completion(catalog: &Arc<Catalog>, marked: &str, label: &str) -> String {
        let cursor = marked.find('|').unwrap();
        let mut text = marked.replace('|', "");
        let doc =
            OpenDocument::new("draft.myr", 1, text.clone()).with_catalog(Some(Arc::clone(catalog)));
        let at = position(&text, cursor);
        let items = doc.completion(at);
        let item = items
            .as_array()
            .unwrap()
            .iter()
            .find(|item| item["label"] == label)
            .unwrap_or_else(|| panic!("{marked}: missing {label} in {items}"));
        let edit: lsp_types::TextEdit = serde_json::from_value(item["textEdit"].clone()).unwrap();
        assert_eq!(edit.range.start.line, at.line);
        assert_eq!(edit.range.end.line, at.line);
        let start = byte_offset(&text, edit.range.start).unwrap();
        let end = byte_offset(&text, edit.range.end).unwrap();
        assert!((start..=end).contains(&cursor));
        text.replace_range(start..end, &edit.new_text);
        text
    }

    #[test]
    fn completion_recovers_pane_paths_and_keeps_json5_open() {
        let catalog = completion_catalog();
        for (draft, label, expected, finish) in [
            (
                "pane profile {wr|",
                "wrap",
                r#"pane profile {"wrap""#,
                ":true}",
            ),
            (
                "screen home {panes:{profile:{wr|",
                "wrap",
                r#"screen home {panes:{profile:{"wrap""#,
                ":false}}}",
            ),
            (
                "pane profile {custom:[0x2, {note:'} //'},], fo|",
                "focusable",
                "pane profile {custom:[0x2, {note:'} //'},], focusable",
                ":true}",
            ),
            (
                "screen home {panes:{pro|file:{border:false}}}",
                "profile",
                r#"screen home {panes:{"profile":{border:false}}}"#,
                "",
            ),
            (
                r"screen home {panes:{'pro\u0066ile':{floating:{pos|",
                "position",
                r"screen home {panes:{'pro\u0066ile':{floating:{position",
                ":'fill'}}}}",
            ),
            (
                "pane /* scope */ 'profile' {st|",
                "style",
                r#"pane /* scope */ 'profile' {"style""#,
                ":{}}",
            ),
            (
                "screen home {panes:{profile:{style:{'line.m|ode':'compact'}}}}",
                "line.mode",
                r#"screen home {panes:{profile:{style:{"line.mode":'compact'}}}}"#,
                "",
            ),
            (
                r#"pane profile {style:{"line.mode":'a\'|old'}}"#,
                "a\"b\\c",
                r#"pane profile {style:{"line.mode":"a\"b\\c"}}"#,
                "",
            ),
            (
                "pane profile {wrap:f|alse, other:{free:true}}",
                "true",
                "pane profile {wrap:true, other:{free:true}}",
                "",
            ),
        ] {
            let result = apply_completion(&catalog, draft, label);
            assert_eq!(result, expected, "{draft}");
            let parsed = layout::parse("draft.myr", &(result + finish)).unwrap();
            catalog.resolve(&parsed).unwrap();
        }
    }

    #[test]
    fn completion_replaces_quoted_tokens_and_utf16_suffixes() {
        let catalog = completion_catalog();
        for (draft, label, expected) in [
            (
                "app {graphics:'ki|tty', keep:true}",
                "kitty",
                r#"app {graphics:"kitty", keep:true}"#,
            ),
            (
                "app {navigationKeys:'esc|}",
                "escapeEnter",
                r#"app {navigationKeys:"escapeEnter"}"#,
            ),
            (
                "// note\r\napp {tag:'😀', navigationKeys:'sh|iftHjkl', extra:1}",
                "shiftHjkl",
                "// note\r\napp {tag:'😀', navigationKeys:\"shiftHjkl\", extra:1}",
            ),
            (
                r#"app {navigationKeys:"h|", custom:[true,]}"#,
                "hl",
                r#"app {navigationKeys:"hl", custom:[true,]}"#,
            ),
            (
                "app {navigationKeys:'sh|, custom:'keep'}",
                "shiftHjkl",
                r#"app {navigationKeys:"shiftHjkl", custom:'keep'}"#,
            ),
            (
                "app {navigationKeys:'sh| /* keep */ , custom:true}",
                "shiftHjkl",
                r#"app {navigationKeys:"shiftHjkl" /* keep */ , custom:true}"#,
            ),
            (
                "screen home ['pr|ofile']",
                "profile",
                r#"screen home ["profile"]"#,
            ),
            (
                "screen home {backToParent: f|oo}",
                "false",
                "screen home {backToParent: false}",
            ),
        ] {
            let result = apply_completion(&catalog, draft, label);
            assert_eq!(result, expected);
            let parsed = layout::parse("draft.myr", &result).unwrap();
            catalog.resolve(&parsed).unwrap();
        }
    }

    #[test]
    fn completion_ignores_comments_unrelated_values_and_invalid_positions() {
        let catalog = completion_catalog();
        for marked in [
            "pane profile { // wr|",
            "pane profile { /* wr| */ wrap:true}",
            "screen home {panes:{profile:{custom:[{wr|",
            "pane profile {title:'pane profile {wr|'}",
            "pane profile {unknown:{wr|",
            "pane profile {unknown:wr|",
            "app {custom:{navigationKeys:'sh|",
            "app {navigationKeys: /* sh|",
            "screen home {panes:{profile:{floating:[|",
        ] {
            let text = marked.replace('|', "");
            let at = position(&text, marked.find('|').unwrap());
            let doc = OpenDocument::new("draft.myr", 1, text).with_catalog(Some(catalog.clone()));
            assert_eq!(doc.completion(at), json!([]), "{marked}");
        }
        let other = "pane other {wr";
        let doc = OpenDocument::new("draft.myr", 1, other.into()).with_catalog(Some(catalog));
        let items = doc.completion(position(other, other.len()));
        assert!(
            items
                .as_array()
                .unwrap()
                .iter()
                .all(|i| i["label"] != "wrap")
        );

        let doc = OpenDocument::new("draft.myr", 1, "app {navigationKeys:'😀'}".into());
        for at in [
            Position::new(0, 22),
            Position::new(0, 26),
            Position::new(1, 0),
        ] {
            assert_eq!(doc.completion(at), json!([]));
        }
    }

    #[test]
    fn completion_respects_json5_quotes_comments_and_grids() {
        for text in [
            "pane x {custom:[",
            "pane x {custom:'name",
            "// pane x",
            "/* comment",
            "pane x {s:'}'} // note",
        ] {
            let document = OpenDocument::new("user.myr", 1, text.into());
            assert_eq!(document.completion(position(text, text.len())), json!([]));
        }
        for (text, label) in [
            ("pane x {", "focusable"),
            ("screen Main {panes:{x:{bo", "border"),
            ("pane x {s:'[\\\"'}\nscreen Main [", "empty"),
            ("// note\nscreen Main [x] ", "pane"),
        ] {
            let document = OpenDocument::new("user.myr", 1, text.into());
            let items = document.completion(position(text, text.len()));
            assert!(
                items
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|i| i["label"] == label)
            );
        }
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
    fn themes_offer_builtin_names_palette_roles_and_custom_names() {
        let document = OpenDocument::new("file:///user.myr", 1, "app {}".into());
        for path in [
            vec!["theme".into()],
            vec!["themes".into(), "custom".into(), "base".into()],
        ] {
            let items = document.app_completion(&path, true);
            for builtin in myr_layout::theme::BuiltinTheme::ALL {
                assert!(
                    items.as_array().unwrap().iter().any(|item| {
                        item["label"] == builtin.name()
                            && item["insertText"] == serde_json::to_string(builtin.name()).unwrap()
                    }),
                    "{}",
                    builtin.name()
                );
            }
        }
        for (text, path, value, label) in [
            ("app {}", vec![], false, "theme"),
            ("app {}", vec![], false, "themes"),
            ("app {}", vec!["theme".into()], true, "paper"),
            (
                "app {themes:{dusk:{base:'slate'}}}",
                vec!["theme".into()],
                true,
                "dusk",
            ),
            (
                "app {}",
                vec!["themes".into(), "dusk".into()],
                false,
                "file",
            ),
            (
                "app {}",
                vec!["themes".into(), "dusk".into(), "colors".into()],
                false,
                "accent",
            ),
        ] {
            let document = OpenDocument::new("file:///user.myr", 1, text.into());
            assert!(
                document
                    .app_completion(&path, value)
                    .as_array()
                    .unwrap()
                    .iter()
                    .any(|item| item["label"] == label),
                "{label}"
            );
        }
    }

    #[test]
    fn accent_completion_exposes_generic_colors_without_chart() {
        let document = OpenDocument::new("file:///user.myr", 1, "app {}".into());
        let items =
            document.app_completion(&["themes".into(), "custom".into(), "colors".into()], false);
        let labels: Vec<_> = items
            .as_array()
            .unwrap()
            .iter()
            .map(|i| i["label"].as_str().unwrap())
            .collect();
        for key in ["accent", "accent2", "accent3", "accent4"] {
            assert!(labels.contains(&key));
        }
        assert!(!labels.contains(&"chart"));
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
            ("app {", "floatingOverlay"),
            ("app {", "graphics"),
            ("app {", "backgroundImage"),
            ("app {", "style"),
            ("app {style: ", "tiles"),
            ("app {", "background"),
            ("app {background: ", "default"),
            ("app {background: ", "gradient"),
            ("app {background: ", "image"),
            ("app {backgroundImage: ", "null"),
            ("app {graphics: ", "text"),
            ("app {graphics: ", "kitty"),
            ("app {", "navigationKeys"),
            ("app {navigationKeys: ", "escapeEnter"),
            ("screen home {", "backToParent"),
            ("screen home {backToParent: ", "false"),
            ("app {floatingOverlay: ", "false"),
            ("app {floatingOverlay: ", "#24184880"),
            ("pane custom {floating: {", "overlay"),
            ("pane custom {floating: {overlay: ", "#24184880"),
            ("screen home {panes:{custom:{floating:{overlay: ", "false"),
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
        let document = OpenDocument::new("user.myr", 1, "app {".into());
        assert!(
            document
                .completion(position("app {", 5))
                .as_array()
                .unwrap()
                .iter()
                .all(|item| item["label"] != "animations")
        );
        let text = "app {floatingOverlay: true}";
        let document = OpenDocument::new("user.myr", 1, text.into());
        assert!(
            document.hover(position(text, text.find("true").unwrap()))["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("Dim content")
        );
        let text = "pane custom {floating:{overlay:'#12345678'}}";
        let document = OpenDocument::new("user.myr", 1, text.into());
        assert!(
            document.hover(position(text, text.find('#').unwrap()))["contents"]["value"]
                .as_str()
                .unwrap()
                .contains("#RRGGBBAA")
        );
        for draft in [
            "app { // ban",
            "app { /* ban",
            "pane custom {banner:",
            "app {custom: [",
        ] {
            let document = OpenDocument::new("user.myr", 1, draft.into());
            assert_eq!(document.completion(position(draft, draft.len())), json!([]));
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
    #[test]
    fn flat_grid_tools_follow_spans_and_terminal_variants() {
        let text = "pane records {title:'Records'}\nscreen Main [records records empty] cols < 80 [records]";
        let doc = OpenDocument::new("user.myr", 1, text.into());
        assert!(doc.diagnostics().is_empty());
        let at = position(text, text.rfind("records").unwrap());
        assert_eq!(
            doc.definition("file:///user.myr", at)["range"]["start"]["line"],
            0
        );
        assert_eq!(
            doc.references("file:///user.myr", at, true)
                .as_array()
                .unwrap()
                .len(),
            4
        );
        assert_eq!(
            doc.references("file:///user.myr", at, false)
                .as_array()
                .unwrap()
                .len(),
            3
        );
        for text in [
            "screen home [{rows:[3,'1fr']} records]",
            "screen home [work group work [records]]",
        ] {
            let doc = OpenDocument::new("invalid.myr", 1, text.into());
            assert!(!doc.diagnostics().is_empty());
            assert!(layout::format("invalid.myr", text).is_err());
        }
    }
}
