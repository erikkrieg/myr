use super::*;
use std::time::{Duration, Instant};

#[path = "delta.rs"]
mod delta;
#[path = "reference.rs"]
mod reference;
#[path = "splice.rs"]
mod splice;

/// A private scoped draft. Only validated saves are synchronized to the user file.
#[derive(Debug)]
pub struct EditBuffer {
    pub(super) directory: PathBuf,
    pub(super) _temporary: Option<tempfile::TempDir>,
    pub(super) recovery: Option<super::recovery::Recovery>,
    pub(super) destination: PathBuf,
    pub(super) scope: EditScope,
    pub(super) original: Option<String>,
    pub(super) synced: String,
    pub(super) repair: bool,
    pub(super) seen: String,
    pub(super) next_poll: Instant,
    pub(super) pending: Option<(String, Instant)>,
}
impl EditBuffer {
    pub fn path(&self) -> PathBuf {
        self.directory.join("ui.myr")
    }
    pub fn scope(&self) -> &EditScope {
        &self.scope
    }
    pub fn command(&self, editor: &str) -> std::io::Result<std::process::Command> {
        let setting = std::env::var_os("TUI_EDITOR_HIGHLIGHT");
        super::neovim::command(self, editor, setting.as_deref())
    }
    /// Add diagnostics only after the editor closes, never while it may be writing.
    pub fn annotate_error(&mut self, error: &Error) -> Result<(), Error> {
        let text = parser::read_text(&self.path())?;
        let (header, mut body) = text
            .strip_prefix(reference::HEADER)
            .map_or(("", text.as_str()), |body| (reference::HEADER, body));
        while body.starts_with("// config-error: ") {
            body = body.split_once('\n').map_or("", |(_, rest)| rest);
        }
        let diagnostic = error.to_string().replace(['\n', '\r'], " ");
        let annotated = format!("{header}// config-error: {diagnostic}\n{body}");
        fs::write(self.path(), annotated).map_err(|e| Error::new(&error.source, e.to_string()))
    }
    pub fn has_unsynced_changes(&self) -> bool {
        parser::read_text(&self.path()).is_ok_and(|text| text != self.synced)
    }
    pub fn poll(&mut self, application: &ApplicationDefinition) -> Option<Result<bool, Error>> {
        self.poll_at(application, Instant::now())
    }
    fn poll_at(
        &mut self,
        application: &ApplicationDefinition,
        now: Instant,
    ) -> Option<Result<bool, Error>> {
        if now < self.next_poll {
            return None;
        }
        self.next_poll = now + Duration::from_millis(250);
        let text = match parser::read_text(&self.path()) {
            Ok(text) if text == self.seen => {
                self.pending = None;
                return None;
            }
            Ok(text) => text,
            Err(error) => return Some(Err(error)),
        };
        // Editors may truncate then rewrite; wait for a stable save before applying it.
        if self
            .pending
            .as_ref()
            .is_none_or(|(pending, _)| pending != &text)
        {
            self.pending = Some((text, now));
            return None;
        }
        let (_, since) = self.pending.as_ref().unwrap();
        if now.duration_since(*since) < Duration::from_millis(250) {
            return None;
        }
        self.pending = None;
        self.seen.clone_from(&text);
        Some(self.sync_text(application, &text))
    }
    pub fn sync(&mut self, application: &ApplicationDefinition) -> Result<bool, Error> {
        let text = parser::read_text(&self.path())?;
        self.seen.clone_from(&text);
        self.sync_text(application, &text)
    }
    fn sync_text(
        &mut self,
        application: &ApplicationDefinition,
        text: &str,
    ) -> Result<bool, Error> {
        if text == self.synced {
            return Ok(false);
        }
        let source = Source::rust(self.path().display().to_string());
        let clean = reference::clean(text);
        let draft = parse(&source.name, &clean)?;
        let candidate = if self.repair {
            draft.text.clone()
        } else {
            let before = parse(&source.name, &reference::clean(&self.synced))?;
            delta::merge(
                application,
                self.original.as_deref().unwrap_or(""),
                &before,
                &draft,
                &self.scope,
            )?
        };
        let document = parse(&self.destination.display().to_string(), &candidate)?;
        application.resolve(&document.overrides)?;
        let changed = self.original.as_deref().unwrap_or("") != candidate;
        self.checkpoint(Some((
            if changed {
                Some(candidate.clone())
            } else {
                self.original.clone()
            },
            text.to_owned(),
        )))?;
        if changed {
            write_config(&self.destination, self.original.as_deref(), &candidate).map_err(|e| {
                Error::new(
                    &source,
                    format!("{e}; draft retained in {}", self.path().display()),
                )
            })?;
            self.original = Some(candidate);
        }
        self.synced = text.to_owned();
        self.repair = false;
        self.checkpoint(None)?;
        Ok(changed)
    }
}
impl ApplicationDefinition {
    /// Prepare an editor buffer without creating or modifying the destination file.
    /// `context` identifies the screen referenced by cross-screen pane-edit guidance.
    pub fn prepare_buffer(
        &self,
        path: impl AsRef<Path>,
        scope: EditScope,
        context: Option<&str>,
    ) -> Result<EditBuffer, Error> {
        let path = path.as_ref();
        let source = Source::rust(path.display().to_string());
        let io_error = |e: std::io::Error| Error::new(&source, e.to_string());
        let destination = destination(path)?;
        let original = match fs::metadata(&destination) {
            Ok(_) => Some(parser::read_text(&destination)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io_error(e)),
        };
        let mut repair = false;
        let validated =
            parse(&source.name, original.as_deref().unwrap_or("")).and_then(|document| {
                self.resolve(&document.overrides)?;
                Ok(document)
            });
        let text = match validated {
            Ok(document) => reference::render(self, &document, &scope, context)?,
            Err(_) if scope == EditScope::File => {
                repair = true;
                format!("{}{}", reference::HEADER, original.as_deref().unwrap_or(""))
            }
            Err(error) => {
                return Err(Error::new(
                    &error.source,
                    format!(
                        "{}; use :editConfig to repair the configuration in a buffer",
                        error.message
                    ),
                ));
            }
        };
        let directory = tempfile::Builder::new()
            .prefix("tui-config-edit-")
            .tempdir()
            .map_err(io_error)?;
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700))
                .map_err(io_error)?;
        }
        let buffer = EditBuffer {
            directory: directory.path().to_owned(),
            _temporary: Some(directory),
            recovery: None,
            destination,
            scope,
            original,
            repair,
            synced: text.clone(),
            seen: text.clone(),
            next_poll: Instant::now(),
            pending: None,
        };
        fs::write(buffer.path(), text).map_err(io_error)?;
        Ok(buffer)
    }
}

#[cfg(test)]
#[path = "buffer_tests.rs"]
mod tests;

pub(super) fn destination(path: &Path) -> Result<PathBuf, Error> {
    let source = Source::rust(path.display().to_string());
    let error = |e: std::io::Error| Error::new(&source, e.to_string());
    let absolute = std::path::absolute(path).map_err(error)?;
    let mut ancestor = absolute.as_path();
    loop {
        match fs::canonicalize(ancestor) {
            Ok(mut base) => {
                for component in absolute.strip_prefix(ancestor).unwrap().components() {
                    match component {
                        std::path::Component::ParentDir => {
                            base.pop();
                        }
                        std::path::Component::CurDir => (),
                        component => base.push(component.as_os_str()),
                    }
                }
                return Ok(base);
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                ancestor = ancestor.parent().ok_or_else(|| error(e))?;
            }
            Err(e) => return Err(error(e)),
        }
    }
}
