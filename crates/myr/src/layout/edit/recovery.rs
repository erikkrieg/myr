use super::*;
use serde::{Deserialize, Serialize};
use std::{
    fs::{File, OpenOptions},
    io::Read,
};

#[derive(Debug)]
pub(super) struct Recovery {
    root: PathBuf,
    _lock: File,
}
#[derive(Serialize, Deserialize)]
struct Metadata {
    version: u32,
    destination: PathBuf,
    scope: EditScope,
    original: Option<String>,
    synced: String,
    repair: bool,
    pending: Option<Pending>,
}
#[derive(Serialize, Deserialize)]
struct Pending {
    original: Option<String>,
    synced: String,
}
impl Recovery {
    fn open(root: &Path) -> Result<Self, Error> {
        let source = Source::rust(root.display().to_string());
        let error = |e: std::io::Error| Error::new(&source, e.to_string());
        if !root.exists() {
            let mut builder = fs::DirBuilder::new();
            builder.recursive(true);
            #[cfg(unix)]
            {
                use std::os::unix::fs::DirBuilderExt;
                builder.mode(0o700);
            }
            builder.create(root).map_err(error)?;
        }
        if fs::symlink_metadata(root)
            .map_err(error)?
            .file_type()
            .is_symlink()
        {
            return Err(Error::new(
                &source,
                "Recovery directory must not be a symlink",
            ));
        }
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            if fs::metadata(root).map_err(error)?.permissions().mode() & 0o077 != 0 {
                return Err(Error::new(
                    &source,
                    "Recovery directory must be private (mode 0700)",
                ));
            }
        }
        for name in ["ui.myr", "state.json", "session.lock"] {
            if fs::symlink_metadata(root.join(name)).is_ok_and(|m| !m.is_file()) {
                return Err(Error::new(
                    &source,
                    format!("Recovery {name} must be a regular file"),
                ));
            }
        }
        let mut options = OpenOptions::new();
        options.create(true).truncate(false).read(true).write(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        let lock = options.open(root.join("session.lock")).map_err(error)?;
        lock.try_lock().map_err(|e| {
            Error::new(
                &source,
                format!("Configuration draft is in use by another app: {e}"),
            )
        })?;
        Ok(Self {
            root: root.into(),
            _lock: lock,
        })
    }
    fn read(&self) -> Result<Option<Metadata>, Error> {
        let path = self.root.join("state.json");
        let source = Source::rust(path.display().to_string());
        let file = match File::open(&path) {
            Ok(file) => file,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(None),
            Err(e) => return Err(Error::new(&source, e.to_string())),
        };
        let mut bytes = vec![];
        file.take(12 * 1024 * 1024 + 1)
            .read_to_end(&mut bytes)
            .map_err(|e| Error::new(&source, e.to_string()))?;
        if bytes.len() > 12 * 1024 * 1024 {
            return Err(Error::new(&source, "Recovery metadata exceeds 12 MiB"));
        }
        let metadata: Metadata = serde_json::from_slice(&bytes).map_err(|e| {
            Error::new(
                &source,
                format!("Invalid recovery metadata: {e}; draft retained"),
            )
        })?;
        if metadata.version != 1 {
            return Err(Error::new(
                &source,
                "Unsupported recovery version; draft retained",
            ));
        }
        Ok(Some(metadata))
    }
    fn write(&self, metadata: &Metadata) -> Result<(), Error> {
        let source = Source::rust(self.root.display().to_string());
        let error = |e: std::io::Error| Error::new(&source, e.to_string());
        let mut temporary = tempfile::NamedTempFile::new_in(&self.root).map_err(error)?;
        serde_json::to_writer(&mut temporary, metadata)
            .map_err(|e| Error::new(&source, e.to_string()))?;
        temporary.as_file().sync_all().map_err(error)?;
        temporary
            .persist(self.root.join("state.json"))
            .map_err(|e| error(e.error))?;
        Ok(())
    }
    fn clear(&self) -> Result<(), Error> {
        match fs::remove_dir_all(self.root.join("neovim")) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => {
                return Err(Error::new(
                    &Source::rust(self.root.display().to_string()),
                    e.to_string(),
                ));
            }
        }
        // Keep the lock inode: unlinking it would let another process take a different lock.
        for name in ["ui.myr", "state.json"] {
            match fs::remove_file(self.root.join(name)) {
                Ok(()) => (),
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
                Err(e) => {
                    return Err(Error::new(
                        &Source::rust(self.root.display().to_string()),
                        e.to_string(),
                    ));
                }
            }
        }
        Ok(())
    }
}
impl EditBuffer {
    pub(super) fn checkpoint(
        &self,
        pending: Option<(Option<String>, String)>,
    ) -> Result<(), Error> {
        if let Some(recovery) = &self.recovery {
            recovery.write(&Metadata {
                version: 1,
                destination: self.destination.clone(),
                scope: self.scope.clone(),
                original: self.original.clone(),
                synced: self.synced.clone(),
                repair: self.repair,
                pending: pending.map(|(original, synced)| Pending { original, synced }),
            })?;
        }
        Ok(())
    }
    pub(super) fn clear_recovery(&self) -> Result<(), Error> {
        if let Some(recovery) = &self.recovery {
            recovery.clear()?;
        }
        Ok(())
    }
}
impl ApplicationDefinition {
    /// Reopen a retained draft or prepare one in a host-selected private directory.
    /// Only one app may edit that directory at a time. Dropping the buffer retains it.
    pub fn prepare_recoverable_buffer(
        &self,
        path: impl AsRef<Path>,
        scope: EditScope,
        context: Option<&str>,
        root: impl AsRef<Path>,
    ) -> Result<EditBuffer, Error> {
        let recovery = Recovery::open(root.as_ref())?;
        let destination = buffer::destination(path.as_ref())?;
        let source = Source::rust(root.as_ref().display().to_string());
        if let Some(mut state) = recovery.read()? {
            if buffer::destination(&state.destination)? != destination || state.scope != scope {
                return Err(Error::new(
                    &source,
                    format!(
                        "Retained draft for {:?} in {}; reopen that scope or use :discardConfig",
                        state.scope,
                        state.destination.display()
                    ),
                ));
            }
            let text = parser::read_text(&recovery.root.join("ui.myr"))?;
            if let Some(pending) = state.pending.take() {
                let current = match parser::read_text(&destination) {
                    Ok(text) => Some(text),
                    Err(_) if !destination.exists() => None,
                    Err(e) => return Err(e),
                };
                if current == pending.original {
                    state.original = pending.original;
                    state.synced = pending.synced;
                    state.repair = false;
                }
            }
            let buffer = EditBuffer {
                directory: recovery.root.clone(),
                _temporary: None,
                recovery: Some(recovery),
                destination,
                scope,
                original: state.original,
                synced: state.synced,
                repair: state.repair,
                seen: text,
                next_poll: std::time::Instant::now(),
                pending: None,
            };
            buffer.checkpoint(None)?;
            return Ok(buffer);
        }
        if recovery.root.join("ui.myr").exists() {
            return Err(Error::new(
                &source,
                "Draft exists without recovery metadata; inspect ui.myr or use :discardConfig",
            ));
        }
        let mut buffer = self.prepare_buffer(&destination, scope, context)?;
        let text = parser::read_text(&buffer.path())?;
        buffer.directory = recovery.root.clone();
        buffer.recovery = Some(recovery);
        let mut file = tempfile::NamedTempFile::new_in(&buffer.directory)
            .map_err(|e| Error::new(&source, e.to_string()))?;
        file.write_all(text.as_bytes())
            .and_then(|_| file.as_file().sync_all())
            .map_err(|e| Error::new(&source, e.to_string()))?;
        file.persist_noclobber(buffer.path())
            .map_err(|e| Error::new(&source, e.to_string()))?;
        buffer.checkpoint(None)?;
        buffer._temporary = None;
        Ok(buffer)
    }
}
pub(super) fn discard(root: &Path) -> Result<(), Error> {
    if root.exists() {
        Recovery::open(root)?.clear()?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn drafts_survive_restart_in_all_scopes_and_conflicts_do_not_overwrite() {
        let app = super::super::tests::application();
        for scope in [
            EditScope::File,
            EditScope::Pane("table".into()),
            EditScope::Screen("Overview".into()),
            EditScope::ScreenPane {
                screen: "Overview".into(),
                pane: "table".into(),
            },
        ] {
            let dir = tempfile::tempdir().unwrap();
            let destination = dir.path().join("user.myr");
            let root = dir.path().join("recovery");
            let buffer = app
                .prepare_recoverable_buffer(&destination, scope.clone(), None, &root)
                .unwrap();
            let path = buffer.path();
            let original = fs::read_to_string(&path).unwrap();
            fs::write(&path, "pane broken {").unwrap();
            assert!(
                app.prepare_recoverable_buffer(&destination, scope.clone(), None, &root)
                    .is_err()
            );
            drop(buffer);
            let mut reopened = app
                .prepare_recoverable_buffer(&destination, scope.clone(), None, &root)
                .unwrap();
            assert_eq!(reopened.path(), path);
            assert!(reopened.sync(&app).is_err());
            assert!(!destination.exists());
            fs::write(&path, original.replace("App default", "Recovered")).unwrap();
            fs::write(
                &destination,
                "// external edit\npane table {title:'External'}",
            )
            .unwrap();
            assert!(reopened.sync(&app).is_err());
            assert!(
                fs::read_to_string(&destination)
                    .unwrap()
                    .contains("External")
            );
            drop(reopened);
            fs::remove_file(&destination).unwrap();
            let mut reopened = app
                .prepare_recoverable_buffer(&destination, scope, None, &root)
                .unwrap();
            assert!(reopened.sync(&app).unwrap());
            assert!(
                fs::read_to_string(&destination)
                    .unwrap()
                    .contains("Recovered")
            );
            reopened.clear_recovery().unwrap();
            assert!(!path.exists());
        }
    }
    #[test]
    fn interrupted_commit_recovers_new_baseline_without_reverting_saved_values() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let destination = dir.path().join("user.myr");
        let root = dir.path().join("recovery");
        let scope = EditScope::Pane("table".into());
        let buffer = app
            .prepare_recoverable_buffer(&destination, scope.clone(), None, &root)
            .unwrap();
        let saved = "pane table {title:'Saved'}";
        buffer
            .checkpoint(Some((Some(saved.into()), saved.into())))
            .unwrap();
        fs::write(&destination, saved).unwrap();
        fs::write(buffer.path(), "pane table {title:'Saved',border:false}").unwrap();
        drop(buffer);
        let mut reopened = app
            .prepare_recoverable_buffer(&destination, scope, None, &root)
            .unwrap();
        assert!(reopened.sync(&app).unwrap());
        let result = fs::read_to_string(&destination).unwrap();
        assert!(result.contains("Saved") && result.contains("false"));
        drop(reopened);
        let mut editor = ConfigEditor::with_recovery(&root);
        assert!(editor.recovery_path().is_some());
        editor.discard().unwrap();
        assert!(editor.recovery_path().is_none());
        assert_eq!(fs::read_to_string(destination).unwrap(), result);
    }
}
