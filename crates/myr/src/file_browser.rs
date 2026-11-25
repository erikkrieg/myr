//! File selection over host-supplied listings; no filesystem access or file policy.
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
#[derive(Clone)]
pub struct Entry {
    pub path: PathBuf,
    pub label: String,
    pub directory: bool,
}
pub enum Outcome {
    None,
    Browse(String),
    Accept(Vec<PathBuf>),
    Close,
}
pub struct FileBrowser {
    title: String,
    help_title: String,
    pub dialog: ChoiceDialog<PathBuf>,
    pub directory: PathBuf,
    entries: Vec<Entry>,
    marked: BTreeSet<PathBuf>,
    path: Option<TextInput>,
    help: bool,
}
impl FileBrowser {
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
            entries: vec![],
            marked: selected.into_iter().collect(),
            path: None,
            help: false,
        }
        .with_entries(vec![], theme)
    }
    pub fn with_titles(mut self, title: impl Into<String>, help_title: impl Into<String>) -> Self {
        self.title = title.into();
        self.help_title = help_title.into();
        self
    }
    fn with_entries(mut self, entries: Vec<Entry>, theme: Theme) -> Self {
        self.replace(self.directory.clone(), entries, theme);
        self
    }
    pub fn replace(&mut self, directory: PathBuf, entries: Vec<Entry>, theme: Theme) {
        self.directory = directory;
        self.entries = entries;
        let items = self
            .entries
            .iter()
            .map(|e| Item::new(e.path.clone(), &e.label, "").search_terms(e.path.to_string_lossy()))
            .collect();
        self.dialog.picker = Picker::new(items).expect("Unique paths");
        self.dialog.table = Table::new(
            vec![
                Column::text("Path", |e: &&Entry| theme.line(&e.label, Role::Text)).unsortable(),
                Column::content("Type", |e: &&Entry| {
                    theme.line(if e.directory { "Directory" } else { "File" }, Role::Muted)
                })
                .unsortable(),
            ],
            self.entries.iter().map(|e| (e.path.clone(), e)).collect(),
            None,
        )
        .unwrap()
        .without_header();
        for path in &self.marked {
            if self.dialog.picker.rows.select(path) {
                self.dialog.picker.rows.toggle();
            }
        }
        self.dialog
            .picker
            .rows
            .move_cursor(crate::selection::Motion::First);
    }
    pub fn focus_at(&mut self, position: Position) -> Option<PathBuf> {
        if self.path.is_some() || self.help {
            return None;
        }
        self.dialog.focus_at(position)
    }
    pub fn is_directory(&self, path: &std::path::Path) -> bool {
        self.entries.iter().any(|e| e.path == path && e.directory)
    }
    pub fn include(&mut self, path: PathBuf) -> Vec<PathBuf> {
        self.marked.insert(path);
        self.marked.iter().cloned().collect()
    }
    pub fn context(&self) -> Context {
        let mut c = self.dialog.context();
        if self.path.is_some() {
            c.mode = Mode::Insert;
        }
        c
    }
    pub fn text(&mut self, key: KeyEvent) {
        if let Some(input) = &mut self.path {
            input.edit(key);
        } else {
            self.dialog.text(key)
        }
    }
    pub fn paste(&mut self, text: &str) {
        if let Some(input) = &mut self.path {
            input.insert(text);
        } else {
            self.dialog.paste(text)
        }
    }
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
                    self.path = Some(TextInput::new(self.directory.to_string_lossy()));
                    return Outcome::None;
                }
                Action::Custom("confirmFiles") => {
                    return Outcome::Accept(self.marked.iter().cloned().collect());
                }
                Action::Toggle => {
                    if let Some(path) = self.dialog.picker.rows.current().cloned()
                        && self.entries.iter().any(|e| e.path == path && !e.directory)
                    {
                        if !self.marked.remove(&path) {
                            self.marked.insert(path);
                        }
                        self.dialog.picker.rows.toggle();
                    }
                    return Outcome::None;
                }
                Action::Parent => {
                    return Outcome::Browse(
                        self.directory
                            .parent()
                            .unwrap_or(&self.directory)
                            .to_string_lossy()
                            .into(),
                    );
                }
                Action::Accept => {
                    if let Some(path) = self.dialog.picker.rows.current()
                        && let Some(e) = self.entries.iter().find(|e| &e.path == path)
                    {
                        return if e.directory {
                            Outcome::Browse(path.to_string_lossy().into())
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
    pub fn render_content(&mut self, frame: &mut Frame, view: crate::widget::View) {
        if self.help {
            let lines = [
                ("j/k", "Move"),
                ("/", "Filter nested paths"),
                ("Space", "Mark/unmark a file"),
                ("Enter/l", "Open directory or accept files"),
                ("h", "Parent directory"),
                ("o", "Enter a path"),
                ("y", "Confirm marked files, including hidden ones"),
                ("Esc", "Cancel"),
            ]
            .map(|(key, label)| view.theme.hint_line(&[(key, label)]));
            frame.render_widget(ratatui::widgets::Paragraph::new(lines.to_vec()), view.area);
        } else {
            self.dialog.render_content(frame, view);
        }
    }
    pub fn input(&self) -> Option<(&'static str, &crate::input::TextInput)> {
        self.path
            .as_ref()
            .map(|input| ("> ", input))
            .or_else(|| self.dialog.filter_input().map(|input| ("/ ", input)))
    }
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
        assert!(
            matches!(browser.action(Action::Accept),Outcome::Browse(path) if path=="/docs/nested")
        );
        browser.action(Action::Custom("filePath"));
        browser.text(crossterm::event::KeyEvent::new(
            crossterm::event::KeyCode::Char('u'),
            crossterm::event::KeyModifiers::CONTROL,
        ));
        browser.paste("~/Downloads");
        assert!(
            matches!(browser.action(Action::Accept),Outcome::Browse(path) if path=="~/Downloads")
        );
    }
}
