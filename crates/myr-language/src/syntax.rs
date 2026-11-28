//! Lossless tokens for editor recovery and formatting. Validation remains in the parser.
use std::ops::Range;
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    Word,
    Quoted,
    Symbol,
    Whitespace,
    LineComment,
    BlockComment,
}
#[derive(Clone, Debug)]
pub struct Token {
    pub kind: Kind,
    pub bytes: Range<usize>,
}
impl Token {
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.bytes.clone()]
    }
    pub fn trivia(&self) -> bool {
        matches!(
            self.kind,
            Kind::Whitespace | Kind::LineComment | Kind::BlockComment
        )
    }
    pub fn name(&self, source: &str) -> Option<String> {
        match self.kind {
            Kind::Word => Some(self.text(source).into()),
            Kind::Quoted => json5::from_str(self.text(source)).ok(),
            _ => None,
        }
    }
}
pub fn tokens(source: &str) -> Vec<Token> {
    let mut result = vec![];
    let mut chars = source.char_indices().peekable();
    while let Some((start, ch)) = chars.next() {
        let kind = if ch.is_whitespace() || ch == '\u{feff}' {
            while chars.peek().is_some_and(|(_, c)| c.is_whitespace()) {
                chars.next();
            }
            Kind::Whitespace
        } else if ch == '/' && chars.peek().is_some_and(|(_, c)| *c == '/') {
            chars.next();
            while chars.peek().is_some_and(|(_, c)| !matches!(c, '\n' | '\r')) {
                chars.next();
            }
            Kind::LineComment
        } else if ch == '/' && chars.peek().is_some_and(|(_, c)| *c == '*') {
            chars.next();
            while let Some((_, c)) = chars.next() {
                if c == '*' && chars.peek().is_some_and(|(_, c)| *c == '/') {
                    chars.next();
                    break;
                }
            }
            Kind::BlockComment
        } else if matches!(ch, '\'' | '"') {
            while let Some(&(_, c)) = chars.peek() {
                if matches!(c, '\n' | '\r') {
                    break;
                }
                chars.next();
                if c == ch {
                    break;
                }
                if c == '\\'
                    && let Some((_, escaped)) = chars.next()
                    && escaped == '\r'
                    && chars.peek().is_some_and(|(_, c)| *c == '\n')
                {
                    chars.next();
                }
            }
            Kind::Quoted
        } else if "{}[]():,<>!=&|".contains(ch) {
            Kind::Symbol
        } else {
            while let Some(&(i, c)) = chars.peek() {
                if c.is_whitespace()
                    || "{}[]():,<>!=&|\"'".contains(c)
                    || source[i..].starts_with("//")
                    || source[i..].starts_with("/*")
                {
                    break;
                }
                chars.next();
            }
            Kind::Word
        };
        result.push(Token {
            kind,
            bytes: start..chars.peek().map_or(source.len(), |(i, _)| *i),
        });
    }
    result
}
pub(crate) fn declaration_starts(source: &str) -> Vec<usize> {
    let tokens: Vec<_> = tokens(source).into_iter().filter(|t| !t.trivia()).collect();
    let mut starts = vec![];
    let mut depth = 0usize;
    let mut line_start = 0usize;
    let mut previous_end = 0usize;
    for (i, token) in tokens.iter().enumerate() {
        let text = token.text(source);
        if let Some(offset) = source[previous_end..token.bytes.start].rfind(['\n', '\r']) {
            line_start = previous_end + offset + 1;
        }
        previous_end = token.bytes.end;
        let at_line_start = source[line_start..token.bytes.start].trim().is_empty();
        if token.kind == Kind::Word
            && matches!(text, "app" | "pane" | "screen")
            && (depth == 0 || at_line_start)
            && (if text == "app" {
                tokens.get(i + 1).is_none_or(|t| t.text(source) == "{")
            } else {
                tokens.get(i + 1).and_then(|t| t.name(source)).is_some()
                    && tokens.get(i + 2).is_none_or(|t| {
                        matches!(t.text(source), "{" | "[" | "app" | "pane" | "screen")
                    })
            })
        {
            starts.push(token.bytes.start);
        }
        match text {
            "{" | "[" => depth += 1,
            "}" | "]" => depth = depth.saturating_sub(1),
            _ => (),
        }
    }
    starts
}
