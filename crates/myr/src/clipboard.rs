//! Pane-bounded text selection and clipboard output, independent of app data.
use crate::{focus::PaneId, theme::Theme};
use crossterm::event::{MouseButton, MouseEvent, MouseEventKind};
use ratatui::{
    buffer::Buffer,
    layout::{Position, Rect},
};
use unicode_width::UnicodeWidthStr;

#[derive(Clone, Copy)]
struct Selection {
    pane: PaneId,
    area: Rect,
    anchor: Position,
    end: Position,
    dragging: bool,
}

/// Clipboard state for an input dispatcher. Configured apps are connected by the terminal runner.
/// A custom runner can capture pane interiors, route modified mouse events, paint selection,
/// and drain [`Self::take_copy`] to its clipboard backend.
#[derive(Default)]
pub struct Clipboard {
    scope: String,
    regions: Vec<(PaneId, Rect)>,
    buffer: Option<Buffer>,
    selection: Option<Selection>,
    pending: Option<String>,
}
impl Clipboard {
    /// Observe the final frame before selection highlighting. Geometry/content changes invalidate
    /// a selection so a stale highlight can never copy different text. Regions exclude borders.
    pub fn capture(
        &mut self,
        scope: &str,
        regions: Vec<(PaneId, Rect)>,
        focused: PaneId,
        buffer: &Buffer,
    ) {
        let regions: Vec<_> = regions
            .into_iter()
            .filter_map(|(id, area)| {
                let area = area.intersection(buffer.area);
                (!area.is_empty()).then_some((id, area))
            })
            .collect();
        if self.scope != scope
            || self.regions != regions
            || self.selection.is_some_and(|s| {
                s.pane != focused
                    || self
                        .buffer
                        .as_ref()
                        .is_none_or(|old| text(old, s.area, None) != text(buffer, s.area, None))
            })
        {
            self.clear_selection();
        }
        self.scope = scope.to_owned();
        self.regions = regions;
        self.buffer = Some(buffer.clone());
    }
    /// Forget geometry on terminal resize/loss of focus before accepting another gesture.
    pub fn invalidate(&mut self) {
        self.clear_selection();
        self.regions.clear();
        self.buffer = None;
    }
    pub(crate) fn has_selection(&self) -> bool {
        self.selection.is_some()
    }
    pub fn clear_selection(&mut self) -> bool {
        self.selection.take().is_some()
    }
    /// Shift-drag selects when forwarded by the terminal. Ctrl-drag is an alternative when
    /// Shift belongs to terminal-native selection. Returns the owning pane; consume the event.
    pub fn mouse(&mut self, event: MouseEvent) -> Option<PaneId> {
        use crossterm::event::KeyModifiers;
        let point = Position::new(event.column, event.row);
        match event.kind {
            MouseEventKind::Down(MouseButton::Left)
                if event
                    .modifiers
                    .intersects(KeyModifiers::SHIFT | KeyModifiers::CONTROL) =>
            {
                self.clear_selection();
                let &(pane, area) = self
                    .regions
                    .iter()
                    .rev()
                    .find(|(_, area)| area.contains(point))?;
                self.selection = Some(Selection {
                    pane,
                    area,
                    anchor: point,
                    end: point,
                    dragging: true,
                });
                Some(pane)
            }
            MouseEventKind::Drag(MouseButton::Left) | MouseEventKind::Up(MouseButton::Left) => {
                let selection = self.selection.as_mut().filter(|s| s.dragging)?;
                selection.end = Position::new(
                    point.x.clamp(selection.area.x, selection.area.right() - 1),
                    point.y.clamp(selection.area.y, selection.area.bottom() - 1),
                );
                selection.dragging = !matches!(event.kind, MouseEventKind::Up(_));
                Some(selection.pane)
            }
            MouseEventKind::Down(_)
            | MouseEventKind::ScrollUp
            | MouseEventKind::ScrollDown
            | MouseEventKind::ScrollLeft
            | MouseEventKind::ScrollRight => {
                self.clear_selection();
                None
            }
            _ => None,
        }
    }
    /// Prefer a mouse selection, then widget-provided content, then the rendered pane interior.
    pub fn yank(&mut self, pane: PaneId, widget_text: impl FnOnce() -> Option<String>) {
        let selected = self.selection.filter(|s| s.pane == pane).and_then(|s| {
            self.buffer
                .as_ref()
                .map(|buffer| text(buffer, s.area, Some((s.anchor, s.end))))
        });
        let content = selected.or_else(widget_text).or_else(|| {
            let (_, area) = self.regions.iter().find(|(id, _)| *id == pane)?;
            Some(text(self.buffer.as_ref()?, *area, None))
        });
        if let Some(content) = content.filter(|s| !s.is_empty()) {
            self.pending = Some(content);
        }
    }
    /// Drain one user-requested write. Reading or querying the system clipboard is never needed.
    pub fn take_copy(&mut self) -> Option<String> {
        self.pending.take()
    }
    pub fn highlight(&self, buffer: &mut Buffer, theme: Theme) {
        let Some(s) = self.selection else { return };
        for (y, start, end) in spans(s.area, Some((s.anchor, s.end))) {
            for (x, width) in cells(buffer, y, start, end, s.area) {
                for column in x..x + width {
                    if let Some(cell) = buffer.cell_mut((column, y)) {
                        cell.set_style(
                            theme
                                .cursor()
                                .remove_modifier(ratatui::style::Modifier::BOLD),
                        );
                    }
                }
            }
        }
    }
}

fn spans(area: Rect, selection: Option<(Position, Position)>) -> Vec<(u16, u16, u16)> {
    if area.is_empty() {
        return Vec::new();
    }
    let (start, end) = selection
        .map(|(a, b)| {
            if (a.y, a.x) <= (b.y, b.x) {
                (a, b)
            } else {
                (b, a)
            }
        })
        .unwrap_or((
            Position::new(area.x, area.y),
            Position::new(area.right() - 1, area.bottom() - 1),
        ));
    (start.y..=end.y)
        .map(|y| {
            (
                y,
                if y == start.y { start.x } else { area.x },
                if y == end.y { end.x + 1 } else { area.right() },
            )
        })
        .collect()
}

// Walk complete graphemes, including a wide character intersected by either endpoint.
fn cells(buffer: &Buffer, y: u16, start: u16, end: u16, area: Rect) -> Vec<(u16, u16)> {
    let mut result = Vec::new();
    let mut x = area.x;
    while x < area.right() {
        let Some(cell) = buffer.cell((x, y)) else {
            break;
        };
        let width = (cell.symbol().width().max(1) as u16).min(area.right() - x);
        if x < end && x + width > start {
            result.push((x, width));
        }
        x += width;
    }
    result
}
fn text(buffer: &Buffer, area: Rect, selection: Option<(Position, Position)>) -> String {
    let mut lines: Vec<String> = spans(area, selection)
        .into_iter()
        .map(|(y, start, end)| {
            let mut line = String::new();
            for (x, _) in cells(buffer, y, start, end, area) {
                line.push_str(buffer[(x, y)].symbol());
            }
            line.trim_end_matches(' ').to_owned()
        })
        .collect();
    if selection.is_none() {
        while lines.last().is_some_and(String::is_empty) {
            lines.pop();
        }
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crossterm::event::KeyModifiers;
    const LEFT: PaneId = PaneId("left");
    const RIGHT: PaneId = PaneId("right");
    fn mouse(kind: MouseEventKind, x: u16, y: u16, modifiers: KeyModifiers) -> MouseEvent {
        MouseEvent {
            kind,
            column: x,
            row: y,
            modifiers,
        }
    }
    fn frame() -> Buffer {
        Buffer::with_lines([
            "┌────────┐┌───────┐",
            "│ abcdef ││ OTHER │",
            "│ ghijkl ││ OTHER │",
            "│ mnopqr ││ OTHER │",
            "└────────┘└───────┘",
        ])
    }
    #[test]
    fn clipboard_drag_clamps_excludes_borders_and_survives_modifier_release() {
        let mut clipboard = Clipboard::default();
        let original = frame();
        let regions = vec![
            (LEFT, Rect::new(2, 1, 6, 3)),
            (RIGHT, Rect::new(12, 1, 5, 3)),
        ];
        clipboard.capture("screen", regions.clone(), LEFT, &original);
        assert_eq!(
            clipboard.mouse(mouse(
                MouseEventKind::Down(MouseButton::Left),
                3,
                1,
                KeyModifiers::SHIFT
            )),
            Some(LEFT)
        );
        assert_eq!(
            clipboard.mouse(mouse(
                MouseEventKind::Drag(MouseButton::Left),
                17,
                2,
                KeyModifiers::SHIFT
            )),
            Some(LEFT)
        );
        clipboard.capture("screen", regions.clone(), LEFT, &original);
        let mut highlighted = original.clone();
        clipboard.highlight(&mut highlighted, Theme::new(false));
        assert_eq!(highlighted[(0, 1)], original[(0, 1)]);
        assert_eq!(highlighted[(12, 1)], original[(12, 1)]);
        assert_ne!(highlighted[(3, 1)], original[(3, 1)]);
        assert_eq!(
            clipboard.mouse(mouse(
                MouseEventKind::Up(MouseButton::Left),
                17,
                2,
                KeyModifiers::NONE
            )),
            Some(LEFT)
        );
        clipboard.yank(LEFT, || panic!("Selection must win over widget text"));
        assert_eq!(clipboard.take_copy().as_deref(), Some("bcdef\nghijkl"));
        assert!(clipboard.take_copy().is_none());
        clipboard.capture("screen", regions, RIGHT, &original);
        clipboard.yank(RIGHT, || None);
        assert_eq!(
            clipboard.take_copy().as_deref(),
            Some("OTHER\nOTHER\nOTHER")
        );
    }
    #[test]
    fn clipboard_output_is_an_osc52_control_sequence() {
        let mut bytes = Vec::new();
        crossterm::execute!(
            &mut bytes,
            crossterm::clipboard::CopyToClipboard::to_clipboard_from("hello")
        )
        .unwrap();
        assert_eq!(bytes, b"\x1b]52;c;aGVsbG8=\x1b\\");
    }
    #[test]
    fn clipboard_reverse_wide_graphemes_empty_panes_and_invalidations() {
        let mut clipboard = Clipboard::default();
        let buffer = Buffer::with_lines(["a界e\u{301}z", "next "]);
        let regions = vec![(LEFT, Rect::new(0, 0, 5, 2))];
        clipboard.capture("one", regions.clone(), LEFT, &buffer);
        clipboard.mouse(mouse(
            MouseEventKind::Down(MouseButton::Left),
            3,
            0,
            KeyModifiers::CONTROL,
        ));
        clipboard.mouse(mouse(
            MouseEventKind::Up(MouseButton::Left),
            2,
            0,
            KeyModifiers::NONE,
        ));
        clipboard.yank(LEFT, || None);
        assert_eq!(clipboard.take_copy().as_deref(), Some("界e\u{301}"));
        clipboard.capture("two", regions.clone(), LEFT, &buffer);
        assert!(clipboard.selection.is_none());
        clipboard.mouse(mouse(
            MouseEventKind::Down(MouseButton::Left),
            0,
            0,
            KeyModifiers::SHIFT,
        ));
        let changed = Buffer::with_lines(["other", "next "]);
        clipboard.capture("two", regions.clone(), LEFT, &changed);
        assert!(clipboard.selection.is_none());
        clipboard.yank(LEFT, || Some(String::new()));
        assert!(clipboard.take_copy().is_none());
        clipboard.capture("two", vec![], LEFT, &changed);
        clipboard.yank(LEFT, || None);
        assert!(clipboard.take_copy().is_none());
    }
}
