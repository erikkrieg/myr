mod actions;
use crate::{
    focus::{Focus, Kind, PaneId, Target},
    theme::{Role, Theme},
};
pub use actions::{ActionButton, ActionPanel, ActionPanelMessage};
use ratatui::{Frame, layout::Rect, text::Line, widgets::Paragraph};

pub struct Button {
    id: PaneId,
    label: String,
    hotkey: char,
    hotkey_index: usize,
}
impl Button {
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
        })
    }
    pub fn target(&self) -> Target {
        Target::new(self.id, Kind::Button)
    }
    pub fn render(
        &self,
        frame: &mut Frame,
        area: Rect,
        focus: &mut Focus,
        active: bool,
        theme: Theme,
    ) {
        if area.is_empty() {
            return;
        }
        let end = self.hotkey_index + self.hotkey.len_utf8();
        let mut line = Line::from(vec![
            theme.span(
                format!("[ {}", &self.label[..self.hotkey_index]),
                Role::Text,
            ),
            theme.span(&self.label[self.hotkey_index..end], Role::Keybind),
            theme.span(format!("{} ]", &self.label[end..]), Role::Text),
        ]);
        let area = Rect {
            width: line.width().min(usize::from(area.width)) as u16,
            height: 1,
            ..area
        };
        if active {
            focus.set_area(self.id, area);
            if focus.is_focused(self.id) {
                theme.on_cursor(&mut line);
            }
        }
        frame.render_widget(Paragraph::new(line), area);
    }
}
