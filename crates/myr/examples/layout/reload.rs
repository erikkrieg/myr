use super::*;
use myr::table::TableSettings;

pub struct LiveConfig {
    pub watcher: ConfigWatcher,
    pub application: ApplicationDefinition,
    pub path: std::path::PathBuf,
    pub editor: ConfigEditor,
    pending: Option<Configuration>,
}
impl LiveConfig {
    pub fn refresh_after_theme_save(&mut self) {
        self.pending = None;
        self.watcher.request_reload();
    }
    pub fn new(
        watcher: ConfigWatcher,
        application: ApplicationDefinition,
        path: std::path::PathBuf,
    ) -> Self {
        let editor = ConfigEditor::with_recovery(path.with_extension("myr-draft"));
        Self {
            watcher,
            application,
            path,
            editor,
            pending: None,
        }
    }
}
impl App {
    pub fn edit_config(&mut self, command: &str) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        if command == "discardConfig" {
            self.editor_error = reload.editor.discard().err();
            return;
        }
        if reload.editor.active() {
            self.editor_error = Some(Error::new(
                &Source::rust(reload.path.display().to_string()),
                "An external editor is already open",
            ));
            return;
        }
        let page = &self.router.current().state;
        let Some(pane) = reload
            .application
            .panes
            .by_id(page.active_focus().context().pane)
        else {
            return;
        };
        let Some(scope) = EditScope::from_command(command, page.layout.name(), &pane.name.value)
        else {
            return;
        };
        let result = myr::editor::environment()
            .map_err(|e| {
                Error::new(
                    &Source::rust(reload.path.display().to_string()),
                    e.to_string(),
                )
            })
            .and_then(|editor| {
                reload.editor.open(
                    &reload.application,
                    &reload.path,
                    scope,
                    Some(page.layout.name()),
                    &editor,
                )
            });
        match result {
            Ok(()) => self.editor_error = None,
            Err(error) => self.editor_error = Some(error),
        }
    }
    pub fn config_editor_finished(&mut self, result: io::Result<std::process::ExitStatus>) {
        let Some(reload) = &mut self.reload else {
            return;
        };
        self.editor_error = reload.editor.finish(&reload.application, result).err();
        reload.watcher.request_reload();
    }

    pub fn tick_reload(&mut self) -> bool {
        let Some(reload) = &mut self.reload else {
            return false;
        };
        let mut changed = false;
        if let Some(result) = reload.editor.poll(&reload.application) {
            changed = true;
            match result {
                Ok(saved) => {
                    self.editor_error = None;
                    if saved {
                        reload.watcher.request_reload();
                    }
                }
                Err(error) => self.editor_error = Some(error),
            }
        }
        if let Some(update) = reload.watcher.take_update() {
            changed = true;
            match update {
                Ok(update) => reload.pending = Some(update.configuration),
                Err(error) => {
                    reload.pending = None;
                    self.config_error = Some(error);
                }
            }
        }
        if !self
            .router
            .current()
            .state
            .active_focus()
            .context()
            .mode
            .is_text()
            && self.filter.is_none()
            && self.overlay.is_none()
            && let Some(config) = reload.pending.take()
        {
            self.config_error = self.apply_config(config).err();
            self.keys.reset();
            changed = true;
        }
        let diagnostics = self.diagnostics();
        if let Some(Overlay::Diagnostics(view)) = &mut self.overlay {
            changed |= view.update(diagnostics, None);
        }
        changed
    }
    fn apply_config(&mut self, config: Configuration) -> Result<(), Error> {
        let theme = config.theme(self.theme.color);
        // Prepare every visit together; removed screens keep their layout but receive the new palette.
        let prepared: Result<Vec<_>, Error> = self
            .router
            .history()
            .map(|visit| {
                let screen = config
                    .screen(&visit.screen.route().0)
                    .unwrap_or(&visit.screen.state.layout);
                let page = &visit.screen.state;
                let error = |message: &str| Error {
                    source: screen.layout_source().clone(),
                    message: message.into(),
                    related: vec![],
                };
                let mut focus = page.focus.clone();
                focus
                    .replace_targets(screen.layout().panes())
                    .map_err(error)?;
                let settings = screen.pane(TABLE).unwrap();
                let table = table(theme)
                    .with_layout(settings.widget.get::<TableSettings>().unwrap())
                    .map_err(error)?;
                let old = page.layout.pane(TABLE).unwrap();
                let mut rows = page.picker.rows.clone();
                if old.widget.get::<TableSettings>().unwrap().sort_column.value
                    != settings
                        .widget
                        .get::<TableSettings>()
                        .unwrap()
                        .sort_column
                        .value
                    || old
                        .widget
                        .get::<TableSettings>()
                        .unwrap()
                        .sort_direction
                        .value
                        != settings
                            .widget
                            .get::<TableSettings>()
                            .unwrap()
                            .sort_direction
                            .value
                    || old
                        .widget
                        .get::<TableSettings>()
                        .unwrap()
                        .sort_enabled
                        .value
                        != settings
                            .widget
                            .get::<TableSettings>()
                            .unwrap()
                            .sort_enabled
                            .value
                {
                    table.sort(&mut rows, None).map_err(error)?;
                }
                Ok((visit.id, screen.clone(), table, focus, rows))
            })
            .collect();
        for (id, layout, table, focus, rows) in prepared? {
            let page = &mut self.router.screen_mut(id).unwrap().state;
            page.layout = layout;
            page.table = table;
            page.focus = focus;
            page.picker.rows = rows;
        }
        self.theme = theme;
        self.theme_name = config.app().theme_name.value.clone();
        self.config = config;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use myr::ratatui::{Terminal, backend::TestBackend, layout::Size};
    fn config(source: &str) -> Configuration {
        let (panes, screens) = definitions();
        ApplicationDefinition::new(panes, screens)
            .with_app_settings(options::app_settings())
            .resolve(&parse("user.myr", source).unwrap().overrides)
            .unwrap()
    }
    fn draw(app: &mut App) {
        Terminal::new(TestBackend::new(120, 34))
            .unwrap()
            .draw(|frame| app.draw(frame))
            .unwrap();
    }

    #[test]
    fn theme_reload_keeps_visit_selection_filter_and_draft() {
        let mut app = App::new(config("app {theme:'slate'}")).unwrap();
        let visit = app.router.current_id();
        let page = &mut app.router.current_mut().state;
        page.picker.query = TextInput::new("Sample");
        page.picker.refresh();
        page.picker.rows.select(&65);
        page.note = myr::input::TextArea::new("Retained draft");
        app.apply_config(config("app {theme:'paper'}")).unwrap();
        assert_eq!(
            app.theme.palette(),
            myr::theme::BuiltinTheme::Paper.palette()
        );
        assert_eq!(app.router.current_id(), visit);
        let page = &app.router.current().state;
        assert_eq!(page.picker.rows.current(), Some(&65));
        assert_eq!(page.picker.query.value(), "Sample");
        assert_eq!(page.note.value(), "Retained draft");
        draw(&mut app);
    }

    #[test]
    fn floating_reload_keeps_drafts_and_focus_across_placement_and_membership_changes() {
        let mut app = App::new(config("app {startScreen:'Floating'}")).unwrap();
        draw(&mut app);
        let visit = app.router.current_id();
        let page = &mut app.router.current_mut().state;
        page.picker.query = TextInput::new("Sample");
        page.picker.refresh();
        page.picker.rows.select(&65);
        page.picker.rows.mark(42);
        page.note = myr::input::TextArea::new("Retained draft");
        assert!(page.access.open(
            NOTES,
            page.layout.layout(),
            Size::new(120, 34),
            &mut page.focus
        ));
        app.apply_config(config("screen Floating {floating:[]} [notes table]"))
            .unwrap();
        draw(&mut app);
        let page = &mut app.router.current_mut().state;
        assert_eq!(page.access.floating(), Some(NOTES));
        assert!(!page.focus.clone().focus_visible(NOTES));
        page.access.close(&mut page.focus);
        draw(&mut app);
        let page = &app.router.current().state;
        assert!(page.focus.is_focused(TABLE));
        assert!(page.focus.clone().focus_visible(NOTES));
        assert_eq!(page.note.value(), "Retained draft");
        app.apply_config(config("")).unwrap();
        draw(&mut app);
        let page = &mut app.router.current_mut().state;
        assert!(!page.focus.clone().focus_visible(NOTES));
        assert!(page.access.open(
            NOTES,
            page.layout.layout(),
            Size::new(120, 34),
            &mut page.focus
        ));
        app.apply_config(config("screen Floating {floating:[]} [summary]"))
            .unwrap();
        draw(&mut app);
        let page = &mut app.router.current_mut().state;
        assert_eq!(page.access.floating(), Some(NOTES));
        assert_eq!(page.note.value(), "Retained draft");
        page.access.close(&mut page.focus);
        assert!(page.focus.is_focused(SUMMARY));
        assert!(!page.access.open(
            NOTES,
            page.layout.layout(),
            Size::new(120, 34),
            &mut page.focus
        ));
        assert_eq!(page.picker.rows.current(), Some(&65));
        assert!(page.picker.rows.is_marked(&42));
        assert_eq!(page.picker.query.value(), "Sample");
        assert_eq!(app.router.current_id(), visit);
        assert_eq!(app.router.history().count(), 1);
    }
    #[test]
    fn floating_reload_defers_insert_mode_but_applies_without_closing_normal_mode_float() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("user.myr");
        std::fs::write(&path, "app {startScreen:'Floating'}").unwrap();
        let options = options::Options::parse([
            "--no-watch".into(),
            "--user-config".into(),
            path.display().to_string(),
        ])
        .unwrap();
        let mut app = options.app().unwrap();
        draw(&mut app);
        let page = &mut app.router.current_mut().state;
        page.access.open(
            NOTES,
            page.layout.layout(),
            Size::new(120, 34),
            &mut page.focus,
        );
        page.active_focus_mut().set_mode(Mode::Insert);
        std::fs::write(&path, "screen Floating {title:'Updated'}").unwrap();
        app.reload.as_ref().unwrap().watcher.request_reload();
        let until = Instant::now() + std::time::Duration::from_secs(3);
        while !app
            .reload
            .as_ref()
            .unwrap()
            .pending
            .as_ref()
            .is_some_and(|c| c.screen("Floating").unwrap().title().value == "Updated")
        {
            app.tick_reload();
            assert!(Instant::now() < until, "Reload did not arrive");
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        app.tick_reload();
        assert_eq!(app.router.current().state.layout.title().value, "Floating");
        app.router
            .current_mut()
            .state
            .active_focus_mut()
            .set_mode(Mode::Normal);
        app.tick_reload();
        assert_eq!(app.router.current().state.layout.title().value, "Updated");
        assert_eq!(app.router.current().state.access.floating(), Some(NOTES));
        draw(&mut app);
    }
    #[test]
    fn reload_preserves_filters_marks_scroll_focus_and_removed_visits() {
        let mut app = App::new(config("screen Custom [table notes]")).unwrap();
        let overview = app.router.current_id();
        let page = &mut app.router.current_mut().state;
        page.picker.query = TextInput::new("Sample");
        page.picker.refresh();
        page.picker.rows.select(&65);
        page.picker.rows.mark(42);
        page.picker.rows.viewport(8);
        let scroll = page.picker.rows.scroll_metrics().offset;
        page.focus.focus(NOTES);
        app.apply_config(config("screen Overview {title:'Renamed'} [notes table]"))
            .unwrap();
        let page = &app.router.current().state;
        assert_eq!(page.layout.title().value, "Renamed");
        assert!(page.focus.is_focused(NOTES));
        assert_eq!(page.picker.query.value(), "Sample");
        assert_eq!(page.picker.rows.current(), Some(&65));
        assert!(page.picker.rows.is_marked(&42));
        assert_eq!(page.picker.rows.scroll_metrics().offset, scroll);
        app.apply_config(config("screen Overview [summary]"))
            .unwrap();
        assert!(app.router.current().state.focus.is_focused(SUMMARY));
        app.apply_config(config("screen Custom [table notes]"))
            .unwrap();
        assert_eq!(app.router.current().state.picker.rows.current(), Some(&65));
        app.router
            .goto(PageRoute("Custom".into()), &Catalog(&app.config, app.theme))
            .unwrap();
        let custom = app.router.current_id();
        app.router.current_mut().state.picker.rows.select(&9);
        app.apply_config(config("pane table {title:'Live table', columns:['Value','Name'],sort:{column:'Value',direction:'ascending'}}")).unwrap();
        assert_eq!(app.router.history().count(), 2);
        assert!(app.config.screen("Custom").is_none());
        assert_eq!(app.router.current().state.layout.name(), "Custom");
        draw(&mut app);
        app.action(Action::Help);
        draw(&mut app);
        app.overlay = None;
        assert!(app.router.jump(overview));
        assert_eq!(
            app.router
                .current()
                .state
                .layout
                .pane(TABLE)
                .unwrap()
                .title
                .value,
            "Live table"
        );
        assert_eq!(
            app.router.current().state.picker.rows.ids().first(),
            Some(&99)
        );
        assert_eq!(app.router.current().state.picker.rows.current(), Some(&65));
        assert!(app.router.jump(custom));
        assert_eq!(app.router.current().state.picker.rows.current(), Some(&9));
        app.apply_config(config("screen Custom {title:'Restored'} [notes table]"))
            .unwrap();
        assert_eq!(app.router.current().state.layout.title().value, "Restored");
        assert_eq!(app.router.current().state.picker.rows.current(), Some(&9));
    }
    #[test]
    fn active_filter_defers_layout_changes_and_invalid_updates_keep_the_last_good_config() {
        use std::time::Duration;
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("user.myr");
        std::fs::write(&path, "").unwrap();
        let options = options::Options::parse([
            "--no-watch".into(),
            "--user-config".into(),
            path.display().to_string(),
        ])
        .unwrap();
        let mut app = options.app().unwrap();
        let wait = |app: &mut App, predicate: fn(&App) -> bool| {
            let until = Instant::now() + Duration::from_secs(3);
            while !predicate(app) {
                app.tick_reload();
                assert!(Instant::now() < until, "Reload did not arrive");
                std::thread::sleep(Duration::from_millis(10));
            }
        };
        app.action(Action::Filter);
        std::fs::write(&path, "screen Overview {title:'Changed'} [summary]").unwrap();
        app.reload.as_ref().unwrap().watcher.request_reload();
        wait(&mut app, |a| {
            a.reload
                .as_ref()
                .unwrap()
                .pending
                .as_ref()
                .is_some_and(|c| c.screen("Overview").unwrap().title().value == "Changed")
        });
        assert_eq!(app.router.current().state.layout.title().value, "Overview");
        assert!(app.filter.is_some());
        app.event(Event::Key(myr::crossterm::event::KeyEvent::new(
            KeyCode::Esc,
            KeyModifiers::NONE,
        )));
        app.tick_reload();
        assert_eq!(app.router.current().state.layout.title().value, "Changed");
        assert!(app.router.current().state.focus.is_focused(SUMMARY));
        std::fs::write(&path, "screen Overview [unknown]").unwrap();
        app.reload.as_ref().unwrap().watcher.request_reload();
        wait(&mut app, |a| a.config_error.is_some());
        assert_eq!(app.router.current().state.layout.title().value, "Changed");
        draw(&mut app);
        app.action(Action::Custom("configErrors"));
        draw(&mut app);
        app.overlay = None;
        std::fs::write(&path, "screen Overview {title:'Recovered'}").unwrap();
        app.reload.as_ref().unwrap().watcher.request_reload();
        wait(&mut app, |a| {
            a.router.current().state.layout.title().value == "Recovered"
        });
        assert!(app.config_error.is_none());
    }
    #[test]
    fn start_screen_is_startup_only_and_app_settings_update_without_losing_view_state() {
        let mut app = App::new(config("app {startScreen:'Spans', banner:'Initial'}")).unwrap();
        assert_eq!(app.router.current().route().0, "Spans");
        let visit = app.router.current_id();
        app.router.current_mut().state.picker.query = TextInput::new("012");
        app.router.current_mut().state.picker.refresh();
        app.apply_config(config("app {startScreen:'Table only', banner:'Live'}"))
            .unwrap();
        assert_eq!(app.router.current_id(), visit);
        assert_eq!(app.router.current().route().0, "Spans");
        assert_eq!(app.router.current().state.picker.query.value(), "012");
        assert_eq!(
            app.config
                .app()
                .custom
                .get::<options::Preferences>()
                .unwrap()
                .banner,
            "Live"
        );
        draw(&mut app);
        let restarted = App::new(app.config.clone()).unwrap();
        assert_eq!(restarted.router.current().route().0, "Table only");
    }
}
