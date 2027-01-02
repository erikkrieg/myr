//! Pair a text drawable with an optional image in the same terminal cells.
//!
//! The text widget works in every build. Enable the `kitty` feature to present
//! images in a compatible terminal. Configured apps can set `app { graphics: 'kitty' }`.

use crate::render::{Buffer, Drawable, Rect};
use std::{
    hash::{DefaultHasher, Hash, Hasher},
    sync::Arc,
};

#[cfg(feature = "draw-2d")]
mod canvas;
#[cfg(feature = "draw-2d")]
pub use canvas::Canvas;
#[cfg(feature = "draw-3d")]
mod scene;
#[cfg(feature = "draw-3d")]
pub use scene::{Camera, Scene};

#[cfg(feature = "kitty")]
mod kitty;
#[cfg(feature = "kitty")]
mod wallpaper;
#[cfg(feature = "kitty")]
pub(crate) use kitty::{FrameImages, OverlayImages, Placements, Renderer};
#[cfg(feature = "kitty")]
pub(crate) use wallpaper::Wallpaper;
mod mode;
pub use mode::Mode;

/// Red, green and blue channels in sRGB byte order.
pub type Rgb = [u8; 3];

#[cfg(test)]
mod tests;

/// A text [`Drawable`] with a lazy image for the same area.
///
/// The fallback renders on every frame so copied text and hit targets stay
/// available. Myr clips graphics around its floating panes. A later direct
/// write to any cell in a remaining region suppresses that region's image.
///
/// ```
/// use myr::{graphics::{Graphic, Image}, render::{Frame, Rect, Paragraph}};
///
/// fn preview(frame: &mut Frame, area: Rect, photo: Option<&Image>) {
///     let content = Graphic::new(Paragraph::new("Lake · 1920 × 1080"))
///         .image(|| photo.cloned());
///     frame.render_widget(content, area);
/// }
/// ```
pub struct Graphic<W, F = fn() -> Option<Image>> {
    fallback: W,
    image: F,
}

impl<W: Drawable> Graphic<W> {
    /// Start with a [`Drawable`] such as a [`crate::render::Paragraph`] or a custom cell.
    pub fn new(fallback: W) -> Self {
        Self {
            fallback,
            image: || None,
        }
    }

    /// Attach a producer returning an [`Image`] or an `Option<Image>`.
    ///
    /// The producer runs at most once per draw, only on a graphics frame
    /// with a nonempty, fully visible target. Return `None` to keep text
    /// while an image loads. Keep I/O and expensive decoding outside the draw.
    pub fn image<F, I>(self, image: F) -> Graphic<W, F>
    where
        F: FnOnce() -> I,
        I: Into<Option<Image>>,
    {
        Graphic {
            fallback: self.fallback,
            image,
        }
    }
}

impl<W, F, I> Drawable for Graphic<W, F>
where
    W: Drawable,
    F: FnOnce() -> I,
    I: Into<Option<Image>>,
{
    fn render(self, area: Rect, buffer: &mut Buffer) {
        self.fallback.render(area, buffer);
        queue(area, buffer, || (self.image)().into());
    }
}

#[cfg(feature = "kitty")]
use kitty::queue;

#[cfg(not(feature = "kitty"))]
fn queue(_: Rect, _: &Buffer, _: impl FnOnce() -> Option<Image>) {}

/// An opaque RGB8 image scaled to a terminal rectangle. Clones share pixels.
///
/// Use [`Graphic`] for a text fallback. To provide custom fallback drawing,
/// draw the text first, then render `&Image` in the same cells.
#[derive(Clone, Eq)]
pub struct Image {
    width: u32,
    height: u32,
    fingerprint: u64,
    pixels: Arc<Vec<u8>>,
    pub(crate) surface: Surface,
}

#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Surface {
    None,
    #[cfg(feature = "draw-2d")]
    Solid(Rgb),
    TwoTone(Rgb, Rgb),
}

#[cfg(all(feature = "kitty", feature = "layout-config"))]
impl Surface {
    fn contains(self, pixel: Rgb) -> bool {
        match self {
            Self::None => false,
            #[cfg(feature = "draw-2d")]
            Self::Solid(fill) => pixel == fill,
            Self::TwoTone(paper, fill) => pixel == paper || pixel == fill,
        }
    }
}

impl PartialEq for Image {
    fn eq(&self, other: &Self) -> bool {
        // Surface colors affect compositing, but identical pixels share an upload.
        self.width == other.width
            && self.height == other.height
            && self.fingerprint == other.fingerprint
            && self.pixels == other.pixels
    }
}

impl Hash for Image {
    fn hash<H: Hasher>(&self, state: &mut H) {
        // A frame looks up each immutable image several times. Equality still
        // checks the complete pixels when two fingerprints match.
        self.width.hash(state);
        self.height.hash(state);
        self.fingerprint.hash(state);
    }
}

impl Image {
    /// Width and height of the source in pixels, before terminal scaling.
    pub fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }

    /// Borrow row-major RGB pixels, starting at the top left.
    /// Use `pixels().as_flattened()` to read the packed bytes.
    pub fn pixels(&self) -> &[Rgb] {
        self.pixels.as_chunks::<3>().0
    }

    fn byte_len(width: u32, height: u32) -> Option<usize> {
        let len = (width as usize)
            .checked_mul(height as usize)?
            .checked_mul(3)?;
        (len > 0).then_some(len)
    }

    /// Create a tightly packed, row-major RGB8 image, starting at the top left.
    /// Returns `None` for zero dimensions, overflow, or the wrong byte count.
    pub fn rgb(width: u32, height: u32, pixels: Vec<u8>) -> Option<Self> {
        if Self::byte_len(width, height)? != pixels.len() {
            return None;
        }
        let mut hasher = DefaultHasher::new();
        pixels.hash(&mut hasher);
        Some(Self {
            width,
            height,
            fingerprint: hasher.finish(),
            pixels: Arc::new(pixels),
            surface: Surface::None,
        })
    }

    /// Generate pixels from zero-based `(x, y)` coordinates, left to right
    /// and top to bottom. Returns `None` for empty dimensions, arithmetic
    /// overflow or a failed reservation before calling the producer.
    ///
    /// ```
    /// use myr::graphics::Image;
    /// let diagonal = Image::from_fn(32, 32, |x, y| {
    ///     if x == y { [255; 3] } else { [20; 3] }
    /// });
    /// assert!(diagonal.is_some());
    /// ```
    pub fn from_fn(
        width: u32,
        height: u32,
        mut pixel: impl FnMut(u32, u32) -> Rgb,
    ) -> Option<Self> {
        let mut pixels = Vec::new();
        pixels
            .try_reserve_exact(Self::byte_len(width, height)?)
            .ok()?;
        for y in 0..height {
            for x in 0..width {
                pixels.extend(pixel(x, y));
            }
        }
        Self::rgb(width, height, pixels)
    }
}

impl Drawable for &Image {
    fn render(self, area: Rect, buffer: &mut Buffer) {
        queue(area, buffer, || Some(self.clone()));
    }
}
