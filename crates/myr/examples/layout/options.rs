use super::{App, definitions};
use myr::layout::*;
use std::{io, path::PathBuf};

#[derive(Debug)]
pub struct Preferences {
    pub banner: String,
}

pub fn app_settings() -> SettingsContract {
    SettingsContract::new(
        myr::layout::Options::object([
            ("startScreen", "Overview".into()),
            ("banner", "Layout playground".into()),
        ]),
        |values| {
            Ok(Preferences {
                banner: values.get("banner")?.string()?.value,
            })
        },
    )
}

#[derive(Default)]
pub struct Options {
    user_config: Option<PathBuf>,
    no_user_config: bool,
    no_watch: bool,
    rust_defaults: bool,
    pub help: bool,
    pub check: bool,
}
impl Options {
    pub fn parse(args: impl IntoIterator<Item = String>) -> io::Result<Self> {
        let mut args = args.into_iter();
        let mut options = Self::default();
        while let Some(arg) = args.next() {
            match arg.as_str() {
                "--user-config" | "--config" => {
                    let path = args
                        .next()
                        .filter(|p| !p.starts_with("--"))
                        .ok_or_else(|| io::Error::other(format!("{arg} requires a path")))?;
                    if options.user_config.replace(path.into()).is_some() {
                        return Err(io::Error::other(format!("Repeated option: {arg}")));
                    }
                }
                "--check" => options.check = true,
                "--no-watch" => options.no_watch = true,
                "--no-user-config" => options.no_user_config = true,
                "--rust-defaults" => options.rust_defaults = true,
                "--help" | "-h" => options.help = true,
                _ => return Err(io::Error::other(format!("Unknown argument: {arg}"))),
            }
        }
        if options.no_user_config && options.user_config.is_some() {
            return Err(io::Error::other(
                "--no-user-config conflicts with --user-config/--config",
            ));
        }
        Ok(options)
    }
    pub fn definition(&self) -> Result<ApplicationDefinition, Error> {
        let (panes, screens) = definitions();
        let application = ApplicationDefinition::new(panes, screens);
        #[cfg(feature = "layout-config")]
        let application = if self.rust_defaults {
            application
        } else {
            parse("embedded app.myr", include_str!("app.myr"))?.application(&application.panes)?
        };
        Ok(application.with_app_settings(app_settings()))
    }
    #[cfg(feature = "layout-config")]
    pub fn user_path(&self) -> Option<PathBuf> {
        if self.no_user_config {
            None
        } else {
            self.user_config
                .clone()
                .or_else(|| (!self.rust_defaults).then(|| PathBuf::from("myr-demo.myr")))
        }
    }
    pub fn config(&self) -> io::Result<Configuration> {
        #[cfg(feature = "layout-config")]
        {
            let user = self
                .user_path()
                .filter(|path| path.try_exists().unwrap_or(true))
                .map(read)
                .transpose()
                .map_err(io::Error::other)?;
            self.definition()
                .and_then(|app| app.resolve(&user.map(|doc| doc.0.overrides).unwrap_or_default()))
                .map_err(io::Error::other)
        }
        #[cfg(not(feature = "layout-config"))]
        {
            if self.user_config.is_some() || self.no_user_config || self.no_watch {
                return Err(io::Error::other(
                    "Build with --features layout-config to load files",
                ));
            }
            self.definition()
                .and_then(|app| app.resolve(&Overrides::default()))
                .map_err(io::Error::other)
        }
    }
    pub fn check_file(&self) -> io::Result<()> {
        #[cfg(feature = "layout-config")]
        {
            let path = self
                .user_path()
                .ok_or_else(|| io::Error::other("--check requires a user configuration file"))?;
            let validated = self
                .definition()
                .and_then(|app| app.validate_file(&path))
                .map_err(io::Error::other)?;
            println!("Valid layout: {}", path.display());
            for warning in &validated.document.warnings {
                eprintln!("{}: warning: {}", warning.source, warning.message);
            }
            Ok(())
        }
        #[cfg(not(feature = "layout-config"))]
        {
            Err(io::Error::other(
                "Build with --features layout-config to validate files",
            ))
        }
    }
    pub fn help() -> String {
        "Layout playground — synthetic data

Usage: layout [--user-config PATH | --no-user-config] [--no-watch]
       layout --rust-defaults [--user-config PATH]
       layout --check --user-config PATH

Application defaults: embedded app.myr
User config: myr-demo.myr in the current working directory

Application defaults are embedded in the binary. Rebuild after editing app.myr.
The user file reloads live after edits; no recompilation is needed.
app.banner updates live; app.startScreen selects the initial screen on the next launch.
--no-watch disables automatic reload; :reloadConfig reloads explicitly.
Use :editConfig, :editAppConfig, :editPaneConfig, :editScreenPaneConfig or :editScreenConfig
to edit active settings in EDITOR. Valid saves update user overrides, including with --no-watch.
--config is an alias for --user-config.
--rust-defaults uses the Rust example without either default file.
? keybindings · :go destination · :history"
            .to_owned()
    }
    pub fn app(&self) -> io::Result<App> {
        let app = App::new(self.config()?).map_err(io::Error::other)?;
        #[cfg(feature = "layout-config")]
        {
            let mut app = app;
            if let Some(path) = self.user_path() {
                let options = WatchOptions {
                    poll_interval: if self.no_watch {
                        None
                    } else {
                        WatchOptions::default().poll_interval
                    },
                    allow_initial_missing: true,
                    ..Default::default()
                };
                let application = self.definition().map_err(io::Error::other)?;
                let watcher = ConfigWatcher::spawn(&path, application.clone(), options)?;
                app.reload = Some(super::reload::LiveConfig::new(watcher, application, path));
            }
            Ok(app)
        }
        #[cfg(not(feature = "layout-config"))]
        {
            Ok(app)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn options(args: &[&str]) -> io::Result<Options> {
        Options::parse(args.iter().map(|s| s.to_string()))
    }
    #[cfg(feature = "layout-config")]
    #[test]
    fn rust_and_embedded_spans_choose_the_same_terminal_variants() {
        use myr::ratatui::layout::{Rect, Size};
        for args in [&["--rust-defaults"][..], &["--no-user-config"][..]] {
            let config = options(args).unwrap().config().unwrap();
            let layout = config.screen("Spans").unwrap().layout();
            for (terminal, count, table) in [
                (Size::new(120, 34), 3, Rect::new(0, 1, 80, 32)),
                (Size::new(80, 34), 2, Rect::new(0, 1, 80, 16)),
                (Size::new(120, 17), 2, Rect::new(0, 1, 80, 15)),
                (Size::new(120, 18), 3, Rect::new(0, 1, 80, 16)),
                (Size::new(60, 17), 2, Rect::new(0, 1, 60, 7)),
                (Size::new(69, 17), 2, Rect::new(0, 1, 69, 7)),
                (Size::new(70, 17), 2, Rect::new(0, 1, 46, 15)),
                (Size::new(71, 17), 2, Rect::new(0, 1, 47, 15)),
                (Size::new(89, 17), 2, Rect::new(0, 1, 59, 15)),
                (Size::new(89, 18), 2, Rect::new(0, 1, 89, 8)),
                (Size::new(90, 18), 3, Rect::new(0, 1, 60, 16)),
                (Size::new(91, 19), 3, Rect::new(0, 1, 60, 17)),
                (Size::new(60, 13), 1, Rect::new(0, 1, 60, 11)),
                (Size::new(60, 14), 2, Rect::new(0, 1, 60, 6)),
                (Size::new(30, 8), 1, Rect::new(0, 1, 30, 6)),
            ] {
                let area = Rect::new(0, 1, terminal.width, terminal.height - 2);
                let targets = layout.select(terminal).targets(area).unwrap();
                assert_eq!(targets.len(), count, "{args:?} {terminal:?}");
                assert_eq!(targets[0].area, table, "{args:?} {terminal:?}");
            }
            for terminal in [Size::new(29, 8), Size::new(30, 7)] {
                let area = Rect::new(0, 1, terminal.width, terminal.height - 2);
                assert!(layout.select(terminal).targets(area).is_err());
            }
        }
    }
    #[test]
    fn invalid_or_conflicting_paths_are_not_silently_ignored() {
        for args in [
            vec!["--app-config"],
            vec!["--user-config", "--no-user-config"],
            vec!["--config", "a", "--user-config", "b"],
            vec!["--user-config", "a", "--no-user-config"],
            vec!["--app-config", "a", "--rust-defaults"],
        ] {
            assert!(options(&args).is_err(), "{args:?}");
        }
    }
    #[cfg(feature = "layout-config")]
    #[test]
    fn demo_defaults_do_not_depend_on_source_checkout() {
        assert_eq!(
            options(&[]).unwrap().user_path(),
            Some(PathBuf::from("myr-demo.myr"))
        );
        assert_eq!(options(&["--rust-defaults"]).unwrap().user_path(), None);
        assert_eq!(options(&["--no-user-config"]).unwrap().user_path(), None);
    }
    #[cfg(feature = "layout-config")]
    #[test]
    fn embedded_defaults_combine_with_mutable_user_overrides() {
        use crate::model::{NOTES, SUMMARY, TABLE};
        use myr::{focus::PaneId, pane::PANE_CHOOSER, theme::THEMES};

        fn assert_overview(config: &Configuration, expected: &[PaneId]) {
            let layout = config.screen("Overview").unwrap().layout();
            let (framework, app): (Vec<_>, Vec<_>) = layout
                .panes()
                .into_iter()
                .map(|target| target.id)
                .partition(|&id| ConfigSession::owns_pane(id));
            assert_eq!(app, expected);
            assert_eq!(framework, [THEMES, PANE_CHOOSER]);
            assert!(layout.floating().map(|target| target.id).eq(framework));
        }

        let directory = tempfile::tempdir().unwrap();
        let user_path = directory.path().join("user.myr");
        std::fs::write(&user_path, "screen Overview {title:'User title'}").unwrap();
        let settings = options(&["--user-config", user_path.to_str().unwrap()]).unwrap();
        let first = settings.app().unwrap();
        assert_eq!(first.router.current().route().0, "Overview");
        assert_eq!(
            first.config.screen("Overview").unwrap().title().value,
            "User title"
        );
        assert_overview(&first.config, &[TABLE, NOTES, SUMMARY]);
        std::fs::write(
            &user_path,
            "screen Overview {title:'Changed user title'} [table]",
        )
        .unwrap();
        let second = settings.config().unwrap();
        assert_eq!(
            second.screen("Overview").unwrap().title().value,
            "Changed user title"
        );
        assert_overview(&second, &[TABLE]);
        let defaults = options(&["--no-user-config"]).unwrap().config().unwrap();
        assert_overview(&defaults, &[TABLE, NOTES, SUMMARY]);
        std::fs::write(&user_path, "screen Overview []").unwrap();
        assert!(settings.config().is_err());
    }
}
