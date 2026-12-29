use ratatui::{Frame, buffer::Buffer, layout::Rect, widgets::Clear};
use std::{cell::RefCell, ops::Range};

struct Layer {
    cells: Buffer,
    #[cfg(feature = "kitty")]
    images: crate::graphics::OverlayImages,
}

thread_local! {
    // Ratatui lends a Frame only during drawing. Retain pixels, never widget
    // references, until all ordinary panes have drawn; nested frames stay isolated.
    static PENDING: RefCell<Option<Vec<Layer>>> = const { RefCell::new(None) };
}

pub(crate) struct FrameOverlays {
    previous: Option<Vec<Layer>>,
}
impl FrameOverlays {
    pub(crate) fn begin() -> Self {
        Self {
            previous: PENDING.with(|pending| pending.replace(Some(Vec::new()))),
        }
    }
    pub(crate) fn finish(self, frame: &mut Frame) -> Option<Rect> {
        let layers = PENDING
            .with(|pending| pending.borrow_mut().take())
            .unwrap_or_default();
        let foreground = layers.last().map(|layer| layer.cells.area);
        for layer in layers {
            #[cfg(feature = "kitty")]
            layer.images.paint(layer.cells.area);
            paint(frame.buffer_mut(), &layer.cells);
        }
        foreground
    }
}
impl Drop for FrameOverlays {
    fn drop(&mut self) {
        PENDING.with(|pending| pending.replace(self.previous.take()));
    }
}

pub(super) fn clear(frame: &mut Frame, area: Rect) {
    #[cfg(feature = "kitty")]
    crate::graphics::FrameImages::cover(area);
    frame.render_widget(Clear, area);
}

pub(crate) fn draw(frame: &mut Frame, area: Rect, render: impl FnOnce(&mut Frame, Rect)) {
    let area = area.intersection(frame.area());
    if area.is_empty() {
        return;
    }
    if PENDING.with_borrow(Option::is_none) {
        clear(frame, area);
        render(frame, area);
        return;
    }

    let beneath = snapshot(frame.buffer_mut(), area);
    let draw = || {
        clear(frame, area);
        render(frame, area);
    };
    #[cfg(feature = "kitty")]
    let images = crate::graphics::OverlayImages::capture(draw);
    #[cfg(not(feature = "kitty"))]
    draw();
    let layer = Layer {
        cells: snapshot(frame.buffer_mut(), area),
        #[cfg(feature = "kitty")]
        images,
    };
    paint(frame.buffer_mut(), &beneath);
    PENDING.with_borrow_mut(|pending| pending.as_mut().unwrap().push(layer));
}

pub(crate) fn row_ranges(
    buffer: &Buffer,
    area: Rect,
) -> impl Iterator<Item = Range<usize>> + Clone {
    (area.y..area.bottom()).map(move |y| {
        let start = buffer.index_of(area.x, y);
        start..start + usize::from(area.width)
    })
}

pub(crate) fn snapshot(buffer: &Buffer, area: Rect) -> Buffer {
    if area.is_empty() {
        return Buffer::empty(area);
    }
    if area == buffer.area {
        return buffer.clone();
    }
    let mut content = Vec::with_capacity(area.area() as usize);
    for range in row_ranges(buffer, area) {
        content.extend_from_slice(&buffer.content[range]);
    }
    Buffer { area, content }
}
fn paint(buffer: &mut Buffer, layer: &Buffer) {
    let area = layer.area.intersection(buffer.area);
    for y in area.y..area.bottom() {
        for x in area.x..area.right() {
            buffer[(x, y)] = layer[(x, y)].clone();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ratatui::{Terminal, backend::TestBackend, widgets::Paragraph};

    #[test]
    fn layers_survive_later_panes_and_do_not_escape_the_frame() {
        let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
        let popup = Rect::new(10, 3, 20, 4);
        terminal
            .draw(|frame| {
                let scope = FrameOverlays::begin();
                draw(frame, popup, |f, r| {
                    f.render_widget(Paragraph::new("popup"), r)
                });
                frame.render_widget(
                    Paragraph::new("later pane\nlater pane\nlater pane\nlater pane"),
                    popup,
                );
                assert_eq!(scope.finish(frame), Some(popup));
            })
            .unwrap();
        assert_eq!(terminal.backend().buffer()[(10, 3)].symbol(), "p");
        assert_eq!(terminal.backend().buffer()[(10, 4)].symbol(), " ");
        terminal
            .draw(|frame| {
                assert_eq!(FrameOverlays::begin().finish(frame), None);
            })
            .unwrap();
        assert!(
            terminal
                .backend()
                .buffer()
                .content
                .iter()
                .all(|c| c.symbol() == " ")
        );
    }

    #[test]
    fn nested_and_aborted_frames_restore_the_enclosing_scope() {
        let mut terminal = Terminal::new(TestBackend::new(10, 5)).unwrap();
        terminal
            .draw(|frame| {
                let outer = FrameOverlays::begin();
                let popup = Rect::new(1, 1, 4, 2);
                draw(frame, popup, |f, r| {
                    f.render_widget(Paragraph::new("one"), r)
                });
                let _ = std::panic::catch_unwind(|| {
                    let _inner = FrameOverlays::begin();
                    panic!("aborted frame");
                });
                assert_eq!(outer.finish(frame), Some(popup));
            })
            .unwrap();
        assert_eq!(terminal.backend().buffer()[(1, 1)].symbol(), "o");
        assert!(PENDING.with(|pending| pending.borrow().is_none()));
    }
}
