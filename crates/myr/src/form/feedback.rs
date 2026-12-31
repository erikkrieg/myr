use super::{Field, FieldInput, FormSession};
use crate::{
    actions::Hint,
    focus::Mode,
    keys::Action,
    pane::Pane,
    theme::{Role, Theme},
};
use ratatui::{
    Frame,
    layout::{Margin, Rect},
    style::Modifier,
    text::Line,
    widgets::{Paragraph, Wrap},
};
use unicode_width::UnicodeWidthStr;

impl Field {
    fn compact(area: Rect) -> bool {
        area.height < 3 || area.width < 6
    }

    pub(super) fn activation_area(area: Rect) -> Rect {
        if !Self::compact(area) {
            return area.inner(Margin::new(1, 1));
        }
        let heading = u16::from(area.height > 1);
        Rect::new(area.x, area.y + heading, area.width, area.height - heading)
    }

    fn indicator(&self, editing: bool) -> (&'static str, Role) {
        match (editing, &self.input) {
            (true, FieldInput::Select(_)) => ("SELECT", Role::Accent2),
            (true, _) => ("INSERT", Role::Positive),
            (false, FieldInput::Select(_)) => ("i to choose", Role::Accent),
            (false, _) => ("i to type", Role::Accent),
        }
    }

    pub(super) fn render_frame(
        &self,
        frame: &mut Frame,
        area: Rect,
        theme: Theme,
        focused: bool,
        editing: bool,
    ) -> Rect {
        if area.height <= 1 {
            return area;
        }
        let mut label = self.label.clone();
        if self.changed() {
            label.push_str(" *");
        }
        let mut pane = Pane::new(&label).focused(focused);
        let (badge, role) = self.indicator(editing);
        let width = usize::from(area.width);
        if focused && width >= (label.width() + badge.len() + 7).max(2 * badge.len() + 6) {
            pane = pane.title_right(
                theme
                    .line(badge, role)
                    .style(theme.style(role).add_modifier(Modifier::BOLD)),
            );
        }
        let inner = if Self::compact(area) {
            pane.borderless().render(frame, area, theme)
        } else {
            pane.render(frame, area, theme)
        };
        if editing {
            let border = theme.style(role).add_modifier(Modifier::BOLD);
            let buffer = frame.buffer_mut();
            buffer.set_style(Rect::new(area.x, area.y, area.width, 1), border);
            if Self::compact(area) {
                return inner;
            }
            buffer.set_style(Rect::new(area.x, area.bottom() - 1, area.width, 1), border);
            for y in area.y + 1..area.bottom() - 1 {
                for x in [area.x, area.right() - 1] {
                    buffer[(x, y)].set_symbol("┃").set_style(border);
                }
            }
        }
        inner
    }
}

impl FormSession {
    pub(super) fn render_feedback(
        &self,
        frame: &mut Frame,
        mut area: Rect,
        theme: Theme,
        hint: &str,
        error: Option<&str>,
    ) -> Rect {
        let error = self.editor_error().or(error);
        let (message, role) = error.map_or((hint, Role::Muted), |e| (e, Role::Negative));
        if message.is_empty() || area.width == 0 || area.height < 2 {
            return area;
        }
        let text = Paragraph::new(theme.line(message, role)).wrap(Wrap { trim: false });
        let lines = text.line_count(area.width);
        let height = if error.is_some() {
            // Keep a framed field and compact button if possible. In smaller
            // panes a single error row still leaves room for the focused value.
            let available = area.height.saturating_sub(4).max(1);
            lines.min(usize::from(available)) as u16
        } else {
            let controls = self.form.field_height().saturating_add(1);
            if lines > usize::from(area.height.saturating_sub(controls)) {
                return area;
            }
            lines as u16
        };
        area.height -= height;
        frame.render_widget(text, Rect::new(area.x, area.bottom(), area.width, height));
        area
    }

    fn focused_field(&self) -> Option<&Field> {
        let id = self.focus.context().pane;
        self.form.fields.iter().find(|field| field.id == id)
    }

    /// Mode and focused control for a host heading. An open select shows the
    /// committed label alongside the pending choice.
    pub fn status_line(&self, theme: Theme) -> Line<'static> {
        let field = self.focused_field();
        let (mode, role) = match (self.mode(), field) {
            (Mode::Insert, Some(field)) => field.indicator(true),
            (Mode::Insert, None) => ("INSERT", Role::Positive),
            (mode, _) => (mode.label(), Role::Accent),
        };
        let name = field.map_or(self.focus.context().pane.0, |field| &field.label);
        let mut spans = vec![
            theme.span(mode, role),
            theme.span(format!("   {name}"), Role::Strong),
        ];
        if let Some(field) = field
            && let FieldInput::Select(input) = &field.input
            && let Some(choice) = input.preview_label()
        {
            let current = if field.unresolved() {
                "mixed"
            } else {
                input.label()
            };
            spans.push(theme.span(format!("   ·   current {current}"), Role::Muted));
            if choice != current {
                spans.push(theme.span(format!(" → {choice}"), Role::Accent2));
            }
        }
        Line::from(spans)
    }

    /// Suggested footer hints for the current field. Pass them to the active
    /// [action catalog](crate::actions::ActionCatalog::hint_line) to resolve keys.
    pub fn hints(&self) -> &'static [Hint<'static>] {
        use Action::*;
        let id = self.focus.context().pane;
        if self.form.is_cancel(id) {
            return &[
                (Accept, "cancel"),
                (FocusNext, "first"),
                (FocusPrevious, "previous"),
            ];
        }
        if self.mode() == Mode::Normal && self.form.adjustable(id) {
            return &[
                (Left, "adjust"),
                (Right, "adjust"),
                (Insert, "edit"),
                (FocusNext, "fields"),
                (super::FOCUS_SUBMIT, "focus button"),
                (super::SUBMIT, "submit"),
                (NextField, "fields"),
                (PreviousField, "fields"),
            ];
        }
        match (self.mode(), self.focused_field().map(|field| &field.input)) {
            (Mode::Insert, Some(FieldInput::Select(_))) => &[
                (Accept, "choose"),
                (Escape, "cancel"),
                (FocusNext, "choose & next"),
                (FocusPrevious, "choose & previous"),
            ],
            (Mode::Insert, Some(FieldInput::TextArea { .. })) => &[
                (FocusNext, "next"),
                (Accept, "new line"),
                (Escape, "normal"),
                (FocusPrevious, "previous"),
            ],
            (Mode::Insert, Some(FieldInput::Text(_))) => &[
                (FocusNext, "next"),
                (Accept, "finish"),
                (Escape, "normal"),
                (FocusPrevious, "previous"),
            ],
            (Mode::Insert, None) => &[
                (Accept, "submit"),
                (FocusNext, "next"),
                (FocusPrevious, "previous"),
                (Escape, "normal"),
            ],
            (Mode::Normal, None) => &[
                (Accept, "submit"),
                (PreviousField, "previous"),
                (FocusNext, "next"),
            ],
            (Mode::Normal, Some(_)) => &[
                (Insert, "edit"),
                (Accept, "edit"),
                (FocusNext, "fields"),
                (NextField, "fields"),
                (PreviousField, "fields"),
                (super::FOCUS_SUBMIT, "focus button"),
                (super::SUBMIT, "submit"),
                (Save, "save"),
            ],
            _ => &[],
        }
    }
}
