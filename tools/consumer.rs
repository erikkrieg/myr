use myr::{pane::Pane, render::Surface, scroll::ScrollState, text::TextView, theme::Theme};

fn main() {
    let lines = ["Hello from Myr".into()];
    let mut scroll = ScrollState::default();
    let mut pane = Pane::new("Greeting").with_widget(TextView::new(&lines, &mut scroll));
    let mut surface = Surface::new(32, 5);
    surface.draw(|frame| pane.draw(frame, frame.area(), Theme::new(false)));
    assert!(surface.text().contains("Hello from Myr"));
}
