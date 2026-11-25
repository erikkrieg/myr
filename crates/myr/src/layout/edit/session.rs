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
    /// Retain drafts across restarts in an application-selected private directory.
    pub fn with_recovery(directory: impl Into<PathBuf>) -> Self {
        Self {
            recovery: Some(directory.into()),
            ..Self::default()
        }
    }
    /// An existing draft may be reopened with the same scoped command or discarded explicitly.
    pub fn recovery_path(&self) -> Option<PathBuf> {
        self.recovery
            .as_ref()
            .map(|p| p.join("ui.myr"))
            .filter(|p| p.exists())
    }
    pub fn active(&self) -> bool {
        self.active
    }
    pub fn buffer(&self) -> Option<&EditBuffer> {
        self.buffer.as_ref()
    }
    pub fn open(
        &mut self,
        application: &ApplicationDefinition,
        path: &Path,
        scope: EditScope,
        context: Option<&str>,
        editor: &str,
    ) -> Result<(), Error> {
        let source = Source::rust(path.display().to_string());
        if self.active {
            return Err(Error::new(&source, "An external editor is already open"));
        }
        crate::editor::command_at(editor, path, 1, 1)
            .map_err(|e| Error::new(&source, e.to_string()))?;
        if let Some(buffer) = &self.buffer
            && (buffer.scope() != &scope || buffer.destination != buffer::destination(path)?)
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
                Some(root) => application.prepare_recoverable_buffer(path, scope, context, root)?,
                None => application.prepare_buffer(path, scope, context)?,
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
    pub fn take_command(&mut self) -> Option<std::process::Command> {
        self.command.take()
    }
    pub fn poll(&mut self, application: &ApplicationDefinition) -> Option<Result<bool, Error>> {
        if self.active {
            self.buffer.as_mut()?.poll(application)
        } else {
            None
        }
    }
    pub fn finish(
        &mut self,
        application: &ApplicationDefinition,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Result<bool, Error> {
        self.active = false;
        self.command = None;
        let Some(buffer) = &mut self.buffer else {
            return Ok(false);
        };
        let source = Source::rust(buffer.path().display().to_string());
        let changed = match buffer.sync(application) {
            Ok(changed) => changed,
            Err(error) => {
                buffer.annotate_error(&error)?;
                return Err(error);
            }
        };
        buffer.clear_recovery()?;
        self.buffer = None;
        let status = result.map_err(|e| Error::new(&source, e.to_string()))?;
        if !status.success() {
            return Err(Error::new(
                &source,
                format!("EDITOR exited with {status}; valid saves were synchronized"),
            ));
        }
        Ok(changed)
    }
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
