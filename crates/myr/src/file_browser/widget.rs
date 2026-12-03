use super::{FileBrowser, Outcome};
use crate::{
    Widget,
    choice::{ChoiceResult, ChoiceSettings},
    focus::{Context, Mode, PaneId},
    input_area::InputArea,
    keys::{Action, Binding, CommandScope, Dispatch, Key, Keymap, KeymapOptions},
    widget::{Event, Outcome as WidgetOutcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
};
use std::time::Instant;

impl FileBrowser {
    /// Render file choices and path/filter input within the host's screen content area.
    pub fn render_in(&mut self, frame: &mut Frame, mut view: View, screen: Rect) {
        if self.help {
            self.render_content(frame, view);
            return;
        }
        let input = (view.focused && self.path.is_some()).then(|| {
            InputArea::new(
                self.settings.input,
                view.outer,
                view.area,
                view.bordered,
                screen,
            )
        });
        if let Some(input) = &input {
            view.area = input.body;
        }
        self.dialog.render_in(frame, view, screen);
        if let (Some(input), Some(path)) = (input, &self.path) {
            input.render(frame, path, "> ", view.focused, view.theme);
        }
    }
}
impl Widget for FileBrowser {
    type Settings = ChoiceSettings;
    type Message = Outcome;

    fn configure(&mut self, settings: &ChoiceSettings) {
        self.settings = *settings;
        self.dialog.configure(settings);
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            ..FileBrowser::context(self)
        })
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings = self.dialog.bindings(pane);
        for binding in &mut bindings {
            binding.modes.retain(|mode| *mode != Mode::Insert);
        }
        bindings.retain(|binding| !binding.modes.is_empty());
        bindings.extend(
            [
                Binding::new(vec![Key::char(' ')], Action::Toggle, "Mark/unmark file"),
                Binding::new(
                    vec![Key::char('o')],
                    Action::Custom("filePath"),
                    "Enter a path",
                )
                .command("filePath"),
                Binding::new(vec![Key::char('h')], Action::Parent, "Parent directory"),
                Binding::new(
                    vec![Key::code(KeyCode::Backspace)],
                    Action::Parent,
                    "Parent directory",
                ),
            ]
            .map(|b| {
                b.pane(pane)
                    .command_scope(CommandScope::Pane)
                    .modes(&[Mode::Normal])
            }),
        );
        bindings.extend(
            [
                Binding::new(
                    vec![Key::code(KeyCode::Enter)],
                    Action::Accept,
                    "Browse path",
                ),
                Binding::new(vec![Key::code(KeyCode::Esc)], Action::Escape, "Cancel path"),
            ]
            .map(|b| {
                b.pane(pane)
                    .command_scope(CommandScope::Pane)
                    .modes(&[Mode::Insert])
            }),
        );
        for binding in &mut bindings {
            if binding.action == Action::Accept && binding.modes.contains(&Mode::Normal) {
                binding.label = "Open directory / accept files".into();
            }
        }
        bindings
    }
    fn commands(&self) -> Vec<crate::commands::Command> {
        if FileBrowser::context(self).mode != Mode::Normal || self.help {
            return vec![];
        }
        vec![crate::commands::Command::new(
            "confirmFiles",
            "Accept marked files, including hidden ones",
            Action::Custom("confirmFiles"),
        )]
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.render_in(frame, view, frame.area());
    }
    fn copy_text(&self) -> Option<String> {
        let paths = if self.marked.is_empty() {
            self.dialog
                .picker
                .rows
                .current()
                .into_iter()
                .collect::<Vec<_>>()
        } else {
            self.marked.iter().collect()
        };
        Some(
            paths
                .iter()
                .map(|p| p.to_string_lossy())
                .collect::<Vec<_>>()
                .join("\n"),
        )
    }
    fn copy_regions(&self) -> Option<Vec<Rect>> {
        Some(self.dialog.picker.rows.copy_regions())
    }
    fn event(&mut self, event: Event, now: Instant) -> WidgetOutcome<Outcome> {
        let event = match event {
            Event::Key(key) if key.kind == KeyEventKind::Release => return WidgetOutcome::Ignored,
            Event::Key(key) => {
                let map = Keymap::with_options(
                    self.bindings(FileBrowser::context(self).pane),
                    KeymapOptions {
                        counted_motions: false,
                    },
                )
                .expect("File browser bindings");
                match self.keys.feed(&map, FileBrowser::context(self), key, now) {
                    Dispatch::Action(action, count) => Event::Action(action, count.unwrap_or(1)),
                    Dispatch::Text(key) => {
                        self.text(key);
                        return WidgetOutcome::Handled;
                    }
                    Dispatch::Pending => return WidgetOutcome::Handled,
                    Dispatch::Ignored => return WidgetOutcome::Ignored,
                }
            }
            event => event,
        };
        let result = match event {
            Event::Paste(text) if self.input().is_some() => {
                self.paste(&text);
                Outcome::None
            }
            Event::Action(action, _) if self.path.is_some() || self.help => self.action(action),
            Event::Action(
                action @ (Action::Accept
                | Action::Parent
                | Action::Escape
                | Action::Toggle
                | Action::Custom("filePath" | "confirmFiles")),
                _,
            ) => self.action(action),
            Event::Mouse(_) if self.path.is_some() || self.help => return WidgetOutcome::Ignored,
            Event::Mouse(mouse)
                if self.path.is_none()
                    && !self.help
                    && mouse.kind == MouseEventKind::Down(MouseButton::Left)
                    && self
                        .focus_at(Position::new(mouse.column, mouse.row))
                        .is_some() =>
            {
                self.action(Action::Toggle)
            }
            _ => match self.dialog.event(event, now) {
                WidgetOutcome::Message(ChoiceResult::Close) => Outcome::Close,
                WidgetOutcome::Handled => Outcome::None,
                _ => return WidgetOutcome::Ignored,
            },
        };
        match result {
            Outcome::None => WidgetOutcome::Handled,
            result => WidgetOutcome::Message(result),
        }
    }
}
