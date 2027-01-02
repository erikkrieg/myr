use myr_layout::*;
use std::{collections::BTreeMap, io::Read, path::Path};

const MAX_BYTES: usize = 1024 * 1024;
const MAX_DEPTH: usize = 64;

/// Original text and declaration ranges are retained for future scoped editor operations.
#[derive(Clone, Debug)]
pub struct Document {
    /// Source name used in diagnostics and to resolve relative theme files.
    pub source: String,
    /// Original UTF-8 text, including comments, line endings, and any byte order mark.
    pub text: String,
    /// Accepted declarations in source order. Byte offsets into `text` start at zero.
    /// Lines and columns start at one. Columns count Unicode scalar values.
    pub declarations: Vec<Source>,
    /// Settings and layouts before the caller chooses the application or user layer.
    pub overrides: Overrides,
    /// Parser warnings for accepted declarations. Use `diagnostics::warnings` for further checks.
    pub warnings: Vec<Warning>,
}
/// An advisory diagnostic. Check parse and validation errors separately.
#[derive(Clone, Debug)]
pub struct Warning {
    /// Primary location to highlight, which may be in a referenced file.
    pub source: Source,
    /// Explanation to display alongside the primary location.
    pub message: String,
    /// Other relevant locations, such as an earlier declaration or a palette reference.
    pub related: Vec<Source>,
}
/// Read declarations without choosing their application or user layer.
pub fn read(path: impl AsRef<Path>) -> Result<Document, Error> {
    let path = path.as_ref();
    parse(&path.display().to_string(), &read_text(path)?)
}
/// Reads the file as UTF-8 without parsing it. Returns an error on I/O failure,
/// invalid UTF-8, or input larger than 1 MiB.
pub fn read_text(path: &Path) -> Result<String, Error> {
    let source = Source::rust(path.display().to_string());
    let mut bytes = Vec::new();
    std::fs::File::open(path)
        .and_then(|f| f.take(MAX_BYTES as u64 + 1).read_to_end(&mut bytes))
        .map_err(|error| Error::new(&source, error.to_string()))?;
    if bytes.len() > MAX_BYTES {
        return Err(Error::new(&source, "Configuration exceeds 1 MiB"));
    }
    let text =
        String::from_utf8(bytes).map_err(|_| Error::new(&source, "Configuration must be UTF-8"))?;
    Ok(text)
}

/// Parse a standalone JSON5 settings object with the same limits and source ranges as `.myr`.
pub fn parse_options(name: &str, text: &str) -> Result<Options, Error> {
    if text.len() > MAX_BYTES {
        return Err(Error::new(
            &Source::rust(name),
            "Configuration exceeds 1 MiB",
        ));
    }
    let mut parser = Parser {
        name,
        text,
        pos: if text.starts_with('\u{feff}') {
            '\u{feff}'.len_utf8()
        } else {
            0
        },
        lines: std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect(),
    };
    let options = parser.object(0)?;
    if !parser.done()? {
        return Err(parser.error("Unexpected content after settings object"));
    }
    Ok(options)
}

/// Parse strictly for runtime loading. No configuration is returned if any declaration is invalid.
pub fn parse(name: &str, text: &str) -> Result<Document, Error> {
    let result = parse_document(name, text, false);
    match result.errors.into_iter().next() {
        Some(error) => Err(error),
        None => Ok(result.document),
    }
}
/// Valid declarations and diagnostics from an editing buffer. Never publish this as runtime config.
#[derive(Clone, Debug)]
pub struct Recovered {
    /// The complete input text and the declarations that parsed successfully.
    pub document: Document,
    /// Parse errors in encounter order, up to 128. Warnings stay in `document.warnings`.
    pub errors: Vec<Error>,
}
/// Parses an editor buffer, using `name` to identify the source in diagnostics.
/// After an error, parsing resumes at the next likely declaration when possible.
/// Inputs over 1 MiB retain their text with one error and no declarations.
pub fn parse_recovering(name: &str, text: &str) -> Recovered {
    parse_document(name, text, true)
}
fn parse_document(name: &str, text: &str, recover: bool) -> Recovered {
    let mut document = Document {
        source: name.into(),
        text: text.into(),
        declarations: vec![],
        overrides: Overrides::default(),
        warnings: vec![],
    };
    if text.len() > MAX_BYTES {
        return Recovered {
            document,
            errors: vec![Error::new(
                &Source::rust(name),
                "Configuration exceeds 1 MiB",
            )],
        };
    }
    let mut parser = Parser {
        name,
        text,
        pos: 0,
        lines: std::iter::once(0)
            .chain(text.match_indices('\n').map(|(i, _)| i + 1))
            .collect(),
    };
    if text.starts_with('\u{feff}') {
        parser.pos = '\u{feff}'.len_utf8();
    }
    let mut errors = vec![];
    let mut starts = None;
    loop {
        match parser.done() {
            Ok(true) => break,
            Ok(false) => (),
            Err(error) => {
                errors.push(error);
                break;
            }
        }
        let start = parser.pos;
        let warning_count = document.warnings.len();
        let overrides = &mut document.overrides;
        let warnings = &mut document.warnings;
        let parsed = (|| -> Result<(), Error> {
            let keyword = parser.name()?;
            if text[keyword.source.bytes.clone()] != keyword.value {
                return Err(Error::new(
                    &keyword.source,
                    "Declaration keywords must be bare app, pane or screen",
                ));
            }
            if keyword.value == "app" {
                let options = parser.object(0)?;
                if overrides.app.is_some() {
                    return Err(Error::new(&keyword.source, "Duplicate app declaration"));
                }
                if let Some(start) = options.optional("startScreen")
                    && !matches!(start.value, Value::Null)
                {
                    start.string()?;
                }
                if let Some(graphics) = options.optional("graphics") {
                    GraphicsPreference::from_options(graphics)?;
                }
                if let Some(style) = options.optional("style") {
                    InterfaceStyle::from_options(style)?;
                }
                if let Some(background) = options.optional("background") {
                    Background::from_options(background)?;
                }
                if let Some(image) = options.optional("backgroundImage") {
                    background_image(image)?;
                }
                if let Some(keys) = options.optional("navigationKeys") {
                    NavigationKeys::from_options(keys)?;
                }
                if let Some(overlay) = options.optional("floatingOverlay") {
                    FloatingOverlay::from_options(overlay)?;
                }
                overrides.app = Some(Located::at(options, keyword.source));
                return Ok(());
            }
            let name = parser.name()?;
            valid_name(&name)?;
            match keyword.value.as_str() {
                "pane" => {
                    let node = parser.object(0)?;
                    if node.fields()?.is_empty() {
                        warnings.push(Warning {
                            source: node.source.clone(),
                            message: "Empty pane options have no effect".into(),
                            related: vec![],
                        });
                    }
                    let patch = pane_patch(node)?;
                    if overrides.panes.contains_key(&name.value) {
                        return Err(Error::new(&name.source, "Duplicate pane declaration"));
                    }
                    overrides
                        .panes
                        .insert(name.value.clone(), Located::at(patch, name.source.clone()));
                }
                "screen" => {
                    let settings = if parser.next_is('{')? {
                        screen_patch(parser.object(0)?)?
                    } else {
                        ScreenPatch::default()
                    };
                    let layout = if parser.next_is('[')? {
                        let default = parser.grid()?;
                        let mut variants = vec![];
                        loop {
                            let end = parser.pos;
                            parser.space()?;
                            if !matches!(parser.peek(), Some('(' | 'c' | 'r')) {
                                parser.pos = end;
                                break;
                            }
                            let condition_start = parser.pos;
                            let condition = parser.or(0)?;
                            let condition =
                                Located::at(condition, parser.source(condition_start, parser.pos));
                            let grid = parser.grid()?;
                            variants.push((condition, grid));
                        }
                        Some(LayoutSpec { default, variants })
                    } else {
                        None
                    };
                    if overrides.screens.iter().any(|s| s.name.value == name.value) {
                        return Err(Error::new(&name.source, "Duplicate screen declaration"));
                    }
                    overrides.screens.push(ScreenOverride {
                        name,
                        settings,
                        layout,
                    });
                }
                _ => {
                    return Err(Error::new(
                        &keyword.source,
                        "Expected app, pane or screen declaration",
                    ));
                }
            }

            Ok(())
        })();
        match parsed {
            Ok(()) => document.declarations.push(parser.source(start, parser.pos)),
            Err(error) => {
                document.warnings.truncate(warning_count);
                errors.push(error);
                if !recover || errors.len() >= 128 {
                    break;
                }
                let starts = starts.get_or_insert_with(|| crate::syntax::declaration_starts(text));
                let Some(next) = starts.iter().copied().find(|p| *p > start) else {
                    break;
                };
                parser.pos = next;
            }
        }
    }
    Recovered { document, errors }
}

fn parser_at(document: &Document, pos: usize) -> Parser<'_> {
    Parser {
        name: &document.source,
        text: &document.text,
        pos,
        lines: std::iter::once(0)
            .chain(document.text.match_indices('\n').map(|(i, _)| i + 1))
            .collect(),
    }
}

fn source_text<'a>(document: &'a Document, source: &Source) -> Result<&'a str, Error> {
    if source.name == document.source
        && let Some(text) = document.text.get(source.bytes.clone())
    {
        return Ok(text);
    }
    Err(Error::new(
        source,
        "Source span does not match this document",
    ))
}

fn object_body(document: &Document, object: &Options) -> Result<std::ops::Range<usize>, Error> {
    let text = source_text(document, &object.source)?;
    if !text.starts_with('{') || !text.ends_with('}') {
        return Err(object.error("Expected a source span enclosing an object"));
    }
    let span = &object.source.bytes;
    Ok(span.start + 1..span.end - 1)
}

/// Parses the settings object after the `app` keyword or a pane or screen name.
/// Scanning starts at `name.bytes.end` and skips whitespace and comments.
/// Returns `Ok(None)` if no opening brace follows, or an error for an
/// unterminated comment or malformed object.
pub fn options_after(document: &Document, name: &Source) -> Result<Option<Options>, Error> {
    source_text(document, name)?;
    let mut parser = parser_at(document, name.bytes.end);
    if parser.next_is('{')? {
        parser.object(0).map(Some)
    } else {
        Ok(None)
    }
}
/// Locates the comma insertion point in UTF-8 bytes, just after the last value
/// and before trailing comments. Returns `Ok(None)` for an empty object or an
/// existing trailing comma. A non-object value or unterminated comment yields an error.
pub fn missing_comma(document: &Document, object: &Options) -> Result<Option<usize>, Error> {
    // Pane widget options omit framework fields but retain the entire object's span.
    let mut last = object.fields()?.values().map(|v| v.source.bytes.end).max();
    let body = object_body(document, object)?;
    let start = last.unwrap_or(body.start);
    let tail = document
        .text
        .get(start..body.end)
        .filter(|_| start >= body.start)
        .ok_or_else(|| object.error("Last value is outside the settings object"))?;
    match tail.trim() {
        "" => return Ok(last),
        "," => return Ok(None),
        _ => {}
    }
    let mut parser = parser_at(document, start);
    parser.text = &document.text[..body.end];
    loop {
        parser.space()?;
        if parser.peek().is_none() {
            return Ok(last);
        }
        if last.is_some() {
            parser.expect(",")?;
            last = None;
        } else {
            parser.name()?;
            parser.expect(":")?;
            parser.node(1)?;
            last = Some(parser.pos);
        }
    }
}
/// Returns the byte ranges to delete for a decoded `key`, or an empty list if absent.
/// The first covers the key through its value. A following comma has its own range
/// so intervening comments survive. Apply deletions from right to left.
/// Returns an error if parsing fails while searching for the member.
pub fn remove_option(
    document: &Document,
    object: &Options,
    key: &str,
) -> Result<Vec<std::ops::Range<usize>>, Error> {
    object.fields()?;
    object_body(document, object)?;
    let mut parser = parser_at(document, object.source.bytes.start);
    parser.text = &document.text[..object.source.bytes.end];
    parser.expect("{")?;
    loop {
        parser.space()?;
        if parser.eat("}") {
            return Ok(vec![]);
        }
        let start = parser.pos;
        let name = parser.name()?;
        let key_text = &document.text[start..parser.pos];
        let decoded = json5::from_str::<BTreeMap<String, ()>>(&format!("{{{key_text}:null}}"))
            .map_err(|e| Error::new(&name.source, e.to_string()))?
            .into_keys()
            .next()
            .unwrap();
        parser.expect(":")?;
        parser.node(1)?;
        let end = parser.pos;
        parser.space()?;
        let comma = parser.pos;
        let has_comma = parser.eat(",");
        if decoded == key {
            let mut ranges = Vec::with_capacity(2);
            ranges.push(start..end);
            if has_comma {
                ranges.push(comma..comma + 1);
            }
            return Ok(ranges);
        }
    }
}

/// Returns a copy of the document text with a new member appended to `object`,
/// adding a separator if needed. Supply `key` and `value` as JSON5 source, including
/// any required quotes. Both are inserted verbatim without checking for duplicate keys.
/// Returns an error for a non-object value or an unterminated trailing block comment.
pub fn insert_option(
    document: &Document,
    object: &Options,
    key: &str,
    value: &str,
) -> Result<String, Error> {
    let separator = missing_comma(document, object)?;
    let mut text = document.text.clone();
    text.insert_str(
        object.source.bytes.end - 1,
        &format!("\n  {key}: {value},\n"),
    );
    if let Some(at) = separator {
        text.insert(at, ',');
    }
    Ok(text)
}

fn fields(node: Options) -> Result<BTreeMap<String, Options>, Error> {
    if let Value::Object(fields) = node.value {
        Ok(fields)
    } else {
        Err(node.error("Expected an options object"))
    }
}
fn located<T>(setting: Setting<T>) -> Located<T> {
    Located::at(setting.value, setting.source)
}
fn pane_patch(node: Options) -> Result<PanePatch, Error> {
    let source = node.source.clone();
    let mut patch = PanePatch::default();
    let mut options = BTreeMap::new();
    for (key, node) in fields(node)? {
        match key.as_str() {
            "title" => patch.title = Some(located(node.string()?)),
            "border" => patch.border = Some(located(node.boolean()?)),
            "focusable" => patch.focusable = Some(located(node.boolean()?)),
            "floating" => {
                for (name, value) in fields(node)? {
                    match name.as_str() {
                        "overlay" => {
                            patch.floating.overlay = Some(Located::at(
                                FloatingOverlay::from_options(&value)?,
                                value.source,
                            ))
                        }
                        "position" => {
                            patch.floating.position = Some(located(value.choice(&[
                                ("center", FloatingPosition::Center),
                                ("bottom", FloatingPosition::Bottom),
                                ("fill", FloatingPosition::Fill),
                            ])?))
                        }
                        "width" => {
                            patch.floating.width = Some(Located::at(value.decode()?, value.source))
                        }
                        "height" => {
                            patch.floating.height = Some(Located::at(value.decode()?, value.source))
                        }
                        _ => {
                            return Err(
                                value.error(format!("Unknown floating pane option {name:?}"))
                            );
                        }
                    }
                }
            }
            _ => {
                options.insert(key, node);
            }
        }
    }
    patch.widget = Options::new(Value::Object(options)).at(source);
    Ok(patch)
}
fn screen_patch(node: Options) -> Result<ScreenPatch, Error> {
    let mut patch = ScreenPatch::default();
    for (key, node) in fields(node)? {
        match key.as_str() {
            "title" => patch.title = Some(located(node.string()?)),
            "backToParent" => patch.back_to_parent = Some(located(node.boolean()?)),
            "floating" => {
                let source = node.source.clone();
                let Value::Array(items) = node.value else {
                    return Err(node.error("Expected an array of floating pane names"));
                };
                patch.floating = Some(Located::at(
                    items
                        .into_iter()
                        .map(|item| item.string().map(located))
                        .collect::<Result<_, _>>()?,
                    source,
                ));
            }
            "panes" => {
                for (name, node) in fields(node)? {
                    patch.panes.insert(name, pane_patch(node)?);
                }
            }
            _ => return Err(node.error(format!("Unknown screen option {key:?}"))),
        }
    }
    Ok(patch)
}
struct Parser<'a> {
    name: &'a str,
    text: &'a str,
    pos: usize,
    lines: Vec<usize>,
}
impl Parser<'_> {
    fn source(&self, start: usize, end: usize) -> Source {
        let line = self
            .lines
            .partition_point(|p| *p <= start)
            .saturating_sub(1);
        Source {
            name: self.name.into(),
            bytes: start..end,
            line: line + 1,
            column: self.text[self.lines[line]..start].chars().count() + 1,
        }
    }
    fn error(&self, message: impl Into<String>) -> Error {
        Error::new(&self.source(self.pos, self.pos), message)
    }
    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }
    fn bump(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.pos += c.len_utf8();
        Some(c)
    }
    fn eat(&mut self, token: &str) -> bool {
        if self.text[self.pos..].starts_with(token) {
            self.pos += token.len();
            true
        } else {
            false
        }
    }
    fn expect(&mut self, token: &str) -> Result<(), Error> {
        self.space()?;
        if self.eat(token) {
            Ok(())
        } else {
            Err(self.error(format!("Expected {token:?}")))
        }
    }
    fn space(&mut self) -> Result<bool, Error> {
        let start = self.pos;
        loop {
            if self.peek().is_some_and(char::is_whitespace) {
                self.bump();
            } else if self.eat("//") {
                while !matches!(self.peek(), None | Some('\r' | '\n')) {
                    self.bump();
                }
            } else if self.eat("/*") {
                let Some(end) = self.text[self.pos..].find("*/") else {
                    return Err(self.error("Unterminated comment"));
                };
                self.pos += end + 2;
            } else {
                break;
            }
        }
        Ok(self.text[start..self.pos].contains(['\r', '\n']))
    }
    fn next_is(&mut self, expected: char) -> Result<bool, Error> {
        let saved = self.pos;
        self.space()?;
        let found = self.peek() == Some(expected);
        self.pos = saved;
        Ok(found)
    }
    fn done(&mut self) -> Result<bool, Error> {
        self.space()?;
        Ok(self.peek().is_none())
    }
    fn quoted(&mut self) -> Result<(), Error> {
        let quote = self.bump().ok_or_else(|| self.error("Expected string"))?;
        loop {
            match self.bump() {
                Some(c) if c == quote => return Ok(()),
                Some('\\') => {
                    if self.bump().is_none() {
                        return Err(self.error("Unterminated string"));
                    }
                }
                Some(_) => {}
                None => return Err(self.error("Unterminated string")),
            }
        }
    }
    fn name(&mut self) -> Result<Located<String>, Error> {
        self.space()?;
        let start = self.pos;
        let name = if matches!(self.peek(), Some('\'' | '"')) {
            self.quoted()?;
            json5::from_str::<String>(&self.text[start..self.pos])
                .map_err(|e| self.error(e.to_string()))?
        } else {
            while let Some(c) = self.peek() {
                if c.is_whitespace()
                    || "[]{}():<>=,&|".contains(c)
                    || self.text[self.pos..].starts_with("//")
                    || self.text[self.pos..].starts_with("/*")
                {
                    break;
                }
                self.bump();
            }
            if self.pos == start {
                return Err(self.error("Expected a name"));
            }
            self.text[start..self.pos].to_string()
        };
        Ok(Located::at(name, self.source(start, self.pos)))
    }
    fn grid(&mut self) -> Result<Located<GridSpec>, Error> {
        self.space()?;
        let start = self.pos;
        self.expect("[")?;
        let mut rows = vec![];
        let mut row = vec![];
        loop {
            let separator_start = self.pos;
            if self.space()? && !row.is_empty() {
                rows.push(std::mem::take(&mut row));
            }
            if self.eat("]") {
                if !row.is_empty() {
                    rows.push(row);
                }
                break;
            }
            if self.peek().is_none() {
                return Err(self.error("Unterminated layout"));
            }
            if !row.is_empty() && self.pos == separator_start {
                return Err(self.error("Grid cells must be separated by whitespace or comments"));
            }
            if self.peek() == Some('{') {
                return Err(self.error("Grid cells contain pane names, not settings blocks"));
            }
            row.push(self.name()?);
        }
        let grid = GridSpec { cells: rows };
        let source = self.source(start, self.pos);
        Ok(Located::at(grid, source))
    }
    fn depth(&self, depth: usize) -> Result<(), Error> {
        if depth >= MAX_DEPTH {
            Err(self.error("Configuration nesting exceeds 64 levels"))
        } else {
            Ok(())
        }
    }
    fn object(&mut self, depth: usize) -> Result<Options, Error> {
        self.depth(depth)?;
        self.space()?;
        let start = self.pos;
        self.expect("{")?;
        let mut fields = BTreeMap::new();
        loop {
            self.space()?;
            if self.eat("}") {
                break;
            }
            let key_start = self.pos;
            let key = self.name()?;
            // Validate JSON5 identifier spelling even though the outer grammar also accepts bare names.
            let key_text = &self.text[key_start..self.pos];
            let decoded_key =
                json5::from_str::<BTreeMap<String, ()>>(&format!("{{{key_text}:null}}"))
                    .map_err(|e| Error::new(&key.source, e.to_string()))?
                    .into_keys()
                    .next()
                    .unwrap();
            self.expect(":")?;
            let value = self.node(depth + 1)?;
            if fields.insert(decoded_key, value).is_some() {
                return Err(Error::new(&key.source, "Duplicate option"));
            }
            self.space()?;
            if self.eat("}") {
                break;
            }
            self.expect(",")?;
        }
        Ok(Options::new(Value::Object(fields)).at(self.source(start, self.pos)))
    }
    fn node(&mut self, depth: usize) -> Result<Options, Error> {
        self.depth(depth)?;
        self.space()?;
        if self.peek() == Some('{') {
            return self.object(depth);
        }
        let start = self.pos;
        if self.peek() == Some('[') {
            self.expect("[")?;
            let mut values = vec![];
            loop {
                self.space()?;
                if self.eat("]") {
                    break;
                }
                values.push(self.node(depth + 1)?);
                self.space()?;
                if self.eat("]") {
                    break;
                }
                self.expect(",")?;
            }
            return Ok(Options::array(values).at(self.source(start, self.pos)));
        }
        let string = matches!(self.peek(), Some('\'' | '"'));
        if string {
            self.quoted()?;
        } else {
            while self
                .peek()
                .is_some_and(|c| !c.is_whitespace() && !",}]".contains(c))
            {
                if self.text[self.pos..].starts_with("//")
                    || self.text[self.pos..].starts_with("/*")
                {
                    break;
                }
                self.bump();
            }
        }
        let source = self.source(start, self.pos);
        let raw = &self.text[start..self.pos];
        json5::from_str::<serde::de::IgnoredAny>(raw)
            .map_err(|e| Error::new(&source, e.to_string()))?;
        let value = match raw {
            "true" => Value::Bool(true),
            "false" => Value::Bool(false),
            "null" => Value::Null,
            _ if string => {
                Value::String(json5::from_str(raw).map_err(|e| Error::new(&source, e.to_string()))?)
            }
            _ => Value::Number(raw.into()),
        };
        Ok(Options::new(value).at(source))
    }
    fn or(&mut self, depth: usize) -> Result<Condition, Error> {
        let mut value = self.and(depth)?;
        let mut count = 0;
        loop {
            self.space()?;
            if !self.eat("||") {
                return Ok(value);
            }
            count += 1;
            self.depth(depth + count)?;
            value = Condition::Or(Box::new(value), Box::new(self.and(depth + count)?));
        }
    }
    fn and(&mut self, depth: usize) -> Result<Condition, Error> {
        let mut value = self.condition(depth)?;
        let mut count = 0;
        loop {
            self.space()?;
            if !self.eat("&&") {
                return Ok(value);
            }
            count += 1;
            self.depth(depth + count)?;
            value = Condition::And(Box::new(value), Box::new(self.condition(depth + count)?));
        }
    }
    fn condition(&mut self, depth: usize) -> Result<Condition, Error> {
        self.depth(depth)?;
        self.space()?;
        if self.eat("(") {
            let value = self.or(depth + 1)?;
            self.expect(")")?;
            return Ok(value);
        }
        let dimension = self.name()?;
        let dimension = match dimension.value.as_str() {
            "cols" => Dimension::Cols,
            "rows" => Dimension::Rows,
            _ => return Err(Error::new(&dimension.source, "Expected cols or rows")),
        };
        self.space()?;
        let comparison = if self.eat("<=") {
            Comparison::LessEqual
        } else if self.eat(">=") {
            Comparison::GreaterEqual
        } else if self.eat("<") {
            Comparison::Less
        } else if self.eat(">") {
            Comparison::Greater
        } else {
            return Err(self.error("Expected <, <=, > or >="));
        };
        self.space()?;
        let start = self.pos;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.bump();
        }
        let value = self.text[start..self.pos]
            .parse::<u16>()
            .map_err(|_| self.error("Expected an integer from 0 to 65535"))?;
        Ok(Condition::Compare(dimension, comparison, value))
    }
}
