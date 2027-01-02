use super::{ButtonIcon, Face, Trim};
use crate::{
    Widget,
    commands::Command,
    focus::{Context, Kind, Mode, PaneId},
    keys::{Action, Binding, CommandScope, Key},
    theme::Theme,
    widget::{Event, Outcome, View},
};
use crossterm::event::{KeyCode, MouseButton, MouseEventKind};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    text::{Line, Span},
};
use std::time::Instant;
use unicode_width::UnicodeWidthStr;

/// A labeled action in an `ActionPanel`, optionally bound to a shortcut.
pub struct ActionButton {
    /// Text shown on the button.
    pub label: String,
    /// Action the panel reports when the button is activated.
    pub action: Action,
    shortcut: Option<Key>,
    editable: bool,
    icon: Option<ButtonIcon>,
    trim: Trim,
}
impl ActionButton {
    /// Creates a button with no shortcut or `edit` command.
    pub fn new(label: impl Into<String>, action: Action) -> Self {
        Self {
            label: label.into(),
            action,
            shortcut: None,
            editable: false,
            icon: None,
            trim: Trim::default(),
        }
    }
    /// The button opens an app-supplied form; `e` / `:edit` invokes the same action.
    pub fn editable(mut self) -> Self {
        self.editable = true;
        self
    }
    /// Add a mark to the left of the label when space allows.
    #[must_use]
    pub fn icon(mut self, icon: ButtonIcon) -> Self {
        self.icon = Some(icon);
        self
    }
    /// Binds `key` in Normal mode unless a content overlay is active. The last
    /// button assigned this key overrides earlier single-key bindings for it.
    pub fn shortcut(mut self, key: Key) -> Self {
        self.shortcut = Some(key);
        self
    }
    fn shortcut_label(&self) -> Option<String> {
        let key = self.shortcut?.label();
        (self.label.split_whitespace().next() != Some(key.as_str())).then_some(key)
    }
    pub(crate) fn width(&self) -> usize {
        let padding = match (self.icon, self.shortcut_label()) {
            (Some(_), Some(key)) => 6 + key.width(),
            (None, Some(key)) => 3 + key.width(),
            _ => 4,
        };
        self.label.width().saturating_add(padding)
    }
    /// Draw one compact button and return its hit area. Use this in a custom
    /// widget that already handles focus and input. [`ActionPanel`] manages
    /// shortcuts, focus and clicks for a group of buttons.
    pub fn render(&mut self, frame: &mut Frame, area: Rect, focused: bool, theme: Theme) -> Rect {
        let area = area.intersection(frame.area());
        let area = Rect {
            height: area.height.min(1),
            width: self.width().min(usize::from(area.width)) as u16,
            ..area
        };
        let face = Face::new(theme, focused);
        let mut line = Line::raw(&self.label);
        if let Some(key) = self.shortcut_label() {
            let space = if self.icon.is_some() { "  " } else { " " };
            if self.width() <= usize::from(area.width) {
                line.push_span(Span::styled(format!("{space}{key}"), face.key));
            } else {
                line = Line::from(vec![
                    Span::styled(format!("{key} "), face.key),
                    Span::raw(&self.label),
                ]);
            }
        }
        face.draw(frame, area, line, self.icon, &mut self.trim);
        area
    }
}
/// A message from the panel’s content or one of its buttons.
#[derive(Debug, PartialEq, Eq)]
pub enum ActionPanelMessage<M> {
    /// The content widget emitted this message.
    Content(M),
    /// The panel received a button action for the application to handle.
    Action(Action),
}

/// A content widget followed by wrapping action buttons, within the same pane.
/// Tab switches between content and buttons; arrow keys choose a button.
pub struct ActionPanel<W> {
    /// The widget displayed above the buttons.
    pub content: W,
    buttons: Vec<ActionButton>,
    areas: Vec<Rect>,
    selected: usize,
    buttons_focused: bool,
    content_area: Rect,
}
impl<W> ActionPanel<W> {
    /// Starts with focus on `content`. Buttons wrap onto new rows in the supplied
    /// order. Keyboard navigation follows that order and stops at either end.
    pub fn new(content: W, buttons: Vec<ActionButton>) -> Self {
        Self {
            content,
            areas: vec![Rect::default(); buttons.len()],
            buttons,
            selected: 0,
            buttons_focused: false,
            content_area: Rect::default(),
        }
    }
    /// Returns the screen rectangle of the first button with this action.
    /// Returns `None` if that button has no visible area, including before the first render.
    pub fn button_area(&self, action: Action) -> Option<Rect> {
        self.buttons
            .iter()
            .position(|b| b.action == action)
            .map(|i| self.areas[i])
            .filter(|a| !a.is_empty())
    }
    fn positions(&self, width: u16) -> Vec<Rect> {
        let (mut x, mut y) = (0u16, 0u16);
        self.buttons
            .iter()
            .map(|button| {
                let length = button.width().min(usize::from(width)) as u16;
                if x > 0 && x.saturating_add(length) > width {
                    x = 0;
                    y = y.saturating_add(1);
                }
                let area = Rect::new(x, y, length, u16::from(width > 0));
                x = x.saturating_add(length).saturating_add(1);
                area
            })
            .collect()
    }
}
impl<W: Widget> Widget for ActionPanel<W> {
    type Settings = W::Settings;
    type Message = ActionPanelMessage<W::Message>;
    fn configure(&mut self, settings: &Self::Settings) {
        self.content.configure(settings);
    }
    fn validate_settings(
        &self,
        settings: &crate::layout::ResolvedWidgetSettings,
    ) -> Result<(), crate::layout::Error>
    where
        Self::Settings: 'static,
    {
        self.content.validate_settings(settings)
    }
    fn apply_validated(&mut self, settings: &crate::layout::ResolvedWidgetSettings)
    where
        Self::Settings: 'static,
    {
        self.content.apply_validated(settings)
    }
    fn context(&self, pane: PaneId) -> Option<Context> {
        if self.buttons_focused && !self.content.overlay_active() {
            Some(Context {
                pane,
                kind: Kind::Button,
                mode: Mode::Normal,
            })
        } else {
            self.content.context(pane)
        }
    }
    fn commands(&self) -> Vec<Command> {
        if self.buttons_focused && !self.content.overlay_active() {
            self.buttons
                .get(self.selected)
                .filter(|b| b.editable)
                .map(|b| vec![Command::new("edit", "Edit selected item", b.action)])
                .unwrap_or_default()
        } else {
            self.content.commands()
        }
    }
    fn take_editor_request(&mut self) -> Option<crate::editor::Request> {
        self.content.take_editor_request()
    }
    fn editor_finished(
        &mut self,
        result: std::io::Result<std::process::ExitStatus>,
    ) -> Outcome<Self::Message> {
        self.content
            .editor_finished(result)
            .map(ActionPanelMessage::Content)
    }
    fn copy_text(&self) -> Option<String> {
        self.content.copy_text()
    }
    fn copy_regions(&self) -> Option<Vec<ratatui::layout::Rect>> {
        self.content.copy_regions()
    }
    fn overlay_active(&self) -> bool {
        self.content.overlay_active()
    }
    fn captures_pointer(&self, button: MouseButton) -> bool {
        !self.buttons_focused && self.content.captures_pointer(button)
    }
    fn bindings(&self, pane: PaneId) -> Vec<Binding> {
        if self.content.overlay_active() {
            return self.content.bindings(pane);
        }
        let mut bindings = if self.buttons_focused {
            [
                (Key::code(KeyCode::Left), Action::Up, "Previous button"),
                (Key::code(KeyCode::Right), Action::Down, "Next button"),
                (Key::char('k'), Action::Up, "Previous button"),
                (Key::char('j'), Action::Down, "Next button"),
                (Key::code(KeyCode::Enter), Action::Accept, "Activate button"),
            ]
            .into_iter()
            .map(|(key, action, label)| {
                Binding::new(vec![key], action, label)
                    .pane(pane)
                    .command_scope(CommandScope::Pane)
            })
            .collect()
        } else {
            self.content.bindings(pane)
        };
        if self.buttons_focused && self.buttons.get(self.selected).is_some_and(|b| b.editable) {
            bindings.push(
                Binding::new(
                    vec![Key::char('e')],
                    self.buttons[self.selected].action,
                    "Edit selected item",
                )
                .command("edit")
                .pane(pane)
                .command_scope(CommandScope::Pane),
            );
        }
        let normal = self.context(pane).is_none_or(|c| c.mode == Mode::Normal);
        if !self.buttons.is_empty() && normal {
            bindings.retain(|b| !matches!(b.action, Action::FocusNext | Action::FocusPrevious));
            for (key, action) in [
                (Key::code(KeyCode::Tab), Action::FocusNext),
                (
                    Key {
                        code: KeyCode::BackTab,
                        modifiers: crossterm::event::KeyModifiers::SHIFT,
                    },
                    Action::FocusPrevious,
                ),
            ] {
                bindings.push(
                    Binding::new(vec![key], action, "Switch content / buttons")
                        .pane(pane)
                        .command_scope(CommandScope::Pane),
                );
            }
            for button in &self.buttons {
                if let Some(key) = button.shortcut {
                    bindings.retain(|b| b.keys != [key]);
                    bindings.push(
                        Binding::new(vec![key], button.action, button.label.clone())
                            .pane(pane)
                            .command_scope(CommandScope::Pane),
                    );
                }
            }
        }
        bindings
    }
    fn render(&mut self, frame: &mut Frame, view: View) {
        self.areas.fill(Rect::default());
        let positions = self.positions(view.area.width);
        let rows = positions.last().map_or(0, |r| r.y.saturating_add(r.height));
        let reserved = if rows == 0 {
            0
        } else {
            rows.saturating_add(1).min(view.area.height)
        };
        let body = Rect {
            height: view.area.height.saturating_sub(reserved),
            ..view.area
        };
        self.content_area = body;
        self.content.render(
            frame,
            View {
                area: body,
                focused: view.focused && (!self.buttons_focused || self.content.overlay_active()),
                ..view
            },
        );
        let available = reserved.saturating_sub(1);
        // Leave the spacer below the buttons when it carries the pane's input.
        let bottom_gap = view.bordered
            && view.theme.inset_pane_edge()
            && view.area.bottom() == view.outer.bottom().saturating_sub(1);
        let top = positions
            .get(self.selected)
            .map_or(0, |p| p.y.saturating_add(1).saturating_sub(available));
        for (i, (button, position)) in self.buttons.iter_mut().zip(positions).enumerate() {
            if position.y < top || position.y - top >= available {
                continue;
            }
            let area = Rect::new(
                view.area.x + position.x,
                body.bottom() + u16::from(!bottom_gap) + position.y - top,
                position.width,
                position.height,
            );
            let focused = view.focused && self.buttons_focused && i == self.selected;
            self.areas[i] = button.render(frame, area, focused, view.theme);
        }
    }
    fn event(&mut self, event: Event, now: Instant) -> Outcome<Self::Message> {
        if self.content.overlay_active() {
            return self
                .content
                .event(event, now)
                .map(ActionPanelMessage::Content);
        }
        if let Event::Mouse(mouse) = &event
            && mouse.kind == MouseEventKind::Down(MouseButton::Left)
        {
            let point = Position::new(mouse.column, mouse.row);
            if let Some(index) = self.areas.iter().position(|a| a.contains(point)) {
                self.selected = index;
                self.buttons_focused = true;
                return Outcome::Message(ActionPanelMessage::Action(self.buttons[index].action));
            }
            if self.content_area.contains(point) {
                self.buttons_focused = false;
            }
        }
        let normal = self
            .context(PaneId("action-panel"))
            .is_none_or(|c| c.mode == Mode::Normal);
        if let Event::Action(action, count) = &event
            && normal
            && !self.buttons.is_empty()
        {
            match action {
                Action::FocusNext | Action::FocusPrevious => {
                    self.buttons_focused = !self.buttons_focused;
                    return Outcome::Handled;
                }
                Action::Up if self.buttons_focused => {
                    self.selected = self.selected.saturating_sub(*count);
                    return Outcome::Handled;
                }
                Action::Down if self.buttons_focused => {
                    self.selected = self
                        .selected
                        .saturating_add(*count)
                        .min(self.buttons.len() - 1);
                    return Outcome::Handled;
                }
                Action::Accept if self.buttons_focused => {
                    return Outcome::Message(ActionPanelMessage::Action(
                        self.buttons[self.selected].action,
                    ));
                }
                action if self.buttons.iter().any(|b| b.action == *action) => {
                    return Outcome::Message(ActionPanelMessage::Action(*action));
                }
                _ => (),
            }
        }
        if self.buttons_focused {
            return Outcome::Ignored;
        }
        self.content
            .event(event, now)
            .map(ActionPanelMessage::Content)
    }
}
