use std::{
    ffi::{OsStr, OsString},
    path::PathBuf,
};

/// Optional command-line policy for the user layout. Pass the resulting
/// [`path`](Self::path) to [`ConfigRuntime::watched`](super::ConfigRuntime::watched).
/// Applications parse their own arguments and choose which other files to read.
#[derive(Clone, Debug)]
pub struct ConfigArgs {
    /// Selected override path, or `None` for embedded configuration only.
    pub path: Option<PathBuf>,
}

impl ConfigArgs {
    /// Look for `<app>/ui.myr` in `XDG_CONFIG_HOME`, falling back to
    /// `$HOME/.config`. Supply the app's directory name, such as `"notes"`.
    /// Without either environment variable the default is no file.
    pub fn new(app: &str) -> Self {
        Self::from_dirs(
            app,
            std::env::var_os("XDG_CONFIG_HOME"),
            std::env::var_os("HOME"),
        )
    }

    fn from_dirs(app: &str, xdg: Option<OsString>, home: Option<OsString>) -> Self {
        let path = xdg
            .filter(|p| !p.is_empty())
            .map(PathBuf::from)
            .or_else(|| {
                home.filter(|p| !p.is_empty())
                    .map(|p| PathBuf::from(p).join(".config"))
            })
            .map(|dir| dir.join(app).join("ui.myr"));
        Self { path }
    }

    /// Handle `--config PATH` or `--no-config` in the caller's argument loop.
    /// The last flag wins. Return false without touching `rest` for any other
    /// argument. A missing path is an error. Paths need not be UTF-8.
    pub fn consume(
        &mut self,
        arg: &OsStr,
        rest: &mut impl Iterator<Item = OsString>,
    ) -> Result<bool, &'static str> {
        if arg == "--config" {
            self.path = Some(rest.next().ok_or("--config requires a path")?.into());
        } else if arg == "--no-config" {
            self.path = None;
        } else {
            return Ok(false);
        }
        Ok(true)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn user_layout_uses_the_first_available_config_directory() {
        let path = |xdg: Option<&str>, home: Option<&str>| {
            ConfigArgs::from_dirs("notes", xdg.map(Into::into), home.map(Into::into)).path
        };
        assert_eq!(
            path(Some("prefs"), Some("home")),
            Some("prefs/notes/ui.myr".into())
        );
        assert_eq!(
            path(Some(""), Some("home")),
            Some("home/.config/notes/ui.myr".into())
        );
        assert_eq!(path(None, None), None);
    }

    #[test]
    fn app_and_config_flags_can_interleave_without_losing_paths() {
        let mut config = ConfigArgs::from_dirs("notes", None, Some("home".into()));
        #[cfg(unix)]
        let path = {
            use std::os::unix::ffi::OsStringExt;
            OsString::from_vec(b"my\xff.myr".to_vec())
        };
        #[cfg(not(unix))]
        let path = OsString::from("my settings.myr");
        let mut rest = [path.clone(), OsString::from("--demo")].into_iter();
        assert!(!config.consume("--input".as_ref(), &mut rest).unwrap());
        assert!(config.consume("--no-config".as_ref(), &mut rest).unwrap());
        assert_eq!(config.path, None);
        assert!(config.consume("--config".as_ref(), &mut rest).unwrap());
        assert_eq!(config.path, Some(PathBuf::from(path)));
        assert_eq!(rest.next().unwrap(), "--demo");
        assert!(config.consume("--config".as_ref(), &mut rest).is_err());
        assert!(config.path.is_some());
    }
}
