use super::*;
use crate::scroll::{ScrollMetrics, ScrollState};
use ratatui::layout::Rect;
use std::ops::Range;

/// A multiline editor that wraps at grapheme boundaries and scrolls by display row.
#[derive(Clone, Debug)]
pub struct TextArea {
    input: TextInput,
    width: usize,
    scroll: ScrollState,
    follow_cursor: bool,
    preferred_column: Option<usize>,
}

/// A snapshot of the visible rows and cursor for a `TextArea`.
pub struct TextAreaViewport {
    /// Visible rows in display order, with line breaks omitted.
    pub lines: Vec<String>,
    /// Zero-based `(column, row)` in terminal cells relative to the viewport.
    /// Use these coordinates only when `cursor_visible` is `true`.
    pub cursor: (u16, u16),
    /// Whether the cursor row is in view and at least one cell is available for text.
    pub cursor_visible: bool,
    /// Vertical scroll position and dimensions in wrapped rows.
    pub scroll: ScrollMetrics,
}

impl TextArea {
    /// Normalizes `value` as `insert` does and places the cursor at the start.
    pub fn new(value: impl Into<String>) -> Self {
        let mut area = Self {
            input: TextInput::default(),
            width: 79,
            scroll: ScrollState::default(),
            follow_cursor: true,
            preferred_column: None,
        };
        area.insert(&value.into());
        area.input.cursor = 0;
        area
    }
    /// Borrows the full text with `\n` line endings. Soft wraps leave the text unchanged.
    pub fn value(&self) -> &str {
        self.input.value()
    }
    /// Scrolls by display rows, positive down and negative up, keeping the cursor in place.
    /// Returns `true` if the view moved, which suspends automatic cursor tracking.
    pub fn scroll(&mut self, amount: i32) -> bool {
        let changed = self.scroll.scroll(amount);
        if changed {
            self.follow_cursor = false;
        }
        changed
    }
    /// Resumes cursor tracking so the next `viewport` call brings the cursor into view.
    pub fn focus_cursor(&mut self) {
        self.follow_cursor = true;
    }
    /// Inserts text at the cursor, advances past it and resumes cursor tracking.
    /// Converts `CRLF` and `CR` to `\n`, preserves `\n` and drops other control
    /// characters, including tabs.
    pub fn insert(&mut self, value: &str) {
        self.follow_cursor = true;
        let clean: String = value
            .replace("\r\n", "\n")
            .replace('\r', "\n")
            .chars()
            .filter(|c| *c == '\n' || !c.is_control())
            .collect();
        self.input.insert_clean(&clean);
        self.preferred_column = None;
    }
    fn rows(&self) -> Vec<Range<usize>> {
        let mut rows = Vec::new();
        let mut start = 0;
        let mut used = 0;
        for (offset, grapheme) in self.value().grapheme_indices(true) {
            if grapheme == "\n" {
                rows.push(start..offset);
                start = offset + 1;
                used = 0;
            } else {
                if used + grapheme.width() > self.width && offset > start {
                    rows.push(start..offset);
                    start = offset;
                    used = 0;
                }
                used += grapheme.width();
            }
        }
        rows.push(start..self.value().len());
        rows
    }
    fn cursor_row(&self, rows: &[Range<usize>]) -> usize {
        rows.iter()
            .rposition(|row| row.start <= self.input.cursor)
            .unwrap_or(0)
    }
    fn vertical(&mut self, down: bool) {
        let rows = self.rows();
        let current = self.cursor_row(&rows);
        let column = self.value()[rows[current].start..self.input.cursor].width();
        let column = *self.preferred_column.get_or_insert(column);
        let next = if down {
            (current + 1).min(rows.len() - 1)
        } else {
            current.saturating_sub(1)
        };
        if next == current {
            return;
        }
        let row = &rows[next];
        let mut used = 0;
        let mut cursor = row.start;
        for (offset, grapheme) in self.value()[row.clone()].grapheme_indices(true) {
            if used + grapheme.width() > column {
                break;
            }
            used += grapheme.width();
            cursor = row.start + offset + grapheme.len();
        }
        // A wrapped row's end is the next row's start; keep vertical motion on its target row.
        if next + 1 < rows.len() && cursor == rows[next + 1].start && cursor > row.start {
            cursor = row.start
                + self.value()[row.clone()]
                    .grapheme_indices(true)
                    .next_back()
                    .unwrap()
                    .0;
        }
        self.input.cursor = cursor;
    }
    /// Resumes cursor tracking and returns `true` if the key changed the text or cursor.
    /// `Up` and `Down` follow wrapped rows and remember the preferred cell column.
    /// `Home` and `End` move within the logical line. Add `Ctrl` to reach either end
    /// of the document.
    pub fn edit(&mut self, key: KeyEvent) -> bool {
        self.follow_cursor = true;
        let before = (self.value().to_owned(), self.input.cursor);
        if key.modifiers.contains(KeyModifiers::SUPER) {
            return false;
        }
        if key.modifiers.contains(KeyModifiers::ALT) {
            let changed = self.input.edit(key);
            if changed {
                self.preferred_column = None;
            }
            return changed;
        }
        if key.modifiers.contains(KeyModifiers::CONTROL) {
            match key.code {
                KeyCode::Home => self.input.cursor = 0,
                KeyCode::End => self.input.cursor = self.value().len(),
                _ => {
                    self.input.edit(key);
                }
            }
            self.preferred_column = None;
        } else {
            match key.code {
                KeyCode::Up => self.vertical(false),
                KeyCode::Down => self.vertical(true),
                KeyCode::Enter => self.insert("\n"),
                KeyCode::Home | KeyCode::End => {
                    self.input.cursor = if key.code == KeyCode::Home {
                        self.value()[..self.input.cursor]
                            .rfind('\n')
                            .map_or(0, |i| i + 1)
                    } else {
                        self.value()[self.input.cursor..]
                            .find('\n')
                            .map_or(self.value().len(), |i| self.input.cursor + i)
                    };
                    self.preferred_column = None;
                }
                _ => {
                    self.input.edit(key);
                    self.preferred_column = None;
                }
            }
        }
        before != (self.value().to_owned(), self.input.cursor)
    }
    /// Lays out the text in `width` columns by `height` rows and updates scrolling.
    /// Wrapping leaves one cell for the cursor and two more for an overflow scrollbar
    /// when space permits. This layout determines how subsequent vertical keys move.
    pub fn viewport(&mut self, width: u16, height: u16) -> TextAreaViewport {
        // Leave a cell for the caret when a line fills its available text width.
        self.width = usize::from(width.saturating_sub(1).max(1));
        let mut rows = self.rows();
        if rows.len() > usize::from(height) {
            self.width = usize::from(width.saturating_sub(3).max(1));
            rows = self.rows();
        }
        let cursor_row = self.cursor_row(&rows);
        self.scroll.update(rows.len(), usize::from(height));
        if self.follow_cursor {
            self.scroll.follow(cursor_row);
        }
        let offset = self.scroll.offset();
        let column = self.value()[rows[cursor_row].start..self.input.cursor].width();
        let content_width = self
            .scroll
            .metrics()
            .content_area(Rect::new(0, 0, width, height))
            .width;
        TextAreaViewport {
            lines: rows
                .iter()
                .skip(offset)
                .take(usize::from(height))
                .map(|row| self.value()[row.clone()].to_owned())
                .collect(),
            cursor: (
                column.min(usize::from(content_width.saturating_sub(1))) as u16,
                cursor_row.saturating_sub(offset).min(u16::MAX as usize) as u16,
            ),
            cursor_visible: content_width > 0
                && (offset..offset.saturating_add(usize::from(height))).contains(&cursor_row),
            scroll: self.scroll.metrics(),
        }
    }
}
