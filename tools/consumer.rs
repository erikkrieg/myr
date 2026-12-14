use myr::{
    pane::Pane,
    ratatui::{Terminal, backend::TestBackend},
    scroll::ScrollState,
    text::TextView,
    theme::Theme,
};

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let lines = ["Hello from Myr".into()];
    let mut scroll = ScrollState::default();
    let mut pane = Pane::new("Greeting").with_widget(TextView::new(&lines, &mut scroll));
    let mut terminal = Terminal::new(TestBackend::new(32, 5))?;
    terminal.draw(|frame| pane.draw(frame, frame.area(), Theme::new(false)))?;
    let screen: String = terminal
        .backend()
        .buffer()
        .content()
        .iter()
        .map(|cell| cell.symbol())
        .collect();
    assert!(screen.contains("Hello from Myr"));
    Ok(())
}
