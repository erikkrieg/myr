//! Optional, lossless JSON/JSON5 highlighting for text panes.
//!
//! This is a tolerant lexer, not a validator or formatter. Hosts retain ownership
//! of source text and validation; even incomplete drafts remain readable.
use crate::text::SemanticLine;
use crate::theme::{Role, Theme};
use ratatui::text::{Line, Span};

#[derive(Clone, Copy)]
enum Kind {
    Space,
    Comment,
    String,
    Atom,
    Punctuation,
}
struct Token<'a> {
    text: &'a str,
    kind: Kind,
}
impl Token<'_> {
    fn trivia(&self) -> bool {
        matches!(self.kind, Kind::Space | Kind::Comment)
    }
    fn role(&self, key: bool) -> Role {
        match self.kind {
            Kind::String | Kind::Atom if key => Role::CodeKey,
            Kind::String => Role::CodeString,
            Kind::Comment | Kind::Punctuation => Role::Muted,
            Kind::Atom => match self.text {
                "true" | "false" | "null" => Role::CodeLiteral,
                text if matches!(text.trim_start_matches(['+', '-']), "Infinity" | "NaN")
                    || text.starts_with(|c: char| {
                        c.is_ascii_digit() || matches!(c, '+' | '-' | '.')
                    }) =>
                {
                    Role::CodeNumber
                }
                _ => Role::Text,
            },
            Kind::Space => Role::Text,
        }
    }
}

/// Style JSON5 without changing its text. Supports JSON as a subset.
///
/// Returns ordinary Ratatui lines for composition with a pane, paragraph or
/// scroll state. Highlight on source/theme changes rather than on every frame.
/// Joining the returned lines with `\n` reproduces the input, including empty lines.
pub fn highlight(source: &str, theme: Theme) -> Vec<Line<'static>> {
    semantic(source)
        .iter()
        .map(|line| line.resolve(theme))
        .collect()
}

/// Highlight retained JSON5 once; colors resolve against the theme on each draw.
/// Joining the lines with `\n` preserves the source, including empty lines.
pub fn semantic(source: &str) -> Vec<SemanticLine> {
    let tokens = tokenize(source);
    let mut lines = vec![vec![]];
    for (index, token) in tokens.iter().enumerate() {
        let key = matches!(token.kind, Kind::String | Kind::Atom)
            && tokens[index + 1..]
                .iter()
                .find(|next| !next.trivia())
                .is_some_and(|next| next.text == ":");
        let role = token.role(key);
        for (part, text) in token.text.split('\n').enumerate() {
            if part > 0 {
                lines.push(vec![]);
            }
            if !text.is_empty() {
                lines
                    .last_mut()
                    .unwrap()
                    .push((Span::raw(text.to_owned()), role));
            }
        }
    }
    lines.into_iter().map(SemanticLine::spans).collect()
}

fn tokenize(mut source: &str) -> Vec<Token<'_>> {
    let mut tokens = Vec::new();
    while let Some(first) = source.chars().next() {
        let (kind, end) = if source.starts_with("//") {
            (
                Kind::Comment,
                source
                    .find(['\n', '\r', '\u{2028}', '\u{2029}'])
                    .unwrap_or(source.len()),
            )
        } else if let Some(comment) = source.strip_prefix("/*") {
            (
                Kind::Comment,
                comment.find("*/").map_or(source.len(), |end| end + 4),
            )
        } else if first.is_whitespace() || first == '\u{feff}' {
            (
                Kind::Space,
                prefix_len(source, |c| c.is_whitespace() || c == '\u{feff}'),
            )
        } else if matches!(first, '\'' | '"') {
            (Kind::String, quoted_len(source, first))
        } else if delimiter(first) {
            (Kind::Punctuation, first.len_utf8())
        } else {
            (
                Kind::Atom,
                prefix_len(source, |c| !c.is_whitespace() && !delimiter(c)),
            )
        };
        tokens.push(Token {
            text: &source[..end],
            kind,
        });
        source = &source[end..];
    }
    tokens
}

fn delimiter(c: char) -> bool {
    matches!(c, '{' | '}' | '[' | ']' | ':' | ',' | '\'' | '"' | '/')
}
fn prefix_len(source: &str, accepts: impl Fn(char) -> bool) -> usize {
    source
        .chars()
        .take_while(|c| accepts(*c))
        .map(char::len_utf8)
        .sum()
}
fn quoted_len(source: &str, quote: char) -> usize {
    let mut escaped = false;
    for (offset, c) in source.char_indices().skip(1) {
        if escaped {
            escaped = false;
        } else if c == '\\' {
            escaped = true;
        } else if c == quote {
            return offset + c.len_utf8();
        }
    }
    source.len()
}
