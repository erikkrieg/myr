mod actions;
mod face;
mod trim;
use crate::{
    focus::{Focus, Kind, PaneId, Target},
    theme::Theme,
};
pub use actions::{ActionButton, ActionPanel, ActionPanelMessage};
pub use face::ButtonIcon;
use face::Face;
use ratatui::{
    Frame,
    layout::Rect,
    style::Style,
    text::{Line, Span},
};
use trim::Trim;
use unicode_width::UnicodeWidthStr;

/// A focusable button that highlights a hotkey in its label.
pub struct Button {
    id: PaneId,
    label: String,
    hotkey: char,
    hotkey_index: usize,
    trim: Trim,
    pub(crate) focus_on_shortcut: bool,
}
impl Button {
    /// Creates a button for `id` and highlights the first occurrence of `hotkey`.
    /// Returns an error if the label lacks that exact character, including case.
    pub fn new(id: PaneId, label: impl Into<String>, hotkey: char) -> Result<Self, &'static str> {
        let label = label.into();
        let hotkey_index = label
            .find(hotkey)
            .ok_or("Button hotkey must appear with the same case in its label")?;
        Ok(Self {
            id,
            label,
            hotkey,
            hotkey_index,
            trim: Trim::default(),
            focus_on_shortcut: false,
        })
    }
    /// In a form, make the Normal-mode shortcut focus this button for review.
    /// Enter or a click still submits. Explicit save commands remain available.
    #[must_use]
    pub fn focus_on_shortcut(mut self) -> Self {
        self.focus_on_shortcut = true;
        self
    }
    /// Returns the button’s target for inclusion in a `Focus` scope.
    pub fn target(&self) -> Target {
        Target::new(self.id, Kind::Button)
    }
    /// Draws the label on the first row of `area`. When `active`,
    /// registers the visible button cells with `focus` and highlights the focused button.
    pub fn render(
        &self,
        frame: &mut Frame,
        area: Rect,
        focus: &mut Focus,
        active: bool,
        theme: Theme,
    ) {
        let area = Rect {
            width: self
                .label
                .width()
                .saturating_add(4)
                .min(usize::from(area.width)) as u16,
            height: area.height.min(1),
            ..area
        };
        let face = self.face(area, focus, active, theme);
        face.draw(
            frame,
            area,
            Self::text(&self.label, self.hotkey_index, self.hotkey, face.key),
            None,
            &mut Trim::default(),
        );
    }

    fn face(&self, area: Rect, focus: &mut Focus, active: bool, theme: Theme) -> Face {
        if active {
            focus.set_area(self.id, area);
        }
        Face::new(theme, active && focus.is_focused(self.id))
    }

    fn text(label: &str, start: usize, hotkey: char, key: Style) -> Line<'_> {
        let end = start + hotkey.len_utf8();
        Line::from(vec![
            Span::raw(&label[..start]),
            Span::styled(&label[start..end], key),
            Span::raw(&label[end..]),
        ])
    }

    pub(crate) fn submit_height(&self, area: Rect, field_height: u16) -> u16 {
        if area.height.saturating_sub(field_height) >= 3
            && usize::from(area.width) >= self.label.width() + 8
        {
            3
        } else {
            area.height.min(1)
        }
    }

    pub(crate) fn compact_width(&self) -> usize {
        self.label.width() + 4
    }

    pub(crate) fn render_submit(
        &mut self,
        frame: &mut Frame,
        area: Rect,
        focus: &mut Focus,
        active: bool,
        theme: Theme,
    ) {
        let width = self.label.width();
        let roomy = area.height == 3;
        let area = Rect {
            width: (width + if roomy { 8 } else { 4 }).min(usize::from(area.width)) as u16,
            ..area
        };
        let face = self.face(area, focus, active, theme);
        let line = Self::text(&self.label, self.hotkey_index, self.hotkey, face.key);
        face.draw(frame, area, line, Some(ButtonIcon::Check), &mut self.trim);
    }
}
