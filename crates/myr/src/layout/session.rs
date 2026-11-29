use super::{ApplicationDefinition, Configuration};
use crate::{
    Widget,
    actions::ActionCatalog,
    keys::Action,
    theme::{Theme, ThemePicker, ThemePickerResult, ThemeSelection, theme_action},
    widget::Event as WidgetEvent,
};
use crossterm::event::{Event, KeyEventKind};
use ratatui::Frame;
use std::{path::PathBuf, time::Instant};

/// Published configuration plus framework-owned UI state. Domain settings remain host-owned.
/// Connect through `Application::configuration`; route otherwise unhandled actions here.
pub struct ConfigSession {
    definition: ApplicationDefinition,
    path: Option<PathBuf>,
    configuration: Configuration,
    selection: ThemeSelection,
    picker: Option<ThemePicker>,
    update: Option<Configuration>,
}
impl ConfigSession {
    pub fn new(
        definition: ApplicationDefinition,
        configuration: Configuration,
        path: Option<PathBuf>,
        color: bool,
    ) -> Self {
        Self {
            selection: ThemeSelection {
                name: configuration.app().theme_name.value.clone(),
                theme: configuration.theme(color),
            },
            definition,
            path,
            configuration,
            picker: None,
            update: None,
        }
    }
    pub fn theme(&self) -> Theme {
        self.selection.theme
    }
    pub fn configuration(&self) -> &Configuration {
        &self.configuration
    }
    pub fn active(&self) -> bool {
        self.picker.is_some()
    }
    /// Include framework commands in the host's normal help/command composition.
    pub fn actions(&self, mut actions: ActionCatalog) -> ActionCatalog {
        actions.define(theme_action());
        actions
    }
    /// Publish an already validated configuration at the host's safe reload boundary.
    pub fn publish(&mut self, configuration: Configuration) {
        self.selection = ThemeSelection {
            name: configuration.app().theme_name.value.clone(),
            theme: configuration.theme(self.selection.theme.color),
        };
        self.configuration = configuration;
    }
    /// A framework save can include concurrent user edits; let the host apply custom settings too.
    pub fn take_update(&mut self) -> Option<Configuration> {
        self.update.take()
    }
    pub fn action(&mut self, action: Action) -> bool {
        if action != Action::Custom("theme") {
            return false;
        }
        if self.picker.is_none() {
            self.picker = Some(
                ThemePicker::new(
                    self.configuration.theme_choices(self.selection.theme.color),
                    self.selection.clone(),
                )
                .expect("Selected theme belongs to the validated configuration"),
            );
        }
        true
    }
    pub(crate) fn event(&mut self, event: &Event) -> bool {
        let Some(picker) = &mut self.picker else {
            return false;
        };
        let event = match event {
            Event::Key(key) if key.kind != KeyEventKind::Release => WidgetEvent::Key(*key),
            Event::Mouse(mouse) => WidgetEvent::Mouse(*mouse),
            Event::Paste(text) => WidgetEvent::Paste(text.clone()),
            _ => return true,
        };
        if let Some(result) = picker.event(event, Instant::now()).message() {
            if matches!(result, ThemePickerResult::Accept(_))
                && let Some(path) = &self.path
            {
                match self.definition.save_theme(path, &result.selection().name) {
                    Ok(reload) => {
                        self.configuration = reload.configuration.clone();
                        self.update = Some(reload.configuration);
                    }
                    Err(error) => {
                        picker.set_error(error.to_string());
                        return true;
                    }
                }
            }
            self.selection = result.selection().clone();
            if result.finished() {
                self.picker = None;
            }
        }
        true
    }
    pub(crate) fn draw(&mut self, frame: &mut Frame) {
        if let Some(picker) = &mut self.picker {
            picker.render_floating(frame, self.selection.theme);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        focus::{Kind, PaneId},
        layout::*,
        terminal::{self, Application},
    };
    use crossterm::event::{KeyCode, KeyEvent, KeyModifiers};
    use ratatui::{Terminal, backend::TestBackend};

    fn session(path: Option<PathBuf>) -> ConfigSession {
        let panes = PaneCatalog::new(vec![PaneSpec {
            name: "body".to_owned().into(),
            id: PaneId("body"),
            kind: Kind::Display,
            minimum: ratatui::layout::Size::new(1, 1),
            widget: WidgetSettings::default(),
            defaults: PanePatch::default(),
        }])
        .unwrap();
        let app = ApplicationDefinition::new(
            panes,
            vec![ScreenSpec::new(
                "home",
                LayoutSpec::new(GridSpec::rows(&[&["body"]])),
            )],
        );
        let config = app.resolve(&Overrides::default()).unwrap();
        ConfigSession::new(app, config, path, true)
    }
    fn key(code: KeyCode) -> Event {
        Event::Key(KeyEvent::new(code, KeyModifiers::NONE))
    }
    struct Host {
        session: ConfigSession,
        events: usize,
    }
    impl Application for Host {
        fn configuration(&mut self) -> Option<&mut ConfigSession> {
            Some(&mut self.session)
        }
        fn draw(&mut self, _: &mut Frame) {}
        fn event(&mut self, _: Event) -> bool {
            self.events += 1;
            true
        }
        fn finished(&self) -> bool {
            false
        }
    }
    #[test]
    fn runtime_previews_cancels_and_retains_session_only_acceptance() {
        let mut host = Host {
            session: session(None),
            events: 0,
        };
        let original = host.session.theme();
        assert!(
            host.session
                .actions(ActionCatalog::default())
                .commands()
                .unwrap()
                .entries()
                .iter()
                .any(|c| c.name == "theme")
        );
        assert!(!host.session.action(Action::Custom("application-action")));
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(&mut host, key(KeyCode::Char('G')));
        assert_eq!(host.session.selection.name, "paper");
        let mut terminal = Terminal::new(TestBackend::new(80, 24)).unwrap();
        terminal.draw(|f| terminal::draw(&mut host, f)).unwrap();
        assert_eq!(
            terminal.backend().buffer()[(0, 0)].bg,
            host.session.theme().base_style().bg.unwrap()
        );
        terminal::dispatch(&mut host, key(KeyCode::Esc));
        assert_eq!(host.session.theme(), original);
        assert_eq!(host.events, 0);
        host.session.action(Action::Custom("theme"));
        terminal::dispatch(&mut host, key(KeyCode::Char('G')));
        terminal::dispatch(&mut host, key(KeyCode::Enter));
        host.session.action(Action::Custom("theme"));
        assert_eq!(
            host.session.picker.as_ref().unwrap().selected(),
            Some("paper")
        );
    }
    #[test]
    fn acceptance_saves_latest_source_and_publishes_other_settings() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut state = session(Some(path.clone()));
        state.action(Action::Custom("theme"));
        state.event(&key(KeyCode::Char('G')));
        assert!(!path.exists());
        std::fs::write(&path, "// preserve\napp {interval: 42}\n").unwrap();
        state.event(&key(KeyCode::Enter));
        assert!(!state.active());
        let update = state.take_update().unwrap();
        assert_eq!(update.app().theme_name.value, "paper");
        let saved = std::fs::read_to_string(&path).unwrap();
        assert!(saved.contains("interval: 42"));
        assert!(saved.starts_with("// preserve"));
        assert_eq!(
            state
                .definition
                .validate_file(&path)
                .unwrap()
                .configuration
                .app()
                .theme_name
                .value,
            "paper"
        );
    }
    #[test]
    fn failed_save_keeps_picker_open_and_cancel_restores_original() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut state = session(Some(path.clone()));
        let original = state.theme();
        state.action(Action::Custom("theme"));
        state.event(&key(KeyCode::Char('G')));
        std::fs::write(&path, "app {").unwrap();
        state.event(&key(KeyCode::Enter));
        assert!(state.picker.as_ref().unwrap().error().is_some());
        assert!(state.take_update().is_none());
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "app {");
        state.event(&key(KeyCode::Esc));
        assert!(!state.active());
        assert_eq!(state.theme(), original);
    }
}
