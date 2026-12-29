use super::Summary;
use std::{
    hint::black_box,
    time::{Duration, Instant},
};

/// Wall-clock measurements for a repeatable operation in an application bench.
/// Build fixtures first. The closure runs during warm-up, calibration and every
/// sample, including destruction of each return value.
///
/// ```no_run
/// use myr::{perf::Benchmark, render::{Paragraph, Surface}};
///
/// let mut canvas = Surface::new(100, 30);
/// let result = Benchmark::run(|| {
///     canvas.draw(|frame| frame.render_widget(Paragraph::new("Ready"), frame.area()));
/// });
/// println!("Median per draw {:.2?}", result.summary.median);
/// ```
#[derive(Debug)]
#[non_exhaustive]
pub struct Benchmark {
    /// Operations timed together before dividing by this count.
    pub operations_per_sample: u32,
    /// Per-operation averages in sampling order.
    pub samples: Vec<Duration>,
    /// Percentiles of batch averages, which can hide individual slow operations.
    pub summary: Summary,
}

impl Benchmark {
    /// Take 41 samples, targeting at least a millisecond per batch.
    pub fn run<T>(operation: impl FnMut() -> T) -> Self {
        Self::measure(operation, 41, Duration::from_millis(1))
    }

    /// Take five samples for a quick check, targeting 200 µs per batch.
    pub fn quick<T>(operation: impl FnMut() -> T) -> Self {
        Self::measure(operation, 5, Duration::from_micros(200))
    }

    fn measure<T>(mut operation: impl FnMut() -> T, count: usize, target: Duration) -> Self {
        black_box(operation());
        let mut timed = |batch| {
            let start = Instant::now();
            for _ in 0..batch {
                black_box(operation());
            }
            start.elapsed()
        };
        let mut batch = 1u32;
        while batch < 65_536 && timed(batch) < target {
            batch *= 2;
        }
        let samples: Vec<_> = (0..count).map(|_| timed(batch) / batch).collect();
        Self {
            operations_per_sample: batch,
            summary: Summary::of(samples.iter().copied()).expect("nonempty benchmark"),
            samples,
        }
    }
}
