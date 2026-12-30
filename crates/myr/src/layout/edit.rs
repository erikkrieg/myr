use super::*;
mod buffer;
mod neovim;
mod recovery;
pub use buffer::EditBuffer;
mod session;
mod theme;
pub use session::ConfigEditor;
use std::{
    fs,
    io::Write,
    path::{Path, PathBuf},
};

/// The part of the user configuration to edit. Use pane and screen names from the layout.
#[derive(Clone, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
pub enum EditScope {
    /// All settings and layouts. This scope also allows repair of an invalid user file.
    File,
    /// The `app` block, including application-defined settings.
    Application,
    /// Defaults for the named pane across screens.
    Pane(String),
    /// The named screen's settings, pane overrides, grid, and responsive variants.
    Screen(String),
    /// Settings for `pane` on `screen` only. Both fields take configuration names.
    /// Sibling panes and the screen layout stay outside this scope.
    ScreenPane {
        /// Name of the screen containing the override.
        screen: String,
        /// Pane whose settings to edit on that screen.
        pane: String,
    },
}
impl EditScope {
    /// Map an edit command name without its leading `:` to a scope. Pass the screen
    /// and pane names captured before a command menu took focus. Other commands,
    /// including `discardConfig`, return `None`.
    pub fn from_command(command: &str, screen: &str, pane: &str) -> Option<Self> {
        Some(match command {
            "editConfig" => Self::File,
            "editAppConfig" => Self::Application,
            "editPaneConfig" => Self::Pane(pane.into()),
            "editScreenConfig" => Self::Screen(screen.into()),
            "editScreenPaneConfig" => Self::ScreenPane {
                screen: screen.into(),
                pane: pane.into(),
            },
            _ => return None,
        })
    }
}
fn scoped_edit_commands() -> Vec<(crate::keys::CommandScope, crate::commands::Command)> {
    use crate::keys::CommandScope::{Application, Pane, Screen};
    let command = |name: &'static str, description: &'static str| {
        crate::commands::Command::new(name, description, crate::keys::Action::Custom(name))
    };
    vec![
        (
            Application,
            command("editConfig", "Edit all configuration scopes"),
        ),
        (
            Application,
            command("editAppConfig", "Edit application settings"),
        ),
        (
            Application,
            command("discardConfig", "Discard the retained configuration draft")
                .require_exact_name(),
        ),
        (
            Pane,
            command("editPaneConfig", "Edit focused pane settings everywhere"),
        ),
        (
            Pane,
            command(
                "editScreenPaneConfig",
                "Edit focused pane settings on this screen",
            ),
        ),
        (
            Screen,
            command(
                "editScreenConfig",
                "Edit current screen settings and layout",
            ),
        ),
    ]
}

/// Build edit and discard actions grouped under `Configuration`, each with its
/// application, screen, or pane scope.
pub fn edit_actions() -> Vec<crate::actions::ActionDefinition> {
    scoped_edit_commands()
        .into_iter()
        .map(|(scope, command)| {
            crate::actions::ActionDefinition::from(command)
                .scope(scope)
                .group(crate::keys::BindingGroup::Custom("Configuration"))
        })
        .collect()
}

/// Return the five edit commands and `discardConfig` for the host's command menu.
pub fn edit_commands() -> Vec<crate::commands::Command> {
    scoped_edit_commands()
        .into_iter()
        .map(|(_, command)| command)
        .collect()
}

/// Add configuration commands to the host's contextual help when editing is available.
pub fn edit_help(
    mut help: crate::help::Help,
    pane_title: &str,
    screen_title: &str,
    application_title: &str,
) -> crate::help::Help {
    use crate::keys::{BindingGroup, CommandScope};
    for (scope, title) in [
        (CommandScope::Pane, pane_title),
        (CommandScope::Screen, screen_title),
        (CommandScope::Application, application_title),
    ] {
        help = help.with_commands(
            title,
            BindingGroup::Custom("Configuration"),
            scoped_edit_commands()
                .into_iter()
                .filter_map(|(s, command)| (s == scope).then_some(command)),
        );
    }
    help
}

/// A user configuration file prepared for direct editing at a source location.
#[derive(Debug)]
pub struct EditFile {
    /// Absolute path to open, with existing symbolic links resolved.
    pub path: PathBuf,
    /// Suggested cursor position, with one-based line and column numbers.
    pub location: Source,
}
impl EditFile {
    /// Build a command for `editor` without launching it. Arguments may include
    /// `{file}`, `{line}`, and `{column}`. Otherwise Myr appends `+LINE` and the path.
    /// Empty commands, invalid quoting, and non-UTF-8 paths in templates are errors.
    pub fn command(&self, editor: &str) -> std::io::Result<std::process::Command> {
        crate::editor::command_at(editor, &self.path, self.location.line, self.location.column)
    }
}

impl ConfigFiles {
    fn protected_preferences(&self) -> impl Iterator<Item = PathBuf> {
        let standard = Self::shared_path().filter(|path| Some(path) != self.preferences.as_ref());
        self.preferences.clone().into_iter().chain(standard)
    }

    fn edit_destination(&self) -> Result<PathBuf, Error> {
        let destination = buffer::destination(&self.app)?;
        for shared in self.protected_preferences() {
            if buffer::destination(&shared)? == destination {
                return Err(Error::new(
                    &Source::rust(shared.display().to_string()),
                    "Shared preferences are read-only in application commands",
                ));
            }
        }
        Ok(destination)
    }

    fn verify_destination(&self, destination: &Path) -> Result<(), Error> {
        if self.edit_destination()? != destination {
            return Err(Error::new(
                &Source::rust(self.app.display().to_string()),
                "Configuration destination changed during editing",
            ));
        }
        Ok(())
    }
}

impl ApplicationDefinition {
    /// Build a command to edit the user file directly. Preparing `scope` can create
    /// the app file or insert a missing override block before the editor runs.
    ///
    /// For a parse or validation error, the command targets the diagnostic location
    /// for repair. Malformed commands, file access failures, and invalid new overrides
    /// return an error.
    pub fn editor_command(
        &self,
        files: impl Into<ConfigFiles>,
        scope: EditScope,
        editor: &str,
    ) -> Result<std::process::Command, Error> {
        let files = files.into();
        let path = &files.app;
        let error = |e: std::io::Error| {
            Error::new(&Source::rust(path.display().to_string()), e.to_string())
        };
        crate::editor::command_at(editor, path, 1, 1).map_err(error)?;
        self.prepare_edit(&files, scope)?
            .command(editor)
            .map_err(error)
    }

    /// Validate with the same catalog, layers and widget contracts as live reload.
    /// Pass [`ConfigFiles::isolated`] to ignore shared preferences for this check.
    pub fn validate_file(&self, files: impl Into<ConfigFiles>) -> Result<Reload, Error> {
        let files = files.into();
        self.reload_document(read(&files.app)?, &files.read_preferences()?)
    }
    /// Open real user configuration; create only missing override blocks, never merged defaults.
    /// Invalid files are left untouched and opened at their diagnostic location for repair.
    pub fn prepare_edit(
        &self,
        files: impl Into<ConfigFiles>,
        scope: EditScope,
    ) -> Result<EditFile, Error> {
        let files = files.into();
        let destination = files.edit_destination()?;
        let preferences = files.read_preferences()?;
        let source = Source::rust(files.app.display().to_string());
        let io_error = |e: std::io::Error| Error::new(&source, e.to_string());
        let (path, original) = match fs::metadata(&destination) {
            Ok(_) => {
                let text = parser::read_text(&destination)?;
                (destination.clone(), Some(text))
            }
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
                (buffer::absolute(&files.app)?, None)
            }
            Err(e) => return Err(io_error(e)),
        };
        let name = source.name.as_str();
        let opened = |mut location: Source| {
            location.name = path.display().to_string();
            EditFile {
                path: path.clone(),
                location,
            }
        };
        let document = match parse(name, original.as_deref().unwrap_or("")) {
            Ok(document) => document,
            Err(e) => return Ok(opened(e.source)),
        };
        if let Err(e) = self.resolve_with_preferences(&preferences, &document.overrides) {
            let error = myr_language::diagnostics::editable_error(&document, e);
            return Ok(opened(if error.source.name == name {
                error.source
            } else {
                Source::rust(name)
            }));
        }
        let text = document.edit_text(&scope)?;
        let edited = parse(name, &text)?;
        self.resolve_with_preferences(&preferences, &edited.overrides)?;
        let location = edited
            .edit_location(&scope)
            .unwrap_or_else(|| Source::rust(name));
        if original.as_deref() != Some(&text) {
            files.verify_destination(&destination)?;
            write_config(&destination, original.as_deref(), &text).map_err(io_error)?;
        }
        Ok(opened(location))
    }
}

impl Document {
    fn edit_location(&self, scope: &EditScope) -> Option<Source> {
        match scope {
            EditScope::File => Some(Source::rust(&self.source)),
            EditScope::Application => self.overrides.app.as_ref().map(|a| a.source.clone()),
            EditScope::Pane(name) => self.overrides.panes.get(name).map(|p| p.source.clone()),
            EditScope::Screen(name) => self
                .overrides
                .screens
                .iter()
                .find(|s| &s.name.value == name)
                .map(|s| s.name.source.clone()),
            EditScope::ScreenPane { screen, pane } => self
                .overrides
                .screens
                .iter()
                .find(|s| &s.name.value == screen)?
                .settings
                .panes
                .get(pane)
                .map(|p| p.widget.source.clone()),
        }
    }
    fn edit_text(&self, scope: &EditScope) -> Result<String, Error> {
        if self.edit_location(scope).is_some() {
            return Ok(self.text.clone());
        }
        let quoted = |name: &str| -> Result<String, Error> {
            valid_name(&Located::from(name.to_owned()))?;
            json5::to_string(&name)
                .map_err(|e| Error::new(&Source::rust(&self.source), e.to_string()))
        };
        let block = match scope {
            EditScope::File => unreachable!(),
            EditScope::Application => "app {\n}\n".into(),
            EditScope::Pane(name) => format!("pane {} {{\n}}\n", quoted(name)?),
            EditScope::Screen(name) => format!("screen {} {{\n}}\n", quoted(name)?),
            EditScope::ScreenPane { screen, pane } => {
                let pane = quoted(pane)?;
                let value = format!("{{\n    {pane}: {{\n    }},\n  }}");
                if let Some(existing) = self
                    .overrides
                    .screens
                    .iter()
                    .find(|s| &s.name.value == screen)
                {
                    if let Some(options) = parser::options_after(self, &existing.name.source)? {
                        return if let Some(panes) = options.fields()?.get("panes") {
                            parser::insert_option(self, panes, &pane, "{\n    }")
                        } else {
                            parser::insert_option(self, &options, "panes", &value)
                        };
                    }
                    let mut text = self.text.clone();
                    text.insert_str(
                        existing.name.source.bytes.end,
                        &format!(" {{\n  panes: {value},\n}}"),
                    );
                    return Ok(text);
                }
                format!("screen {} {{\n  panes: {value},\n}}\n", quoted(screen)?)
            }
        };
        Ok(format!(
            "{}{}{}",
            self.text,
            if self.text.is_empty() || self.text.ends_with('\n') {
                ""
            } else {
                "\n"
            },
            block
        ))
    }
}

fn write_config(path: &Path, original: Option<&str>, text: &str) -> std::io::Result<()> {
    let parent = path
        .parent()
        .ok_or_else(|| std::io::Error::other("Configuration needs a parent directory"))?;
    fs::create_dir_all(parent)?;
    let mut temporary = tempfile::NamedTempFile::new_in(parent)?;
    if original.is_some() {
        temporary
            .as_file()
            .set_permissions(fs::metadata(path)?.permissions())?;
    }
    temporary.write_all(text.as_bytes())?;
    if let Some(original) = original {
        if fs::read_to_string(path)? != original {
            return Err(std::io::Error::other(
                "Configuration changed while preparing the editor; retry",
            ));
        }
        temporary.persist(path).map_err(|e| e.error)?;
    } else {
        temporary.persist_noclobber(path).map_err(|e| e.error)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::focus::{Kind, PaneId};
    use ratatui::layout::Size;

    #[test]
    fn configuration_help_groups_commands_by_their_edit_target() {
        let mut help = edit_help(crate::help::Help::new(&[]), "Focused pane", "Screen", "App");
        let text = help
            .lines(crate::theme::Theme::new(false), 140)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        let (pane, rest) = text.split_once("\nScreen\n").unwrap();
        let (screen, app) = rest.split_once("\nApp\n").unwrap();
        for (section, expected) in [
            (pane, vec![":editPaneConfig", ":editScreenPaneConfig"]),
            (screen, vec![":editScreenConfig"]),
            (app, vec![":editConfig", ":editAppConfig", ":discardConfig"]),
        ] {
            for command in edit_commands() {
                assert_eq!(
                    section.contains(&format!(":{}", command.name)),
                    expected.contains(&format!(":{}", command.name).as_str()),
                    "{section}"
                );
            }
        }
        help.set_query("editScreenPaneConfig".into());
        let text = help
            .lines(crate::theme::Theme::new(false), 140)
            .iter()
            .map(ToString::to_string)
            .collect::<Vec<_>>()
            .join("\n");
        assert!(text.contains("Focused pane"));
        assert!(text.contains(":editScreenPaneConfig"));
        assert!(!text.contains(":editConfig"));
    }

    pub(super) fn application() -> ApplicationDefinition {
        let panes = PaneCatalog::new(
            ["table", "notes", "café"]
                .map(|name| PaneSpec {
                    name: name.to_string().into(),
                    id: PaneId(name),
                    kind: Kind::Display,
                    minimum: Size::new(4, 3),
                    widget: WidgetSettings::default(),
                    defaults: PanePatch::default(),
                })
                .into(),
        )
        .unwrap();
        parse("app.myr", "pane table {title:'App default'}\nscreen Overview [table notes]\nscreen 'Écran' [café]")
            .unwrap().application(&panes).unwrap()
    }
    fn scoped() -> EditScope {
        EditScope::ScreenPane {
            screen: "Overview".into(),
            pane: "table".into(),
        }
    }
    #[test]
    fn missing_blocks_are_sparse_overrides_and_existing_bytes_are_preserved() {
        for scope in [
            EditScope::File,
            EditScope::Pane("table".into()),
            EditScope::Screen("Overview".into()),
            scoped(),
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("nested/user.myr");
            let app = application();
            let opened = app.prepare_edit(&path, scope.clone()).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            assert!(!text.contains("App default"));
            assert!(!text.contains('['));
            let loaded = app.validate_file(&path).unwrap();
            assert_eq!(
                loaded
                    .configuration
                    .screen("Overview")
                    .unwrap()
                    .layout()
                    .panes()
                    .into_iter()
                    .map(|pane| pane.id)
                    .collect::<Vec<_>>(),
                vec![
                    PaneId("table"),
                    PaneId("notes"),
                    crate::theme::THEMES,
                    crate::pane::PANE_CHOOSER
                ]
            );
            assert_eq!(
                opened.location,
                loaded.document.edit_location(&scope).unwrap()
            );
            app.prepare_edit(&path, scope).unwrap();
            assert_eq!(fs::read_to_string(&path).unwrap(), text);
        }
    }
    #[test]
    fn inserting_screen_panes_preserves_comments_values_layouts_and_variants() {
        for original in [
            "// keep\nscreen Overview [table notes]\n",
            "screen Overview [table notes] cols < 80 [table] // keep\n",
            "screen Overview {title:'Mine' /* keep */} [table notes]\n",
            "screen Overview {title:'Mine', // keep\n} [table notes]\n",
            "screen Overview {panes:{notes:{title:'Note'} /* keep */}} [table notes]\n",
            "screen Overview {panes:{notes:{title:'Note'}, // keep\n}} [table notes]\n",
            "screen Overview {panes:{/* keep */}} [table notes]\n",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("user.myr");
            fs::write(&path, original).unwrap();
            application().prepare_edit(&path, scoped()).unwrap();
            let text = fs::read_to_string(&path).unwrap();
            assert!(text.contains("keep"));
            assert!(text.ends_with(&original[original.find('[').unwrap()..]));
            let loaded = application().validate_file(&path).unwrap();
            let settings = &loaded.document.overrides.screens[0].settings;
            assert!(settings.panes.contains_key("table"));
            if original.contains("Mine") {
                assert_eq!(settings.title.as_ref().unwrap().value, "Mine");
            }
            if original.contains("Note") {
                assert_eq!(
                    settings.panes["notes"].title.as_ref().unwrap().value,
                    "Note"
                );
            }
        }
    }
    #[test]
    fn existing_quoted_unicode_targets_keep_exact_source_and_position() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        let original = "// keep\r\nscreen 'Écran' {\r\n  panes: {'café': {title:'Café'}}\r\n}\r\n";
        fs::write(&path, original).unwrap();
        let scope = EditScope::ScreenPane {
            screen: "Écran".into(),
            pane: "café".into(),
        };
        let opened = application().prepare_edit(&path, scope).unwrap();
        assert_eq!(opened.location.line, 3);
        assert_eq!(&original[opened.location.bytes], "{title:'Café'}");
        assert_eq!(fs::read_to_string(&path).unwrap(), original);
    }
    #[test]
    fn invalid_files_open_at_the_error_without_rewriting_them() {
        for original in [
            "// keep\nscreen Overview [unknown]",
            "// keep\nscreen Overview {title:",
        ] {
            let dir = tempfile::tempdir().unwrap();
            let path = dir.path().join("user.myr");
            fs::write(&path, original).unwrap();
            let expected = application()
                .validate_file(path.canonicalize().unwrap())
                .unwrap_err();
            let opened = application().prepare_edit(&path, scoped()).unwrap();
            assert_eq!(opened.location, expected.source);
            assert_eq!(fs::read_to_string(&path).unwrap(), original);
        }
    }
    #[test]
    fn invalid_targets_and_editor_commands_do_not_create_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        assert!(
            application()
                .prepare_edit(&path, EditScope::Pane("unknown".into()))
                .is_err()
        );
        assert!(!path.exists());
        assert!(application().editor_command(&path, scoped(), "'").is_err());
        assert!(!path.exists());
    }
    #[test]
    fn changed_files_are_never_clobbered_while_adding_a_stub() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("user.myr");
        fs::write(&path, "concurrent edit").unwrap();
        assert!(write_config(&path, Some("original"), "replacement").is_err());
        assert!(write_config(&path, None, "replacement").is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), "concurrent edit");
    }
    #[cfg(unix)]
    #[test]
    fn editing_through_a_symlink_preserves_the_link_and_permissions() {
        use std::os::unix::fs::{PermissionsExt, symlink};
        let dir = tempfile::tempdir().unwrap();
        let target = dir.path().join("real.myr");
        fs::write(&target, "// kept\n").unwrap();
        fs::set_permissions(&target, fs::Permissions::from_mode(0o640)).unwrap();
        let link = dir.path().join("user.myr");
        symlink(&target, &link).unwrap();
        let opened = application().prepare_edit(&link, scoped()).unwrap();
        assert_eq!(opened.path, target.canonicalize().unwrap());
        assert!(
            fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(
            fs::metadata(&target).unwrap().permissions().mode() & 0o777,
            0o640
        );
        assert!(
            fs::read_to_string(&target)
                .unwrap()
                .starts_with("// kept\n")
        );
    }
}
