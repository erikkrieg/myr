//! Opt-in measurements on a preconstructed diagram, without terminal transport.
use super::irrigation::{self, Meter};
use myr::{
    Widget,
    flow::Flow,
    keys::Action,
    ratatui::{Terminal, backend::TestBackend, layout::Rect},
    theme::{BuiltinTheme, Theme},
    widget::{Event, Outcome, View},
};
use serde_json::{Value, json};
use std::{error::Error, hint::black_box, time::Instant};

fn draw(
    terminal: &mut Terminal<TestBackend>,
    flow: &mut Flow<Meter>,
) -> Result<(), Box<dyn Error>> {
    terminal.draw(|frame| {
        let area = frame.area();
        flow.render(
            frame,
            View {
                area,
                outer: area,
                theme: Theme::builtin(BuiltinTheme::Slate, true),
                focused: true,
                bordered: false,
            },
        );
    })?;
    black_box(terminal.backend().buffer());
    Ok(())
}

fn sample(aligned: bool) -> Result<Value, Box<dyn Error>> {
    let mut flow = irrigation::expanded(aligned)?;
    let mut terminal = Terminal::new(TestBackend::new(120, 34))?;
    let start = Instant::now();
    draw(&mut terminal, &mut flow)?;
    let first = start.elapsed();
    for _ in 0..5 {
        draw(&mut terminal, &mut flow)?;
    }
    let start = Instant::now();
    draw(&mut terminal, &mut flow)?;
    let warm = start.elapsed();

    let start = Instant::now();
    let event = flow.event(Event::Action(Action::Down, 1), start);
    draw(&mut terminal, &mut flow)?;
    let focus = start.elapsed();
    assert_eq!(event, Outcome::Handled);
    assert_eq!(flow.selected(), Some(&Meter::Plot(2)));
    assert_eq!(flow.copy_text().as_deref(), Some("Plot 2\t0.008 L/s"));

    let start = Instant::now();
    terminal.backend_mut().resize(80, 24);
    terminal.resize(Rect::new(0, 0, 80, 24))?;
    draw(&mut terminal, &mut flow)?;
    let resize = start.elapsed();
    assert_eq!(flow.copy_regions().unwrap().len(), 1);

    flow.set_expanded(&Meter::Orchard, false);
    assert_eq!(flow.selected(), Some(&Meter::Orchard));
    terminal.backend_mut().resize(120, 34);
    terminal.resize(Rect::new(0, 0, 120, 34))?;
    draw(&mut terminal, &mut flow)?;
    let start = Instant::now();
    draw(&mut terminal, &mut flow)?;
    let collapsed = start.elapsed();
    Ok(json!({
        "first": first.as_nanos(),
        "warm": warm.as_nanos(),
        "move_and_draw": focus.as_nanos(),
        "resize_and_draw": resize.as_nanos(),
        "collapsed": collapsed.as_nanos(),
    }))
}

pub(super) fn run() -> Result<(), Box<dyn Error>> {
    let mut adjacent = Vec::new();
    let mut aligned = Vec::new();
    for _ in 0..21 {
        adjacent.push(sample(false)?);
        aligned.push(sample(true)?);
    }
    let measurements = json!({
        "arch": std::env::consts::ARCH,
        "os": std::env::consts::OS,
        "debug_assertions": cfg!(debug_assertions),
        "adjacent_ns": adjacent,
        "aligned_ns": aligned,
    });
    println!("{measurements}");
    Ok(())
}
