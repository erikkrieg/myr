//! Plain-text pane snapshots and user-requested clipboard writes.
#[cfg(feature = "layout-config")]
pub(crate) mod frame;
use crate::focus::PaneId;
use ratatui::{buffer::Buffer, layout::Rect};
use std::collections::BTreeMap;
use unicode_width::UnicodeWidthStr;

#[cfg(feature = "layout-config")]
struct CopyOrigin {
    scope: String,
    pane: PaneId,
    needs_frame: bool,
}
#[cfg(feature = "layout-config")]
impl CopyOrigin {
    fn new(scope: &str, pane: PaneId) -> Self {
        Self {
            scope: scope.to_owned(),
            pane,
            needs_frame: true,
        }
    }
}

/// Clipboard state for an input dispatcher. The configured terminal runner captures
/// pane interiors and delivers writes. A custom runner can drain [`Self::take_copy`].
#[derive(Default)]
pub struct Clipboard {
    scope: String,
    #[cfg(feature = "layout-config")]
    requested: Option<CopyOrigin>,
    panes: BTreeMap<PaneId, String>,
    pending: Option<String>,
    yanked: Option<(PaneId, Option<Vec<Rect>>)>,
}
impl Clipboard {
    #[cfg(feature = "layout-config")]
    pub(crate) fn requested(&self) -> bool {
        self.requested.as_ref().is_some_and(|r| r.needs_frame)
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn request(&mut self, scope: &str, pane: PaneId) {
        self.requested = Some(CopyOrigin::new(scope, pane));
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn request_current(&mut self, pane: PaneId) {
        self.requested = Some(CopyOrigin::new(&self.scope, pane));
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn wait_for_area(&mut self, scope: String, pane: PaneId) {
        // A resize or host redraw will retry. Do not force an idle redraw loop.
        self.requested = Some(CopyOrigin {
            scope,
            pane,
            needs_frame: false,
        });
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn take_request(&mut self, scope: &str, pane: PaneId) -> Option<String> {
        self.requested
            .take()
            .filter(|r| r.scope == scope && r.pane == pane)
            .map(|r| r.scope)
    }

    /// Capture border-free interiors in the active focus scope. Retain underlying panes
    /// while a command/help float covers them so commands can copy their original content.
    pub fn capture(&mut self, scope: &str, regions: Vec<(PaneId, Rect)>, buffer: &Buffer) {
        if self.scope != scope {
            self.panes.clear();
            self.yanked = None;
            self.scope = scope.to_owned();
        }
        for (id, area) in regions {
            self.panes
                .insert(id, text(buffer, area.intersection(buffer.area)));
        }
    }
    /// Prefer widget-provided text; otherwise use its rendered pane interior.
    /// An empty value leaves the system clipboard unchanged.
    pub fn yank(&mut self, pane: PaneId, widget_text: impl FnOnce() -> Option<String>) {
        self.yank_regions(pane, widget_text, None);
    }
    pub(crate) fn yank_regions(
        &mut self,
        pane: PaneId,
        widget_text: impl FnOnce() -> Option<String>,
        regions: Option<Vec<Rect>>,
    ) {
        #[cfg(feature = "layout-config")]
        {
            self.requested = None;
        }
        if let Some(content) = widget_text()
            .or_else(|| self.panes.get(&pane).cloned())
            .filter(|s| !s.is_empty())
        {
            self.pending = Some(content);
            self.yanked = Some((pane, regions));
        }
    }
    #[cfg(feature = "layout-config")]
    pub(crate) fn take_yanked(&mut self) -> Option<(PaneId, Option<Vec<Rect>>)> {
        self.yanked.take()
    }
    /// Drain one user-requested write. Never reads or queries the system clipboard.
    pub fn take_copy(&mut self) -> Option<String> {
        self.pending.take()
    }
}
fn text(buffer: &Buffer, area: Rect) -> String {
    let mut lines = Vec::new();
    for y in area.y..area.bottom() {
        let mut line = String::new();
        let mut x = area.x;
        while x < area.right() {
            let symbol = buffer[(x, y)].symbol();
            line.push_str(symbol);
            x += (symbol.width().max(1) as u16).min(area.right() - x);
        }
        lines.push(line.trim_end_matches(' ').to_owned());
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}

#[cfg(test)]
mod tests {
    use super::*;
    const PANE: PaneId = PaneId("pane");
    #[test]
    fn clipboard_snapshots_exclude_borders_preserve_text_and_survive_command_overlays() {
        let mut clipboard = Clipboard::default();
        let buffer = Buffer::with_lines([
            "┌────────┐",
            "│ a界e\u{301}  │",
            "│        │",
            "│   tail │",
            "└────────┘",
        ]);
        clipboard.capture("one", vec![(PANE, Rect::new(2, 1, 6, 3))], &buffer);
        clipboard.yank(PANE, || None);
        assert_eq!(
            clipboard.take_copy().as_deref(),
            Some("a界e\u{301}\n\n  tail")
        );
        clipboard.capture(
            "one",
            vec![(PaneId("commands"), Rect::new(0, 0, 1, 1))],
            &Buffer::with_lines(["x"]),
        );
        clipboard.yank(PANE, || None);
        assert_eq!(
            clipboard.take_copy().as_deref(),
            Some("a界e\u{301}\n\n  tail")
        );
        clipboard.yank(PANE, || Some("full widget content".into()));
        assert_eq!(
            clipboard.take_copy().as_deref(),
            Some("full widget content")
        );
        clipboard.yank(PANE, || Some(String::new()));
        assert!(clipboard.take_copy().is_none());
        clipboard.capture("two", vec![], &buffer);
        clipboard.yank(PANE, || None);
        assert!(clipboard.take_copy().is_none());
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
}
