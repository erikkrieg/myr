//! Draw terminal cells and compose presentation inside a Myr widget.
//!
//! A [`Frame`] uses terminal cell coordinates. [`Rect`], [`Position`] and
//! [`Size`] describe those same coordinates in layout, input and graphics.
//! Use [`Line`] or [`Paragraph`] for text, [`Readout`] for a compact panel of
//! labeled values and [`Drawable`] for custom drawing into a [`Buffer`].
//! [`trait@crate::Widget`] also handles interaction and configuration.
//!
//! These primitives share their types with [`crate::ratatui`], so external
//! widgets can draw in the same frame without copying a buffer or converting
//! coordinates. The optional pixel and scene APIs live in [`crate::graphics`].

mod readout;
#[cfg(test)]
mod tests;

pub use readout::Readout;

pub use ratatui::{
    Frame,
    buffer::Buffer,
    layout::{Alignment, Constraint, Direction, Layout, Position, Rect, Size},
    style::{Color, Modifier, Style},
    text::{Line, Span},
    widgets::{Clear, Paragraph, Widget as Drawable, Wrap},
};
use ratatui::{Terminal, backend::TestBackend};
use unicode_width::UnicodeWidthStr;

/// A reusable terminal surface for rendering a preview or checking a widget
/// without starting an event loop or writing to the user's terminal.
///
/// ```
/// use myr::render::{Paragraph, Surface};
///
/// let mut surface = Surface::new(24, 3);
/// surface.draw(|frame| frame.render_widget(Paragraph::new("Ready"), frame.area()));
/// assert_eq!(surface.text(), "Ready");
/// ```
pub struct Surface(Terminal<TestBackend>);

impl Surface {
    /// Allocate a blank surface in columns and rows.
    pub fn new(width: u16, height: u16) -> Self {
        let Ok(terminal) = Terminal::new(TestBackend::new(width, height));
        Self(terminal)
    }

    /// Resize the terminal and its viewport together before drawing again.
    pub fn resize(&mut self, width: u16, height: u16) {
        self.0.backend_mut().resize(width, height);
        let Ok(()) = self.0.resize(Rect::new(0, 0, width, height));
    }

    /// Draw a fresh frame, clearing cells left over from the previous draw.
    pub fn draw(&mut self, render: impl FnOnce(&mut Frame<'_>)) -> &Buffer {
        let Ok(_) = self.0.draw(render);
        self.buffer()
    }

    /// Read the frame as plain text. Lines retain their indentation. Trailing
    /// spaces and empty rows at the bottom are omitted, as in a pane copy.
    pub fn text(&self) -> String {
        plain_text(self.buffer(), self.buffer().area)
    }

    /// Inspect the most recently completed frame, including cell styles.
    pub fn buffer(&self) -> &Buffer {
        self.0.backend().buffer()
    }
}

pub(crate) fn plain_text(buffer: &Buffer, area: Rect) -> String {
    let mut lines = Vec::new();
    for y in area.y..area.bottom() {
        let mut line = String::new();
        let mut x = area.x;
        while x < area.right() {
            let symbol = buffer[(x, y)].symbol();
            line.push_str(symbol);
            x += symbol.width().clamp(1, usize::from(area.right() - x)) as u16;
        }
        lines.push(line.trim_end_matches(' ').to_owned());
    }
    while lines.last().is_some_and(String::is_empty) {
        lines.pop();
    }
    lines.join("\n")
}
