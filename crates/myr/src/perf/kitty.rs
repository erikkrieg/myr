use crate::{
    graphics::{FrameImages, Renderer},
    render::{Frame, Surface},
};
use std::io::{self, Write};

/// Headless Kitty output for application benchmarks. Reuse this probe across
/// draws to exercise the real image cache, visibility checks and encoding.
/// No terminal detection, terminal I/O or display time is involved.
///
/// ```
/// use myr::{graphics::{Graphic, Image}, perf::KittyProbe, render::Surface};
///
/// let mut surface = Surface::new(80, 24);
/// let mut probe = KittyProbe::default();
/// let image = Image::rgb(1, 1, vec![80, 120, 180]).unwrap();
/// let mut paint = || probe.draw(&mut surface, |frame| {
///     frame.render_widget(Graphic::new("Sky").image(|| image.clone()), frame.area());
/// }).unwrap();
/// assert!(paint() > 0);
/// assert_eq!(paint(), 0);
/// ```
#[derive(Default)]
pub struct KittyProbe(Renderer);

impl KittyProbe {
    /// Draw on the supplied surface with graphics enabled and return the
    /// number of bytes the graphics renderer would send, excluding text.
    pub fn draw(
        &mut self,
        surface: &mut Surface,
        render: impl FnOnce(&mut Frame<'_>),
    ) -> io::Result<usize> {
        let images = FrameImages::begin(true);
        let buffer = surface.draw(render);
        self.0.present(&mut Discard, images, buffer)
    }
}

struct Discard;

impl Write for Discard {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        // An unobserved sink would let the optimizer remove the actual encoding.
        Ok(std::hint::black_box(bytes).len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}
