//! Optional diagnostic viewer. Hosts supply entries and own collection, retention and persistence.
mod content;
mod pane;

pub use pane::{LogPane, LogSettings};

use crate::{
    focus::{Kind, Mode, PaneId},
    input::TextInput,
    interaction::FilterSession,
    keys::{Action, Binding, Keymap},
    scroll::ScrollState,
    selection::Motion,
    theme::{Role, Theme},
};
use content::{Anchor, Content};
use crossterm::event::KeyEvent;
use ratatui::{Frame, layout::Rect, text::Line};

/// Presentation data, independent of a logger, timestamp format or storage backend.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LogEntry {
    /// Stable, unique host identity. Empty IDs preserve offsets but cannot anchor live updates.
    pub id: String,
    /// Host-formatted time shown before the operation. Leave empty to omit it.
    pub timestamp: String,
    /// Operation name shown in the heading and searched alongside the message.
    pub operation: String,
    /// Muted text below the heading, excluded from filter matching.
    pub context: String,
    /// Searchable diagnostic text displayed with `Role::Negative`.
    pub message: String,
    /// Additional text blocks shown in order for each match. Each can span multiple lines.
    pub details: Vec<String>,
}

/// A live-updatable diagnostic view in host-supplied order. Compose with `Pane` in fixed or floating layouts.
pub struct LogView {
    entries: Vec<LogEntry>,
    source: Option<String>,
    error: Option<String>,
    scroll: ScrollState,
    query: String,
    filter: Option<FilterSession<(ScrollState, Option<Anchor>)>>,
    area: Rect,
}
impl LogView {
    /// Take the entries in display order and start at the top with an empty query.
    pub fn new(entries: Vec<LogEntry>) -> Self {
        Self {
            entries,
            source: None,
            error: None,
            scroll: ScrollState::default(),
            query: String::new(),
            filter: None,
            area: Rect::default(),
        }
    }
    /// A storage path or other host-provided source label; no filesystem access is performed.
    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = Some(source.into());
        self
    }
    /// A collection/storage failure displayed separately from the retained entries.
    pub fn with_error(mut self, error: impl Into<String>) -> Self {
        self.error = Some(error.into());
        self
    }
    /// Replace a host snapshot without resetting the filter or jumping away from a retained entry.
    /// At the top, newly prepended entries remain visible. Elsewhere, stable IDs anchor the
    /// wrapped line being read. If retention removes that entry, the offset is clamped.
    /// Returns false for an unchanged snapshot, so hosts can avoid idle redraws.
    pub fn update(&mut self, entries: Vec<LogEntry>, error: Option<String>) -> bool {
        if self.entries == entries && self.error == error {
            return false;
        }
        let anchor = self
            .content(&self.query)
            .anchor(self.scroll.offset(), self.area);
        self.entries = entries;
        self.error = error;
        self.restore_anchor(anchor.as_ref());
        true
    }
    fn content(&self, query: &str) -> Content {
        Content::new(
            &self.entries,
            self.source.as_deref(),
            self.error.as_deref(),
            query,
        )
    }
    fn restore_anchor(&mut self, anchor: Option<&Anchor>) {
        let content = self.content(&self.query);
        if let Some(offset) = anchor.and_then(|a| content.offset(a, self.area)) {
            self.scroll.restore_offset(offset);
        }
        if !self.area.is_empty() {
            self.scroll
                .update(content.height(self.area), usize::from(self.area.height));
        }
    }
    /// Return `Mode::Filter` only during editing. An accepted filter uses `Mode::Normal`.
    pub fn mode(&self) -> Mode {
        if self.filter.is_some() {
            Mode::Filter
        } else {
            Mode::Normal
        }
    }
    /// Borrow the current filter, including edits in progress. Matching uses the
    /// operation and message together and ignores case.
    pub fn query(&self) -> &str {
        &self.query
    }
    /// Place the active input using the host's input-area policy.
    pub fn filter_input(&self) -> Option<&TextInput> {
        self.filter.as_ref().map(|filter| &filter.input)
    }
    /// Send an editing key to the active filter. Changing the query scrolls to the top.
    /// Keys have no effect outside filter mode.
    pub fn text(&mut self, key: KeyEvent) {
        if let Some(filter) = &mut self.filter {
            filter.input.edit(key);
            self.update_query();
        }
    }
    /// Insert text at the filter cursor, dropping control characters. A changed query
    /// scrolls to the top. Pasting outside filter mode has no effect.
    pub fn paste(&mut self, text: &str) {
        if let Some(filter) = &mut self.filter {
            filter.input.insert(text);
            self.update_query();
        }
    }
    fn update_query(&mut self) {
        if let Some(filter) = &self.filter
            && filter.input.value() != self.query
        {
            self.query = filter.input.value().into();
            self.scroll.restore_offset(0);
        }
    }
    /// Format the `/` shortcut and query, using a dash when the filter is empty.
    pub fn controls(&self, theme: Theme) -> Line<'static> {
        Line::from(vec![
            theme.span("/", Role::Keybind),
            theme.span(" Filter: ", Role::Muted),
            theme.span(
                if self.query.is_empty() {
                    "—".into()
                } else {
                    visible(&self.query)
                },
                Role::Text,
            ),
        ])
    }
    /// Count wrapped rows above the viewport, including rows for the source and error.
    pub fn offset(&self) -> usize {
        self.scroll.offset()
    }
    /// Scroll by wrapped rows. Positive values move down, negative values move up.
    /// Return `true` only if the offset changed.
    pub fn scroll(&mut self, amount: i32) -> bool {
        self.scroll.scroll(amount)
    }
    /// Filter edits preview immediately. Enter keeps them; Escape restores the query and viewport.
    /// Hosts retain close, command, focus and navigation policy in Normal mode.
    pub fn action(&mut self, action: Action) -> bool {
        match action {
            Action::Filter if self.filter.is_none() => {
                let anchor = self
                    .content(&self.query)
                    .anchor(self.scroll.offset(), self.area);
                self.filter = Some(FilterSession::new(
                    &self.query,
                    (self.scroll.clone(), anchor),
                ));
                return true;
            }
            Action::Escape if self.filter.is_some() => {
                let (query, (scroll, anchor)) = self.filter.take().unwrap().cancel();
                self.query = query;
                self.scroll = scroll;
                self.restore_anchor(anchor.as_ref());
                return true;
            }
            Action::Accept if self.filter.is_some() => {
                self.query = self.filter.take().unwrap().accept();
                return true;
            }
            _ => (),
        }
        let motion = match action {
            Action::Down => Motion::Down(1),
            Action::Up => Motion::Up(1),
            Action::First => Motion::First,
            Action::Last => Motion::Last,
            Action::HalfDown => Motion::Down((self.scroll.visible() / 2).max(1)),
            Action::HalfUp => Motion::Up((self.scroll.visible() / 2).max(1)),
            _ => return false,
        };
        self.scroll.move_view(motion)
    }
    /// Return all matching entries as styled lines before wrapping or scrolling.
    /// Source and error text appear regardless of the query. Newlines split lines
    /// and other control characters are escaped.
    pub fn lines(&self, theme: Theme) -> Vec<Line<'static>> {
        self.content(&self.query).lines(theme)
    }
    /// Render into a pane's content rectangle; the host supplies the surrounding chrome.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        self.area = area;
        self.scroll
            .render_text(frame, area, self.lines(theme), theme);
    }
}
fn visible(text: &str) -> String {
    text.chars()
        .flat_map(|c| {
            if c.is_control() && c != '\n' {
                c.escape_default().collect::<Vec<_>>()
            } else {
                vec![c]
            }
        })
        .collect()
}

/// Standard movement and filter bindings scoped to this preview pane.
pub fn bindings(pane: PaneId) -> Vec<Binding> {
    Keymap::standard()
        .into_iter()
        .filter(|binding| binding.kind == Some(Kind::Rows))
        .filter(|binding| {
            matches!(
                binding.action,
                Action::Down
                    | Action::Up
                    | Action::First
                    | Action::Last
                    | Action::HalfDown
                    | Action::HalfUp
                    | Action::Filter
            )
        })
        .map(|binding| binding.kind(Kind::Preview).pane(pane))
        .collect()
}
