//! Lossless tokens for editor recovery and formatting. Validation remains in the parser.
use std::ops::Range;
/// How a token is written, before the parser checks its meaning.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// Unquoted text such as a name, keyword, or numeric literal.
    Word,
    /// Text starting with a single or double quote, including any closing quote.
    Quoted,
    /// One punctuation or operator character. For example, `<=` spans two tokens.
    Symbol,
    /// Whitespace, including line breaks and a leading byte order mark.
    Whitespace,
    /// A `//` comment up to but excluding the line break.
    LineComment,
    /// A `/*` comment through the first `*/` or the end of the input.
    BlockComment,
}
/// A span in the original input. Keep the source text to read the token.
#[derive(Clone, Debug)]
pub struct Token {
    /// Category used to distinguish names, punctuation, whitespace, and comments.
    pub kind: Kind,
    /// Zero-based UTF-8 byte range in the source, with an exclusive end.
    pub bytes: Range<usize>,
}
impl Token {
    /// Borrows the exact spelling from the input passed to `tokens`.
    /// Panics if the range is out of bounds or splits a UTF-8 character.
    pub fn text<'a>(&self, source: &'a str) -> &'a str {
        &source[self.bytes.clone()]
    }
    /// Returns `true` for whitespace and comments, including those spanning lines.
    pub fn trivia(&self) -> bool {
        matches!(
            self.kind,
            Kind::Whitespace | Kind::LineComment | Kind::BlockComment
        )
    }
    /// Copies a bare word or decodes a quoted JSON5 string from the original `source`.
    /// Returns `None` for malformed strings and all other token kinds.
    pub fn name(&self, source: &str) -> Option<String> {
        match self.kind {
            Kind::Word => Some(self.text(source).into()),
            Kind::Quoted => json5::from_str(self.text(source)).ok(),
            _ => None,
        }
    }
}
/// Splits `source` into contiguous tokens that cover every byte in order.
/// Unfinished strings and comments still produce tokens. Use `parse` to check syntax.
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
