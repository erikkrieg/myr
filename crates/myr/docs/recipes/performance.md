# Find slow frames in your app

[Documentation](../guide.md) / How-to / Performance

Start with the runner's report. It works with `Program`, `Application` and
`ConfiguredApplication` without changing the app or covering its screen.

<details>
<summary>On this page</summary>

- [Measure a running app](#measure-a-running-app)
- [Read the timings](#read-the-timings)
- [Collect your own diagnostics](#collect-your-own-diagnostics)
- [Benchmark a repeatable operation](#benchmark-a-repeatable-operation)

</details>

## Measure a running app

From your application's directory, run a release build, reproduce the slowdown
and quit normally.

```sh
MYR_PERF=1 cargo run --quiet --release
```

The summary appears on standard error after Myr restores the terminal. Use
`MYR_PERF=json` instead to emit one JSON line with schema `myr.perf.v1`.
If your app writes other messages to standard error, select the line by schema.
Myr records event categories, counts, durations and graphics byte counts.
It does not record keystrokes, pasted text, paths or screen contents.

Leave the variable unset to disable the report. With no observer installed,
the runner keeps no timing history and takes no extra timestamps.

## Read the timings

Start with `input_to_flush`. If its p95 is high, compare the individual phases
for the same workload.

| Series | What one sample measures |
| --- | --- |
| `dispatch` | Route and handle one terminal event |
| `tick` | Poll work and check for settings changes |
| `draw` | Set up and paint the frame |
| `output` | Diff, encode, wait for the worker and flush |
| `frame` | Draw and output together |
| `flush_gap` | Time between flushes, including idle time |
| `input_to_flush` | First input requesting a redraw to its flush |

Several key, mouse or paste events can share a redraw. Compare `presented_inputs` with
`input_frames` to see how often that happened. An input arriving during
[background output](../ui-styling.md#optional-kitty-graphics) belongs to a
later frame. Resize, focus, ignored input and requests with no subsequent
frame contribute no input latency sample. A request that launches an external
command can include time spent away from the app.

Flush time ends when the runner finishes writing. It excludes terminal
compositing and any wait in the input queue before dispatch. For work that
finishes after the first redraw, track the final result in your own app.

Counts cover the session. Each series summarizes its latest 1,024 observations.
JSON uses integer nanoseconds under `timings_ns` and `null` for an empty series.
The median and p95 use nearest rank. Percentiles of separate phases can come
from different frames, so avoid adding them together.

Reproduce one slow interaction and change one variable at a time.

| Where the time goes | What to compare |
| --- | --- |
| Drawing a long [text view](../reference/interaction.md#search-a-text-view) | Compare the first draw with scrolling at the same width. Keep the lines and one `ScrollState` per document. Rebuilding the view is cheap. Replacing the state discards wrap measurements and search results. |
| Updating a [table](../reference/tables.md#retain-table-interaction) | Time `Table::new` separately from moving the cursor. Construct the table when data changes. Use `refresh(table, None)` if the picker items are unchanged. |
| Sending [graphics](../ui-styling.md#optional-kitty-graphics) | Compare a repeated image with a new one at the same position. Check both `graphics_bytes` and `output`. A smaller payload can cost more CPU to encode. |

## Collect your own diagnostics

Return `Some(&mut self.metrics)` from `perf_observer` on whichever runner trait
you implement, with a `myr::perf::Metrics` field initialized by `Default`.
Return `None` whenever you want to stop collecting. The observer and the exit
report work independently.

For custom thresholds, implement `Observer` yourself. This program counts slow
frames without updating the screen for each sample. Press a few letters and
then `q` to see the result.

```rust
use myr::{
    perf::{Observer, Sample},
    render::{Frame, Paragraph},
    terminal::Program,
};
use std::time::Duration;

#[derive(Default)]
struct Dashboard {
    over_budget: u64,
}

impl Observer for Dashboard {
    fn observe(&mut self, sample: Sample) {
        if let Sample::Frame(frame) = sample {
            if frame.elapsed() > Duration::from_millis(16) {
                self.over_budget += 1;
            }
        }
    }
}

impl Program for Dashboard {
    fn perf_observer(&mut self) -> Option<&mut dyn Observer> {
        Some(self)
    }

    fn draw(&mut self, frame: &mut Frame) {
        frame.render_widget(Paragraph::new("Press q to quit"), frame.area());
    }
}

fn main() -> std::io::Result<()> {
    let mut app = Dashboard::default();
    app.run()?;
    eprintln!("Frames over 16 ms · {}", app.over_budget);
    Ok(())
}
```

Observers run on the event thread. Record a counter or enqueue a sample.
Keep blocking I/O and percentile calculations out of the callback.
Use `perf::Timings::measure` around your own code, such as building a scene,
or `record` a worker's duration when it returns a result. Read `summary()`
only when you need it. Existing `frame_presented` and `on_frame` callbacks
still receive `FrameStats`.

## Benchmark a repeatable operation

For a standalone measurement without a terminal, build the input once and
pass only the repeatable work to `Benchmark::run`. Here the surface and its
buffers survive between draws.

```rust
use myr::{perf::Benchmark, render::{Paragraph, Surface}};

let mut surface = Surface::new(120, 34);
let result = Benchmark::run(|| {
    surface.draw(|frame| {
        frame.render_widget(Paragraph::new("Queue ready"), frame.area());
    });
});
println!("Median per draw {:.2?}", result.summary.median);
```

Call this from a release binary or a dedicated Cargo benchmark. The closure
runs during warm-up and calibration, then for 41 timed batches. Its return
value is dropped inside the timing window. `Benchmark::quick` takes five
samples for a smoke check. These percentiles describe batch averages.
Use the runner's per-frame samples to investigate individual stalls.

A plain `Surface` paints text fallbacks. With the `kitty` feature, reuse a
`perf::KittyProbe` and call `probe.draw(&mut surface, |frame| ...)` to run lazy
image producers and measure real cache and encoding work. The result is the
graphics byte count. The probe discards encoded bytes without writing to a
terminal. A cached image in the same position can produce zero bytes.
