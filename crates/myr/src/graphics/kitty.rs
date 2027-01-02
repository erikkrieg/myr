use super::{Image, Wallpaper};
use crate::pane::overlays::{row_ranges, snapshot};
use base64::{Engine, engine::general_purpose::STANDARD};
use crossterm::{
    cursor::{MoveTo, RestorePosition, SavePosition},
    queue,
};
use ratatui::{buffer::Buffer, layout::Rect};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    io::{self, Write},
    sync::atomic::{AtomicU32, Ordering},
};

struct Request {
    image: Image,
    fallback: Buffer,
}

impl Request {
    fn outside(self, cover: Rect, kept: &mut Vec<Self>) {
        let area = self.fallback.area;
        let cut = area.intersection(cover);
        if cut.is_empty() {
            kept.push(self);
            return;
        }
        for part in [
            Rect::new(area.x, area.y, area.width, cut.y - area.y),
            Rect::new(area.x, cut.y, cut.x - area.x, cut.height),
            Rect::new(cut.right(), cut.y, area.right() - cut.right(), cut.height),
            Rect::new(
                area.x,
                cut.bottom(),
                area.width,
                area.bottom() - cut.bottom(),
            ),
        ] {
            if !part.is_empty()
                && let Some(image) = self.crop(part)
            {
                kept.push(Self {
                    image,
                    fallback: snapshot(&self.fallback, part),
                });
            }
        }
    }

    fn crop(&self, part: Rect) -> Option<Image> {
        // Use a common pixel boundary for both sides of a cut. A single
        // stretched pixel can belong to several disjoint visible regions.
        fn span(offset: u16, length: u16, cells: u16, pixels: u32) -> (usize, usize) {
            let edge = |cell: u16| {
                ((u64::from(cell) * u64::from(pixels) + u64::from(cells) / 2) / u64::from(cells))
                    as usize
            };
            let start = edge(offset).min(pixels as usize - 1);
            (start, edge(offset + length).max(start + 1))
        }
        let r = self.fallback.area;
        let image = &self.image;
        let (x0, x1) = span(part.x - r.x, part.width, r.width, image.width);
        let (y0, y1) = span(part.y - r.y, part.height, r.height, image.height);
        let mut pixels = Vec::new();
        pixels.try_reserve_exact((x1 - x0) * (y1 - y0) * 3).ok()?;
        for row in (y0..y1).map(|y| y * image.width as usize) {
            pixels.extend_from_slice(&image.pixels[(row + x0) * 3..(row + x1) * 3]);
        }
        let mut crop = Image::rgb((x1 - x0) as u32, (y1 - y0) as u32, pixels)?;
        crop.surface = image.surface;
        Some(crop)
    }
}

#[derive(Default)]
struct Pending {
    background: Option<Wallpaper>,
    requests: Vec<Request>,
}

thread_local! {
    static PENDING: RefCell<Option<Pending>> = const { RefCell::new(None) };
}

pub(super) fn queue(area: Rect, buffer: &Buffer, build: impl FnOnce() -> Option<Image>) {
    // Run user code outside the borrow so nested draws can save and restore the queue.
    if !area.is_empty()
        && area.intersection(buffer.area) == area
        && PENDING.with_borrow(Option::is_some)
        && let Some(image) = build()
    {
        PENDING.with_borrow_mut(|pending| {
            if let Some(pending) = pending {
                pending.requests.push(Request {
                    image,
                    fallback: snapshot(buffer, area),
                });
            }
        });
    }
}

pub(crate) struct FrameImages(Option<Pending>);

pub(crate) struct OverlayImages(Vec<Request>);

impl OverlayImages {
    pub(crate) fn capture(render: impl FnOnce()) -> Self {
        let _scope = FrameImages::begin(PENDING.with_borrow(Option::is_some));
        render();
        Self(PENDING.take().unwrap_or_default().requests)
    }

    pub(crate) fn paint(self, area: Rect) {
        FrameImages::cover(area);
        PENDING.with_borrow_mut(|pending| {
            if let Some(pending) = pending {
                pending.requests.extend(self.0);
            }
        });
    }
}

pub(crate) struct Placements {
    area: Rect,
    background: Option<Wallpaper>,
    images: HashMap<Image, HashSet<Rect>>,
}

impl FrameImages {
    pub(crate) fn begin(enabled: bool) -> Self {
        Self(PENDING.with(|slot| slot.replace(enabled.then(Pending::default))))
    }

    #[cfg(any(feature = "layout-config", test))]
    pub(crate) fn set_background(image: &Wallpaper) {
        PENDING.with_borrow_mut(|pending| {
            if let Some(pending) = pending {
                pending.background = Some(image.clone());
            }
        });
    }

    pub(crate) fn has_background() -> bool {
        PENDING.with_borrow(|p| p.as_ref().is_some_and(|p| p.background.is_some()))
    }

    pub(crate) fn cover(area: Rect) {
        PENDING.with_borrow_mut(|pending| {
            if let Some(Pending { requests, .. }) = pending
                && requests.iter().any(|r| r.fallback.area.intersects(area))
            {
                for request in std::mem::take(requests) {
                    request.outside(area, requests);
                }
            }
        });
    }

    #[cfg(feature = "layout-config")]
    pub(crate) fn style_background(
        foreground: Rect,
        style_cell: impl Fn(&mut ratatui::buffer::Cell),
        style_pixel: impl Fn(super::Rgb) -> super::Rgb,
    ) {
        PENDING.with_borrow_mut(|pending| {
            let Some(Pending { requests, .. }) = pending else {
                return;
            };
            let mut styled = HashMap::new();
            requests.retain_mut(|request| {
                if foreground.intersects(request.fallback.area) {
                    return true;
                }
                // The visibility check compares fallback cells with the final text.
                // Apply the same style here so only later edits suppress an image.
                request.fallback.content.iter_mut().for_each(&style_cell);
                let image = &request.image;
                let key = (image.clone(), image.surface);
                let Some(shaded) = styled.entry(key).or_insert_with(|| {
                    let pixels = image.pixels();
                    Image::from_fn(image.width, image.height, |x, y| {
                        let pixel = pixels[y as usize * image.width as usize + x as usize];
                        if image.surface.contains(pixel) {
                            pixel
                        } else {
                            style_pixel(pixel)
                        }
                    })
                }) else {
                    return false;
                };
                request.image = shaded.clone();
                true
            });
        });
    }

    pub(crate) fn resolve(self, final_buffer: &Buffer) -> Placements {
        let Pending {
            background,
            requests,
        } = PENDING.take().unwrap_or_default();
        let mut visible = HashMap::new();
        let mut covered = (requests.len() > 1).then(|| vec![false; final_buffer.content.len()]);
        for Request { image, fallback } in requests.into_iter().rev() {
            let area = fallback.area;
            if area.intersection(final_buffer.area) != area {
                continue;
            }
            let ranges = row_ranges(final_buffer, area);
            let original = fallback.content.chunks_exact(usize::from(area.width));
            if ranges.clone().zip(original).any(|(range, row)| {
                covered
                    .as_ref()
                    .is_some_and(|mask| mask[range.clone()].contains(&true))
                    || final_buffer.content[range] != *row
            }) {
                continue;
            }
            if let Some(mask) = &mut covered {
                for range in ranges {
                    mask[range].fill(true);
                }
            }
            visible
                .entry(image)
                .or_insert_with(HashSet::new)
                .insert(area);
        }
        Placements {
            area: final_buffer.area,
            background,
            images: visible,
        }
    }

    #[cfg(test)]
    fn visible(self, final_buffer: &Buffer) -> HashMap<Image, HashSet<Rect>> {
        self.resolve(final_buffer).images
    }
}

impl Drop for FrameImages {
    fn drop(&mut self) {
        PENDING.set(self.0.take());
    }
}

struct Uploaded {
    id: u32,
    areas: HashSet<Rect>,
}
impl Uploaded {
    fn new() -> Self {
        Self {
            id: next_image_id(),
            areas: HashSet::new(),
        }
    }
}

fn next_image_id() -> u32 {
    static NEXT: AtomicU32 = AtomicU32::new(0);
    loop {
        let candidate = NEXT
            .fetch_add(1, Ordering::Relaxed)
            .wrapping_add(std::process::id().rotate_left(16));
        if candidate != 0 {
            return candidate;
        }
    }
}

struct Output<'a, W> {
    writer: &'a mut W,
    bytes: usize,
}

impl<W: Write> Write for Output<'_, W> {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        let written = self.writer.write(bytes)?;
        self.bytes += written;
        Ok(written)
    }

    fn flush(&mut self) -> io::Result<()> {
        self.writer.flush()
    }
}

#[derive(Default)]
pub(crate) struct Renderer {
    background: Option<(Wallpaper, u32)>,
    live: HashMap<Image, Uploaded>,
    screen: Rect,
}
impl Renderer {
    pub(crate) fn present(
        &mut self,
        out: &mut impl Write,
        requests: FrameImages,
        frame: &Buffer,
    ) -> io::Result<usize> {
        self.write(out, requests.resolve(frame))
    }

    pub(crate) fn write(&mut self, out: &mut impl Write, frame: Placements) -> io::Result<usize> {
        let out = &mut Output {
            writer: out,
            bytes: 0,
        };
        if self.screen != frame.area {
            // Terminals can discard uploaded pixels on resize, including the wallpaper.
            self.clear(out)?;
            self.screen = frame.area;
        }
        self.update_background(out, frame.background)?;
        let visible = frame.images;
        for (image, live) in &self.live {
            if let Some(areas) = visible.get(image) {
                for &area in live.areas.difference(areas) {
                    unplace(out, live.id, area)?;
                }
            } else {
                delete(out, live.id)?;
            }
        }
        self.live.retain(|image, _| visible.contains_key(image));
        for (image, areas) in visible {
            let live = self.live.entry(image.clone()).or_insert_with(Uploaded::new);
            if live.areas.is_empty() {
                upload(out, live.id, &image)?;
            }
            for &area in areas.difference(&live.areas) {
                place(out, live.id, area, None)?;
            }
            live.areas = areas;
        }
        Ok(out.bytes)
    }

    fn update_background(
        &mut self,
        out: &mut impl Write,
        next: Option<Wallpaper>,
    ) -> io::Result<()> {
        if self.background.as_ref().map(|(image, _)| image) == next.as_ref() {
            return Ok(());
        }
        if let Some((_, id)) = &self.background {
            delete(out, *id)?;
        }
        self.background = next.map(|image| (image, next_image_id()));
        if let Some((image, id)) = &self.background {
            upload_bytes(out, format_args!("f=100,i={id},"), &image.bytes)?;
            let cell = crate::terminal::cell_size().map_or(0.5, |s| s.width / s.height);
            let aspect = cell * f64::from(self.screen.width) / f64::from(self.screen.height.max(1));
            // Kitty puts z < -2^30 behind both glyphs and explicit cell backgrounds.
            place(out, *id, self.screen, Some(image.crop(aspect)))?;
        }
        Ok(())
    }

    pub(crate) fn clear(&mut self, out: &mut impl Write) -> io::Result<()> {
        self.update_background(out, None)?;
        for live in self.live.values() {
            delete(out, live.id)?;
        }
        self.live.clear();
        Ok(())
    }
}

fn place(
    out: &mut impl Write,
    id: u32,
    area: Rect,
    background: Option<[u32; 4]>,
) -> io::Result<()> {
    queue!(out, SavePosition, MoveTo(area.x, area.y))?;
    write!(out, "\x1b_Ga=p,i={id},p={},", placement(area))?;
    let z = if let Some([x, y, width, height]) = background {
        write!(out, "x={x},y={y},w={width},h={height},")?;
        -(1 << 30) - 1
    } else {
        1
    };
    write!(
        out,
        "c={},r={},C=1,z={z},q=2;\x1b\\",
        area.width, area.height
    )?;
    queue!(out, RestorePosition)
}

fn placement(area: Rect) -> u32 {
    // Zero means an anonymous placement. A nonempty rectangle starts before u16::MAX.
    (u32::from(area.y) << 16 | u32::from(area.x)) + 1
}
fn unplace(out: &mut impl Write, id: u32, area: Rect) -> io::Result<()> {
    write!(out, "\x1b_Ga=d,d=i,i={id},p={},q=2;\x1b\\", placement(area))
}
fn delete(out: &mut impl Write, id: u32) -> io::Result<()> {
    write!(out, "\x1b_Ga=d,d=I,i={id},q=2;\x1b\\")
}

#[cfg(feature = "kitty-zlib")]
fn compressed_upload(pixels: &[u8]) -> Option<Vec<u8>> {
    use miniz_oxide::deflate::compress_to_vec_zlib;

    if pixels.len() < 32 * 1024 {
        return None;
    }
    if pixels.len() >= 512 * 1024 && !looks_compressible(pixels) {
        return None;
    }
    let encoded = compress_to_vec_zlib(pixels, 1);
    (encoded.len() < pixels.len()).then_some(encoded)
}

#[cfg(feature = "kitty-zlib")]
fn looks_compressible(pixels: &[u8]) -> bool {
    // Flat runs are common in charts and rendered scenes. Skip the trial
    // when a probe finds eight identical RGB pixels.
    let (prefix, rest) = pixels.split_at(64 * 1024);
    let sections = rest.chunks_exact(rest.len() / 32);
    if sections
        .clone()
        .any(|s| s[..24].chunks_exact(3).all(|rgb| rgb == &s[..3]))
    {
        return true;
    }
    // Keep two contiguous DEFLATE windows for repeated scanlines. Check
    // the rest too so noisy edges don't conceal a compressible interior.
    let mut sample = Vec::with_capacity(96 * 1024);
    sample.extend_from_slice(prefix);
    for section in sections {
        sample.extend_from_slice(&section[..1024]);
    }
    miniz_oxide::deflate::compress_to_vec_zlib(&sample, 1).len() < sample.len()
}

fn upload(out: &mut impl Write, id: u32, image: &Image) -> io::Result<()> {
    #[cfg(feature = "kitty-zlib")]
    let compressed = compressed_upload(&image.pixels);
    #[cfg(not(feature = "kitty-zlib"))]
    let compressed: Option<Vec<u8>> = None;
    let payload = compressed.as_deref().unwrap_or(&image.pixels);
    let encoding = if compressed.is_some() { "o=z," } else { "" };
    upload_bytes(
        out,
        format_args!(
            "f=24,i={id},s={},v={},{encoding}",
            image.width, image.height
        ),
        payload,
    )
}

fn upload_bytes(
    out: &mut impl Write,
    format: std::fmt::Arguments<'_>,
    payload: &[u8],
) -> io::Result<()> {
    // Kitty limits each base64 payload to 4096 bytes. Only the last chunk may be padded.
    let chunks = payload.chunks(3072);
    let count = chunks.len();
    let mut encoded = [0; 4096];
    for (index, chunk) in chunks.enumerate() {
        write!(out, "\x1b_G")?;
        if index == 0 {
            write!(out, "a=t,t=d,{format}")?;
        }
        let more = u8::from(index + 1 < count);
        let len = STANDARD
            .encode_slice(chunk, &mut encoded)
            .expect("3072 bytes fit in 4096 base64 bytes");
        write!(out, "q=2,m={more};")?;
        out.write_all(&encoded[..len])?;
        out.write_all(b"\x1b\\")?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::{Placement, clear_overlay};
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn only_visible_tiles_mask_earlier_requests_in_an_offset_frame() {
        let mut buffer = Buffer::empty(Rect::new(14, 8, 12, 5));
        let image = Image::rgb(1, 1, vec![17, 45, 79]).unwrap();
        let images = FrameImages::begin(true);
        let left = Rect::new(14, 9, 4, 4);
        let right = Rect::new(22, 9, 4, 4);
        for area in [left, right, Rect::new(16, 8, 8, 3)] {
            queue(area, &buffer, || Some(image.clone()));
        }
        buffer[(20, 10)].set_symbol("!");
        assert_eq!(
            images.resolve(&buffer).images[&image],
            HashSet::from([left, right])
        );
    }

    #[test]
    fn popup_preserves_pixels_outside_its_bounds_even_if_the_popup_is_blank() {
        let mut terminal = Terminal::new(TestBackend::new(10, 8)).unwrap();
        let picture = Image::from_fn(17, 13, |x, y| [x as u8, y as u8, 42]).unwrap();
        let images = FrameImages::begin(true);
        terminal
            .draw(|frame| {
                let area = frame.area();
                frame.render_widget(&picture, Rect::new(1, 1, 8, 6));
                clear_overlay(
                    frame,
                    area,
                    Placement::Center {
                        width: 4,
                        height: 2,
                    },
                );
            })
            .unwrap();
        let pieces = images.visible(terminal.backend().buffer());
        assert_eq!(pieces.values().map(HashSet::len).sum::<usize>(), 4);
        for (area, x, y, w, h) in [
            (Rect::new(1, 1, 8, 2), 0, 0, 17, 4),
            (Rect::new(1, 3, 2, 2), 0, 4, 4, 5),
            (Rect::new(7, 3, 2, 2), 13, 4, 4, 5),
            (Rect::new(1, 5, 8, 2), 0, 9, 17, 4),
        ] {
            let expected = Image::from_fn(w, h, |i, j| [x + i as u8, y + j as u8, 42]).unwrap();
            assert!(
                pieces
                    .get(&expected)
                    .is_some_and(|places| places.contains(&area))
            );
        }
    }

    #[test]
    fn deferred_popup_clips_a_later_pane_and_keeps_its_own_image_on_top() {
        use crate::pane::overlays::{self, FrameOverlays};

        let mut terminal = Terminal::new(TestBackend::new(8, 2)).unwrap();
        let background = Image::rgb(1, 1, vec![1, 2, 3]).unwrap();
        let badge = Image::rgb(1, 1, vec![4, 5, 6]).unwrap();
        let popup = Rect::new(2, 0, 4, 2);
        let icon = Rect::new(4, 0, 1, 1);
        let images = FrameImages::begin(true);
        terminal
            .draw(|frame| {
                let overlays = FrameOverlays::begin();
                overlays::draw(frame, popup, |frame, _| frame.render_widget(&badge, icon));
                frame.render_widget(&background, Rect::new(4, 0, 4, 2));
                overlays.finish(frame);
            })
            .unwrap();
        let visible = images.visible(terminal.backend().buffer());
        assert_eq!(visible[&background], HashSet::from([Rect::new(6, 0, 2, 2)]));
        assert_eq!(visible[&badge], HashSet::from([icon]));
    }

    #[cfg(feature = "layout-config")]
    #[test]
    fn floating_overlay_tints_only_visible_image_content_and_restores_original_pixels() {
        use crate::layout::FloatingOverlay;
        use crate::theme::{BuiltinTheme, Theme};

        let theme = Theme::builtin(BuiltinTheme::CatppuccinMocha, true);
        let outer = Rect::new(0, 0, 6, 2);
        let dialog = Rect::new(2, 0, 2, 2);
        let mut buf = Buffer::empty(outer);
        buf.set_style(outer, theme.base_style());
        let icon = Image::rgb(1, 1, vec![230, 130, 46]).unwrap();
        for (effect, expected) in [
            (FloatingOverlay::Dim, [110, 70, 46]),
            (FloatingOverlay::Tint([20, 40, 100, 102]), [146, 94, 68]),
        ] {
            let mut frame = buf.clone();
            let images = FrameImages::begin(true);
            queue(outer, &frame, || Some(icon.clone()));
            FrameImages::cover(dialog);
            queue(dialog, &frame, || Some(icon.clone()));
            theme.floating_overlay(&mut frame, dialog, effect);
            assert_eq!(frame[(0, 0)].bg, buf[(0, 0)].bg);
            assert_ne!(frame[(0, 0)].fg, buf[(0, 0)].fg);
            assert_eq!(frame[(2, 0)], buf[(2, 0)]);
            let visible = images.visible(&frame);
            let dim = Image::rgb(1, 1, expected.to_vec()).unwrap();
            assert_eq!(visible[&icon], HashSet::from([dialog]));
            assert_eq!(
                visible[&dim],
                HashSet::from([Rect::new(0, 0, 2, 2), Rect::new(4, 0, 2, 2)])
            );
        }

        let images = FrameImages::begin(true);
        queue(outer, &buf, || Some(icon.clone()));
        assert_eq!(images.visible(&buf)[&icon], HashSet::from([outer]));
    }

    #[cfg(all(feature = "layout-config", feature = "draw-2d"))]
    #[test]
    fn clipped_canvas_keeps_its_background_while_identical_photo_pixels_tint() {
        use crate::graphics::Canvas;
        use crate::layout::FloatingOverlay;
        use crate::theme::{BuiltinTheme, Theme};

        let sky = [5, 9, 21];
        let star = [230, 130, 46];
        let tint = [20, 40, 100];
        let mut canvas = Canvas::new(4, 1, sky).unwrap();
        canvas.set(1, 0, star);
        let image = canvas.into_image();
        let photo = Image::from_fn(2, 1, |x, _| [sky, star][x as usize]).unwrap();
        let left = Rect::new(0, 0, 2, 1);
        let dialog = Rect::new(2, 0, 2, 1);
        let right = Rect::new(4, 0, 2, 1);
        let mut buf = Buffer::empty(Rect::new(0, 0, 6, 1));
        let images = FrameImages::begin(true);
        queue(Rect::new(0, 0, 4, 1), &buf, || Some(image.clone()));
        queue(right, &buf, || Some(photo.clone()));
        FrameImages::cover(dialog);
        Theme::builtin(BuiltinTheme::Paper, true).floating_overlay(
            &mut buf,
            dialog,
            FloatingOverlay::Tint([20, 40, 100, 255]),
        );
        let visible = images.visible(&buf);
        let drawing = Image::from_fn(2, 1, |x, _| [sky, tint][x as usize]).unwrap();
        let picture = Image::from_fn(2, 1, |_, _| tint).unwrap();
        assert_eq!(visible[&drawing], HashSet::from([left]));
        assert_eq!(visible[&picture], HashSet::from([right]));
        assert_eq!(image.pixels(), &[sky, star, sky, sky]);
        assert_eq!(photo.pixels(), &[sky, star]);
    }

    #[cfg(feature = "layout-config")]
    #[test]
    fn floating_overlay_keeps_button_edges_aligned_with_text_and_paper() {
        use crate::{
            button::ActionButton,
            keys::Action,
            layout::FloatingOverlay,
            theme::{BuiltinTheme, Theme},
        };
        use ratatui::style::Color;

        let theme = Theme::builtin(BuiltinTheme::CatppuccinMocha, true);
        let mut terminal = Terminal::new(TestBackend::new(16, 2)).unwrap();
        let mut button = ActionButton::new("cancel", Action::Escape);
        let images = FrameImages::begin(true);
        terminal
            .draw(|frame| {
                theme.background(frame, frame.area());
                button.render(frame, frame.area(), false, theme);
                theme.floating_overlay(
                    frame.buffer_mut(),
                    Rect::new(0, 1, 16, 1),
                    FloatingOverlay::Tint([10, 20, 30, 255]),
                );
            })
            .unwrap();
        let buffer = terminal.backend().buffer();
        let visible = images.visible(buffer);
        assert_eq!(visible.len(), 2);
        assert_eq!(buffer[(3, 0)].fg, Color::Rgb(10, 20, 30));
        for image in visible.keys() {
            for background in [buffer[(3, 0)].bg, buffer[(15, 0)].bg] {
                let Color::Rgb(r, g, b) = background else {
                    panic!("expected RGB theme")
                };
                assert!(image.pixels().contains(&[r, g, b]));
            }
        }
    }

    #[test]
    fn nested_cuts_respect_foreground_images_and_stretched_single_pixels() {
        let mut buf = Buffer::empty(Rect::new(0, 0, 8, 4));
        let images = FrameImages::begin(true);
        let base = Image::rgb(1, 1, vec![1, 2, 3]).unwrap();
        let top = Image::rgb(1, 1, vec![4, 5, 6]).unwrap();
        queue(buf.area, &buf, || Some(base.clone()));
        let dialog = Rect::new(2, 0, 6, 4);
        FrameImages::cover(dialog);
        queue(dialog, &buf, || Some(top.clone()));
        FrameImages::cover(Rect::new(0, 0, 8, 1));
        FrameImages::cover(Rect::new(20, 20, 5, 5));
        let visible = images.visible(&buf);
        assert_eq!(visible[&base], HashSet::from([Rect::new(0, 1, 2, 3)]));
        assert_eq!(visible[&top], HashSet::from([Rect::new(2, 1, 6, 3)]));
        let images = FrameImages::begin(true);
        queue(buf.area, &buf, || Some(base.clone()));
        FrameImages::cover(buf.area);
        buf[(0, 0)].set_symbol("!");
        assert!(images.visible(&buf).is_empty());
    }
}
