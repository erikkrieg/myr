use super::{
    ApplicationDefinition, ConfigEditor, ConfigFiles, ConfigSession, ConfigWatcher, Configuration,
    EditScope, Error, Overrides, Source, WatchOptions, read,
};
use std::{
    path::{Path, PathBuf},
    process::ExitStatus,
};

/// Coordinates optional user configuration without owning application models or widgets.
/// File changes and navigation commands wait for the host to call `publish`.
/// A pathless theme choice applies immediately to this session.
pub struct ConfigRuntime {
    definition: ApplicationDefinition,
    session: ConfigSession,
    watcher: Option<ConfigWatcher>,
    editor: ConfigEditor,
    pending: Option<Configuration>,
    error: Option<Error>,
}
impl ConfigRuntime {
    /// Watch the app file and, for standard [`ConfigFiles`] paths, shared preferences.
    /// Watch missing files for creation. Passing `None` skips both files and watching.
    /// The presence of `NO_COLOR` disables color. For manual reloads, custom
    /// timing or explicit color control, use [`Self::load`].
    pub fn watched(
        definition: ApplicationDefinition,
        path: Option<PathBuf>,
    ) -> Result<Self, Error> {
        Self::load(
            definition,
            path,
            Some(WatchOptions {
                allow_initial_missing: true,
                ..Default::default()
            }),
            std::env::var_os("NO_COLOR").is_none(),
        )
    }

    /// Resolve embedded defaults first, then shared preferences for standard
    /// [`ConfigFiles`] paths, then the app's optional override file.
    ///
    /// An absent file inherits earlier layers. A read, parse or binding failure
    /// starts with defaults and reports the problem through [`Self::take_error`]
    /// or [`Self::poll`]. Later reload failures leave the published configuration
    /// active. Stage a successful candidate before calling [`Self::publish`].
    ///
    /// A watcher needs both a path and watch options. Set `poll_interval` to
    /// `None` for manual reloads or pass `watch: None` to omit the worker.
    ///
    /// # Errors
    ///
    /// Returns an error if the embedded defaults fail resolution or the watcher
    /// cannot start. Requires `layout-config`.
    pub fn load(
        definition: ApplicationDefinition,
        path: Option<PathBuf>,
        watch: Option<WatchOptions>,
        color: bool,
    ) -> Result<Self, Error> {
        Self::load_files(definition, path.map(ConfigFiles::from), watch, color)
    }

    /// Like [`Self::load`], with explicit file selection for isolation or a custom
    /// preferences path. `None` skips both files and the watcher.
    pub fn load_files(
        definition: ApplicationDefinition,
        files: Option<ConfigFiles>,
        watch: Option<WatchOptions>,
        color: bool,
    ) -> Result<Self, Error> {
        let defaults = definition.resolve(&Overrides::default())?;
        let initial = files
            .as_ref()
            .map_or(Ok(None), |files| files.initial(&definition));
        let (published, error) = match initial {
            Ok(config) => (config.unwrap_or(defaults), None),
            Err(error) => (defaults, Some(error)),
        };
        let watcher = match (files.as_ref(), watch) {
            (Some(files), Some(options)) => Some(
                ConfigWatcher::spawn_files(files.clone(), definition.clone(), options).map_err(
                    |e| {
                        Error::new(
                            &Source::rust(files.app.display().to_string()),
                            e.to_string(),
                        )
                    },
                )?,
            ),
            _ => None,
        };
        Ok(Self {
            session: ConfigSession::with_files(definition.clone(), published, files, color),
            definition,
            watcher,
            editor: ConfigEditor::default(),
            pending: None,
            error,
        })
    }
    /// Replace the runtime's editor. To retain drafts across restarts, supply
    /// `ConfigEditor::with_recovery` before the first edit.
    pub fn with_editor(mut self, editor: ConfigEditor) -> Self {
        self.editor = editor;
        self
    }
    /// Whether the configuration editor owns an unfinished external editor request.
    /// Hosts can use this to prevent opening a competing record editor.
    pub fn editor_active(&self) -> bool {
        self.editor.active()
    }
    /// Existing recoverable draft, if recovery was configured with `with_editor`.
    /// Inspection does not open, discard or synchronize the draft.
    pub fn editor_recovery_path(&self) -> Option<PathBuf> {
        self.editor.recovery_path()
    }
    /// Borrow the user configuration path supplied at load time, even if the file is absent.
    pub fn path(&self) -> Option<&Path> {
        self.files().map(|files| files.app.as_path())
    }
    /// Both file selections, including the optional preferences path before creation.
    pub fn files(&self) -> Option<&ConfigFiles> {
        self.session.files.as_ref()
    }
    /// Borrow the session for the current theme preview and framework pane state.
    pub fn session(&self) -> &ConfigSession {
        &self.session
    }
    /// For `ConfigView` and framework pane events. Publish host changes through `ConfigRuntime`.
    pub fn session_mut(&mut self) -> &mut ConfigSession {
        &mut self.session
    }
    /// Borrow the published settings and screens. A candidate from `poll` takes effect
    /// only after `publish`.
    pub fn configuration(&self) -> &Configuration {
        self.session.configuration()
    }
    /// Take the pending runtime error once. `poll` also consumes this error.
    pub fn take_error(&mut self) -> Option<Error> {
        self.error.take()
    }
    /// Request a reload without waiting for the file to change. Returns `true` if
    /// the request is queued or already pending, and `false` if no worker is available.
    pub fn request_reload(&self) -> bool {
        self.watcher
            .as_ref()
            .is_some_and(ConfigWatcher::request_reload)
    }
    /// Poll even during input; errors surface immediately, valid updates wait for `ready`.
    /// The framework theme preview also defers updates automatically.
    pub fn poll(&mut self, ready: bool) -> Option<Result<Configuration, Error>> {
        match self.collect_changes() {
            Err(error) => Some(Err(error)),
            Ok(true) if ready => self.take_pending().map(Ok),
            _ => None,
        }
    }

    /// Check the sources before asking the focused widget about text entry.
    pub(crate) fn collect_changes(&mut self) -> Result<bool, Error> {
        if let Some(result) = self.editor.poll(&self.definition) {
            match result {
                Ok(true) => {
                    self.request_reload();
                }
                Err(e) => self.error = Some(e),
                _ => (),
            }
        }
        if let Some(result) = self.watcher.as_mut().and_then(ConfigWatcher::take_update) {
            match result {
                Ok(reload) => self.pending = Some(reload.configuration),
                Err(e) => {
                    self.pending = None;
                    self.error = Some(e);
                }
            }
        }
        if let Some(error) = self.session.take_error() {
            self.error = Some(error);
        }
        if self.path().is_some()
            && let Some(candidate) = self.session.take_update()
        {
            self.pending = Some(candidate);
            self.request_reload();
        }
        if let Some(error) = self.error.take() {
            return Err(error);
        }
        Ok(!self.session.active() && (self.pending.is_some() || self.session.has_update()))
    }

    pub(crate) fn take_pending(&mut self) -> Option<Configuration> {
        if self.path().is_none() {
            // A pathless theme can still change while a navigation command is deferred.
            self.session.take_update()
        } else {
            self.pending.take()
        }
    }
    /// Call only after all host validation and presentation staging succeeds.
    pub fn publish(&mut self, candidate: Configuration) {
        self.session.publish(candidate);
    }
    /// Queue `editor` for a scoped draft. For pane defaults, pass the current screen
    /// name as `context` for guidance. Retrieve the command with `take_editor_request`.
    /// Returns an error for a missing user path, a busy editor, or a draft or command
    /// that could not be prepared.
    pub fn open_editor(
        &mut self,
        scope: EditScope,
        context: Option<&str>,
        editor: &str,
    ) -> Result<(), Error> {
        let files = self.session.files.as_ref().ok_or_else(|| {
            Error::new(&Source::rust("configuration"), "No user configuration path")
        })?;
        self.editor
            .open(&self.definition, files, scope, context, editor)
    }
    /// Handle the shared scoped edit commands; unknown commands return false.
    pub fn edit_command(&mut self, command: &str, screen: &str, pane: &str) -> Result<bool, Error> {
        if command == "discardConfig" {
            self.editor.discard()?;
            return Ok(true);
        }
        let Some(scope) = EditScope::from_command(command, screen, pane) else {
            return Ok(false);
        };
        let editor = crate::editor::environment()
            .map_err(|e| Error::new(&Source::rust("EDITOR"), e.to_string()))?;
        self.open_editor(scope, Some(screen), &editor)?;
        Ok(true)
    }
    /// Invoke the shared navigation command; publication follows `poll` / `publish`.
    pub fn navigation_command(&mut self, argument: &str) -> Result<(), Error> {
        self.session
            .invoke(crate::keys::Action::Custom("navigationKeys"), argument)
            .map(|_| ())
    }
    /// Take the queued request once, using the environment to select how to run it.
    /// The editor stays active until `editor_finished` receives the result.
    pub fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        self.editor
            .take_command()
            .map(crate::editor::Request::from_environment)
    }
    /// Finish the edit and ask the watcher to reload, even on error. Returns `true`
    /// if the final sync wrote the user file and `false` if unchanged or inactive.
    /// Launch failures retain the draft. A nonzero exit can still save valid changes
    /// before returning an error.
    pub fn editor_finished(&mut self, result: std::io::Result<ExitStatus>) -> Result<bool, Error> {
        let result = self.editor.finish(&self.definition, result);
        self.request_reload();
        result
    }
}

impl ConfigFiles {
    fn initial(&self, definition: &ApplicationDefinition) -> Result<Option<Configuration>, Error> {
        let shared = self.preferences_text()?;
        let missing = matches!(self.app.try_exists(), Ok(false));
        if missing && shared.is_none() {
            return Ok(None);
        }
        let preferences = self.parse_preferences(shared.as_deref())?;
        let user = if missing {
            Overrides::default()
        } else {
            read(&self.app)?.0.overrides
        };
        definition
            .resolve_with_preferences(&preferences, &user)
            .map(Some)
    }
}

#[cfg(test)]
mod tests {
    mod preferences;

    use super::*;
    use crate::{
        focus::{Focus, Kind, PaneId},
        layout::*,
        pane::PaneHost,
    };
    use ratatui::layout::Size;
    use std::{
        fs,
        time::{Duration, Instant},
    };
    fn app() -> ApplicationDefinition {
        ApplicationDefinition::new(
            PaneCatalog::new(vec![PaneSpec {
                name: "main".to_owned().into(),
                id: PaneId("main"),
                kind: Kind::Display,
                minimum: Size::new(1, 1),
                widget: WidgetSettings::default(),
                defaults: PanePatch::default(),
            }])
            .unwrap(),
            vec![ScreenSpec::new(
                "home",
                LayoutSpec::new(GridSpec::rows(&[&["main"]])),
            )],
        )
    }
    fn runtime(path: &Path) -> ConfigRuntime {
        ConfigRuntime::load(
            app(),
            Some(path.to_owned()),
            Some(WatchOptions {
                allow_initial_missing: true,
                poll_interval: None,
                debounce: Duration::ZERO,
            }),
            true,
        )
        .unwrap()
    }
    fn next(runtime: &mut ConfigRuntime) -> Result<Configuration, Error> {
        let deadline = Instant::now() + Duration::from_secs(3);
        loop {
            if let Some(result) = runtime.poll(true) {
                return result;
            }
            assert!(Instant::now() < deadline, "No configuration update");
            std::thread::sleep(Duration::from_millis(5));
        }
    }
    #[test]
    fn navigation_command_saves_only_profile_and_waits_for_publication() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        fs::write(
            &path,
            "// Keep\napp {theme:'paper'}\nscreen home {backToParent:false}\n",
        )
        .unwrap();
        let mut runtime = ConfigRuntime::load(app(), Some(path.clone()), None, true).unwrap();
        runtime.navigation_command("escapeEnter").unwrap();
        assert_eq!(
            runtime.configuration().app().navigation_keys.value,
            crate::focus::NavigationKeys::ShiftHjkl
        );
        assert!(runtime.poll(false).is_none());
        let candidate = runtime.poll(true).unwrap().unwrap();
        assert_eq!(
            candidate.app().navigation_keys.value,
            crate::focus::NavigationKeys::EscapeEnter
        );
        runtime.publish(candidate);
        let saved = fs::read_to_string(&path).unwrap();
        assert!(
            saved.contains("// Keep")
                && saved.contains("theme:'paper'")
                && saved.contains("backToParent:false")
        );
        assert!(
            runtime
                .session_mut()
                .invoke(crate::keys::Action::Custom("navigationKeys"), "bogus")
                .is_err()
        );
        assert_eq!(fs::read_to_string(&path).unwrap(), saved);
        assert!(
            runtime
                .session_mut()
                .action(crate::keys::Action::Custom("navigationKeys"))
        );
        assert_eq!(
            runtime
                .poll(true)
                .unwrap()
                .unwrap()
                .app()
                .navigation_keys
                .value,
            crate::focus::NavigationKeys::Hl
        );
        fs::write(&path, "app {").unwrap();
        assert!(runtime.navigation_command("escapeEnter").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "app {");
        let mut runtime = ConfigRuntime::load(app(), None, None, true).unwrap();
        runtime.navigation_command("escapeEnter").unwrap();
        assert_eq!(
            runtime
                .poll(true)
                .unwrap()
                .unwrap()
                .app()
                .navigation_keys
                .value,
            crate::focus::NavigationKeys::EscapeEnter
        );
    }
    #[test]
    fn config_runtime_defers_updates_rejects_invalid_files_and_recovers() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut runtime = runtime(&path);
        let initial = next(&mut runtime).unwrap();
        runtime.publish(initial);
        fs::write(&path, "app {theme:'paper'}").unwrap();
        runtime.request_reload();
        let deadline = Instant::now() + Duration::from_secs(3);
        while runtime.pending.is_none() {
            assert!(runtime.poll(false).is_none());
            assert!(Instant::now() < deadline);
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(runtime.configuration().app().theme_name.value, "terminal");
        let candidate = next(&mut runtime).unwrap();
        assert_eq!(candidate.app().theme_name.value, "paper");
        // Host rejection is simply not publishing; both layout and palette stay unchanged.
        assert_eq!(
            runtime.session().configuration().app().theme_name.value,
            "terminal"
        );
        fs::write(&path, "pane main {border:'bad'}").unwrap();
        runtime.request_reload();
        assert!(next(&mut runtime).is_err());
        fs::write(&path, "app {theme:'slate'}").unwrap();
        runtime.request_reload();
        let candidate = next(&mut runtime).unwrap();
        runtime.publish(candidate);
        assert_eq!(runtime.configuration().app().theme_name.value, "slate");
    }
    #[test]
    fn config_runtime_invalid_startup_keeps_defaults_and_reports_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        fs::write(&path, "screen home [missing]").unwrap();
        let mut runtime = ConfigRuntime::load(app(), Some(path), None, false).unwrap();
        assert!(runtime.take_error().is_some());
        assert!(runtime.poll(true).is_none());
        assert!(runtime.configuration().screen("home").is_some());
    }
    fn choose_theme(runtime: &mut ConfigRuntime, theme: crate::theme::BuiltinTheme, accept: bool) {
        use crossterm::event::{Event, KeyCode};
        let screen = runtime.configuration().screen("home").unwrap().clone();
        let mut host = PaneHost::default();
        let mut focus = Focus::new(screen.layout().panes(), PaneId("main")).unwrap();
        runtime
            .session_mut()
            .action(crate::keys::Action::Custom("theme"));
        let mut input = crate::interaction::InputDispatcher::new(
            crate::keys::Keymap::new(crate::keys::Keymap::standard()).unwrap(),
        );
        let mut send = |runtime: &mut ConfigRuntime, event| {
            ConfigView {
                session: runtime.session_mut(),
                screen: &screen,
                host: &mut host,
                focus: &mut focus,
                terminal: Size::new(120, 35),
                input: &mut input,
            }
            .event(&event);
        };
        send(runtime, Event::Key(KeyCode::Char('/').into()));
        send(runtime, Event::Paste(theme.name().into()));
        send(runtime, Event::Key(KeyCode::Enter.into()));
        assert!(runtime.session().active());
        assert_eq!(runtime.session().theme().palette(), theme.palette());
        assert!(runtime.poll(true).is_none());
        let finish = if accept { KeyCode::Enter } else { KeyCode::Esc };
        send(runtime, Event::Key(finish.into()));
        assert!(!runtime.session().active());
    }
    #[test]
    fn pathless_theme_and_navigation_compose_across_idle_deferral() {
        use crate::{focus::NavigationKeys, theme::BuiltinTheme};
        for navigation_first in [false, true] {
            let mut runtime = ConfigRuntime::load(app(), None, None, true).unwrap();
            if navigation_first {
                runtime.navigation_command("escapeEnter").unwrap();
                assert!(runtime.poll(false).is_none());
            }
            choose_theme(&mut runtime, BuiltinTheme::Paper, true);
            let paper = runtime.session().theme();
            assert_eq!(paper.palette(), BuiltinTheme::Paper.palette());
            assert_eq!(runtime.configuration().app().theme_name.value, "paper");
            assert_eq!(runtime.configuration().theme(true), paper);
            if !navigation_first {
                runtime.navigation_command("escapeEnter").unwrap();
            }
            assert!(runtime.poll(false).is_none());
            choose_theme(&mut runtime, BuiltinTheme::Slate, false);
            assert_eq!(runtime.session().theme(), paper);
            assert_eq!(
                runtime.configuration().app().navigation_keys.value,
                NavigationKeys::ShiftHjkl
            );
            let candidate = runtime.poll(true).unwrap().unwrap();
            assert_eq!(candidate.app().theme_name.value, "paper");
            assert_eq!(
                candidate.app().navigation_keys.value,
                NavigationKeys::EscapeEnter
            );
            runtime.publish(candidate);
            assert_eq!(runtime.session().theme(), paper);
            assert!(runtime.poll(true).is_none());
        }
    }
    #[test]
    fn config_runtime_theme_save_waits_for_host_publication() {
        use crate::{focus::NavigationKeys, theme::BuiltinTheme};
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut runtime = ConfigRuntime::load(app(), Some(path.clone()), None, true).unwrap();
        let original = runtime.session().theme();
        fs::write(
            &path,
            "app {navigationKeys:'hl'} pane main {title:'Concurrent'}",
        )
        .unwrap();
        choose_theme(&mut runtime, BuiltinTheme::Paper, true);
        assert!(fs::read_to_string(&path).unwrap().contains("paper"));
        assert_eq!(runtime.session().theme(), original);
        let published = runtime.session().configuration();
        assert_eq!(published.app().theme_name.value, "terminal");
        assert_eq!(
            published.app().navigation_keys.value,
            NavigationKeys::ShiftHjkl
        );
        fn title(config: &Configuration) -> &str {
            let home = config.screen("home").unwrap();
            &home.pane(PaneId("main")).unwrap().title.value
        }
        assert_ne!(title(published), "Concurrent");
        assert!(runtime.poll(false).is_none());
        let rejected = runtime.poll(true).unwrap().unwrap();
        assert_eq!(title(&rejected), "Concurrent");
        assert_eq!(rejected.app().theme_name.value, "paper");
        drop(rejected);
        assert!(runtime.poll(true).is_none());
        assert_eq!(runtime.session().theme(), original);
        assert_ne!(title(runtime.configuration()), "Concurrent");

        choose_theme(&mut runtime, BuiltinTheme::Paper, true);
        let saved = runtime.poll(true).unwrap().unwrap();
        assert_eq!(saved.app().theme_name.value, "paper");
        runtime.publish(saved);
        assert_eq!(title(runtime.configuration()), "Concurrent");
        assert_eq!(
            runtime.session().theme().palette(),
            BuiltinTheme::Paper.palette()
        );
        assert_eq!(
            runtime.configuration().app().navigation_keys.value,
            NavigationKeys::Hl
        );
    }
    #[cfg(unix)]
    #[test]
    fn config_runtime_editor_syncs_and_requests_reload() {
        use std::os::unix::process::ExitStatusExt;
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let mut runtime =
            runtime(&path).with_editor(ConfigEditor::with_recovery(dir.path().join("draft")));
        next(&mut runtime).unwrap();
        assert!(!runtime.editor_active());
        assert!(runtime.editor_recovery_path().is_none());
        runtime
            .open_editor(
                EditScope::Pane("main".into()),
                Some("home"),
                "unused-editor",
            )
            .unwrap();
        assert!(runtime.editor_active());
        let recovery = runtime.editor_recovery_path().unwrap();
        assert!(recovery.is_file());
        assert!(runtime.take_editor_request().is_some());
        assert!(runtime.editor_active());
        fs::write(
            runtime.editor.buffer().unwrap().path(),
            "pane main {title:'Edited'}",
        )
        .unwrap();
        assert!(
            runtime
                .editor_finished(Ok(ExitStatus::from_raw(0)))
                .unwrap()
        );
        assert!(!runtime.editor_active());
        assert!(runtime.editor_recovery_path().is_none());
        let candidate = next(&mut runtime).unwrap();
        assert_eq!(
            candidate
                .screen("home")
                .unwrap()
                .pane(PaneId("main"))
                .unwrap()
                .title
                .value,
            "Edited"
        );
    }
}
