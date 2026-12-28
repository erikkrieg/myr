use crate::{
    commands::{Command, Commands},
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
    error: Option<&'static str>,
}
impl FormCommands {
    pub fn new(mut entries: Vec<Command>) -> Self {
        entries.push(Command::quit().require_exact_name());
        let catalog = Commands::new(entries).unwrap();
        let picker = catalog.picker();
        Self {
            catalog,
            input: TextInput::default(),
            picker,
            error: None,
        }
    }
    fn refresh(&mut self) {
        self.picker = self.catalog.complete(&self.input);
        self.error = None;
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
            KeyCode::Enter => return self.action(Action::Accept).message(),
            KeyCode::Tab => return self.action(Action::FocusNext).message(),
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
                    if action == Action::FocusNext {
                        self.input.set(command.name);
                        self.refresh();
                    } else if command.requires_exact_name
                        && !command.matches_exactly(self.input.value())
                    {
                        self.error = Some("Press Tab to complete");
                    } else {
                        return Outcome::Message(command.action);
                    }
                } else {
                    self.error = Some("No matching command");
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
                self.picker.rows.select(&index);
                self.action(Action::Accept).message()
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
        let error_height = u16::from(self.error.is_some());
        let height = (1 + self.picker.rows.ids().len().min(3) as u16 + error_height)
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
            Constraint::Length(error_height),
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
        if let Some(error) = self.error {
            frame.render_widget(Paragraph::new(theme.line(error, Role::Negative)), areas[2]);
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::theme::Theme;
    use ratatui::{Terminal, backend::TestBackend};

    #[test]
    fn clicking_a_partial_discard_match_requires_completion_just_like_enter() {
        let discard = Action::Custom("discardFormEdit");
        let mut menu = FormCommands::new(vec![
            Command::new("discardEdit", "Discard editor draft", discard).require_exact_name(),
        ]);
        menu.paste("draft");
        let mut terminal = Terminal::new(TestBackend::new(42, 6)).unwrap();
        terminal
            .draw(|frame| {
                let area = frame.area();
                menu.render(
                    frame,
                    View {
                        area,
                        outer: area,
                        bordered: false,
                        focused: true,
                        theme: Theme::new(false),
                    },
                );
            })
            .unwrap();
        let row = (0..6)
            .find(|y| {
                (0..42)
                    .map(|x| terminal.backend().buffer()[(x, *y)].symbol())
                    .collect::<String>()
                    .contains("discardEdit")
            })
            .unwrap();
        assert_eq!(
            menu.mouse(MouseEvent {
                kind: MouseEventKind::Down(MouseButton::Left),
                column: 2,
                row,
                modifiers: KeyModifiers::NONE,
            }),
            None
        );
        assert!(menu.error.is_some());
        assert_eq!(menu.key(KeyCode::Enter.into()), None);
        assert_eq!(menu.key(KeyCode::Tab.into()), None);
        assert_eq!(menu.key(KeyCode::Enter.into()), Some(discard));
    }
}
