use myr::{
    crossterm::event::KeyCode,
    keys::Action,
    kitty::{Image, Mode},
    ratatui::{
        Frame,
        layout::{Constraint, Layout},
        widgets::Paragraph,
    },
    terminal::Program,
    theme::Role,
    widget::Event,
};
use std::{io, time::Instant};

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
            frame.render_widget(Paragraph::new(name), *area);
            if self.mode == Mode::Graphics {
                let swatch = Image::rgb(1, 1, rgb.to_vec()).unwrap();
                frame.render_widget(&swatch, *area);
            }
        }

        let hint = match self.mode {
            Mode::Text => theme.hint_line(&[("v", "graphics"), ("q", "quit")]),
            Mode::Graphics => theme.hint_line(&[("v", "text"), ("q", "quit")]),
            Mode::Unavailable => theme.hint_line(&[("q", "quit")]),
        };
        frame.render_widget(Paragraph::new(hint), footer);
    }

    fn update(&mut self, event: Event, _: Instant) -> Option<Action> {
        if let Event::Key(key) = event
            && key.code == KeyCode::Char('v')
            && key.modifiers.is_empty()
        {
            self.mode.toggle();
        }
        None
    }
}

fn main() -> io::Result<()> {
    Swatches {
        mode: Mode::detect(),
    }
    .run()
}
