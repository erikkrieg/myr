use myr::{
    Widget,
    crossterm::event::{Event, KeyCode, KeyEventKind},
    focus::{Kind, PaneId},
    layout::{self, Overrides, PaneCatalog, PanePatch, PaneSpec, WidgetSettings},
    pane::Presentation,
    ratatui::{Frame, layout::Size, widgets::Paragraph},
    terminal::{self, Application},
    theme::{Role, Theme},
    widget::View,
};

const GREETING: PaneId = PaneId("greeting");
struct Greeting(String);
impl Widget for Greeting {
    type Settings = ();
    type Message = std::convert::Infallible;
    fn render(&mut self, frame: &mut Frame, view: View) {
        frame.render_widget(
            Paragraph::new(view.theme.line(&self.0, Role::Text)),
            view.area,
        );
    }
    fn configure(&mut self, _: &()) {}
}
struct App {
    layout: layout::Layout,
    settings: layout::PaneSettings,
    greeting: Greeting,
    finished: bool,
}
impl App {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let catalog = PaneCatalog::new(vec![PaneSpec {
            name: "greeting".to_owned().into(),
            id: GREETING,
            kind: Kind::Display,
            minimum: Size::new(20, 5),
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        }])?;
        let config = layout::parse("app.myr", include_str!("app.myr"))?
            .application(&catalog)?
            .resolve(&Overrides::default())?;
        let screen = config.screen("home").ok_or("Missing home screen")?;
        Ok(Self {
            layout: screen.layout().clone(),
            settings: screen
                .pane(GREETING)
                .ok_or("Missing greeting pane")?
                .clone(),
            greeting: Greeting("Hello from Myr".into()),
            finished: false,
        })
    }
}
impl Application for App {
    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let theme = Theme::new(true);
        let targets = match self.layout.select(area.as_size()).targets(area) {
            Ok(targets) => targets,
            Err(_) => {
                frame.render_widget(Paragraph::new("Resize to at least 20 × 5"), area);
                return;
            }
        };
        for target in targets {
            Presentation {
                area: target.area,
                screen: area,
                focused: true,
                active: true,
                theme,
            }
            .pane(&self.settings)
            .with_widget(&mut self.greeting)
            .draw(frame, target.area, theme);
        }
    }
    fn event(&mut self, event: Event) -> bool {
        if let Event::Key(key) = event
            && key.kind == KeyEventKind::Press
            && matches!(key.code, KeyCode::Char('q') | KeyCode::Esc)
        {
            self.finished = true;
        }
        false
    }
    fn finished(&self) -> bool {
        self.finished
    }
}
fn main() -> Result<(), Box<dyn std::error::Error>> {
    terminal::run(&mut App::new()?)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::ratatui::{Terminal, backend::TestBackend};
    #[test]
    fn public_api_starter_draws_configured_pane_and_handles_small_terminals() {
        let mut app = App::new().unwrap();
        for (width, text) in [(40, "Hello from Myr"), (10, "Resize")] {
            let mut terminal = Terminal::new(TestBackend::new(width, 8)).unwrap();
            terminal.draw(|frame| app.draw(frame)).unwrap();
            let output: String = terminal
                .backend()
                .buffer()
                .content
                .iter()
                .map(|c| c.symbol())
                .collect();
            assert!(output.contains(text), "{output}");
        }
        app.event(Event::Key(KeyCode::Esc.into()));
        assert!(app.finished());
    }
}
