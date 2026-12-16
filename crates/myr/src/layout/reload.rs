use super::{
    ApplicationDefinition, Configuration, Document, Error, Source, parse, parser::read_text,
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
    pub(super) fn reload_document(&self, mut document: Document) -> Result<Reload, Error> {
        let configuration = self.resolve(&document.overrides)?;
        let mut settings = self.settings.defaults.clone();
        if let Some(app) = &document.overrides.app {
            settings.overlay(&app.value, super::Layer::User);
        }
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
    /// Start a worker that owns `application` and reads `path` and any selected theme
    /// file on startup, even when automatic polling is disabled.
    ///
    /// Returns an I/O error for a zero polling interval or a failure to start the thread.
    /// Use `take_update` for read errors, validation errors, and successful candidates.
    pub fn spawn(
        path: impl Into<PathBuf>,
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
        let path = path.into();
        let (requests, receiver) = mpsc::sync_channel(1);
        let updates = Arc::new(Mutex::new(None));
        let output = updates.clone();
        thread::Builder::new()
            .name("layout-config".into())
            .spawn(move || {
                let result = crate::terminal::capture_background_unwind(|| {
                    watch(&path, &application, options, receiver, &output)
                });
                if result.result.is_err() {
                    *output.lock().unwrap_or_else(|p| p.into_inner()) = Some(Err(Error::new(
                        &Source::rust(path.display().to_string()),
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
    text: String,
    theme: Option<String>,
}

fn theme_path(
    application: &ApplicationDefinition,
    path: &std::path::Path,
    text: &str,
) -> Result<Option<PathBuf>, Error> {
    let document = parse(&path.display().to_string(), text)?;
    let mut settings = application.settings.defaults.clone();
    if let Some(app) = &document.overrides.app {
        settings.overlay(&app.value, super::Layer::User);
    }
    let theme = myr_layout::theme::ThemeSettings::from_options(&settings)?;
    match theme.source {
        myr_layout::theme::ThemeSource::Palette(_) => Ok(None),
        myr_layout::theme::ThemeSource::File(file) => myr_language::themes::path(&file).map(Some),
    }
}

fn watch(
    path: &std::path::Path,
    application: &ApplicationDefinition,
    options: WatchOptions,
    requests: Receiver<()>,
    updates: &Mailbox,
) {
    let mut edits = Edits::default();
    let mut config_text = None;
    let mut selected_file = Ok(None);
    let mut force = true;
    let mut seen_file = false;
    loop {
        let snapshot = if options.allow_initial_missing
            && !seen_file
            && path.try_exists().is_ok_and(|exists| !exists)
        {
            Ok(String::new())
        } else {
            seen_file = true;
            read_text(path)
        };
        if config_text.as_ref() != Some(&snapshot) {
            selected_file = snapshot
                .as_ref()
                .map_err(Clone::clone)
                .and_then(|text| theme_path(application, path, text));
            config_text = Some(snapshot.clone());
        }
        let snapshot = snapshot.and_then(|text| {
            let theme = selected_file
                .as_ref()
                .map_err(Clone::clone)?
                .as_ref()
                .map(|path| read_text(path))
                .transpose()?;
            Ok(Snapshot { text, theme })
        });
        if edits.observed.as_ref() != Some(&snapshot) {
            updates.lock().unwrap_or_else(|p| p.into_inner()).take();
        }
        if let Some(source) = edits.observe(snapshot, Instant::now(), options.debounce, force) {
            let result = source.and_then(|snapshot| {
                let document = parse(&path.display().to_string(), &snapshot.text)?;
                application.reload_document(document)
            });
            *updates.lock().unwrap_or_else(|p| p.into_inner()) = Some(result);
        }
        match options.poll_interval {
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
    fn observe(
        &mut self,
        snapshot: Result<T, Error>,
        now: Instant,
        debounce: Duration,
        force: bool,
    ) -> Option<Result<T, Error>> {
        if self.observed.as_ref() != Some(&snapshot) {
            self.observed = Some(snapshot);
            self.changed = Some(now);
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
