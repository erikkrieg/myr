//! Opt-in diagnostics for running applications and headless benchmarks.
//!
//! Set `MYR_PERF=1` or `MYR_PERF=json` for a summary on standard error after
//! the terminal is restored. To own the presentation, return an [`Observer`]
//! from your runner's performance hook. Neither option schedules a redraw.

use crate::terminal::FrameStats;
use std::{
    collections::VecDeque,
    time::{Duration, Instant},
};

mod benchmark;
mod report;
pub use benchmark::Benchmark;

#[cfg(feature = "kitty")]
mod kitty;
#[cfg(feature = "kitty")]
pub use kitty::KittyProbe;

/// Event class only. Samples never contain typed or pasted text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum InputKind {
    /// A key press, repeat or release.
    Key,
    /// A button, wheel or pointer report.
    Mouse,
    /// A bracketed paste.
    Paste,
    /// A new terminal size.
    Resize,
    /// The terminal gained or lost focus.
    Focus,
}

/// Timing of one successfully flushed frame. The terminal may display it later.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub struct Frame {
    /// The same completion passed to the runner's frame callback.
    pub stats: FrameStats,
    /// Time from frame start through the end of the drawing callback.
    pub draw: Duration,
    /// Number of key, mouse and paste events requesting this redraw.
    pub inputs: usize,
    /// From the first of those dispatches through this flush, if any.
    pub input_to_flush: Option<Duration>,
}

impl Frame {
    /// Total time from frame start through the flush.
    pub fn elapsed(self) -> Duration {
        self.stats.finished.duration_since(self.stats.started)
    }

    /// Time after drawing, including buffer diff, encoding, worker delay and I/O.
    pub fn output(self) -> Duration {
        self.elapsed().saturating_sub(self.draw)
    }
}

/// One observation from the interactive runner, delivered on the event thread.
#[derive(Clone, Copy, Debug)]
#[non_exhaustive]
pub enum Sample {
    /// A single event after it was read from the terminal.
    Dispatch {
        /// Category of the event.
        kind: InputKind,
        /// Time spent routing and handling the event.
        elapsed: Duration,
        /// Whether the event requested a redraw.
        redraw: bool,
    },
    /// A poll of application work, including configuration reload when enabled.
    Tick {
        /// Time in the tick callback, excluding the event poll wait.
        elapsed: Duration,
        /// Whether the tick requested a redraw.
        redraw: bool,
    },
    /// A frame after a successful flush.
    Frame(Frame),
}

/// A low-overhead sink for [`Sample`]s. Keep callbacks short and nonblocking.
/// Use [`Metrics`] for a bounded history, or implement this on your own state.
/// A closure taking a [`Sample`] also works.
pub trait Observer {
    /// Receive a sample without requesting another frame.
    fn observe(&mut self, sample: Sample);
}

impl<F: FnMut(Sample)> Observer for F {
    fn observe(&mut self, sample: Sample) {
        self(sample);
    }
}

/// Duration statistics over the supplied samples. Percentiles use nearest rank.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Summary {
    /// Number of samples in this summary.
    pub samples: usize,
    /// Arithmetic mean rounded down to nanoseconds.
    pub mean: Duration,
    /// 50th percentile.
    pub median: Duration,
    /// 95th percentile.
    pub p95: Duration,
    /// Longest observed duration.
    pub max: Duration,
}

impl Summary {
    /// Summarize a series of timings, or return `None` for an empty series.
    pub fn of(values: impl IntoIterator<Item = Duration>) -> Option<Self> {
        let mut values: Vec<_> = values.into_iter().collect();
        let samples = values.len();
        if samples == 0 {
            return None;
        }
        values.sort_unstable();
        let ns = values.iter().map(Duration::as_nanos).sum::<u128>() / samples as u128;
        Some(Self {
            samples,
            mean: Duration::new((ns / 1_000_000_000) as u64, (ns % 1_000_000_000) as u32),
            median: values[(samples - 1) / 2],
            p95: values[(samples * 95).div_ceil(100) - 1],
            max: values[samples - 1],
        })
    }
}

/// A rolling window of durations, also usable for app-specific measurements.
/// Recording never sorts the window. Request a summary only when needed.
#[derive(Debug, Default)]
pub struct Timings(VecDeque<Duration>);

impl Timings {
    /// Maximum number of recent samples kept per series.
    pub const CAPACITY: usize = 1024;

    /// Append one observation, forgetting the oldest when the window is full.
    pub fn record(&mut self, elapsed: Duration) {
        if self.0.len() == Self::CAPACITY {
            self.0.pop_front();
        }
        self.0.push_back(elapsed);
    }

    /// Time a closure and return its result.
    pub fn measure<T>(&mut self, work: impl FnOnce() -> T) -> T {
        let start = Instant::now();
        let result = work();
        self.record(start.elapsed());
        result
    }

    /// Iterate from the oldest retained observation to the newest.
    pub fn samples(&self) -> impl ExactSizeIterator<Item = Duration> + '_ {
        self.0.iter().copied()
    }

    /// Compute a summary without reordering the original observations.
    pub fn summary(&self) -> Option<Summary> {
        Summary::of(self.samples())
    }
}

/// Lifetime counters and rolling timings. Use `Metrics::default()` to reset.
#[derive(Debug, Default)]
#[non_exhaustive]
pub struct Metrics {
    /// Number of terminal events dispatched.
    pub events: u64,
    /// Number of ticks, including idle polls.
    pub ticks: u64,
    /// Successfully flushed frames.
    pub frames: u64,
    /// Graphics protocol traffic, excluding text and synchronization.
    pub graphics_bytes: u64,
    /// Events that requested a redraw.
    pub event_redraws: u64,
    /// Ticks that requested a redraw.
    pub tick_redraws: u64,
    /// Number of frames associated with one or more inputs.
    pub input_frames: u64,
    /// Key, mouse and paste redraw requests included in completed frames.
    pub presented_inputs: u64,
    /// Time in terminal event handlers.
    pub dispatch: Timings,
    /// Time in ticks.
    pub tick: Timings,
    /// Time through the end of drawing.
    pub draw: Timings,
    /// Time from the end of drawing through the flush.
    pub output: Timings,
    /// Total time per frame.
    pub frame: Timings,
    /// Time between consecutive successful flushes, including idle time.
    pub flush_gap: Timings,
    /// Oldest redraw-requesting input to flush, sampled once per affected frame.
    pub input_to_flush: Timings,
    last_flush: Option<Instant>,
}

impl Observer for Metrics {
    fn observe(&mut self, sample: Sample) {
        match sample {
            Sample::Dispatch {
                elapsed, redraw, ..
            } => {
                self.events += 1;
                self.event_redraws += u64::from(redraw);
                self.dispatch.record(elapsed);
            }
            Sample::Tick { elapsed, redraw } => {
                self.ticks += 1;
                self.tick_redraws += u64::from(redraw);
                self.tick.record(elapsed);
            }
            Sample::Frame(frame) => {
                self.frames += 1;
                self.graphics_bytes += frame.stats.graphics_bytes as u64;
                let finished = frame.stats.finished;
                if let Some(previous) = self.last_flush.replace(finished) {
                    self.flush_gap.record(finished.duration_since(previous));
                }
                self.frame.record(frame.elapsed());
                self.draw.record(frame.draw);
                self.output.record(frame.output());
                if let Some(elapsed) = frame.input_to_flush {
                    self.input_frames += 1;
                    self.presented_inputs += frame.inputs as u64;
                    self.input_to_flush.record(elapsed);
                }
            }
        }
    }
}
