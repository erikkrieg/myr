use super::{Field, FieldInput, Form};
use crate::{
    focus::PaneId,
    input::TextInput,
    theme::{Role, Theme},
};
use ratatui::{
    Frame,
    layout::{Position, Rect},
    style::{Modifier, Style},
};
use unicode_width::UnicodeWidthStr;

/// One movement through a field's values in Normal mode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Step {
    /// `h`, Left or the left chevron.
    Previous,
    /// `l`, Right or the right chevron.
    Next,
}

impl Step {
    /// Signed increment for numeric fields.
    pub fn delta(self) -> i32 {
        match self {
            Self::Previous => -1,
            Self::Next => 1,
        }
    }
}

pub(super) type Adjust = Box<dyn Fn(&str, Step) -> Option<String> + Send + Sync>;

impl Field {
    /// Step through values with `h/l`, Left/Right or a click in Normal mode.
    /// The callback receives the current draft (empty for a mixed field).
    /// Return `None` to leave it untouched. A select accepts only its own values.
    ///
    /// On entering a single-line editor, typing or pasting replaces the
    /// underlined value. Move the cursor first to edit part of the value.
    /// The host still validates typed values on submission.
    ///
    /// ```
    /// use myr::{focus::PaneId, form::{Field, Form, Step}};
    /// let size = PaneId("size");
    /// let field = Field::new(size, "Size", "10").on_adjust(|value, step| {
    ///     let n = value.parse::<u32>().ok()?;
    ///     Some(n.saturating_add_signed(step.delta()).clamp(1, 64).to_string())
    /// });
    /// let mut form = Form::new(vec![field])?;
    /// assert!(form.adjust(size, Step::Previous));
    /// assert_eq!(form.value(size), Some("9"));
    /// # Ok::<(), &'static str>(())
    /// ```
    #[must_use]
    pub fn on_adjust(
        mut self,
        adjust: impl Fn(&str, Step) -> Option<String> + Send + Sync + 'static,
    ) -> Self {
        self.adjust = Some(Box::new(adjust));
        self
    }

    pub(super) fn render_adjustment(
        &self,
        frame: &mut Frame,
        area: Rect,
        theme: Theme,
    ) -> Option<Arrows> {
        self.adjust.as_ref()?;
        let value = match &self.input {
            FieldInput::Text(input) => input.value(),
            FieldInput::Select(input) => input.label(),
            FieldInput::TextArea { .. } => return None,
        };
        let width = value.width() + 4;
        if area.is_empty() || width > usize::from(area.width) {
            return None;
        }
        let left = Rect::new(area.x, area.y, 2, 1);
        let right = Rect::new(area.x + width as u16 - 2, area.y, 2, 1);
        frame.render_widget(theme.line("‹", Role::Accent), left);
        frame.render_widget(
            theme.line(value, Role::Text),
            Rect::new(left.right(), area.y, right.x - left.right(), 1),
        );
        frame.render_widget(theme.line(" ›", Role::Accent), right);
        Some(Arrows {
            id: self.id,
            left,
            right,
        })
    }
}

pub(super) fn underline(frame: &mut Frame, area: Rect, input: &TextInput) {
    let (text, _) = input.viewport(usize::from(area.width));
    let width = text.width().min(usize::from(area.width)) as u16;
    frame.buffer_mut().set_style(
        Rect { width, ..area },
        Style::default().add_modifier(Modifier::UNDERLINED),
    );
}

pub(super) struct Arrows {
    id: PaneId,
    pub(super) left: Rect,
    pub(super) right: Rect,
}

impl Form {
    pub(super) fn adjustable(&self, id: PaneId) -> bool {
        self.fields
            .iter()
            .any(|field| field.id == id && field.adjust.is_some())
    }

    /// Take a single step. Returns whether it changed the draft. Unknown
    /// fields, unavailable choices and declined steps leave the draft alone.
    pub fn adjust(&mut self, id: PaneId, step: Step) -> bool {
        let Some(field) = self.fields.iter_mut().find(|f| f.id == id) else {
            return false;
        };
        let value = field.input.value();
        let Some(next) = field.adjust.as_ref().and_then(|adjust| adjust(value, step)) else {
            return false;
        };
        if (value == next && !field.unresolved()) || !field.input.accepts(&next) {
            return false;
        }
        field.input.set(&next);
        field.assigned = true;
        self.follow_focus = true;
        true
    }

    pub(super) fn step_at(&self, id: PaneId, pos: Position) -> Option<Step> {
        let arrows = self.arrows.as_ref().filter(|arrows| arrows.id == id)?;
        if arrows.left.contains(pos) {
            Some(Step::Previous)
        } else if arrows.right.contains(pos) {
            Some(Step::Next)
        } else {
            None
        }
    }
}
