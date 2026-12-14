//! Standalone consumer of the release myr rlib. Run normally for timing and
//! with --cfg count_allocations for requested heap sizes, excluding allocator overhead.
//! The earlier copy workload counted lines inside the timer. The refresh workload
//! started after preparing the table and items. Keep those boundaries comparable.
//!
//! Run from the workspace root in the pinned shell, serially.
//! ```sh
//! cargo build --locked --release -p myr
//! out="${CARGO_TARGET_DIR:-target}/release"
//! rustc --edition 2024 -O tools/table_probe.rs --extern myr="$out/libmyr.rlib" \
//!     -L "dependency=$out/deps" -o "$out/table-probe"
//! for run in 1 2 3; do "$out/table-probe" || break; done
//! rustc --edition 2024 -O --cfg count_allocations tools/table_probe.rs \
//!     --extern myr="$out/libmyr.rlib" -L "dependency=$out/deps" -o "$out/table-heap"
//! "$out/table-heap"
//! ```

use myr::{
    Widget,
    crossterm::event::{KeyCode, KeyEvent, KeyModifiers},
    picker::{Item, Picker},
    ratatui::{Terminal, backend::TestBackend, layout::Rect},
    selection::Rows,
    table::{Column, Direction, Sort, Table, TableSession},
    theme::Theme,
    widget::Event,
};
use std::{hint::black_box, time::Instant};

#[cfg(count_allocations)]
mod heap {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
    };

    struct Counting;
    #[global_allocator]
    static ALLOCATOR: Counting = Counting;
    static LIVE: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);
    static BLOCKS: AtomicUsize = AtomicUsize::new(0);
    static PEAK_BLOCKS: AtomicUsize = AtomicUsize::new(0);
    static CALLS: AtomicUsize = AtomicUsize::new(0);

    fn add(size: usize) {
        CALLS.fetch_add(1, Relaxed);
        let previous = LIVE.fetch_add(size, Relaxed);
        PEAK.fetch_max(previous + size, Relaxed);
    }

    // Forward pointers and layouts unchanged. Only successful allocations affect
    // the totals, and the accounting itself must never allocate.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            let p = unsafe { System.alloc(layout) };
            if !p.is_null() {
                add(layout.size());
                PEAK_BLOCKS.fetch_max(BLOCKS.fetch_add(1, Relaxed) + 1, Relaxed);
            }
            p
        }
        unsafe fn dealloc(&self, p: *mut u8, layout: Layout) {
            LIVE.fetch_sub(layout.size(), Relaxed);
            BLOCKS.fetch_sub(1, Relaxed);
            unsafe { System.dealloc(p, layout) };
        }
        unsafe fn realloc(&self, p: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            let next = unsafe { System.realloc(p, layout, size) };
            if !next.is_null() {
                LIVE.fetch_sub(layout.size(), Relaxed);
                add(size);
            }
            next
        }
    }

    pub fn measure<T>(f: impl FnOnce() -> T) -> (T, String) {
        let start = LIVE.load(Relaxed);
        PEAK.store(start, Relaxed);
        PEAK_BLOCKS.store(BLOCKS.load(Relaxed), Relaxed);
        CALLS.store(0, Relaxed);
        let result = f();
        let peak = PEAK.load(Relaxed);
        let blocks = PEAK_BLOCKS.load(Relaxed);
        let calls = CALLS.load(Relaxed);
        let extra = peak - start;
        let sample = format!(
            "peak_live_bytes={peak} extra_bytes={extra} peak_live_blocks={blocks} \
             alloc_realloc_calls={calls}"
        );
        (result, sample)
    }
}

#[cfg(count_allocations)]
use heap::measure;

#[cfg(not(count_allocations))]
fn measure<T>(f: impl FnOnce() -> T) -> (T, u128) {
    let start = Instant::now();
    let result = f();
    (result, start.elapsed().as_nanos())
}

#[cfg(not(count_allocations))]
fn report(label: &str, mut samples: Vec<u128>) {
    samples.sort_unstable();
    let median_us = samples[samples.len() / 2] as f64 / 1_000.0;
    println!("{label} median_us={median_us:.3} samples_ns={samples:?}");
}

#[cfg(count_allocations)]
fn report(label: &str, samples: Vec<String>) {
    println!("{label} {}", samples[0]);
}

fn repeats(timed: usize) -> usize {
    if cfg!(count_allocations) { 1 } else { timed }
}

fn copy(n: usize) {
    let table = Table::new(
        vec![Column::text("Row", |i: &usize| format!("row-{i:05}").into()).unsortable()],
        (0..n).map(|i| (i, i)).collect(),
        None,
    )
    .unwrap();
    for (case, stride) in [("focus", 0), ("tenth", 10), ("all", 1), ("hidden", 1)] {
        let mut rows = Rows::new((0..n).collect()).unwrap();
        if stride != 0 {
            for id in (0..n).step_by(stride) {
                rows.mark(id);
            }
        }
        let ids: Vec<_> = match case {
            "focus" => (0..n.min(1)).collect(),
            "tenth" => (0..n).step_by(10).collect(),
            "hidden" => {
                rows.set_visible((0..n).step_by(2).rev().collect()).unwrap();
                rows.move_cursor(myr::selection::Motion::First);
                (0..n).step_by(2).rev().chain((1..n).step_by(2)).collect()
            }
            _ => (0..n).collect(),
        };
        let expected = ids
            .iter()
            .map(|id| format!("row-{id:05}"))
            .collect::<Vec<_>>()
            .join("\n");
        assert_eq!(table.copy_text(&rows), expected);
        assert_eq!(rows.action_targets().len(), ids.len());
        let mut terminal = Terminal::new(TestBackend::new(32, 8)).unwrap();
        terminal
            .draw(|frame| {
                table.render(frame, frame.area(), &mut rows, true, Theme::new(false));
            })
            .unwrap();
        let visible = match (n, stride) {
            (0, _) => 0,
            (_, 1) => 6,
            _ => 1,
        };
        let regions: Vec<_> = (0..visible).map(|i| Rect::new(0, 2 + i, 30, 1)).collect();
        assert_eq!(table.view(&mut rows).copy_regions(), Some(regions));
        let run = || {
            let text = black_box(&table).copy_text(black_box(&rows));
            assert_eq!(text.lines().count(), ids.len());
            black_box(text);
        };
        run();
        let times = (0..repeats(9)).map(|_| measure(run).1).collect();
        let label = format!(
            "copy rows={n} case={case} targets={} bytes={}",
            ids.len(),
            expected.len()
        );
        report(&label, times);
    }
}

fn prepare(n: usize, sorted: bool, revision: usize) -> (Table<usize>, Vec<Item<usize>>) {
    let column = Column::text("Channel", |value: &usize| format!("{value:06}").into());
    let column = if sorted {
        column
            .sort_by(|value| value % 97)
            .default_sort(Direction::Ascending)
    } else {
        column.unsortable()
    };
    let table = Table::new(
        vec![column],
        (0..n).map(|i| (i, i + revision)).collect(),
        None,
    )
    .unwrap();
    let terms = "x".repeat(128);
    let items = (0..n)
        .map(|i| Item::new(i, format!("stream-{i:057}"), "").search_terms(terms.clone()))
        .collect();
    (table, items)
}

fn refresh(n: usize, draft: Option<&str>, sorted: bool) {
    let (table, items) = prepare(n, sorted, 0);
    let mut s = TableSession::new(table, Picker::new(items).unwrap()).unwrap();
    let opening = if sorted { "stream" } else { "" };
    if sorted {
        s.set_sort(Sort {
            column: 0,
            direction: Direction::Descending,
        })
        .unwrap();
        s.begin_filter();
        s.event(Event::Paste(opening.into()), Instant::now());
        s.accept_filter();
    }
    assert!(s.picker.rows.select(&3));
    s.picker.rows.mark(7);
    if let Some(query) = draft {
        s.begin_filter();
        s.event(Event::Paste(query.into()), Instant::now());
    }
    let label = format!("rows={n} sort={sorted} opening={opening:?} draft={draft:?}");
    let mut preparation = Vec::new();
    let mut replacement = Vec::new();
    let mut edits = Vec::new();
    let last = repeats(5);
    for round in 0..=last {
        let revision = if sorted { round } else { 0 };
        let ((table, items), prep) = measure(|| prepare(n, sorted, revision));
        let ((), replace) = measure(|| s.replace_items(table, items).unwrap());
        if round > 0 {
            preparation.push(prep);
            replacement.push(replace);
        }
        if draft == Some("9999") {
            let mut expected: Vec<_> = (9_999..n).step_by(10_000).collect();
            if sorted {
                expected.sort_by_key(|id| std::cmp::Reverse((id + revision) % 97));
            }
            assert_eq!(s.picker.rows.ids(), expected);
            let ((), edit) = measure(|| {
                for code in [KeyCode::Backspace, KeyCode::Char('9')] {
                    let key = KeyEvent::new(code, KeyModifiers::NONE);
                    s.event(Event::Key(key), Instant::now());
                }
            });
            if round > 0 {
                edits.push(edit);
            }
            assert_eq!(s.picker.rows.ids(), expected);
            assert_eq!(s.picker.rows.hidden_marks(), 1);
        } else {
            assert_eq!(s.picker.rows.ids().len(), n);
        }
    }
    s.cancel_filter();
    assert_eq!(s.picker.query.value(), opening);
    assert_eq!(s.picker.rows.ids().len(), n);
    assert_eq!(s.picker.rows.current(), Some(&3));
    assert_eq!(s.picker.rows.action_targets(), [7]);
    let revision = if sorted { last } else { 0 };
    assert_eq!(s.copy_text(), Some(format!("{:06}", 7 + revision)));
    if sorted {
        let ids = s.picker.rows.ids();
        assert!(
            ids.windows(2)
                .all(|w| (w[0] + revision) % 97 >= (w[1] + revision) % 97)
        );
    }
    report(&format!("prepare {label}"), preparation);
    report(&format!("replace {label}"), replacement);
    if !edits.is_empty() {
        report(&format!("edit_pair {label}"), edits);
    }
}

fn main() {
    assert!(!cfg!(debug_assertions), "compile the probe with -O");
    for n in [0, 1_000, 2_000, 4_000, 8_000, 10_000, 16_000, 50_000] {
        copy(n);
    }
    for n in [10_000, 50_000] {
        for query in [None, Some(""), Some("stream"), Some("9999")] {
            refresh(n, query, false);
        }
        refresh(n, Some(""), true);
        refresh(n, Some("9999"), true);
    }
}
