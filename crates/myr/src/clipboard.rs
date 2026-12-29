//! Pane snapshots and user-requested clipboard writes.
#[cfg(feature = "layout-config")]
pub(crate) mod frame;
#[cfg(all(feature = "native-clipboard", target_os = "macos"))]
mod macos;
use crate::{focus::PaneId, render::plain_text};
use ratatui::{buffer::Buffer, layout::Rect};
use std::{collections::BTreeMap, io};

/// Content supplied by an application for an explicit [`Clipboard::write`].
/// Images are complete encoded files. Myr neither decodes nor strips metadata.
#[non_exhaustive]
pub enum Content {
    /// Exact UTF-8 text.
    Text(String),
    /// Encoded PNG data.
    Png(Vec<u8>),
    /// Encoded JPEG data.
    Jpeg(Vec<u8>),
    /// Encoded GIF data.
    Gif(Vec<u8>),
    /// Encoded WebP data.
    WebP(Vec<u8>),
}
impl Content {
    fn bytes(&self) -> &[u8] {
        match self {
            Self::Text(text) => text.as_bytes(),
            Self::Png(bytes) | Self::Jpeg(bytes) | Self::Gif(bytes) | Self::WebP(bytes) => bytes,
        }
    }

    fn terminal_text(self) -> io::Result<String> {
        match self {
            Self::Text(text) => Ok(text),
            _ => Err(io::Error::new(
                io::ErrorKind::Unsupported,
                "Image copying requires a local macOS session with native clipboard support.",
            )),
        }
    }
}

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
    #[cfg(feature = "layout-config")]
    pub(crate) highlight: crate::animation::YankHighlight,
    panes: BTreeMap<PaneId, String>,
    pending: Option<String>,
    yanked: Option<(PaneId, Option<Vec<Rect>>)>,
}
impl Clipboard {
    pub(crate) fn activate(&mut self, scope: &str) {
        // A completed write belongs to the user even after leaving its view.
        scope.clone_into(&mut self.scope);
        self.panes.clear();
        self.yanked = None;
        #[cfg(feature = "layout-config")]
        {
            self.requested = None;
            self.highlight.clear();
        }
    }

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
            self.activate(scope);
        }
        for (id, area) in regions {
            self.panes
                .insert(id, plain_text(buffer, area.intersection(buffer.area)));
        }
    }
    /// Prefer widget-provided text; otherwise use its rendered pane interior.
    /// An empty value leaves the system clipboard unchanged.
    pub fn yank(&mut self, pane: PaneId, widget_text: impl FnOnce() -> Option<String>) {
        self.yank_regions(pane, widget_text, None);
    }

    /// Copy application content after a user action. With `native-clipboard`, local
    /// macOS sessions write directly to the pasteboard. SSH sessions and other
    /// builds queue text for [`Self::take_copy`] and reject images as unsupported.
    /// Set `MYR_NATIVE_CLIPBOARD=0` to force terminal delivery.
    ///
    /// Pass the source widget's [`copy_regions`](crate::Widget::copy_regions)
    /// for selection feedback, or `None` for the pane interior. Empty content
    /// is rejected. A failure never falls back to a rendered pane snapshot.
    pub fn write(
        &mut self,
        pane: PaneId,
        content: Content,
        regions: Option<Vec<Rect>>,
    ) -> io::Result<()> {
        if content.bytes().is_empty() {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Nothing to copy.",
            ));
        }
        #[cfg(all(feature = "native-clipboard", target_os = "macos"))]
        let pending = if macos::local() {
            macos::write(&content)?;
            None
        } else {
            Some(content.terminal_text()?)
        };
        #[cfg(not(all(feature = "native-clipboard", target_os = "macos")))]
        let pending = Some(content.terminal_text()?);
        #[cfg(feature = "layout-config")]
        {
            self.requested = None;
        }
        self.pending = pending;
        self.yanked = Some((pane, regions));
        Ok(())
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

#[cfg(test)]
mod tests {
    use super::*;
    const PANE: PaneId = PaneId("pane");
    #[test]
    fn terminal_delivery_is_text_only_and_empty_writes_are_rejected() {
        let text = "one\tline\r\n";
        assert_eq!(Content::Text(text.into()).terminal_text().unwrap(), text);
        let image = Content::Jpeg(vec![0xff, 0xd8, 0xff]);
        assert_eq!(
            image.terminal_text().unwrap_err().kind(),
            io::ErrorKind::Unsupported
        );
        let mut clipboard = Clipboard::default();
        clipboard.yank(PANE, || Some("first".into()));
        assert!(
            clipboard
                .write(PANE, Content::Text(String::new()), None)
                .is_err()
        );
        assert_eq!(clipboard.take_copy().as_deref(), Some("first"));
    }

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
