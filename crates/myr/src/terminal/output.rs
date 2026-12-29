use super::{FrameStats, WakeHandle, capture_background_unwind};
use crate::graphics::{Placements, Renderer};
use crossterm::SynchronizedUpdate;
use std::{
    cell::RefCell,
    io::{self, Write},
    panic::UnwindSafe,
    rc::Rc,
    sync::mpsc::{self, Receiver, SyncSender, TryRecvError},
    thread,
    time::Instant,
};

// Ratatui writes text diffs. A diff cannot be dropped once drawn, so the
// event loop coalesces redraw requests *before* drawing the next frame.
pub(super) enum Text {
    Direct(io::Stdout),
    Buffered(Rc<RefCell<Vec<u8>>>),
}

impl Write for Text {
    fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
        match self {
            Self::Direct(out) => out.write(bytes),
            Self::Buffered(buf) => buf.borrow_mut().write(bytes),
        }
    }

    fn flush(&mut self) -> io::Result<()> {
        if let Self::Direct(out) = self {
            out.flush()?;
        }
        Ok(())
    }
}

struct Frame {
    started: Instant,
    text: Vec<u8>,
    images: Placements,
    renderer: Renderer,
}

struct Finished {
    stats: io::Result<FrameStats>,
    renderer: Renderer,
    text: Vec<u8>,
}

impl Frame {
    fn present(mut self, out: &mut impl Write) -> Finished {
        let result = out
            .sync_update(|out| {
                out.write_all(&self.text)?;
                self.renderer.write(out, self.images)
            })
            .and_then(|result| result);
        self.text.clear();
        Finished {
            stats: result.map(|graphics_bytes| FrameStats {
                started: self.started,
                finished: Instant::now(),
                graphics_bytes,
            }),
            renderer: self.renderer,
            text: self.text,
        }
    }
}

pub(super) struct Output {
    text: Rc<RefCell<Vec<u8>>>,
    frames: SyncSender<(Frame, WakeHandle)>,
    finished: Receiver<Finished>,
    busy: bool,
}

fn closed() -> io::Error {
    io::Error::other("Terminal output worker stopped")
}

impl Output {
    pub fn start(writer: impl Write + Send + UnwindSafe + 'static) -> io::Result<Self> {
        let (frames, work) = mpsc::sync_channel::<(Frame, WakeHandle)>(1);
        let (complete, finished) = mpsc::sync_channel(1);
        thread::Builder::new()
            .name("myr output".into())
            .spawn(move || {
                capture_background_unwind(move || {
                    let mut out = io::BufWriter::with_capacity(65536, writer);
                    while let Ok((frame, ui)) = work.recv() {
                        if complete.send(frame.present(&mut out)).is_err() {
                            break;
                        }
                        ui.wake();
                    }
                });
            })?;
        Ok(Self {
            text: Rc::default(),
            frames,
            finished,
            busy: false,
        })
    }

    pub fn writer(&self) -> Text {
        Text::Buffered(self.text.clone())
    }

    pub fn busy(&self) -> bool {
        self.busy
    }

    pub fn submit(
        &mut self,
        renderer: &mut Renderer,
        started: Instant,
        images: Placements,
    ) -> io::Result<()> {
        if self.busy {
            return Err(io::Error::other("Previous terminal frame still pending"));
        }
        let frame = Frame {
            started,
            text: self.text.take(),
            images,
            renderer: std::mem::take(renderer),
        };
        self.frames
            .try_send((frame, WakeHandle::current()))
            .map_err(|_| closed())?;
        self.busy = true;
        Ok(())
    }

    pub fn finish(
        &mut self,
        renderer: &mut Renderer,
        wait: bool,
    ) -> io::Result<Option<FrameStats>> {
        if !self.busy {
            return Ok(None);
        }
        let result = if wait {
            self.finished.recv().map_err(|_| closed())?
        } else {
            match self.finished.try_recv() {
                Ok(result) => result,
                Err(TryRecvError::Empty) => return Ok(None),
                Err(TryRecvError::Disconnected) => return Err(closed()),
            }
        };
        self.busy = false;
        *renderer = result.renderer;
        self.text.replace(result.text);
        result.stats.map(Some)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::graphics::{FrameImages, Image};
    use ratatui::{buffer::Buffer, layout::Rect, widgets::Widget};
    use std::time::Duration;

    fn images(value: u8) -> Placements {
        let frame = FrameImages::begin(true);
        let mut buffer = Buffer::empty(Rect::new(0, 0, 1, 1));
        let image = Image::rgb(1, 1, vec![value; 3]).unwrap();
        (&image).render(buffer.area, &mut buffer);
        frame.resolve(&buffer)
    }

    struct Stalled {
        writes: SyncSender<String>,
        resume: Receiver<()>,
    }

    impl Write for Stalled {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            self.writes
                .send(String::from_utf8(bytes.to_vec()).unwrap())
                .unwrap();
            self.resume.recv_timeout(Duration::from_secs(5)).unwrap();
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    #[test]
    fn output_is_bounded_ordered_and_keeps_placements_between_frames() {
        let (writes, messages) = mpsc::sync_channel(1);
        let (resume, wait) = mpsc::sync_channel(1);
        let mut output = Output::start(Stalled {
            writes,
            resume: wait,
        })
        .unwrap();
        let mut text = output.writer();
        let mut renderer = Renderer::default();
        for label in ["first", "second"] {
            let start = Instant::now();
            text.write_all(label.as_bytes()).unwrap();
            output.submit(&mut renderer, start, images(42)).unwrap();
            let bytes = messages.recv_timeout(Duration::from_secs(5)).unwrap();
            assert!(output.busy());
            assert!(output.finish(&mut renderer, false).unwrap().is_none());
            assert!(output.submit(&mut renderer, start, images(7)).is_err());
            assert!(bytes.starts_with(&format!("\x1b[?2026h{label}")));
            assert!(bytes.ends_with("\x1b[?2026l"));
            assert_eq!(bytes.contains("a=t"), label == "first");
            resume.send(()).unwrap();
            let stats = output.finish(&mut renderer, true).unwrap().unwrap();
            assert_eq!(stats.started, start);
            assert_eq!(stats.graphics_bytes > 0, label == "first");
            assert!(!output.busy());
        }
        let mut cleanup = Vec::new();
        renderer.clear(&mut cleanup).unwrap();
        assert!(String::from_utf8(cleanup).unwrap().contains("a=d,d=I"));
    }

    #[test]
    fn output_errors_reach_the_host() {
        struct Broken;
        impl Write for Broken {
            fn write(&mut self, _: &[u8]) -> io::Result<usize> {
                Err(io::ErrorKind::BrokenPipe.into())
            }
            fn flush(&mut self) -> io::Result<()> {
                Ok(())
            }
        }
        let mut output = Output::start(Broken).unwrap();
        let mut renderer = Renderer::default();
        output
            .submit(&mut renderer, Instant::now(), images(1))
            .unwrap();
        assert_eq!(
            output.finish(&mut renderer, true).unwrap_err().kind(),
            io::ErrorKind::BrokenPipe
        );
        assert!(!output.busy());
    }
}
