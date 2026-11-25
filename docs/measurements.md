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

## Robustness checks

`myr-language/tests/generated.rs` exercises 96 deterministic JSON5/grid cases,
including Unicode truncation boundaries, lossless tokens and formatter idempotence.
The config-editor generated test covers 32 scoped saves: formatting-only edits do
not pin defaults, invalid drafts leave the file alone, sibling text survives, and
removing an override restores inheritance. These small loops supplement the
specific parser/recovery/conflict regressions; they are not exhaustive fuzzing.
Use the existing focused terminal workflows for actual interactive behavior.
