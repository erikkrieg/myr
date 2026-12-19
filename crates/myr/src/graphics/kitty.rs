use super::Image;
use crate::pane::overlays::snapshot;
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
        Image::rgb((x1 - x0) as u32, (y1 - y0) as u32, pixels)
    }
}

thread_local! {
    static PENDING: RefCell<Option<Vec<Request>>> = const { RefCell::new(None) };
}

pub(super) fn queue(area: Rect, buffer: &Buffer, build: impl FnOnce() -> Option<Image>) {
    // Run user code outside the borrow so nested draws can save and restore the queue.
    if !area.is_empty()
        && area.intersection(buffer.area) == area
        && PENDING.with_borrow(Option::is_some)
        && let Some(image) = build()
    {
        PENDING.with_borrow_mut(|pending| {
            if let Some(requests) = pending {
                requests.push(Request {
                    image,
                    fallback: snapshot(buffer, area),
                });
            }
        });
    }
}

pub(crate) struct FrameImages(Option<Vec<Request>>);

pub(crate) struct OverlayImages(Vec<Request>);

impl OverlayImages {
    pub(crate) fn capture(render: impl FnOnce()) -> Self {
        let _scope = FrameImages::begin(PENDING.with_borrow(Option::is_some));
        render();
        Self(PENDING.take().unwrap_or_default())
    }

    pub(crate) fn paint(self, area: Rect) {
        FrameImages::cover(area);
        PENDING.with_borrow_mut(|pending| {
            if let Some(requests) = pending {
                requests.extend(self.0);
            }
        });
    }
}

pub(crate) struct Placements {
    area: Rect,
    images: HashMap<Image, HashSet<Rect>>,
}

impl FrameImages {
    pub(crate) fn begin(enabled: bool) -> Self {
        Self(PENDING.with(|slot| slot.replace(enabled.then(Vec::new))))
    }

    pub(crate) fn cover(area: Rect) {
        PENDING.with_borrow_mut(|pending| {
            if let Some(requests) = pending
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
            let Some(requests) = pending else { return };
            let mut styled = HashMap::new();
            requests.retain_mut(|request| {
                if foreground.intersects(request.fallback.area) {
                    return true;
                }
                // The visibility check compares fallback cells with the final text.
                // Apply the same style here so only later edits suppress an image.
                request.fallback.content.iter_mut().for_each(&style_cell);
                let image = &request.image;
                let Some(shaded) = styled.entry(image.clone()).or_insert_with(|| {
                    let pixels = image.pixels();
                    Image::from_fn(image.width, image.height, |x, y| {
                        style_pixel(pixels[y as usize * image.width as usize + x as usize])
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
        Placements {
            area: final_buffer.area,
            images: self.visible(final_buffer),
        }
    }

    fn visible(self, final_buffer: &Buffer) -> HashMap<Image, HashSet<Rect>> {
        let mut visible = HashMap::new();
        let mut covered = HashSet::new();
        for Request { image, fallback } in PENDING.take().unwrap_or_default().into_iter().rev() {
            let area = fallback.area;
            if area.intersection(final_buffer.area) == area
                && area
                    .positions()
                    .all(|pos| !covered.contains(&pos) && fallback[pos] == final_buffer[pos])
            {
                covered.extend(area.positions());
                visible
                    .entry(image)
                    .or_insert_with(HashSet::new)
                    .insert(area);
            }
        }
        visible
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
        static NEXT: AtomicU32 = AtomicU32::new(0);
        let id = loop {
            let candidate = NEXT
                .fetch_add(1, Ordering::Relaxed)
                .wrapping_add(std::process::id().rotate_left(16));
            if candidate != 0 {
                break candidate;
            }
        };
        Self {
            id,
            areas: HashSet::new(),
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
            self.clear(out)?;
            self.screen = frame.area;
        }
        let visible = frame.images;
        for (image, live) in &self.live {
            if let Some(areas) = visible.get(image) {
                for &area in live.areas.difference(areas) {
                    write!(
                        out,
                        "\x1b_Ga=d,d=i,i={},p={},q=2;\x1b\\",
                        live.id,
                        placement(area)
                    )?;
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
                queue!(out, SavePosition, MoveTo(area.x, area.y))?;
                write!(
                    out,
                    "\x1b_Ga=p,i={},p={},c={},r={},C=1,z=1,q=2;\x1b\\",
                    live.id,
                    placement(area),
                    area.width,
                    area.height
                )?;
                queue!(out, RestorePosition)?;
            }
            live.areas = areas;
        }
        Ok(out.bytes)
    }

    pub(crate) fn clear(&mut self, out: &mut impl Write) -> io::Result<()> {
        for live in self.live.values() {
            delete(out, live.id)?;
        }
        self.live.clear();
        Ok(())
    }
}

fn placement(area: Rect) -> u32 {
    // Zero means an anonymous placement. A nonempty rectangle starts before u16::MAX.
    (u32::from(area.y) << 16 | u32::from(area.x)) + 1
}
fn delete(out: &mut impl Write, id: u32) -> io::Result<()> {
    write!(out, "\x1b_Ga=d,d=I,i={id},q=2;\x1b\\")
}
fn upload(out: &mut impl Write, id: u32, image: &Image) -> io::Result<()> {
    #[cfg(feature = "kitty-zlib")]
    let compressed = (image.pixels.len() >= 32 * 1024)
        .then(|| miniz_oxide::deflate::compress_to_vec_zlib(&image.pixels, 1))
        .filter(|data| data.len() < image.pixels.len());
    #[cfg(not(feature = "kitty-zlib"))]
    let compressed: Option<Vec<u8>> = None;
    let payload = compressed.as_deref().unwrap_or(&image.pixels);
    // Kitty limits each base64 payload to 4096 bytes. Only the last chunk may be padded.
    let chunks = payload.chunks(3072);
    let count = chunks.len();
    for (index, chunk) in chunks.enumerate() {
        write!(out, "\x1b_G")?;
        if index == 0 {
            write!(
                out,
                "a=t,t=d,f=24,i={id},s={},v={},",
                image.width, image.height
            )?;
            if compressed.is_some() {
                write!(out, "o=z,")?;
            }
        }
        let more = u8::from(index + 1 < count);
        write!(out, "q=2,m={more};{}\x1b\\", STANDARD.encode(chunk))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pane::{Placement, clear_overlay};
    use ratatui::{Terminal, backend::TestBackend};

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
    fn floating_overlay_dims_only_the_visible_background_and_restores_original_pixels() {
        use crate::theme::{BuiltinTheme, Theme};

        let theme = Theme::builtin(BuiltinTheme::CatppuccinMocha, true);
        let outer = Rect::new(0, 0, 6, 2);
        let dialog = Rect::new(2, 0, 2, 2);
        let mut buf = Buffer::empty(outer);
        buf.set_style(outer, theme.base_style());
        let icon = Image::rgb(1, 1, vec![230, 130, 46]).unwrap();
        let images = FrameImages::begin(true);
        queue(outer, &buf, || Some(icon.clone()));
        FrameImages::cover(dialog);
        queue(dialog, &buf, || Some(icon.clone()));
        theme.floating_overlay(&mut buf, dialog);
        let visible = images.visible(&buf);
        let dim = Image::rgb(1, 1, vec![110, 70, 46]).unwrap();
        assert_eq!(visible[&icon], HashSet::from([dialog]));
        assert_eq!(
            visible[&dim],
            HashSet::from([Rect::new(0, 0, 2, 2), Rect::new(4, 0, 2, 2)])
        );

        let images = FrameImages::begin(true);
        queue(outer, &buf, || Some(icon.clone()));
        assert_eq!(images.visible(&buf)[&icon], HashSet::from([outer]));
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
