use super::ResolvedWidgetSettings;
use crate::{pane::Placement, ratatui::layout::Rect};
pub use myr_layout::{FloatingPatch, FloatingPosition, Layer, PanePatch, Setting};

#[derive(Clone, Debug)]
pub struct PaneSettings {
    pub title: Setting<String>,
    pub border: Setting<bool>,
    pub focusable: Setting<bool>,
    pub floating: FloatingSettings,
    pub widget: ResolvedWidgetSettings,
}
#[derive(Clone, Debug, Default)]
pub struct FloatingSettings(pub(super) myr_layout::FloatingSettings);
impl std::ops::Deref for FloatingSettings {
    type Target = myr_layout::FloatingSettings;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl FloatingSettings {
    pub fn area(&self, screen: Rect) -> Rect {
        match self.position.value {
            FloatingPosition::Center => Placement::Center {
                width: self.width.value,
                height: self.height.value,
            },
            FloatingPosition::Bottom => Placement::Bottom {
                height: self.height.value,
            },
            FloatingPosition::Fill => Placement::Fill,
        }
        .area(screen)
    }
}
