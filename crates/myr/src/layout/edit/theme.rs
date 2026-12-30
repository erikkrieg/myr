use super::*;

impl ApplicationDefinition {
    /// Save only `app.theme`, preserving other settings and comments.
    /// Validates the latest file before an atomic write; previews must not call this.
    pub fn save_theme(&self, files: impl Into<ConfigFiles>, name: &str) -> Result<Reload, Error> {
        self.save_app_string(files.into(), "theme", name)
    }
    /// Save the navigation profile without replacing sibling settings or comments.
    pub fn save_navigation_keys(
        &self,
        files: impl Into<ConfigFiles>,
        keys: crate::focus::NavigationKeys,
    ) -> Result<Reload, Error> {
        self.save_app_string(files.into(), "navigationKeys", keys.name())
    }
    fn save_app_string(&self, files: ConfigFiles, key: &str, value: &str) -> Result<Reload, Error> {
        let source = Source::rust(files.app.display().to_string());
        let destination = files.edit_destination()?;
        let io_error = |error: std::io::Error| Error::new(&source, error.to_string());
        let original = match fs::metadata(&destination) {
            Ok(_) => Some(parser::read_text(&destination)?),
            Err(error) if error.kind() == std::io::ErrorKind::NotFound => None,
            Err(error) => return Err(io_error(error)),
        };
        let document = parse(&source.name, original.as_deref().unwrap_or(""))?;
        let quoted = serde_json::to_string(value).expect("String serialization cannot fail");
        let text = if let Some(app) = &document.overrides.app {
            let options = parser::options_after(&document, &app.source)?
                .expect("Parsed app declaration has settings");
            if let Some(value) = options.optional(key) {
                let mut text = document.text.clone();
                text.replace_range(value.source.bytes.clone(), &quoted);
                text
            } else {
                parser::insert_option(&document, &options, key, &quoted)?
            }
        } else {
            format!(
                "{}{}app {{ {key}: {quoted} }}\n",
                document.text,
                if document.text.is_empty() || document.text.ends_with('\n') {
                    ""
                } else {
                    "\n"
                }
            )
        };
        let document = parse(&source.name, &text)?;
        let reload = self.reload_document(document, &files.read_preferences()?)?;
        if original.as_deref() != Some(&text) {
            files.verify_destination(&destination)?;
            write_config(&destination, original.as_deref(), &text).map_err(io_error)?;
        }
        Ok(reload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(unix)]
    fn linked_config(root: &Path) -> (PathBuf, PathBuf) {
        let target = root.join("stored/ui.myr");
        let link = root.join("profile/ui.myr");
        fs::create_dir(root.join("stored")).unwrap();
        fs::create_dir(root.join("profile")).unwrap();
        fs::write(
            &target,
            "/* 😀 */ app {theme:'dusk',themes:{dusk:{file:'dusk.json5'}}}\n",
        )
        .unwrap();
        fs::write(root.join("stored/dusk.json5"), "{base:'paper'}").unwrap();
        fs::write(root.join("profile/dusk.json5"), "{base:'slate'}").unwrap();
        std::os::unix::fs::symlink(&target, &link).unwrap();
        (link, target)
    }

    #[cfg(unix)]
    #[test]
    fn linked_config_keeps_its_palette_through_edits_recovery_and_theme_saves() {
        use crate::{focus::NavigationKeys, theme::BuiltinTheme};

        let dir = tempfile::tempdir().unwrap();
        let (link, target) = linked_config(dir.path());
        let app = super::super::tests::application();
        let palette = |reload: Reload| reload.configuration.app().theme.value;
        let expected = BuiltinTheme::Slate.palette();
        assert_eq!(palette(app.validate_file(&link).unwrap()), expected);
        assert_eq!(
            palette(app.validate_file(&target).unwrap()),
            BuiltinTheme::Paper.palette()
        );
        let saved = app
            .save_navigation_keys(&link, NavigationKeys::ShiftHjkl)
            .unwrap();
        assert_eq!(saved.document.source, link.display().to_string());
        assert_eq!(palette(saved), expected);

        fs::write(dir.path().join("stored/dusk.json5"), "{").unwrap();
        app.prepare_edit(&link, EditScope::Pane("notes".into()))
            .unwrap();
        let reload = app.validate_file(&link).unwrap();
        assert!(reload.document.overrides.panes.contains_key("notes"));
        let scope = EditScope::Pane("table".into());
        let mut buffer = app.prepare_buffer(&link, scope.clone(), None).unwrap();
        fs::write(buffer.path(), "pane table {title:'First'}").unwrap();
        assert!(buffer.sync(&app).unwrap());
        let recovery = dir.path().join("recovery");
        let open = || app.prepare_recoverable_buffer(&link, scope.clone(), None, &recovery);
        let draft = open().unwrap();
        fs::write(draft.path(), "pane table {title:'Recovered'}").unwrap();
        drop(draft);
        assert!(open().unwrap().sync(&app).unwrap());

        fs::write(dir.path().join("stored/dusk.json5"), "{base:'paper'}").unwrap();
        app.save_theme(&link, "terminal").unwrap();
        assert_eq!(palette(app.save_theme(&link, "dusk").unwrap()), expected);
        assert_eq!(palette(app.validate_file(&link).unwrap()), expected);
        assert_eq!(fs::read_link(&link).unwrap(), target);
        let text = fs::read_to_string(&target).unwrap();
        assert!(text.contains("Recovered") && text.contains("shiftHjkl"));
        assert!(text.contains("file:'dusk.json5'"));
    }

    #[cfg(unix)]
    #[test]
    fn broken_link_side_palette_retains_reference_and_prevents_publication() {
        let dir = tempfile::tempdir().unwrap();
        let (link, target) = linked_config(dir.path());
        let app = super::super::tests::application();
        let original = fs::read_to_string(&target).unwrap();
        let scope = EditScope::Pane("table".into());
        let mut buffer = app.prepare_buffer(&link, scope.clone(), None).unwrap();
        fs::write(buffer.path(), "pane table {title:'Changed'}").unwrap();
        let palette = dir.path().join("profile/dusk.json5");
        fs::write(&palette, "{\n  /* 😀 */ colors:{accent:'#12'}\n}").unwrap();
        for error in [
            app.validate_file(&link).unwrap_err(),
            app.save_theme(&link, "dusk").unwrap_err(),
            app.prepare_buffer(&link, scope.clone(), None).unwrap_err(),
            buffer.sync(&app).unwrap_err(),
        ] {
            assert_eq!(error.source.name, palette.display().to_string());
            assert_eq!(error.source.bytes, 30..35);
            assert_eq!((error.source.line, error.source.column), (2, 26));
            assert_eq!(error.related[0].name, link.display().to_string());
            assert_eq!(error.related[0].bytes, 48..60);
        }
        let opened = app.prepare_edit(&link, scope).unwrap();
        assert_eq!(opened.location.bytes, 48..60);
        assert_eq!(fs::read_link(&link).unwrap(), target);
        assert_eq!(fs::read_to_string(target).unwrap(), original);
        assert!(buffer.has_unsynced_changes());
    }

    #[test]
    fn saves_only_the_theme_and_loads_it_on_the_next_open() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("nested/ui.myr");
        let app = super::super::tests::application();
        app.save_theme(&path, "paper").unwrap();
        assert_eq!(
            fs::read_to_string(&path).unwrap(),
            "app { theme: \"paper\" }\n"
        );
        assert_eq!(
            app.validate_file(&path)
                .unwrap()
                .configuration
                .app()
                .theme_name
                .value,
            "paper"
        );
        for original in [
            "// Keep me\nscreen Overview [table notes]\n",
            "app {/* preferences */}\nscreen Overview [table notes]\n",
            "app { theme: 'lavender' /* current */, themes: {custom:{base:'slate'}} }\nscreen Overview [table notes]\n",
        ] {
            fs::write(&path, original).unwrap();
            let reload = app.save_theme(&path, "slate").unwrap();
            let saved = fs::read_to_string(&path).unwrap();
            assert!(saved.contains("screen Overview [table notes]\n"));
            assert_eq!(reload.configuration.app().theme_name.value, "slate");
            if original.contains("'lavender'") {
                assert_eq!(saved, original.replace("'lavender'", "\"slate\""));
            }
            if original.contains("preferences") {
                assert!(saved.contains("/* preferences */"));
            }
            if original.contains("Keep me") {
                assert!(saved.starts_with("// Keep me\n"));
            }
        }
    }

    #[test]
    fn invalid_or_unavailable_choices_leave_user_configuration_unchanged() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("ui.myr");
        let app = super::super::tests::application();
        for original in ["app {", "app {themes:{missing:{file:'absent.json5'}}}"] {
            fs::write(&path, original).unwrap();
            assert!(app.save_theme(&path, "missing").is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
        let original = "// Relative palette\napp {themes:{dusk:{file:'dusk.json5'}}}\n";
        fs::write(&path, original).unwrap();
        fs::write(directory.path().join("dusk.json5"), "{base:'slate'}").unwrap();
        let reload = app.save_theme(&path, "dusk").unwrap();
        assert_eq!(reload.configuration.app().theme_name.value, "dusk");
        assert!(
            fs::read_to_string(&path)
                .unwrap()
                .contains("file:'dusk.json5'")
        );
    }
}
