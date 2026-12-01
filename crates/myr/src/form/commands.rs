use crate::{
    commands::Commands,
    input::TextInput,
    input_area::{InputLine, InputPresentation},
    keys::Action,
    picker::Picker,
    selection::Motion,
    theme::{Role, Theme},
};
use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Position, Rect},
    widgets::Paragraph,
};

pub(super) struct FormCommands {
    catalog: Commands,
    input: TextInput,
    picker: Picker<usize>,
    error: bool,
}
impl FormCommands {
    pub fn new(entries: Vec<crate::commands::Command>) -> Self {
        let catalog = Commands::new(entries).unwrap();
        let picker = catalog.picker();
        Self {
            catalog,
            input: TextInput::default(),
            picker,
            error: false,
        }
    }
    fn refresh(&mut self) {
        self.picker = self.catalog.complete(&self.input);
        self.error = false;
    }
    pub fn paste(&mut self, text: &str) {
        self.input.insert(text);
        self.refresh();
    }
    pub fn key(&mut self, key: KeyEvent) -> Option<Action> {
        if key.kind == KeyEventKind::Release {
            return None;
        }
        match key.code {
            KeyCode::Esc => return Some(Action::Escape),
            KeyCode::Char('j') if key.modifiers == KeyModifiers::CONTROL => {
                self.picker.rows.move_cursor(Motion::Down(1))
            }
            KeyCode::Char('k') if key.modifiers == KeyModifiers::CONTROL => {
                self.picker.rows.move_cursor(Motion::Up(1))
            }
            KeyCode::Down => self.picker.rows.move_cursor(Motion::Down(1)),
            KeyCode::Up => self.picker.rows.move_cursor(Motion::Up(1)),
            KeyCode::Enter | KeyCode::Tab => {
                if let Some(index) = self.picker.rows.current() {
                    let command = &self.catalog.entries()[*index];
                    if key.code == KeyCode::Enter {
                        return Some(command.action);
                    }
                    self.input.set(command.name);
                    self.refresh();
                } else {
                    self.error = true;
                }
            }
            _ => {
                let before = self.input.value().to_owned();
                self.input.edit(key);
                if self.input.value() != before {
                    self.refresh();
                }
            }
        }
        None
    }
    pub fn action(&mut self, action: Action) -> crate::widget::Outcome<Action> {
        use crate::widget::Outcome;
        match action {
            Action::Escape => Outcome::Message(Action::Escape),
            Action::Accept | Action::FocusNext => {
                if let Some(index) = self.picker.rows.current() {
                    let command = &self.catalog.entries()[*index];
                    if action == Action::Accept {
                        return Outcome::Message(command.action);
                    }
                    self.input.set(command.name);
                    self.refresh();
                } else {
                    self.error = true;
                }
                Outcome::Handled
            }
            _ => Outcome::Ignored,
        }
    }
    pub fn mouse(&mut self, event: MouseEvent) -> Option<Action> {
        match event.kind {
            MouseEventKind::Down(MouseButton::Left) => {
                let position = Position::new(event.column, event.row);
                let index = *self.picker.rows.row_at(position)?;
                Some(self.catalog.entries()[index].action)
            }
            MouseEventKind::ScrollDown => {
                self.picker.rows.scroll(1);
                None
            }
            MouseEventKind::ScrollUp => {
                self.picker.rows.scroll(-1);
                None
            }
            _ => None,
        }
    }
    pub fn height(&self) -> u16 {
        2 + self.picker.rows.ids().len().min(3) as u16 + u16::from(self.error)
    }
    pub fn render(&mut self, frame: &mut Frame, area: Rect, theme: Theme) {
        let separator = area.height.min(1);
        frame.render_widget(
            Paragraph::new(theme.line("─".repeat(area.width as usize), Role::Muted)),
            Rect {
                height: separator,
                ..area
            },
        );
        let body = Rect::new(
            area.x,
            area.y + separator,
            area.width,
            area.height - separator,
        );
        let areas = Layout::vertical([
            Constraint::Min(0),
            Constraint::Length(u16::from(self.error)),
            Constraint::Length(1),
        ])
        .split(body);
        self.catalog
            .table(theme)
            .render(frame, areas[0], &mut self.picker.rows, true, theme);
        if self.error {
            frame.render_widget(
                Paragraph::new(theme.line("No matching command", Role::Negative)),
                areas[1],
            );
        }
        InputLine {
            title: "Command",
            prefix: ": ",
            presentation: InputPresentation::Reserved,
            active: true,
        }
        .render(frame, areas[2], &self.input, theme);
    }
}
