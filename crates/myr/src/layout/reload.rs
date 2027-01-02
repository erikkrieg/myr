use super::{
    ApplicationDefinition, ConfigFiles, Configuration, Document, Error, Options, Preferences,
    Source, parse, parser::read_text,
};
use std::{
    io,
    path::PathBuf,
    sync::{
        Arc, Mutex,
        mpsc::{self, Receiver, SyncSender},
    },
    thread,
    time::{Duration, Instant},
};

/// Timing and missing-file policy for the configuration watcher.
/// By default it polls every 100 ms and requires the file to exist.
#[derive(Clone, Copy, Debug)]
pub struct WatchOptions {
    /// None disables automatic reads; request_reload still works.
    pub poll_interval: Option<Duration>,
    /// How long an observed change must remain stable before automatic reload.
    /// Defaults to 200 ms. Explicit requests bypass this delay.
    pub debounce: Duration,
    /// An absent optional file inherits defaults until it has existed once.
    pub allow_initial_missing: bool,
}
impl Default for WatchOptions {
    fn default() -> Self {
        Self {
            poll_interval: Some(Duration::from_millis(100)),
            debounce: Duration::from_millis(200),
            allow_initial_missing: false,
        }
    }
}

/// A parsed document and its resolved configuration, ready for host validation.
#[derive(Debug)]
pub struct Reload {
    /// The parsed user declarations, including source locations and advisory warnings.
    pub document: Document,
    /// Settings and screens resolved against the application defaults.
    pub configuration: Configuration,
}

impl ApplicationDefinition {
    pub(super) fn reload_document(
        &self,
        mut document: Document,
        preferences: &Preferences,
    ) -> Result<Reload, Error> {
        let configuration = self.resolve_with_preferences(preferences, &document.overrides)?;
        let settings = Options::object([("themes", configuration.theme_definitions.clone())]);
        document
            .0
            .warnings
            .extend(myr_language::themes::warnings(&settings));
        Ok(Reload {
            document,
            configuration,
        })
    }
}

type Mailbox = Arc<Mutex<Option<Result<Reload, Error>>>>;

/// Optional file worker. Only complete validated candidates cross to the event loop.
/// The host applies them and retains its last good configuration on failure.
/// Dropping the watcher stops polling without waiting for filesystem I/O.
pub struct ConfigWatcher {
    requests: SyncSender<()>,
    updates: Mailbox,
}
impl ConfigWatcher {
    /// Read the application file, optional preferences and selected theme file on
    /// startup, even when automatic polling is disabled. Use [`Self::spawn_files`]
    /// for isolation or a custom preferences file.
    ///
    /// Returns an I/O error for a zero polling interval or a failure to start the thread.
    /// Use `take_update` for read errors, validation errors, and successful candidates.
    pub fn spawn(
        path: impl Into<PathBuf>,
        application: ApplicationDefinition,
        options: WatchOptions,
    ) -> io::Result<Self> {
        Self::spawn_files(ConfigFiles::from(path.into()), application, options)
    }

    /// Watch explicit file selections with the same timing and behavior as [`Self::spawn`].
    pub fn spawn_files(
        files: ConfigFiles,
        application: ApplicationDefinition,
        options: WatchOptions,
    ) -> io::Result<Self> {
        if options
            .poll_interval
            .is_some_and(|interval| interval.is_zero())
        {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "Polling interval must be positive",
            ));
        }
        let (requests, receiver) = mpsc::sync_channel(1);
        let updates = Arc::new(Mutex::new(None));
        let output = updates.clone();
        thread::Builder::new()
            .name("layout-config".into())
            .spawn(move || {
                let result = crate::terminal::capture_background_unwind(|| {
                    watch(&files, &application, options, receiver, &output)
                });
                if result.result.is_err() {
                    *output.lock().unwrap_or_else(|p| p.into_inner()) = Some(Err(Error::new(
                        &Source::rust(files.app.display().to_string()),
                        format!("Configuration worker failed: {}", result.panics.join("\n")),
                    )));
                }
            })?;
        Ok(Self { requests, updates })
    }
    /// Coalesce repeated requests; explicit reload bypasses the edit debounce.
    pub fn request_reload(&self) -> bool {
        !matches!(
            self.requests.try_send(()),
            Err(mpsc::TrySendError::Disconnected(_))
        )
    }
    /// Latest observed result only; slow consumers cannot accumulate an unbounded queue.
    pub fn take_update(&mut self) -> Option<Result<Reload, Error>> {
        match self.updates.try_lock() {
            Ok(mut update) => update.take(),
            Err(std::sync::TryLockError::Poisoned(poisoned)) => poisoned.into_inner().take(),
            Err(std::sync::TryLockError::WouldBlock) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Snapshot {
    text: ConfigText,
    theme: Option<PaletteSnapshot>,
    #[cfg(feature = "kitty")]
    image: Option<(u64, Option<std::time::SystemTime>)>,
}

#[derive(Clone, Debug, PartialEq)]
struct ConfigText {
    app: String,
    preferences: Option<String>,
}

impl ConfigText {
    fn parse(&self, files: &ConfigFiles) -> Result<(Document, Preferences), Error> {
        let preferences = files.parse_preferences(self.preferences.as_deref())?;
        let document = parse(&files.app.display().to_string(), &self.app)?;
        Ok((document, preferences))
    }
}

#[derive(Clone, Debug, PartialEq)]
struct PaletteSnapshot {
    path: PathBuf,
    declaration: Source,
    text: String,
}

impl PaletteSnapshot {
    // The loader may have read a different palette even if the file has since reverted.
    fn matches(&self, result: &Result<Reload, Error>) -> bool {
        let name = self.path.display().to_string();
        let palette = || {
            myr_language::parse_options(&name, &self.text)
                .and_then(|options| crate::theme::Palette::from_options(&options))
        };
        match result {
            Ok(reload) => palette() == Ok(reload.configuration.app().theme.value),
            Err(error)
                if error.source.name == name && error.related.contains(&self.declaration) =>
            {
                palette().is_err_and(|expected| expected.related(&self.declaration) == *error)
            }
            Err(_) => true,
        }
    }
}

#[derive(Default)]
struct Resources {
    palette: Option<(PathBuf, Source)>,
    #[cfg(feature = "kitty")]
    image: Option<PathBuf>,
}

fn resources(
    application: &ApplicationDefinition,
    files: &ConfigFiles,
    text: &ConfigText,
) -> Result<Resources, Error> {
    let (document, preferences) = text.parse(files)?;
    let settings = myr_layout::AppSettings::resolve(
        &application.settings.defaults,
        &preferences,
        &document.overrides,
    )?;
    let palette = match settings.theme.source {
        myr_layout::theme::ThemeSource::Palette(_) => None,
        myr_layout::theme::ThemeSource::File(file) => {
            Some((myr_language::themes::path(&file)?, file.source))
        }
    };
    Ok(Resources {
        palette,
        #[cfg(feature = "kitty")]
        image: crate::graphics::Wallpaper::setting(&settings.background_image)
            .as_ref()
            .map(myr_language::themes::path)
            .transpose()?,
    })
}

fn watch(
    files: &ConfigFiles,
    application: &ApplicationDefinition,
    options: WatchOptions,
    requests: Receiver<()>,
    updates: &Mailbox,
) {
    let mut edits = Edits::default();
    let mut config_text = None;
    let mut selected = Ok(Resources::default());
    let mut force = true;
    let mut seen_file = false;
    let mut read_snapshot = || -> Result<Snapshot, Error> {
        let app = if options.allow_initial_missing
            && !seen_file
            && files.app.try_exists().is_ok_and(|exists| !exists)
        {
            String::new()
        } else {
            seen_file = true;
            read_text(&files.app)?
        };
        let text = ConfigText {
            app,
            preferences: files.preferences_text()?,
        };
        if config_text.as_ref() != Some(&text) {
            selected = resources(application, files, &text);
            config_text = Some(text.clone());
        }
        let selected = selected.as_ref().map_err(Clone::clone)?;
        let theme = match &selected.palette {
            Some((path, declaration)) => Some(PaletteSnapshot {
                text: read_text(path)?,
                path: path.clone(),
                declaration: declaration.clone(),
            }),
            None => None,
        };
        Ok(Snapshot {
            text,
            theme,
            // Poll only metadata. The resolver reads the PNG once after debounce.
            #[cfg(feature = "kitty")]
            image: selected
                .image
                .as_ref()
                .and_then(|path| path.metadata().ok())
                .map(|meta| (meta.len(), meta.modified().ok())),
        })
    };
    loop {
        let snapshot = read_snapshot();
        if edits.observed.as_ref() != Some(&snapshot) {
            updates.lock().unwrap_or_else(|p| p.into_inner()).take();
        }
        if let Some(source) = edits.observe(snapshot, Instant::now(), options.debounce, force) {
            let (result, palette_matches) = match source {
                Ok(snapshot) => {
                    let result = snapshot
                        .text
                        .parse(files)
                        .and_then(|(document, preferences)| {
                            application.reload_document(document, &preferences)
                        });
                    let matches = snapshot.theme.is_none_or(|theme| theme.matches(&result));
                    (result, matches)
                }
                Err(error) => (Err(error), true),
            };
            let current = read_snapshot();
            let stale = !palette_matches || edits.observed.as_ref() != Some(&current);
            if stale {
                edits.restart(current, Instant::now());
            }
            *updates.lock().unwrap_or_else(|p| p.into_inner()) = (!stale).then_some(result);
        }
        // A manual-only watcher still owes a result for an interrupted request.
        let interval = options
            .poll_interval
            .or_else(|| edits.changed.map(|_| options.debounce));
        match interval {
            Some(interval) => match requests.recv_timeout(interval) {
                Ok(()) => force = true,
                Err(mpsc::RecvTimeoutError::Timeout) => force = false,
                Err(mpsc::RecvTimeoutError::Disconnected) => return,
            },
            None => match requests.recv() {
                Ok(()) => force = true,
                Err(_) => return,
            },
        }
    }
}

struct Edits<T = String> {
    observed: Option<Result<T, Error>>,
    changed: Option<Instant>,
}
impl<T> Default for Edits<T> {
    fn default() -> Self {
        Self {
            observed: None,
            changed: None,
        }
    }
}
impl<T: Clone + PartialEq> Edits<T> {
    fn restart(&mut self, snapshot: Result<T, Error>, now: Instant) {
        self.observed = Some(snapshot);
        self.changed = Some(now);
    }

    fn observe(
        &mut self,
        snapshot: Result<T, Error>,
        now: Instant,
        debounce: Duration,
        force: bool,
    ) -> Option<Result<T, Error>> {
        if self.observed.as_ref() != Some(&snapshot) {
            self.restart(snapshot, now);
        }
        if force
            || self
                .changed
                .is_some_and(|at| now.saturating_duration_since(at) >= debounce)
        {
            self.changed = None;
            self.observed.clone()
        } else {
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::layout::{PaneCatalog, SettingsContract};
    use std::fs;

    fn application(settings: SettingsContract) -> ApplicationDefinition {
        ApplicationDefinition::new(PaneCatalog::new(vec![]).unwrap(), vec![])
            .with_app_settings(settings)
    }

    fn first_check(
        files: impl Into<ConfigFiles>,
        app: &ApplicationDefinition,
    ) -> Option<Result<Reload, Error>> {
        // Disconnect before starting so the worker exits at its first wait.
        let (_, requests) = mpsc::channel();
        let updates = Mailbox::default();
        watch(
            &files.into(),
            app,
            WatchOptions::default(),
            requests,
            &updates,
        );
        updates.lock().unwrap().take()
    }

    #[test]
    fn preferences_changed_during_validation_discard_the_obsolete_candidate() {
        let dir = tempfile::tempdir().unwrap();
        let shared = dir.path().join("preferences.myr");
        let files = ConfigFiles {
            app: dir.path().join("ui.myr"),
            preferences: Some(shared.clone()),
        };
        fs::write(&files.app, "").unwrap();
        fs::write(&shared, "app {theme:'paper'}").unwrap();
        let app = application(SettingsContract::new(Default::default(), move |_| {
            fs::write(&shared, "app {theme:'slate'}").unwrap();
            Ok(())
        }));
        assert!(first_check(&files, &app).is_none());
        let reload = first_check(&files, &app).unwrap().unwrap();
        assert_eq!(reload.configuration.app().theme_name.value, "slate");
    }

    #[test]
    #[cfg(feature = "kitty")]
    fn wallpaper_is_relative_to_the_winning_file_and_can_be_disabled_locally() {
        let root = tempfile::tempdir().unwrap();
        let shared = root.path().join("myr/preferences.myr");
        let local = root.path().join("example/ui.myr");
        let files = ConfigFiles {
            app: local.clone(),
            preferences: Some(shared.clone()),
        };
        for file in [&shared, &local] {
            fs::create_dir_all(file.parent().unwrap()).unwrap();
        }
        let image = crate::graphics::Wallpaper::sample();
        fs::write(shared.with_file_name("sky.png"), &image.bytes).unwrap();
        fs::write(&shared, "app {backgroundImage:'sky.png'}").unwrap();
        fs::write(&local, "").unwrap();
        let app = application(SettingsContract::default());
        let load = || {
            first_check(&files, &app)
                .unwrap()
                .map(|reload| reload.configuration.wallpaper)
        };
        assert_eq!(load().unwrap(), Some(image.clone()));
        fs::write(&local, "app {backgroundImage:'sky.png'}").unwrap();
        let error = load().unwrap_err();
        assert_eq!(error.source.name, local.display().to_string());
        fs::write(local.with_file_name("sky.png"), &image.bytes).unwrap();
        assert_eq!(load().unwrap(), Some(image));
        fs::write(&local, "app {backgroundImage:null}").unwrap();
        assert_eq!(load().unwrap(), None);
    }

    #[test]
    fn palette_change_during_validation_discards_the_resolved_theme() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let palette = dir.path().join("dusk.json5");
        fs::write(
            &path,
            "app {theme:'dusk', themes:{dusk:{file:'dusk.json5'}}}",
        )
        .unwrap();
        fs::write(&palette, "{base:'slate'}").unwrap();
        let settings = SettingsContract::new(Default::default(), move |_| {
            fs::write(&palette, "{base:'paper'}").unwrap();
            Ok(())
        });

        let app = application(settings);
        assert!(first_check(&path, &app).is_none());
        let reload = first_check(&path, &app).unwrap().unwrap();
        assert_eq!(
            reload.configuration.app().theme.value,
            crate::theme::BuiltinTheme::Paper.palette()
        );

        fs::write(dir.path().join("dusk.json5"), "{base:'unknown'}").unwrap();
        let error = first_check(&path, &app).unwrap().unwrap_err();
        assert!(error.source.name.ends_with("dusk.json5"));
    }

    #[test]
    fn config_change_during_validation_discards_the_obsolete_error() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        fs::write(&path, "app {invalid:true}").unwrap();
        let target = path.clone();
        let settings = SettingsContract::new(Default::default(), move |values| {
            if values.optional("invalid").is_some() {
                fs::write(&target, "app {}").unwrap();
                return Err(values.error("Invalid setting"));
            }
            Ok(())
        });

        let app = application(settings);
        assert!(first_check(&path, &app).is_none());
        let reload = first_check(&path, &app).unwrap().unwrap();
        assert_eq!(reload.document.text, "app {}");
    }

    #[test]
    fn manual_only_watcher_retries_an_interrupted_read_with_zero_debounce() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        fs::write(&path, "app {replace:true}").unwrap();
        let target = path.clone();
        let settings = SettingsContract::new(Default::default(), move |values| {
            if values.optional("replace").is_some() {
                fs::write(&target, "app {theme:'paper'}").unwrap();
            }
            Ok(())
        });
        let options = WatchOptions {
            poll_interval: None,
            debounce: Duration::ZERO,
            ..WatchOptions::default()
        };
        let mut watcher = ConfigWatcher::spawn(path, application(settings), options).unwrap();
        let deadline = Instant::now() + Duration::from_secs(3);
        let reload = loop {
            if let Some(update) = watcher.take_update() {
                break update.unwrap();
            }
            assert!(
                Instant::now() < deadline,
                "No retry after the config changed"
            );
            thread::yield_now();
        };
        assert_eq!(reload.configuration.app().theme_name.value, "paper");
    }

    #[test]
    fn partial_writes_are_debounced_and_manual_reload_can_retry_unchanged_text() {
        let mut edits = Edits::<String>::default();
        let now = Instant::now();
        let delay = Duration::from_millis(200);
        assert!(
            edits
                .observe(Ok("screen A [".into()), now, delay, false)
                .is_none()
        );
        assert!(
            edits
                .observe(Ok("screen A [table]".into()), now + delay / 2, delay, false)
                .is_none()
        );
        assert!(
            edits
                .observe(Ok("screen A [table]".into()), now + delay, delay, false)
                .is_none()
        );
        assert_eq!(
            edits.observe(Ok("screen A [table]".into()), now + delay * 2, delay, false),
            Some(Ok("screen A [table]".into()))
        );
        assert!(
            edits
                .observe(Ok("screen A [table]".into()), now + delay * 3, delay, false)
                .is_none()
        );
        assert!(
            edits
                .observe(Ok("screen A [table]".into()), now + delay * 4, delay, true)
                .is_some()
        );
    }
}
