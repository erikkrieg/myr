use crate::{
    commands::Commands,
    input::TextInput,
    input_area::{InputLine, InputPresentation},
    keys::Action,
    picker::Picker,
    selection::Motion,
    theme::Role,
    widget::View,
};
use crossterm::event::{
    KeyCode, KeyEvent, KeyEventKind, KeyModifiers, MouseButton, MouseEvent, MouseEventKind,
};
use ratatui::{
    Frame,
    layout::{Constraint, Layout, Position, Rect},
    widgets::{Clear, Paragraph},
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
    pub fn render(&mut self, frame: &mut Frame, view: View) {
        let theme = view.theme;
        let bottom = if view.bordered {
            view.outer.bottom().saturating_sub(1)
        } else {
            view.area.bottom().saturating_sub(1)
        };
        let height = (1 + self.picker.rows.ids().len().min(3) as u16 + u16::from(self.error))
            .min(bottom.saturating_sub(view.area.y));
        let surface = Rect::new(
            view.area.x,
            bottom.saturating_sub(height),
            view.area.width,
            height,
        )
        .intersection(view.outer);
        frame.render_widget(Clear, surface);
        theme.background(frame, surface);
        let areas = Layout::vertical([
            Constraint::Length(1),
            Constraint::Min(0),
            Constraint::Length(u16::from(self.error)),
        ])
        .split(surface);
        frame.render_widget(
            Paragraph::new(theme.line("─".repeat(areas[0].width as usize), Role::Muted)),
            areas[0],
        );
        self.catalog.table(theme).render(
            frame,
            areas[1],
            &mut self.picker.rows,
            view.focused,
            theme,
        );
        if self.error {
            frame.render_widget(
                Paragraph::new(theme.line("No matching command", Role::Negative)),
                areas[2],
            );
        }
        let input = InputLine {
            title: "Command",
            prefix: ": ",
            presentation: InputPresentation::Reserved,
            active: view.focused,
        };
        if view.bordered {
            input.render_on_border(frame, view.outer, &self.input, theme);
        } else {
            input.render(frame, view.area, &self.input, theme);
        }
    }
}
