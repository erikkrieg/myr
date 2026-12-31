use super::{Field, FieldInput, FormSession};
use crate::{
    actions::Hint,
    focus::Mode,
    keys::Action,
    pane::Pane,
    theme::{Role, Theme},
};
use ratatui::{Frame, layout::Rect, style::Modifier, text::Line};
use unicode_width::UnicodeWidthStr;

impl Field {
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
        let inner = pane.render(frame, area, theme);
        if editing && area.width >= 2 && area.height >= 3 {
            let border = theme.style(role).add_modifier(Modifier::BOLD);
            let buffer = frame.buffer_mut();
            for y in [area.y, area.bottom() - 1] {
                buffer.set_style(Rect::new(area.x, y, area.width, 1), border);
            }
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
                (FocusNext, "first"),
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
