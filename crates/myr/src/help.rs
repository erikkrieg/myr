mod pane;
use crate::{
    keys::{Action, Binding, BindingGroup},
    picker::fuzzy_matches,
    scroll::ScrollState,
    selection::Motion,
    theme::{Role, Theme},
};
pub use pane::{HelpPane, HelpSettings};
use ratatui::{
    Frame,
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
};
use unicode_segmentation::UnicodeSegmentation;
use unicode_width::UnicodeWidthStr;

struct Entry {
    action: Action,
    group: BindingGroup,
    label: std::borrow::Cow<'static, str>,
    keys: Vec<String>,
}
struct Section {
    title: String,
    entries: Vec<Entry>,
}

/// A snapshot of context-specific bindings with independent filtering and text scrolling.
pub struct Help {
    sections: Vec<Section>,
    query: String,
    scroll: ScrollState,
}
impl Help {
    /// Snapshot the supplied bindings in section order. Within each section, combine
    /// shortcuts with the same action, group and label, then sort by group and label.
    /// The caller can drop the original bindings.
    pub fn new(groups: &[(&str, Vec<&Binding>)]) -> Self {
        let sections = groups
            .iter()
            .map(|(title, bindings)| {
                let mut entries: Vec<Entry> = vec![];
                for binding in bindings {
                    if let Some(entry) = entries.iter_mut().find(|entry| {
                        entry.action == binding.action
                            && entry.label == binding.label
                            && entry.group == binding.group
                    }) {
                        entry.keys.push(binding.key_label());
                    } else {
                        entries.push(Entry {
                            action: binding.action,
                            group: binding.group,
                            label: binding.label.clone(),
                            keys: vec![binding.key_label()],
                        });
                    }
                }
                entries.sort_by(|a, b| (a.group, &a.label).cmp(&(b.group, &b.label)));
                Section {
                    title: (*title).into(),
                    entries,
                }
            })
            .collect();
        Self {
            sections,
            query: String::new(),
            scroll: ScrollState::default(),
        }
    }
    /// Add command-only actions without registering synthetic keyboard shortcuts.
    pub fn with_commands(
        mut self,
        title: &str,
        group: BindingGroup,
        commands: impl IntoIterator<Item = crate::commands::Command>,
    ) -> Self {
        let entries: Vec<_> = commands
            .into_iter()
            .map(|command| Entry {
                action: command.action,
                group,
                label: command.description,
                keys: vec![format!(":{}", command.name)],
            })
            .collect();
        if entries.is_empty() {
            return self;
        }
        if let Some(section) = self
            .sections
            .iter_mut()
            .find(|section| section.title == title)
        {
            for entry in entries {
                if let Some(previous) = section.entries.iter_mut().find(|previous| {
                    previous.action == entry.action
                        && previous.group == entry.group
                        && previous.label == entry.label
                }) {
                    for key in entry.keys {
                        if !previous.keys.contains(&key) {
                            previous.keys.push(key);
                        }
                    }
                } else {
                    section.entries.push(entry);
                }
            }
            section
                .entries
                .sort_by(|a, b| (a.group, &a.label).cmp(&(b.group, &b.label)));
        } else {
            self.sections.push(Section {
                title: title.into(),
                entries,
            });
            self.sections
                .last_mut()
                .unwrap()
                .entries
                .sort_by(|a, b| (a.group, &a.label).cmp(&(b.group, &b.label)));
        }
        self
    }
    /// Borrow the current filter text. An empty query shows every section.
    pub fn query(&self) -> &str {
        &self.query
    }
    /// Filter by section title, group, key or description and scroll to the top.
    /// Matching ignores case and whitespace in the query.
    pub fn set_query(&mut self, query: String) {
        self.query = query;
        self.scroll.restore_offset(0);
    }
    /// Return the number of wrapped rows above the viewport.
    pub fn offset(&self) -> usize {
        self.scroll.offset()
    }
    /// Restore a zero-based row offset. The next render clamps it to the wrapped content.
    pub fn restore_offset(&mut self, offset: usize) {
        self.scroll.restore_offset(offset);
    }
    /// Return the last measured viewport height in terminal rows, initially zero.
    pub fn page_height(&self) -> usize {
        self.scroll.visible()
    }
    /// Scroll by wrapped rows. Positive values move down, negative values move up.
    /// Return `true` only if the offset changed.
    pub fn scroll(&mut self, amount: i32) -> bool {
        self.scroll.scroll(amount)
    }
    /// Move within the last measured range of wrapped rows. `Motion::Line` counts from one.
    pub fn move_view(&mut self, motion: Motion) {
        self.scroll.move_view(motion);
    }
    /// Format the full filtered help for `width` terminal columns, ignoring the scroll offset.
    /// Below 12 columns, keys and descriptions appear on separate lines.
    pub fn lines(&self, theme: Theme, width: u16) -> Vec<Line<'static>> {
        let available = usize::from(width).saturating_sub(4);
        let entries = || self.sections.iter().flat_map(|section| &section.entries);
        let group_width = entries()
            .map(|entry| entry.group.label().width())
            .max()
            .unwrap_or(0)
            .min(available / 3);
        let key_width = entries()
            .map(|entry| entry.keys.join(" / ").width())
            .max()
            .unwrap_or(0)
            .min(available / 3);
        let description_width = available.saturating_sub(group_width + key_width).max(1);
        let mut lines = vec![];
        for section in &self.sections {
            let matches = section
                .entries
                .iter()
                .filter(|entry| {
                    fuzzy_matches(&self.query, &section.title)
                        || fuzzy_matches(&self.query, entry.group.label())
                        || fuzzy_matches(&self.query, &entry.label)
                        || entry.keys.iter().any(|key| fuzzy_matches(&self.query, key))
                })
                .collect::<Vec<_>>();
            if matches.is_empty() && !self.query.is_empty() {
                continue;
            }
            if !lines.is_empty() {
                lines.push(Line::default());
            }
            lines.push(theme.line(&section.title, Role::Strong));
            if matches.is_empty() {
                lines.push(theme.line("No bindings in this context", Role::Muted));
            }
            let mut group = None;
            for entry in matches {
                let group_label = if group != Some(entry.group) {
                    lines.push(Line::default());
                    group = Some(entry.group);
                    entry.group.label()
                } else {
                    ""
                };
                if width < 12 {
                    if !group_label.is_empty() {
                        lines.push(theme.line(group_label, Role::Muted));
                    }
                    lines.push(theme.line(entry.keys.join(" / "), Role::Keybind));
                    lines.push(theme.line(entry.label.as_ref(), Role::Text));
                    continue;
                }
                let groups = wrap_cell(group_label, group_width);
                let keys = wrap_cell(&entry.keys.join(" / "), key_width);
                let descriptions = wrap_cell(&entry.label, description_width);
                for row in 0..groups.len().max(keys.len()).max(descriptions.len()) {
                    let group = groups.get(row).map_or("", String::as_str);
                    let key = keys.get(row).map_or("", String::as_str);
                    let description = descriptions.get(row).map_or("", String::as_str);
                    lines.push(Line::from(vec![
                        theme.span(group, Role::Muted),
                        " ".repeat(group_width - group.width() + 2).into(),
                        theme.span(key, Role::Keybind),
                        " ".repeat(key_width - key.width() + 2).into(),
                        theme.span(description, Role::Text),
                    ]));
                }
            }
        }
        if lines.is_empty() {
            lines.push(theme.line("No matching keybindings", Role::Muted));
        }
        lines
    }
    /// Draw the filtered help in `area`, updating the scroll range and reserving space
    /// for a scrollbar when the wrapped text overflows.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        let mut lines = self.lines(theme, area.width);
        if Paragraph::new(lines.clone())
            .wrap(Wrap { trim: false })
            .line_count(area.width)
            > usize::from(area.height)
        {
            lines = self.lines(theme, area.width.saturating_sub(2));
        }
        self.scroll.render_text(frame, area, lines, theme);
    }
}

fn wrap_cell(text: &str, width: usize) -> Vec<String> {
    let width = width.max(1);
    let mut lines = Vec::new();
    let mut line = String::new();
    for word in text.split_whitespace() {
        if !line.is_empty() && line.width() + 1 + word.width() > width {
            lines.push(std::mem::take(&mut line));
        }
        if !line.is_empty() {
            line.push(' ');
        }
        for grapheme in word.graphemes(true) {
            if !line.is_empty() && line.width() + grapheme.width() > width {
                lines.push(std::mem::take(&mut line));
            }
            line.push_str(grapheme);
        }
    }
    if !line.is_empty() {
        lines.push(line);
    }
    lines
}
