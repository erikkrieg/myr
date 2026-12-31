use super::{Image, Rgb};

/// A clipped, top-left-origin drawing surface. Positive Y points down.
///
/// ```
/// use myr::graphics::Canvas;
/// let mut plot = Canvas::new(64, 32, [30, 30, 46]).unwrap();
/// plot.fill_rect(10, 6, 20, 16, [54, 87, 143]);
/// plot.line([0, 31], [63, 0], [168, 230, 209]);
/// let image = plot.into_image();
/// ```
#[derive(Clone)]
pub struct Canvas {
    width: u32,
    height: u32,
    background: Rgb,
    pub(super) pixels: Vec<Rgb>,
}

impl Canvas {
    /// Reject empty, unaddressable or unallocatable buffers before drawing.
    pub fn new(width: u32, height: u32, background: Rgb) -> Option<Self> {
        i32::try_from(width).ok()?;
        i32::try_from(height).ok()?;
        let count = Image::byte_len(width, height)? / 3;
        let mut pixels = Vec::new();
        pixels.try_reserve_exact(count).ok()?;
        pixels.resize(count, background);
        Some(Self {
            width,
            height,
            background,
            pixels,
        })
    }

    /// The size in pixels.
    pub fn size(&self) -> [u32; 2] {
        [self.width, self.height]
    }

    /// Borrow rows of pixels packed from top left to bottom right.
    pub fn pixels(&self) -> &[Rgb] {
        &self.pixels
    }

    /// Borrow tightly packed pixels for a filter or custom drawing routine.
    pub fn pixels_mut(&mut self) -> &mut [Rgb] {
        &mut self.pixels
    }

    /// Read a pixel, or `None` outside the image.
    pub fn pixel(&self, x: i32, y: i32) -> Option<Rgb> {
        self.index(x, y).map(|i| self.pixels[i])
    }

    fn index(&self, x: i32, y: i32) -> Option<usize> {
        ((x as u32) < self.width && (y as u32) < self.height)
            .then(|| y as usize * self.width as usize + x as usize)
    }

    /// Set a pixel if visible.
    pub fn set(&mut self, x: i32, y: i32, color: Rgb) {
        if let Some(i) = self.index(x, y) {
            self.pixels[i] = color;
        }
    }

    /// Fill a rectangle starting at its top left, clipped to the canvas.
    pub fn fill_rect(&mut self, x: i32, y: i32, width: u32, height: u32, color: Rgb) {
        let left = x.max(0) as usize;
        let right = x.saturating_add_unsigned(width).min(self.width as i32);
        if right <= left as i32 {
            return;
        }
        let bottom = y.saturating_add_unsigned(height).min(self.height as i32);
        for row in y.max(0)..bottom {
            let base = row as usize * self.width as usize;
            self.pixels[base + left..base + right as usize].fill(color);
        }
    }

    /// Draw a one-pixel line including both endpoints. Work is bounded by
    /// the visible span even if the input points are far outside the image.
    pub fn line(&mut self, mut a: [i32; 2], mut b: [i32; 2], color: Rgb) {
        let steep = a[1].abs_diff(b[1]) > a[0].abs_diff(b[0]);
        let i = usize::from(steep);
        let j = 1 - i;
        if a[i] > b[i] {
            std::mem::swap(&mut a, &mut b);
        }
        if a[i] == b[i] {
            self.set(a[0], a[1], color);
            return;
        }
        let slope = (f64::from(b[j]) - f64::from(a[j])) / (f64::from(b[i]) - f64::from(a[i]));
        for u in a[i].max(0)..=b[i].min(self.size()[i] as i32 - 1) {
            let v = (f64::from(a[j]) + slope * (f64::from(u) - f64::from(a[i]))).round() as i32;
            if steep {
                self.set(v, u, color);
            } else {
                self.set(u, v, color);
            }
        }
    }

    /// Finish the frame for use with [`super::Graphic`].
    /// Floating pane overlays preserve pixels matching the canvas's initial background.
    pub fn into_image(self) -> Image {
        let mut image = Image::rgb(self.width, self.height, self.pixels.into_flattened())
            .expect("a canvas contains exactly one RGB triplet per pixel");
        image.surface = super::Surface::Solid(self.background);
        image
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const BLACK: Rgb = [0; 3];
    const INK: Rgb = [1, 2, 3];

    #[test]
    fn clipping_never_wraps_an_edge_or_visits_an_offscreen_span() {
        assert!(Canvas::new(0, 2, BLACK).is_none());
        assert!(Canvas::new(u32::MAX, u32::MAX, BLACK).is_none());
        let mut canvas = Canvas::new(4, 3, BLACK).unwrap();
        canvas.fill_rect(-1, 1, 3, 8, INK);
        canvas.fill_rect(i32::MAX, 0, u32::MAX, 8, INK);
        canvas.line([i32::MIN, 0], [i32::MAX, 0], INK);
        canvas.line([3, 3], [3, 1], INK);
        canvas.line([2, 1], [2, 1], INK);
        canvas.set(-1, 0, INK);
        assert_eq!(canvas.pixel(4, 0), None);
        assert_eq!(canvas.pixel(0, 3), None);
        assert_eq!(
            canvas.pixels,
            [INK, INK, INK, INK, INK, INK, INK, INK, INK, INK, BLACK, INK]
        );
        canvas.pixels_mut()[0] = [11, 22, 33];
        let image = canvas.into_image();
        assert_eq!(&image.pixels[..6], &[11, 22, 33, 1, 2, 3]);
        assert_eq!(image.pixels.len(), 36);
    }
}
