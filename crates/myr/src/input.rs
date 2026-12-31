mod textarea;
pub use textarea::{TextArea, TextAreaViewport};

use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
use std::ops::Range;
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

/// A single-line editor, empty by default. `Left`, `Right`, `Backspace` and
/// `Delete` operate on Unicode grapheme clusters.
#[derive(Clone, Debug, Default)]
pub struct TextInput {
    text: String,
    cursor: usize,
}
impl TextInput {
    /// Takes the initial text verbatim and places the cursor at the end.
    pub fn new(value: impl Into<String>) -> Self {
        let text = value.into();
        let cursor = text.len();
        Self { text, cursor }
    }
    /// Borrows the full value, including text outside the viewport.
    pub fn value(&self) -> &str {
        &self.text
    }
    /// Replaces the entire value verbatim and moves the cursor to the end.
    pub fn set(&mut self, value: impl Into<String>) {
        *self = Self::new(value);
    }
    fn previous(&self) -> usize {
        self.text[..self.cursor]
            .grapheme_indices(true)
            .next_back()
            .map_or(0, |(i, _)| i)
    }
    fn next(&self) -> usize {
        self.text[self.cursor..]
            .graphemes(true)
            .next()
            .map_or(self.cursor, |g| self.cursor + g.len())
    }
    /// Inserts `value` at the cursor, discarding control characters including tabs and
    /// line breaks. The cursor advances to a grapheme boundary after the insertion.
    pub fn insert(&mut self, value: &str) {
        let clean: String = value.chars().filter(|c| !c.is_control()).collect();
        self.insert_clean(&clean);
    }
    fn insert_clean(&mut self, clean: &str) {
        self.replace_range(self.cursor..self.cursor, clean);
    }
    fn replace_range(&mut self, range: Range<usize>, value: &str) {
        self.cursor = range.start + value.len();
        self.text.replace_range(range, value);
        // Insertion and deletion can both join graphemes across the cursor.
        if self.cursor < self.text.len() {
            self.cursor = self
                .text
                .grapheme_indices(true)
                .find(|&(i, _)| i >= self.cursor)
                .map_or(self.text.len(), |(i, _)| i);
        }
    }
    fn delete_previous_word(&mut self) {
        let end = self.cursor;
        while self.cursor > 0 && self.text[self.previous()..self.cursor].trim().is_empty() {
            self.cursor = self.previous();
        }
        while self.cursor > 0 && !self.text[self.previous()..self.cursor].trim().is_empty() {
            self.cursor = self.previous();
        }
        self.replace_range(self.cursor..end, "");
    }
    pub(crate) fn is_typing(key: KeyEvent) -> bool {
        matches!(key.code, KeyCode::Char(c) if !c.is_control())
            && !key
                .modifiers
                .intersects(KeyModifiers::CONTROL | KeyModifiers::ALT | KeyModifiers::SUPER)
    }
    /// Applies an editing key and returns `true` if the text or cursor changed.
    /// `Ctrl+W`, `Ctrl+Backspace` and `Alt+Backspace` delete whitespace before the
    /// cursor and the preceding word, leaving the suffix intact.
    pub fn edit(&mut self, key: KeyEvent) -> bool {
        let before = (self.text.clone(), self.cursor);
        let word_backspace = match key.code {
            KeyCode::Backspace => key
                .modifiers
                .intersects(KeyModifiers::ALT | KeyModifiers::CONTROL),
            // Some terminals encode Backspace as Ctrl-H rather than DEL.
            KeyCode::Char('h') => key
                .modifiers
                .contains(KeyModifiers::ALT | KeyModifiers::CONTROL),
            _ => false,
        };
        if word_backspace && !key.modifiers.contains(KeyModifiers::SUPER) {
            self.delete_previous_word();
        } else if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Char('a') => self.cursor = 0,
                KeyCode::Char('e') => self.cursor = self.text.len(),
                KeyCode::Char('u') => {
                    self.text.drain(..self.cursor);
                    self.cursor = 0;
                }
                KeyCode::Char('k') => {
                    self.text.truncate(self.cursor);
                }
                KeyCode::Char('w') => self.delete_previous_word(),
                _ => {}
            }
        } else if !key
            .modifiers
            .intersects(KeyModifiers::ALT | KeyModifiers::SUPER)
        {
            match key.code {
                KeyCode::Char(c) if Self::is_typing(key) => self.insert(&c.to_string()),
                KeyCode::Left => self.cursor = self.previous(),
                KeyCode::Right => self.cursor = self.next(),
                KeyCode::Home => self.cursor = 0,
                KeyCode::End => self.cursor = self.text.len(),
                KeyCode::Backspace if self.cursor > 0 => {
                    self.replace_range(self.previous()..self.cursor, "");
                }
                KeyCode::Delete if self.cursor < self.text.len() => {
                    self.replace_range(self.cursor..self.next(), "");
                }
                _ => {}
            }
        }
        before != (self.text.clone(), self.cursor)
    }
    /// Returns a horizontally scrolled value and a terminal-cell cursor offset.
    pub fn viewport(&self, width: usize) -> (String, usize) {
        if width == 0 {
            return (String::new(), 0);
        }
        let mut start = self.cursor;
        let mut cursor_width = 0;
        for (i, g) in self.text[..self.cursor].grapheme_indices(true).rev() {
            if cursor_width + g.width() >= width {
                break;
            }
            start = i;
            cursor_width += g.width();
        }
        let mut value = String::new();
        let mut used = 0;
        for g in self.text[start..].graphemes(true) {
            if used + g.width() > width {
                break;
            }
            value.push_str(g);
            used += g.width();
        }
        (value, cursor_width)
    }
}
