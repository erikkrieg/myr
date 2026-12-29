//! Opt-in, single-threaded consumer of the release library. See docs/measurements.md.

use myr::{
    Widget,
    keys::Action,
    navigation::History,
    picker::{Item, Picker},
    render::{Line, Surface},
    scroll::ScrollState,
    table::{Column, Table, TableModel, TableSession},
    text::TextView,
    theme::Theme,
    widget::{Event, Outcome, View},
};
use std::{ops::Range, time::Instant};

mod heap {
    use std::{
        alloc::{GlobalAlloc, Layout, System},
        sync::atomic::{AtomicUsize, Ordering::Relaxed},
        time::Instant,
    };

    struct Counting;
    #[global_allocator]
    static ALLOCATOR: Counting = Counting;
    static CALLS: AtomicUsize = AtomicUsize::new(0);
    static REQUESTED: AtomicUsize = AtomicUsize::new(0);
    static LIVE: AtomicUsize = AtomicUsize::new(0);
    static PEAK: AtomicUsize = AtomicUsize::new(0);

    fn record(ptr: *mut u8, size: usize, replaced: usize) -> *mut u8 {
        if !ptr.is_null() {
            CALLS.fetch_add(1, Relaxed);
            REQUESTED.fetch_add(size, Relaxed);
            if replaced != 0 {
                LIVE.fetch_sub(replaced, Relaxed);
            }
            let before = LIVE.fetch_add(size, Relaxed);
            PEAK.fetch_max(before.wrapping_add(size), Relaxed);
        }
        ptr
    }

    // SAFETY: Forward all pointers, layouts and sizes unchanged to System. Accounting
    // never allocates or unwinds. Failed reallocations leave the old block live.
    unsafe impl GlobalAlloc for Counting {
        unsafe fn alloc(&self, layout: Layout) -> *mut u8 {
            record(unsafe { System.alloc(layout) }, layout.size(), 0)
        }
        unsafe fn alloc_zeroed(&self, layout: Layout) -> *mut u8 {
            record(unsafe { System.alloc_zeroed(layout) }, layout.size(), 0)
        }
        unsafe fn realloc(&self, ptr: *mut u8, layout: Layout, size: usize) -> *mut u8 {
            let next = unsafe { System.realloc(ptr, layout, size) };
            record(next, size, layout.size())
        }
        unsafe fn dealloc(&self, ptr: *mut u8, layout: Layout) {
            LIVE.fetch_sub(layout.size(), Relaxed);
            unsafe { System.dealloc(ptr, layout) }
        }
    }

    pub fn live() -> usize {
        LIVE.load(Relaxed)
    }

    pub struct Sample {
        pub calls: usize,
        pub requested: usize,
        pub peak: usize,
        pub end: usize,
        pub micros: u128,
    }

    pub fn measure(run: impl FnOnce()) -> Sample {
        CALLS.store(0, Relaxed);
        REQUESTED.store(0, Relaxed);
        PEAK.store(live(), Relaxed);
        let start = Instant::now();
        run();
        Sample {
            micros: start.elapsed().as_micros(),
            calls: CALLS.load(Relaxed),
            requested: REQUESTED.load(Relaxed),
            peak: PEAK.load(Relaxed),
            end: live(),
        }
    }
}

const ROWS: usize = 10_000;
const MOVES: usize = 1_000;
const WINDOWS: usize = 10;
const WIDTH: u16 = 120;

fn session(ids: Range<usize>) -> TableSession<usize> {
    let table = Table::new(
        vec![
            Column::text("Name", |i: &usize| format!("Row {i:05}").into()).unsortable(),
            Column::value("Value", |i: &usize| i.to_string().into()).unsortable(),
        ],
        ids.clone().map(|i| (i, i)).collect(),
        None,
    )
    .unwrap();
    let items = ids
        .map(|i| Item::new(i, format!("Row {i:05}"), ""))
        .collect();
    TableSession::new(table, Picker::new(items).unwrap()).unwrap()
}

fn draw(terminal: &mut Surface, page: &mut TableSession<usize>, expected: usize) {
    let mut focus = None;
    terminal.draw(|frame| {
        focus = page.table.render(
            frame,
            frame.area(),
            &mut page.picker.rows,
            true,
            Theme::new(true),
        );
    });
    let item = page.picker.current().unwrap();
    assert_eq!(item.id, expected);
    let start = usize::from(focus.unwrap().y) * usize::from(WIDTH);
    let cells = &terminal.buffer().content()[start..start + item.label.len()];
    let painted = cells.iter().flat_map(|cell| cell.symbol().bytes());
    assert!(
        painted.eq(item.label.bytes()),
        "stale row for ID {expected}"
    );
}

fn window(terminal: &mut Surface, history: &mut History<TableSession<usize>>, n: usize) {
    for id in 1..=MOVES {
        let root = history.current_mut();
        let down = Event::Action(Action::Down, 1);
        assert_eq!(root.event(down, Instant::now()), Outcome::Handled);
        draw(terminal, root, id);
        if id % 100 != 0 {
            continue;
        }

        root.begin_filter();
        let query = Event::Paste("09999".into());
        assert_eq!(root.event(query, Instant::now()), Outcome::Handled);
        assert_eq!(root.picker.rows.ids(), [9_999]);
        assert_eq!(root.picker.rows.hidden_marks(), 1);
        draw(terminal, root, 9_999);

        let child = ROWS + n * MOVES + id;
        history.visit(session(child..child + 1));
        assert_eq!(history.entries().count(), 2);
        draw(terminal, history.current_mut(), child);
        assert!(history.back());
        let root = history.current_mut();
        assert_eq!(root.picker.query.value(), "09999");
        root.cancel_filter();
        assert_eq!(root.picker.query.value(), "");
        assert_eq!(root.picker.rows.ids().len(), ROWS);
        assert!(root.picker.rows.is_marked(&0));
        draw(terminal, root, id);
    }
    let root = history.current_mut();
    let first = Event::Action(Action::First, 1);
    assert_eq!(root.event(first, Instant::now()), Outcome::Handled);
    draw(terminal, root, 0);
}

fn isolate(terminal: &mut Surface, page: &mut TableSession<usize>) -> [heap::Sample; 3] {
    let movement = heap::measure(|| {
        for n in 0..MOVES {
            let action = if n % 2 == 0 { Action::Down } else { Action::Up };
            std::hint::black_box(page.event(Event::Action(action, 1), Instant::now()));
        }
    });
    let redraw = heap::measure(|| {
        for _ in 0..MOVES {
            draw(terminal, page, 0);
        }
    });
    terminal.draw(|_| {});
    let empty = heap::measure(|| {
        for _ in 0..MOVES {
            std::hint::black_box(terminal.draw(|_| {}));
        }
    });
    [movement, redraw, empty]
}

fn wrapped_text(count: usize) {
    let lines: Vec<_> = (0..count)
        .map(|n| Line::raw(format!("Record {n:05} · warning · a synthetic line with enough words to wrap when displayed in a log pane.")))
        .collect();
    let mut surface = Surface::new(80, 24);
    let mut scroll = ScrollState::default();
    let mut render = |scroll: &mut ScrollState| {
        surface.draw(|frame| {
            let area = frame.area();
            TextView::new(&lines, scroll).render(
                frame,
                View {
                    area,
                    outer: area,
                    focused: true,
                    bordered: false,
                    theme: Theme::new(true),
                },
            );
        });
    };
    render(&mut scroll);
    scroll.scroll(i32::MAX);
    render(&mut scroll);
    let warm = heap::live();
    let sample = heap::measure(|| {
        for _ in 0..MOVES {
            render(&mut scroll);
        }
    });
    drop(scroll);
    let state = sample.end - heap::live();
    println!(
        "case=wrap-end rows={count} operations={MOVES} calls={} requested_bytes={} state_bytes={state} growth_bytes={}",
        sample.calls,
        sample.requested,
        sample.end as i64 - warm as i64
    );
}

fn shared_table() {
    const VISITS: usize = 50;
    let before = heap::live();
    let model = TableModel::new(
        vec![Column::text("Record", |id: &usize| id.to_string().into()).unsortable()],
        (0..ROWS).map(|id| (Item::new(id, format!("Row {id}"), ""), id)),
    )
    .unwrap();
    let model_bytes = heap::live() - before;
    let mut views = Vec::with_capacity(VISITS);
    let mut positions = Vec::with_capacity(VISITS);
    let baseline = heap::live();
    for n in 0..VISITS {
        let mut view = model.widget();
        assert!(view.rows_mut().select(&(n * 100)));
        view.rows_mut().mark(n);
        view.rows_mut().viewport(24);
        views.push(view);
    }
    let active_bytes = heap::live() - baseline;
    for view in &mut views {
        positions.push(view.take_state().unwrap());
    }
    let inactive_bytes = heap::live() - baseline;
    for (n, (view, state)) in views.iter_mut().zip(&positions).enumerate() {
        view.restore_state(state).unwrap();
        assert_eq!(view.rows().current(), Some(&(n * 100)));
        assert!(view.rows().is_marked(&n));
        assert_eq!(
            view.rows_mut().viewport(24).start,
            (n * 100).saturating_sub(23)
        );
    }
    println!(
        "case=shared-table rows={ROWS} visits={VISITS} model_bytes={model_bytes} active_bytes={active_bytes} inactive_bytes={inactive_bytes}"
    );
}

fn main() {
    if !std::env::args().any(|a| a == "--bench") {
        return;
    }
    let before = heap::live();
    let mut terminal = Surface::new(WIDTH, 34);
    let mut history = History::new(session(0..ROWS));
    history.current_mut().picker.rows.mark(0);
    window(&mut terminal, &mut history, 0);
    let warm = heap::live();
    let samples: [_; WINDOWS] =
        std::array::from_fn(|i| heap::measure(|| window(&mut terminal, &mut history, i + 1)));
    let isolated = isolate(&mut terminal, history.current_mut());
    drop(history);
    drop(terminal);
    let after = heap::live();

    println!("rows={ROWS} viewport={WIDTH}x34 moves_per_window={MOVES} warmup_windows=1");
    println!("before_bytes={before} warm_bytes={warm}");
    for (i, s) in samples.iter().enumerate() {
        println!(
            "window={} calls={} requested_bytes={} peak_bytes={} live_bytes={} elapsed_us={}",
            i + 1,
            s.calls,
            s.requested,
            s.peak,
            s.end,
            s.micros
        );
    }
    println!("after_drop_bytes={after}");
    for (name, sample) in ["move", "draw", "empty"].into_iter().zip(isolated) {
        println!(
            "case={name} operations={MOVES} calls={} requested_bytes={}",
            sample.calls, sample.requested
        );
    }
    wrapped_text(100);
    wrapped_text(ROWS);
    shared_table();
}
