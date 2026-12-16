mod external;
pub(crate) use external::{Job, Outcome};
pub use external::{OpenMode, Request};

use crate::{
    scroll::ScrollState,
    theme::{Role, Theme},
};
use ratatui::{Frame, layout::Rect};
use std::{
    env, fs,
    io::{self, Read, Write},
    path::{Component, Path, PathBuf},
    process::{Command, ExitStatus},
};

const MAX_BYTES: u64 = 64 * 1024;

/// Parses `value` into a `Command` using shell quoting rules without running
/// a shell. The path replaces `{file}` or becomes the last argument.
/// Both `{line}` and `{column}` expand to `1`.
///
/// Rejects malformed quoting and an empty program name. Templates also
/// require a UTF-8 path.
pub fn command(value: &str, path: &Path) -> io::Result<Command> {
    build_command(value, path, None)
}

/// Editor-specific location templates support commands such as `code --wait --goto {file}:{line}:{column}`.
/// Without templates, use the conventional `+LINE FILE` accepted by terminal editors.
pub fn command_at(value: &str, path: &Path, line: usize, column: usize) -> io::Result<Command> {
    build_command(value, path, Some((line, column)))
}

fn build_command(
    value: &str,
    path: &Path,
    location: Option<(usize, usize)>,
) -> io::Result<Command> {
    let words = shell_words::split(value).map_err(io::Error::other)?;
    let Some(program) = words.first().filter(|word| !word.is_empty()) else {
        return Err(io::Error::other("EDITOR must not be empty"));
    };
    let templated = words[1..].iter().any(|s| {
        ["{file}", "{line}", "{column}"]
            .iter()
            .any(|key| s.contains(key))
    });
    let mut command = Command::new(program);
    if templated {
        let path_text = path
            .to_str()
            .ok_or_else(|| io::Error::other("Editor templates require a UTF-8 path"))?;
        let (line, column) = location.unwrap_or((1, 1));
        command.args(words[1..].iter().map(|s| {
            s.replace("{line}", &line.max(1).to_string())
                .replace("{column}", &column.max(1).to_string())
                .replace("{file}", path_text)
        }));
        if !words[1..].iter().any(|s| s.contains("{file}")) {
            command.arg(path);
        }
    } else {
        command.args(&words[1..]);
        if let Some((line, _)) = location {
            command.arg(format!("+{}", line.max(1)));
        }
        command.arg(path);
    }
    Ok(command)
}
/// Reads `EDITOR`, falling back to `VISUAL` if `EDITOR` is unset or invalid
/// Unicode. Returns an error if neither is readable. An empty value counts as set.
pub fn environment() -> io::Result<String> {
    env::var("EDITOR")
        .or_else(|_| env::var("VISUAL"))
        .map_err(|_| io::Error::other("Set EDITOR (for example, nvim or 'code --wait') and retry"))
}

struct Draft {
    _directory: tempfile::TempDir,
    path: PathBuf,
}
impl Draft {
    fn new(filename: &str, text: &str) -> io::Result<Self> {
        let mut builder = tempfile::Builder::new();
        builder.prefix("tui-editor-");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            builder.permissions(fs::Permissions::from_mode(0o700));
        }
        let directory = builder.tempdir()?;
        let path = directory.path().join(filename);
        let mut options = fs::OpenOptions::new();
        options.write(true).create_new(true);
        #[cfg(unix)]
        {
            use std::os::unix::fs::OpenOptionsExt;
            options.mode(0o600);
        }
        options.open(&path)?.write_all(text.as_bytes())?;
        Ok(Self {
            _directory: directory,
            path,
        })
    }
    fn read(&self) -> io::Result<String> {
        if !fs::symlink_metadata(&self.path)?.file_type().is_file() {
            return Err(io::Error::other("Edited document must be a regular file"));
        }
        let mut bytes = Vec::new();
        fs::File::open(&self.path)?
            .take(MAX_BYTES + 1)
            .read_to_end(&mut bytes)?;
        if bytes.len() as u64 > MAX_BYTES {
            return Err(io::Error::other(
                "Edited document exceeds 64 KiB; reopen it to shorten it",
            ));
        }
        String::from_utf8(bytes).map_err(io::Error::other)
    }
}

/// A plain-text draft, independent of format, validation, saving and pane placement.
pub struct Editor {
    filename: String,
    original: String,
    text: String,
    draft: Option<Draft>,
    unread_edit: bool,
    scroll: ScrollState,
}
impl Editor {
    /// Starts a clean in-memory draft. Requires a single file name and at most
    /// 64 KiB of UTF-8 text. Preparing the first command creates the temporary file.
    pub fn new(filename: &str, text: impl Into<String>) -> io::Result<Self> {
        let mut components = Path::new(filename).components();
        if !matches!(components.next(), Some(Component::Normal(_))) || components.next().is_some() {
            return Err(io::Error::other(
                "Editor filename must be a single filename",
            ));
        }
        let text = text.into();
        if text.len() as u64 > MAX_BYTES {
            return Err(io::Error::other("Document exceeds 64 KiB"));
        }
        Ok(Self {
            filename: filename.into(),
            original: text.clone(),
            text,
            draft: None,
            unread_edit: false,
            scroll: ScrollState::default(),
        })
    }
    /// Borrows the current text. External edits become visible when `complete`
    /// successfully reads the draft, even if the editor exits with an error.
    pub fn text(&self) -> &str {
        &self.text
    }
    /// Returns `true` if the text differs from the saved version or a prepared
    /// draft still awaits a successful read.
    pub fn is_dirty(&self) -> bool {
        self.unread_edit || self.text != self.original
    }
    /// Records the current text as the baseline after the host saves it.
    /// This leaves any unread external edits pending.
    pub fn mark_saved(&mut self) {
        self.original.clone_from(&self.text);
    }
    /// Looks up the editor with `environment` and calls `prepare_with`, propagating
    /// errors from either step. Run the command and pass its result to `complete`.
    pub fn prepare(&mut self) -> io::Result<Command> {
        let value = environment()?;
        self.prepare_with(&value)
    }
    /// Builds a command from `value`, reusing the temporary file on retry.
    /// Returns an error if the command is invalid or the draft cannot be written.
    ///
    /// Keep the `Editor` alive to retain the file. Pass the process result to
    /// `complete` even on failure. The draft stays dirty until it can be read.
    pub fn prepare_with(&mut self, value: &str) -> io::Result<Command> {
        command(value, Path::new(&self.filename))?;
        if self.draft.is_none() {
            self.draft = Some(Draft::new(&self.filename, &self.text)?);
        }
        let command = command(value, &self.draft.as_ref().expect("Prepared draft").path)?;
        self.unread_edit = true;
        Ok(command)
    }
    /// Read even on a failing exit so retry/discard never silently loses an editor's changes.
    pub fn complete(&mut self, result: io::Result<ExitStatus>) -> io::Result<()> {
        if let Some(draft) = &self.draft {
            match draft.read() {
                Ok(text) => {
                    self.text = text;
                    self.unread_edit = false;
                    self.scroll.restore_offset(0);
                }
                Err(error) => {
                    self.unread_edit = true;
                    return Err(error);
                }
            }
        }
        let status =
            result.map_err(|error| io::Error::other(format!("Could not start EDITOR: {error}")))?;
        if !status.success() {
            return Err(io::Error::other(format!(
                "EDITOR exited with {status}; draft kept. Press e to retry."
            )));
        }
        Ok(())
    }
    /// Scrolls by wrapped display rows, down for positive amounts and up for
    /// negative amounts. Returns `true` if the offset changed.
    pub fn scroll(&mut self, amount: i32) -> bool {
        self.scroll.scroll(amount)
    }
    /// Draws the draft wrapped to `area` and updates the scroll limits.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        let lines = self
            .text
            .lines()
            .map(|line| theme.line(line, Role::Text))
            .collect::<Vec<_>>();
        self.scroll.render_text(frame, area, lines, theme);
    }
}

impl crate::Widget for Editor {
    type Settings = ();
    type Message = std::convert::Infallible;
    fn render(&mut self, frame: &mut Frame, view: crate::widget::View) {
        self.render(frame, view.area, view.theme);
    }
    fn configure(&mut self, _: &()) {}
}

#[cfg(test)]
mod location_tests {
    use super::*;
    fn args(command: Command) -> Vec<String> {
        command
            .get_args()
            .map(|s| s.to_string_lossy().into_owned())
            .collect()
    }
    #[test]
    fn locations_preserve_arguments_and_never_invoke_a_shell() {
        let path = Path::new("/tmp/space and {line}; $(whoami).myr");
        assert_eq!(
            args(command_at("nvim -f", path, 17, 9).unwrap()),
            ["-f", "+17", path.to_str().unwrap()]
        );
        assert_eq!(
            args(command_at("code --wait --goto '{file}:{line}:{column}'", path, 17, 9).unwrap()),
            vec![
                "--wait".into(),
                "--goto".into(),
                format!("{}:17:9", path.display())
            ]
        );
        assert_eq!(
            args(command_at("editor --line {line}", path, 0, 0).unwrap()),
            ["--line", "1", path.to_str().unwrap()]
        );
        assert_eq!(
            args(command("code --wait --goto {file}:{line}:{column}", path).unwrap()),
            vec![
                "--wait".into(),
                "--goto".into(),
                format!("{}:1:1", path.display())
            ]
        );
        assert!(command_at("'", path, 1, 1).is_err());
        assert!(command_at("", path, 1, 1).is_err());
    }
}
