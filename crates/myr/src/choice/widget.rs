use super::{ChoiceDialog, ChoiceResult};
use crate::{
    Widget,
    focus::{Context, Kind, Mode, PaneId},
    input_area::{InputArea, InputPlacement},
    keys::{Action, Binding, CommandScope, Dispatch, Key, Keymap, KeymapOptions},
    widget::{Event, Outcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    widgets::Paragraph,
};
use std::time::Instant;

impl<Id: Ord + Clone> Widget for ChoiceDialog<Id> {
    type Settings = ();
    type Message = ChoiceResult<Id>;
    fn configure(&mut self, _: &()) {}
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            ..self.context()
        })
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        let mut bindings: Vec<_> = Keymap::standard()
            .into_iter()
            .filter(|b| b.kind == Some(Kind::List))
            .map(|mut b| {
                b.modes.retain(|mode| *mode != Mode::Filter);
                b.pane(pane).command_scope(CommandScope::Pane)
            })
            .filter(|b| !b.modes.is_empty())
            .collect();
        bindings.extend(
            [
                Binding::new(
                    vec![Key::code(KeyCode::Esc)],
                    Action::Escape,
                    "Cancel filter / close choices",
                )
                .modes(&[Mode::Normal, Mode::Filter]),
                Binding::new(
                    vec![Key::code(KeyCode::Enter)],
                    Action::Accept,
                    "Accept filter",
                )
                .modes(&[Mode::Filter]),
            ]
            .map(|b| b.pane(pane).command_scope(CommandScope::Pane)),
        );
        bindings
    }
    fn render(&mut self, frame: &mut Frame, mut view: View) {
        self.area = view.outer;
        let input = self.filter.as_ref().map(|_| {
            InputArea::new(
                InputPlacement::bottom_border(),
                view.outer,
                view.area,
                view.bordered,
                frame.area(),
            )
        });
        if let Some(input) = &input {
            view.area = input.body;
        }
        self.filter_control = Rect::new(
            view.area.x,
            view.area.y,
            view.area.width,
            view.area.height.min(1),
        );
        frame.render_widget(
            Paragraph::new(self.controls(view.theme)),
            self.filter_control,
        );
        view.area.y = view.area.y.saturating_add(self.filter_control.height);
        view.area.height = view.area.height.saturating_sub(self.filter_control.height);
        self.render_content(frame, view);
        if let (Some(input), Some(filter)) = (input, &self.filter) {
            input.render(frame, &filter.input, "/ ", view.focused, view.theme);
        }
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        let event = match event {
            Event::Key(key) if key.kind == KeyEventKind::Release => return Outcome::Ignored,
            Event::Key(key) if self.filter.is_some() => match key.code {
                KeyCode::Esc => Event::Action(Action::Escape, 1),
                KeyCode::Enter => Event::Action(Action::Accept, 1),
                _ => {
                    self.text(key);
                    return Outcome::Handled;
                }
            },
            Event::Key(key) => {
                let map = Keymap::with_options(
                    self.bindings(self.pane),
                    KeymapOptions {
                        counted_motions: false,
                    },
                )
                .expect("Choice bindings");
                match self.keys.feed(&map, ChoiceDialog::context(self), key, now) {
                    Dispatch::Action(a, count) => Event::Action(a, count.unwrap_or(1)),
                    Dispatch::Pending => return Outcome::Handled,
                    _ => return Outcome::Ignored,
                }
            }
            event => event,
        };
        let result = match event {
            Event::Action(action, count) => {
                if let Some(motion) =
                    crate::widget::motion(action, count, self.picker.rows.scroll_metrics().visible)
                {
                    self.picker.rows.move_cursor(motion);
                    ChoiceResult::None
                } else if matches!(
                    action,
                    Action::Accept | Action::Escape | Action::Parent | Action::Filter
                ) {
                    self.action(action)
                } else {
                    return Outcome::Ignored;
                }
            }
            Event::Paste(text) if self.filter.is_some() => {
                self.paste(&text);
                ChoiceResult::None
            }
            Event::Mouse(mouse) if self.area.contains(Position::new(mouse.column, mouse.row)) => {
                let position = Position::new(mouse.column, mouse.row);
                if mouse.kind == MouseEventKind::Down(MouseButton::Left) {
                    if self.filter_control.contains(position) {
                        self.begin_filter();
                    } else if self.focus_at(position).is_none() {
                        return Outcome::Ignored;
                    }
                } else if let Some(delta) = crate::scroll::wheel_delta(mouse) {
                    self.picker.rows.scroll(delta);
                } else {
                    return Outcome::Ignored;
                }
                ChoiceResult::None
            }
            _ => return Outcome::Ignored,
        };
        match result {
            ChoiceResult::None => Outcome::Handled,
            result => Outcome::Message(result),
        }
    }
}
