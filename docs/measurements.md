# Bounded local measurements

[Contributing](contributing.md) / Measurements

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

## Check allocations over a long session

Run [the standalone probe](../tools/session_probe.rs) from the workspace root in
the [pinned shell](development-loop.md) with dependencies already cached. Build
one default-feature release library in a fresh local target directory. Reuse the
same optimized probe for three independent runs on the native target.

```sh
(
  set -eu
  rustc -vV
  cargo -V
  host=$(rustc -vV | sed -n 's/^host: //p')
  mkdir -p target
  build=$(mktemp -d "$PWD/target/session.XXXXXXXX")
  out="$build/$host/release"
  cargo build --frozen --release --lib -p myr -j 2 --target "$host" --target-dir "$build"
  rustc --edition 2024 -O --target "$host" tools/session_probe.rs \
    --extern myr="$out/libmyr.rlib" -L "dependency=$out/deps" \
    -L "dependency=$build/release/deps" -o "$out/session-probe"
  for run in 1 2 3; do
    echo "run=$run target=$host profile=release"
    "$out/session-probe"
  done
)
```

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

Record the revision, machine and toolchain output. Compare the median and range
of window times and the live-byte trends across runs on the same target. Keep
this probe opt-in and establish any target-specific budget from repeated runs
on a controlled host.

## Robustness checks

`myr-language/tests/generated.rs` exercises 96 deterministic JSON5/grid cases,
including Unicode truncation boundaries, lossless tokens and formatter idempotence.
The config-editor generated test covers 32 scoped saves: formatting-only edits do
not pin defaults, invalid drafts leave the file alone, sibling text survives, and
removing an override restores inheritance. These small loops supplement the
specific parser/recovery/conflict regressions; they are not exhaustive fuzzing.
Use the existing focused terminal workflows for actual interactive behavior.
