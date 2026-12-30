use crate::layout::{ConfigArgs, Error, Preferences, parse, parser::read_text};
use std::path::{Path, PathBuf};

/// The writable application file and an optional, read-only preferences file.
///
/// Converting a path with `ConfigFiles::from` enables shared preferences only for
/// `<config-root>/<app>/ui.myr` paths such as those produced by [`ConfigArgs::new`].
/// Use [`Self::isolated`] to disable discovery or set both fields explicitly.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConfigFiles {
    /// The app's user overrides, including layout and custom settings.
    pub app: PathBuf,
    /// Optional `app` preferences shared across applications. A missing file is empty.
    pub preferences: Option<PathBuf>,
}

impl<P: AsRef<Path>> From<P> for ConfigFiles {
    fn from(path: P) -> Self {
        Self::discover(path.as_ref(), Self::shared_path())
    }
}

impl From<&ConfigFiles> for ConfigFiles {
    fn from(files: &ConfigFiles) -> Self {
        files.clone()
    }
}

impl ConfigFiles {
    /// Select just the application file, even at its standard location.
    pub fn isolated(path: impl AsRef<Path>) -> Self {
        Self {
            app: path.as_ref().to_owned(),
            preferences: None,
        }
    }

    /// Return `myr/preferences.myr` under `XDG_CONFIG_HOME` or `$HOME/.config`.
    /// Returns `None` when neither variable names a directory.
    pub fn shared_path() -> Option<PathBuf> {
        ConfigArgs::new("myr")
            .path
            .map(|path| path.with_file_name("preferences.myr"))
    }

    fn discover(app: &Path, shared: Option<PathBuf>) -> Self {
        let preferences = shared.filter(|shared| {
            app.ends_with("ui.myr")
                && app.parent().and_then(Path::file_name).is_some()
                && app.parent().and_then(Path::parent) == shared.parent().and_then(Path::parent)
        });
        Self {
            app: app.to_owned(),
            preferences,
        }
    }

    pub(in crate::layout) fn preferences_text(&self) -> Result<Option<String>, Error> {
        self.preferences
            .as_deref()
            .filter(|path| !matches!(path.try_exists(), Ok(false)))
            .map(read_text)
            .transpose()
    }

    pub(in crate::layout) fn parse_preferences(
        &self,
        text: Option<&str>,
    ) -> Result<Preferences, Error> {
        let (Some(path), Some(text)) = (&self.preferences, text) else {
            return Ok(Preferences::default());
        };
        let document = parse(&path.display().to_string(), text)?;
        Preferences::from_overrides(&document.overrides)
    }

    /// Read the shared layer alone, preserving paths and spans in diagnostics.
    pub fn read_preferences(&self) -> Result<Preferences, Error> {
        self.parse_preferences(self.preferences_text()?.as_deref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_is_limited_to_standard_application_paths() {
        let shared = PathBuf::from("root/myr/preferences.myr");
        let discover = |app: &str| ConfigFiles::discover(Path::new(app), Some(shared.clone()));
        assert_eq!(
            discover("root/notes/ui.myr").preferences.as_ref(),
            Some(&shared)
        );
        for custom in [
            "ui.myr",
            "root/ui.myr",
            "root/../ui.myr",
            "other/notes/ui.myr",
            "root/notes/custom.myr",
            "root/notes/test/ui.myr",
        ] {
            assert_eq!(discover(custom), ConfigFiles::isolated(custom));
        }
        assert_eq!(
            ConfigFiles::discover(Path::new("root/notes/ui.myr"), None).preferences,
            None
        );
    }
}
