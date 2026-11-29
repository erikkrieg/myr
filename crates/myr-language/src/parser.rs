use myr_layout::*;
use std::{collections::BTreeMap, io::Read, path::Path};

const MAX_BYTES: usize = 1024 * 1024;
const MAX_DEPTH: usize = 64;

/// Original text and declaration ranges are retained for future scoped editor operations.
#[derive(Clone, Debug)]
pub struct Document {
    pub source: String,
    pub text: String,
    pub declarations: Vec<Source>,
    pub overrides: Overrides,
    pub warnings: Vec<Warning>,
}
#[derive(Clone, Debug)]
pub struct Warning {
    pub source: Source,
    pub message: String,
    pub related: Vec<Source>,
}
/// Read declarations without choosing their application or user layer.
pub fn read(path: impl AsRef<Path>) -> Result<Document, Error> {
    let path = path.as_ref();
    parse(&path.display().to_string(), &read_text(path)?)
}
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
    pub document: Document,
    pub errors: Vec<Error>,
}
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
                        Some(parser.layout(0)?)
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
pub fn options_after(document: &Document, name: &Source) -> Result<Option<Options>, Error> {
    let mut parser = parser_at(document, name.bytes.end);
    if parser.next_is('{')? {
        parser.object(0).map(Some)
    } else {
        Ok(None)
    }
}
pub fn missing_comma(document: &Document, object: &Options) -> Result<Option<usize>, Error> {
    if let Some(last) = object.fields()?.values().max_by_key(|v| v.source.bytes.end) {
        let mut parser = parser_at(document, last.source.bytes.end);
        parser.space()?;
        Ok((parser.peek() != Some(',')).then_some(last.source.bytes.end))
    } else {
        Ok(None)
    }
}
pub fn remove_option(
    document: &Document,
    object: &Options,
    key: &str,
) -> Result<Vec<std::ops::Range<usize>>, Error> {
    let mut parser = parser_at(document, object.source.bytes.start);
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

pub fn insert_option(
    document: &Document,
    object: &Options,
    key: &str,
    value: &str,
) -> Result<String, Error> {
    let last = object.fields()?.values().max_by_key(|v| v.source.bytes.end);
    let separator = if let Some(last) = last {
        let mut parser = parser_at(document, last.source.bytes.end);
        parser.space()?;
        (parser.peek() != Some(',')).then_some(last.source.bytes.end)
    } else {
        None
    };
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
            "floating" => {
                for (name, value) in fields(node)? {
                    match name.as_str() {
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
fn grid_sizing(node: Options) -> Result<GridSizing, Error> {
    let mut sizing = GridSizing::default();
    for (key, value) in fields(node)? {
        match key.as_str() {
            "columns" => sizing.columns = Some(tracks(value)?),
            "rows" => sizing.rows = Some(tracks(value)?),
            "columnGap" => sizing.column_gap = Some(Located::at(value.decode()?, value.source)),
            "rowGap" => sizing.row_gap = Some(Located::at(value.decode()?, value.source)),
            _ => return Err(value.error(format!("Unknown grid sizing option {key:?}"))),
        }
    }
    Ok(sizing)
}
fn tracks(node: Options) -> Result<Located<Vec<Located<Track>>>, Error> {
    let Value::Array(values) = &node.value else {
        return Err(
            node.error("Expected an array of fixed cell counts or flexible weights such as '1fr'")
        );
    };
    let tracks = values
        .iter()
        .map(|value| {
            let track = match &value.value {
                Value::String(text) => {
                    let weight = text
                        .strip_suffix("fr")
                        .filter(|n| !n.is_empty() && n.bytes().all(|b| b.is_ascii_digit()))
                        .and_then(|n| n.parse::<u16>().ok())
                        .ok_or_else(|| {
                            value.error("Expected a positive integer flexible weight such as '1fr'")
                        })?;
                    Track::Flex(weight)
                }
                Value::Number(_) => Track::Fixed(value.decode()?),
                _ => {
                    return Err(
                        value.error("Expected a fixed cell count or flexible weight such as '1fr'")
                    );
                }
            };
            Ok(Located::at(track, value.source.clone()))
        })
        .collect::<Result<Vec<_>, Error>>()?;
    Ok(Located::at(tracks, node.source))
}

fn screen_patch(node: Options) -> Result<ScreenPatch, Error> {
    let mut patch = ScreenPatch::default();
    for (key, node) in fields(node)? {
        match key.as_str() {
            "title" => patch.title = Some(located(node.string()?)),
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
    fn layout(&mut self, depth: usize) -> Result<LayoutSpec, Error> {
        if depth > MAX_LAYOUT_DEPTH {
            return Err(self.error("Layout exceeds 16 child-group levels"));
        }
        let default = self.grid(depth)?;
        let mut variants = vec![];
        loop {
            let end = self.pos;
            self.space()?;
            if !matches!(self.peek(), Some('(' | 'c' | 'r')) {
                self.pos = end;
                break;
            }
            let start = self.pos;
            let condition = self.or(0)?;
            let end = crate::syntax::tokens(&self.text[start..self.pos])
                .into_iter()
                .filter(|t| !t.trivia())
                .next_back()
                .map_or(self.pos, |t| start + t.bytes.end);
            let condition = Located::at(condition, self.source(start, end));
            variants.push((condition, self.grid(depth)?));
        }
        Ok(LayoutSpec { default, variants })
    }
    fn group_start(&mut self) -> bool {
        let saved = self.pos;
        let found = (|| -> Result<bool, Error> {
            let keyword = self.name()?;
            Ok(keyword.value == "group"
                && &self.text[keyword.source.bytes] == "group"
                && self.name().is_ok()
                && self.next_is('[')?)
        })()
        .unwrap_or(false);
        self.pos = saved;
        found
    }
    fn grid(&mut self, depth: usize) -> Result<Located<GridSpec>, Error> {
        self.space()?;
        let start = self.pos;
        self.expect("[")?;
        let sizing = if self.next_is('{')? {
            let options = self.object(0)?;
            Some(Located::at(grid_sizing(options.clone())?, options.source))
        } else {
            None
        };
        let mut rows = vec![];
        let mut row = vec![];
        let mut groups = vec![];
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
            if self.group_start() {
                if !row.is_empty() {
                    rows.push(std::mem::take(&mut row));
                }
                self.expect("group")?;
                let name = self.name()?;
                valid_name(&name)?;
                groups.push(GroupSpec {
                    name,
                    layout: self.layout(depth + 1)?,
                });
                continue;
            }
            if !groups.is_empty() {
                return Err(self.error("Grid cells must precede group declarations"));
            }
            if !row.is_empty() && self.pos == separator_start {
                return Err(self.error("Grid cells must be separated by whitespace or comments"));
            }
            row.push(self.name()?);
        }
        let grid = GridSpec {
            cells: rows,
            sizing,
            groups,
        };
        let source = self.source(start, self.pos);
        grid.validate_sizing(&source)?;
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
