use myr::{
    focus::{Kind, PaneId},
    layout::{self, PaneCatalog, PanePatch, PaneSpec, WidgetSettings},
    ratatui::{Terminal, backend::TestBackend, layout::Size},
    selection::Rows,
    table::{Column, Direction, Table},
    theme::{Role, Theme},
};
use std::{hint::black_box, time::Instant};
fn samples(mut operation: impl FnMut()) -> serde_json::Value {
    for _ in 0..5 {
        operation();
    }
    let mut elapsed = Vec::new();
    for _ in 0..21 {
        let start = Instant::now();
        for _ in 0..10 {
            operation();
        }
        elapsed.push(start.elapsed().as_secs_f64() * 1000.0 / 10.0);
    }
    elapsed.sort_by(f64::total_cmp);
    serde_json::json!({"median_ms":elapsed[10],"p95_ms":elapsed[19],"samples":21,"operations_per_sample":10})
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    let text = format!(
        "pane records {{custom:{{values:[{}]}}}}\n{}",
        (0..64).map(|i| i.to_string()).collect::<Vec<_>>().join(","),
        (0..32)
            .map(|i| format!("screen view{i} {{title:'View {i}'}} [records] cols < 80 [records]\n"))
            .collect::<String>()
    );
    let catalog = PaneCatalog::new(vec![PaneSpec {
        name: "records".to_owned().into(),
        id: PaneId("records"),
        kind: Kind::Rows,
        minimum: Size::new(20, 5),
        widget: WidgetSettings::new(layout::Options::default(), |values| Ok(values.clone())),
        defaults: PanePatch::default(),
    }])?;
    let app = layout::parse("measure.myr", &text)?.application(&catalog)?;
    let document = layout::parse("measure.myr", &text)?;
    let parse = samples(|| {
        black_box(layout::parse("measure.myr", black_box(&text)).unwrap());
    });
    let resolve = samples(|| {
        black_box(app.resolve(black_box(&document.overrides)).unwrap());
    });
    let theme = Theme::new(true);
    let table = Table::new(
        vec![
            Column::text("Name", |r: &usize| {
                theme.line(format!("Synthetic {r:05}"), Role::Text)
            })
            .sort_by(|r| *r)
            .default_sort(Direction::Ascending),
            Column::value("Value", |r: &usize| theme.line(r.to_string(), Role::Text))
                .sort_by(|r| *r),
        ],
        (0..10_000).map(|r| (r, r)).collect(),
        None,
    )?;
    let mut rows = Rows::new((0..10_000).collect())?;
    let mut terminal = Terminal::new(TestBackend::new(120, 34))?;
    let render = samples(|| {
        terminal
            .draw(|frame| {
                table.render(frame, frame.area(), &mut rows, true, theme);
            })
            .unwrap();
    });
    println!(
        "{}",
        serde_json::to_string_pretty(
            &serde_json::json!({"profile":if cfg!(debug_assertions){"debug"}else{"release"},"source_bytes":text.len(),"screens":32,"table_rows":10_000,"viewport":[120,34],"parse":parse,"resolve":resolve,"render":render})
        )?
    );
    Ok(())
}
