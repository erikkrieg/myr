//! File selection over host-supplied listings; no filesystem access or file policy.
mod widget;
use crate::{
    choice::{ChoiceDialog, ChoiceResult},
    focus::{Context, Mode, PaneId},
    input::TextInput,
    input_area::{InputLine, InputPresentation},
    keys::Action,
    picker::{Item, Picker},
    table::{Column, Table},
    theme::{Role, Theme},
};
use crossterm::event::KeyEvent;
use ratatui::{
    Frame,
    layout::{Position, Rect},
};
use std::{collections::BTreeSet, path::PathBuf};
/// One entry in a directory listing supplied by the application.
#[derive(Clone)]
pub struct Entry {
    /// Native path used as the entry's unique identity, including non-UTF-8 names.
    pub path: PathBuf,
    /// Text shown and searched for this entry. Labels may repeat.
    pub label: String,
    /// Whether activating this entry requests a directory listing.
    pub directory: bool,
}
/// What the application should do after a file browser action.
#[derive(Debug, PartialEq, Eq)]
pub enum Outcome {
    /// The browser needs no action from the application.
    None,
    /// Text submitted from the path prompt, for the host to interpret.
    Browse(String),
    /// A directory entry or parent, already resolved in the host's native path space.
    Directory(PathBuf),
    /// Confirmed native paths in sorted order, including marks hidden by the filter
    /// or in other directories. `confirmFiles` can return an empty list.
    Accept(Vec<PathBuf>),
    /// Dismiss the browser without accepting any paths.
    Close,
}
/// A file picker that keeps marks across directory changes. The application
/// supplies listings through `replace` and handles navigation requests.
pub struct FileBrowser {
    title: String,
    help_title: String,
    /// The current listing's table, filter and row selection.
    pub dialog: ChoiceDialog<PathBuf>,
    /// Native path used in the title and as the starting point for parent navigation.
    pub directory: PathBuf,
    directories: BTreeSet<PathBuf>,
    marked: BTreeSet<PathBuf>,
    path: Option<TextInput>,
    help: bool,
    settings: crate::choice::ChoiceSettings,
    keys: crate::keys::Keys,
}
impl FileBrowser {
    /// Creates an empty browser for `pane` with `selected` paths already marked.
    /// Call `replace` to supply the first listing.
    pub fn new(pane: PaneId, selected: Vec<PathBuf>, theme: Theme) -> Self {
        Self {
            title: "Files".into(),
            help_title: "Files · Help".into(),
            dialog: ChoiceDialog::new(
                pane,
                "Files",
                Picker::new(vec![]).unwrap(),
                Table::new(
                    vec![Column::text("File", |r: &String| r.clone().into()).unsortable()],
                    vec![],
                    None,
                )
                .unwrap(),
            ),
            directory: PathBuf::new(),
            directories: BTreeSet::new(),
            marked: selected.into_iter().collect(),
            path: None,
            help: false,
            settings: Default::default(),
            keys: Default::default(),
        }
        .with_entries(vec![], theme)
    }
    /// Sets the browser and help titles, which default to `Files` and `Files · Help`.
    pub fn with_titles(mut self, title: impl Into<String>, help_title: impl Into<String>) -> Self {
        self.title = title.into();
        self.help_title = help_title.into();
        self
    }
    fn with_entries(mut self, entries: Vec<Entry>, theme: Theme) -> Self {
        self.replace(self.directory.clone(), entries, theme);
        self
    }
    /// Ends any active filter session and installs the entries for `directory`
    /// with an empty query and marks restored by native path. Filtering searches
    /// labels and a lossy text rendering of each path.
    ///
    /// Panics if two entries have the same path.
    pub fn replace(&mut self, directory: PathBuf, entries: Vec<Entry>, theme: Theme) {
        if self.dialog.filter_input().is_some() {
            self.dialog.action(Action::Escape);
        }
        self.directory = directory;
        self.dialog.table = Table::new(
            vec![
                Column::text("Path", |e: &&Entry| theme.line(&e.label, Role::Text)).unsortable(),
                Column::content("Type", |e: &&Entry| {
                    theme.line(if e.directory { "Directory" } else { "File" }, Role::Muted)
                })
                .unsortable(),
            ],
            entries.iter().map(|e| (e.path.clone(), e)).collect(),
            None,
        )
        .unwrap()
        .without_header();
        self.directories.clear();
        let items = entries
            .into_iter()
            .map(|entry| {
                if entry.directory {
                    self.directories.insert(entry.path.clone());
                }
                let terms = entry.path.to_string_lossy().into_owned();
                Item::new(entry.path, entry.label, "").search_terms(terms)
            })
            .collect();
        self.dialog.picker = Picker::new(items).expect("Unique paths");
        for path in &self.marked {
            if self.dialog.picker.item(path).is_some() {
                self.dialog.picker.rows.mark(path.clone());
            }
        }
    }
    /// Focuses the row at `position` in screen cells and returns its native path.
    /// Returns `None` for a miss, an open prompt, an active filter editor or help.
    pub fn focus_at(&mut self, position: Position) -> Option<PathBuf> {
        if self.path.is_some() || self.help {
            return None;
        }
        self.dialog.focus_at(position)
    }
    /// Checks the current listing for a directory at `path`. Unlisted paths return `false`.
    pub fn is_directory(&self, path: &std::path::Path) -> bool {
        self.directories.contains(path)
    }
    /// Adds `path` to the selection even if absent from the listing and returns all
    /// unique marked paths in sorted order. Visible row marks refresh on `replace`.
    pub fn include(&mut self, path: PathBuf) -> Vec<PathBuf> {
        self.marked.insert(path);
        self.marked.iter().cloned().collect()
    }
    /// Returns the dialog's key binding context, using `Mode::Insert` for path entry.
    pub fn context(&self) -> Context {
        let mut c = self.dialog.context();
        if self.path.is_some() {
            c.mode = Mode::Insert;
        }
        c
    }
    /// Routes an editing key to the path prompt or filter if either is open.
    pub fn text(&mut self, key: KeyEvent) {
        if let Some(input) = &mut self.path {
            input.edit(key);
        } else {
            self.dialog.text(key)
        }
    }
    /// Inserts pasted text at the cursor of the open path prompt or filter, dropping
    /// control characters. Does nothing when both are closed.
    pub fn paste(&mut self, text: &str) {
        if let Some(input) = &mut self.path {
            input.insert(text);
        } else {
            self.dialog.paste(text)
        }
    }
    /// Applies an action and returns any request for the application. `Accept` commits
    /// an active filter or submits a typed path.
    ///
    /// In Normal mode, `Accept` returns `Outcome::None` if no entry is focused.
    /// It requests the focused directory or, for a focused file, accepts all
    /// marked paths, falling back to that file if none are marked.
    /// `confirmFiles` accepts only the marked paths, even when no entry is focused.
    ///
    /// `filePath` opens a prompt containing the current directory, or an empty prompt
    /// for a non-UTF-8 path.
    pub fn action(&mut self, action: Action) -> Outcome {
        if self.help {
            if matches!(action, Action::Escape | Action::Parent | Action::Help) {
                self.help = false;
            }
            return Outcome::None;
        }
        if self.path.is_none()
            && self.dialog.context().mode == Mode::Normal
            && action == Action::Help
        {
            self.help = true;
            return Outcome::None;
        }
        if self.path.is_some() {
            return match action {
                Action::Accept => Outcome::Browse(self.path.take().unwrap().value().to_owned()),
                Action::Escape => {
                    self.path = None;
                    Outcome::None
                }
                _ => Outcome::None,
            };
        }
        if self.dialog.context().mode == Mode::Normal {
            match action {
                Action::Custom("filePath") => {
                    self.path = Some(TextInput::new(self.directory.to_str().unwrap_or_default()));
                    return Outcome::None;
                }
                Action::Custom("confirmFiles") => {
                    return Outcome::Accept(self.marked.iter().cloned().collect());
                }
                Action::Toggle => {
                    if let Some(path) = self.dialog.picker.rows.current().cloned()
                        && self.dialog.picker.item(&path).is_some()
                        && !self.is_directory(&path)
                    {
                        if !self.marked.remove(&path) {
                            self.marked.insert(path);
                        }
                        self.dialog.picker.rows.toggle();
                    }
                    return Outcome::None;
                }
                Action::Parent => {
                    return Outcome::Directory(
                        self.directory
                            .parent()
                            .unwrap_or(&self.directory)
                            .to_owned(),
                    );
                }
                Action::Accept => {
                    if let Some(path) = self.dialog.picker.rows.current()
                        && self.dialog.picker.item(path).is_some()
                    {
                        return if self.is_directory(path) {
                            Outcome::Directory(path.clone())
                        } else if self.marked.is_empty() {
                            Outcome::Accept(vec![path.clone()])
                        } else {
                            Outcome::Accept(self.marked.iter().cloned().collect())
                        };
                    }
                }
                _ => (),
            }
        }
        match self.dialog.action(action) {
            ChoiceResult::Close => Outcome::Close,
            _ => Outcome::None,
        }
    }
    /// Draws the listing or help in `view`. The host draws the surrounding pane
    /// and any prompt returned by `input`.
    pub fn render_content(&mut self, frame: &mut Frame, view: crate::widget::View) {
        if self.help {
            let lines = [
                ("j/k", "Move"),
                ("/", "Filter nested paths"),
                ("Space", "Mark/unmark a file"),
                ("Enter/l", "Open directory or accept files"),
                ("h", "Parent directory"),
                ("o", "Enter a path"),
                (
                    ":confirmFiles",
                    "Confirm marked files, including hidden ones",
                ),
                ("Esc", "Cancel"),
            ]
            .map(|(key, label)| view.theme.hint_line(&[(key, label)]));
            frame.render_widget(ratatui::widgets::Paragraph::new(lines.to_vec()), view.area);
        } else {
            self.dialog.render_content(frame, view);
        }
    }
    /// Borrows the active path or filter editor with its `> ` or `/ ` prefix.
    /// Returns `None` when neither editor is open.
    pub fn input(&self) -> Option<(&'static str, &crate::input::TextInput)> {
        self.path
            .as_ref()
            .map(|input| ("> ", input))
            .or_else(|| self.dialog.filter_input().map(|input| ("/ ", input)))
    }
    /// Draws the complete browser or help pane in `area`. An active path prompt
    /// appears on the bottom border.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        self.dialog.title = format!(
            "{} · {} · {} selected",
            self.title,
            self.directory.display(),
            self.marked.len()
        );
        if self.help {
            let body = crate::pane::Pane::new(&self.help_title)
                .focused(true)
                .render(frame, area, theme);
            self.render_content(
                frame,
                crate::widget::View {
                    area: body,
                    outer: area,
                    focused: true,
                    bordered: true,
                    theme,
                },
            );
            return;
        }
        self.dialog.render(frame, area, theme);
        if let Some(input) = &self.path {
            InputLine {
                title: "Path",
                prefix: "> ",
                presentation: InputPresentation::BottomBorder,
                active: true,
            }
            .render_on_border(frame, area, input, theme);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn entry(path: &str, directory: bool) -> Entry {
        Entry {
            path: path.into(),
            label: path.into(),
            directory,
        }
    }
    #[test]
    fn replacing_directory_during_filter_editing_discards_old_rows() {
        let theme = Theme::new(false);
        let mut browser = FileBrowser::new(PaneId("files"), vec![], theme);
        browser.replace("/old".into(), vec![entry("/old/a.csv", false)], theme);
        browser.action(Action::Filter);
        browser.paste("missing");

        browser.replace("/new".into(), vec![entry("/new/b.csv", false)], theme);
        let outcome = browser.action(Action::Escape);
        assert_eq!(
            browser.dialog.picker.rows.ids(),
            &[PathBuf::from("/new/b.csv")]
        );
        assert_eq!(outcome, Outcome::Close);
    }
    #[test]
    fn replacing_the_same_paths_resets_the_filter_snapshot() {
        let theme = Theme::new(false);
        let mut browser = FileBrowser::new(PaneId("files"), vec![], theme);
        let entries = vec![entry("/docs/a.csv", false), entry("/docs/b.csv", false)];
        browser.replace("/docs".into(), entries.clone(), theme);
        browser.action(Action::Filter);
        browser.paste("b.csv");
        browser.action(Action::Accept);
        browser.action(Action::Toggle);
        browser.action(Action::Filter);
        browser.paste("x");

        browser.replace("/docs".into(), entries, theme);
        assert_eq!(browser.context().mode, Mode::Normal);
        assert!(browser.input().is_none());
        browser.action(Action::Filter);
        browser.paste("missing");
        assert_eq!(browser.action(Action::Escape), Outcome::None);
        assert_eq!(browser.dialog.picker.query.value(), "");
        let rows = &browser.dialog.picker.rows;
        assert_eq!(
            rows.ids(),
            &[PathBuf::from("/docs/a.csv"), PathBuf::from("/docs/b.csv")]
        );
        assert!(rows.marked().contains(&PathBuf::from("/docs/b.csv")));
    }
    #[test]
    fn marks_survive_directory_changes_and_filter_enter_does_not_confirm() {
        let theme = Theme::new(false);
        let mut browser = FileBrowser::new(PaneId("files"), vec![], theme);
        browser.replace("/docs".into(), vec![entry("/docs/a.csv", false)], theme);
        browser.action(Action::Toggle);
        browser.replace(
            "/docs/nested".into(),
            vec![entry("/docs/nested/b.csv", false)],
            theme,
        );
        browser.action(Action::Toggle);
        browser.action(Action::Filter);
        browser.paste("missing");
        assert!(matches!(browser.action(Action::Accept), Outcome::None));
        assert_eq!(browser.context().mode, Mode::Normal);
        assert!(browser.dialog.picker.rows.current().is_none());
        assert_eq!(browser.action(Action::Accept), Outcome::None);
        let Outcome::Accept(paths) = browser.action(Action::Custom("confirmFiles")) else {
            panic!()
        };
        assert_eq!(
            paths,
            vec![
                PathBuf::from("/docs/a.csv"),
                PathBuf::from("/docs/nested/b.csv")
            ]
        );
    }
    #[test]
    fn directory_activation_is_navigation_and_typed_paths_are_host_requests() {
        let theme = Theme::new(false);
        let mut browser = FileBrowser::new(PaneId("files"), vec![], theme);
        browser.replace("/docs".into(), vec![entry("/docs/nested", true)], theme);
        browser.action(Action::Toggle);
        assert_eq!(
            browser.action(Action::Accept),
            Outcome::Directory("/docs/nested".into())
        );
        browser.action(Action::Custom("filePath"));
        browser.text(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('u'),
            crossterm::event::KeyModifiers::CONTROL,
        ));
        browser.paste("~/Downloads");
        assert_eq!(
            browser.action(Action::Accept),
            Outcome::Browse("~/Downloads".into())
        );
    }
    #[cfg(unix)]
    #[test]
    fn identical_labels_keep_native_file_directory_and_parent_paths() {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

        let theme = Theme::new(false);
        let mut browser = FileBrowser::new(PaneId("files"), vec![], theme);
        let root = PathBuf::from("/docs");
        let names = [OsStr::from_bytes(b"a\xfe"), OsStr::from_bytes(b"a\xff")];
        let paths = names.map(|name| root.join(name));
        assert_ne!(paths[0], paths[1]);
        let entries = |directory| {
            paths
                .iter()
                .map(|path| Entry {
                    path: path.clone(),
                    label: "same".into(),
                    directory,
                })
                .collect()
        };
        for path in &paths {
            browser.replace(root.clone(), entries(true), theme);
            assert!(browser.dialog.picker.rows.select(path));
            assert_eq!(
                browser.action(Action::Accept),
                Outcome::Directory(path.clone())
            );
            browser.replace(path.join("child"), vec![], theme);
            assert_eq!(
                browser.action(Action::Parent),
                Outcome::Directory(path.clone())
            );
            browser.action(Action::Custom("filePath"));
            assert_eq!(browser.input().unwrap().1.value(), "");
            browser.paste("a\u{fffd}");
            assert_eq!(
                browser.action(Action::Accept),
                Outcome::Browse("a\u{fffd}".into())
            );
        }
        browser.replace(root, entries(false), theme);
        for path in &paths {
            assert!(browser.dialog.picker.rows.select(path));
            browser.action(Action::Toggle);
        }
        assert_eq!(
            browser.action(Action::Accept),
            Outcome::Accept(paths.to_vec())
        );
    }
    #[test]
    fn widget_routes_path_filter_and_hidden_file_selection_without_io() {
        use crate::{
            Widget,
            focus::{Focus, Kind, Target},
            interaction::{InputDispatcher, InputResult},
            keys::Keymap,
            pane::{Pane, PaneHost},
            widget::Event,
        };
        use crossterm::event::{
            KeyCode, KeyEvent, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
        };
        use ratatui::{Terminal, backend::TestBackend};
        use std::time::Instant;
        let pane = PaneId("files");
        let theme = Theme::new(false);
        let mut browser = FileBrowser::new(pane, vec![], theme);
        browser.replace(
            "/docs".into(),
            vec![entry("/docs/nested", true), entry("/docs/a.csv", false)],
            theme,
        );
        let mut input = InputDispatcher::new(Keymap::new(vec![]).unwrap());
        let mut focus = Focus::new(vec![Target::new(pane, Kind::List)], pane).unwrap();
        let mut host = PaneHost::<()>::default();
        let dispatch = |browser: &mut FileBrowser,
                        input: &mut InputDispatcher,
                        host: &mut PaneHost<()>,
                        focus: &mut Focus,
                        event| {
            input
                .event(host, focus, browser, event, Instant::now())
                .unwrap()
        };
        let key = |code| Event::Key(KeyEvent::new(code, KeyModifiers::NONE));
        assert_eq!(
            dispatch(
                &mut browser,
                &mut input,
                &mut host,
                &mut focus,
                key(KeyCode::Enter)
            ),
            InputResult::Message(Outcome::Directory("/docs/nested".into()))
        );
        browser
            .dialog
            .picker
            .rows
            .select(&PathBuf::from("/docs/a.csv"));
        dispatch(
            &mut browser,
            &mut input,
            &mut host,
            &mut focus,
            key(KeyCode::Char(' ')),
        );
        dispatch(
            &mut browser,
            &mut input,
            &mut host,
            &mut focus,
            key(KeyCode::Char('/')),
        );
        dispatch(
            &mut browser,
            &mut input,
            &mut host,
            &mut focus,
            Event::Paste("missing".into()),
        );
        assert_eq!(
            dispatch(
                &mut browser,
                &mut input,
                &mut host,
                &mut focus,
                key(KeyCode::Enter)
            ),
            InputResult::Handled
        );
        assert_eq!(browser.copy_text().as_deref(), Some("/docs/a.csv"));
        assert!(
            browser
                .commands()
                .iter()
                .any(|command| command.action == Action::Custom("confirmFiles"))
        );
        assert_eq!(
            dispatch(
                &mut browser,
                &mut input,
                &mut host,
                &mut focus,
                Event::Action(Action::Custom("confirmFiles"), 1)
            ),
            InputResult::Message(Outcome::Accept(vec!["/docs/a.csv".into()]))
        );
        browser.replace("/docs".into(), vec![entry("/docs/a.csv", false)], theme);
        let mut terminal = Terminal::new(TestBackend::new(40, 10)).unwrap();
        focus.set_area(pane, Rect::new(0, 0, 40, 10));
        terminal
            .draw(|frame| {
                Pane::new("files")
                    .with_widget(&mut browser)
                    .draw(frame, frame.area(), theme)
            })
            .unwrap();
        let position = (0..10)
            .flat_map(|y| (0..40).map(move |x| Position::new(x, y)))
            .find(|p| browser.dialog.picker.rows.row_at(*p).is_some())
            .unwrap();
        let mouse = Event::Mouse(MouseEvent {
            kind: MouseEventKind::Down(MouseButton::Left),
            column: position.x,
            row: position.y,
            modifiers: KeyModifiers::NONE,
        });
        dispatch(
            &mut browser,
            &mut input,
            &mut host,
            &mut focus,
            mouse.clone(),
        );
        assert!(browser.marked.is_empty());
        dispatch(
            &mut browser,
            &mut input,
            &mut host,
            &mut focus,
            key(KeyCode::Char('o')),
        );
        assert_eq!(browser.context().mode, Mode::Insert);
        dispatch(
            &mut browser,
            &mut input,
            &mut host,
            &mut focus,
            Event::Key(KeyEvent::new(KeyCode::Char('u'), KeyModifiers::CONTROL)),
        );
        dispatch(
            &mut browser,
            &mut input,
            &mut host,
            &mut focus,
            Event::Paste("~/Downloads".into()),
        );
        assert_eq!(
            dispatch(&mut browser, &mut input, &mut host, &mut focus, mouse),
            InputResult::Ignored
        );
        assert_eq!(
            dispatch(
                &mut browser,
                &mut input,
                &mut host,
                &mut focus,
                key(KeyCode::Enter)
            ),
            InputResult::Message(Outcome::Browse("~/Downloads".into()))
        );
        assert_eq!(
            dispatch(
                &mut browser,
                &mut input,
                &mut host,
                &mut focus,
                key(KeyCode::Esc)
            ),
            InputResult::Message(Outcome::Close)
        );
    }
}
