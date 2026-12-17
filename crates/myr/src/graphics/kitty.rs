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

impl FrameImages {
    pub(crate) fn begin(enabled: bool) -> Self {
        Self(PENDING.with(|slot| slot.replace(enabled.then(Vec::new))))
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
    ) -> io::Result<()> {
        if self.screen != frame.area {
            self.clear(out)?;
            self.screen = frame.area;
        }
        let visible = requests.visible(frame);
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
        Ok(())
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
