# Measure Myr performance

[Contributing](contributing.md) / Measurements

To profile your own application without a checkout, see
[Find slow frames in your app](../crates/myr/docs/recipes/performance.md).

<details>
<summary>Table of contents</summary>

- [Run the release suite](#run-the-release-suite)
- [Compare samples](#compare-samples)
- [Check a terminal session](#check-a-terminal-session)
- [Check allocations over a long session](#check-allocations-over-a-long-session)
- [Reproduce the earlier debug baseline](#reproduce-the-earlier-debug-baseline)
- [Robustness checks](#robustness-checks)

</details>

## Run the release suite

Enter the [pinned shell](development-loop.md) with `nix develop`. Run each
command separately. The benchmarks have no timing thresholds and skip
measurement when Cargo runs unit tests, including `cargo test --all-targets`.

```sh
just bench --list
just bench --quick directory/
just bench
just bench --json > /tmp/myr-bench.json
```

The optional filter is a case-sensitive substring. An unknown filter fails.
The [suite](../crates/myr/benches/framework/main.rs) uses synthetic data and
the same `perf::Benchmark` timer available to applications.

`cargo bench --locked -p myr --bench framework` runs the default-feature
table, picker and text cases. `just bench` also enables `layout-config`
and `kitty-zlib` for the configured app and graphics workloads.

| Filter | Timed operations |
| --- | --- |
| `config/` | Parse or resolve 1 or 32 responsive screens with a custom setting |
| `directory/` | Start the configured Directory example, poll an idle tick, dispatch alternating j/k, draw, or dispatch and draw |
| `surface/` | Draw an empty 120×34 in-memory frame |
| `table/` | Construct an indexed session, refresh its records with a cursor and mark, move, redraw near the end, or reverse the sort at 100, 10,000 and 50,000 rows |
| `picker/` | Refresh a prepared index with a query matching one row or every row |
| `text/` | Draw 100 to 10,000 lines clipped, wrapped or with accepted search matches at 80×24. Compare a 640-line semantic preview, the last page, initial layout, scrolling, one edit, search jumps, cloning and one wrap count separately |
| `image/` | Copy RGB pixels and construct a new image, including its fingerprint |
| `kitty/` | Draw and encode cached or changing images with the real Kitty renderer and a discarding writer |

Directory, tables and graphics use a reusable 120×34 `Surface`. Headless
draws include the in-memory backend's buffer diff. They exclude terminal I/O
and compositing. Image sources are prepared before timing. Kitty bytes are
from one representative warm draw, including placement and deletion commands.

To compare the cost and byte savings of compression, run the same cases without
`kitty-zlib` and with it. The chart changes between two frames. The seeded
noise case is deliberately difficult to compress.

```sh
cargo bench --locked -p myr --features layout-config,kitty --bench framework -- kitty/
just bench kitty/
```

## Compare samples

Run the same command at least three times on the same host with other builds
stopped. Record the revision, `rustc -Vv`, features and viewport. Compare the
median of the run medians and their range. Inspect the individual samples
before treating a small change as a regression.

Each operation warms up, then doubles its batch size to about 1 ms or
65,536 operations, whichever comes first. Each of the 41 samples divides
the batch time by the operation count. The table reports the nearest-rank
median and p95 of those averages. With `--quick` the target is 200 µs and
five samples, suitable for checking a workload. Setup, compilation and report
formatting are outside the timer. Returned values are dropped inside it.

`--list --json` prints an array of names. A run with `--json` emits a
`myr.bench.v1` document. Each entry in `benchmarks` has
a name, batch size, median, p95, ordered `samples_ns` and optional graphics
byte count. A batched p95 hides some slow individual operations. Use
the terminal workload for per-frame observations.

`text/first-draw` uses fresh scroll state for each draw. The other text
views reuse it, as a pane would between frames. `text/scroll` starts
halfway through the document. `text/edit` replaces one line above the
last page and draws that page. `text/search-jump` moves between the first
and middle matches of an accepted query, including the redraw.
`text/search-input` submits a new query on the same document without
redrawing. `text/count-wrapped` measures the underlying paragraph's full
line count in isolation. It bypasses Myr's scroll state.

`directory/resize` alternates between 120×34 and 72×24. It measures
resize dispatch alone. Use `directory/draw` or `directory/key-and-draw`
to include the next frame.

`table/refresh-unsorted` supplies 50,000 IDs in shuffled order. The
records change on each refresh and share 128 distinct primary sort keys.
The picker labels stay the same.

Compare `kitty/reused` with `kitty/tiles` for one cached placement versus
120 cached placements. Both should send zero bytes after the first draw.
Compare `kitty/mixed` with `kitty/noise` and `kitty/chart`. The mixed image
has noisy outer bands and a solid middle. Check the byte count as well
as elapsed time to spot changes that save CPU by sending more data.

## Check a terminal session

Run `just bench-terminal` on macOS or Linux with `ps` and `pgrep`. It builds
release examples, uses isolated 120×34 pseudo-terminals and prints JSON.

- `layout` records CPU time, output bytes and RSS over two idle seconds and
  the time to observe each of three atomic configuration changes. Reload time
  includes polling, debounce and waiting for a complete visible update.
- `single` and `burst` run the Directory example with `MYR_PERF=json`. Each
  verifies 40 changes of selection. One uses individual keys, the other
  sends nine alternating keys per write. Compare `presented_inputs` with
  `input_frames`. How many inputs share a frame depends on event arrival.
  Durations come from the runner, so pauses between writes stay outside the
  input-to-flush interval. Frame statistics include the initial draw.

## Check allocations over a long session

Run `just bench-memory` for the [release allocation probe](../crates/myr/benches/memory.rs).
It uses its own counting allocator in a separate process. Run it on its own
so allocator instrumentation never affects the other benchmarks.
The `move`, `draw` and `empty` cases isolate 1,000 repetitions each.
The `shared-table` case measures one 10,000-row model, then the additional
live heap for 50 views before and after `take_state`. It excludes the two
preallocated vectors that hold the views and snapshots, and checks each
restored cursor, mark and viewport.

One 10,000-row table and 120×34 in-memory terminal survive a warm-up window
and ten measured windows. Each window moves down 1,000 rows and returns to
the first. Every 100 moves the probe filters to one row, visits a new detail
table, goes Back and cancels the draft. It checks each focused ID and painted
label, the hidden and restored mark, and that replacing the forward visit
keeps history at two entries.

- `calls` counts successful allocations and reallocations per window.
  `requested_bytes` includes the full new size of each successful reallocation.
- `peak_bytes` and `live_bytes` show how many requested bytes were live at the
  peak and end of each window. Compare each end with `warm_bytes` to spot
  growth. Compare `after_drop_bytes` with `before_bytes` for memory still
  live after the history and terminal drop.
  These counters exclude allocator overhead and cannot measure RSS.
- `elapsed_us` includes checks and allocator instrumentation. Compilation,
  warm-up, reporting, watcher delay and terminal transport are outside the window.

The `wrap-end` cases redraw the last page of 100 or 10,000 wrapped records
1,000 times at 80×24. Compare `calls` and `requested_bytes` across both
sizes. `state_bytes` counts allocations released when the scroll state drops.
The source lines and surface are separate. `growth_bytes` measures the change
in live bytes across the redraws after warming the view.

Record the revision, machine and toolchain output. Compare the median and range
of window times and the live-byte trends across runs on the same target. Keep
this probe opt-in and establish any target-specific budget from repeated runs
on a controlled host.

## Reproduce the earlier debug baseline

Enter the pinned shell, run `just build-measure` once, then `just measure`.
The measurement command never builds implicitly. It uses generated configuration
and rows, a disposable user file, and one task-owned PTY. It cleans up that PTY
and records no account data, trace or private configuration. Cargo jobs stay at two.

The Rust workload warms each operation five times, then reports 21 batches of ten
operations. It parses a 2,179-byte file with 32 screens, resolves that configuration,
and renders a preconstructed two-column 10,000-row table into a 120×34 TestBackend.
Table construction/sorting and terminal transport are excluded from render timing.
The terminal workload runs the layout playground: two seconds idle, then three
atomic config-file replacements. Reload latency includes polling/debounce and the
visible terminal update. It checks terminal restoration on exit.

Initial ARM macOS baseline, Rust 1.90, debug profile (24 November 2026):

| Workload | Median | p95 |
| --- | ---: | ---: |
| Parse | 0.565 ms | 0.737 ms |
| Resolve | 1.065 ms | 1.098 ms |
| Table draw | 0.922 ms | 0.952 ms |

The idle sample produced zero bytes and no measurable CPU increment at `ps`'s
0.01-second resolution over 2.06 seconds; RSS was 6,896 KiB. Reloads took 311.7,
310.0 and 312.6 ms. This is a baseline, not evidence of a speedup or zero CPU use.
Hardware load, debug/release flags and OS instrumentation affect comparisons.
Compare the same workload/profile on the same machine; inspect distributions,
CPU and RSS before attributing a regression to a particular implementation.
No timing threshold is enforced by tests, and other platforms are not measured here.

## Robustness checks

`myr-language/tests/generated.rs` exercises 96 deterministic JSON5/grid cases,
including Unicode truncation boundaries, lossless tokens and formatter idempotence.
The config-editor generated test covers 32 scoped saves: formatting-only edits do
not pin defaults, invalid drafts leave the file alone, sibling text survives, and
removing an override restores inheritance. These small loops supplement the
specific parser/recovery/conflict regressions; they are not exhaustive fuzzing.
Use the existing focused terminal workflows for actual interactive behavior.
