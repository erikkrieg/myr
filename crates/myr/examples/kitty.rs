use myr::{
    kitty::{Image, Mode},
    layout::GraphicsPreference,
    ratatui::{
        Frame,
        layout::{Constraint, Layout},
        widgets::Paragraph,
    },
    terminal::Program,
    theme::Role,
};
use std::io;

struct Swatches {
    mode: Mode,
}

impl Program for Swatches {
    fn draw(&mut self, frame: &mut Frame) {
        let theme = self.theme();
        let [title, colors, footer] = Layout::vertical([
            Constraint::Length(2),
            Constraint::Length(4),
            Constraint::Length(1),
        ])
        .areas(frame.area());
        let heading = if self.mode == Mode::Graphics {
            "Signal colors · Kitty"
        } else {
            "Signal colors · Text"
        };
        frame.render_widget(Paragraph::new(theme.line(heading, Role::Strong)), title);

        let areas = Layout::horizontal([Constraint::Ratio(1, 3); 3]).split(colors);
        for (area, (name, rgb)) in areas.iter().zip([
            ("Coral", [244, 106, 104]),
            ("Amber", [247, 192, 86]),
            ("Jade", [48, 193, 157]),
        ]) {
            frame.render_widget(Paragraph::new(name), *area);
            if self.mode == Mode::Graphics {
                let swatch = Image::rgb(1, 1, rgb.to_vec()).unwrap();
                frame.render_widget(&swatch, *area);
            }
        }

        frame.render_widget(Paragraph::new(theme.hint_line(&[("q", "quit")])), footer);
    }
}

fn main() -> io::Result<()> {
    Swatches {
        mode: Mode::detect().with_preference(GraphicsPreference::Kitty),
    }
    .run()
}
