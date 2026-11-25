use super::{LogEntry, visible};
use crate::{
    picker::fuzzy_matches,
    scroll::ScrollMetrics,
    theme::{Role, Theme},
};
use ratatui::{
    layout::Rect,
    text::Line,
    widgets::{Paragraph, Wrap},
};
use std::ops::Range;

pub(super) struct Anchor {
    id: String,
    line: isize,
    wrapped_row: usize,
}
pub(super) struct Content {
    lines: Vec<(String, Role)>,
    entries: Vec<(String, Range<usize>)>,
}
impl Content {
    pub fn new(
        entries: &[LogEntry],
        source: Option<&str>,
        error: Option<&str>,
        query: &str,
    ) -> Self {
        let mut result = Self {
            lines: vec![],
            entries: vec![],
        };
        if let Some(source) = source {
            result.append(source, Role::Muted);
        }
        if let Some(error) = error {
            result.append(error, Role::Negative);
        }
        for entry in entries
            .iter()
            .filter(|entry| fuzzy_matches(query, &format!("{} {}", entry.operation, entry.message)))
        {
            if !result.lines.is_empty() {
                result.lines.push((String::new(), Role::Text));
            }
            let start = result.lines.len();
            let heading = [&entry.timestamp, &entry.operation]
                .into_iter()
                .filter(|value| !value.is_empty())
                .map(String::as_str)
                .collect::<Vec<_>>()
                .join(" · ");
            result.append(&heading, Role::Strong);
            result.append(&entry.context, Role::Muted);
            result.append(&entry.message, Role::Negative);
            for detail in &entry.details {
                result.append(detail, Role::Text);
            }
            result
                .entries
                .push((entry.id.clone(), start..result.lines.len()));
        }
        if entries.is_empty() {
            result.append("No background errors recorded.", Role::Text);
        } else if result.entries.is_empty() {
            result.append("No matching errors.", Role::Text);
        }
        result
    }
    fn append(&mut self, text: &str, role: Role) {
        self.lines
            .extend(visible(text).lines().map(|line| (line.to_owned(), role)));
    }
    pub fn lines(&self, theme: Theme) -> Vec<Line<'static>> {
        self.lines
            .iter()
            .map(|(line, role)| theme.line(line.clone(), *role))
            .collect()
    }
    fn line_offsets(&self, area: Rect) -> Vec<usize> {
        let lines = self.lines(Theme::new(false));
        let total = Paragraph::new(lines.clone())
            .wrap(Wrap { trim: false })
            .line_count(area.width);
        let content = ScrollMetrics {
            offset: 0,
            visible: usize::from(area.height),
            total,
        }
        .content_area(area);
        let mut offsets = vec![0];
        for line in lines {
            let height = Paragraph::new(line)
                .wrap(Wrap { trim: false })
                .line_count(content.width);
            offsets.push(offsets.last().unwrap() + height);
        }
        offsets
    }
    pub fn height(&self, area: Rect) -> usize {
        *self.line_offsets(area).last().unwrap()
    }
    pub fn anchor(&self, offset: usize, area: Rect) -> Option<Anchor> {
        if offset == 0 || area.is_empty() {
            return None;
        }
        let offsets = self.line_offsets(area);
        let line = offsets
            .partition_point(|row| *row <= offset)
            .saturating_sub(1);
        let (id, range) = self.entries.iter().find(|(id, range)| {
            !id.is_empty() && (range.start.saturating_sub(1)..range.end).contains(&line)
        })?;
        Some(Anchor {
            id: id.clone(),
            line: line as isize - range.start as isize,
            wrapped_row: offset - offsets[line],
        })
    }
    pub fn offset(&self, anchor: &Anchor, area: Rect) -> Option<usize> {
        let (_, range) = self
            .entries
            .iter()
            .find(|(id, range)| id == &anchor.id && !range.is_empty())?;
        let line = range
            .start
            .saturating_add_signed(anchor.line)
            .min(range.end - 1);
        let offsets = self.line_offsets(area);
        Some(
            offsets[line]
                + anchor
                    .wrapped_row
                    .min((offsets[line + 1] - offsets[line]).saturating_sub(1)),
        )
    }
}
