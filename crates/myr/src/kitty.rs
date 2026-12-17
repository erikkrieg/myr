//! Optional Kitty graphics over ordinary Ratatui content.
//!
//! Keep a text rendering for unsupported terminals, copy, and overlays.
//! In the Myr runner, draw an [&Image](Image) over it in the same cells.
//! Equal images share one upload. Configured apps can declare `app { graphics: 'kitty' }`.
//! Other apps can use [Mode::with_preference] directly.

use crate::layout::GraphicsPreference;
use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};
use std::{env, sync::Arc};

mod render;
pub(crate) use render::{FrameImages, Renderer};
#[cfg(test)]
mod tests;

/// The user's display choice for a graphical component.
///
/// Detection starts in text mode. An app with its own capability negotiation
/// can explicitly choose either supported mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mode {
    /// Keep the text rendering and omit the toggle from help.
    Unavailable,
    /// Show text and offer graphics.
    Text,
    /// Show graphics and offer text.
    Graphics,
}

impl Mode {
    /// Check the current terminal without reading from the application's input stream.
    ///
    /// Recognizes Rex and Kitty. Set `MYR_KITTY=1` for a different compatible
    /// terminal or `MYR_KITTY=0` to disable detection. Monochrome, dumb terminals
    /// and screen/tmux sessions always use text.
    pub fn detect() -> Self {
        Self::from_env(|key| env::var_os(key).map(|value| value.to_string_lossy().into_owned()))
    }

    fn from_env(get: impl Fn(&str) -> Option<String>) -> Self {
        let term = get("TERM").unwrap_or_default();
        if ["NO_COLOR", "TMUX", "STY"]
            .iter()
            .any(|key| get(key).is_some())
            || term == "dumb"
            || term.starts_with("screen")
            || term.starts_with("tmux")
        {
            return Self::Unavailable;
        }
        let enabled = match get("MYR_KITTY").as_deref() {
            Some(value) => value == "1",
            None => {
                term == "xterm-kitty"
                    || get("KITTY_WINDOW_ID").is_some()
                    || get("TERM_PROGRAM").is_some_and(|name| {
                        name.eq_ignore_ascii_case("rex") || name.eq_ignore_ascii_case("kitty")
                    })
            }
        };
        if enabled {
            Self::Text
        } else {
            Self::Unavailable
        }
    }

    /// Apply the app or user preference without enabling an unavailable backend.
    ///
    /// ```
    /// use myr::{kitty::Mode, layout::GraphicsPreference};
    /// let mode = Mode::detect().with_preference(GraphicsPreference::Kitty);
    /// ```
    #[must_use]
    pub fn with_preference(self, preference: GraphicsPreference) -> Self {
        match (self, preference) {
            (Self::Unavailable, _) => Self::Unavailable,
            (_, GraphicsPreference::Text) => Self::Text,
            (_, GraphicsPreference::Kitty) => Self::Graphics,
        }
    }

    /// Switch views on a compatible terminal. Returns whether the view changed.
    pub fn toggle(&mut self) -> bool {
        *self = match self {
            Self::Unavailable => return false,
            Self::Text => Self::Graphics,
            Self::Graphics => Self::Text,
        };
        true
    }
}

/// An opaque image scaled to a terminal rectangle. Cloning shares the pixels.
///
/// Render the text first, then the image. The runner skips the whole image if
/// later drawing changes any of those cells or a later image overlaps them.
/// A plain Ratatui backend always shows the underlying text.
///
/// ```
/// use myr::{kitty::{Image, Mode}, ratatui::{Frame, layout::Rect, widgets::Paragraph}};
///
/// fn swatch(frame: &mut Frame, area: Rect, mode: Mode, image: &Image) {
///     frame.render_widget(Paragraph::new("Sky blue"), area);
///     if mode == Mode::Graphics {
///         frame.render_widget(image, area);
///     }
/// }
/// let image = Image::rgb(1, 1, vec![66, 165, 245]).unwrap();
/// ```
#[derive(Clone, PartialEq, Eq, Hash)]
pub struct Image {
    width: u32,
    height: u32,
    pixels: Arc<[u8]>,
}

impl Image {
    /// Create a tightly packed, row-major RGB8 image, starting at the top left.
    /// Returns `None` for zero dimensions, overflow, or the wrong byte count.
    pub fn rgb(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        let bytes = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(3)?;
        (bytes != 0 && bytes == pixels.len()).then(|| Self {
            width,
            height,
            pixels: pixels.into(),
        })
    }
}

impl Widget for &Image {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        if !area.is_empty() && area.intersection(buffer.area) == area {
            render::queue(self, buffer, area);
        }
    }
}
