use myr::{
    graphics::{Graphic, Image},
    ratatui::{
        Frame,
        layout::{Constraint, Layout},
        widgets::Paragraph,
    },
    terminal::Program,
    theme::Role,
};
use std::io;

struct Swatches;

impl Program for Swatches {
    fn draw(&mut self, frame: &mut Frame) {
        let theme = self.theme();
        let [title, colors, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(4),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        frame.render_widget(
            Paragraph::new(theme.line("Signal colors", Role::Strong)),
            title,
        );

        let areas = Layout::horizontal([Constraint::Ratio(1, 3); 3]).split(colors);
        for (area, (name, rgb)) in areas.iter().zip([
            ("Coral", [244, 106, 104]),
            ("Amber", [247, 192, 86]),
            ("Jade", [48, 193, 157]),
        ]) {
            let swatch =
                Graphic::new(Paragraph::new(name)).image(|| Image::from_fn(1, 1, |_, _| rgb));
            frame.render_widget(swatch, *area);
        }

        frame.render_widget(Paragraph::new(theme.hint_line(&[("q", "quit")])), footer);
    }
}

fn main() -> io::Result<()> {
    Swatches.run()
}
