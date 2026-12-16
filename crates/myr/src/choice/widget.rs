use super::{ChoiceDialog, ChoiceResult};
use crate::{
    Widget,
    focus::{Context, Kind, Mode, PaneId},
    input_area::{InputArea, InputPlacement, InputScope},
    keys::{Action, Binding, CommandScope, Dispatch, Key, Keymap, KeymapOptions},
    layout::{Options, WidgetSettings},
    widget::{Event, Outcome, View},
};
use crossterm::event::{KeyCode, KeyEventKind, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    widgets::Paragraph,
};
use std::time::Instant;

/// Filtering policy and input placement shared by single- and multi-select choices.
#[derive(Clone, Copy, Debug)]
pub struct ChoiceSettings {
    /// Enables the filter control and the widget’s `Filter` action. Defaults to `true`.
    pub filter_enabled: bool,
    /// Where to display the active filter editor. Defaults to the pane’s bottom border.
    pub input: InputPlacement,
}
impl Default for ChoiceSettings {
    fn default() -> Self {
        Self {
            filter_enabled: true,
            input: InputPlacement::bottom_border(),
        }
    }
}
impl ChoiceSettings {
    /// Returns the defaults and validator for `filter.enable`, `filter.location`, and `input`.
    pub fn registration() -> WidgetSettings {
        WidgetSettings::new(
            Options::object([
                (
                    "filter",
                    Options::object([("enable", true.into()), ("location", "pane".into())]),
                ),
                ("input", "bottomBorder".into()),
            ]),
            |values| {
                values.only(&["filter", "input"])?;
                let filter = values.get("filter")?;
                filter.only(&["enable", "location"])?;
                Ok(Self {
                    filter_enabled: filter.get("enable")?.boolean()?.value,
                    input: InputPlacement {
                        scope: filter
                            .get("location")?
                            .choice(&[("pane", InputScope::Pane), ("screen", InputScope::Screen)])?
                            .value,
                        presentation: crate::input_area::input_presentation(values.get("input")?)?,
                    },
                })
            },
        )
    }
}

/// A temporary multi-select view over retained choices; no list or marks are copied.
pub struct MultiChoice<'a, Id: Ord> {
    pub(super) dialog: &'a mut ChoiceDialog<Id>,
}
impl<Id: Ord + Clone> Widget for ChoiceDialog<Id> {
    type Settings = ChoiceSettings;
    type Message = ChoiceResult<Id>;
    fn configure(&mut self, settings: &ChoiceSettings) {
        self.settings = *settings;
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        Some(Context {
            pane,
            ..self.context()
        })
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.widget_bindings(pane, false)
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.render_in(frame, view, frame.area());
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        self.choice_event(event, now, false, Self::action)
    }
}
impl<Id: Ord + Clone> Widget for MultiChoice<'_, Id> {
    type Settings = ChoiceSettings;
    type Message = ChoiceResult<Vec<Id>>;
    fn configure(&mut self, settings: &ChoiceSettings) {
        self.dialog.configure(settings);
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        Widget::context(self.dialog, pane)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        self.dialog.widget_bindings(pane, true)
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.dialog.render_in(frame, view, frame.area());
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        self.dialog
            .choice_event(event, now, true, ChoiceDialog::multi_action)
    }
}
impl<Id: Ord + Clone> ChoiceDialog<Id> {
    fn widget_bindings(&self, pane: PaneId, multiple: bool) -> Vec<Binding> {
        let mut bindings: Vec<_> = Keymap::standard()
            .into_iter()
            .filter(|b| b.kind == Some(Kind::List))
            .filter(|b| b.action != Action::Filter || self.settings.filter_enabled)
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
        if multiple {
            for binding in &mut bindings {
                if binding.action == Action::Accept && binding.modes.contains(&Mode::Normal) {
                    binding.label = "Accept marked choices".into();
                }
            }
            bindings.push(
                Binding::new(vec![Key::char(' ')], Action::Toggle, "Toggle choice")
                    .pane(pane)
                    .command_scope(CommandScope::Pane)
                    .modes(&[Mode::Normal]),
            );
        }
        bindings
    }
    /// Render choices and their filter within a host-provided screen content area.
    pub fn render_in(&mut self, frame: &mut Frame, mut view: View, screen: Rect) {
        self.area = view.outer;
        let input = (view.focused && self.filter.is_some()).then(|| {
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
        self.filter_control = Rect::new(
            view.area.x,
            view.area.y,
            view.area.width,
            if self.settings.filter_enabled {
                view.area.height.min(1)
            } else {
                0
            },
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
    fn choice_event<Selection>(
        &mut self,
        event: Event,
        now: Instant,
        multiple: bool,
        mut action: impl FnMut(&mut Self, Action) -> ChoiceResult<Selection>,
    ) -> Outcome<ChoiceResult<Selection>> {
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
                    self.widget_bindings(self.pane, multiple),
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
            Event::Action(Action::Filter, _) if !self.settings.filter_enabled => {
                return Outcome::Ignored;
            }
            Event::Action(request, count) => {
                if let Some(motion) =
                    crate::widget::motion(request, count, self.picker.rows.scroll_metrics().visible)
                {
                    self.picker.rows.move_cursor(motion);
                    ChoiceResult::None
                } else if matches!(
                    request,
                    Action::Accept | Action::Escape | Action::Parent | Action::Filter
                ) || (multiple && request == Action::Toggle && self.filter.is_none())
                {
                    action(self, request)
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
                    } else if multiple {
                        self.multi_action(Action::Toggle);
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
