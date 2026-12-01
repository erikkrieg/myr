use super::*;

impl ApplicationDefinition {
    /// Save only `app.theme`, preserving other settings and comments.
    /// Validates the latest file before an atomic write; previews must not call this.
    pub fn save_theme(&self, path: impl AsRef<Path>, name: &str) -> Result<Reload, Error> {
        self.save_app_string(path.as_ref(), "theme", name)
    }
    /// Save the navigation profile without replacing sibling settings or comments.
    pub fn save_navigation_keys(
        &self,
        path: impl AsRef<Path>,
        keys: crate::focus::NavigationKeys,
    ) -> Result<Reload, Error> {
        self.save_app_string(path.as_ref(), "navigationKeys", keys.name())
    }
    fn save_app_string(&self, path: &Path, key: &str, value: &str) -> Result<Reload, Error> {
        let path = buffer::destination(path)?;
        let source = Source::rust(path.display().to_string());
        let io_error = |error: std::io::Error| Error::new(&source, error.to_string());
        let original = match fs::metadata(&path) {
            Ok(_) => Some(parser::read_text(&path)?),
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
        let reload = self.reload_document(document)?;
        if original.as_deref() != Some(&text) {
            write_config(&path, original.as_deref(), &text).map_err(io_error)?;
        }
        Ok(reload)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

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
