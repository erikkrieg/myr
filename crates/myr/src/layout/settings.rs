use super::ResolvedWidgetSettings;
use crate::{pane::Placement, ratatui::layout::Rect};
pub use myr_layout::{FloatingOverlay, FloatingPatch, FloatingPosition, Layer, PanePatch, Setting};

/// Presentation and widget settings for one registered pane on one screen.
#[derive(Clone, Debug)]
pub struct PaneSettings {
    /// Display title, which defaults to the registered pane name.
    pub title: Setting<String>,
    /// Whether to draw a border around the pane. Defaults to `true`.
    pub border: Setting<bool>,
    /// Whether this pane can receive focus. Defaults to `true`.
    pub focusable: Setting<bool>,
    /// Position and size to use when the host opens this pane as a float.
    pub floating: FloatingSettings,
    /// Merged options and the value produced by the registered widget decoder.
    pub widget: ResolvedWidgetSettings,
}
/// Placement for a floating pane, centered at 100 columns by 24 rows by default.
#[derive(Clone, Debug, Default)]
pub struct FloatingSettings(pub(super) myr_layout::FloatingSettings);
impl std::ops::Deref for FloatingSettings {
    type Target = myr_layout::FloatingSettings;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}
impl FloatingSettings {
    /// Compute the pane's rectangle within `screen`. Centered panes leave at least
    /// one cell on each side when space permits. Bottom panes use the full width.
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
