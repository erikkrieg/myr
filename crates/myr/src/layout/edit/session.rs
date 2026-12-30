use super::*;

/// Shared editor lifecycle; applications retain scope selection and error presentation.
#[derive(Default)]
pub struct ConfigEditor {
    buffer: Option<EditBuffer>,
    command: Option<std::process::Command>,
    active: bool,
    recovery: Option<PathBuf>,
}
impl ConfigEditor {
    /// Use a dedicated private directory, initially empty and separate from the destination.
    pub fn with_recovery(directory: impl Into<PathBuf>) -> Self {
        Self {
            recovery: Some(directory.into()),
            ..Self::default()
        }
    }
    /// An existing draft may be reopened with the same scoped command or discarded explicitly.
    pub fn recovery_path(&self) -> Option<PathBuf> {
        let root = self.recovery.as_ref()?;
        if let Some(buffer) = &self.buffer {
            return Some(buffer.path());
        }
        super::recovery::retained_path(root)
    }
    /// Return `true` from a successful `open` until `finish`. Taking the command
    /// keeps the request active.
    pub fn active(&self) -> bool {
        self.active
    }
    /// Borrow the loaded draft, including one retained for retry after an error.
    pub fn buffer(&self) -> Option<&EditBuffer> {
        self.buffer.as_ref()
    }
    /// Prepare a draft for the app file and queue `editor` for `take_command`.
    /// For pane defaults, `context` names the screen shown in the draft's guidance.
    ///
    /// Reopening a retained draft requires the same destination, scope and preferences.
    /// Returns an error for an active request, malformed command or preparation failure.
    pub fn open(
        &mut self,
        application: &ApplicationDefinition,
        files: impl Into<ConfigFiles>,
        scope: EditScope,
        context: Option<&str>,
        editor: &str,
    ) -> Result<(), Error> {
        let files = files.into().absolute()?;
        let path = &files.app;
        let source = Source::rust(path.display().to_string());
        if self.active {
            return Err(Error::new(&source, "An external editor is already open"));
        }
        crate::editor::command_at(editor, path, 1, 1)
            .map_err(|e| Error::new(&source, e.to_string()))?;
        if let Some(buffer) = &self.buffer
            && (buffer.scope() != &scope
                || buffer.destination != files.edit_destination()?
                || buffer.files.preferences != files.preferences)
        {
            return Err(Error::new(
                &source,
                format!(
                    "Unsynced configuration draft for {:?}; reopen that scope or use :discardConfig",
                    buffer.scope()
                ),
            ));
        }
        if self.buffer.is_none() {
            self.buffer = Some(match &self.recovery {
                Some(root) => {
                    application.prepare_recoverable_buffer(files, scope, context, root)?
                }
                None => application.prepare_buffer(files, scope, context)?,
            });
        }
        self.command = Some(
            self.buffer
                .as_ref()
                .unwrap()
                .command(editor)
                .map_err(|e| Error::new(&source, e.to_string()))?,
        );
        self.active = true;
        Ok(())
    }
    /// Take the queued command once. Pass its exit status or launch error to `finish`.
    pub fn take_command(&mut self) -> Option<std::process::Command> {
        self.command.take()
    }
    /// Check an active editor for stable saves. `None` means there is no update.
    /// A successful result reports whether the user file changed. A failed save
    /// leaves the editor active for corrections.
    pub fn poll(&mut self, application: &ApplicationDefinition) -> Option<Result<bool, Error>> {
        if self.active {
            self.buffer.as_mut()?.poll(application)
        } else {
            None
        }
    }
    /// End the request and report whether the final sync wrote the user file.
    /// An inactive session returns `Ok(false)`. Earlier live saves stay in effect.
    ///
    /// A launch error retains the draft without syncing. A nonzero exit still syncs
    /// valid changes before returning an error. A failed sync retains the draft for retry.
    /// The floating runner reports status 126 or 127 as a launch error because
    /// the launcher can return either code before the editor starts.
    pub fn finish(
        &mut self,
        application: &ApplicationDefinition,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Result<bool, Error> {
        if !self.active {
            return Ok(false);
        }
        self.active = false;
        self.command = None;
        let Some(buffer) = &mut self.buffer else {
            return Ok(false);
        };
        let source = Source::rust(buffer.path().display().to_string());
        let status = result.map_err(|error| {
            Error::new(
                &source,
                format!("Draft retained. Retry the same edit command. EDITOR error: {error}"),
            )
        })?;
        let changed = match buffer.sync(application) {
            Ok(changed) => changed,
            Err(error) => {
                buffer.annotate_error(&error)?;
                return Err(error);
            }
        };
        if buffer.read_draft()? != buffer.synced {
            return Err(Error::new(
                &source,
                "Draft changed during synchronization. Retry the same edit command.",
            ));
        }
        buffer.clear_recovery()?;
        self.buffer = None;
        if !status.success() {
            return Err(Error::new(
                &source,
                format!("EDITOR exited with {status}; valid saves were synchronized"),
            ));
        }
        Ok(changed)
    }
    /// Discard the retained draft and its recovery data. Earlier saves stay in effect.
    /// Returns an error if the editor is active or recovery cleanup fails.
    pub fn discard(&mut self) -> Result<(), Error> {
        if self.active {
            return Err(Error::new(
                &Source::rust("configuration editor"),
                "Close the external editor before discarding its draft",
            ));
        }
        if let Some(buffer) = &self.buffer {
            buffer.clear_recovery()?;
        } else if let Some(root) = &self.recovery {
            super::recovery::discard(root)?;
        }
        self.buffer = None;
        self.command = None;
        Ok(())
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::os::unix::process::ExitStatusExt;

    #[test]
    fn launch_failure_preserves_recovered_draft_and_destination_until_successful_retry() {
        let app = super::super::tests::application();
        for original in [None, Some("// keep\r\npane table {title:'Unchanged'}\r\n")] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("user.myr");
            let root = dir.path().join("recovery");
            if let Some(text) = original {
                fs::write(&path, text).unwrap();
            }
            let buffer = app
                .prepare_recoverable_buffer(&path, EditScope::Application, None, &root)
                .unwrap();
            let draft = buffer.path();
            let edit = "app {startScreen:'Overview'}";
            fs::write(&draft, edit).unwrap();
            drop(buffer);
            let metadata = fs::read(root.join("state.json")).unwrap();

            let mut editor = ConfigEditor::with_recovery(&root);
            editor
                .open(&app, &path, EditScope::Application, None, "missing-editor")
                .unwrap();
            let error = editor
                .finish(&app, Err(std::io::ErrorKind::NotFound.into()))
                .unwrap_err();
            assert!(error.message.contains("Retry the same edit command"));
            assert!(!editor.active());
            assert!(editor.take_command().is_none());
            assert_eq!(editor.recovery_path().as_ref(), Some(&draft));
            let success = std::process::ExitStatus::from_raw(0);
            assert!(!editor.finish(&app, Ok(success)).unwrap());
            drop(editor);
            assert_eq!(fs::read(root.join("state.json")).unwrap(), metadata);
            assert_eq!(fs::read_to_string(&draft).unwrap(), edit);
            match original {
                Some(text) => assert_eq!(fs::read_to_string(&path).unwrap(), text),
                None => assert!(!path.exists()),
            }

            let mut retry = ConfigEditor::with_recovery(&root);
            retry
                .open(&app, &path, EditScope::Application, None, "unused-editor")
                .unwrap();
            assert_eq!(retry.buffer().unwrap().read_draft().unwrap(), edit);
            assert!(retry.finish(&app, Ok(success)).unwrap());
            assert!(retry.recovery_path().is_none());
            assert!(!draft.exists());
            let saved = fs::read_to_string(&path).unwrap();
            assert!(saved.starts_with(original.unwrap_or_default()));
            assert_eq!(saved.matches("startScreen").count(), 1);
            assert_eq!(
                app.validate_file(&path)
                    .unwrap()
                    .configuration
                    .start_screen()
                    .unwrap()
                    .name(),
                "Overview"
            );
        }
    }

    #[test]
    fn errors_reopen_the_same_buffer_and_scope_changes_require_explicit_discard() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        let scope = EditScope::Pane("table".into());
        let mut editor = ConfigEditor::default();
        editor
            .open(
                &app,
                &path,
                scope.clone(),
                Some("Overview"),
                "unused-editor",
            )
            .unwrap();
        let buffer = editor.buffer().unwrap().path();
        assert!(editor.discard().is_err());
        fs::write(&buffer, "pane table {border:'invalid'}").unwrap();
        assert!(
            editor
                .finish(&app, Ok(std::process::ExitStatus::from_raw(0)))
                .is_err()
        );
        assert!(!path.exists());
        assert!(
            fs::read_to_string(&buffer)
                .unwrap()
                .contains("config-error:")
        );
        assert!(
            editor
                .open(&app, &path, EditScope::File, None, "unused-editor")
                .is_err()
        );
        editor
            .open(&app, &path, scope, None, "unused-editor")
            .unwrap();
        assert_eq!(editor.buffer().unwrap().path(), buffer);
        fs::write(buffer, "pane table {border:false}").unwrap();
        assert!(
            editor
                .finish(&app, Ok(std::process::ExitStatus::from_raw(7 << 8)))
                .unwrap_err()
                .message
                .contains("EDITOR exited")
        );
        app.validate_file(path).unwrap();
        assert!(editor.buffer().is_none());
    }
    #[test]
    fn live_save_syncs_without_finishing_the_editor_and_discard_never_changes_the_file() {
        let app = super::super::tests::application();
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        let mut editor = ConfigEditor::default();
        editor
            .open(&app, &path, EditScope::File, None, "unused-editor")
            .unwrap();
        fs::write(editor.buffer().unwrap().path(), "pane table {title:'Live'}").unwrap();
        assert!(editor.poll(&app).is_none());
        std::thread::sleep(std::time::Duration::from_millis(260));
        assert!(editor.poll(&app).unwrap().unwrap());
        assert!(editor.active());
        let saved = fs::read_to_string(&path).unwrap();
        fs::write(editor.buffer().unwrap().path(), "pane table {").unwrap();
        assert!(
            editor
                .finish(&app, Ok(std::process::ExitStatus::from_raw(0)))
                .is_err()
        );
        editor.discard().unwrap();
        assert!(editor.buffer().is_none());
        assert_eq!(fs::read_to_string(path).unwrap(), saved);
    }
}
