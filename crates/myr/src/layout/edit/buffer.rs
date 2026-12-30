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
    pub(super) temporary: tempfile::TempDir,
    pub(super) recovery: Option<super::recovery::Recovery>,
    // Resolve palette references beside the declaration, but replace the symlink target.
    pub(super) files: ConfigFiles,
    pub(super) destination: PathBuf,
    pub(super) preferences: Option<super::recovery::PreferenceSource>,
    pub(super) scope: EditScope,
    pub(super) original: Option<String>,
    pub(super) synced: String,
    pub(super) repair: bool,
    pub(super) seen: String,
    pub(super) next_poll: Instant,
    pub(super) pending: Option<(String, Instant)>,
}
impl EditBuffer {
    /// Return the private draft's path. Keep the buffer alive while the editor uses it.
    pub fn path(&self) -> PathBuf {
        match &self.recovery {
            Some(recovery) => recovery.path(),
            None => self.temporary.path().join("ui.myr"),
        }
    }
    /// Borrow the scope that limits which declarations the draft can change.
    pub fn scope(&self) -> &EditScope {
        &self.scope
    }
    /// Build a command to edit the draft without launching it. Direct Neovim launches
    /// use bundled highlighting unless `TUI_EDITOR_HIGHLIGHT=0`. Returns an error if
    /// the command is malformed, recovery checks fail, or highlighting setup fails.
    pub fn command(&self, editor: &str) -> std::io::Result<std::process::Command> {
        self.verify_session().map_err(std::io::Error::other)?;
        let setting = std::env::var_os("TUI_EDITOR_HIGHLIGHT");
        super::neovim::command(self, editor, setting.as_deref())
    }
    pub(super) fn read_draft(&self) -> Result<String, Error> {
        if let Some(recovery) = &self.recovery {
            recovery.verify_draft()?;
        }
        parser::read_text(&self.path())
    }
    /// Add diagnostics only after the editor closes, never while it may be writing.
    pub fn annotate_error(&mut self, error: &Error) -> Result<(), Error> {
        self.verify_session()?;
        let text = self.read_draft()?;
        let (header, mut body) = text
            .strip_prefix(reference::HEADER)
            .map_or(("", text.as_str()), |body| (reference::HEADER, body));
        while body.starts_with("// config-error: ") {
            body = body.split_once('\n').map_or("", |(_, rest)| rest);
        }
        let diagnostic = error.to_string().replace(['\n', '\r'], " ");
        let annotated = format!("{header}// config-error: {diagnostic}\n{body}");
        write_config(&self.path(), Some(&text), &annotated)
            .map_err(|e| Error::new(&error.source, e.to_string()))
    }
    /// Compare the draft text with the last synchronized text. Returns `false` for
    /// both unchanged and unreadable drafts. Use `sync` to report read errors.
    pub fn has_unsynced_changes(&self) -> bool {
        self.read_draft().is_ok_and(|text| text != self.synced)
    }
    /// Check for saves at most once every 250 ms. Two consecutive checks must see
    /// the same new text before `poll` attempts a sync. Returns `None` while waiting,
    /// `Some(Err(_))` on read or sync failure, or `Some(Ok(changed))` where `changed`
    /// indicates whether the sync wrote the user file.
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
        let text = match self.read_draft() {
            Ok(text) if text == self.seen => {
                self.pending = None;
                return None;
            }
            Ok(text) => text,
            Err(error) => {
                self.pending = None;
                return Some(Err(error));
            }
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
    /// Sync now, validating changes against `application` before writing the user file.
    /// Returns `true` if this call wrote the file. Invalid edits, changes outside the
    /// scope, and write conflicts leave the draft available for correction.
    pub fn sync(&mut self, application: &ApplicationDefinition) -> Result<bool, Error> {
        let text = self.read_draft()?;
        self.seen.clone_from(&text);
        self.sync_text(application, &text)
    }
    fn sync_text(
        &mut self,
        application: &ApplicationDefinition,
        text: &str,
    ) -> Result<bool, Error> {
        self.verify_preferences()?;
        if text == self.synced {
            return Ok(false);
        }
        let source = Source::rust(self.path().display().to_string());
        let clean = reference::clean(text);
        let draft = parse(&source.name, &clean)?;
        let preferences = self.files.read_preferences()?;
        let candidate = if self.repair {
            draft.text.clone()
        } else {
            let before = parse(&source.name, &reference::clean(&self.synced))?;
            delta::merge(
                application,
                &preferences,
                self.original.as_deref().unwrap_or(""),
                &before,
                &draft,
                &self.scope,
            )?
        };
        let document = parse(&self.files.app.display().to_string(), &candidate)?;
        application.resolve_with_preferences(&preferences, &document.overrides)?;
        let changed = self.original.as_deref().unwrap_or("") != candidate;
        if changed {
            self.files.verify_destination(&self.destination)?;
        }
        self.checkpoint(Some((
            if changed {
                Some(candidate.clone())
            } else {
                self.original.clone()
            },
            text.to_owned(),
        )))?;
        if changed {
            if let Err(error) =
                write_config(&self.destination, self.original.as_deref(), &candidate)
            {
                // A failed publication must not be mistaken for a committed save on restart.
                self.checkpoint(None)?;
                return Err(Error::new(
                    &source,
                    format!("{error}; draft retained in {}", self.path().display()),
                ));
            }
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
        files: impl Into<ConfigFiles>,
        scope: EditScope,
        context: Option<&str>,
    ) -> Result<EditBuffer, Error> {
        let files = files.into().absolute()?;
        let destination = files.edit_destination()?;
        let buffer = self.new_edit_buffer(files, destination, scope, context)?;
        fs::write(buffer.path(), &buffer.synced).map_err(|e| {
            Error::new(
                &Source::rust(buffer.files.app.display().to_string()),
                e.to_string(),
            )
        })?;
        Ok(buffer)
    }

    pub(super) fn new_edit_buffer(
        &self,
        files: ConfigFiles,
        destination: PathBuf,
        scope: EditScope,
        context: Option<&str>,
    ) -> Result<EditBuffer, Error> {
        let source = Source::rust(files.app.display().to_string());
        let io_error = |e: std::io::Error| Error::new(&source, e.to_string());
        let original = match fs::metadata(&destination) {
            Ok(_) => Some(parser::read_text(&destination)?),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => None,
            Err(e) => return Err(io_error(e)),
        };
        let mut repair = false;
        let preference_source = files.preference_source()?;
        let preferences = files.read_preferences()?;
        let validated =
            parse(&source.name, original.as_deref().unwrap_or("")).and_then(|document| {
                self.resolve_with_preferences(&preferences, &document.overrides)?;
                Ok(document)
            });
        let text = match validated {
            Ok(document) => reference::render(self, &preferences, &document, &scope, context)?,
            Err(_) if scope == EditScope::File => {
                repair = true;
                format!("{}{}", reference::HEADER, original.as_deref().unwrap_or(""))
            }
            Err(mut error) => {
                error
                    .message
                    .push_str("; use :editConfig to repair the configuration in a buffer");
                return Err(error);
            }
        };
        Ok(EditBuffer {
            temporary: temporary().map_err(io_error)?,
            recovery: None,
            files,
            destination,
            preferences: preference_source,
            scope,
            original,
            repair,
            synced: text.clone(),
            seen: text,
            next_poll: Instant::now(),
            pending: None,
        })
    }
}

impl ConfigFiles {
    pub(super) fn absolute(self) -> Result<Self, Error> {
        Ok(Self {
            app: absolute(&self.app)?,
            preferences: self.preferences.as_deref().map(absolute).transpose()?,
        })
    }
}

pub(super) fn temporary() -> std::io::Result<tempfile::TempDir> {
    let directory = tempfile::Builder::new()
        .prefix("tui-config-edit-")
        .tempdir()?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(directory.path(), fs::Permissions::from_mode(0o700))?;
    }
    Ok(directory)
}

#[cfg(test)]
#[path = "buffer_tests.rs"]
mod tests;

pub(super) fn absolute(path: &Path) -> Result<PathBuf, Error> {
    std::path::absolute(path)
        .map_err(|e| Error::new(&Source::rust(path.display().to_string()), e.to_string()))
}

pub(super) fn destination(path: &Path) -> Result<PathBuf, Error> {
    resolve_destination(&absolute(path)?, 40)
        .map_err(|e| Error::new(&Source::rust(path.display().to_string()), e.to_string()))
}

fn resolve_destination(path: &Path, links_left: u8) -> std::io::Result<PathBuf> {
    let mut ancestor = path;
    let mut base = loop {
        match fs::canonicalize(ancestor) {
            Ok(base) => break base,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                // A dangling link still reserves its target, including missing parents.
                if ancestor.is_symlink() {
                    if links_left == 0 {
                        return Err(std::io::Error::other("Too many symbolic links"));
                    }
                    let target = ancestor.with_file_name(fs::read_link(ancestor)?);
                    break resolve_destination(&target, links_left - 1)?;
                }
                ancestor = ancestor.parent().ok_or(e)?;
            }
            Err(e) => return Err(e),
        }
    };
    for component in path.strip_prefix(ancestor).unwrap().components() {
        match component {
            std::path::Component::ParentDir => {
                base.pop();
            }
            std::path::Component::CurDir => (),
            component => base.push(component.as_os_str()),
        }
    }
    Ok(base)
}
