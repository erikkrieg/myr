use super::{
    ApplicationDefinition, Configuration, ResolvedScreen, ScreenSession, ScreenSetup,
    catalog::Catalog,
};
use std::{
    error::Error,
    ffi::{OsStr, OsString},
    fs::File,
    io::Write,
    iter::Peekable,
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

    /// Include the flags and examples for this executable in the app's help.
    pub fn tools_help(program: &str) -> String {
        format!(
            "Standalone configuration commands
  {program} --check-config ui.myr
  {program} --export-catalog {program}.json"
        )
    }

    /// Handle a standalone `--check-config PATH` or `--export-catalog PATH`.
    ///
    /// Call this before opening app data or starting any workers. Return early
    /// on `Ok(true)`. Ordinary arguments are left untouched and do not build
    /// the definition. The check runs the app's real settings decoders on the
    /// supplied file and embedded defaults, without shared preferences, a
    /// terminal or a watcher.
    /// Catalog export describes the compiled defaults only.
    ///
    /// # Errors
    ///
    /// Reports invalid arguments, configuration diagnostics and I/O errors.
    /// An existing catalog file is never overwritten.
    pub fn tools(
        args: &mut Peekable<impl Iterator<Item = OsString>>,
        name: &str,
        definition: impl FnOnce() -> Result<ApplicationDefinition, super::Error>,
    ) -> Result<bool, Box<dyn Error>> {
        Self::tools_checked(args, name, definition, |_| Ok(()))
    }

    /// Like [`Self::tools`], also verify the initial screen, bindings and focus.
    /// Pass the setup function used by [`crate::terminal::AppSession::start`].
    /// Routed hosts select their own first visit and use [`Self::tools`].
    pub fn screen_tools(
        args: &mut Peekable<impl Iterator<Item = OsString>>,
        name: &str,
        definition: impl FnOnce() -> Result<ApplicationDefinition, super::Error>,
        setup: impl FnOnce(&ResolvedScreen, bool) -> Result<ScreenSetup, String>,
    ) -> Result<bool, Box<dyn Error>> {
        Self::tools_checked(args, name, definition, |config| {
            ScreenSession::initial(config, true, setup).map(drop)
        })
    }

    fn tools_checked(
        args: &mut Peekable<impl Iterator<Item = OsString>>,
        name: &str,
        definition: impl FnOnce() -> Result<ApplicationDefinition, super::Error>,
        check: impl FnOnce(&Configuration) -> Result<(), super::Error>,
    ) -> Result<bool, Box<dyn Error>> {
        if let Some(path) = standalone_path(args, "--check-config")? {
            let checked = definition()
                .and_then(|app| app.validate_file(super::ConfigFiles::isolated(path)))
                .map_err(|error| error.to_string())?;
            check(&checked.configuration).map_err(|error| error.to_string())?;
            for warning in &checked.document.warnings {
                eprintln!("{warning}");
            }
            println!("Valid configuration for {name}");
            return Ok(true);
        }
        Self::export_catalog(args, || Ok(definition()?.tooling_catalog(name)?))
    }

    /// Handle a standalone `--export-catalog PATH` before parsing other arguments.
    /// Pass `std::env::args_os().skip(1).peekable()` by mutable reference.
    ///
    /// If the first argument is different, returns `Ok(false)` without consuming
    /// arguments or building the catalog. Otherwise, validates the arguments and
    /// the app's [catalog](Catalog::to_json) before creating a new file. Paths
    /// need not be UTF-8. Prefix a leading hyphen with `./` to distinguish it
    /// from a flag. Existing files are never overwritten.
    /// On `Ok(true)`, exit before starting the TUI.
    pub fn export_catalog(
        args: &mut Peekable<impl Iterator<Item = OsString>>,
        build_catalog: impl FnOnce() -> Result<Catalog, Box<dyn Error>>,
    ) -> Result<bool, Box<dyn Error>> {
        let Some(path) = standalone_path(args, "--export-catalog")? else {
            return Ok(false);
        };
        let json = build_catalog()?.to_json()?;
        File::create_new(path)?.write_all(json.as_bytes())?;
        Ok(true)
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

fn standalone_path(
    args: &mut Peekable<impl Iterator<Item = OsString>>,
    flag: &str,
) -> Result<Option<PathBuf>, String> {
    if args.next_if(|arg| arg == flag).is_none() {
        return Ok(None);
    }
    let path = args
        .next()
        .filter(|path| !path.is_empty())
        .ok_or_else(|| format!("{flag} requires a path"))?;
    if path.as_encoded_bytes().starts_with(b"-") || args.next().is_some() {
        return Err(format!("Expected {flag} PATH alone"));
    }
    Ok(Some(path.into()))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn definition() -> Result<ApplicationDefinition, super::super::Error> {
        use crate::{focus::PaneId, layout, logs::LogPane};

        let panes = layout::PaneCatalog::new(vec![LogPane::spec("logs", PaneId("logs"))])?;
        layout::parse("app.myr", "screen home [logs]")?.application(&panes)
    }

    fn catalog() -> Result<Catalog, Box<dyn Error>> {
        Ok(definition()?.tooling_catalog("Log viewer")?)
    }

    #[test]
    fn tools_check_the_real_definition_without_changing_the_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("local.myr");
        let check = || {
            let mut args = [
                OsString::from("--check-config"),
                path.clone().into_os_string(),
            ]
            .into_iter()
            .peekable();
            ConfigArgs::tools(&mut args, "Logs", definition)
        };
        assert!(check().is_err());
        assert!(!path.exists());
        std::fs::write(&path, "pane logs { title: 'Events' }").unwrap();
        assert!(check().unwrap());
        let invalid = "screen home [unknown]";
        std::fs::write(&path, invalid).unwrap();
        let error = check().unwrap_err().to_string();
        assert!(
            error.contains("local.myr") && error.contains("unknown"),
            "{error}"
        );
        assert_eq!(std::fs::read_to_string(path).unwrap(), invalid);
    }

    #[test]
    fn standalone_checks_share_the_hosts_start_screen_and_focus_rules() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("ui.myr");
        let error = |source: &str| {
            std::fs::write(&path, source).unwrap();
            let mut args = [
                OsString::from("--check-config"),
                path.clone().into_os_string(),
            ]
            .into_iter()
            .peekable();
            ConfigArgs::screen_tools(&mut args, "Logs", definition, |_, has_config| {
                assert!(has_config);
                Err("No task panes".into())
            })
            .unwrap_err()
            .to_string()
        };
        assert!(error("screen other [logs]").contains("app.startScreen"));
        assert!(error("").contains("No task panes"));
    }

    #[test]
    fn tools_reject_mixed_options_before_building_anything() {
        for flag in ["--check-config", "--export-catalog"] {
            let mut args = [flag, "ui.myr", "--demo"]
                .map(OsString::from)
                .into_iter()
                .peekable();
            assert!(ConfigArgs::tools(&mut args, "Logs", || panic!()).is_err());
        }
    }

    #[test]
    fn ordinary_startup_leaves_arguments_and_catalog_alone() {
        for input in [&[][..], &["--config", "my settings.myr"], &["--demo"]] {
            let mut args = input.iter().map(OsString::from).peekable();
            assert!(!ConfigArgs::tools(&mut args, "Logs", || panic!()).unwrap());
            assert!(args.eq(input.iter().map(OsString::from)));
        }
    }

    #[test]
    fn export_requires_one_path_before_building_a_catalog() {
        for input in [
            &["--export-catalog"][..],
            &["--export-catalog", ""],
            &["--export-catalog", "--demo"],
            &["--export-catalog", "catalog.json", "--no-config"],
        ] {
            let mut args = input.iter().map(OsString::from).peekable();
            assert!(ConfigArgs::export_catalog(&mut args, || panic!()).is_err());
        }
    }

    #[test]
    fn export_validates_before_creating_and_never_replaces_a_file() {
        let dir = tempfile::tempdir().unwrap();
        #[cfg(target_os = "linux")]
        let name = {
            use std::os::unix::ffi::OsStrExt;
            OsStr::from_bytes(b"app catalog\xff.json")
        };
        #[cfg(not(target_os = "linux"))]
        let name = "app catalog.json";
        let path = dir.path().join(name);
        let args = || {
            [
                OsString::from("--export-catalog"),
                path.as_os_str().to_owned(),
            ]
            .into_iter()
            .peekable()
        };
        let mut invalid = catalog().unwrap();
        invalid.application.clear();
        assert!(ConfigArgs::export_catalog(&mut args(), || Ok(invalid)).is_err());
        assert!(!path.exists());

        assert!(ConfigArgs::export_catalog(&mut args(), catalog).unwrap());
        assert_eq!(Catalog::read(&path).unwrap().application, "Log viewer");
        std::fs::write(&path, "keep").unwrap();
        let error = ConfigArgs::export_catalog(&mut args(), catalog).unwrap_err();
        assert_eq!(
            error.downcast_ref::<std::io::Error>().unwrap().kind(),
            std::io::ErrorKind::AlreadyExists
        );
        assert_eq!(std::fs::read_to_string(&path).unwrap(), "keep");
    }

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
