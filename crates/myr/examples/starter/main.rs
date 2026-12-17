use myr::{
    Widget,
    button::Button,
    focus::{Kind, Mode, PaneId},
    form::{Field, Form, FormSession},
    keys::Action,
    layout::{self, Overrides, PaneCatalog, PaneSpec, ResolvedScreen},
    pane::{Footer, Presentation},
    ratatui::{Frame, layout::Size, widgets::Paragraph},
    terminal::Program,
    theme::{Role, Theme},
    widget::Event,
};
use std::{error::Error, time::Instant};

const PROFILE: PaneId = PaneId("profile");
const NAME: PaneId = PaneId("name");
const TEAM: PaneId = PaneId("team");
const APPLY: PaneId = PaneId("apply");

struct App {
    theme: Theme,
    screen: ResolvedScreen,
    form: FormSession,
    saved: String,
}

impl App {
    fn definition() -> Result<layout::ApplicationDefinition, Box<dyn Error>> {
        let catalog = PaneCatalog::new(vec![PaneSpec {
            name: "profile".to_owned().into(),
            id: PROFILE,
            kind: Kind::Display,
            minimum: Size::new(28, 12),
            widget: Default::default(),
            defaults: Default::default(),
        }])?;
        Ok(layout::parse("app.myr", include_str!("app.myr"))?.application(&catalog)?)
    }

    fn catalog() -> Result<layout::catalog::Catalog, Box<dyn Error>> {
        let definition = Self::definition()?;
        let profile = definition
            .panes
            .by_id(PROFILE)
            .ok_or("Missing profile pane")?;
        let mut catalog = definition.tooling_catalog("Myr starter")?;
        let pane = catalog
            .panes
            .iter_mut()
            .find(|pane| pane.definition.name.value == profile.name.value)
            .ok_or("Missing profile metadata")?;
        pane.description = "A modal profile form with application-owned saved values".into();
        Ok(catalog)
    }

    fn new() -> Result<Self, Box<dyn Error>> {
        let config = Self::definition()?.resolve(&Overrides::default())?;
        let form = Form::new(vec![
            Field::new(NAME, "name", "Ada"),
            Field::new(TEAM, "team", "platform"),
        ])?
        .with_submit(Button::new(APPLY, "apply", 'a')?)?;
        Ok(Self {
            theme: config.theme(std::env::var_os("NO_COLOR").is_none()),
            screen: config.screen("home").ok_or("Missing home screen")?.clone(),
            form: FormSession::new(form, APPLY, 'a')?,
            saved: "Saved: Ada · platform".into(),
        })
    }
}

impl Program for App {
    fn theme(&self) -> Theme {
        self.theme
    }

    fn draw(&mut self, frame: &mut Frame) {
        let area = frame.area();
        let theme = self.theme;
        let Ok(targets) = self.screen.layout().select(area.as_size()).targets(area) else {
            frame.render_widget(Paragraph::new("Resize to at least 28 × 12"), area);
            return;
        };
        for target in targets {
            Presentation {
                area: target.area,
                screen: area,
                focused: true,
                active: true,
                theme,
            }
            .pane(self.screen.pane(target.id).unwrap())
            .title_right(theme.line(self.form.mode().label(), Role::Muted))
            .footer(Footer::new(self.saved.as_str()))
            .with_widget(&mut self.form)
            .draw(frame, target.area, theme);
        }
    }

    fn mode(&self) -> Mode {
        self.form.mode()
    }

    fn update(&mut self, event: Event, now: Instant) -> Option<Action> {
        let action = self.form.event(event, now).message()?;
        if matches!(
            action,
            Action::Custom("submit") | Action::Save | Action::SaveClose
        ) {
            self.saved = format!(
                "Saved: {} · {}",
                self.form.form.value(NAME).unwrap(),
                self.form.form.value(TEAM).unwrap()
            );
            self.form.form.mark_saved();
        }
        Some(action)
    }
}

fn main() -> Result<(), Box<dyn Error>> {
    let mut args = std::env::args().skip(1);
    if let Some(flag) = args.next() {
        if flag != "--export-catalog" {
            return Err("Expected --export-catalog PATH".into());
        }
        let path = args.next().ok_or("Expected catalog path")?;
        if args.next().is_some() {
            return Err("Unexpected argument".into());
        }
        std::fs::write(path, App::catalog()?.to_json()?)?;
        return Ok(());
    }
    App::new()?.run()?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::crossterm::event::KeyCode;
    use myr::ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn quit_commands_do_not_save_and_write_quit_saves_before_closing() {
        let key =
            |app: &mut App, code: KeyCode| app.update(Event::Key(code.into()), Instant::now());
        for command in [":q", ":quit", ":qui", ":wq"] {
            let mut app = App::new().unwrap();
            app.form.form.set_value(TEAM, "quality").unwrap();
            for c in command.chars() {
                assert_eq!(key(&mut app, KeyCode::Char(c)), None);
            }
            if command == ":qui" {
                assert_eq!(key(&mut app, KeyCode::Enter), None);
                assert_eq!(app.mode(), Mode::Command);
                assert_eq!(key(&mut app, KeyCode::Tab), None);
            }
            let request = key(&mut app, KeyCode::Enter);
            if command == ":wq" {
                assert_eq!(request, Some(Action::SaveClose));
                assert_eq!(app.saved, "Saved: Ada · quality");
                assert!(!app.form.is_dirty());
            } else {
                assert_eq!(request, Some(Action::QUIT));
                assert_eq!(app.saved, "Saved: Ada · platform");
                assert!(app.form.is_dirty());
            }
        }
    }

    #[test]
    fn starter_describes_only_the_profile_pane() {
        let catalog = App::catalog().unwrap();
        assert_eq!(
            catalog.pane("profile").unwrap().description,
            "A modal profile form with application-owned saved values"
        );
        assert!(catalog.pane("panes").unwrap().description.is_empty());
        assert!(catalog.pane("themes").unwrap().description.is_empty());
    }

    #[test]
    fn starter_draws_the_configured_form_and_handles_small_terminals() {
        let mut app = App::new().unwrap();
        for (width, text) in [(60, "Saved: Ada · platform"), (10, "Resize")] {
            let mut terminal = Terminal::new(TestBackend::new(width, 16)).unwrap();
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
    }
}
